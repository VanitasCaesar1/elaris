#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Compare two builds of the frame_matrix example.

    python3 tools/benchmarks/compare_matrix.py BEFORE AFTER [--rounds 5] [--frames 120] [--only NAME]

Runs the binaries in turn (before, after, after, before, ...) so drift in the machine falls on
both. Pass the same binary twice first: what differs then is this machine's noise. A change is
marked `*` when it is larger than both sides' spread between runs. Instructions must also move by
more than 1%, and milliseconds need five rounds as well.
"""

import argparse
import json
import statistics
import subprocess
import sys

# Instructions nearly repeat from run to run, milliseconds depend on what else the machine is
# doing, and counts repeat exactly.
INSTRUCTIONS = ("update", "prepare", "encode", "submit")
MILLISECONDS = ("cpu_ms", "gpu_ms")
METRICS = (
    *INSTRUCTIONS,
    *MILLISECONDS,
    "allocs",
    "instances",
    "passes",
    "draws",
    "pipelines",
    "buffers",
    "textures",
    "scissors",
    "blits",
)
# Fewer runs than this say nothing about milliseconds.
TIMING_ROUNDS = 5


def parse(output):
    """{workload: (pixels, metrics)} from one `frame_matrix --json` run."""
    rows = [json.loads(line) for line in output.splitlines() if line.startswith("{")]
    return {row["workload"]: (row["pixels"], row["metrics"]) for row in rows}


def order(rounds):
    """Which side runs when: 0 1, 1 0, 0 1, ..."""
    return [side for turn in range(rounds) for side in ((0, 1) if turn % 2 == 0 else (1, 0))]


def compare(before, after):
    """Rows of (workload, metric, before, after, change, beyond noise), and pixel problems.

    `before` and `after` are lists of `parse` results, one for each run.
    """
    rows, problems = [], []
    for workload in [*before[0], *(name for name in after[0] if name not in before[0])]:
        if workload not in before[0] or workload not in after[0]:
            problems.append(f"{workload}: only in {'after' if workload in after[0] else 'before'}")
            continue
        hashes = [{run[workload][0] for run in side} for side in (before, after)]
        for name, seen in zip(("before", "after"), hashes):
            if len(seen) > 1:
                problems.append(f"{workload}: pixels differ between runs of {name}")
        if hashes[0] != hashes[1]:
            problems.append(f"{workload}: pixels differ between the builds")
        for metric in METRICS:
            sides = [[run[workload][1].get(metric) for run in side] for side in (before, after)]
            if any(value is None for side in sides for value in side):
                continue
            old, new = map(statistics.median, sides)
            if old == new == 0:
                continue
            spread = max(max(side) - min(side) for side in sides)
            floor = 0.01 * abs(old) if metric in INSTRUCTIONS + MILLISECONDS else 0
            real = abs(new - old) > max(spread, floor)
            if metric in MILLISECONDS:
                real = real and len(before) >= TIMING_ROUNDS and len(after) >= TIMING_ROUNDS
            rows.append((workload, metric, old, new, (new - old) / old if old else None, real))
    return rows, problems


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("before")
    parser.add_argument("after")
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--frames", type=int, default=120)
    parser.add_argument("--only")
    parser.add_argument("--all", action="store_true", help="also print what did not change")
    args = parser.parse_args()
    options = ["--json", "--frames", str(args.frames)] + (["--only", args.only] if args.only else [])
    runs = ([], [])
    for side in order(args.rounds):
        binary = (args.before, args.after)[side]
        done = subprocess.run([binary, *options], check=True, stdout=subprocess.PIPE, text=True)
        runs[side].append(parse(done.stdout))
    if not runs[0][0]:
        parser.error("no workload ran")
    rows, problems = compare(*runs)
    print(f"{'workload':<16}{'metric':<11}{'before':>12}{'after':>12}{'change':>9}")
    for workload, metric, old, new, change, real in rows:
        if real or args.all:
            text = "new" if change is None else f"{change:+.1%}"
            print(f"{workload:<16}{metric:<11}{old:>12.2f}{new:>12.2f}{text:>9}{' *' if real else ''}")
    if not any(row[5] for row in rows):
        print("no change beyond noise")
    for problem in problems:
        print(problem)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
