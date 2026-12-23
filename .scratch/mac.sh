#!/bin/bash
# mac.sh browser|framework|crates|parts|window: our combined tree on a hosted Mac, and main again for whatever fails.
ALL=e33d2528b92b9711e86cb3fa3002826feefb0121; MAIN=67f01f7b10733086713ae142a5ee8addb7886b0e; TOOLS=1da241d29b5687cde843428518f6743b2b8ed490
limit() { perl -e 'alarm shift; exec @ARGV' "$@"; }
at() { git checkout -qf --detach "$1" && cargo update --workspace 2>/dev/null; git log --oneline -1; }
sw_vers; sysctl -n machdep.cpu.brand_string hw.ncpu hw.memsize; system_profiler SPDisplaysDataType 2>/dev/null | head -30
mkdir -p up
case $1 in
  browser) target="--bin elaris";;
  framework) target="-p elaris-ui --lib";;
  crates) target="--workspace --exclude elaris --exclude elaris-ui";;
  parts)
    # The framework's integration and allocation tests, and its kit's.
    at $ALL
    for t in "-p elaris-ui --test integration --test alloc" "-p elaris-ui-kit --lib --tests --features markdown,mermaid"; do
      limit 2400 env RUNE_PAINT_KEEP_STRICT=1 cargo test --locked $t --no-fail-fast > part.txt 2>&1
      grep -aE '^test .* \.\.\. FAILED|^test result|panicked at|has been running for|^error|could not compile' part.txt | sed 's/^/NEW /'
      cat part.txt >> up/all.txt; grep -aE '^test .* \.\.\. FAILED' part.txt | sed -E 's/^test (.*) \.\.\. FAILED/\1/' > failed.$(echo "$t" | cksum | cut -d' ' -f1)
    done
    at $MAIN
    for t in "-p elaris-ui --test integration --test alloc" "-p elaris-ui-kit --lib --tests --features markdown,mermaid"; do
      failed=$(cat failed.$(echo "$t" | cksum | cut -d' ' -f1)); [ -n "$failed" ] || continue
      limit 2400 cargo test --locked $t --no-fail-fast -- --exact $failed 2>&1 | grep -aE '^test .* \.\.\. |^test result|panicked at|^error|could not compile' | sed 's/^/MAIN /'
    done
    exit 0;;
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
# The one test that saves pipelines to a file aborts the whole run inside Apple's loader on the virtual GPU
# of an Intel runner: it goes last, on its own.
loader=gpu_handle_builds_and_uploads_from_a_worker_thread
limit 6000 env RUNE_PAINT_KEEP_STRICT=1 cargo test --locked $target --no-fail-fast -- --skip $loader > all.txt 2>&1
grep -aE '^test .* \.\.\. FAILED|^test result|panicked at|has been running for|^error|could not compile' all.txt | sed 's/^/NEW /'
cp all.txt up/
failed=$(grep -aE '^test .* \.\.\. FAILED' all.txt | sed -E 's/^test (.*) \.\.\. FAILED/\1/' | sort -u)
if [ "$1" = crates ]; then
  cargo clippy --workspace --all-targets --locked -- -D warnings > lint.txt 2>&1; echo "LINT $?"; grep -aE '^(error|warning)' -A6 lint.txt | head -60
  cp lint.txt up/
fi
if [ "$1" = framework ]; then
  limit 600 cargo test --locked $target -- $loader 2>&1 | grep -aE '^test |assertion|signal' | sed 's/^/NEW loader: /'
  [ -n "$failed" ] || { at $MAIN; limit 3000 cargo test --locked $target -- $loader 2>&1 | grep -aE '^test |assertion|signal' | sed 's/^/MAIN loader: /'; }
fi
if [ -n "$failed" ]; then
  # Alone, a test that only fails among thousands passes.
  limit 1200 cargo test --locked $target --no-fail-fast -- --exact $failed 2>&1 | grep -aE '^test .* \.\.\. |^test result|^error' | sed 's/^/NEW alone: /'
  at $MAIN
  limit 3000 cargo test --locked $target --no-fail-fast -- --exact $failed > main.txt 2>&1
  grep -aE '^test .* \.\.\. |^test result|panicked at|has been running for|^error|could not compile' main.txt | sed 's/^/MAIN /'
  [ "$1" = framework ] && limit 600 cargo test --locked $target -- $loader 2>&1 | grep -aE '^test |assertion|signal' | sed 's/^/MAIN loader: /'
  cp main.txt up/
fi
exit 0
