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

SCHEMA_VERSION = 2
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
    "request_to_processing", "presentation_offset_ns", "observed_present_interval",
    "presentation_classification", "invalidation_requests", "coalesced_requests",
    "invalidation_distinct_causes", "layout_requests", "paint_requests", "external_surface_requests",
    "invalidation_causes",
    "active_animation_tracks", "animation_tracks_started", "animation_tracks_retargeted",
    "animation_tracks_completed", "animation_tracks_cancelled", "animation_update",
    "animation_update_cpu", "animation_sources", "animation_source_association",
}
DURATION_FIELDS = (
    "total", "cpu", "frame_interval", "refresh_interval", "request_to_processing",
    "observed_present_interval", "prebuild", "acquire", "build",
    "view", "commit", "layout", "text", "paint", "apply", "render_prepare", "encode",
    "submit", "present", "view_cpu", "commit_cpu", "layout_cpu", "text_cpu", "paint_cpu", "apply_cpu",
    "animation_update", "animation_update_cpu",
)
REDRAW_REASONS = {
    "initial_window", "pointer_input", "keyboard_input", "reactive_state", "animation",
    "window_resize", "layout_invalidation", "paint_invalidation", "theme_change",
    "external_surface_update", "overlay_update", "explicit_request", "platform_request",
    "unclassified",
}
MOTION_SOURCES = {
    0: "unclassified", 1: "sidebar", 2: "tabs", 3: "hover", 4: "panels", 5: "split_view",
    6: "favourites", 7: "downloads", 8: "loading", 9: "animated_icons", 10: "viewport",
    11: "browser_chrome",
}


def percentile(values: list[float], q: float) -> float | None:
    if not values:
        return None
    values = sorted(values)
    rank = min(max(math.ceil(len(values) * q), 1), len(values))
    return values[rank - 1]


def invalidation_statistics(frames: list[dict[str, Any]]) -> dict[str, Any]:
    windows: dict[str, list[dict[str, Any]]] = {}
    for frame in frames:
        key = str(frame.get("window_id", 0))
        windows.setdefault(key, []).append(frame)

    result = {}
    for window_id, rows in windows.items():
        rows.sort(key=lambda row: row.get("t", 0))
        timestamps = [row.get("t") for row in rows]
        timestamps_available = all(isinstance(at, int) for at in timestamps)
        elapsed_ns = max(timestamps) - min(timestamps) if timestamps_available and timestamps else 0
        elapsed_seconds = elapsed_ns / 1_000_000_000 if elapsed_ns > 0 else None

        def sum_field(field: str) -> int | None:
            values = [row.get(field) for row in rows]
            if not all(isinstance(value, int) for value in values):
                return None
            return sum(values)

        total_requests = sum_field("invalidation_requests")
        coalesced_requests = sum_field("coalesced_requests")
        layout_requests = sum_field("layout_requests")
        paint_requests = sum_field("paint_requests")
        external_requests = sum_field("external_surface_requests")

        active = [
            isinstance(row.get("active_animation_tracks"), int) and row["active_animation_tracks"] > 0
            for row in rows
        ]
        activity_available = all(isinstance(row.get("active_animation_tracks"), int) for row in rows)
        active_frames = sum(active) if activity_available else None
        idle_frames = len(rows) - active_frames if active_frames is not None else None
        active_requests = None
        idle_requests = None
        if activity_available and all(isinstance(row.get("invalidation_requests"), int) for row in rows):
            active_requests = sum(row["invalidation_requests"] for row, is_active in zip(rows, active) if is_active)
            idle_requests = sum(row["invalidation_requests"] for row, is_active in zip(rows, active) if not is_active)

        active_rows = [row for row, is_active in zip(rows, active) if is_active]
        active_ns = sum(
            max(0, later.get("t", 0) - earlier.get("t", 0))
            for earlier, later in zip(active_rows, active_rows[1:])
        )
        active_fps = (
            (len(active_rows) - 1) / (active_ns / 1_000_000_000)
            if activity_available and timestamps_available and len(active_rows) > 1 and active_ns > 0 else None
        )

        causes = None
        if all(isinstance(row.get("invalidation_causes"), list) for row in rows):
            cause_counts = {reason: {"requests": 0, "frames": 0} for reason in sorted(REDRAW_REASONS)}
            for row in rows:
                seen = set()
                for cause in row["invalidation_causes"]:
                    if not isinstance(cause, dict):
                        continue
                    reason, requests = cause.get("reason"), cause.get("requests")
                    if not isinstance(reason, str) or reason not in REDRAW_REASONS or not isinstance(requests, int):
                        continue
                    cause_counts[reason]["requests"] += requests
                    seen.add(reason)
                for reason in seen:
                    cause_counts[reason]["frames"] += 1
            causes = [
                {
                    "reason": reason,
                    **counts,
                    "requests_per_second": counts["requests"] / elapsed_seconds if elapsed_seconds else None,
                }
                for reason, counts in cause_counts.items()
            ]

        result[window_id] = {
            "total_requests": total_requests,
            "coalesced_requests": coalesced_requests,
            "layout_requests": layout_requests,
            "paint_requests": paint_requests,
            "external_surface_requests": external_requests,
            "redraw_requests_per_second": total_requests / elapsed_seconds if total_requests is not None and elapsed_seconds else None,
            "frames_with_active_tracks": active_frames,
            "frames_without_active_tracks": idle_frames,
            "requests_on_frames_with_active_tracks": active_requests,
            "requests_on_frames_without_active_tracks": idle_requests,
            "rendered_frames_per_second_during_animation": active_fps,
            "causes": causes,
        }
    return result


