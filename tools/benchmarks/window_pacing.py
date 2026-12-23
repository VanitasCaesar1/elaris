#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Scroll and hover in a real Elaris window, and report each frame's CPU, GPU and screen times.

    window_pacing.py OUT NAME=BINARY [NAME=BINARY ...] [--runs 3] [--only SCENE ...]
    window_pacing.py OUT --again

Build with `cargo build --release --locked --features elaris-ui/frame-profile`. The app replays the
input inside its own window, so the mouse and keyboard stay free, but the window has to stay visible.
Every trial starts from a new profile under OUT, which must not exist yet. `--again` works the
results out of the captures already in OUT, without opening a window.
"""
from __future__ import annotations

import argparse
import json
import os
import signal
import subprocess
import time
from collections import Counter
from itertools import groupby
from pathlib import Path
from statistics import mean, median

WARM, SECONDS, INPUT_HZ = 3.0, 7.0, 120
SETTLE, IDLE = 10.0, 30.0
# The app keeps this many of its latest frames (`FRAME_CAPACITY`).
HISTORY = 600


def wheel(**where):
    """540 points down in one second, then back up in the next."""
    return [
        {"t": WARM + i / INPUT_HZ, "type": "wheel", "dy": 4.5 if i // INPUT_HZ % 2 else -4.5, **where}
        for i in range(int(SECONDS * INPUT_HZ))
    ]


def hover(x, top, bottom):
    """From the bottom to the top in one second, then back."""
    return [
        {"t": WARM + i / INPUT_HZ, "type": "move", "x": x, "y": bottom - (bottom - top) * abs(i / INPUT_HZ % 2 - 1)}
        for i in range(int(SECONDS * INPUT_HZ))
    ]


SITES = [f"https://site-{i}.example/" for i in range(60)]
# Each scene's tabs, its number of bookmarks and its input. One without input should draw nothing.
SCENES = {
    "settings-scroll": (["elaris://settings/keyboard"], 0, wheel(x=800, y=450)),
    "tabs-scroll": (SITES, 0, wheel(key="tabs-scroll")),
    "tabs-hover": (SITES, 0, hover(120, 200, 740)),
    "bookmarks-scroll": (["elaris://bookmarks"], 5000, wheel(x=800, y=450)),
    "idle": (SITES[:1], 0, []),
    "idle-60-tabs": (SITES, 0, []),
}


def write_profile(data, urls, bookmarks):
    data.mkdir()
    (data / "setup.started").touch()  # Without it the window shows first-run setup.
    tabs = [{"url": url, "title": f"Site {i}", "favicon": None} for i, url in enumerate(urls)]
    window = {"version": 5, "active_tab": 0, "favourites": [], "tabs": tabs}
    (data / "session.json").write_text(json.dumps({"format": 1, "restore_on_launch": True, "windows": [window]}))
    if bookmarks:
        rows = (f'[[bar]]\ntitle = "Link {i}"\nurl = "https://example.com/{i}"\n' for i in range(bookmarks))
        (data / "bookmarks.toml").write_text("version = 1\n\n" + "\n".join(rows))


def percentile(values, q):
    values = sorted(values)
    return values[int((len(values) - 1) * q + 0.5)] if values else None


def spread(name, values):
    return {
        f"{name}_p50": percentile(values, 0.5), f"{name}_p95": percentile(values, 0.95),
        f"{name}_mean": mean(values) if values else None, f"{name}_max": max(values, default=None),
    }


def summarize(frames):
    """The last five seconds of input: the half second after it is quiet."""
    end, kept = frames[-1]["t"] if frames else 0, len(frames)
    frames = [frame for frame in frames if 0.5e9 <= end - frame["t"] <= 5.5e9]
    if not frames:
        return {"error": "no frames while the input ran"}
    seconds = (frames[-1]["t"] - frames[0]["t"]) / 1e9
    # Over 120 frames a second the history itself is shorter.
    if seconds < 4.5 and kept < HISTORY:
        return {"error": f"drew for {seconds:.1f} of the 5 seconds: was the window covered?"}

    def ms(field):
        return [frame[field] / 1e6 for frame in frames if frame.get(field)]

    refresh, gaps = percentile(ms("refresh_interval"), 0.5), ms("observed_present_interval")
    row = {"frames": len(frames), "seconds": seconds, "refresh_ms": refresh, "nodes": percentile([frame["nodes"] for frame in frames], 0.5)}
    row |= {"window": frames[-1].get("window_pixels"), "scale": frames[-1].get("scale")}
    row |= spread("cpu", ms("cpu")) | spread("gpu", ms("gpu_render_pass")) | {"gpu_frames": len(ms("gpu_render_pass"))}
    row |= spread("interval", gaps) | {"intervals": len(gaps)}
    # A gap past one and a half refreshes left the previous frame on screen for another one.
    row["long"] = sum(gap > 1.5 * refresh for gap in gaps) if refresh and gaps else None

    shown = [frame for frame in frames if frame.get("presented")]
    # From the start of a frame until it was on screen, and from the first thing that asked for it.
    row |= spread("screen", [(frame["presented"] - frame["t"]) / 1e6 for frame in shown])
    row |= spread("response", [(frame["presented"] - frame["t"] + frame["request_to_processing"]) / 1e6 for frame in shown if frame.get("request_to_processing") is not None])
    # On screen a refresh or more after the one it was drawn for, and the longest that lasted.
    late = [frame["presentation_offset_ns"] / 1e6 > refresh / 2 for frame in shown if refresh and frame.get("presentation_offset_ns") is not None]
    row["late"] = mean(late) if late else None
    row["late_seconds"] = max((len(list(run)) for behind, run in groupby(late) if behind), default=0) * refresh / 1000 if late else None
    if not shown:
        row["note"] = "this system does not say when a frame was on screen"

    # An older capture says neither how much of the window a frame drew nor why.
    if row["window"] and all(row["window"]):
        area = row["window"][0] * row["window"][1]
        row["drawn_p50"] = percentile([1.0 if frame["redraw_pixels"] is None else frame["redraw_pixels"] / area for frame in frames], 0.5)
        row["whole"] = dict(Counter(frame["whole"] or "unknown" for frame in frames if frame["redraw_pixels"] is None).most_common())
    return row


def summarize_idle(frames):
    """How often a window drew that had nothing to draw."""
    if not frames:
        return {"error": "no frames"}
    # Its first frame starts the clock, unless later ones already pushed that out of the history.
    since = frames[0]["t"] + SETTLE * 1e9 if len(frames) < HISTORY else frames[-1]["t"] - IDLE * 1e9
    return {"idle_frames": sum(frame["t"] > since for frame in frames)}


def cpu_seconds(pid):
    """The CPU time the app's own process has used, in steps of 10 ms."""
    stat = Path(f"/proc/{pid}/stat")
    if stat.exists():
        user, system = stat.read_text().rpartition(")")[2].split()[11:13]
        return (int(user) + int(system)) / os.sysconf("SC_CLK_TCK")
    minutes, seconds = subprocess.check_output(["ps", "-o", "time=", "-p", str(pid)], text=True).split(":")
    return int(minutes) * 60 + float(seconds)


