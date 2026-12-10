"""시나리오 파일(TOML)을 읽어 부하 시험 환경에서 실행하고 실행 디렉터리에 원본과 실행 요약을 남긴다.

시나리오 파일의 꼴 · 예는 scenarios/*.toml이다. 실행기는 부하 시험 환경을 건드리기 전에 이 꼴을 검사한다(check).
• name, question, kind, terms, [run]의 limits·spawn은 실행 요약에 그대로 싣는다.
  [run]의 선택 spawns는 config 아래 파일 이름(기본 spawns.bin)이다. 실행 요약의 initial에는 이 이름을 덧붙인다.
  [run]의 선택 bots_at = [x, y]이면 bots N의 새 봇을 그 자리 둘레 반경 40에, 없으면 맵 전체에 고르게 놓는다.
  [run]의 선택 bots_ground는 사냥터 id다. 있으면 모든 봇이 그 사냥터로, 없으면 봇마다 가장 가까운 사냥터로 간다.
• kind가 capacity면 실행한 단계마다 quantity를, answer에 last_pass와 first_failure를 더한다.
  [run]의 선택 quantity는 수량으로 기록할 지표명이다. 생략하면 단계가 끝난 때의 전체 entity 수다.
  실행은 처음 어긴 단계에서 멈추니 그 단계가 첫 위반이고 바로 앞 단계가 마지막 통과다.
• [metrics.지표명]의 expr은 시계열 하나를 내는 PromQL이다. 대기 조건은 expr을 그때의 값으로 읽고, 측정값은
  $window를 측정 구간의 길이(요청 직전의 표본이 들도록 2초 더한 값)로 바꿔 구간의 끝에서 읽는다. expr이 "elapsed > limit"이면
  Prometheus가 아니라 실행기가 그 단계의 대기 조건이 시간 제한을 넘겼는지(0 또는 1)를 넣는다.
• [criteria.기준명]은 metric·op·threshold와 선택 steps(판정할 단계 번호, 없으면 실행한 모든 단계),
  선택 event다. event가 있는 기준은 그 사건이 일어나지 않으면 판정 불가다. event가 없는 기준에 측정값이 없으면 실행은 실패다.
  사건은 단계의 요청(split, merge)이 일으킨 분할·병합이고, 요청 없이 구역 수가 바뀐 단계는 컨트롤러가 일으킨 분할(늘면)이나 병합(줄면)으로 적는다.
  대기 조건이 시간 제한을 넘기면 steps·threshold와 상관없이 "elapsed > limit"에 걸리고 event가 없는 첫 기준이 그 단계에서 실패한다.
• [[steps]]의 request는 "map on", "spawn N", "bots N", "split 구역", "merge 구역 구역", "load N", "load off" 가운데 하나이거나 없다.
  spawn은 월드를 4×4로 나눈 칸의 중심 16곳에 나눠 한다. 한 지점에 몰면 분할 선이 무리 가운데를 지난다.
  bots N은 Unity에 균등 봇의 목표 동접 수(0~1023)를 요청한다. 대기 조건에는 N개가 spawn과 시계 맞추기를 마쳤는지도 들어간다.
  load N은 부하 전용 클라이언트(호스트의 examples/gw_client)를 띄워 같은 16곳에 N개를 spawn하고, 이미 떠 있으면 더 spawn한다.
  load off는 그 클라이언트를 끝내 hub가 그 클라이언트가 spawn한 entity를 지우게 한다. Unity 클라이언트는 붙은 채다.
  wait는 "지표명 비교 값"이고 값은 수이거나 "이전 값 + N"(단계를 시작할 때의 값 기준)이다.
  hold는 대기 조건이 참이 된 뒤 더 재는 초다. 분할 직후 솟는 값이 측정 구간에 들게 한다.
  measure는 "단계 전체"뿐이다. 측정 구간은 요청을 보낸 때부터 hold가 끝난 때까지다.
  단계 양끝은 Prometheus의 time()과 맥북의 시계 차이로 보정하고, 사건에는 대기 조건이 참이 된 Prometheus 평가 시각을 쓴다.
  "충족" 자막은 그 시각에 대시보드가 다시 그리는 간격(REFRESH)을 더한 때에 건다. 대시보드는 그만큼 늦게 바뀔 수 있다.
  [[steps.captions]]는 녹화에 입힐 자막이다. at은 "요청"(요청을 보낸 때)이나 "충족"(대기 조건이 참이 된 때),
  text는 자막, 선택 pause는 그 순간의 프레임을 멈춰 두는 초, 선택 show는 멈춤 뒤 자막을 더 보이는 초다.
  선택 capture는 측정 구간이 끝난 때 찍을 캡처 대상(화면, 클라이언트, 대시보드, 로그)의 목록이다.
  캡처는 captures/<단계 번호>-<대상>.png로 남는다.
  선택 charts는 측정 구간 동안 초마다 읽어 리포트에 그래프로 그릴 지표명의 목록이다. 이때 $window는 CHART_WINDOW다.
• controller가 true면 컨트롤러(config/controller.toml)도 함께 켠다. 없으면 켜지 않는다. 컨트롤러를 켰다는 것은 [run]의 글에 적는다.
• 실행 동안 클라이언트, Grafana 키오스크, 로그를 따라가는 터미널을 내장 화면에 나눠 놓는다(실행 화면).
  터미널 앱에 손쉬운 사용 권한이, 캡처와 녹화에는 화면 기록 권한도 있어야 한다.
• --record를 주면 실행 동안 실행 화면을 recording.mp4로 찍고, 자막을 녹화의 초로 바꿔 captions.toml에 쓴다(꼴은 annotate.py의 머리).
"""

