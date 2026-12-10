#!/usr/bin/env python3
"""실행 요약(run.json) 계약 · 단계 번호는 1부터, 시각과 길이는 실행 시작 기준 초다.

시나리오 TOML의 꼴은 runner.py 머리에 있다. 실행기는 그 선언에 아래 실행 사실을 더해 JSON을 쓴다. tests/fixtures/*/run.json은 완전한 예다.
• run: name, start(ISO 8601), duration(초), commit, vm, limits(프로세스 제한), initial(처음
  구역 배치), spawn(방식과 수). 수치만 보고 다른 측정 조건의 실행과 비교하지 않게 한다.
  start는 Prometheus 시각이고, prometheus_offset_s의 min과 max는 단계 양끝에서 잰 Prometheus−맥북 시계 차이(초)다.
  시계 차이를 한 번도 재지 못하면 start는 호스트 시각이고 prometheus_offset_s는 null이다.
• question, kind, criteria, answer: 비교 op는 = != < <= > >=. 지표명으로 단위·집계·대상을
  공유해 표와 그림의 뜻을 맞춘다. criteria마다 verdict와 results={"단계 번호": 판정}를
  둔다. results가 가리키는 단계의 해당 지표만 판정값이고 나머지는 참고 관측이다.
  answer={verdict, reasons:[{criterion,step}]}는 답을 가른 기준과 실제 실행한 단계를 가리킨다.
  요청 시간 초과는 판정 기준 위반이 아니다. 이때 reason은 step만 담고 같은 단계의 error.request가 시간 초과한 조회 식이나 경로다.
  capacity는 last_pass, first_failure(없으면 null)를 더해 첫 실패와 미확정을 구별한다.
  두 경계가 있으면 바로 이웃하며, 그 단계의 quantity는 run.quantity가 가리키는 지표의 값이다(생략하면 전체 entity 수). 판정과 경계는 다시 계산하지 않는다.
  실패 단계에서 수량을 측정하지 못하면 quantity는 null이다.
• steps: 순서대로 선언을 싣고 request가 없으면 null. elapsed는 실제 대기 시간, window는
  이 단계의 모든 값에 공통인 [시작,끝]이다. 실행 안 됨이면 elapsed/window=null, values={}다.
  빈 측정과 0을 구별한다. 실행·단계·기준의 verdict는 통과/실패/판정 불가/실행 안 됨이다.
• metrics와 steps[].values: 지표는 식·단위·집계·대상 문자열을 가지며, 무차원이면 단위만 빈 문자열이다.
  values={지표명: 반올림 전 수치}다. 측정 구간 없는 값은 원본과 대조할 수 없어 거부한다.
  선택 steps[].series={지표명: [[초, 값], ...]}는 측정 구간 동안 초마다 읽은 값이다. 시나리오가 charts로 고른 지표만 싣는다.
• evidence[]: kind, criterion, step, at은 근거가 받치는 주장과 시점을 가리킨다.
  layout.zones[]는 {id,bounds:[x최소,x최대,y최소,y최대],entities}. 직사각형만 그린다.
  event는 사건 이름 event와 확인한 경우에만 requester를 싣는다. 일어나지 않은 event에
  걸린 기준은 판정 불가다. timeout.log는 실제 로그다. series.points는 측정 구간 안에서
  시각순인 [초,값,위반 여부]다. 어긴 지표만 그리고 회복을 건너 선을 잇지 않는다.
• files는 남긴 원본의 상대 경로, terms는 GLOSSARY.md의 표제어다. 없는 파일은 링크하지
  않고 정의는 처음 나온 자리에서만 연결해, 리포트마다 다른 풀이가 생기지 않게 한다.
  캡처는 captures/<단계 번호>-<대상>.png다.
• report.html은 한 컬럼이고 사람이 확인할 요약만 싣는다: 질문, 답, 측정 조건, 판정과 그 근거(구역 배치의 변화, 사건,
  어긴 지표의 시간 흐름, 멈춘 단계). 판정에 쓰지 않은 측정값은 run.json과 metrics.json에 있어 싣지 않는다. 단계, 캡처와 단계 그래프, 용어는 접어 둔다.
  kind가 양식을 고른다: verify는 기준마다 판정한 단계의 값을, capacity는 마지막 통과와 첫 위반을 나란히 싣는다.
"""

from annotate import annotate
import argparse
from collections import defaultdict, deque
from datetime import datetime
from html import escape
from itertools import groupby
import json
import math
from pathlib import Path
import re
from urllib.parse import quote


