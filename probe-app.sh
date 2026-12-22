# Runs after the browser test of v2 as it is, with what each frame did printed.
t() { cargo test --locked --bin elaris --no-fail-fast -- "$@" --nocapture --test-threads=1 2>&1 | grep -aE '^PROBE|^test |PROBE |panicked|^error|could not compile'; }
PROBE_MUT=noshift t scroll_copies | sed 's/^/NOSHIFT /'
PROBE_RESET_OFF=1 t scroll_copies | sed 's/^/RESET /'
t probe_pages | sed 's/^/V2PAGES /'
git checkout -q 879bdc8d26c174c22b5d54ef5e874ff47d2986f2 -- crates src
t scroll_copies | sed 's/^/OLDSHIFT /'
git checkout -q 7e6a10902eb789ffaa53259daadbfd65602f518e -- crates src
t probe_pages | sed 's/^/MAINPAGES /'