import annotate
from contextlib import contextmanager
from datetime import datetime
import json
import lt
import math
import operator
import os
from pathlib import Path
import re
import signal
import subprocess
import tempfile
import time
import tomllib
from urllib.error import HTTPError, URLError
from urllib.parse import urlencode
from urllib.request import Request, urlopen

REPO = Path(__file__).resolve().parents[1]
COMPOSE = ["docker", "compose", "-f", str(REPO / "loadtest/compose.yaml")]
PROMETHEUS = "http://127.0.0.1:9090"
OPS = {"=": operator.eq, "!=": operator.ne, "<": operator.lt, "<=": operator.le, ">": operator.gt, ">=": operator.ge}
TIMEOUT = "elapsed > limit"
EVENTS = {"split": "분할", "merge": "병합"}
READY = 60  # 환경과 클라이언트가 뜨기를 기다리는 초
MOMENTS = ("요청", "충족")  # 자막을 거는 단계의 순간
WAIT = re.compile(r"(.+) (=|!=|<=|>=|<|>) (이전 값 \+ )?(-?[0-9]+(?:\.[0-9]+)?)")
REQUEST = re.compile(r"map on|spawn [1-9][0-9]*|bots (?P<bots>0|[1-9][0-9]{0,3})|split [0-9]+|merge [0-9]+ [0-9]+|load [1-9][0-9]*|load off")
GW_CLIENT = REPO / "target/release/examples/gw_client"  # load 요청의 부하 전용 클라이언트. 호스트용으로 빌드한다.
GRAFANA = "http://127.0.0.1:3000/"
REFRESH = 1  # 대시보드 키오스크가 다시 그리는 초
SCREEN = "Capture screen 0"  # avfoundation이 내장 화면에 붙인 이름
# 내장 화면(1711×1106pt, 메뉴 막대 38pt)을 나눈 창 자리 (x, y, 너비, 높이). 대시보드는 FHD의 16:9 자리에 둔다.
DASHBOARD, LOGS, CLIENT = (0, 38, 1140, 680), (0, 718, 1140, 388), (1140, 38, 571, 1068)
CAPTURES = {"화면": (0, 38, 1711, 1068), "클라이언트": CLIENT, "대시보드": DASHBOARD, "로그": LOGS}  # 캡처 대상의 자리
# 대시보드 창 Chrome의 프로필. 사용자의 Chrome과 다른 인스턴스로 떠야 --app 창과 확대율 설정이 먹는다.
CHROME = Path(tempfile.gettempdir()) / "x2-screen-chrome"


class RequestTimeout(TimeoutError):
    """시간 초과한 조회 식 또는 클라이언트 경로."""


@contextmanager
def request_timeout(request):
    try:
        yield
    except (TimeoutError, URLError) as e:
        if isinstance(e, URLError) and not isinstance(e.reason, TimeoutError):
            raise
        raise RequestTimeout(request) from e


def prometheus(path, **params):
    with request_timeout(params["query"]), urlopen(f"{PROMETHEUS}/api/v1/{path}?" + urlencode(params), timeout=5) as r:
        return json.load(r)["data"]["result"]


def clock_offset():
    sent = time.time()
    _, value = prometheus("query", query="time()")
    return float(value) - (sent + time.time()) / 2


def sample(expr, at=None):
    """값이 하나인 식의 Prometheus 평가 시각과 값. 시계열이 없으면 둘 다 None이다."""
    result = prometheus("query", query=expr, **({"time": at} if at else {}))
    if len(result) > 1:
        raise ValueError(f"시계열이 {len(result)}개인 식: {expr} · 식이 값 하나로 모아야 한다")
    if not result:
        return None, None
    timestamp, value = result[0]["value"]
    return timestamp, float(value)


def instant(expr, at=None):
    return sample(expr, at)[1]


