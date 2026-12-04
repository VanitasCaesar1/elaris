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
import time

ROOT = Path(__file__).resolve().parents[2]
WORKLOADS = ("ordinary", "native", "mixed", "glass-independent", "glass-grouped")
SCENARIOS = {"ordinary": "native_control_scaling", "native": "native_control_scaling", "mixed": "native_mixed_content", "glass-independent": "native_glass_independent", "glass-grouped": "native_glass_grouped"}


def parse_args(argv=None):
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("workloads", nargs="*")
    p.add_argument("--count", type=int, default=10)
    p.add_argument("--runs", type=int, default=3)
    p.add_argument("--output", type=Path, default=ROOT / "target/native-bench")
    p.add_argument("--refresh-hz", type=float)
    args = p.parse_args(argv)
    if any(w not in WORKLOADS for w in args.workloads):
        p.error(f"workloads must be selected from: {', '.join(WORKLOADS)}")
    if not 1 <= args.count <= 100 or args.runs < 1:
        p.error("count must be 1..100 and runs must be positive")
    return args


def aggregate(captures):
    result = {}
    for name, capture in captures.items():
        frames = capture.get("frames", [])
        # The capture converter preserves frame CPU durations as integer nanoseconds.
        times = sorted(ns / 1_000_000 for frame in frames if type(ns := frame.get("cpu")) is int and ns >= 0)
        def percentile(q):
            return times[min(len(times)-1, round((len(times)-1)*q))] if times else None
        result[name] = {"runs": len(frames), "cpu_frame_ms_p50": percentile(.5), "cpu_frame_ms_p95": percentile(.95), "cpu_frame_ms_p99": percentile(.99)}
    return result


def capture_workload(binary, raw, workload, count):
    # Give this process an empty destination. Only publish a capture it just wrote.
    with tempfile.TemporaryDirectory(dir=raw.parent.resolve()) as directory:
        fresh = Path(directory) / "capture.json"
        env = os.environ.copy()
        env.update(
            ELARIS_NATIVE_BENCH_WORKLOAD=workload,
            ELARIS_NATIVE_BENCH_COUNT=str(count),
            ELARIS_NATIVE_BENCH_AUTOMATED="1",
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
    args.output.mkdir(parents=True, exist_ok=True)
    subprocess.run(["cargo", "build", "--locked", "--release", "-p", "elaris-ui", "--example", "native_integration_bench", "--features", "frame-profile"], cwd=ROOT, check=True)
    binary = ROOT / "target/release/examples/native_integration_bench"
    failures, captures = [], {}
    for workload in workloads:
        for run in range(1, args.runs + 1):
            stem = f"{workload}-{args.count}-run{run}"
            raw, normalized = args.output / f"{stem}.raw.json", args.output / f"{stem}.json"
            returncode, captured, samples = capture_workload(binary, raw, workload, args.count)
            if returncode or not captured:
                failures.append(f"{stem}: process exit {returncode}; capture {'present' if captured else 'missing'}")
                continue
            sample_path = args.output / f"{stem}.process.json"
            sample_path.write_text(json.dumps({"samples": samples, "rss_kib_p95": sorted(x[0] for x in samples)[int(.95*(len(samples)-1))] if samples else None, "cpu_percent_mean": statistics.mean(x[1] for x in samples) if samples else None}, indent=2)+"\n")
            cmd = [sys.executable, str(ROOT / "tools/perf/frame_capture.py"), str(raw), str(normalized), "--scenario", SCENARIOS[workload], "--build-configuration", "release", "--backend", "Metal" if sys.platform == "darwin" else "wgpu"]
            if args.refresh_hz: cmd += ["--display-refresh-hz", str(args.refresh_hz)]
            try:
                subprocess.run(cmd, cwd=ROOT, check=True, capture_output=True, text=True)
                captures[stem] = json.loads(normalized.read_text())
            except (subprocess.CalledProcessError, json.JSONDecodeError) as exc:
                failures.append(f"{stem}: normalization failed: {exc}")
    report = {"count": args.count, "requested_runs": args.runs, "results": aggregate(captures), "failures": failures, "limitations": ["AppKit windows are launched in the current logged-in session", "GPU/pass timing and presentation values depend on capture instrumentation", "native object lifecycle counts require host-side Instruments validation"]}
    (args.output / "summary.json").write_text(json.dumps(report, indent=2)+"\n")
    (args.output / "summary.md").write_text("# Native integration benchmark\n\n" + "\n".join(f"- **{k}:** {v['runs']} frames; CPU p50 {v['cpu_frame_ms_p50']} ms, p95 {v['cpu_frame_ms_p95']} ms, p99 {v['cpu_frame_ms_p99']} ms" for k,v in report["results"].items()) + "\n\n" + "\n".join(f"- Failed: {x}" for x in failures) + "\n")
    print(f"Results: {args.output}\nCompleted {len(captures)} runs; failures {len(failures)}")
    return 1 if failures else 0

if __name__ == "__main__":
    raise SystemExit(main())
