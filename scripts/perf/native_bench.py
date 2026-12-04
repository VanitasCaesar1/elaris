#!/usr/bin/env python3
"""Run matched native integration workloads and aggregate existing frame captures."""
import argparse
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import math
import time

ROOT = Path(__file__).resolve().parents[2]
WORKLOADS = ("ordinary", "native", "mixed", "glass-independent", "glass-grouped")
SCENARIOS = {"ordinary": "native_control_scaling", "native": "native_control_scaling", "mixed": "native_mixed_content", "glass-independent": "native_glass_independent", "glass-grouped": "native_glass_grouped"}


def parse_args(argv=None):
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("workloads", nargs="*")
    p.add_argument("--count", type=int, default=10)
    p.add_argument("--runs", type=int, default=3)
    p.add_argument("--idle-seconds", type=float, default=60)
    p.add_argument("--output", type=Path, default=ROOT / "target/native-bench")
    p.add_argument("--refresh-hz", type=float)
    args = p.parse_args(argv)
    if any(w not in WORKLOADS for w in args.workloads):
        p.error(f"workloads must be selected from: {', '.join(WORKLOADS)}")
    if args.count not in (1, 5, 10, 25, 50, 100) or args.runs < 1 or not math.isfinite(args.idle_seconds) or args.idle_seconds <= 0:
        p.error("count must be supported; runs and idle seconds must be positive")
    if sys.platform != "darwin" and any(w != "ordinary" for w in args.workloads or WORKLOADS):
        p.error("native controls and glass workloads require the macOS AppKit backend")
    return args


def aggregate(captures):
    result = {}
    for name, capture in captures.items():
        frames = capture.get("frames", [])
        # The capture converter preserves frame CPU durations as integer nanoseconds.
        phases = {}
        for phase in ("idle", "active"):
            times = sorted(ns / 1_000_000 for frame in frames
                           if frame.get("phase") == phase and type(ns := frame.get("cpu")) is int and ns >= 0)
            def percentile(q):
                return times[min(len(times)-1, round((len(times)-1)*q))] if times else None
            phases[phase] = {"frame_count": len(times), "cpu_frame_ms_p50": percentile(.5),
                             "cpu_frame_ms_p95": percentile(.95), "cpu_frame_ms_p99": percentile(.99)}
        result[name] = {"runs": len(frames), "phases": phases}
    return result


def capture_workload(binary, raw, workload, count, idle_seconds):
    # Give this process an empty destination. Only publish a capture it just wrote.
    with tempfile.TemporaryDirectory(dir=raw.parent.resolve()) as directory:
        fresh = Path(directory) / "capture.json"
        env = os.environ.copy()
        env.update(
            ELARIS_NATIVE_BENCH_WORKLOAD=workload,
            ELARIS_NATIVE_BENCH_COUNT=str(count),
            ELARIS_NATIVE_BENCH_AUTOMATED="1",
            ELARIS_NATIVE_BENCH_IDLE_SECONDS=str(idle_seconds),
            RUNE_PERF_CAPTURE=str(fresh),
        )
        proc = subprocess.Popen([str(binary)], cwd=ROOT, env=env)
        samples = []
        try:
            while proc.poll() is None:
                try:
                    out = subprocess.check_output(["ps", "-p", str(proc.pid), "-o", "rss=,pcpu="], text=True).split()
                    if len(out) == 2:
                        samples.append([int(out[0]), float(out[1])])
                except subprocess.CalledProcessError:
                    pass
                time.sleep(1)
        finally:
            proc.wait()
        captured = fresh.is_file()
        if proc.returncode == 0 and captured:
            fresh.replace(raw)
        return proc.returncode, captured, samples


