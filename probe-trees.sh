# Which kinds of difference the random walks meet, on whichever tree is checked out.
bin() { cargo test --locked -p elaris-ui --lib --no-run 2>&1 | grep -aoE 'target/debug/deps/elaris_ui-[0-9a-f]+' | tail -1; }
ROOT=$PWD; BIN=$ROOT/$(bin); cd crates/elaris-ui; mkdir -p /tmp/f; date
say() { # tag, file
  grep -aE '^PROBE' "/tmp/f/$2.txt" | cut -c1-1700 | sed "s/^/$1 /"; grep -aE 'panicked|error' "/tmp/f/$2.txt" "/tmp/f/$2.err" | head -3
  grep -aoE 'copied what differs: [a-z ,]+' "/tmp/f/$2.err" | sort | uniq -c | sort -rn | head -6 | sed "s/^/$1 WARNED /"
}
for p in 1 2 3; do PROBE_MIN=1 PROBE_SEEDS=110 PROBE_PART=$p "$BIN" probe_kinds_of_difference --nocapture > /tmp/f/min$p.txt 2> /tmp/f/min$p.err & done; wait; date
for p in 1 2 3; do say "TREES part $p" min$p; done
for p in 1 2 3; do PROBE_SEEDS=40 PROBE_PART=$p "$BIN" probe_kinds_of_difference --nocapture > /tmp/f/zero$p.txt 2> /tmp/f/zero$p.err & done; wait; date
for p in 1 2 3; do say "ZERO part $p" zero$p; done
if [ "$PROBE_GUARDS" = 1 ]; then
  for m in none fade hits corners still hitclip asone; do
    while [ "$(jobs -rp | wc -l)" -ge 4 ]; do wait -n; done
    PROBE_MIN=1 PROBE_SEEDS=36 PROBE_MUT=$m "$BIN" probe_kinds_of_difference --nocapture > /tmp/f/mut$m.txt 2> /tmp/f/mut$m.err &
  done; wait; date
  for m in none fade hits corners still hitclip asone; do say "LEFTOUT $m" mut$m; done
fi
cd "$ROOT"
