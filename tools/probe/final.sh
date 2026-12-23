#!/bin/bash
# The probes with one line broken or repaired at a time, then main's sources ready for them.
base=67f01f7b10733086713ae142a5ee8addb7886b0e
hooks="crates/elaris-ui/src/runtime/paint/keep_probe_tests.rs crates/elaris-ui-image/src/pixels.rs"
pkgs="-p elaris-ui -p elaris-ui-image"
dropped=""
drop() { for f in $dropped; do sed -i "/$f/d" $hooks; done; }
prepare() { git checkout -q HEAD -- crates; drop; }
prepare
# A probe file that doesn't compile is left out, so the others still run.
for _ in 1 2 3; do
  cargo test --locked $pkgs --lib --no-run > build.txt 2>&1 && break
  grep -aE '^error|^ *--> ' build.txt | head -60 | sed 's/^/ALSO compile: /'
  for f in keep_probe_glyph_tests.rs keep_probe_gap_tests.rs atlas_probe_tests.rs; do
    grep -aqE -- "--> .*$f" build.txt && dropped="$dropped $f"
  done
  prepare
done
echo "ALSO compile: left out [$dropped]"
known="--skip turned_card --skip turning_card --skip probe_wrapped --skip probe_the_last --show-output"
run() {
  name=$1; shift
  timeout 900 cargo test --locked $pkgs --lib --no-fail-fast -- "$@" > variant.txt 2>&1
  cat variant.txt
  grep -aE '^test .* \.\.\. FAILED|^test result|^error|could not compile|^recycled|^seeds ' variant.txt | sed "s/^/ALSO $name: /"
}
export PROBE_SHORT=1
[ -n "$dropped" ] && run branch probe_ $known
for m in fix-atlas shift-hold page-touch flag-unfolded; do
  prepare
  python3 tools/probe/mutate.py $m || { echo "ALSO $m: not applied"; continue; }
  run $m probe_ $known
done
prepare
python3 tools/probe/mutate.py fix-atlas && python3 tools/probe/mutate.py fix-turned && run both-fixes runtime::paint --skip probe_wrapped
prepare
python3 tools/probe/mutate.py refit-kept && run refit-kept probe_pictures
git checkout -q HEAD -- crates
git checkout -q $base -- crates/elaris-ui/src crates/elaris-ui-image/src
printf '#[cfg(test)]\n#[path = "keep_probe_tests.rs"]\nmod probe_tests;\n' >> crates/elaris-ui/src/runtime/paint/keep.rs
drop
git diff --stat HEAD | tail -3