VERDICTS = ("통과", "실패", "판정 불가", "실행 안 됨")
NUMBER = (int, float)
NULL = type(None)


def require(ok, path, why):
    if not ok:
        raise ValueError(f"{path}: {why}")


def typed(value, types):
    return (
        type(value) in (types if isinstance(types, tuple) else (types,))
        and (not isinstance(value, str) or value.strip())
        and (not isinstance(value, float) or math.isfinite(value))
    )


def fields(obj, path, **spec):
    require(isinstance(obj, dict), path, "객체가 필요하다")
    for k, types in spec.items():
        require(k in obj and typed(obj[k], types), f"{path}.{k}", "필드가 없거나 값의 형식이 다르다")
    if "verdict" in spec:
        require(obj["verdict"] in VERDICTS, path + ".verdict", "넷 중 하나여야 한다: " + ", ".join(VERDICTS))


def declaration(d, source, definitions):
    """시나리오 파일이 선언하고 실행 요약이 그대로 싣는 부분. 실행기는 실행 전에 시나리오 파일을, report는 실행 요약을 이 규칙으로 검사한다."""
    fields(d, source, run=dict, question=str, kind=str, metrics=dict, criteria=dict, steps=list, terms=list)
    metrics, criteria, steps = d["metrics"], d["criteria"], d["steps"]
    fields(d["run"], "run", limits=str, initial=str, spawn=str)
    require(d["kind"] in ("verify", "capacity"), "kind", "verify 또는 capacity여야 한다")
    for k in ("steps", "metrics", "criteria"):
        require(d[k], k, "하나 이상 필요하다")
    for m, metric in metrics.items():
        fields(metric, f"metrics.{m}", expr=str, aggregation=str, target=str)
        require(metric.get("unit") == "" or typed(metric.get("unit"), str), f"metrics.{m}.unit", "단위 문자열이 필요하다")
    for n, s in enumerate(steps, 1):
        p = f"steps[{n}]"
        fields(s, p, wait=str, limit=NUMBER, measure=str)
        require(typed(s.get("request"), (str, NULL)), p + ".request", "요청 문자열이 필요하다")
        require(s["limit"] > 0, p + ".limit", "양수 시간 제한이 필요하다")
    for name, c in criteria.items():
        p = f"criteria.{name}"
        fields(c, p, metric=str, op=str, threshold=NUMBER)
        require(c["metric"] in metrics, p + ".metric", "없는 지표")
        require(c["op"] in ("=", "!=", "<", "<=", ">", ">="), p + ".op", "비교 연산자가 필요하다")
        if "event" in c:
            fields(c, p, event=str)
        if "steps" in c:
            require(isinstance(c["steps"], list) and all(typed(n, int) and 1 <= n <= len(steps) for n in c["steps"]), p + ".steps", "없는 단계 번호")
    for term in d["terms"]:
        require(typed(term, str) and term in definitions, "terms", f"용어집에 없는 표제어: {term}")