def trial(binary, out, scene):
    urls, bookmarks, events = SCENES[scene]
    out.mkdir(parents=True)
    write_profile(out / "data", urls, bookmarks)
    start, seconds = (WARM, SECONDS) if events else (SETTLE, IDLE)
    marks = [{"t": start, "type": "mark", "name": "start"}, {"t": start + seconds, "type": "mark", "name": "end"}]
    script = sorted([*events, *marks, {"t": start + seconds + 0.3, "type": "mark", "name": "quit"}], key=lambda event: event["t"])
    (out / "script.json").write_text(json.dumps(script))
    env = os.environ | {"ELARIS_DATA_DIR": str(out / "data"), "RUNE_PERF_CAPTURE": str(out / "capture.json")}
    log, used = out / "app.log", {}
    with log.open("w") as output:
        app = subprocess.Popen([binary, "--window-script", str(out / "script.json")], env=env, stdout=output, stderr=output)
        try:
            limit = time.monotonic() + start + seconds + 12
            while time.monotonic() < limit and app.poll() is None:
                text = log.read_text(errors="replace")
                for mark in ("start", "end"):
                    if f"rune-mark {mark}" in text and mark not in used:
                        used[mark] = cpu_seconds(app.pid)
                if "rune-mark quit" in text or "rune-script-error" in text:
                    break
                time.sleep(0.1)
        finally:
            app.send_signal(signal.SIGTERM)  # The app writes its capture as it quits.
            try:
                app.wait(timeout=8)
            except subprocess.TimeoutExpired:
                app.kill()
                app.wait()
    text = log.read_text(errors="replace")
    if "rune-mark quit" not in text or not (out / "capture.json").exists():
        return {"error": text[-300:] or "the script did not finish"}
    return {"process_cpu": (used["end"] - used["start"]) / seconds} | read(out, scene)


