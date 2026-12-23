# Renderer performance baseline

What each part of a frame costs in Elaris's own interface: updating and painting it on the CPU,
drawing it on the GPU and showing it on the screen. Every number is from a UI-only release build, so
none includes a page's content. Each table names its commit and machine. To judge a change, measure
both builds again on one machine, as [comparing two builds](#comparing-two-builds) says.

## What it shows

The times here are from the [Linux tables](#browser-screens), for `main` at `67f01f7b`.

**CPU: the list of tabs.** Its cost grows the most with use.

- *A rebuild of the view grows with the number of tabs.* Any change of the browser's state builds the
  window's view again: 0.9 ms with 10 tabs, 2.0 ms with 60, 7.2 ms with 300 and 27 ms with 1,000.
  Switching to a tab, opening one or closing one begins with such a frame, of 2.2 to 2.6 ms with 60
  tabs and 29 to 33 ms with 1,000.
- *Every tab is painted again in every frame*, on screen or not, even when nothing in the list
  changes. A part of the window that looks as it did is copied from the last frame, but not if it
  holds an image, and a tab holds its site's icon. So scrolling the list takes 0.8 ms a frame with 60
  tabs, 3.1 ms with 300 and 13 ms with 1,000, without one rebuild. With 1,000 tabs, painting takes 83%
  of the instructions of such a frame, by callgrind.
- *Typing makes the slowest frames of the rest.* With 5,000 bookmarks a letter in the address bar
  takes 3.7 ms, and one in the search of the bookmarks page 6.5 ms.

**GPU: layers.** Most of the interface is drawn in one pass. A part that is faded, blurred or cut to
a rounded shape as a whole goes into a layer first, which takes a pass and a texture of its own.

- Settings takes 16 or 17 layers and up to 29 MB, one for each rounded card inside its rounded page.
- The progress bar of a loading page takes 13 small ones for as long as it shows.
- Each sleeping tab on screen takes one: 15 to 19, and 7 to 10 MB, in a full sidebar.
- Switching tabs fades the page in through one of 27 MB.

**Presentation: a queue, not drawing.** In a [real window](#presentation-in-a-window) 35% of the
frames reached the screen one refresh after their target, though a frame took about 1 ms of CPU and
1 ms of GPU time and a refresh lasts 10 ms. A window that misses one refresh stays one frame behind.
[Why frames arrive a refresh late](../performance/ui-pipeline.md#why-frames-arrive-a-refresh-late)
has the evidence.

## Frame path

Input and host wakes go through the window's event loop and a scheduler paced by the display. A frame
acquires a drawable and advances motion, then commits queued events and state through view
reconciliation, layout, text and paint. The host prepares resources, encodes and submits the scene,
composites imported surfaces and presents. [UI pipeline diagnostics](../performance/ui-pipeline.md)
describes the stages and how they overlap.

The `frame-profile` capture times those stages separately, with the GPU's own timestamps, the reasons
for each redraw and, where the system reports it, when the frame reached the screen. Read them
separately too: submitting is not GPU time, a CPU budget overrun is not a missed refresh, and Metal
doesn't report the size of resources as some other backends do.

## Offscreen workloads

Two tools draw offscreen, so they need no window and draw the same frames in every run.

- `screen_costs` draws real Elaris screens while something happens on them, and actions that happen
  once and then settle.
- `frame_matrix` draws eleven small scenes, each stressing one part of the renderer, and reports each
  step of a frame, the GPU's time and the Metal calls made.

```sh
cargo test --locked --release screen_costs -- --ignored --nocapture
cargo build --release --locked -p elaris-ui --example frame_matrix --features frame-profile
target/release/examples/frame_matrix
```

`ELARIS_SCREEN_COSTS=tabs-scroll` draws one screen only; the test's comment lists the other settings.

### Comparing two builds

`compare_matrix.py` runs two builds of `frame_matrix` in turn, round by round, and marks a change only
when every round agrees on its direction. Give it the same binary twice first: that is the machine's
noise.

```sh
python3 tools/benchmarks/compare_matrix.py BEFORE AFTER
```

For `screen_costs`, build both sides with `cargo test --locked --release --no-run` and run the two
binaries in turn, three times or more.

Call counts, allocations, passes and pixels are exact. Instructions, which only macOS reports, repeat
to within about 0.5% even on a busy machine, so they decide a comparison there. Milliseconds move by
20% or more between runs on a busy machine, and by up to 7% on the quiet one below. Each frame waits
for the GPU before the next one starts, so GPU times suit comparing two builds on one workload, not
one workload with another. The pixel hash covers eight frames of a scene and six of a screen, spread
over the run: a change that should only save work must leave it alone.

### Browser screens

Linux: `main` at `67f01f7b` on two GitHub-hosted runners, 4 CPUs of an AMD EPYC 7763 and, for the
rebuilds of the tabs and the actions, of an EPYC 9V74 (Ubuntu 24.04, Rust 1.98.0), with Mesa's
llvmpipe drawing in software. 1280 × 860 at 2x, 120 frames after 90 to warm up; every value is the
median of six runs. A number in a name is how many tabs, bookmarks or files there are. Without one
there are 60 tabs, or one tab and 5,000 bookmarks or files; the address bar (`omnibox`) has 60 tabs
and 5,000 bookmarks. A frame is the input, view, layout and paint, without the renderer. Passes and
memory are the most any frame had.

| Screen | Frame ms | p95 | View rebuilds | Ms with one | Layer passes | Layer MB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| tabs-idle | 0.55 | 0.59 | 0.00 | – | – | – |
| tabs-hover | 0.72 | 2.58 | 0.35 | 2.45 | – | 0.1 |
| tabs-hover-300 | 2.20 | 9.39 | 0.35 | 8.97 | – | 0.1 |
| tabs-scroll | 0.82 | 0.89 | 0.00 | – | – | – |
| tabs-scroll-300 | 3.09 | 3.30 | 0.00 | – | – | – |
| tabs-scroll-1000 | 12.8 | 13.3 | 0.00 | – | – | – |
| tabs-loading | 0.58 | 0.63 | 0.00 | – | 13 | 2.0 |
| tabs-loading-1 | 0.20 | 0.23 | 0.00 | – | 13 | 2.0 |
| tabs-loading-300 | 1.95 | 2.12 | 0.00 | – | 13 | 2.0 |
| tabs-loading-1000 | 6.23 | 6.62 | 0.00 | – | 13 | 2.0 |
| tabs-rebuild-10 | 0.94 | 1.00 | 1.00 | 0.94 | – | – |
| tabs-rebuild-60 | 2.00 | 2.13 | 1.00 | 2.00 | – | – |
| tabs-rebuild-300 | 7.23 | 7.77 | 1.00 | 7.23 | – | – |
| tabs-rebuild-1000 | 27.1 | 29.4 | 1.00 | 27.1 | – | – |
| tabs-bounce | 0.60 | 0.66 | 0.00 | – | – | 0.1 |
| asleep-idle | 0.55 | 0.60 | 0.00 | – | 15 | 7.2 |
| asleep-hover | 0.72 | 2.57 | 0.35 | 2.45 | 15 | 7.5 |
| asleep-scroll | 0.88 | 0.97 | 0.00 | – | 19 | 9.5 |
| omnibox-typing | 0.59 | 3.78 | 0.17 | 3.66 | 2 | 8.2 |
| settings-scroll | 1.72 | 1.79 | 0.00 | – | 17 | 28.7 |
| settings-hover | 0.69 | 0.73 | 0.00 | – | 16 | 22.3 |
| settings-bounce | 0.46 | 0.70 | 0.00 | – | 16 | 22.3 |
| bookmarks-scroll | 0.58 | 1.05 | 0.00 | – | – | – |
| bookmarks-hover | 0.49 | 0.53 | 0.00 | – | – | – |
| bookmarks-fling | 0.43 | 1.44 | 0.05 | 3.18 | – | – |
| bookmarks-bounce | 0.34 | 0.39 | 0.00 | – | – | – |
| bookmarks-typing | 0.36 | 6.84 | 0.27 | 6.45 | – | – |
| bookmarks-rebuild | 3.55 | 3.71 | 1.00 | 3.55 | – | – |
| bookmarks-rebuild-200 | 2.80 | 2.93 | 1.00 | 2.80 | – | – |
| downloads-scroll | 0.72 | 1.07 | 0.00 | – | 2 | 17.0 |
| downloads-rebuild | 3.11 | 3.24 | 1.00 | 3.11 | 2 | 16.3 |
| downloads-rebuild-200 | 2.57 | 2.68 | 1.00 | 2.57 | 2 | 16.3 |

Actions, each done and taken back (`-back`) nine times, on the second machine:

| Action | First frame ms | Slowest of 9 | Frames until it settles | Layer passes | Layer MB |
| --- | ---: | ---: | ---: | ---: | ---: |
| tabs-switch | 2.63 | 2.83 | 44 | 1 | 27.0 |
| tabs-switch-back | 2.64 | 2.93 | 44 | 1 | 27.0 |
| tabs-switch-300 | 9.16 | 10.3 | 44 | 1 | 27.0 |
| tabs-switch-300-back | 9.10 | 9.80 | 44 | 1 | 27.0 |
| tabs-switch-1000 | 33.0 | 37.2 | 44 | 1 | 27.0 |
| tabs-switch-1000-back | 32.4 | 35.4 | 44 | 1 | 27.0 |
| tabs-open | 2.23 | 2.36 | 25 | – | – |
| tabs-open-back | 2.32 | 2.50 | 25 | – | – |
| tabs-open-300 | 8.37 | 8.70 | 25 | – | – |
| tabs-open-300-back | 8.77 | 9.37 | 25 | – | – |
| tabs-open-1000 | 29.2 | 32.2 | 25 | – | – |
| tabs-open-1000-back | 31.1 | 33.2 | 25 | – | – |
| tabs-folder | 2.53 | 2.63 | 31 | – | – |
| tabs-folder-back | 2.68 | 2.83 | 31 | – | – |
| omnibox-open | 2.25 | 2.39 | 44 | 2 | 3.3 |
| omnibox-open-back | 2.31 | 2.40 | 1 | – | 3.3 |
| pages-switch | 8.02 | 8.44 | 44 | 16 | 35.7 |
| pages-switch-back | 2.92 | 3.21 | 44 | 1 | 35.7 |

macOS: `main` at `ad0fe74b` on a Mac mini (Mac16,10; Apple M4, 16 GB, macOS 27.2, Rust 1.98.0, AC
power), in thousands of instructions. `frame` is the same part as above, and `render` the renderer,
with a copy for reading pixels back that a window doesn't make.

| Screen | `frame` | `frame` p95 | `render` | View rebuilds | Layer passes | Layer kB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| tabs-idle | 559 | 559 | 134 | 0.00 | 0 | 0 |
| tabs-hover | 1,038 | 8,193 | 144 | 0.35 | 0 | 96 |
| tabs-scroll | 2,141 | 2,164 | 160 | 0.00 | 0 | 0 |
| tabs-loading | 606 | 607 | 876 | 0.00 | 13 | 2,080 |
| omnibox-typing | 679 | 23,833 | 1,000 | 0.17 | 2 | 8,384 |
| settings-scroll | 4,919 | 4,991 | 1,226 | 0.00 | 17 | 30,848 |
| settings-hover | 1,298 | 1,306 | 1,260 | 0.00 | 16 | 22,848 |
| bookmarks-scroll | 1,888 | 4,128 | 200 | 0.00 | 0 | 0 |
| bookmarks-hover | 1,338 | 1,428 | 200 | 0.00 | 0 | 0 |

### Renderer scenes

macOS: the same Mac mini and commit, 1280 × 800 at 2x, 240 frames after 60 to warm up. `update` is the
view, layout and paint; `prepare`, `encode` and `submit` are the renderer. All four are median
thousands of instructions per frame.

| Scene | `update` | `prepare` | `encode` | `submit` | GPU ms | Allocations | Passes | Draws | Buffers bound | Textures bound |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| hover | 1,758 | 90 | 62 | 21 | 1.7 | 197 | 1 | 1 | 5 | 2 |
| scroll-rows | 4,046 | 82 | 62 | 21 | 0.6 | 6 | 1 | 1 | 5 | 2 |
| scroll-virtual | 1,359 | 82 | 62 | 21 | 0.6 | 6 | 1 | 1 | 5 | 2 |
| favicons | 12,228 | 83 | 62 | 21 | 1.2 | 1,186 | 1 | 1 | 5 | 2 |
| code-chips | 13,248 | 123 | 62 | 21 | 1.1 | 1,386 | 1 | 1 | 5 | 2 |
| clips | 7,153 | 185 | 62 | 21 | 1.4 | 742 | 1 | 1 | 5 | 2 |
| cards | 232 | 32 | 564 | 21 | 1.8 | 13 | 9 | 17 | 85 | 34 |
| fades | 1,873 | 118 | 2,342 | 22 | 3.0 | 196 | 37 | 73 | 365 | 146 |
| cached | 3,671 | 58 | 155 | 22 | 1.6 | 303 | 1 | 17 | 85 | 34 |
| frosted | 4,060 | 84 | 775 | 21 | 0.9 | 18 | 13 | 15 | 26 | 29 |
| springs | 1,416 | 25 | 62 | 21 | 0.9 | 5 | 1 | 1 | 5 | 2 |

- Seven of the eleven scenes reach the GPU as one draw call. Encoding such a frame costs 62 thousand
  instructions, against 1.4 to 13 million to update it.
- Each layer that needs its own texture adds about as much encoding again, a texture and a GPU pass.
  `cards` holds rounded cards inside a rounded viewport, as Settings does.

Linux: `main` at `8e48a867` on a runner with 4 CPUs of an Intel Xeon Platinum 8573C (Ubuntu 26.04,
Mesa 26.2.4), 120 frames. The GPU time is llvmpipe's, so it only suits comparing two builds.
Vulkan's calls aren't counted.

| Scene | CPU ms | CPU ms p95 | GPU ms | Allocations |
| --- | ---: | ---: | ---: | ---: |
| hover | 0.73 | 0.92 | 54 | 254 |
| scroll-rows | 1.02 | 1.09 | 18 | 66 |
| scroll-virtual | 0.52 | 0.57 | 18 | 66 |
| favicons | 3.11 | 3.20 | 43 | 1,246 |
| code-chips | 3.30 | 3.40 | 37 | 1,446 |
| clips | 1.94 | 2.13 | 42 | 802 |
| cards | 0.39 | 0.41 | 61 | 186 |
| fades | 1.24 | 1.32 | 55 | 701 |
| cached | 1.25 | 2.01 | 33 | 373 |
| frosted | 1.21 | 1.28 | 33 | 269 |
| springs | 0.43 | 0.50 | 23 | 65 |

## Presentation in a window

`window_pacing.py` opens Elaris with a new profile, replays the same scrolling or hovering inside its
window for seven seconds, and works the last five out of the app's own capture. Give it several builds
to compare: it alternates them.

```sh
cargo build --release --locked --features elaris-ui/frame-profile
python3 tools/benchmarks/window_pacing.py OUT main=target/release/elaris
```

`main` at `c1e8209e` on the Mac mini above, with a 1920 × 1080 display at 1x and 100 Hz and a
960 × 1050 window. Tab scenes have 60 tabs and the bookmark scene 5,000 bookmarks. Each value is the
median of three runs, with their range.

| Scene | CPU ms p50 | CPU ms p95 | GPU ms p95 | To screen ms p50 | Late frames | Longest late | Long intervals |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| settings-scroll | 1.02 (0.70–1.09) | 1.33 (0.98–1.55) | 1.46 (1.43–1.52) | 23.9 (14.0–24.0) | 58% (0–84%) | 2.7 s (0.0–4.2) | 1 (0–1) |
| tabs-scroll | 0.61 (0.48–1.31) | 1.54 (1.11–3.15) | – | 14.0 (13.9–14.0) | 6% (0–19%) | 0.3 s (0.0–0.9) | 1 (0–13) |
| tabs-hover | 0.41 (0.22–0.93) | 1.12 (0.95–3.07) | – | 14.0 (13.9–14.0) | 0% (0–23%) | 0.0 s (0.0–1.1) | 1 (0–3) |
| bookmarks-scroll | 1.31 (0.61–2.02) | 2.25 (0.86–2.90) | – | 24.0 (14.6–24.0) | 100% (44–100%) | 5.0 s (2.0–5.0) | 0 (0–10) |

- *To screen* runs from the start of a frame to when it is shown. *Late frames* are shown more than
  half a refresh after their target, which was always a whole one, and *longest late* is the longest
  stretch of them. A *long interval* is more than one and a half refreshes between two frames on
  screen; a run has about 500 intervals.
- In every run 95% of the frames took 3.2 ms of CPU time or less, a third of a refresh.
- Which run falls behind, and when, is chance, so the share of late frames doesn't compare two builds.
- Other apps were running, with a load average between 4 and 11, so CPU times vary by up to four times
  between runs. That is what alternating the builds is for.
- Only settings-scroll has GPU times: at this commit a frame that redrew just a part of the window
  recorded none. Captures now include them.

## Not covered

- A page's own content, and input that reaches a page. A capture links each frame to the revision of
  the page's surface it shows, but doesn't time importing that surface apart from the rest of the GPU
  pass. The stutter once seen with pages composited into the window needs that measured before any
  change to compositing.
- Native controls and glass over the interface. `benchmarks/scripts/native_bench.py` captures those.
- A real Linux desktop: no window, compositor or hardware GPU was measured there.
- Intel Macs and discrete GPUs.
- Windows at rest. `window_pacing.py --only idle` counts what one draws, but no run is recorded here.
- How much of the window an ordinary frame draws again. Captures record it now; these are older.