def validate(d, definitions):
    fields(d, "run.json", answer=dict, evidence=list, files=list)
    declaration(d, "run.json", definitions)
    run, metrics, criteria, steps = (d[k] for k in ("run", "metrics", "criteria", "steps"))
    fields(run, "run", name=str, start=str, duration=NUMBER, commit=str, vm=str)
    try:
        datetime.fromisoformat(run["start"])
    except ValueError:
        raise ValueError("run.start: ISO 8601 시각이 필요하다") from None
    duration = run["duration"]
    require(duration >= 0, "run.duration", "음수 시간")
    for n, s in enumerate(steps, 1):
        p = f"steps[{n}]"
        fields(s, p, request=(str, NULL), elapsed=(*NUMBER, NULL), window=(list, NULL), values=dict, verdict=str)
        if s["verdict"] == "실행 안 됨":
            require(s["elapsed"] is None and s["window"] is None and not s["values"], p, "실행하지 않은 단계에 측정값이 있다")
        else:
            require(s["elapsed"] is not None and s["elapsed"] >= 0, p + ".elapsed", "걸린 시간이 필요하다")
        w = s["window"]
        if w is not None or s["values"]:
            require(
                isinstance(w, list) and len(w) == 2 and all(typed(t, NUMBER) for t in w) and 0 <= w[0] <= w[1] <= duration,
                p + ".window",
                "실행 안의 [시작 초, 끝 초]가 필요하다",
            )
        for m, v in s["values"].items():
            require(m in metrics and typed(v, NUMBER), f"{p}.values.{m}", "선언한 지표의 수치가 필요하다")
        if s.get("series"):
            require(w is not None, p + ".series", "실행한 단계에만 시간 흐름이 있다")
        for m, points in s.get("series", {}).items():
            prev = None
            require(m in metrics and isinstance(points, list), f"{p}.series.{m}", "선언한 지표의 점 목록이 필요하다")
            for pt in points:
                require(
                    isinstance(pt, list) and len(pt) == 2 and all(typed(x, NUMBER) for x in pt) and w[0] <= pt[0] <= w[1] and (prev is None or prev < pt[0]),
                    f"{p}.series.{m}",
                    "측정 구간에서 시각순인 [초, 값]이 필요하다",
                )
                prev = pt[0]
        if "repeat_max" in s:
            require(typed(s["repeat_max"], int) and s["repeat_max"] > 0, p + ".repeat_max", "최대 반복 횟수는 양의 정수다")

    def step_ref(n, path):
        require(typed(n, int) and 1 <= n <= len(steps), path, "없는 단계 번호")
        return steps[n - 1]

    for name, c in criteria.items():
        p = f"criteria.{name}"
        fields(c, p, verdict=str, results=dict)
        for n, v in c["results"].items():
            require(re.fullmatch(r"[1-9][0-9]*", n) and v in VERDICTS, p + ".results", "단계 번호와 판정이 필요하다")
            s = step_ref(int(n), p + ".results")
            require(c["metric"] in s["values"], p + ".results." + n, "판정에 쓴 측정값이 없다")
    answer = d["answer"]
    fields(answer, "answer", verdict=str, reasons=list)
    require(answer["reasons"], "answer.reasons", "결론을 가른 기준과 단계가 필요하다")

    def reference(obj, p):
        fields(obj, p, criterion=str, step=int)
        require(obj["criterion"] in criteria, p + ".criterion", "없는 판정 기준")
        return step_ref(obj["step"], p + ".step")

    for i, r in enumerate(answer["reasons"]):
        p = f"answer.reasons[{i}]"
        if "criterion" not in r:
            fields(r, p, step=int)
            require(any(e.get("kind") == "error" and e.get("step") == r["step"] for e in d["evidence"]), p, "요청 오류 근거가 필요하다")
            continue
        require(reference(r, p)["verdict"] != "실행 안 됨", p + ".step", "실행한 단계가 필요하다")
    if d["kind"] == "capacity":
        fields(answer, "answer", last_pass=(int, NULL), first_failure=(int, NULL))
        for key, verdict in (("last_pass", "통과"), ("first_failure", "실패")):
            n = answer[key]
            if n is not None:
                s = step_ref(n, "answer." + key)
                fields(s, f"steps[{n}]", quantity=(int, NULL) if key == "first_failure" else int)
                require((s["quantity"] is None or s["quantity"] >= 0) and s["verdict"] == verdict, "answer." + key, "단계의 수량 또는 판정이 맞지 않는다")
        last, first = answer["last_pass"], answer["first_failure"]
        require(last is not None or first is not None, "answer", "수량 탐색의 경계 단계가 없다")
        require(last is None or first is None or first == last + 1, "answer.first_failure", "마지막 통과 바로 다음 단계여야 한다")
    events = set()
    for i, e in enumerate(d["evidence"]):
        p = f"evidence[{i}]"
        if e.get("kind") == "error":
            fields(e, p, step=int, request=str)
            require(step_ref(e["step"], p)["verdict"] == "실패", p, "실패한 단계가 필요하다")
            continue
        s = reference(e, p)
        fields(e, p, kind=str, at=NUMBER)
        require(s["verdict"] != "실행 안 됨" and 0 <= e["at"] <= duration, p + ".at", "실행한 단계의 시각이 필요하다")
        match e["kind"]:
            case "timeout":
                fields(e, p, log=str)
            case "event":
                fields(e, p, event=str)
                if "requester" in e:
                    fields(e, p, requester=str)
                events.add(e["event"])
            case "layout":
                fields(e, p, zones=list)
                require(e["zones"], p + ".zones", "빈 구역 배치")
                for j, z in enumerate(e["zones"]):
                    zp = f"{p}.zones[{j}]"
                    fields(z, zp, id=int, bounds=list, entities=int)
                    b = z["bounds"]
                    require(
                        len(b) == 4 and all(typed(v, NUMBER) for v in b) and b[0] < b[1] and b[2] < b[3], zp + ".bounds", "너비와 높이가 있는 범위가 필요하다"
                    )
                    require(z["id"] >= 0 and z["entities"] >= 0, zp, "구역 번호와 entity 수는 음수가 아니다")
            case "series":
                fields(e, p, points=list)
                c = criteria[e["criterion"]]
                require(c["results"].get(str(e["step"])) == "실패", p + ".criterion", "어긴 지표만 시간 흐름을 그린다")
                require(e["points"], p + ".points", "시간 흐름이 비었다")
                a, b = s["window"]
                prev = None
                for pt in e["points"]:
                    require(
                        isinstance(pt, list)
                        and len(pt) == 3
                        and typed(pt[0], NUMBER)
                        and typed(pt[1], NUMBER)
                        and typed(pt[2], bool)
                        and a <= pt[0] <= b
                        and (prev is None or prev < pt[0]),
                        p + ".points",
                        "측정 구간에서 시각순인 [초, 값, 위반 여부]가 필요하다",
                    )
                    prev = pt[0]
            case _:
                raise ValueError(p + ".kind: 없는 근거 종류")
    for name, c in criteria.items():
        if "event" in c:
            require(c["event"] in events or c["verdict"] == "판정 불가", f"criteria.{name}.verdict", "일어나지 않은 사건은 판정 불가다")
        if c["verdict"] in ("통과", "실패"):
            require(c["results"], f"criteria.{name}.results", "판정에 쓴 단계가 없다")
    for path in d["files"]:
        require(
            typed(path, str) and not Path(path).is_absolute() and ".." not in Path(path).parts and "\x00" not in path,
            "files",
            f"실행 디렉터리 안의 상대 경로가 필요하다: {path}",
        )
    return events


