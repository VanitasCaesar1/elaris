# Many real tabs

How much memory and CPU Elaris uses with a window full of real developer sites, before and after
two changes:

- **Hidden frames are evicted by default.** The UI used to keep a full-size copy of the last frame
  of every hidden tab. It now keeps the two most recently hidden ones and shrinks the rest to a
  small fallback. Switching back shows the page's current frame from Ladybird straight away.
- **The frame copy is vectorized.** When frames arrive as shared bitmaps, the engine thread copies
  each one into the UI's buffer and swaps its color channels. That loop ran one pixel at a time.
  It now copies several pixels per instruction.

## Method

[`many-tabs.py`](many-tabs.py) runs the whole benchmark on Linux under Hyprland:

1. It writes a saved session of the sites in [`many-tabs-sites.txt`](many-tabs-sites.txt) into a
   fresh profile, so nothing from a real profile is involved.
2. It starts Elaris hidden on a special workspace and sends keys straight to its window. The screen,
   cursor and focus are never touched. For the run, the window gets Hyprland's `render_unfocused`
   rule and `misc:render_unfocused_fps` is raised to 60, so a hidden window still draws at 60 Hz.
   Both are put back at the end.
3. It loads the tabs one at a time, 8 seconds each. The last tab, a 60 fps YouTube video, stays
   unloaded until the video phase.
4. It switches back to tab 1, which has been hidden the longest, and screenshots the window 0.2
   seconds later, to show what switching back draws at once.
5. It measures each phase in turn:

   | Phase | What happens | Length |
   |---|---|---|
   | settle | Nothing, right after loading | 180 s |
   | idle | Nothing | 60 s |
   | switch | Next tab once a second, cycling through all loaded tabs | 60 s |
   | scroll | Page Down and Page Up four times a second on a long GitHub pull request diff | 30 s |
   | sidebar | Toggle the sidebar once a second | 20 s |
   | video | The YouTube tab plays Big Buck Bunny at 60 fps, after 20 s to start | 30 s |

CPU is read from `/proc` tick counts once a second, so it is real use during the phase. 100% is
one full core. Memory is RSS and PSS from `smaps_rollup` at the end of each phase. PSS divides
shared pages between the processes that map them, so the total does not double count them.

The run stops itself if available memory falls under 2 GB. With all 52 sites it stopped at 30
loaded tabs on the test machine, so the comparison uses 24 tabs: 23 loaded sites plus the video
tab. That gives 66 processes: the UI, 25 renderers, 22 network processes, one GPU process and
media helpers.

Both builds ran on the same machine, one after the other: an AMD Ryzen 9 6900HX laptop with 15 GB
of RAM, a 2558x1408 window, Hyprland 0.57. On this machine Ladybird falls back from GPU frames to
shared bitmaps, which is the path the frame copy is on.

```sh
python3 benchmarks/many-tabs.py --binary target/release/elaris \
  --library-path "$LADYBIRD_LIBS" --out /tmp/many-tabs-run --tabs 24 --memory-saver off
```

`--library-path` is the `LD_LIBRARY_PATH` the engine needs. `--out` must not exist yet. Results go
to `summary.json` and `samples.csv` in it, with screenshots of the loaded, returned and video
states.

## Results

Memory Saver off. Before is the tip of the stack this branch is on; after adds both changes.

| Phase | CPU before | CPU after | RSS before | RSS after | PSS before | PSS after |
|---|---|---|---|---|---|---|
| settle | 8.3% | 8.4% | 10902 MB | 10331 MB | 6984 MB | 6403 MB |
| idle | 7.9% | 7.8% | 10903 MB | 10335 MB | 6982 MB | 6407 MB |
| switch | 56.3% | 56.7% | 11329 MB | 10761 MB | 7280 MB | 6707 MB |
| scroll | 11.5% | 12.1% | 11066 MB | 10449 MB | 7143 MB | 6522 MB |
| sidebar | 23.2% | 23.3% | 11095 MB | 10410 MB | 7185 MB | 6493 MB |
| video | 122.3% | 96.4% | 11563 MB | 10933 MB | 7620 MB | 6984 MB |

The UI process alone, where both changes land:

