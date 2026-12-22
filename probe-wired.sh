# Runs after the wired tests of the nested branch: release lints of v2, then v2's tree for the last run.
git checkout -q 1c41810ffe2e99fd5014a7f99ad38ad500fb11a2 -- crates src; date
cargo clippy --release --workspace --locked -- -D warnings > rel.txt 2>&1; code=$?; echo "PROBE release lint of v2, exit $code"; date
grep -aE '^(error|warning)' rel.txt | sort | uniq -c | head -20 | sed 's/^/PROBE release /'
if [ $code -ne 0 ]; then
  grep -aA6 -E '^(error|warning)' rel.txt | head -60 | sed 's/^/PROBE release /'
  git checkout -q 28443b3eaf59c86eb6acf1ce1ebe9bb6af2c3cde -- crates src
  cargo clippy --release --workspace --locked -- -D warnings > rel.txt 2>&1; echo "PROBE release lint of main, exit $?"
  grep -aE '^(error|warning)' rel.txt | sort | uniq -c | head -20 | sed 's/^/PROBE release main /'
  git checkout -q 1c41810ffe2e99fd5014a7f99ad38ad500fb11a2 -- crates src
fi
