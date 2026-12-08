#!/usr/bin/env python3
"""PROTOTYPE(X2-176): 가짜 데이터로 부하 테스트 리포트 안 셋을 만든다. 실제 측정값이 아니다.

    python3 loadtest/prototype/report.py   →   loadtest/prototype/out/{s1-pass,s1-fail,s2}.html

FHD(1920×1080) 브라우저 한 화면에 맞춘다. 차례는 결론과 측정 조건 → 근거와 판정(나란히) → 단계 → 원본이다. 근거만 장마다 다르다.
시간 흐름은 판정 기준을 어긴 지표만 싣는다.

용어는 루트 GLOSSARY.md에서 읽는다. 용어집에 없는 말을 용어로 쓰면 KeyError로 끝난다.
색과 타이포는 warm paper 토큰을 그대로 옮겼다. 아래 가운데 떠 있는 검은 띠는 안을 넘겨 보는 단추이고 리포트의 일부가 아니다.
"""
import random
import re
from pathlib import Path

HERE = Path(__file__).parent
GLOSSARY = dict(re.findall(r"\*\*(.+?)\*\*:\n(.+)\n", (HERE / "../../GLOSSARY.md").read_text()))
CASES = [("s1-pass", "시나리오 1 통과"), ("s1-fail", "시나리오 1 실패"), ("s2", "시나리오 2")]
random.seed(7)


class Terms:
    """리포트 한 장이 쓴 용어. 처음 나온 자리에만 설명을 걸고, 쓴 차례대로 '용어' 절에 싣는다."""

    def __init__(self):
        self.used = []

    def __call__(self, term, text=None):
        GLOSSARY[term]
        if term in self.used:
            return text or term
        self.used.append(term)
        return f'<a class="term" href="#t{len(self.used) - 1}">{text or term}</a>'

    def section(self):
        code = lambda s: re.sub(r"`(.+?)`", r"<code>\1</code>", s)
        items = "".join(f'<dt id="t{i}">{t}</dt><dd>{code(GLOSSARY[t])}</dd>' for i, t in enumerate(self.used))
        return f"<details><summary>이 리포트의 용어</summary><dl>{items}</dl></details>"


# ── 그림 ──────────────────────────────────────────────────────────────────────


def layouts(states):
    """구역 배치를 같은 크기의 월드 네모로 나란히 그린다. states: [(때, 사이의 사건, [(구역 번호, (x0, x1, y0, y1), 구역별 entity 수)])]."""
    S, GAP = 200, 140  # 네모 한 변, 네모 사이
    s = []
    for i, (when, event, zones) in enumerate(states):
        ox = i * (S + GAP)
        s.append(f'<text x="{ox}" y="12">{when}</text>')
        for zone, (x0, x1, y0, y1), count in zones:
            x, y = ox + x0 / 1000 * S, 24 + (1000 - y1) / 1000 * S  # 월드의 y는 위로 자란다
            s.append(f'<rect class="box" x="{x:.1f}" y="{y:.1f}" width="{(x1 - x0) / 1000 * S:.1f}" height="{(y1 - y0) / 1000 * S:.1f}"/>')
            s.append(f'<text x="{x + 10:.1f}" y="{y + 22:.1f}">구역 {zone}</text><text class="big" x="{x + 10:.1f}" y="{y + 50:.1f}">{count:,}</text>')
        if event:
            ax = ox - GAP + 20
            s.append(f'<line class="event" x1="{ax}" x2="{ax + GAP - 40}" y1="{24 + S / 2}" y2="{24 + S / 2}"/>')
            s.append(f'<polyline class="event" points="{ax + GAP - 47},{19 + S / 2} {ax + GAP - 40},{24 + S / 2} {ax + GAP - 47},{29 + S / 2}"/>')
            s.append(f'<text x="{ox - GAP / 2}" y="{14 + S / 2}" text-anchor="middle">{event}</text>')
    width = len(states) * S + (len(states) - 1) * GAP
    return f'<svg viewBox="0 0 {width} {S + 26}" style="max-width:{width}px">{"".join(s)}</svg>'


