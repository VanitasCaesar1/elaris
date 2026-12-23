# The port wrote what it draws; main's own code now draws the same trees and is compared with it.
ls -la /tmp/nested-clips.bin
git checkout -q 15966cce7139c876b0a65f8e252b234eb55753dc -- crates src
export PROBE_COMPARE=1
cargo test --locked -p elaris-ui --lib -- probe_dump_or_compare probe_stacked_fills --nocapture --test-threads=1 > /tmp/main.txt 2>&1
grep -aE 'PROBE|^test |^error' /tmp/main.txt | sed 's/^/MAIN /' | cut -c1-900
