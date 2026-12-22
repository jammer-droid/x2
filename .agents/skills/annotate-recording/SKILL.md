---
name: annotate-recording
description: Record an x2 load test run as a captioned video, with pauses on the moments to watch. Use when the user wants a run recorded to show someone, captions or pauses added to a recording, a recording's captions fixed, or a lightweight GIF exported from a recording.
---

A recording shows the run; captions and pauses point the viewer at the moments that answer the scenario's question. The runner records the built-in screen (client, Grafana kiosk, compose log), writes `captions.toml` in the run directory, and renders `annotated.mp4` from it.

## 1. Put the captions in the scenario

Add `[[steps.captions]]` under the steps whose moment the viewer must see. The keys are defined in the head of `loadtest/runner.py`. Write each caption as what to look at on screen: which window, what changes. Write it in 합니다체, every sentence ending in -니다, and count with 개 ("두 개", "여섯 개"): "구역이 두 개가 됐습니다. 전체 entity 수와 tick 공백을 봅니다". Put a `pause` on the moment itself: the request that starts it, and the condition met that shows its result.

Done when every moment the scenario's criteria judge (its `event` and `steps`) has a caption, and every caption sentence ends in -니다.

## 2. Run with `--record`

Follow `시나리오 실행` in `loadtest/README.md` and add `--record`. The run takes over the built-in screen; tell the user to keep their hands off it until the run ends.

Done when the run directory holds `recording.mp4`, `captions.toml` and `annotated.mp4`.

## 3. Check every caption against the picture

For each caption, extract the frame of `annotated.mp4` at its output time and look at it. The output time is `at` plus the `pause` of every earlier caption; the head of `loadtest/annotate.py` defines the timing.

```sh
ffmpeg -v error -y -ss <output time> -i <run>/annotated.mp4 -frames:v 1 -vf scale=1400:-1 /tmp/caption-<n>.png
```

A caption passes when its frame shows what it names: the moment has happened in the client, the dashboard and the log. A caption on `충족` can land up to a second after the moment (the runner polls every 0.5 s and Prometheus scrapes every 1 s).

Done when every caption passes.

## 4. Fix captions and render again

Edit `<run>/captions.toml`: move `at`, reword `text`, change `pause` or `show`. Then render and go back to step 3.

```sh
python3 loadtest/lt.py annotate <run directory>
```

When a fix holds for every run (wording, a missing pause), make it in the scenario too, so the next run gets it.

## 5. Hand over

Give the user the path of `annotated.mp4` and a table of the captions: output time, text, pause. Show the frames from step 3 for the captions on the criteria's moments.

## 6. Export a lightweight GIF (optional)

When embedding a run in `README.md` or docs, cut the span of `annotated.mp4` that covers the key transitions and compress it into a 10–15 s GIF of 5 MB or less.

1. Pick the first and last moments in `captions.toml`. Compute `<start>` as the first caption's output time (`at` plus earlier `pause`s) and `<end>` as the last caption's output time plus its own `pause`.
2. Choose `<speed> = (<end> - <start>) / <10..15>` and render a 2-pass palette GIF (`dither=none:diff_mode=rectangle` keeps flat UI panels small and sharp):

```sh
VF="setpts=PTS/<speed>,fps=8,scale=900:-1:flags=lanczos"
ffmpeg -v error -y -ss <start> -to <end> -i <run>/annotated.mp4 -vf "${VF},palettegen=max_colors=128:stats_mode=full" /tmp/palette.png
ffmpeg -v error -y -ss <start> -to <end> -i <run>/annotated.mp4 -i /tmp/palette.png -lavfi "${VF}[x];[x][1:v]paletteuse=dither=none:diff_mode=rectangle" <out>.gif
```

3. Verify size (`stat -f %z <out>.gif`, ≤ 5,000,000 bytes) and duration (`ffprobe -v error -show_entries format=duration -of csv=p=0 <out>.gif`, 10–15 s). If over 5 MB, lower `fps`, `scale`, or `max_colors`.
4. Extract frames at the key transitions (`(<moment output time> - <start>) / <speed>`) to `/tmp/` and inspect them.

Done when `<out>.gif` is 10–15 s and ≤ 5 MB, and its extracted transition frames show legible captions, dashboard panels, and client zone boundaries.