W, L, R, PH = 704, 44, 78, 84  # 너비, 눈금 자리, 선 끝에 붙이는 이름 자리, 차트 하나의 높이


def plot(spans, t0, dur, title, lo, hi, ticks, pts, fmt, ref, bad, last=False):
    """단계 띠 아래에 놓는 시계열 하나. spans: [(단계 번호, 시작, 끝)], t0: 가로축 눈금에 더할 시각."""
    X = lambda t: L + t / dur * (W - L - R)
    Y = lambda v: 6 + PH - (min(max(v, lo), hi) - lo) / (hi - lo) * PH
    line = lambda ps: " ".join(f"{X(t):.1f},{Y(v):.1f}" for t, v in ps)
    s = []
    for v in ticks:
        s.append(f'<line class="grid" x1="{L}" x2="{W - R}" y1="{Y(v):.1f}" y2="{Y(v):.1f}"/><text x="{L - 6}" y="{Y(v) + 4:.1f}" text-anchor="end">{fmt(v)}</text>')
    for n, a, b in spans:
        s.append(f'<line class="grid" x1="{X(a):.1f}" x2="{X(a):.1f}" y1="6" y2="{6 + PH}"/><text x="{X((a + b) / 2):.1f}" y="2" text-anchor="middle">{n}단계</text>')
    s.append(f'<line class="ref" x1="{L}" x2="{W - R}" y1="{Y(ref[0]):.1f}" y2="{Y(ref[0]):.1f}"/><text x="{W - R + 6}" y="{Y(ref[0]) + 4:.1f}">{ref[1]}</text>')
    s.append(f'<polyline class="base" points="{line(pts)}"/>')
    over = [p for p in pts if bad(p[1])]
    if over:
        s.append(f'<polyline class="warn" points="{line(over)}"/>')
    height = PH + 12
    if last:
        height += 16
        s += [f'<text x="{X(t):.1f}" y="{PH + 24}" text-anchor="middle">{t + t0}</text>' for t in range(0, dur + 1, 10)]
        s.append(f'<text x="{W - R + 18}" y="{PH + 24}">초</text>')
    return f'<p class="pt">{title}</p><svg viewBox="0 -10 {W} {height + 10}" style="max-width:{W}px">{"".join(s)}</svg>'


def table(head, rows, num=()):
    cell = lambda tag, i, c: f'<{tag}{" class=num" if i in num else ""}>{c}</{tag}>'
    body = "".join(f'<tr class="{cls}">' + "".join(cell("td", i, c) for i, c in enumerate(cells)) + "</tr>" for cls, cells in rows)
    head = f'<thead><tr>{"".join(cell("th", i, c) for i, c in enumerate(head))}</tr></thead>' if any(head) else ""
    return f'<div class="scroll"><table>{head}<tbody>{body}</tbody></table></div>'


VERDICT = {
    "통과": '<span class="pass">통과</span>',
    "실패": '<span class="fail">실패</span>',
    "판정 불가": '<span class="skip">판정 불가</span>',
    None: '<span class="skip">실행 안 됨</span>',
}
CONDITIONS = "커밋 <code>a1b2c3d</code> · VM 4 CPU, 2 GiB · node마다 CPU 1, 메모리 32 MiB"

# ── 시나리오 1 ─────────────────────────────────────────────────────────────────


def cols(left, right):
    """FHD 화면에서 근거와 판정을 나란히 놓는다."""
    return f'<div class="cols"><section>{left}</section><section>{right}</section></div>'


