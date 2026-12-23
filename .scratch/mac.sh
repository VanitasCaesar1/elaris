#!/bin/bash
# mac.sh browser|framework|crates|window: our combined tree on a hosted Mac, and main again for whatever fails.
ALL=6944e5c9262a826bfdd8ccc4adf988b8766cd5f0; MAIN=67f01f7b10733086713ae142a5ee8addb7886b0e; TOOLS=1da241d29b5687cde843428518f6743b2b8ed490
limit() { perl -e 'alarm shift; exec @ARGV' "$@"; }
at() { git checkout -qf --detach "$1" && cargo update --workspace 2>/dev/null; git log --oneline -1; }
sw_vers; sysctl -n machdep.cpu.brand_string hw.ncpu hw.memsize; system_profiler SPDisplaysDataType 2>/dev/null | head -30
mkdir -p up
case $1 in
  browser) target="--bin elaris";;
  framework) target="-p elaris-ui --lib";;
  crates) target="--workspace --exclude elaris --exclude elaris-ui";;
  window)
    mkdir -p "$RUNNER_TEMP/bin"
    for side in main=$TOOLS all=$ALL; do
      at ${side#*=}
      cargo build --release --locked --features elaris-ui/frame-profile 2>&1 | tail -3
      cp target/release/elaris "$RUNNER_TEMP/bin/${side%%=*}"
      cargo build --release --locked -p elaris-ui --example frame_matrix --features frame-profile 2>&1 | tail -3
      cp target/release/examples/frame_matrix "$RUNNER_TEMP/bin/matrix-${side%%=*}"
    done
    for i in 1 2 3; do for side in main all; do "$RUNNER_TEMP/bin/matrix-$side" | sed "s/^/MATRIX $side /"; done; done
    (sleep 14; screencapture -x up/shot.png; ls -la up/shot.png) &
    python3 tools/benchmarks/window_pacing.py "$PWD/out" main="$RUNNER_TEMP/bin/main" all="$RUNNER_TEMP/bin/all" --runs 3 | tee up/pacing.txt | sed 's/^/PACING /'
    for d in out/*/; do cp "$d/capture.json" "up/$(basename "$d").json" 2>/dev/null; done
    for l in out/*/app.log; do echo "== $l"; tail -3 "$l"; done
    exit 0;;
esac
at $ALL
limit 6000 env RUNE_PAINT_KEEP_STRICT=1 cargo test --locked $target --no-fail-fast > all.txt 2>&1
grep -aE '^test .* \.\.\. FAILED|^test result|panicked at|has been running for|^error|could not compile' all.txt | sed 's/^/NEW /'
cp all.txt up/
failed=$(grep -aE '^test .* \.\.\. FAILED' all.txt | sed -E 's/^test (.*) \.\.\. FAILED/\1/' | sort -u)
if [ "$1" = crates ]; then
  cargo clippy --workspace --all-targets --locked -- -D warnings > lint.txt 2>&1; echo "LINT $?"; grep -aE '^(error|warning)' -A6 lint.txt | head -60
  cp lint.txt up/
fi
if [ -n "$failed" ]; then
  at $MAIN
  limit 3000 cargo test --locked $target --no-fail-fast -- --exact $failed > main.txt 2>&1
  grep -aE '^test .* \.\.\. |^test result|panicked at|has been running for|^error|could not compile' main.txt | sed 's/^/MAIN /'
  cp main.txt up/
fi
exit 0
