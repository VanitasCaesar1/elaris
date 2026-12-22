#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Scroll and hover in a real Elaris window, and report each frame's CPU, GPU and screen times.

    window_pacing.py OUT NAME=BINARY [NAME=BINARY ...] [--runs 3] [--only SCENE ...]

Build with `cargo build --release --locked --features elaris-ui/frame-profile`. The app replays the
input inside its own window, so the mouse and keyboard stay free, but the window has to stay visible.
Every trial starts from a new profile under OUT, which must not exist yet.
"""
from __future__ import annotations

import argparse
import json
import os
import signal
import subprocess
import time
from pathlib import Path

WARM, SECONDS, INPUT_HZ = 3.0, 7.0, 120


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
# Each scene's tabs, its number of bookmarks and its input.
SCENES = {
    "settings-scroll": (["elaris://settings/keyboard"], 0, wheel(x=800, y=450)),
    "tabs-scroll": (SITES, 0, wheel(key="tabs-scroll")),
    "tabs-hover": (SITES, 0, hover(120, 200, 740)),
    "bookmarks-scroll": (["elaris://bookmarks"], 5000, wheel(x=800, y=450)),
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


def summarize(frames):
    """The last five seconds of input. The app keeps its last 600 frames, and the last half second is quiet."""
    end = frames[-1]["t"] if frames else 0
    frames = [frame for frame in frames if 0.5e9 <= end - frame["t"] <= 5.5e9]
    if not frames:
        return {"error": "no frames while the input ran"}

    def ms(field):
        return [frame[field] / 1e6 for frame in frames if frame.get(field)]

    row = {"frames": len(frames), "nodes": percentile([frame["nodes"] for frame in frames], 0.5)}
    for name, field in (("cpu", "cpu"), ("gpu", "gpu_render_pass"), ("interval", "observed_present_interval")):
        row[f"{name}_p50"], row[f"{name}_p95"] = percentile(ms(field), 0.5), percentile(ms(field), 0.95)
    # A gap past one and a half refreshes left the previous frame on screen for another one.
    refresh, gaps = percentile(ms("refresh_interval"), 0.5), ms("observed_present_interval")
    row |= {"refresh_ms": refresh, "intervals": len(gaps), "interval_max": max(gaps, default=None)}
    row["long"] = sum(gap > 1.5 * refresh for gap in gaps) if refresh and gaps else None
    return row


def trial(binary, out, scene):
    urls, bookmarks, events = SCENES[scene]
    out.mkdir(parents=True)
    write_profile(out / "data", urls, bookmarks)
    end = WARM + SECONDS + 0.3
    (out / "script.json").write_text(json.dumps([*events, {"t": end, "type": "mark", "name": "end"}]))
    env = os.environ | {"ELARIS_DATA_DIR": str(out / "data"), "RUNE_PERF_CAPTURE": str(out / "capture.json")}
    log = out / "app.log"
    with log.open("w") as output:
        app = subprocess.Popen([binary, "--window-script", str(out / "script.json")], env=env, stdout=output, stderr=output)
        try:
            limit = time.monotonic() + end + 12
            while time.monotonic() < limit and app.poll() is None:
                if any(line in log.read_text(errors="replace") for line in ("rune-mark end", "rune-script-error")):
                    break
                time.sleep(0.2)
        finally:
            app.send_signal(signal.SIGTERM)  # The app writes its capture as it quits.
            try:
                app.wait(timeout=8)
            except subprocess.TimeoutExpired:
                app.kill()
                app.wait()
    text = log.read_text(errors="replace")
    if "rune-mark end" not in text or not (out / "capture.json").exists():
        return {"error": text[-300:] or "the script did not finish"}
    return summarize(json.loads((out / "capture.json").read_text())["frames"])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("out", type=Path)
    parser.add_argument("builds", nargs="+", metavar="NAME=BINARY")
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--only", nargs="+", choices=SCENES, default=list(SCENES))
    args = parser.parse_args()
    builds = dict(build.split("=", 1) for build in args.builds)
    out = args.out.resolve()  # The app only takes an absolute data directory.
    out.mkdir(parents=True)
    results = []
    for run in range(args.runs):
        # Swap the order each time, so a change in the machine's load favours neither build.
        names = list(builds)[:: -1 if run % 2 else 1]
        for scene in args.only:
            for name in names:
                row = {"scene": scene, "build": name, "run": run, "load": os.getloadavg()[0]}
                row |= trial(builds[name], out / f"{scene}-{name}-{run}", scene)
                results.append(row)
                print(json.dumps({k: round(v, 3) if isinstance(v, float) else v for k, v in row.items()}), flush=True)
    (out / "results.json").write_text(json.dumps(results, indent=1))
    raise SystemExit(any("error" in row for row in results))


if __name__ == "__main__":
    main()