def scenario1(fail):
    T = Terms()
    steps = [
        {"n": 1, "request": "전체 맵 켜기", "cond": "구역 수 = 1", "waited": 1.2, "limit": 30, "span": (0, 4.6), "verdict": "통과"},
        {"n": 2, "request": "NPC 200 spawn", "cond": "전체 entity 수 = 224", "waited": 2.1, "limit": 30, "span": (4.6, 14), "verdict": "통과"},
        {"n": 3, "request": "구역 0 분할", "cond": "구역 수 = 2", "waited": 3.4, "limit": 60, "span": (14, 28), "verdict": "통과"},
        {"n": 4, "request": "없음", "cond": "대기 node 수 = 2", "waited": 8.2, "limit": 60, "span": (28, 40), "verdict": "통과"},
        {"n": 5, "request": "구역 1과 2 병합", "cond": "구역 수 = 1", "waited": 2.9, "limit": 60, "span": (40, 56), "verdict": "통과"},
    ]
    measured = {1: (24, "0%", "1.8 ms", "0.996", 0), 2: (224, "0%", "7.9 ms", "0.998", 0), 3: (224, "0%", "16.4 ms", "0.992", 0), 4: (224, "0%", "5.0 ms", "0.997", 0), 5: (224, "0%", "20.1 ms", "0.993", 0)}
    if fail:
        steps[2].update(waited=60.0, span=(14, 74), verdict="실패")
        measured[3] = (224, "0%", "8.2 ms", "0.996", 0)
        for st in steps[3:]:
            del st["span"]
            st.update(verdict=None, waited=None)

    if fail:
        lead = f'<strong class="fail">실패.</strong> 3단계의 {T("분할")} 요청을 hub가 거절했다. 분할에는 {T("대기 node")}가 둘 필요한데 하나뿐이었다.'
        evidence = (
            '<figure><p class="pt">3단계 요청 앞뒤 2초의 로그</p>'
            "<pre>13.71  node-2  exited with code 137\n14.02  hub     split zone 0 requested\n14.02  hub     request rejected: standby nodes 1, need 2</pre>"
            + table(
                ["", ""],
                [
                    ("", ["요청", "<code>POST /split?zone=0</code>"]),
                    ("", [T("대기 조건"), "<code>구역 수 = 2</code>. 마지막으로 읽은 값은 구역 수 1, 대기 node 수 1"]),
                    ("", ["끝난 때", "시간 제한 60초를 넘겨 74초에 끝났다. 4단계와 5단계는 실행하지 않았다"]),
                ],
            )
            + "</figure>"
        )
        criteria = [
            ("", ["모든 단계의 대기 조건이 시간 제한 안에 참이 된다", "3단계에서 60초를 넘김", VERDICT["실패"]]),
            ("", [f'분할과 {T("병합")} 동안 2를 넘은 {T("tick 공백")}이 없다', "분할이 일어나지 않음", VERDICT["판정 불가"]]),
            ("", [f'{T("구역별 entity 수")}의 합이 바뀌지 않는다', "분할이 일어나지 않음", VERDICT["판정 불가"]]),
        ]
        observed = [
            ("", [T("예산을 넘긴 tick"), "0%", "실행이 끝날 때까지"]),
            ("", [T("받아들인 Update의 비율"), "최저 0.996", "3단계"]),
        ]
    else:
        lead = f'<strong class="pass">통과.</strong> {T("분할")}과 {T("병합")}을 마쳤다. 그동안 2를 넘은 {T("tick 공백")}이 없었고 {T("구역별 entity 수")}의 합은 224 그대로였다.'
        world = (0, 1000, 0, 1000)
        evidence = (
            "<figure>"
            + layouts(
                [
                    ("분할 직전", None, [(0, world, 224)]),
                    ("분할 후", "분할 · 17.4초", [(1, (0, 530, 0, 1000), 118), (2, (530, 1000, 0, 1000), 106)]),
                    ("병합 후", "병합 · 42.9초", [(3, world, 224)]),
                ]
            )
            + "<figcaption>네모는 월드, 안의 큰 숫자는 구역별 entity 수다. 합은 224 → 224 → 224.</figcaption></figure>"
        )
        criteria = [
            ("", ["모든 단계의 대기 조건이 시간 제한 안에 참이 된다", "5단계 모두", VERDICT["통과"]]),
            ("", ["분할과 병합 동안 2를 넘은 tick 공백이 없다", "0회", VERDICT["통과"]]),
            ("", ["구역별 entity 수의 합이 바뀌지 않는다", "224 → 224 → 224", VERDICT["통과"]]),
        ]
        observed = [
            ("", [T("예산을 넘긴 tick"), "0%", "실행 전체"]),
            ("", [T("받아들인 Update의 비율"), "최저 0.992", "3단계, 분할 직후"]),
            ("", [f'{T("sim tick 처리 시간")} p99', "최고 20.1 ms", f'5단계, 병합 직후. {T("sim tick 예산")}은 50 ms'],),
        ]

    wait = lambda st: "" if st["waited"] is None else f'{st["waited"]:.1f}초 / {st["limit"]}초'
    rows = []
    for st in steps:
        ran = "span" in st
        values = [f'<span class="nw">{st["span"][0]:g}–{st["span"][1]:g}초</span>', *measured[st["n"]][:4], f'{measured[st["n"]][4]}회'] if ran else [""] * 6
        rows.append(("" if ran else "skipped", [st["n"], st["request"], f'<code>{st["cond"]}</code>', wait(st), *values, VERDICT[st["verdict"]]]))
    body = (
        f'<p class="lead">{lead}</p>'
        + f'<p class="meta">{T("측정 조건")}: {CONDITIONS} · 구역 하나에서 시작 · NPC 200을 16곳에 나눠 spawn</p>'
        + cols(
            f'<h2>{"멈춘 단계" if fail else "구역 배치"}</h2>' + evidence,
            "<h2>판정</h2>" + table([T("판정 기준"), "측정값", T("판정")], criteria) + '<p class="pt">참고 관측 · 판정에 쓰지 않는다</p>' + table(["", "", ""], observed),
        )
        + "<h2>단계</h2>"
        + table(
            ["단계", "요청", T("대기 조건"), "걸린 시간 / 제한", T("측정 구간"), T("전체 entity 수"), "예산을 넘긴 tick", "sim tick 처리 시간 p99", "받아들인 Update의 비율 (최저)", "2를 넘은 tick 공백", "판정"],
            rows,
            num=(3, 5, 6, 7, 8, 9),
        )
    )
    return "시나리오 1: 분할과 병합", f'{74 if fail else 56}초', body, T


