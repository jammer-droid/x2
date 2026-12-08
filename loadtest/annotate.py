"""녹화(recording.mp4)에 captions.toml의 자막과 멈춤을 입혀 annotated.mp4를 만든다.

captions.toml의 꼴 · 실행기가 시나리오의 [[steps.captions]]를 녹화의 초로 바꿔 쓰고, 사람이 고쳐 다시 입힌다.
• [[captions]]의 at은 녹화 시작 기준 초, text는 자막이다.
• 선택 pause는 at의 프레임을 멈춰 두는 초, 선택 show는 멈춤 뒤 자막을 더 보이는 초(기본 SHOW)다.
  멈춤은 그 뒤의 자막을 모두 그만큼 늦춘다. at은 원래 녹화의 초로 적는다. 다음 자막이 나오면 앞 자막은 사라진다.
"""

from html import escape
from pathlib import Path
import subprocess
import tempfile
import tomllib

HEAD = "녹화의 자막과 멈춤(꼴은 loadtest/annotate.py의 머리). 고친 뒤 python3 loadtest/lt.py annotate <실행 디렉터리>"
SHOW = 4
CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
# 자막 그림의 높이와 글자 크기(픽셀). 녹화는 내장 화면의 픽셀 그대로라 글자를 크게 그린다.
HEIGHT, FONT = 200, 72
PAGE = (
    '<meta charset="utf-8"><body style="margin:0;text-align:center">'
    f'<span style="display:inline-block;font:600 {FONT}px AppleSDGothicNeo,sans-serif;color:#fff;'
    'background:rgba(0,0,0,.75);padding:20px 48px;border-radius:16px">{}</span>'
)


def annotate(directory):
    recording, out = directory / "recording.mp4", directory / "annotated.mp4"
    cues = sorted(tomllib.loads((directory / "captions.toml").read_text(encoding="utf-8")).get("captions", []), key=lambda c: c["at"])
    probe = ["ffprobe", "-v", "error", "-select_streams", "v", "-show_entries", "stream=width", "-of", "csv=p=0", str(recording)]
    width = int(subprocess.run(probe, check=True, capture_output=True, text=True).stdout)
    pauses = [c for c in cues if c.get("pause")]
    # 멈춤마다 녹화를 자르고, 자른 조각의 마지막 프레임을 pause초 늘린 뒤 이어 붙인다.
    edges = [0, *(c["at"] for c in pauses)]
    graph = ["[0:v]setpts=PTS-STARTPTS,split=" + str(len(edges)) + "".join(f"[s{i}]" for i in range(len(edges)))]
    for i, start in enumerate(edges):
        end = f":end={edges[i + 1]}" if i + 1 < len(edges) else ""
        hold = f",tpad=stop_mode=clone:stop_duration={pauses[i]['pause']}" if i < len(pauses) else ""
        graph.append(f"[s{i}]trim=start={start}{end},setpts=PTS-STARTPTS{hold}[p{i}]")
    graph.append("".join(f"[p{i}]" for i in range(len(edges))) + f"concat=n={len(edges)}[v0]")
    # 이어 붙인 영상의 시각: 앞선 멈춤만큼 늦고, 자기 멈춤 동안에도 보인다.
    starts = [c["at"] + sum(p["pause"] for p in pauses if p["at"] < c["at"]) for c in cues]
    with tempfile.TemporaryDirectory() as tmp:
        images = []
        for k, cue in enumerate(cues):
            page, image = Path(tmp) / f"{k}.html", Path(tmp) / f"{k}.png"
            page.write_text(PAGE.format(escape(cue["text"])), encoding="utf-8")
            subprocess.run(
                [CHROME, "--headless", f"--user-data-dir={tmp}/chrome", "--hide-scrollbars", "--default-background-color=00000000"]
                + [f"--window-size={width},{HEIGHT}", f"--screenshot={image}", page.as_uri()],
                check=True,
                capture_output=True,
            )
            images += ["-i", str(image)]
            start = starts[k]
            end = min([start + cue.get("pause", 0) + cue.get("show", SHOW), *starts[k + 1 : k + 2]])
            graph.append(f"[v{k}][{k + 1}:v]overlay=y=H-h-{HEIGHT}:enable='between(t,{start},{end})'[v{k + 1}]")
        subprocess.run(
            [
                *("ffmpeg", "-loglevel", "error", "-y", "-i", str(recording), *images),
                *("-filter_complex", ";".join(graph), "-map", f"[v{len(cues)}]"),
                *("-c:v", "h264_videotoolbox", "-b:v", "12M", "-pix_fmt", "yuv420p", str(out)),
            ],
            check=True,
        )
    return out