def main(argv=None):
    args = parse_args(argv)
    workloads = args.workloads or list(WORKLOADS)
    args.output = args.output.resolve()
    args.output.mkdir(parents=True, exist_ok=True)
    build = subprocess.run(["cargo", "build", "--locked", "--release", "-p", "elaris-ui", "--example", "native_integration_bench", "--features", "frame-profile"], cwd=ROOT)
    if build.returncode:
        return build.returncode
    binary = ROOT / "target/release/examples/native_integration_bench"
    failures, captures = [], {}
    for workload in workloads:
        for run in range(1, args.runs + 1):
            stem = f"{workload}-{args.count}-run{run}"
            raw, normalized = args.output / f"{stem}.raw.json", args.output / f"{stem}.json"
            raw.unlink(missing_ok=True)
            normalized.unlink(missing_ok=True)
            returncode, captured, samples = capture_workload(binary, raw, workload, args.count, args.idle_seconds)
            if returncode or not captured:
                failures.append(f"{stem}: process exit {returncode}; capture {'present' if captured else 'missing'}")
                continue
            sample_path = args.output / f"{stem}.process.json"
            sample_path.write_text(json.dumps({"samples": samples, "rss_kib_p95": sorted(x[0] for x in samples)[int(.95*(len(samples)-1))] if samples else None, "cpu_percent_mean": statistics.mean(x[1] for x in samples) if samples else None}, indent=2)+"\n")
            cmd = [sys.executable, str(ROOT / "tools/perf/frame_capture.py"), str(raw), str(normalized), "--scenario", SCENARIOS[workload], "--build-configuration", "release", "--backend", "Metal" if sys.platform == "darwin" else "wgpu"]
            if args.refresh_hz: cmd += ["--display-refresh-hz", str(args.refresh_hz)]
            try:
                source = json.loads(raw.read_text(encoding="utf-8"))
                if not isinstance(source.get("frames"), list) or not source["frames"]:
                    raise ValueError("capture has no frames")
                metadata = source.setdefault("metadata", {})
                metadata["benchmark"] = {"workload": workload, "count": args.count, "run": run,
                    "idle_seconds": args.idle_seconds, "build_revision": revision()}
                for frame in source["frames"]:
                    frame["phase"] = "idle" if frame.get("t", 0) < (args.idle_seconds + 1.5) * 1_000_000_000 else "active"
                raw.write_text(json.dumps(source, indent=2) + "\n", encoding="utf-8")
                subprocess.run(cmd, cwd=ROOT, check=True, capture_output=True, text=True)
                converted = json.loads(normalized.read_text(encoding="utf-8"))
                if not converted.get("frames"):
                    raise ValueError("normalized capture has no frames")
                converted["metadata"]["benchmark"] = metadata["benchmark"]
                for frame, original in zip(converted["frames"], source["frames"]):
                    frame["phase"] = original["phase"]
                normalized.write_text(json.dumps(converted, indent=2) + "\n", encoding="utf-8")
                captures[stem] = converted
            except (subprocess.CalledProcessError, json.JSONDecodeError, OSError, ValueError) as exc:
                failures.append(f"{stem}: normalization failed: {exc}")
    report = {"count": args.count, "requested_runs": args.runs, "results": aggregate(captures), "failures": failures, "limitations": ["AppKit windows are launched in the current logged-in session", "GPU/pass timing and presentation values depend on capture instrumentation", "native object lifecycle counts require host-side Instruments validation"]}
    (args.output / "summary.json").write_text(json.dumps(report, indent=2)+"\n")
    (args.output / "summary.md").write_text("# Native integration benchmark\n\n" + "\n".join(f"- **{k}:** idle p50 {v['phases']['idle']['cpu_frame_ms_p50']} ms; active p50 {v['phases']['active']['cpu_frame_ms_p50']} ms" for k,v in report["results"].items()) + "\n\n" + "\n".join(f"- Failed: {x}" for x in failures) + "\n")
    print(f"Results: {args.output}\nCompleted {len(captures)} runs; failures {len(failures)}")
    return 1 if failures else 0

def revision():
    return subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()

if __name__ == "__main__":
    raise SystemExit(main())
