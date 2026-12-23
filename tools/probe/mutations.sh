#!/bin/bash
# The branch's own tests, and the probes, with one line broken at a time.
for m in shift-hold page-touch refit-kept flag-unset flag-unfolded shift-race slot-touch live-generation; do
  git checkout -q HEAD -- crates
  python3 tools/probe/mutate.py $m || { echo "ALSO $m: not applied"; continue; }
  timeout 600 cargo test --locked -p elaris-ui -p elaris-ui-image --lib --no-fail-fast -- runtime::paint::keep::pixels_tests hidden_hover_tests atlas_tests probe_ 2>&1 | tee mutation.txt
  grep -aE '^test .* \.\.\. FAILED|^test result|^error|could not compile' mutation.txt | sed "s/^/ALSO $m: /"
done
git checkout -q HEAD -- crates
python3 tools/probe/mutate.py slot-order
