"""시나리오 파일(TOML)을 읽어 부하 시험 환경에서 실행하고 실행 디렉터리에 원본과 실행 요약을 남긴다.

시나리오 파일의 꼴 · 예는 scenarios/*.toml이다.
• name, question, kind, terms, [run]의 limits·initial·spawn은 실행 요약에 그대로 싣는다.
• [metrics.지표명]의 expr은 PromQL이다. 대기 조건은 expr을 그때의 값으로 읽고, 측정값은
  $window를 측정 구간의 길이(요청 직전의 표본이 들도록 2초 더한 값)로 바꿔 구간의 끝에서 읽는다. expr이 "elapsed > limit"이면
  Prometheus가 아니라 실행기가 그 단계의 대기 조건이 시간 제한을 넘겼는지(0 또는 1)를 넣는다.
• [criteria.기준명]은 metric·op·threshold와 선택 steps(판정할 단계 번호, 없으면 실행한 모든 단계),
  선택 event다. event가 있는 기준은 그 사건이 일어나지 않으면 판정 불가다.
• [[steps]]의 request는 "map on", "spawn N", "split 구역", "merge 구역 구역" 가운데 하나이거나 없다.
  spawn은 월드를 4×4로 나눈 칸의 중심 16곳에 나눠 한다. 한 지점에 몰면 분할 선이 무리 가운데를 지난다.
  wait는 "지표명 비교 값"이고 값은 수이거나 "이전 값 + N"(단계를 시작할 때의 값 기준)이다.
  hold는 대기 조건이 참이 된 뒤 더 재는 초다. 분할 직후 솟는 값이 측정 구간에 들게 한다.
  measure는 "단계 전체"뿐이다. 측정 구간은 요청을 보낸 때부터 hold가 끝난 때까지다.
"""

from datetime import datetime
import json
import math
import operator
from pathlib import Path
import re
import subprocess
import time
import tomllib
from urllib.error import HTTPError, URLError
from urllib.parse import urlencode
from urllib.request import Request, urlopen

REPO = Path(__file__).resolve().parents[1]
COMPOSE = ["docker", "compose", "-f", str(REPO / "loadtest/compose.yaml")]
PROMETHEUS = "http://127.0.0.1:9090/api/v1/"
OPS = {"=": operator.eq, "!=": operator.ne, "<": operator.lt, "<=": operator.le, ">": operator.gt, ">=": operator.ge}
TIMEOUT = "elapsed > limit"
EVENTS = {"split": "분할", "merge": "병합"}
READY = 60  # 환경과 클라이언트가 뜨기를 기다리는 초


def prometheus(path, **params):
    with urlopen(PROMETHEUS + path + "?" + urlencode(params), timeout=5) as r:
        return json.load(r)["data"]["result"]


def instant(expr, at=None):
    """값이 하나인 식의 그때 값. 시계열이 없으면 None이다."""
    result = prometheus("query", query=expr, **({"time": at} if at else {}))
    return float(result[0]["value"][1]) if result else None


def layout(at):
    """소유 node가 있는 구역마다 번호, 범위, 구역별 entity 수."""
    bounds = {}
    for s in prometheus("query", query="zone_bound", time=at):
        bounds.setdefault(int(s["metric"]["zone"]), {})[s["metric"]["edge"]] = float(s["value"][1])
    counts = {int(s["metric"]["zone"]): int(float(s["value"][1])) for s in prometheus("query", query="zone_entities", time=at)}
    return [{"id": z, "bounds": [b["x_min"], b["x_max"], b["y_min"], b["y_max"]], "entities": counts[z]} for z, b in sorted(bounds.items())]