# ── 시나리오 2 ─────────────────────────────────────────────────────────────────


def scenario2():
    T = Terms()
    STEP, N = 30, 8
    count = lambda k: 24 + 200 * k
    p99_of = lambda n: 0.8 + 0.028 * n + (n / count(N)) ** 6 * 12
    cpu = {"node": lambda n: min(1, p99_of(n) / 50 * 0.86), "hub": lambda n: 0.01 + n * 5e-5, "gw": lambda n: 0.02 + n * 9e-5}
    frame = lambda n: 2.1 + n * 0.0029
    ratio_of = lambda k: [1, 1, 1, 1, 1, 1, 0.999, 0.981][k - 1]
    over_of = lambda k: 0.041 if k == N else 0
    pct = lambda v: f"{v:.0%}"
    bad = lambda text, is_bad: f'<span class="fail">{text}</span>' if is_bad else text
    top, stop = count(N - 1), count(N)

    pair = lambda f: [f(N - 1), f(N)]
    criteria = [
        ("", [f'{T("예산을 넘긴 tick")}: 0%', "0%", bad(f"{over_of(N):.1%}", True)]),
        ("", [f'{T("받아들인 Update의 비율")}: 0.99 이상', f"{ratio_of(N - 1):.3f}", bad(f"{ratio_of(N):.3f}", True)]),
    ]
    observed = [
        ("", [f'{T("sim tick 처리 시간")} p99', *pair(lambda k: f"{p99_of(count(k)):.1f} ms")]),
        ("", ["node CPU", *pair(lambda k: pct(cpu["node"](count(k))))]),
        ("", ["hub CPU", *pair(lambda k: pct(cpu["hub"](count(k))))]),
        ("", ["gw CPU", *pair(lambda k: pct(cpu["gw"](count(k))))]),
        ("", [f'클라이언트의 {T("frame 시간")} 평균', *pair(lambda k: f"{frame(count(k)):.1f} ms")]),
    ]
    columns = ["", f"7단계 · {top:,} · 마지막 통과", f"8단계 · {stop:,} · 첫 위반"]

    # 위반한 지표의 시간 흐름: 7단계와 8단계
    noisy = lambda v, s: v + random.gauss(0, s)
    at = lambda t: N - 1 if t < STEP else N
    ticks = [i / 2 for i in range(2 * 2 * STEP + 1)]
    spans = [(N - 1, 0, STEP), (N, STEP, 2 * STEP)]
    ratios = [(t, min(1.004, noisy(ratio_of(at(t)), 0.0015))) for t in ticks]
    durations = [(t, noisy(p99_of(count(at(t))), 0.8)) for t in ticks]
    detail = (
        "<figure>"
        + plot(spans, (N - 2) * STEP, 2 * STEP, "받아들인 Update의 비율", 0.95, 1.01, [0.96, 0.98, 1.0], ratios, lambda v: f"{v:.2f}", (0.99, "판정 기준"), lambda v: v < 0.99)
        + plot(spans, (N - 2) * STEP, 2 * STEP, "sim tick 처리 시간 p99 · ms", 0, 100, [0, 50, 100], durations, lambda v: f"{v:g}", (50, "sim tick 예산"), lambda v: v > 50, last=True)
        + "<figcaption>가로축은 실행을 시작한 뒤의 시간이다. 판정 기준을 어긴 구간은 선 색이 다르다.</figcaption></figure>"
    )

    rows = []
    for k in range(1, N + 1):
        n = count(k)
        bar = f'<span class="nw"><span class="bar"><i class="{"warn" if p99_of(n) > 50 else "base"}" style="width:{p99_of(n) / 80:.1%}"></i></span>{p99_of(n):.1f} ms</span>'
        verdict = VERDICT["실패" if k == N else "통과"]
        rows.append(("", [k, f"{n:,}", bad(f"{over_of(k):.1%}", over_of(k)) if over_of(k) else "0%", bad(f"{ratio_of(k):.3f}", ratio_of(k) < 0.99), bar, pct(cpu["node"](n)), pct(cpu["hub"](n)), pct(cpu["gw"](n)), f"{frame(n):.1f} ms", verdict]))
    body = (
        f'<p class="lead"><strong class="pass">{T("최대 수량")} {top:,}.</strong> 다음 단계인 {stop:,}에서 {T("판정 기준")} 둘을 어겨 멈췄다.</p>'
        + f'<p class="meta">{T("측정 조건")}: {CONDITIONS} · 구역 하나, node 하나 · 단계마다 NPC 200을 16곳에 나눠 spawn · 단계 하나는 30초, {T("측정 구간")}은 spawn이 끝난 뒤 25초</p>'
        + cols(
            "<h2>판정</h2>"
            + table(columns, [*criteria, ("group", ["참고 관측 · 판정에 쓰지 않는다", "", ""]), *observed], num=(1, 2))
            + '<p class="meta">첫 위반 단계에서 node의 CPU가 100%였다. hub와 gw의 CPU, 클라이언트의 frame 시간은 두 단계 사이에 거의 그대로다.</p>',
            f"<h2>{N}단계의 시간 흐름</h2>" + detail,
        )
        + "<h2>단계</h2>"
        + f'<p>단계마다 {T("대기 조건")} <code>전체 entity 수 = 이전 값 + 200</code>이 시간 제한 30초 안에 참이 됐다.</p>'
        + table(
            ["단계", T("전체 entity 수"), "예산을 넘긴 tick", "받아들인 Update의 비율", "sim tick 처리 시간 p99", "node CPU", "hub CPU", "gw CPU", "frame 시간", T("판정")],
            rows,
            num=(1, 2, 3, 5, 6, 7, 8),
        )
    )
    return "시나리오 2: node 하나의 최대 수량", "4분", body, T