CSS = """
:root{--ink:#000;--muted:#555;--line:#ddd;--fail:#9b5a3b}
*{box-sizing:border-box}body{color:var(--ink);margin:0;font:16px/1.6 Pretendard,-apple-system,'Apple SD Gothic Neo',sans-serif;word-break:keep-all}
main{max-width:1200px;margin:auto;padding:2.5rem 2rem 5rem}h1{font-size:1.65rem;margin:.3rem 0}h2{font-size:1.25rem;margin:1.5rem 0 .6rem}
.meta,small,figcaption{color:var(--muted);font-size:.83rem}summary{cursor:pointer;color:var(--muted)}details td{white-space:nowrap}
figure{margin:.8rem 0}svg{display:block;width:100%;max-height:215px}svg text{font:12px sans-serif;fill:var(--ink)}.box{fill:none;stroke:#756f65}
.scroll{overflow-x:auto}table{border-collapse:collapse;width:100%;font-size:.86rem;font-variant-numeric:tabular-nums}td,th{text-align:left;vertical-align:top;padding:.45rem .6rem;border-bottom:1px solid var(--line)}th{color:var(--muted);font-weight:500}
a{color:inherit;text-underline-offset:3px}.term{cursor:help;text-decoration-style:dotted}.fail{color:var(--fail)}
.maps{display:flex;gap:1rem}.maps figure{width:200px;min-width:0}#definition{position:fixed;inset:auto;margin:0;max-width:22rem;background:#fff;color:var(--ink);border:1px solid var(--line);border-radius:5px;padding:.75rem 1rem;font-size:.9rem}
polyline{fill:none;stroke:#8b8479;stroke-width:1.8}polyline.warn,circle.warn{stroke:var(--fail);stroke-width:3}circle.warn{fill:var(--fail)}.ref{stroke:#8b8479;stroke-dasharray:3 3}
pre{border:1px solid var(--line);padding:1rem;overflow:auto}dt{font-weight:600}dd{margin:0 0 .6rem}details{margin:1rem 0}img{display:block;max-width:100%}
"""


POPUP = """<aside id="definition" popover></aside><script>
const popup = document.getElementById('definition');
if (popup.showPopover) document.addEventListener('click', event => {
  const term = event.target.closest('a.term');
  if (!term) return;
  event.preventDefault();
  const rect = term.getBoundingClientRect();
  popup.textContent = term.title;
  popup.showPopover();
  popup.style.left = Math.max(8, Math.min(rect.left, innerWidth - popup.offsetWidth - 8)) + 'px';
  popup.style.top = Math.min(rect.bottom + 6, innerHeight - popup.offsetHeight - 8) + 'px';
});</script>"""


def h(value):
    return escape(str(value))


def num(value):
    """정수는 그대로, 나머지는 크기에 맞춰 소수 자리를 줄인다. 100 이상은 정수, 1 미만은 소수 넷째 자리까지다."""
    if isinstance(value, int):
        return f"{value:,}"
    size = abs(value)
    text = f"{value:,.{0 if size >= 100 else 1 if size >= 10 else 2 if size >= 1 else 4}f}"
    if "." in text:
        text = text.rstrip("0").rstrip(".")
    return "0" if text == "-0" else text