| Phase | CPU before | CPU after | RSS before | RSS after | PSS before | PSS after |
|---|---|---|---|---|---|---|
| idle | 0.2% | 0.2% | 725 MB | 478 MB | 527 MB | 280 MB |
| switch | 9.4% | 8.8% | 848 MB | 619 MB | 595 MB | 365 MB |
| scroll | 1.3% | 1.3% | 739 MB | 509 MB | 540 MB | 311 MB |
| sidebar | 6.3% | 6.3% | 727 MB | 498 MB | 534 MB | 306 MB |
| video | 50.5% | 23.8% | 762 MB | 524 MB | 557 MB | 319 MB |

Memory Saver balanced, the default:

| Phase | CPU before | CPU after | RSS before | RSS after | PSS before | PSS after |
|---|---|---|---|---|---|---|
| settle | 8.6% | 8.4% | 10917 MB | 10585 MB | 6995 MB | 6788 MB |
| idle | 8.0% | 7.8% | 10917 MB | 10586 MB | 6994 MB | 6788 MB |
| switch | 56.4% | 53.6% | 11354 MB | 10986 MB | 7302 MB | 7081 MB |
| scroll | 11.8% | 11.0% | 11075 MB | 10726 MB | 7157 MB | 6929 MB |
| sidebar | 23.6% | 24.3% | 11109 MB | 10740 MB | 7201 MB | 6958 MB |
| video | 103.8% | 89.3% | 11549 MB | 11349 MB | 7606 MB | 7390 MB |

| UI process | CPU before | CPU after | RSS before | RSS after | PSS before | PSS after |
|---|---|---|---|---|---|---|
| idle | 0.2% | 0.2% | 728 MB | 496 MB | 529 MB | 298 MB |
| switch | 8.9% | 8.6% | 864 MB | 624 MB | 604 MB | 371 MB |
| video | 26.3% | 20.5% | 768 MB | 516 MB | 563 MB | 311 MB |

The UI's video CPU in the first "before" run, 50.5%, is an outlier. It held near 50% for the whole
phase, while the same binary used 26.3% in the balanced run, and the screenshots of both look the
same. Compare video CPU with the balanced pair and the single-tab runs below, not with that row.

The frame copy was also measured on its own, with one tab playing the same video for 30 seconds,
the same Elaris binary, and only the bridge library swapped. Two runs each:

| Bridge | `elaris-engine` thread CPU | UI thread CPU |
|---|---|---|
| Before | 16.5%, 16.9% | 10.0%, 10.2% |
| After | 9.9%, 9.9% | 10.4%, 12.2% |

A standalone copy of the loop takes 2.4 ms per 2558x1408 frame before and 1.1 ms after, with
byte-identical output for both pixel formats.

## Reading the numbers

- **The UI process drops about 230 to 250 MB of RSS** with 22 hidden tabs, a third of its size. That
  matches 20 hidden frames of about 13 MB each. The saving grows with tab count and window size.
- **Video costs less CPU in the UI process,** because the engine thread copies each 60 fps frame
  in half the time. With one tab, the engine thread drops from about 17% to 10% of a core. With 24
  tabs and Memory Saver balanced, the UI process drops from 26% to 21% and the whole browser from
  104% to 89%.
- **Renderers dominate.** About 7.2 GB of the 10.3 GB RSS is the 25 renderer processes, about one
  per site. Renderer memory moved by up to 350 MB between runs because real sites serve different
  pages and ads each time; neither change touches the renderers.
- **Idle, switching, scrolling and the sidebar cost the same CPU before and after.** Their CPU is
  in the renderers and the GPU process.
- **Memory Saver made no difference in these runs.** Its balanced limit unloads a tab after 30
  minutes hidden, and no tab was hidden that long.

Switching back to tab 1 after about three minutes hidden drew the full-resolution page in the first
screenshot, 0.2 seconds after the switch, not the small fallback.

## What did not help or was left out

- **Reusing frame buffers** instead of allocating one per frame. glibc already hands back the same
  freed block, so the engine thread took no page faults before or after, and its CPU did not
  change.
- **Fewer network processes.** The 22 per-site network processes take 778 MB RSS, 252 MB PSS.
  Ladybird can cap them, but the per-site processes isolate sites from each other. Not changed.
- **Shorter Memory Saver limits** would free renderer memory sooner, but change when tabs reload.
  Not changed.
- **Frame pacing** was not measured. The pacing counters (`ELARIS_PERF`) are only in development
  builds, and these runs used release builds.
