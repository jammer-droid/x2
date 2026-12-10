import io
import json
from pathlib import Path
import sys
import tempfile
import tomllib
from types import SimpleNamespace
import unittest
from unittest import mock
from urllib.parse import quote
from urllib.error import HTTPError, URLError


HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import lt  # noqa: E402
import runner  # noqa: E402


ONE_STEP = """
name = "시험"
question = "구역이 하나인가?"
kind = "verify"
terms = ["분할"]

[run]
limits = "제한"
initial = "구역 하나"
spawn = "없음"

[metrics."구역 수"]
expr = "zones"
unit = "개"
aggregation = "마지막"
target = "월드"

[metrics."대기 조건 초과"]
expr = "elapsed > limit"
unit = "회"
aggregation = "합계"
target = "단계"

[criteria."시간 제한"]
metric = "대기 조건 초과"
op = "="
threshold = 0

[[steps]]
request = "map on"
wait = "구역 수 = 1"
limit = 30
hold = 0
measure = "단계 전체"

"""

SCENARIO = ONE_STEP + """
[[steps]]
wait = "구역 수 >= 이전 값 + 0"
limit = 30
hold = 0
measure = "단계 전체"
"""

# 3단계에서 구역이 둘이 되기를 기다리다 시간 제한을 넘긴다. 구역은 언제나 하나다.
TIMEOUT_STEPS = """
[[steps]]
wait = "구역 수 = 2"
limit = 0.05
hold = 0
measure = "단계 전체"

[[steps]]
wait = "구역 수 = 1"
limit = 30
hold = 0
measure = "단계 전체"
"""


class CheckTest(unittest.TestCase):
    def test_scenario_1_passes(self):
        runner.check(tomllib.loads((HERE.parent / "scenarios/1-1-split-merge.toml").read_text()), "1-1-split-merge.toml")

    def test_wrong_declarations_are_rejected_with_where(self):
        def step(**change):
            return lambda d: d["steps"][0].update(change)

        for where, change in [
            ("steps[1].wait", step(wait="구역 수 == 1")),
            ("steps[1].wait", step(wait="없는 지표 = 1")),
            ("steps[1].wait", lambda d: d["steps"][0].pop("wait")),
            ("steps[1].hold", lambda d: d["steps"][0].pop("hold")),
            ("steps[1].limit", lambda d: d["steps"][0].pop("limit")),
            ("steps[1].measure", step(measure="요청 뒤 5초")),
            ("steps[1].request", step(request="spawn many")),
            ("steps[1].request", step(request="load off")),
            ("steps[1].request", step(request="bots 1024")),
            ("steps[1].captions", step(captions=[{"at": "끝", "text": "자막"}])),
            ("steps[1].capture", step(capture=["게임"])),
            ("steps[1].capture", step(capture="화면")),
            ("steps[1].charts", step(charts=["없는 지표"])),
            ("steps[1].charts", step(charts=["대기 조건 초과"])),
            ("criteria.시간 제한.metric", lambda d: d["criteria"]["시간 제한"].update(metric="없는 지표")),
            ("criteria.시간 제한.steps", lambda d: d["criteria"]["시간 제한"].update(steps=[3])),
            ("criteria", lambda d: d["criteria"]["시간 제한"].update(event="분할")),
            ("criteria", lambda d: d["metrics"]["대기 조건 초과"].update(expr="1")),
            ("run.spawns", lambda d: d["run"].update(spawns="../config/spawns.bin")),
            ("kind", lambda d: d.update(kind="smoke")),
            ("run.quantity", lambda d: d["run"].update(quantity="없는 지표")),
            ("terms", lambda d: d["terms"].append("없는 표제어")),
            ("run.limits", lambda d: d["run"].pop("limits")),
        ]:
            with self.subTest(where=where):
                scenario = tomllib.loads(SCENARIO)
                change(scenario)
                with self.assertRaises(ValueError) as e:
                    runner.check(scenario, "시험.toml")
                self.assertIn(where, str(e.exception))