class Client:
    def __init__(self, binary, port):
        self.url = f"http://127.0.0.1:{port}"
        self.process = subprocess.Popen([binary, "-control", str(port)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def call(self, method, path, **query):
        """200이 올 때까지 다시 보낸다. 입구가 열리기 전과 맵을 받는 중에는 거절된다."""
        request = Request(f"{self.url}{path}?{urlencode(query)}", data=b"" if method == "POST" else None, method=method)
        deadline = time.time() + READY
        while True:
            try:
                with urlopen(request, timeout=10) as r:
                    return r.read().decode()
            except (HTTPError, URLError, ConnectionError) as e:
                if time.time() > deadline:
                    raise ValueError(f"클라이언트 {method} {path}: {e}") from None
                time.sleep(0.5)

    def request(self, words):
        match words:
            case ["map", "on"]:
                self.call("POST", "/map", on=1)
            case ["spawn", n]:
                world = instant('max(zone_bound{edge="x_max"})'), instant('max(zone_bound{edge="y_max"})')
                for i in range(16):
                    x, y = (world[0] * (i % 4 + 0.5) / 4, world[1] * (i // 4 + 0.5) / 4)
                    self.call("POST", "/spawn", x=x, y=y, n=int(n) // 16 + (i < int(n) % 16))
            case ["split", zone]:
                self.call("POST", "/split", zone=zone)
            case ["merge", a, b]:
                self.call("POST", "/merge", a=a, b=b)
            case _:
                raise ValueError(f"없는 요청: {' '.join(words)}")


def measure(expr, start, end):
    # 요청 직전의 표본 하나가 들도록 scrape 간격(1초)과 그 지연만큼 앞으로 넓힌다. 빠지면 요청 직후의 증가를 increase가 놓친다.
    window = f"{math.ceil(end - start) + 2}s"
    return instant(expr.replace("$window", window), end)


def run(args):
    scenario = tomllib.loads(args.scenario.read_text(encoding="utf-8"))
    metrics, criteria = scenario["metrics"], scenario["criteria"]
    if not any(metrics[c["metric"]]["expr"] == TIMEOUT for c in criteria.values()):
        raise ValueError(f"대기 조건이 시간 제한을 넘긴 실행을 실패로 가를 판정 기준({TIMEOUT})이 없다")
    directory = REPO / "loadtest/runs" / f"{datetime.now():%Y%m%d-%H%M%S}-{args.scenario.stem}"
    (directory / "logs").mkdir(parents=True)

    subprocess.run([*COMPOSE, "down"], check=True, capture_output=True)
    subprocess.run([*COMPOSE, "create"], check=True, capture_output=True)
    subprocess.run([*COMPOSE, "start", "hub", "gw", "prometheus", "grafana"], check=True, capture_output=True)
    log = (directory / "logs/compose.log").open("w")
    logs = subprocess.Popen([*COMPOSE, "logs", "-f", "--no-color"], stdout=log, stderr=subprocess.STDOUT)
    vm = subprocess.run(["colima", "list", "--json"], check=True, capture_output=True, text=True).stdout.splitlines()
    vm = next(v for v in map(json.loads, vm) if v["name"] == "default")
    client = Client(args.client, args.control)
    try:
        client.call("POST", "/login", gw=f"{vm['address']}:9003", nickname="loadtest")
        deadline = time.time() + READY
        while not prometheus("query", query="zone_bound"):  # 소유 node가 지표를 내기 전에는 대기 조건을 읽지 못한다.
            if time.time() > deadline:
                raise ValueError("소유 node의 zone_bound가 조회되지 않는다")
            time.sleep(0.5)
        started = datetime.now().astimezone()
        t0 = started.timestamp()

        def at(t):
            return round(t - t0, 1)  # 시각은 0.1초까지만 적는다. scrape 간격이 1초다.

        steps, evidence = [], []
        before = None  # 구역 배치가 처음 바뀌기 직전의 상태. 바뀐 뒤에는 False다. spawn 전의 수가 아니라 바뀌기 직전의 수를 그림에 싣는다.
        drawn = None  # 가장 최근에 읽은 구역 배치의 구역 번호들
        results = {name: {} for name in criteria}
        happened = set()
        failed = None  # 판정 기준을 어긴 (기준명, 단계 번호)
        for n, declared in enumerate(scenario["steps"], 1):
            step = {"request": declared.get("request"), "wait": declared["wait"], "limit": declared["limit"], "measure": declared["measure"]}
            steps.append(step)
            if failed:
                step.update(elapsed=None, window=None, values={}, verdict="실행 안 됨")
                continue
            name, op, value = re.fullmatch(r"(.+) (=|!=|<=|>=|<|>) (.+)", declared["wait"]).groups()
            target = float(value.removeprefix("이전 값 +")) + (instant(metrics[name]["expr"]) if value.startswith("이전 값") else 0)
            begin = time.time()
            words = (declared.get("request") or "").split()
            if words:
                client.request(words)
            seen = None
            while not (met := seen is not None and OPS[op](seen, target)) and time.time() - begin < declared["limit"]:
                time.sleep(0.5)
                seen = instant(metrics[name]["expr"])
            elapsed = time.time() - begin
            if met:
                time.sleep(declared["hold"])
            end = time.time()
            values = {}
            for m, metric in metrics.items():
                v = float(not met) if metric["expr"] == TIMEOUT else measure(metric["expr"], begin, end)
                if v is not None and not math.isnan(v):
                    values[m] = v
            step.update(elapsed=round(elapsed, 1), window=[at(begin), at(end)], values=values)
            event = EVENTS.get(words[0]) if words and met else None
            if event:
                happened.add(event)
            verdicts = []
            for c, criterion in criteria.items():
                if n in criterion.get("steps", [n]) and criterion["metric"] in values and criterion.get("event") in happened | {None}:
                    ok = OPS[criterion["op"]](values[criterion["metric"]], criterion["threshold"])
                    results[c][str(n)] = "통과" if ok else "실패"
                    verdicts.append(ok)
                    if not ok:
                        failed = failed or (c, n)
            step["verdict"] = "통과" if met and all(verdicts) else "실패"
            cites = next((c for c in criteria if n in criteria[c].get("steps", [])), next(iter(criteria)))  # 근거가 받치는 기준
            if not met:
                since = datetime.fromtimestamp(begin).astimezone().isoformat()
                hub = subprocess.run([*COMPOSE, "logs", "--no-color", "--no-log-prefix", "--since", since, "hub"], capture_output=True, text=True).stdout
                evidence.append(
                    {
                        "kind": "timeout",
                        "criterion": failed[0],
                        "step": n,
                        "at": at(end),
                        "log": "\n".join(re.sub(r"\x1b\[[0-9;]*m", "", hub).splitlines()[-8:]) or "요청 뒤 hub 로그 없음",
                    }
                )
            else:
                zones = layout(end)
                cited = {"criterion": cites, "step": n, "at": at(begin + elapsed)}
                state = {"kind": "layout", **cited, "zones": zones}
                ids = {z["id"] for z in zones}
                if drawn not in (None, ids):
                    if before:
                        evidence.append(before)
                    before = False
                    if event:
                        evidence.append({"kind": "event", **cited, "event": event, "requester": "클라이언트"})
                    evidence.append(state)
                elif before is not False:
                    before = state
                drawn = ids
            with (directory / "steps.jsonl").open("a") as f:
                f.write(json.dumps({"step": n, **step, "zones": json.loads(client.call("GET", "/zones"))}, ensure_ascii=False) + "\n")
            print(f"{n}단계 {step['verdict']} · {declared['wait']} · {elapsed:.1f}초", flush=True)
        if before:
            evidence.append(before)
        finished = time.time()
    finally:
        client.process.terminate()
        logs.terminate()
        log.close()

    series = {
        m: prometheus("query_range", query=metric["expr"].replace("$window", "5s"), start=t0, end=finished, step=1)
        for m, metric in metrics.items()
        if metric["expr"] != TIMEOUT
    }
    (directory / "metrics.json").write_text(json.dumps(series), encoding="utf-8")
    for c, criterion in criteria.items():
        judged = results[c].values()
        criterion.update(results=results[c], verdict="실패" if "실패" in judged else "통과" if judged else "판정 불가")
    verdict = "실패" if failed else "통과"
    reasons = [failed] if failed else [(c, int(max(r, key=int))) for c, r in results.items() if r]
    commit = subprocess.run(["git", "-C", str(REPO), "rev-parse", "--short", "HEAD"], check=True, capture_output=True, text=True).stdout.strip()
    summary = {
        "run": {
            "name": scenario["name"],
            "start": started.isoformat(timespec="seconds"),
            "duration": math.ceil((finished - t0) * 10) / 10,
            "commit": commit,
            "vm": f"{vm['cpus']} CPU, {vm['memory'] / 2**30:g} GiB",
            **scenario["run"],
        },
        "question": scenario["question"],
        "kind": scenario["kind"],
        "metrics": metrics,
        "criteria": criteria,
        "steps": steps,
        "answer": {"verdict": verdict, "reasons": [{"criterion": c, "step": n} for c, n in reasons]},
        "evidence": evidence,
        "files": ["run.json", "steps.jsonl", "metrics.json", "logs/compose.log"],
        "terms": scenario["terms"],
    }
    (directory / "run.json").write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")
    return directory, not failed