# ── 지면 ──────────────────────────────────────────────────────────────────────

CSS = """
:root{--background:#f9f7f2;--surface:#f2eee6;--muted:#eae5db;--border:#e3ddd2;--foreground:#23211e;--foreground-muted:#6c675e;--accent:#2f5d50;
--chart-accent:#2f5d50;--chart-base:#8b8479;--chart-muted:#cfc8bc;--chart-warn:#9b5a3b;--line:#756f65;--box:#c5bdb0;--hair:color-mix(in srgb,var(--border) 60%,transparent)}
*{box-sizing:border-box}
body{margin:0;background:var(--background);color:var(--foreground);font-family:"Pretendard Variable",Pretendard,-apple-system,BlinkMacSystemFont,"Apple SD Gothic Neo","Noto Sans KR",sans-serif;
font-size:1.03rem;line-height:1.88;letter-spacing:-.015em;word-break:keep-all;overflow-wrap:break-word;-webkit-font-smoothing:antialiased}
main{max-width:100rem;margin:0 auto;padding:2.5rem 3rem 6rem}
main>p.lead,main>h1{max-width:64rem}
.cols{display:grid;grid-template-columns:minmax(0,7fr) minmax(0,5fr);gap:4rem;align-items:start}
.cols h2+figure{margin-top:0}
h1{font-size:1.6rem;line-height:1.35;font-weight:600;margin:.25rem 0 1.5rem}
h2{font-size:1.35rem;font-weight:600;margin:2.5rem 0 .75rem}
p{margin:0 0 1rem}
strong{font-weight:600}
.lead{font-size:1.125rem}
.meta,figcaption,.pt{font-size:.8125rem;line-height:1.54}
.meta,figcaption{color:var(--foreground-muted)}
.pt{margin:1.5rem 0 .25rem}
code,pre,.mono{font-family:"JetBrains Mono","D2Coding",ui-monospace,SFMono-Regular,Menlo,monospace}
code,.mono{font-size:.875em}
code{background:color-mix(in srgb,var(--muted) 85%,transparent);padding:0 .25rem;border-radius:2px}
pre{background:var(--surface);border:1px solid var(--hair);padding:.75rem 1rem;overflow-x:auto;font-size:.8125rem;line-height:1.6;margin:0 0 1rem}
.pass{color:var(--accent)}.fail{color:var(--chart-warn)}.skip,tr.skipped{color:var(--foreground-muted)}
a{color:inherit;text-decoration:underline;text-decoration-thickness:1px;text-underline-offset:5px;text-decoration-color:color-mix(in srgb,var(--foreground-muted) 75%,transparent)}
a:hover{color:var(--accent);text-decoration-color:var(--accent)}
a.term{text-decoration-color:var(--chart-muted);cursor:help}
.scroll{overflow-x:auto;margin:0 0 1.5rem}
table{width:100%;border-collapse:collapse;font-size:.875rem;line-height:1.5}
th{font-weight:500;color:var(--foreground-muted);text-align:left;vertical-align:bottom}
th,td{padding:.5rem .75rem .5rem 0;border-bottom:1px solid var(--hair);font-variant-numeric:tabular-nums}
th:last-child,td:last-child{padding-right:0}
.num{text-align:right}td.num,.nw{white-space:nowrap}
tr.group td{font-size:.8125rem;padding-top:1.5rem}
.bar{display:inline-block;width:6rem;height:.6rem;margin-right:.75rem;vertical-align:baseline}
.bar i{display:block;height:100%}.bar i.base{background:var(--chart-base)}.bar i.warn{background:var(--chart-warn)}
figure{margin:1.5rem 0;border-top:1px solid var(--hair);padding-top:1rem}
figure .scroll{margin:0}
figcaption{margin-top:.75rem}
svg{display:block;width:100%;height:auto;overflow:visible}
svg text{font-size:12px;fill:var(--foreground-muted);font-variant-numeric:tabular-nums}
svg text.big{font-size:20px;fill:var(--foreground)}
.box{fill:none;stroke:var(--line)}
polyline{fill:none;stroke-width:1.6;stroke-linejoin:round}
.base{stroke:var(--chart-base)}polyline.warn{stroke:var(--chart-warn);stroke-width:2.4}
.grid{stroke:var(--border)}.event{stroke:var(--line);fill:none}.ref{stroke:var(--chart-base);stroke-dasharray:2 3}
details{margin:0 0 1.5rem}
summary{font-size:.875rem;color:var(--foreground-muted);cursor:pointer}
details figure{border-top:0}
dl{font-size:.9375rem;line-height:1.6;margin:0;max-width:44rem}dt{margin-top:1rem}dd{margin:0;color:var(--foreground-muted)}
#pop{display:none;position:absolute;z-index:5;max-width:22rem;background:var(--background);border:1px solid var(--box);border-radius:6px;padding:.75rem 1rem;font-size:.875rem;line-height:1.6}
#pop b{display:block;font-weight:600}
.proto{position:fixed;bottom:1rem;left:50%;transform:translateX(-50%);display:flex;gap:1.25rem;background:#111;color:#fff;border-radius:999px;padding:.45rem 1.25rem;font:13px/1.4 system-ui;box-shadow:0 2px 12px rgba(0,0,0,.4);white-space:nowrap}
.proto a{color:#fff;text-decoration:none;opacity:.55}.proto a.on{opacity:1;font-weight:600}
@media print{.proto{display:none}}
"""