class ClientTest(unittest.TestCase):
    def test_small_spawn_requests_only_populated_centers(self):
        client = runner.Client.__new__(runner.Client)
        bounds = {'max(zone_bound{edge="x_max"})': 1000, 'max(zone_bound{edge="y_max"})': 800}
        with mock.patch.object(runner, "instant", side_effect=bounds.__getitem__), mock.patch.object(client, "call") as send:
            client.request(["spawn", "3"])
        self.assertEqual(send.call_args_list, [mock.call("POST", "/spawn", x=x, y=100, n=1) for x in (125, 375, 625)])


class Environment:
    """부하 시험 환경 밖을 흉내 낸다: docker·colima·git 명령, Prometheus 조회, 클라이언트, 실행 화면."""

    def __init__(self, folder, series):
        self.folder, self.series, self.commands = folder, series, []
        self.now = 100
        self.clock = SimpleNamespace(time=lambda: self.now, sleep=self.sleep)
        self.prom_time = lambda: self.now
        self.screen = mock.Mock(**{"capture.side_effect": lambda target, path: (path.parent.mkdir(exist_ok=True), path.write_bytes(b"png"))})

    def sleep(self, seconds):
        self.now += seconds

    def command(self, cmd, **_):
        self.commands.append(cmd)
        if cmd[0] == "ffprobe":
            return SimpleNamespace(stdout="10")
        out = json.dumps({"name": "default", "address": "127.0.0.1", "cpus": 4, "memory": 2**31}) if cmd[0] == "colima" else "abc1234"
        return SimpleNamespace(stdout=out if cmd[0] in ("colima", "git") else "")

    def prometheus(self, path, query, **params):
        if query == "time()":
            now = self.prom_time()
            return [now, str(now)]
        if path == "query_range":  # 식마다 측정 구간의 시작에 한 점
            return [{"metric": {}, "values": [[params["start"], str(v)]]} for v in self.series.get(query, [])]
        if query.startswith("zone_bound"):
            return [{"metric": {"zone": "0", "edge": e}, "value": [0, v]} for e, v in (("x_min", "0"), ("x_max", "1000"), ("y_min", "0"), ("y_max", "1000"))]
        if query.startswith("zone_entities"):
            return [{"metric": {"zone": "0"}, "value": [0, "0"]}]
        return [{"metric": {}, "value": [params.get("time", self.prom_time()), str(v)]} for v in self.series.get(query, [])]

    def run(self, scenario, record=False, cli=False):
        folder = Path(tempfile.mkdtemp(dir=self.folder))  # 실행 디렉터리 이름은 초 단위라 실행마다 저장소를 따로 둔다.
        path = folder / "시험.toml"
        path.write_text(scenario, encoding="utf-8")
        self.calls = []
        client_call = runner.Client.call

        def call(client, method, path, **query):
            self.calls.append((method, path, query))
            if path == getattr(self, "timeout_path", None):
                return client_call(client, method, path, **query)
            if path == "/bots":
                Path(self.client_cmd[self.client_cmd.index("-bots-log") + 1]).touch()
            return "[]"

        def launch(cmd, **_):
            if cmd[0] == "client":
                self.client_cmd = cmd
                self.repo = folder
            self.commands.append(cmd)
            return mock.Mock()

        with (
            mock.patch.object(runner, "REPO", folder),
            mock.patch.object(runner.subprocess, "run", self.command),
            mock.patch.object(runner.subprocess, "Popen", launch),
            mock.patch.object(runner, "prometheus", self.prometheus),
            mock.patch.object(runner.Client, "call", call),
            mock.patch.object(runner, "Screen", mock.Mock(return_value=self.screen, window=[])),
            mock.patch.object(runner, "time", self.clock),
        ):
            if cli:
                with mock.patch.object(sys, "argv", ["lt", "run", str(path), "--client", "client"]):
                    try:
                        lt.main()
                    except SystemExit as exit:
                        return next((folder / "loadtest/runs").iterdir()), exit.code
            return runner.run(SimpleNamespace(scenario=path, record=record, client="client", control=0, rmem_max=4194304))


class RunTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.env = Environment(Path(tmp.name), series={"zones": [1]})

    def test_handed_off_zone_series_leaves_end_of_run_diagnostics(self):
        counter = "prometheus_tsdb_out_of_order_samples_total"
        bounds = 'zone_bound{edge="x_min"}'
        query = self.env.prometheus

        def prometheus(path, **params):
            if params["query"] == f"timestamp({bounds}) and on() (count({bounds}) != on() zones)":
                return [
                    {"metric": {"zone": "0", "process": "node-1"}, "value": [params["time"], "99.5"]},
                    {"metric": {"zone": "5", "process": "node-2"}, "value": [params["time"], "62.25"]},
                ]
            return query(path, **params)

        metrics = f'# TYPE {counter} counter\n{counter}{{sample_type="float"}} 23\n{counter}{{sample_type="histogram"}} 2\n'
        with mock.patch.object(self.env, "prometheus", prometheus), mock.patch.object(runner, "urlopen", return_value=io.BytesIO(metrics.encode())) as get:
            summary, passed = self.summary(ONE_STEP)
        self.assertTrue(passed)
        self.assertEqual(summary["run"]["zone_bound_mismatch"], {
            "series": [{"zone": "0", "process": "node-1", "last_sample": 99.5}, {"zone": "5", "process": "node-2", "last_sample": 62.25}],
            counter: 25,
        })
        self.assertEqual(get.call_args.args[0], "http://127.0.0.1:9090/metrics")

    def test_unity_permanent_error_returns_its_body_without_retry(self):
        client = runner.Client.__new__(runner.Client)
        client.url = "http://localhost"
        for path, code, message in [("/bots", 500, "봇 실행 파일이 없음"), ("/spawn", 409, "gw 연결 끊김")]:
            with self.subTest(path=path):
                error = HTTPError(client.url + path, code, "error", {}, io.BytesIO(message.encode()))
                with mock.patch.object(runner, "urlopen", side_effect=[error]) as send, self.assertRaisesRegex(ValueError, message):
                    client.call("POST", path)
                send.assert_called_once()

    def test_wrong_scenario_leaves_environment_alone(self):
        with self.assertRaises(ValueError):
            self.env.run(SCENARIO.replace("구역 수 = 1", "구역 수 == 1"))
        self.assertEqual(self.env.commands, [])

    def summary(self, scenario):
        directory, passed = self.env.run(scenario)
        lt.report(directory)
        return json.loads((directory / "run.json").read_text()), passed

    def test_measurements_use_the_prometheus_window_as_the_clocks_drift(self):
        scenario = ONE_STEP + 'charts = ["구역 수"]\n'
        self.env.prom_time = lambda: self.env.now + (2 if self.env.now == 100 else 5)
        query = self.env.prometheus

        def prometheus(path, **params):
            if params["query"] == "zones" and "time" in params:
                return [{"value": [params["time"], "2" if params["time"] >= 105.5 else "1"]}]
            return query(path, **params)

        with mock.patch.object(self.env, "prometheus", prometheus):
            directory, _ = self.env.run(scenario)
        d = json.loads((directory / "run.json").read_text())
        self.assertEqual(d["steps"][0]["values"]["구역 수"], 2)
        self.assertEqual(d["steps"][0]["window"], [0, 3.5])
        self.assertEqual(d["steps"][0]["series"]["구역 수"], [[0, 1]])
        self.assertEqual(d["run"]["prometheus_offset_s"], {"min": 2, "max": 5})
        self.assertEqual(json.loads((directory / "metrics.json").read_text())["구역 수"][0]["values"][0][0], 102)

    def test_only_met_caption_moves_to_the_dashboard_time(self):
        self.env.prom_time = lambda: self.env.now + (3 if self.env.now < 105 else 0)
        scenario = ONE_STEP.replace("\nhold = 0", "\nhold = 5")
        scenario += 'captions = [{at = "요청", text = "요청"}, {at = "충족", text = "충족"}]\n'
        directory, _ = self.env.run(scenario, record=True)
        cues = tomllib.loads((directory / "captions.toml").read_text())["captions"]
        self.assertEqual([(c["text"], c["at"]) for c in cues], [("요청", 4.5), ("충족", 9)])

    def test_recording_extends_past_the_last_caption_without_hold(self):
        self.env.prom_time = lambda: self.env.now + 3
        directory, _ = self.env.run(ONE_STEP + 'captions = [{at = "충족", text = "끝"}]\n', record=True)
        cue, = tomllib.loads((directory / "captions.toml").read_text())["captions"]
        self.assertLess(cue["at"], 10)  # ffprobe가 돌려준 녹화 길이

    def test_bots_step_waits_for_ready_sessions_as_well_as_declared_condition(self):
        scenario = SCENARIO.replace('request = "map on"', 'request = "bots 20"').replace("limit = 30", "limit = 0.05")
        for ready, passed in [(19, False), (20, True)]:
            with self.subTest(ready=ready):
                self.env.series["bots_ready"] = [ready]
                summary, result = self.summary(scenario)
                self.assertEqual(result, passed)
                self.assertEqual(summary["steps"][0]["verdict"], "통과" if passed else "실패")
                self.assertIn(("POST", "/bots", {"total": "20"}), self.env.calls)
                cmd = self.env.client_cmd
                self.assertEqual(Path(cmd[cmd.index("-bots") + 1]), self.env.repo / "target/release/bots")
                self.assertIn("logs/bots.log", summary["files"])

    def assert_request_timeout(self, scenario, request, verdicts):
        directory, code = self.env.run(scenario, cli=True)
        self.assertEqual(code, 1)
        summary = json.loads((directory / "run.json").read_text())
        self.assertEqual([s["verdict"] for s in summary["steps"]], verdicts)
        n = verdicts.index("실패") + 1
        error, = [e for e in summary["evidence"] if e["kind"] == "error"]
        self.assertEqual((error["step"], error["request"]), (n, request))
        self.assertNotIn(str(n), summary["criteria"]["시간 제한"]["results"])
        report = (directory / "report.html").read_text()
        self.assertIn(request, report)
        if summary["kind"] == "capacity":
            self.assertIn(f"{n}단계 · 요청 시간 초과", report)
            self.assertNotIn("첫 위반", report)
            if last := summary["answer"]["last_pass"]:
                self.assertIn(f"{summary['steps'][last - 1]['quantity']}까지 통과, 최대 수량 미확정", report)
        return summary

    def test_login_retries_a_connection_timeout_before_starting_steps(self):
        self.env.timeout_path = "/login"
        with mock.patch.object(runner, "urlopen", side_effect=[URLError(TimeoutError()), io.BytesIO(b"")]):
            _, passed = self.summary(ONE_STEP)
        self.assertTrue(passed)

    def test_unity_error_body_timeout_reports_the_step_request(self):
        self.env.timeout_path = "/map"
        body = mock.Mock(closed=False, read=mock.Mock(side_effect=TimeoutError))
        with mock.patch.object(runner, "urlopen", side_effect=HTTPError("http://localhost/map", 500, "error", {}, body)):
            self.assert_request_timeout(ONE_STEP, "/map", ["실패"])

    def test_zones_timeout_preserves_completed_wait_and_capacity_measurement(self):
        self.env.timeout_path = "/zones"
        scenario = ONE_STEP.replace('"verify"', '"capacity"').replace("[run]", '[run]\nquantity = "구역 수"').replace("hold = 0", "hold = 5")
        with mock.patch.object(runner, "urlopen", side_effect=TimeoutError):
            summary = self.assert_request_timeout(scenario, "/zones", ["실패"])
        step, = summary["steps"]
        self.assertEqual((step["elapsed"], step["quantity"]), (0.5, 1))

    def test_prometheus_timeout_before_the_first_clock_sample_writes_report(self):
        query = self.env.prometheus
        real_query = runner.prometheus

        def prometheus(path, **params):
            if params["query"].startswith("zone_bound"):
                return query(path, **params)
            return real_query(path, **params)

        failures = [TimeoutError(), URLError(ConnectionRefusedError())]
        with mock.patch.object(self.env, "prometheus", prometheus), mock.patch.object(runner, "urlopen", side_effect=failures):
            self.assert_request_timeout(SCENARIO, "time()", ["실패", "실행 안 됨"])

    def test_client_timeout_keeps_capacity_boundary_and_skips_remaining_steps(self):
        self.env.timeout_path = "/bots"
        self.env.series["entities"] = [25]
        scenario = SCENARIO.replace('kind = "verify"', 'kind = "capacity"').replace('wait = "구역 수 >=', 'request = "bots 50"\nwait = "구역 수 >=')
        with mock.patch.object(runner, "urlopen", side_effect=URLError(TimeoutError())):
            summary = self.assert_request_timeout(scenario + TIMEOUT_STEPS, "/bots", ["통과", "실패", "실행 안 됨", "실행 안 됨"])
        self.assertEqual((summary["answer"]["last_pass"], summary["answer"]["first_failure"]), (1, 2))
        self.assertEqual(summary["steps"][0]["quantity"], 25)
        self.assertIsNone(summary["steps"][1]["quantity"])

    def test_timeout_stops_the_run_whatever_the_timeout_criterion_covers(self):
        timed_out = SCENARIO + TIMEOUT_STEPS
        for case, scenario in [
            ("기준이 다른 단계에만 걸림", timed_out.replace("threshold = 0\n", "threshold = 0\nsteps = [1]\n")),
            ("기준이 1도 통과시킴", timed_out.replace('op = "="\nthreshold = 0', 'op = "<="\nthreshold = 1')),
            ("다른 기준이 먼저 실패함", timed_out.replace('[criteria."시간 제한"]', '[criteria."구역 둘"]\nmetric = "구역 수"\nop = "="\nthreshold = 2\nsteps = [3]\n\n[criteria."시간 제한"]')),
        ]:
            with self.subTest(case):
                self.assertNotEqual(scenario, timed_out)
                d, passed = self.summary(scenario)
                self.assertFalse(passed)
                self.assertEqual([s["verdict"] for s in d["steps"]], ["통과", "통과", "실패", "실행 안 됨"])
                self.assertEqual(d["answer"]["verdict"], "실패")
                self.assertEqual([(e["criterion"], e["step"]) for e in d["evidence"] if e["kind"] == "timeout"], [("시간 제한", 3)])
                self.assertEqual(d["answer"]["reasons"][-1], {"criterion": "시간 제한", "step": 3})

    def test_criterion_without_event_or_value_fails_the_run(self):
        absent = '[metrics."빈 지표"]\nexpr = "absent"\nunit = "개"\naggregation = "마지막"\ntarget = "월드"\n\n[criteria."빈 값"]\nmetric = "빈 지표"\nop = "="\nthreshold = 0\n\n'
        d, passed = self.summary(SCENARIO.replace('[criteria."시간 제한"]', absent + '[criteria."시간 제한"]'))
        self.assertFalse(passed)
        self.assertEqual(d["answer"], {"verdict": "실패", "reasons": [{"criterion": "빈 값", "step": 1}]})

    def test_every_criterion_failed_in_the_stopping_step_is_a_reason(self):
        two = '[criteria."구역 둘"]\nmetric = "구역 수"\nop = "="\nthreshold = 2\n\n'
        absent = '[metrics."빈 지표"]\nexpr = "absent"\nunit = "개"\naggregation = "마지막"\ntarget = "월드"\n\n[criteria."빈 값"]\nmetric = "빈 지표"\nop = "="\nthreshold = 0\n\n'
        d, _ = self.summary(SCENARIO.replace('[criteria."시간 제한"]', two + absent + '[criteria."시간 제한"]'))
        self.assertEqual(d["answer"]["reasons"], [{"criterion": "구역 둘", "step": 1}, {"criterion": "빈 값", "step": 1}])

    def test_expression_with_two_series_fails_with_reason(self):
        self.env.series["zones"] = [1, 2]
        with self.assertRaisesRegex(ValueError, "zones"):
            self.env.run(SCENARIO)

    def test_measured_conditions_win_over_the_scenario(self):
        d, _ = self.summary(SCENARIO.replace("[run]\n", '[run]\ncommit = "적은 커밋"\nvm = "적은 VM"\n'))
        self.assertEqual((d["run"]["commit"], d["run"]["vm"]), ("abc1234", "4 CPU, 2 GiB"))

    def test_declared_captures_and_charts_are_kept_and_shown_folded_by_step(self):
        captured = SCENARIO.replace('measure = "단계 전체"\n', 'measure = "단계 전체"\ncapture = ["대시보드", "화면"]\ncharts = ["구역 수"]\n', 1)
        for case, scenario, files in [("1단계가 캡처와 그래프를 적음", captured, ["captures/1-대시보드.png", "captures/1-화면.png"]), ("없음", SCENARIO, [])]:
            with self.subTest(case):
                directory, _ = self.env.run(scenario)
                lt.report(directory)
                d = json.loads((directory / "run.json").read_text())
                self.assertEqual([p for p in d["files"] if p.startswith("captures/")], files)
                first = d["steps"][0]
                self.assertEqual(first.get("series"), {"구역 수": [[first["window"][0], 1.0]]} if files else None)
                report = (directory / "report.html").read_text(encoding="utf-8")
                self.assertEqual("<summary>단계 · 캡처와 그래프</summary>" in report, bool(files))
                self.assertEqual("<figcaption>1단계 · 구역 수" in report, bool(files))
                for p in files:
                    self.assertIn(f'<img src="./{quote(p)}"', report)

    def test_capacity_reports_the_selected_count_instead_of_entities(self):
        scenario = ONE_STEP.replace('kind = "verify"', 'kind = "capacity"').replace("[run]", '[run]\nquantity = "봇 동접"')
        scenario += '\n[metrics."봇 동접"]\nexpr = "bots_ready"\nunit = "개"\naggregation = "마지막"\ntarget = "봇 발생기"\n'
        self.env.series.update(entities=[224], bots_ready=[25])
        summary, _ = self.summary(scenario)
        self.assertEqual(summary["steps"][0]["quantity"], 25)

    def test_capacity_keeps_failed_boundary_when_generator_sample_disappears(self):
        scenario = ONE_STEP.replace('kind = "verify"', 'kind = "capacity"').replace("[run]", '[run]\nquantity = "봇 동접"')
        scenario += '\n[metrics."봇 동접"]\nexpr = "bots_ready"\nunit = "개"\naggregation = "마지막"\ntarget = "봇 발생기"\n'
        scenario += '\n[[steps]]\nrequest = "bots 2"\nwait = "봇 동접 = 2"\nlimit = 1\nhold = 0\nmeasure = "단계 전체"\n'
        query = self.env.prometheus

        def prometheus(path, **params):
            if params["query"] == "bots_ready" and path == "query" and not any(p == "/bots" for _, p, _ in self.env.calls):
                return [{"value": [self.env.now, "1"]}]
            return query(path, **params)

        with mock.patch.object(self.env, "prometheus", prometheus):
            directory, passed = self.env.run(scenario)
        self.assertFalse(passed)
        lt.report(directory)
        summary = json.loads((directory / "run.json").read_text())
        self.assertEqual((summary["answer"]["last_pass"], summary["answer"]["first_failure"]), (1, 2))
        self.assertIsNone(summary["steps"][1]["quantity"])
        self.assertIn("첫 위반<br>수량 미측정", (directory / "report.html").read_text())

    def test_capacity_run_puts_the_boundary_around_the_first_violation(self):
        self.env.series["entities"] = [224]
        capacity = SCENARIO.replace('kind = "verify"', 'kind = "capacity"')
        two = '[criteria."구역 둘"]\nmetric = "구역 수"\nop = "="\nthreshold = 2\nsteps = [{}]\n\n[criteria."시간 제한"]'
        for case, scenario, boundary, headline in [
            ("2단계에서 어김", capacity.replace('[criteria."시간 제한"]', two.format(2)), (1, 2), "최대 수량 224"),
            ("1단계에서 어김", capacity.replace('[criteria."시간 제한"]', two.format(1)), (None, 1), "최대 수량 판정 불가"),
            ("어기지 않음", capacity, (2, None), "224까지 통과, 최대 수량 미확정"),
        ]:
            with self.subTest(case):
                directory, _ = self.env.run(scenario)
                lt.report(directory)
                answer = json.loads((directory / "run.json").read_text())["answer"]
                self.assertEqual((answer["last_pass"], answer["first_failure"]), boundary)
                self.assertIn(headline, (directory / "report.html").read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