def zone_bound_mismatch(at):
    bounds = 'zone_bound{edge="x_min"}'
    samples = prometheus("query", query=f"timestamp({bounds}) and on() (count({bounds}) != on() zones)", time=at)
    if not samples:
        return None
    series = [{"zone": s["metric"]["zone"], "process": s["metric"]["process"], "last_sample": float(s["value"][1])} for s in samples]
    counter = "prometheus_tsdb_out_of_order_samples_total"
    with urlopen(f"{PROMETHEUS}/metrics", timeout=5) as response:
        total = sum(float(line.split()[1]) for line in response if line.startswith((counter + "{").encode()))
    return {"series": series, counter: total}


def layout():
    """소유 node가 있는 구역마다 번호, 범위, 구역별 entity 수. hub의 구역 수(zones)와 같아질 때까지 다시 읽는다.
    hub는 소유 변경을 정할 때 구역 수를 바꾸고 node는 from_tick부터 경계를 내서, 그 사이에는 둘이 어긋난다.
    마지막 scrape가 3초보다 오래된 시계열은 뺀다. 은퇴한 node의 시계열이 Prometheus에 남는 때가 있다(X2-255)."""

    def read():
        live = "{0} and time() - timestamp({0}) < 3"
        bounds = {}
        for s in prometheus("query", query=live.format("zone_bound")):
            bounds.setdefault(int(s["metric"]["zone"]), {})[s["metric"]["edge"]] = float(s["value"][1])
        counts = {int(s["metric"]["zone"]): int(float(s["value"][1])) for s in prometheus("query", query=live.format("zone_entities"))}
        zones = [{"id": z, "bounds": [b["x_min"], b["x_max"], b["y_min"], b["y_max"]], "entities": counts[z]} for z, b in sorted(bounds.items()) if z in counts]
        return zones if len(zones) == instant("zones") else None

    return until(read, "hub의 구역 수와 같은 구역 배치")


