# Every paint test but the slow card tests, with one guard of the shift code left out at a time.
bin() { cargo test --locked -p elaris-ui --lib --no-run 2>&1 | grep -aoE 'target/debug/deps/elaris_ui-[0-9a-f]+' | tail -1; }
ROOT=$PWD; BIN=$ROOT/$(bin); cd crates/elaris-ui; mkdir -p /tmp/f; date
for m in none fade hits corners still hitclip asone; do
  while [ "$(jobs -rp | wc -l)" -ge 2 ]; do wait -n; done
  PROBE_MUT=$m timeout 600 "$BIN" runtime::paint rounded_clip runtime::layer truncate scroll shift --skip card_tests --skip probe_ > /tmp/f/g-$m.txt 2>&1 &
done; wait; date
for m in none fade hits corners still hitclip asone; do echo "GUARD $m: $(grep -aE '^test result' /tmp/f/g-$m.txt) $(grep -aE '^test .*FAILED' /tmp/f/g-$m.txt | sed 's/^test runtime:://; s/ \.\.\. FAILED//' | sort | tr '\n' ' ' | cut -c1-1500)"; done
cd "$ROOT"