def badge(verdict):
    return f'<strong class="fail">{verdict}</strong>' if verdict == "실패" else f"<strong>{verdict}</strong>"


def table(title, heads, rows):
    def row(tag, cells):
        return "<tr>" + "".join(f"<{tag}>{cell}</{tag}>" for cell in cells) + "</tr>"

    return (
        f'<div class="scroll"><table aria-label="{title}"><thead>'
        + row("th", heads)
        + "</thead><tbody>"
        + "".join(row("td", cells) for cells in rows)
        + "</tbody></table></div>"
    )


def fold(summary, content):
    return f"<details><summary>{summary}</summary>{content}</details>"


def glossary():
    text = (Path(__file__).resolve().parents[1] / "GLOSSARY.md").read_text(encoding="utf-8")
    return dict(re.findall(r"^\*\*(.+?)\*\*:\n(.+)$", text, re.M))


def link_terms(body, terms, definitions):
    if not terms:
        return body
    ids = {term: i for i, term in enumerate(terms)}
    pattern = re.compile("|".join(re.escape(h(term)) for term in sorted(ids, key=len, reverse=True)))
    seen = set()

    def link(match):
        term = match.group()
        if term in seen:
            return term
        seen.add(term)
        return f'<a class="term" href="#term-{ids[term]}" title="{h(definitions[term])}">{term}</a>'

    parts = re.split(r"(<[^>]+>)", body)
    parts[::2] = [pattern.sub(link, part) for part in parts[::2]]
    entries = "".join(f'<dt id="term-{ids[t]}">{h(t)}</dt><dd>{h(definitions[t])}</dd>' for t in terms)
    return "".join(parts) + fold("용어", f"<dl>{entries}</dl>")


def layout_picture(e):
    zones = e["zones"]
    left = min(z["bounds"][0] for z in zones)
    right = max(z["bounds"][1] for z in zones)
    bottom = min(z["bounds"][2] for z in zones)
    top = max(z["bounds"][3] for z in zones)
    scale = 190 / max(right - left, top - bottom)
    shapes, legend = [], []
    for z in zones:
        x0, x1, y0, y1 = z["bounds"]
        x, y = (x0 - left) * scale, (top - y1) * scale
        w, height = (x1 - x0) * scale, (y1 - y0) * scale
        zone, count = f"구역 {z['id']}", num(z["entities"])
        shapes.append(f'<rect class="box" x="{x:g}" y="{y:g}" width="{w:g}" height="{height:g}"><title>{zone}: {count}</title></rect>')
        if w >= max(len(zone) * 10, len(count) * 11) + 8 and height >= 46:
            shapes.append(f'<text x="{x + 4:g}" y="{y + 16:g}">{zone}</text><text x="{x + 4:g}" y="{y + 37:g}" style="font-size:18px">{count}</text>')
        else:
            legend.append(f"{zone}: {count}")
    caption = f"{e['step']}단계 · {num(e['at'])}초"
    return (
        f'<figure><figcaption>{caption}</figcaption><svg viewBox="-1 -1 192 192" role="img" aria-label="{caption}">'
        + "".join(shapes)
        + "</svg><small>"
        + ", ".join(legend)
        + "</small></figure>",
        bool(legend),
    )