JS = """
const pop = document.getElementById('pop');
document.addEventListener('click', e => {
  const a = e.target.closest('a.term');
  if (!a) { pop.style.display = 'none'; return; }
  e.preventDefault();
  const dt = document.querySelector(a.getAttribute('href'));
  pop.innerHTML = '<b>' + dt.textContent + '</b>' + dt.nextElementSibling.innerHTML;
  pop.style.display = 'block';
  const r = a.getBoundingClientRect();
  pop.style.left = Math.max(8, Math.min(r.left, innerWidth - pop.offsetWidth - 8)) + scrollX + 'px';
  pop.style.top = r.bottom + scrollY + 6 + 'px';
});
document.addEventListener('keydown', e => {
  if (e.key === 'Escape') pop.style.display = 'none';
  const go = document.querySelector(e.key === 'ArrowLeft' ? '.proto a.prev' : e.key === 'ArrowRight' ? '.proto a.next' : null);
  if (go) location.href = go.href;
});
"""


def page(index, title, took, body, T):
    links = "".join(
        f'<a class="{"on" if i == index else "prev" if i == (index - 1) % len(CASES) else "next"}" href="{name}.html">{label}</a>' for i, (name, label) in enumerate(CASES)
    )
    return (
        f'<!doctype html><html lang="ko"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title><style>{CSS}</style>'
        f'<main><p class="meta">x2 부하 테스트 리포트 · <span class="mono">2026.12.08 14:02</span> · 실행 시간 {took} · 가짜 데이터</p><h1>{title}</h1>{body}'
        '<h2>원본</h2><p><a href="steps.jsonl">steps.jsonl</a> · <a href="metrics.json">metrics.json</a> · <a href="logs/">logs/</a> · <a href="recording.mp4">recording.mp4</a></p>'
        f'{T.section()}</main><div id="pop"></div><nav class="proto">{links}</nav><script>{JS}</script></html>'
    )


out = HERE / "out"
out.mkdir(exist_ok=True)
for i, build in enumerate([lambda: scenario1(False), lambda: scenario1(True), scenario2]):
    (out / f"{CASES[i][0]}.html").write_text(page(i, *build()))
    print(out / f"{CASES[i][0]}.html")