def centers(n):
    """월드를 4×4로 나누고, n을 배정받은 칸의 중심과 spawn할 수를 돌려준다."""
    world = instant('max(zone_bound{edge="x_max"})'), instant('max(zone_bound{edge="y_max"})')
    return [((world[0] * (i % 4 + 0.5) / 4, world[1] * (i // 4 + 0.5) / 4), n // 16 + (i < n % 16)) for i in range(min(n, 16))]


class Client:
    def __init__(self, binary, port, bot_log, *args):
        self.url = f"http://127.0.0.1:{port}"
        self.process = subprocess.Popen([binary, "-control", str(port), "-bots", REPO / "target/release/bots", "-bots-log", bot_log, *args],
                                        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def call(self, method, path, **query):
        """연결과 맵·플레이어 준비를 기다린다. 다른 HTTP 오류는 Unity가 준 이유로 실패한다."""
        request = Request(f"{self.url}{path}?{urlencode(query)}", data=b"" if method == "POST" else None, method=method)
        deadline = time.time() + READY
        while True:
            try:
                with request_timeout(path):
                    try:
                        with urlopen(request, timeout=10) as r:
                            return r.read().decode()
                    except HTTPError as e:
                        with e:
                            reason = e.read().decode()
                            if e.code not in (409, 503) or (e.code == 409 and reason == "gw 연결 끊김") or time.time() > deadline:
                                raise ValueError(f"클라이언트 {method} {path}: {e.code} {reason}") from None
            except RequestTimeout:
                if path != "/login" or time.time() > deadline:
                    raise
            except (URLError, ConnectionError) as e:
                if time.time() > deadline:
                    raise ValueError(f"클라이언트 {method} {path}: {e}") from None
            time.sleep(0.5)

    def request(self, words):
        match words:
            case ["map", "on"]:
                self.call("POST", "/map", on=1, zoom="grounds")
            case ["spawn", n]:
                for (x, y), k in centers(int(n)):
                    self.call("POST", "/spawn", x=x, y=y, n=k)
            case ["split", zone]:
                self.call("POST", "/split", zone=zone)
            case ["merge", a, b]:
                self.call("POST", "/merge", a=a, b=b)


class Load:
    """부하 전용 클라이언트. 끝내면 hub가 이 클라이언트가 spawn한 entity를 지운다(src/bin/hub/entities.rs)."""

    def __init__(self, gw, log):
        self.log = log.open("w")
        # gw_client는 받은 entity 상태마다 info 로그를 낸다. warn 위만 남긴다.
        env = {**os.environ, "RUST_LOG": "warn"}
        self.process = subprocess.Popen([GW_CLIENT, gw], stdin=subprocess.PIPE, stdout=self.log, stderr=subprocess.STDOUT, text=True, env=env)

    def spawn(self, n):
        # gw_client는 (x, y)부터 1 간격 격자에 놓는다. 격자의 가운데가 칸의 중심에 오게 민다.
        for (x, y), k in centers(n):
            side = math.ceil(math.sqrt(k))
            self.process.stdin.write(f"spawn {x - side / 2} {y - side / 2} {k}\n")
        self.process.stdin.flush()

    def stop(self):
        self.process.send_signal(signal.SIGINT)  # Ctrl-C로 끝나야 gw에 끊김을 알린다.
        self.process.wait()
        self.log.close()


def until(check, what):
    deadline = time.time() + READY
    while not (found := check()):
        if time.time() > deadline:
            raise ValueError(f"{what}가 뜨지 않는다")
        time.sleep(0.2)
    return found


def grafana_up():
    try:
        with urlopen(GRAFANA + "api/health", timeout=2):
            return True
    except OSError:
        return False


class Screen:
    """세 창을 내장 화면에 나눠 놓는다(실행 화면). close는 open이 어디서 멈췄든 띄운 것만 닫는다."""

    x, y, w, h = CLIENT
    # Unity 창은 크기를 바꿀 수 없어 띄울 때 정한다. 인자는 픽셀이고 제목 막대(28pt)를 뺀 크기다.
    window = ["-screen-fullscreen", "0", "-screen-width", str(w * 2), "-screen-height", str((h - 28) * 2)]

    def __init__(self, directory):
        self.log = directory / "logs/compose.log"
        self.chrome = self.terminal = None

    def open(self, client):
        until(grafana_up, "Grafana")  # 뜨기 전에 열면 Chrome이 오류 쪽에 머문다.
        x, y, w, h = DASHBOARD
        # 창 너비에 대시보드의 FHD 너비가 들도록 Grafana 주소의 확대율을 낮춘다. Chrome은 확대율을 1.2의 지수로 적는다.
        # --force-device-scale-factor는 macOS에서 먹지 않는다.
        prefs = CHROME / "Default/Preferences"
        prefs.parent.mkdir(parents=True, exist_ok=True)
        saved = json.loads(prefs.read_text()) if prefs.exists() else {}
        saved.setdefault("partition", {})["per_host_zoom_levels"] = {"x": {"127.0.0.1": {"zoom_level": math.log(w / 1920, 1.2)}}}
        saved["translate"] = {"enabled": False}  # 번역 제안 창이 대시보드를 가린다.
        prefs.write_text(json.dumps(saved))
        subprocess.run(
            [
                *("open", "-na", "Google Chrome", "--args", f"--user-data-dir={CHROME}", "--no-first-run", "--no-default-browser-check"),
                f"--app={GRAFANA}d/x2-local?kiosk&refresh={REFRESH}s",
            ],
            check=True,
        )
        self.chrome = int(until(lambda: subprocess.run(["pgrep", "-of", f"user-data-dir={CHROME}"], capture_output=True, text=True).stdout, "대시보드 창의 Chrome"))
        lx, ly, lw, lh = LOGS
        script = f"""
on place(pid, x, y, w, h)
    tell application "System Events"
        repeat
            try
                if exists window 1 of (first process whose unix id is pid) then exit repeat
            end try
            delay 0.2
        end repeat
        tell (first process whose unix id is pid)
            set frontmost to true
            set position of window 1 to {{x, y}}
            set size of window 1 to {{w, h}}
        end tell
    end tell
end place

place({self.chrome}, {x}, {y}, {w}, {h})
place({client.process.pid}, {self.x}, {self.y}, {self.w}, {self.h})
tell application "Terminal"
    activate
    do script "exec tail -f " & quoted form of "{self.log}"
    set logWindow to id of front window
end tell
tell application "System Events" to set pid to unix id of process "Terminal"
place(pid, {lx}, {ly}, {lw}, {lh})
logWindow
"""
        self.terminal = subprocess.run(["osascript", "-e", script], check=True, capture_output=True, text=True, timeout=READY).stdout.strip()

    def capture(self, target, path):
        path.parent.mkdir(exist_ok=True)
        subprocess.run(["screencapture", "-x", "-R", ",".join(map(str, CAPTURES[target])), str(path)], check=True)

    def close(self):
        if self.chrome:
            os.kill(self.chrome, signal.SIGTERM)
        if self.terminal:
            # tail이 살아 있으면 Terminal이 닫을지 묻는 창을 띄운다.
            subprocess.run(["pkill", "-f", f"tail -f {self.log}"])
            subprocess.run(["osascript", "-e", f'delay 1\ntell application "Terminal" to close window id {self.terminal}'], capture_output=True)


class Recording:
    """실행 화면을 찍는다."""

    def __init__(self, directory):
        self.directory, self.path = directory, directory / "recording.mp4"
        self.ffmpeg = None
        self.cues = []  # (시각, 자막 선언)

    def start(self):
        self.ffmpeg = subprocess.Popen(
            [
                *("ffmpeg", "-loglevel", "error", "-y", "-f", "avfoundation", "-capture_cursor", "0", "-framerate", "30", "-pixel_format", "uyvy422"),
                *("-i", f"{SCREEN}:none"),
                *("-c:v", "h264_videotoolbox", "-b:v", "12M", "-pix_fmt", "yuv420p", str(self.path)),
            ],
            stdin=subprocess.PIPE,
        )

    def stop(self):
        if self.ffmpeg:
            if self.cues:
                # 자막 시각을 0.1초 단위로 반올림해도 마지막 자막 뒤에 프레임이 남아야 한다.
                time.sleep(max(0, max(at for at, _ in self.cues) + 0.1 - time.time()))
            ended = time.time()
            self.ffmpeg.communicate(b"q")  # q로 끝내야 mp4의 색인이 쓰여 재생된다.
            # 녹화의 0초는 ffmpeg가 첫 프레임을 받은 때라 띄운 때보다 0.3~0.5초 늦다. 끝에서 길이만큼 거슬러 잡는다.
            probe = ["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(self.path)]
            started = ended - float(subprocess.run(probe, check=True, capture_output=True, text=True).stdout)
            lines = [f"# {annotate.HEAD}"]
            for at, cue in self.cues:
                lines += ["", "[[captions]]", f"at = {round(at - started, 1)}", f"text = {json.dumps(cue['text'], ensure_ascii=False)}"]
                lines += [f"{k} = {cue[k]}" for k in ("pause", "show") if k in cue]
            (self.directory / "captions.toml").write_text("\n".join(lines) + "\n", encoding="utf-8")


def measure(expr, start, end):
    # 요청 직전의 표본 하나가 들도록 scrape 간격(1초)과 그 지연만큼 앞으로 넓힌다. 빠지면 요청 직후의 증가를 increase가 놓친다.
    window = f"{math.ceil(end - start) + 2}s"
    return instant(expr.replace("$window", window), end)


# 그래프의 점마다 읽는 구간. scrape 간격(1초) 둘이라 점마다 표본이 들고, rate도 값을 낸다.
CHART_WINDOW = "2s"


def chart(expr, start, end):
    """측정 구간 동안 초마다 읽은 [시각, 값]들. 시각은 epoch 초다."""
    result = prometheus("query_range", query=expr.replace("$window", CHART_WINDOW), start=start, end=end, step=1)
    if len(result) > 1:
        raise ValueError(f"시계열이 {len(result)}개인 식: {expr} · 식이 값 하나로 모아야 한다")
    return [(float(t), float(v)) for t, v in result[0]["values"]] if result else []


def check(scenario, source):
    """부하 시험 환경을 건드리기 전에 틀린 시나리오 파일을 거절하고, 시간 초과를 받치는 기준명을 돌려준다.
    실행 요약과 같은 선언은 lt.declaration이, 실행기만 읽는 키는 여기서 본다."""
    lt.declaration(scenario, source, lt.glossary())
    lt.fields(scenario, source, name=str)
    if "spawns" in scenario["run"]:
        name = scenario["run"]["spawns"]
        lt.require(isinstance(name, str) and Path(name).name == name and (REPO / "config" / name).is_file(),
                   "run.spawns", "config 아래에 있는 파일 이름이 필요하다")
    if "bots_at" in scenario["run"]:
        at = scenario["run"]["bots_at"]
        lt.require(isinstance(at, list) and len(at) == 2 and all(lt.typed(v, lt.NUMBER) for v in at), "run.bots_at", "[x, y] 좌표가 필요하다")
    if "bots_ground" in scenario["run"]:
        lt.require(lt.typed(scenario["run"]["bots_ground"], int), "run.bots_ground", "사냥터 id가 필요하다")
    metrics, criteria = scenario["metrics"], scenario["criteria"]
    if "quantity" in scenario["run"]:
        lt.fields(scenario["run"], "run", quantity=str)
        lt.require(scenario["kind"] == "capacity" and scenario["run"]["quantity"] in metrics, "run.quantity", "capacity에 선언한 수량 지표명이 필요하다")
    # 사건이 걸린 기준은 사건 전에 실패로 적을 수 없다(판정 불가).
    timeout = next((c for c, v in criteria.items() if metrics[v["metric"]]["expr"] == TIMEOUT and "event" not in v), None)
    lt.require(timeout, "criteria", f"대기 조건이 시간 제한을 넘긴 실행을 실패로 가를, 사건이 걸리지 않은 판정 기준({TIMEOUT})이 없다")
    loading = False  # 부하 전용 클라이언트가 떠 있는가
    for n, s in enumerate(scenario["steps"], 1):
        p = f"steps[{n}]"
        wait = WAIT.fullmatch(s["wait"])
        lt.require(wait and wait[1] in metrics, p + ".wait", '"지표명 비교 값"이 필요하다. 지표는 선언한 것이고 값은 수이거나 "이전 값 + N"이다')
        request = REQUEST.fullmatch(s.get("request", "map on"))
        lt.require(request, p + ".request", "map on, spawn N, bots N, split 구역, merge 구역 구역, load N, load off 가운데 하나다")
        if request["bots"]:
            lt.require(int(request["bots"]) <= 1023, p + ".request", "관측용 Unity 한 자리를 빼면 봇 수는 0~1023이다")
        lt.require(s["measure"] == "단계 전체", p + ".measure", "단계 전체뿐이다")
        lt.require(lt.typed(s.get("hold"), lt.NUMBER) and s["hold"] >= 0, p + ".hold", "0 이상의 초가 필요하다")
        lt.require(all(c.get("at") in MOMENTS for c in s.get("captions", [])), p + ".captions", f"자막의 at은 {' 또는 '.join(MOMENTS)}다")
        lt.require(isinstance(s.get("capture", []), list) and all(t in CAPTURES for t in s.get("capture", [])), p + ".capture", f"캡처 대상({', '.join(CAPTURES)})의 목록이다")
        lt.require(isinstance(s.get("charts", []), list) and all(m in metrics and metrics[m]["expr"] != TIMEOUT for m in s.get("charts", [])), p + ".charts", "Prometheus로 재는 지표명의 목록이다")
        if s.get("request") == "load off":
            lt.require(loading, p + ".request", "load off는 load N 뒤에 온다")
            loading = False
        elif s.get("request", "").startswith("load "):
            loading = True
    lt.require(lt.typed(scenario.get("controller", False), bool), "controller", "true 또는 false다")
    return timeout


def run(args):
    scenario = tomllib.loads(args.scenario.read_text(encoding="utf-8"))
    timeout = check(scenario, args.scenario.name)
    spawns = scenario["run"].get("spawns", "spawns.bin")
    metrics, criteria = scenario["metrics"], scenario["criteria"]
    directory = REPO / "loadtest/runs" / f"{datetime.now():%y%m%d_%H%M}-{args.scenario.stem}"
    (directory / "logs").mkdir(parents=True)

    # 서버는 수신 버퍼를 4 MiB로 잡으려 2 MiB를 요청하고, 커널은 요청을 rmem_max로 깎은 뒤 두 배로 잡는다(src/net/udp/rcvbuf.rs).
    # 기본값은 배포 호스트(x2, x2-gw)의 값이다. colima를 다시 시작하면 VM 기본값(212,992)으로 돌아가 실행마다 넣는다.
    subprocess.run(["colima", "ssh", "--", "sudo", "sysctl", "-w", f"net.core.rmem_max={args.rmem_max}"], check=True, capture_output=True)
    subprocess.run([*COMPOSE, "down"], check=True, capture_output=True)
    subprocess.run([*COMPOSE, "create"], env={**os.environ, "SPAWNS": str(REPO / "config" / spawns)}, check=True, capture_output=True)
    subprocess.run([*COMPOSE, "start", "hub", "gw", "prometheus", "grafana", *(["controller"] if scenario.get("controller") else [])], check=True, capture_output=True)
    log = (directory / "logs/compose.log").open("w")
    logs = subprocess.Popen([*COMPOSE, "logs", "-f", "--no-color"], stdout=log, stderr=subprocess.STDOUT)
    vm = subprocess.run(["colima", "list", "--json"], check=True, capture_output=True, text=True).stdout.splitlines()
    vm = next(v for v in map(json.loads, vm) if v["name"] == "default")
    screen = Screen(directory)
    recording = Recording(directory) if args.record else None
    bot_log = directory / "logs/bots.log"
    ground = scenario["run"].get("bots_ground")
    client = Client(args.client, args.control, bot_log, *(["-bots-ground", str(ground)] if ground is not None else []), *Screen.window)
    bots_at = dict(zip("xy", scenario["run"].get("bots_at", [])))
    load = None  # 떠 있는 부하 전용 클라이언트
    captures = []  # 남긴 캡처의 상대 경로
    n = None  # 준비 중의 오류는 단계 실패가 아니다.
    try:
        screen.open(client)
        if recording:
            recording.start()
        client.call("POST", "/login", gw=f"{vm['address']}:9003", nickname="loadtest")
        deadline = time.time() + READY
        while not prometheus("query", query="zone_bound"):  # 소유 node가 지표를 내기 전에는 대기 조건을 읽지 못한다.
            if time.time() > deadline:
                raise ValueError("소유 node의 zone_bound가 조회되지 않는다")
            time.sleep(0.5)
        offsets = []
        t0 = time.time()  # 첫 시계 조회부터 실패하면 호스트 시각을 쓴다.

        def at(t):
            return round(t - t0, 1)  # 시각은 0.1초까지만 적는다. scrape 간격이 1초다.

        steps = [
            dict(request=s.get("request"), wait=s["wait"], limit=s["limit"], measure=s["measure"], elapsed=None, window=None, values={}, verdict="실행 안 됨")
            for s in scenario["steps"]
        ]
        evidence = []
        before = None  # 구역 배치가 처음 바뀌기 직전의 상태. 바뀐 뒤에는 False다. spawn 전의 수가 아니라 바뀌기 직전의 수를 그림에 싣는다.
        drawn = None  # 가장 최근에 읽은 구역 배치의 구역 번호들
        results = {name: {} for name in criteria}
        happened = set()
        failed = []  # 실행을 멈춘 단계에서 판정 기준을 어긴 (기준명, 단계 번호)들
        error = None

        def log_step(n, step, **extra):
            with (directory / "steps.jsonl").open("a") as f:
                f.write(json.dumps({"step": n, **step, **extra}, ensure_ascii=False) + "\n")

        for n, (declared, step) in enumerate(zip(scenario["steps"], steps), 1):
            started = time.time()
            if scenario["kind"] == "capacity":
                step["quantity"] = None
            name, op, previous, value = WAIT.fullmatch(declared["wait"]).groups()
            target = float(value) + (instant(metrics[name]["expr"]) if previous else 0)
            start_offset = clock_offset()
            offsets.append(start_offset)
            requested = time.time()
            begin = requested + start_offset
            if n == 1:
                t0 = begin
            words = (declared.get("request") or "").split()
            bot_target = None
            if words[:1] == ["load"]:
                if words[1] == "off":
                    load.stop()
                    load = None
                else:
                    load = load or Load(f"{vm['address']}:9003", directory / "logs/gw_client.log")
                    load.spawn(int(words[1]))
            elif words[:1] == ["bots"]:
                client.call("POST", "/bots", total=words[1], **bots_at)
                bot_target = int(words[1])
            elif words:
                client.request(words)
            met = False
            while not met and time.time() - requested < declared["limit"]:
                time.sleep(0.5)
                fulfilled, seen = sample(metrics[name]["expr"])
                met = seen is not None and OPS[op](seen, target)
                if met and bot_target is not None:
                    ready = seen
                    if metrics[name]["expr"] != "bots_ready":
                        fulfilled, ready = sample("bots_ready")
                    met = ready == bot_target
            step["elapsed"] = round(time.time() - requested, 1)
            if met:
                time.sleep(declared["hold"])
            end = time.time()
            end_offset = clock_offset()
            offsets.append(end_offset)
            end += end_offset
            if recording:
                recording.cues += [(requested if c["at"] == "요청" else fulfilled + REFRESH, c) for c in declared.get("captions", []) if met or c["at"] == "요청"]
            for target in declared.get("capture", []):
                captures.append(f"captures/{n}-{target}.png")
                screen.capture(target, directory / captures[-1])
            values = {}
            for m, metric in metrics.items():
                v = float(not met) if metric["expr"] == TIMEOUT else measure(metric["expr"], begin, end)
                if v is not None and not math.isnan(v):
                    values[m] = v
            step.update(window=[at(begin), at(end)], values=values)
            if scenario["kind"] == "capacity":
                quantity = scenario["run"].get("quantity")
                count = values.get(quantity) if quantity else instant("entities", end)
                if count is not None:
                    lt.require(count >= 0 and count.is_integer(), f"steps[{n}].quantity", f"{quantity or 'entities'}의 측정값은 0 이상의 정수여야 한다")
                    step["quantity"] = int(count)
            if declared.get("charts"):
                step["series"] = {m: [[at(t), v] for t, v in chart(metrics[m]["expr"], begin, end) if math.isfinite(v)] for m in declared["charts"]}
            zones = layout() if met else None
            zones_log = json.loads(client.call("GET", "/zones"))
            event = EVENTS.get(words[0]) if words and met else None
            requester = "클라이언트"
            if met and not event and drawn is not None and len(zones) != len(drawn):
                event, requester = ("분할" if len(zones) > len(drawn) else "병합"), "컨트롤러"
            if event:
                happened.add(event)
            verdicts = []
            for c, criterion in criteria.items():
                if n not in criterion.get("steps", [n]) or criterion.get("event") not in happened | {None}:
                    continue
                if criterion["metric"] in values:
                    ok = OPS[criterion["op"]](values[criterion["metric"]], criterion["threshold"])
                    results[c][str(n)] = "통과" if ok else "실패"
                else:
                    ok = "event" in criterion  # 사건이 걸리지 않은 기준에 값이 없으면 식이 깨진 것이라 실패다. 기준은 판정 불가로 남는다.
                verdicts.append(ok)
                if not ok:
                    failed.append((c, n))
            if not met:
                results[timeout][str(n)] = "실패"
                if (timeout, n) not in failed:
                    failed.append((timeout, n))
            step["verdict"] = "통과" if met and all(verdicts) else "실패"
            if scenario["kind"] == "capacity" and step["verdict"] == "통과":
                lt.require(step["quantity"] is not None, f"steps[{n}].quantity", f"{quantity or 'entities'}의 측정값이 없다")
            cites = next((c for c in criteria if n in criteria[c].get("steps", [])), next(iter(criteria)))  # 근거가 받치는 기준
            if not met:
                since = datetime.fromtimestamp(begin).astimezone().isoformat()
                hub = subprocess.run([*COMPOSE, "logs", "--no-color", "--no-log-prefix", "--since", since, "hub"], capture_output=True, text=True).stdout
                evidence.append(
                    {
                        "kind": "timeout",
                        "criterion": timeout,
                        "step": n,
                        "at": at(end),
                        "log": "\n".join(re.sub(r"\x1b\[[0-9;]*m", "", hub).splitlines()[-8:]) or "요청 뒤 hub 로그 없음",
                    }
                )
            else:
                cited = {"criterion": cites, "step": n, "at": at(fulfilled)}
                state = {"kind": "layout", **cited, "zones": zones}
                ids = {z["id"] for z in zones}
                if drawn not in (None, ids):
                    if before:
                        evidence.append(before)
                    before = False
                    if event:
                        evidence.append({"kind": "event", **cited, "event": event, "requester": requester})
                    evidence.append(state)
                elif before is not False:
                    before = state
                drawn = ids
            log_step(n, step, zones=zones_log)
            print(f"{n}단계 {step['verdict']} · {declared['wait']} · {step['elapsed']:.1f}초", flush=True)
            if failed:
                break
    except RequestTimeout as e:
        if n is None:
            raise
        step["verdict"] = "실패"
        if step["elapsed"] is None:
            step["elapsed"] = round(time.time() - started, 1)
        error = {"kind": "error", "step": n, "request": str(e)}
        evidence.append(error)
        log_step(n, step)
    finally:
        if n is not None:
            finished = time.time() + (offsets[-1] if offsets else 0)
        if recording:
            recording.stop()
        screen.close()
        client.process.terminate()
        if load:
            load.stop()
        logs.terminate()
        log.close()

    if before:
        evidence.append(before)
    series = {}
    mismatch = None
    for m, metric in metrics.items():
        if metric["expr"] == TIMEOUT:
            continue
        try:
            series[m] = prometheus("query_range", query=metric["expr"].replace("$window", "5s"), start=t0, end=finished, step=1)
        except OSError:
            if not error:
                raise
            break  # Prometheus가 응답하지 않아도 이미 얻은 결과로 리포트를 쓴다.
    else:
        try:
            mismatch = zone_bound_mismatch(finished)
        except OSError as e:
            print(f"실행 끝의 구역 수 진단을 읽지 못했다: {e}", flush=True)
    (directory / "metrics.json").write_text(json.dumps(series), encoding="utf-8")
    for c, criterion in criteria.items():
        judged = results[c].values()
        criterion.update(results=results[c], verdict="실패" if "실패" in judged else "통과" if judged else "판정 불가")
    passed = not (failed or error)
    if error:
        reasons = [{"step": n}]
    else:
        judged = failed or [(c, int(max(r, key=int))) for c, r in results.items() if r]
        reasons = [{"criterion": c, "step": i} for c, i in judged]
    answer = {"verdict": "통과" if passed else "실패", "reasons": reasons}
    if scenario["kind"] == "capacity":
        first = None if passed else n
        answer.update(last_pass=(first or len(steps) + 1) - 1 or None, first_failure=first)
    commit = subprocess.run(["git", "-C", str(REPO), "rev-parse", "--short", "HEAD"], check=True, capture_output=True, text=True).stdout.strip()
    summary = {
        "run": {
            **scenario["run"],
            "initial": f"{scenario['run']['initial']} (spawn 목록: {spawns})",
            "name": scenario["name"],
            "start": datetime.fromtimestamp(t0).astimezone().isoformat(timespec="milliseconds"),
            "prometheus_offset_s": {"min": min(offsets), "max": max(offsets)} if offsets else None,
            **({"zone_bound_mismatch": mismatch} if mismatch else {}),
            "duration": math.ceil((finished - t0) * 10) / 10,
            "commit": commit,
            "vm": f"{vm['cpus']} CPU, {vm['memory'] / 2**30:g} GiB",
        },
        "question": scenario["question"],
        "kind": scenario["kind"],
        "metrics": metrics,
        "criteria": criteria,
        "steps": steps,
        "answer": answer,
        "evidence": evidence,
        "files": ["run.json", "steps.jsonl", "metrics.json", "logs/compose.log", *(["logs/bots.log"] if bot_log.is_file() else []), *captures, *(["recording.mp4"] if recording else [])],
        "terms": scenario["terms"],
    }
    (directory / "run.json").write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")
    return directory, passed