def layout_evidence(evidence, reasons):
    states = sorted((e for e in evidence if e["kind"] == "layout"), key=lambda e: e["at"])
    events = defaultdict(deque)
    for e in evidence:
        if e["kind"] == "event":
            events[e["step"], e["at"]].append(e)
    out, rows = "", []

    def event_name(e):
        return h(e["event"]) + (f" · 요청한 쪽: {h(e['requester'])}" if "requester" in e else "")

    if len(states) > 1:  # 바뀌지 않은 구역 배치는 측정 조건의 처음 구역 배치와 같은 말이다.
        pictures = [layout_picture(e) for e in states] if len(states) < 4 else []
        chosen = range(len(states))
        if not pictures or any(narrow for _, narrow in pictures):
            decisive = max((i for i, e in enumerate(states) if any(r["step"] == e["step"] for r in reasons)), default=len(states) - 1)
            chosen = sorted({0, decisive})
        shown = (pictures[i][0] if pictures else layout_picture(states[i])[0] for i in chosen)
        out = '<h2>구역 배치</h2><div class="maps">' + "".join(shown) + "</div>"
        totals = (num(sum(z["entities"] for z in states[i]["zones"])) for i in chosen)
        out += "<small>구역별 entity 수의 합: " + " → ".join(totals) + "</small>"
    for before, after in zip(states, states[1:]):
        old, new = ({z["id"] for z in e["zones"]} for e in (before, after))

        def ids(group):
            return ", ".join(str(i) for i in sorted(group)) or "—"

        n, t = after["step"], after["at"]
        group = events.get((n, t))
        event = group.popleft() if group else None
        rows.append(
            (
                t,
                [f"{n}단계 · {num(t)}초", event_name(event) if event else "구역 배치", f"구역 {ids(old - new)} → 구역 {ids(new - old)}", len(new)],
            )
        )
    rows.extend((t, [f"{n}단계 · {num(t)}초", event_name(e), "—", "—"]) for (n, t), group in events.items() for e in group)
    if rows:
        out += "<h2>사건</h2>" + table("사건", ["시각", "사건", "바뀐 구역", "구역 수"], (row for _, row in sorted(rows, key=lambda item: item[0])))
    return out


def timeline(e, criterion, title, window):
    pts = e["points"]
    ref = criterion["threshold"]
    low, high = min(ref, *(p[1] for p in pts)), max(ref, *(p[1] for p in pts))
    a, b = window

    def xy(p):
        return (45 + 510 * (p[0] - a) / (b - a or 1), 95 - 72 * (p[1] - low) / (high - low or 1))

    def line(points, cls):
        coords = " ".join(f"{x:.2f},{y:.2f}" for x, y in map(xy, points))
        return f'<polyline class="{cls}" points="{coords}"/>'

    marks = line(pts, "base")
    for bad, group in groupby(pts, key=lambda p: p[2]):
        if bad:
            segment = list(group)
            if len(segment) == 1:
                x, y = xy(segment[0])
                marks += f'<circle class="warn" cx="{x:g}" cy="{y:g}" r="3"/>'
            else:
                marks += line(segment, "warn")
    _, y = xy((a, ref))
    return (
        f"<h2>시간 흐름</h2><figure><figcaption>{e['step']}단계 · {title} · {h(e['criterion'])}</figcaption>"
        f'<svg role="img" aria-label="위반 구간은 굵은 선 또는 점" viewBox="0 0 650 125">'
        f'<text x="0" y="24">{num(high)}</text><text x="0" y="96">{num(low)}</text>'
        f'<path class="ref" d="M45,{y:g} H555"/><text x="559" y="{y + 4:g}">기준 {num(ref)}</text>{marks}'
        f'<text x="45" y="118">{num(a)}초</text><text x="555" y="118" text-anchor="end">{num(b)}초</text></svg></figure>'
    )

def step_chart(n, title, unit, points, window):
    """한 단계의 측정 구간 동안의 값. 가로축의 양끝이 측정 구간의 시작과 끝이고, 단위가 %면 세로축이 100까지 간다."""
    a, b = window
    caption = f"{n}단계 · {title}"
    if not points:
        return f"<figure><figcaption>{caption}</figcaption><small>측정 구간에 값이 없다</small></figure>"
    values = [v for _, v in points]
    low, high = min(0, *values), max(100 if unit == "%" else 0, *values)
    coords = " ".join(f"{45 + 510 * (t - a) / (b - a or 1):.2f},{95 - 72 * (v - low) / (high - low or 1):.2f}" for t, v in points)
    return (
        f'<figure><figcaption>{caption}</figcaption><svg role="img" aria-label="{caption}" viewBox="0 0 650 125">'
        f'<text x="0" y="24">{num(high)}</text><text x="0" y="96">{num(low)}</text>'
        f'<path class="ref" d="M45,23 V95 M555,23 V95"/><polyline points="{coords}"/>'
        f'<text x="45" y="118">측정 시작 {num(a)}초</text><text x="555" y="118" text-anchor="end">측정 끝 {num(b)}초</text></svg></figure>'
    )


