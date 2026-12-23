#!/bin/bash
# The probes on the branch with the fix for turned elements, then main's sources ready for them.
filter='^test .* \.\.\. |^test result|panicked at|^error|^(walk seed|groups seed|turned at rest|turning|wrapped)'
git checkout -q HEAD -- crates
python3 tools/probe/mutate.py fix-turned
cargo test --locked -p elaris-ui --lib --no-fail-fast -- probe_ --show-output 2>&1 | tee variant.txt
grep -aE "$filter" variant.txt | sed 's/^/ALSO fixed: /'
git checkout -q 67f01f7b10733086713ae142a5ee8addb7886b0e -- crates/elaris-ui/src crates/elaris-ui-image/src
printf '#[cfg(test)]\n#[path = "keep_probe_tests.rs"]\nmod probe_tests;\n' >> crates/elaris-ui/src/runtime/paint/keep.rs
git diff --stat HEAD | tail -3