def read(out, scene):
    capture = json.loads((out / "capture.json").read_text())
    summary = summarize(capture["frames"]) if SCENES[scene][2] else summarize_idle(capture["frames"])
    return {"revision": capture["metadata"].get("build_revision"), **summary}


# What the table shows of each scene: a title, a field and how to write it.
COLUMNS = [
    ("CPU ms p50", "cpu_p50", "{:.2f}"), ("CPU ms p95", "cpu_p95", "{:.2f}"), ("GPU ms p95", "gpu_p95", "{:.2f}"),
    ("To screen ms p50", "screen_p50", "{:.1f}"), ("Late frames", "late", "{:.0%}"), ("Longest late", "late_seconds", "{:.1f} s"),
    ("Long intervals", "long", "{:.0f}"), ("Window drawn", "drawn_p50", "{:.1%}"), ("App CPU", "process_cpu", "{:.1%}"),
    ("Idle frames", "idle_frames", "{:.0f}"),
]


def table(results):
    """A Markdown row for each build's scene: the median of its runs, and their range."""
    rows = {}
    for row in results:
        rows.setdefault((row["scene"], row["build"]), []).append(row)
    lines = ["| Scene | Build | " + " | ".join(title for title, _, _ in COLUMNS) + " |", "| --- | --- |" + " ---: |" * len(COLUMNS)]
    for (scene, build), runs in rows.items():
        cells = []
        for _, field, form in COLUMNS:
            values = [run[field] for run in runs if run.get(field) is not None]
            text = form.format(median(values)) if values else "–"
            cells.append(text if len(values) < 2 or min(values) == max(values) else f"{text} ({form.format(min(values))}–{form.format(max(values))})")
        lines.append(f"| {scene} | {build} | " + " | ".join(cells) + " |")
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("out", type=Path)
    parser.add_argument("builds", nargs="*", metavar="NAME=BINARY")
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--only", nargs="+", choices=SCENES, default=list(SCENES))
    parser.add_argument("--again", action="store_true", help="summarize the captures already in OUT")
    args = parser.parse_args()
    if args.again == bool(args.builds):
        parser.error("name the builds to run, or pass --again to read OUT")
    builds = dict(build.split("=", 1) for build in args.builds)
    out = args.out.resolve()  # The app only takes an absolute data directory.
    results = json.loads((out / "results.json").read_text()) if args.again else []
    for row in results:
        if "error" not in row:
            row |= read(out / f"{row['scene']}-{row['build']}-{row['run']}", row["scene"])
    if builds:
        out.mkdir(parents=True)
    for run in range(args.runs if builds else 0):
        # Swap the order each time, so a change in the machine's load favours neither build.
        names = list(builds)[:: -1 if run % 2 else 1]
        for scene in args.only:
            for name in names:
                row = {"scene": scene, "build": name, "run": run, "load": os.getloadavg()[0]}
                row |= trial(builds[name], out / f"{scene}-{name}-{run}", scene)
                results.append(row)
                print(json.dumps({k: round(v, 3) if isinstance(v, float) else v for k, v in row.items()}), flush=True)
    (out / "results.json").write_text(json.dumps(results, indent=1))
    print(table(results), "", "– is not measured: neither the scene, this system nor this build tells.", sep="\n")
    raise SystemExit(any("error" in row for row in results))


if __name__ == "__main__":
    main()