def render(d, directory, definitions, events):
    run, steps, criteria, metrics = (d[k] for k in ("run", "steps", "criteria", "metrics"))
    answer = d["answer"]

    def label(m):
        parts = " · ".join(h(metrics[m][key]) for key in ("aggregation", "unit", "target") if metrics[m][key])
        return f"{h(m)} ({parts})"

    def window(n):
        if steps[n - 1]["window"] is None:
            return "—"
        a, b = steps[n - 1]["window"]
        return f"{n}단계 {num(a)}–{num(b)}초"

    def value(n, m):
        return quantity(steps[n - 1]["values"][m], m)

    def quantity(v, m):
        unit = metrics[m]["unit"]  # 한글 단위와 %는 숫자에 붙이고, ms나 MiB는 띄운다.
        return num(v) + (" " if unit[:1].isascii() and unit[:1].isalpha() else "") + h(unit)

    facts = []
    for r in answer["reasons"]:
        if "criterion" not in r:
            error = next(e for e in d["evidence"] if e["kind"] == "error" and e["step"] == r["step"])
            facts.append(f"{r['step']}단계 요청 시간 초과: {h(error['request'])}")
            continue
        n, name = r["step"], r["criterion"]
        c = criteria[name]
        m = c["metric"]
        fact = f"{n}단계 {h(name)}"
        if metrics[m]["expr"] == "elapsed > limit" and c["results"].get(str(n)) == "실패":
            s = steps[n - 1]
            fact += f" (대기 조건 미충족: {h(s['wait'])} · 제한 {num(s['limit'])}초)"
        elif str(n) in c["results"]:
            fact += f" ({h(metrics[m]['aggregation'])} {value(n, m)})"
        facts.append(fact)
    reasons = ", ".join(facts)
    boundary = []
    if d["kind"] == "capacity":
        last, first = answer["last_pass"], answer["first_failure"]
        judged = all("criterion" in r for r in answer["reasons"])
        if last is None:
            headline = "최대 수량 판정 불가"
        else:
            count = num(steps[last - 1]["quantity"])
            headline = f"최대 수량 {count}" if first and judged else f"{count}까지 통과, 최대 수량 미확정"
        lead = f"<strong>{headline}</strong>"
        if judged:
            reasons += " 위반." if first else " 통과."
        boundary = [(n, title) for n, title in [(last, "마지막 통과"), (first, "첫 위반" if judged else "요청 시간 초과")] if n]
    else:
        lead = badge(answer["verdict"])
        reasons += "."
    meta = " · ".join(h(run[k]) for k in ("limits", "initial", "spawn"))
    body = (
        f'<p class="meta">x2 부하 테스트 리포트 · {h(run["name"])} · {h(run["start"])} · 실행 시간 {num(run["duration"])}초</p>'
        f"<p>{h(d['question'])}</p><h1>{lead}</h1><p>{reasons}</p>"
        f'<p class="meta">측정 조건: 커밋 {h(run["commit"])} · VM {h(run["vm"])} · {meta}</p>'
    )
    evidence = layout_evidence(d["evidence"], answer["reasons"])
    for e in d["evidence"]:
        if e["kind"] == "series":
            c = criteria[e["criterion"]]
            evidence += timeline(e, c, label(c["metric"]), steps[e["step"] - 1]["window"])
        if e["kind"] == "timeout":
            s = steps[e["step"] - 1]
            evidence += (
                f"<h2>멈춘 단계</h2><p>{e['step']}단계 · {num(e['at'])}초 · {h(e['criterion'])}</p>"
                f"<p>요청: {h(s['request'] or '없음')} · 대기 조건: {h(s['wait'])} · 시간 제한 {num(s['limit'])}초</p>"
                f"<pre>{h(e['log'])}</pre>"
            )
    rows = []
    for name, c in criteria.items():
        m = c["metric"]
        description = f"{label(m)} {h(c['op'])} {quantity(c['threshold'], m)}"

        def result(n):
            if str(n) not in c["results"]:
                return "—"
            verdict = c["results"][str(n)]
            suffix = "" if verdict == "통과" else " " + verdict
            return f"{window(n)}: {value(n, m)}{suffix}"

        if boundary:
            measured = [result(n) for n, _ in boundary]
        elif c.get("event") and c["event"] not in events:
            measured = [f"{h(c['event'])}이 일어나지 않음"]
        else:
            judged_steps = [int(n) for n in c["results"]]
            same = set(c["results"].values()) == {"통과"} and len({steps[n - 1]["values"][m] for n in judged_steps}) == 1
            if len(judged_steps) > 3 and same:  # 값이 같은 통과가 줄줄이 이어지면 한 줄로 줄인다.
                measured = [f"{len(judged_steps)}개 단계 모두 {value(judged_steps[0], m)}"]
            else:
                measured = ["<br>".join(result(n) for n in judged_steps)]
        rows.append([h(name), description, *measured, badge(c["verdict"])])
    columns = []
    for n, title in boundary:
        count = steps[n - 1]["quantity"]
        measured = "수량 미측정" if count is None else f"{num(count)}개"
        columns.append(f"{n}단계 · {title}<br>{measured}")
    body += "<h2>판정</h2>" + table("판정 기준", ["판정 기준", "대상과 기준값", *(columns or ["측정값"]), "기준 판정"], rows) + evidence
    heads = ["단계", "요청", "대기 조건", "걸린 시간 / 제한", "측정 구간", "단계 판정"]
    steps_table = table(
        "단계",
        heads,
        (
            [
                n,
                h(s["request"] or "없음"),
                h(s["wait"]),
                (num(s["elapsed"]) + "초" if s["elapsed"] is not None else "—") + f" / {num(s['limit'])}초",
                window(n),
                badge(s["verdict"]),
            ]
            for n, s in enumerate(steps, 1)
        ),
    )
    body += fold("단계", steps_table)
    pictures = defaultdict(str)  # 단계 번호 → 그 단계의 캡처와 그래프
    for p in d["files"]:
        if (m := re.fullmatch(r"captures/([0-9]+)-(.+)\.png", p)) and (directory / p).exists():
            pictures[int(m[1])] += f'<figure><img src="./{quote(p)}" alt="{m[1]}단계 {h(m[2])}"><figcaption>{m[1]}단계 · {h(m[2])}</figcaption></figure>'
    for n, s in enumerate(steps, 1):
        for m, points in s.get("series", {}).items():
            pictures[n] += step_chart(n, label(m), metrics[m]["unit"], points, s["window"])
    if pictures:
        body += fold("단계 · 캡처와 그래프", "".join(pictures[n] for n in sorted(pictures)))
    links = [f'<a href="./{quote(p)}">{h(p)}</a>' for p in d["files"] if (directory / p).exists()]
    if links:
        body += "<h2>원본</h2>" + " · ".join(links)
    body = link_terms(body, d["terms"], definitions)
    return f'<!doctype html><html lang="ko"><meta charset="utf-8"><title>{h(run["name"])}</title><style>{CSS}</style><main>{body}</main>{POPUP}</html>'


