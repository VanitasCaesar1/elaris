#!/usr/bin/env python3
"""Convert an opt-in Elaris UI RUNE_FRAME_LOG JSONL file to a privacy-filtered capture."""
from __future__ import annotations

import argparse
import json
import math
import platform
import subprocess
from datetime import datetime, timezone
from pathlib import Path
from statistics import median
from typing import Any

SCHEMA_VERSION = 1
# Explicit allow-list: live frame logs can include source paths and wake call sites.
FRAME_FIELDS = {
    "window_id", "frame_id", "t", "inputs", "input", "wakes", "wake", "prebuild", "acquire", "build",
    "view", "commit", "layout", "text", "paint", "apply", "upload", "encode",
    "submit", "present", "total", "cpu", "build_cpu", "acquire_cpu", "encode_cpu",
    "submit_cpu", "present_cpu", "nodes", "shaped", "instances", "animating", "why",
    "next", "poll_due", "loop_due", "damage", "whole", "change", "looped", "loop_why",
    "missed", "loop_check", "render_prepare", "frame_interval", "refresh_interval", "target",
    "cpu_present_completed", "presented", "cpu_over_budget", "missed_deadline",
    "view_cpu", "commit_cpu", "layout_cpu", "text_cpu", "paint_cpu", "apply_cpu",
}
DURATION_FIELDS = (
    "total", "cpu", "frame_interval", "refresh_interval", "prebuild", "acquire", "build",
    "view", "commit", "layout", "text", "paint", "apply", "render_prepare", "encode",
    "submit", "present", "view_cpu", "commit_cpu", "layout_cpu", "text_cpu", "paint_cpu", "apply_cpu",
)


def percentile(values: list[float], q: float) -> float | None:
    if not values:
        return None
    values = sorted(values)
    rank = min(max(math.ceil(len(values) * q), 1), len(values))
    return values[rank - 1]


def git_revision(cwd: Path) -> str | None:
    try:
        return subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=cwd, text=True, stderr=subprocess.DEVNULL
        ).strip()
    except (OSError, subprocess.CalledProcessError):
        return None


def load_frames(path: Path) -> list[dict[str, Any]]:
    frames = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        row = json.loads(line)
        if row.get("end"):
            continue
        frames.append({key: row[key] for key in FRAME_FIELDS if key in row})
    return frames


def build_capture(path: Path, backend: str | None, cwd: Path) -> dict[str, Any]:
    frames = load_frames(path)
    metrics = {}
    for field in DURATION_FIELDS:
        values = [float(frame[field]) / 1_000_000 for frame in frames if isinstance(frame.get(field), (int, float))]
        metrics[field + "_ms"] = {
            "sample_count": len(values),
            "mean": sum(values) / len(values) if values else None,
            "median": median(values) if values else None,
            "p95": percentile(values, 0.95),
            "p99": percentile(values, 0.99),
            "min": min(values) if values else None,
            "max": max(values) if values else None,
        }
    return {
        "schema_version": SCHEMA_VERSION,
        "metadata": {
            "captured_at": datetime.now(timezone.utc).isoformat(),
            "build_revision": git_revision(cwd),
            "os": platform.platform(),
            "rendering_backend": backend,
        },
        "frames": frames,
        "aggregates": metrics,
        "limitations": [
            "CPU phase durations come from Elaris UI frame instrumentation.",
            "GPU execution time is unavailable unless reported by a backend query; it is not inferred from submit duration.",
            "Presentation timestamps and refresh targets are not present in the live frame log.",
            "The capture omits source paths, wake call sites, component paths, URLs, page content, and input text.",
        ],
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("frame_log", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--backend", help="Rendering backend label, for example Metal or wgpu")
    parser.add_argument("--repo", type=Path, default=Path.cwd(), help="Repository root used for build revision")
    args = parser.parse_args()
    capture = build_capture(args.frame_log, args.backend, args.repo)
    args.output.write_text(json.dumps(capture, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {len(capture['frames'])} frames to {args.output}")


if __name__ == "__main__":
    main()
