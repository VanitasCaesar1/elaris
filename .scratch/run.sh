#!/bin/bash
# run.sh SIDE=SHA…: builds the split test for each side in turn, times them by turns, and samples the first frames.
sudo sysctl -qw kernel.perf_event_paranoid=-1 kernel.kptr_restrict=0; perf --version || exit 1
mkdir -p "$RUNNER_TEMP/b"; sides=()
for s in "$@"; do
  side=${s%%=*}; sides+=($side); git checkout -qf --detach ${s#*=}; cat "$RUNNER_TEMP/split.rs" >> src/app/tests/screen_costs.rs
  cargo update --workspace 2>/dev/null
  e=$(CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_PROFILE_RELEASE_STRIP=none cargo test --locked --release --bin elaris --no-run 2>&1 | tee build.txt | sed -n 's/.*Executable.*(\(.*\))/\1/p'); [ -n "$e" ] || { tail -30 build.txt; exit 1; }
  cp "$e" "$RUNNER_TEMP/b/$side"
done
cd "$RUNNER_TEMP"
for turn in 1 2 3 4 5; do for n in tabs-open tabs-open-300 tabs-open-1000 tabs-folder tabs-switch-300; do for side in "${sides[@]}"; do
  ELARIS_SCREEN_COSTS=$n b/$side open_split --ignored --nocapture 2>/dev/null | grep '^SPLIT' | sed "s/^/$side /"
done; done; done
for n in tabs-open-300; do for part in 0 1; do for side in "${sides[@]}"; do
  rm -f ctl; mkfifo ctl
  ELARIS_SCREEN_COSTS=$n ELARIS_PART=$part ELARIS_ROUNDS=240 ELARIS_PERF_CTL=$PWD/ctl perf record -q -e cpu-clock -F 20000 -D -1 --control=fifo:$PWD/ctl -o p.data b/$side open_split --ignored --nocapture > /dev/null 2>perf.txt
  tail -2 perf.txt; t=$(ls /proc/self >/dev/null; echo); 
  perf report -i p.data --stdio --no-children -s symbol --percent-limit 0.5 2>/dev/null | grep -E '^ +[0-9]' | head -60 | sed "s/^/PROF $side $n part$part /"
  perf report -i p.data --stdio --header 2>/dev/null | grep -E 'Event count|Samples' | sed "s/^/PROF $side $n part$part /"
done; done; done