def report(directory):
    try:
        data = json.loads((directory / "run.json").read_text(encoding="utf-8"))
    except (UnicodeError, json.JSONDecodeError) as e:
        raise ValueError(f"run.json: {e}") from None
    definitions = glossary()
    events = validate(data, definitions)
    page = render(data, directory, definitions, events)
    (directory / "report.html").write_bytes(page.encode("utf-8"))


def run(args):
    import runner  # report만 쓸 때는 실행기를 읽지 않는다.

    directory, passed = runner.run(args)
    report(directory)
    print(directory / "report.html")
    if args.record:
        print(annotate(directory))
    return passed


def main():
    parser = argparse.ArgumentParser()
    subcommands = parser.add_subparsers(required=True)
    cmd = subcommands.add_parser("report")
    cmd.add_argument("directory", type=Path, metavar="실행디렉터리")
    cmd.set_defaults(action=lambda args: report(args.directory))
    cmd = subcommands.add_parser("annotate", help="captions.toml의 자막과 멈춤을 녹화에 입혀 annotated.mp4를 만든다")
    cmd.add_argument("directory", type=Path, metavar="실행디렉터리")
    cmd.set_defaults(action=lambda args: print(annotate(args.directory)))
    cmd = subcommands.add_parser("run")
    cmd.add_argument("scenario", type=Path, metavar="시나리오파일")
    cmd.add_argument(
        "--client",
        default=Path(__file__).resolve().parents[1] / "client/x2-visualizer/Build/x2.app/Contents/MacOS/x2-visualizer",
        metavar="클라이언트 실행 파일",
    )
    cmd.add_argument("--control", type=int, default=9010, metavar="클라이언트 HTTP 입구 포트")
    cmd.add_argument("--record", action="store_true", help="실행 화면을 녹화 recording.mp4로 남긴다")
    cmd.add_argument(
        "--rmem-max",
        type=int,
        default=4194304,
        metavar="바이트",
        help="VM의 net.core.rmem_max. 서버의 UDP 수신 버퍼는 이 값의 두 배와 4 MiB 가운데 작은 것이다. 기본값은 배포 호스트와 같다",
    )
    cmd.set_defaults(action=run)
    args = parser.parse_args()
    try:
        passed = args.action(args)
    except (ValueError, OSError) as e:
        parser.exit(1, f"{parser.prog}: {e}\n")
    parser.exit(passed is False)  # 판정이 실패인 실행은 리포트를 쓰고 1로 끝난다.


if __name__ == "__main__":
    main()
