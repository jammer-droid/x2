import json
from html.parser import HTMLParser
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


HERE = Path(__file__).resolve().parent


class Page(HTMLParser):
    def __init__(self, html):
        super().__init__()
        self.text = []
        self.rows = {}
        self.table = None
        self.headline = ""  # h1의 글. 질문의 답만 싣는다.
        self.heading = False
        self.feed(html)

    def handle_starttag(self, tag, attrs):
        self.heading |= tag == "h1"
        if tag == "table":
            self.table = dict(attrs).get("aria-label")
        if tag == "tr" and self.table:
            self.rows[self.table] = self.rows.get(self.table, 0) + 1

    def handle_endtag(self, tag):
        self.heading &= tag != "h1"

    def handle_data(self, data):
        self.text.append(data)
        if self.heading:
            self.headline += data


class ReportTest(unittest.TestCase):
    def render(self, case, change=None, error=None):
        data = json.loads((HERE / "fixtures" / case / "run.json").read_text())
        if change:
            change(data)
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            (folder / "run.json").write_text(json.dumps(data))
            result = subprocess.run([sys.executable, HERE.parent / "lt.py", "report", folder], cwd=folder, capture_output=True, text=True)
            report = folder / "report.html"
            if error:
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(error, result.stderr)
                self.assertFalse(report.exists())
                return
            self.assertEqual(result.returncode, 0, result.stderr)
            self.html = report.read_text()
            page = Page(self.html)
            self.rows, self.headline = page.rows, page.headline
            return "".join(page.text)

    def test_split_merge_pass(self):
        text = self.render("s1-pass")
        self.assertEqual(self.headline, "통과")
        self.assertIn("3단계 이양 중 tick 공백", text)
        self.assertIn("224 → 224 → 224", text)
        self.assertEqual(self.rows["단계"], 6)
        self.assertEqual(self.rows["판정 기준"], 4)
        self.assertEqual(self.html.count(">분할</a>"), 1)
        self.assertIn("구역 하나를 범위가 맞닿은 구역 둘로 나누는 일", self.html)

    def test_timeout_and_absent_event(self):
        text = self.render("s1-fail")
        self.assertEqual(self.headline, "실패")
        self.assertIn("3단계 시간 제한", text)
        self.assertIn("시간 제한 60초", text)
        self.assertIn("request rejected: standby nodes 1, need 2", text)
        self.assertIn("분할이 일어나지 않음", text)
        self.assertEqual(text.count("판정 불가"), 2)
        self.assertEqual(text.count("실행 안 됨"), 2)
        self.assertEqual(self.rows["단계"], 6)

    def test_capacity_and_two_violated_segments(self):
        text = self.render("s2")
        self.assertEqual(self.headline, "최대 수량 1,424")
        self.assertIn("8단계 예산 초과 비율", text)
        self.assertIn("7단계 · 마지막 통과", text)
        self.assertIn("8단계 · 첫 위반", text)
        self.assertNotIn("실행 판정", text)
        self.assertIn("8단계 215–240초: 4.1 % 실패", text)
        self.assertEqual(self.rows["단계"], 9)
        self.assertEqual(self.html.count('<polyline class="warn"'), 2)
        self.assertIn("node CPU (평균 · % · node)", text)
        self.assertIn("frame 시간 (평균 · ms · 클라이언트)", text)
        self.assertEqual(self.rows["참고 관측"], 7)
        self.assertIn("받아들인 Update의 비율 (최저 · hub) >= 0.99", text)
        self.assertIn("Update 비율 하한 (최저 0.981)", text)

    def test_capacity_boundaries(self):
        def boundary(d, first):
            s = d["steps"][-1 if first else 0]
            d.update(steps=[s], evidence=[])
            for c in d["criteria"].values():
                c.update(results={"1": s["verdict"]}, verdict=s["verdict"])
            d["answer"].update(
                last_pass=None if first else 1, first_failure=1 if first else None, reasons=[{"criterion": "예산 초과 비율", "step": 1}], verdict=s["verdict"]
            )

        for first, phrase in [(True, "최대 수량 판정 불가"), (False, "224까지 통과, 최대 수량 미확정")]:
            with self.subTest(first=first):
                self.assertIn(phrase, self.render("s2", lambda d: boundary(d, first)))

    def test_failed_capacity_boundary_without_measurements(self):
        def timeout(d):
            d["steps"][-1].update(window=None, values={})
            d["evidence"].clear()
            for criterion in d["criteria"].values():
                del criterion["results"]["8"]

        text = self.render("s2", timeout)
        self.assertIn("참고 관측 · 판정에 쓰지 않는다지표7단계 185–210초—", text)

    def test_automatic_splits_use_event_rows_instead_of_four_maps(self):
        text = self.render("auto-split")
        self.assertEqual(self.rows["사건"], 4)
        self.assertIn("18초", text)
        self.assertIn("구역 0 → 구역 1, 2", text)
        self.assertNotIn("요청한 쪽", text)
        self.assertEqual(self.html.count('<rect class="box"'), 5)

    def test_simultaneous_events_keep_their_criteria(self):
        def change(d):
            split = next(e for e in d["evidence"] if e.get("event") == "분할")
            split["criterion"] = "분할 후 구역 수"
            d["evidence"].append(dict(split, event="수량 확인", criterion="entity 수 보존"))

        text = self.render("auto-split", change)
        self.assertIn("18초분할구역 0 → 구역 1, 22분할 후 구역 수", text)
        self.assertIn("18초수량 확인", text)

    def test_changed_criteria_and_steps(self):
        def change(d):
            d["criteria"]["10회 미만"] = dict(d["criteria"]["시간 제한"], threshold=10, op="<")
            d["steps"].append(dict(d["steps"][-1], request=None, wait="회복 확인", window=[55, 56]))

        text = self.render("s1-pass", change)
        self.assertIn("10회 미만", text)
        self.assertIn("< 10 회", text)
        self.assertIn("회복 확인", text)
        self.assertEqual((self.rows["판정 기준"], self.rows["단계"]), (5, 7))

    def test_invalid_summaries_leave_no_report(self):
        for field, change in [
            ("terms", lambda d: d["terms"].append("없는 표제어")),
            ("steps[1].verdict", lambda d: d["steps"][0].update(verdict="성공")),
            ("steps[1].request", lambda d: d["steps"][0].pop("request")),
            ("steps[1].window", lambda d: d["steps"][0].pop("window")),
            ("answer.verdict", lambda d: d["answer"].update(verdict="완료")),
            ("answer.reasons[0].step", lambda d: d["answer"]["reasons"][0].update(step=4)),
            ("metrics", lambda d: d.pop("metrics")),
            ("criteria.entity 수 보존.verdict", lambda d: d["criteria"]["entity 수 보존"].update(verdict="통과")),
            ("files", lambda d: d["files"].append("../비공개")),
        ]:
            with self.subTest(field=field):
                self.render("s1-fail", change, error=field)
        self.render("s2", lambda d: d["answer"].update(last_pass=1), error="answer.first_failure")

    def test_only_recorded_files_are_linked(self):
        self.render("s1-pass", lambda d: d["files"].append("recording.mp4"))
        self.assertIn('href="./run.json"', self.html)
        self.assertNotIn('href="./recording.mp4"', self.html)
