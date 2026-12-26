#!/usr/bin/env bash
# Opens tabs on macOS and prints how long each page took to load and what its processes hold. See ../tab-cost.md.
# Usage: benchmarks/scripts/tab-cost.sh PAGE TABS [RULES_FILE...]
# ELARIS_ENGINE_DIR is the checkout whose engine to measure, this one by default. Both need the same Ladybird pin.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
page="${1:?usage: benchmarks/scripts/tab-cost.sh PAGE TABS [RULES_FILE...]}"
tabs="${2:?usage: benchmarks/scripts/tab-cost.sh PAGE TABS [RULES_FILE...]}"
shift 2
engine="${ELARIS_ENGINE_DIR:-$root}"
app="$engine/build/cpp-ladybird/bin/Ladybird.app/Contents"
export DYLD_LIBRARY_PATH="$engine/build/cpp-ladybird/lib:$engine/vendor/ladybird/Build/release/vcpkg_installed/arm64-osx-dynamic/lib"

(cd "$root" && ELARIS_LADYBIRD_LIB_DIR="$root/build/cpp-ladybird/lib" \
    cargo build --quiet --locked --features ladybird-bridge --example ladybird_tab_cost)
target="$(cd "$root" && cargo metadata --locked --no-deps --format-version 1 | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')"

work="$(mktemp -d)"
host="" keeper=""
trap 'kill $host $keeper 2>/dev/null || true; wait 2>/dev/null || true; rm -rf "$work" "$app/MacOS/tab-cost"' EXIT
# Ladybird finds its helper processes next to the executable.
cp "$target/debug/examples/ladybird_tab_cost" "$app/MacOS/tab-cost"
mkfifo "$work/input"
sleep 3600 >"$work/input" &
keeper=$!
ELARIS_TAB_COST_HOLD=1 "$app/MacOS/tab-cost" "$app/Resources" "$work/profile" "$page" "$tabs" "$@" \
    >"$work/output" 2>"$work/errors" <"$work/input" &
host=$!
until grep -q '^holding' "$work/output"; do
    kill -0 "$host" 2>/dev/null || { cat "$work/errors" >&2; exit 1; }
    sleep 0.5
done

grep -E '^(load median|[0-9]+ rules)' "$work/output"
footprint_mb() {
    footprint -f bytes -p "$1" 2>/dev/null | sed -nE 's/.*Footprint: ([0-9]+) B.*/\1/p' | head -1 | awk '{ print $1 / 1048576 }'
}
for pid in $(pgrep -P "$host" ladybird-render); do
    echo "$(ps -o rss=,time= -p "$pid") $(footprint_mb "$pid")"
done | awk '{ split($2, t, ":"); rss += $1 / 1024; cpu += t[1] * 60 + t[2]; footprint += $3; n++ }
    END { printf "%d page processes, mean: %.1f MB footprint, %.1f MB resident, %.3f s CPU\n", n, footprint / n, rss / n, cpu / n }'
printf 'browser process: %.1f MB footprint\n' "$(footprint_mb "$host")"
