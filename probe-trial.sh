# The walks again, with the trial fix of the debug check.
bin() { cargo test --locked -p elaris-ui --lib --no-run 2>&1 | grep -aoE 'target/debug/deps/elaris_ui-[0-9a-f]+' | tail -1; }
ROOT=$PWD; BIN=$ROOT/$(bin); cd crates/elaris-ui; mkdir -p /tmp/f; date
say() { grep -aE '^PROBE' "/tmp/f/$2.txt" | cut -c1-1500 | sed "s/^/$1 /"; grep -aoE 'copied what differs: [a-z ,]+' "/tmp/f/$2.err" | sort | uniq -c | sort -rn | head -6 | sed "s/^/$1 WARNED /"; }
for p in 1 2 3; do PROBE_MIN=1 PROBE_SEEDS=60 PROBE_PART=$p "$BIN" probe_kinds_of_difference --nocapture > /tmp/f/t$p.txt 2> /tmp/f/t$p.err & done; wait; date
for p in 1 2 3; do say "TRIAL part $p" t$p; done
cd "$ROOT"
