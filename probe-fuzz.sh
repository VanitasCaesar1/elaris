# Runs after the random layer probe of v2. The test binary is run directly, a few at a time.
bin() { cargo test --locked -p elaris-ui --lib --no-run 2>&1 | grep -aoE 'target/debug/deps/elaris_ui-[0-9a-f]+' | tail -1; }
ROOT=$PWD; BIN=$ROOT/$(bin); cd crates/elaris-ui; mkdir -p /tmp/f; date
"$BIN" probe_random_trees --nocapture > /tmp/f/v2.txt 2>&1 &
PROBE_MUT=noshift "$BIN" card_tests > /tmp/f/noshift.txt 2>&1 &
wait; date
grep -aE '^PROBE' /tmp/f/v2.txt | cut -c1-1000 | sed 's/^/FUZZ /'
grep -aE '^test ' /tmp/f/noshift.txt | sed 's/^/NOSHIFT /'
set -- cutgroup clear roundsome near fade hits corners still asone hitclip foldgroup
for m; do
  while [ "$(jobs -rp | wc -l)" -ge 4 ]; do wait -n; done
  PROBE_SEEDS=60 PROBE_MUT=$m "$BIN" probe_random_trees --nocapture > /tmp/f/fuzz-$m.txt 2>&1 &
done
wait; date
for m; do
  while [ "$(jobs -rp | wc -l)" -ge 2 ]; do wait -n; done
  PROBE_MUT=$m "$BIN" card_tests > /tmp/f/card-$m.txt 2>&1 &
done
wait; date
for m; do
  echo "MUT $m: random trees: $(grep -aE '^PROBE' /tmp/f/fuzz-$m.txt | cut -c1-260 | head -3 | tr '\n' '|')"
  echo "MUT $m: card tests: $(grep -aE '^test result' /tmp/f/card-$m.txt) $(grep -aE '^test .*FAILED' /tmp/f/card-$m.txt | sed 's/.*card_tests:://' | tr '\n' ' ')"
done
cd "$ROOT"
if grep -aqE '^PROBE random trees: .* nodes shifted, 0 of ' /tmp/f/v2.txt; then echo "OLDSHIFT not needed: v2 never differs"; else
  git checkout -q 879bdc8d26c174c22b5d54ef5e874ff47d2986f2 -- crates src
  BIN=$ROOT/$(bin); cd crates/elaris-ui
  "$BIN" probe_random_trees --nocapture > /tmp/f/old.txt 2>&1; date
  grep -aE '^PROBE' /tmp/f/old.txt | cut -c1-1000 | sed 's/^/OLDSHIFT /'
  cd "$ROOT"
fi
