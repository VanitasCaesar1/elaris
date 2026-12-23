# The walks with the whole trial fix, and which fields differed without it.
bin() { cargo test --locked -p elaris-ui --lib --no-run 2>&1 | grep -aoE 'target/debug/deps/elaris_ui-[0-9a-f]+' | tail -1; }
ROOT=$PWD; BIN=$ROOT/$(bin); cd crates/elaris-ui; mkdir -p /tmp/f; date
say() { grep -aE '^PROBE' "/tmp/f/$2.txt" | cut -c1-900 | sed "s/^/$1 /"; grep -aoE 'copied what differs: [a-z ,]+' "/tmp/f/$2.err" | sort | uniq -c | sort -rn | head -6 | sed "s/^/$1 WARNED /"; grep -aE '^PROBEFIELD' "/tmp/f/$2.err" | sort | uniq -c | sort -rn | head -12 | sed "s/^/$1 /"; }
for p in 1 2 3; do PROBE_MIN=1 PROBE_SEEDS=60 PROBE_PART=$p "$BIN" probe_kinds_of_difference --nocapture > /tmp/f/t$p.txt 2> /tmp/f/t$p.err & done; wait; date
for p in 1 2 3; do say "TRIAL2 part $p" t$p; done
"$BIN" probe_rounded_list_of_clipped_rows --nocapture > /tmp/f/r.txt 2> /tmp/f/r.err; say "TRIAL2 rounded" r
"$BIN" probe_cells_with_badges --nocapture > /tmp/f/c.txt 2> /tmp/f/c.err; say "TRIAL2 cells" c
cd "$ROOT"
