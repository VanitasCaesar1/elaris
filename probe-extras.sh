# Runs after the copy-count probe: the planted clip without the new comparison, the card tests on the older shift code, release warnings.
export CARGO_TERM_COLOR=never
t() { cargo test --locked -p elaris-ui --lib --no-fail-fast -- "$@" 2>&1 | grep -aE '^PROBE|^test |panicked|^error|could not compile'; }
PROBE_MUT=inherited t a_wrong_clip_handed_down --nocapture | cut -c1-300 | sed 's/^/NOINHERIT /'
git checkout -q 47a394955604006a8d7a45071a5c989ceecd4f6c -- crates src; date
t shift::card_tests | cut -c1-300 | sed 's/^/OLDCARDS /'; date
warn() { # ref, name
  git checkout -q $1 -- crates src
  cargo clippy --release --workspace --locked --message-format short > $2.txt 2>&1; echo "PROBE release clippy of $2, exit $?"; date
  grep -aE '(warning|error)' $2.txt | grep -v 'generated\|^warning: unused manifest' | sed -E 's/:[0-9]+:[0-9]+:/:/' | sort > $2.list; wc -l $2.list
}
warn 1c72654b5a11b21723a3df26a6507d05aef4fc0b v2; warn 4ff5ff5b884ba682e0b3f44cd3d0201929578033 nested; warn 28443b3eaf59c86eb6acf1ce1ebe9bb6af2c3cde main
echo "PROBE new in v2:"; comm -13 main.list v2.list | cut -c1-300 | sed 's/^/PROBE   /'
echo "PROBE new in nested:"; comm -13 main.list nested.list | cut -c1-300 | sed 's/^/PROBE   /'