def git_revision(cwd: Path) -> str | None:
    try:
        return subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=cwd, text=True, stderr=subprocess.DEVNULL
        ).strip()
    except (OSError, subprocess.CalledProcessError):
        return None


def load_frames(path: Path) -> list[dict[str, Any]]:
    text = path.read_text(encoding="utf-8")
    try:
        capture = json.loads(text)
    except json.JSONDecodeError:
        capture = None
    if isinstance(capture, dict) and isinstance(capture.get("frames"), list):
        version = capture.get("schema_version")
        if version not in (1, 2):
            raise ValueError(f"unsupported capture schema version: {version!r}")
        rows = capture["frames"]
    else:
        rows = [json.loads(line) for line in text.splitlines() if line.strip()]
    frames = []
    for row in rows:
        if not isinstance(row, dict) or row.get("end"):
            continue
        safe = {key: row[key] for key in FRAME_FIELDS if key in row}
        if isinstance(safe.get("invalidation_causes"), list):
            safe["invalidation_causes"] = [
                {"reason": cause["reason"], "requests": cause["requests"]}
                for cause in safe["invalidation_causes"]
                if isinstance(cause, dict)
                and isinstance(cause.get("reason"), str)
                and cause.get("reason") in REDRAW_REASONS
                and isinstance(cause.get("requests"), int)
            ]
        if safe.get("presentation_classification") is not None and (
            not isinstance(safe["presentation_classification"], str)
            or safe["presentation_classification"] not in {"on_time", "late_within_refresh", "late_by_refresh"}
        ):
            safe["presentation_classification"] = None
        if safe.get("animation_source_association") not in {
            "no_active_source", "single_active_source", "multiple_active_sources",
        }:
            safe.pop("animation_source_association", None)
        if "animation_sources" in safe and safe["animation_sources"] is not None and not isinstance(safe["animation_sources"], list):
            safe.pop("animation_sources")
        if isinstance(safe.get("animation_sources"), list):
            sources = []
            for source in safe["animation_sources"]:
                if not isinstance(source, dict):
                    continue
                source_id = source.get("id")
                if not isinstance(source_id, int) or isinstance(source_id, bool) or source_id not in MOTION_SOURCES:
                    continue
                item = {"id": source_id, "name": MOTION_SOURCES[source_id]}
                for field in (
                    "tracks_started", "tracks_retargeted", "tracks_completed", "tracks_cancelled",
                    "active_tracks", "hidden_active_tracks", "animation_redraw_requests_associated",
                ):
                    value = source.get(field)
                    if isinstance(value, int) and not isinstance(value, bool) and value >= 0:
                        item[field] = value
                sources.append(item)
            safe["animation_sources"] = sources
        frames.append(safe)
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
        "window_invalidation_statistics": invalidation_statistics(frames),
        "limitations": [
            "CPU phase durations come from Elaris UI frame instrumentation.",
            "GPU execution time is unavailable unless reported by a backend query; it is not inferred from submit duration.",
            "Presentation classifications require matching target, refresh interval, and platform feedback; late feedback alone does not prove a visible dropped frame.",
            "Schema v1 captures and current frame logs are accepted; output uses schema v2 and retains unavailable values as null.",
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
