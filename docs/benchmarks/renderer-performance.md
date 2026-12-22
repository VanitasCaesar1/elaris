# Renderer performance: Phase 7A baseline

## Scope and environment

The offscreen numbers are in [Offscreen workload matrix](#offscreen-workload-matrix)
and those from a real window in [Presentation in a window](#presentation-in-a-window),
each with its own environment. The rest of this page is an earlier source review of
`main` at `4eeb08bee` (macOS arm64, Apple M5 MacBook Air,
macOS 27.2.1; built-in Retina display 2880 × 1864; refresh rate unavailable).
Ladybird is pinned and was not rebuilt. Every number here is from a UI-only build,
so nothing measures a page's own content.

## Frame path

Input and host wakes are routed through the window event loop and display-paced
redraw scheduler. A frame acquires a drawable, advances runtime motion, then
commits queued events and state through view reconciliation, layout, text and
paint. The host prepares resources, builds scene commands, encodes/submits GPU
work, composes imported/native surfaces, and presents. Platform presentation
feedback is recorded where available. The detailed stage boundaries and their
overlap are documented in [UI pipeline diagnostics](../performance/ui-pipeline.md).

The existing `frame-profile` capture separates request delay, drawable
acquisition, UI-thread CPU stages, queue submission, asynchronous GPU render
pass/execution timestamps, and presentation targets/feedback. It also records
invalidation causes and shared-device resource counters where supported.
These measurements distinguish likely CPU, GPU, acquisition, and scheduling
costs; they must be interpreted separately. In particular, queue submission is
not GPU execution, a CPU budget overrun is not a missed presentation, and Metal
does not expose the resource byte estimates available on some other backends.

## Findings and changes

Source inspection confirms the diagnostics already cover the stages needed to
locate avoidable work. Existing runtime checks skip unchanged declarations,
and the renderer retains reusable resources. Existing frame captures also show
that idle scheduling, animation activity, and independently changing native
surfaces have separate request attribution. The offscreen matrix adds one
measured cost: layers for rounded cards inside a rounded viewport. No renderer
optimization is part of this page. Idle CPU is still unmeasured.

## Offscreen workload matrix

Two tools draw offscreen, so they need no window and give the same frames every run.

- `frame_matrix` draws eleven small scenes, each stressing one part of the renderer, and reports each
  step of a frame, the GPU's time and the Metal calls made.
- `screen_costs` draws real Elaris screens while something happens on them.

```sh
cargo build --release --locked -p elaris-ui --example frame_matrix --features frame-profile
target/release/examples/frame_matrix
python3 tools/benchmarks/compare_matrix.py BEFORE AFTER
cargo test --locked --release screen_costs -- --ignored --nocapture
```

`compare_matrix.py` runs two builds in turn. Give it the same binary twice first: that is the
machine's noise.

**What to trust.** Call counts, allocations and pixels are exact. Instructions retired on the UI
thread repeat to within about 0.5%, even on a busy machine, so they decide comparisons. Milliseconds
move by 20% or more between runs and are context only. Each frame waits for the GPU before the next
one starts, so GPU times suit comparing two builds on one workload, not one workload with another.
The pixel hash covers eight frames of `frame_matrix` and six of `screen_costs`, spread over the run.

### Workloads

`main` at `ad0fe74b`, release build: Mac mini (Mac16,10), Apple M4, 16 GB, macOS 27.2, Rust 1.98.0, AC power,
1280 × 800 at 2x, 240 frames after 60 to warm up.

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

`update` is the view, layout and paint; `prepare`, `encode` and `submit` are the renderer. All four are
median thousands of instructions per frame.

### Browser screens

1280 × 860 at 2x. The tab and address bar screens have 60 open tabs and the others one; the bookmark
and address bar screens have 5,000 bookmarks. `frame` is the input, view, layout and paint, and
`render` the renderer, with a copy for reading pixels back that a window doesn't make, both in
thousands of instructions. View rebuilds are per frame; layers are the most any frame had.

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

### Where the time goes

- **Drawing is cheap on the CPU unless it needs layers.** Seven of the eleven scenes reach the GPU as
  one draw call, and encoding such a frame costs 62 thousand instructions, against 1.4 to 13 million
  to update it.
- **Extra render passes are the renderer's main cost.** Each layer that needs its own texture adds
  about 62 thousand instructions of encoding, a texture and a GPU pass.
- **Settings pays most for them.** Rounded cards inside the rounded viewport take a layer each: up to
  17 passes and 30 MB of layer textures while scrolling. The `cards` scene isolates that shape.
- **The longest frames rebuild the view.** A keystroke in the address bar with 5,000 bookmarks takes
  up to 3 ms in all, and a hover that rebuilds the tab sidebar up to 1 ms. Other frames take under
  0.7 ms, at the median, before drawing.

### Not covered

Linux and Vulkan, Intel and discrete GPUs, page content, and drawing only the changed part of a window. Browser windows are transparent, so ordinary
frames redraw whole; only frames driven by nothing but a loop, such as a loading spinner, can redraw
a part. The call counts and instructions are macOS only.

## Presentation in a window

`window_pacing.py` opens Elaris with a new profile, replays the same scrolling or hovering inside its
window for seven seconds, and reports the last five from the app's own capture.

```sh
cargo build --release --locked --features elaris-ui/frame-profile
python3 tools/benchmarks/window_pacing.py OUT main=target/release/elaris
```

`main` at `c1e8209e`, UI-only, on the Mac mini above with a 1920 × 1080 display at 1x and 100 Hz, and a
960 × 1050 window. Tab scenes have 60 tabs and the bookmark scene 5,000 bookmarks. Each value is the
median of three runs, with their range.

| Scene | CPU ms p50 | CPU ms p95 | GPU ms p95 | Long intervals |
| --- | ---: | ---: | ---: | ---: |
| settings-scroll | 1.02 (0.70–1.09) | 1.33 (0.98–1.55) | 1.46 (1.43–1.52) | 2 of 1,498 |
| tabs-scroll | 0.61 (0.48–1.31) | 1.54 (1.11–3.15) | – | 14 of 1,486 |
| tabs-hover | 0.41 (0.22–0.93) | 1.12 (0.95–3.07) | – | 4 of 1,497 |
| bookmarks-scroll | 1.31 (0.61–2.02) | 2.25 (0.86–2.90) | – | 10 of 1,490 |

A long interval is over one and a half refreshes: the previous frame stayed on screen for another one.
None lasted longer than two refreshes. Over its three runs every scene kept 99% of its intervals to one
refresh; the worst single run, of tabs-scroll, kept 97%.
The slowest 5% of frames start at 3.2 ms of CPU or less in every run, a third of the 10 ms available.

Other apps were running, with a load average between 4 and 11, so CPU times vary by up to four times
between runs, and most long intervals fall in one run of a scene. Compare builds by alternating them, as
the script does. The app recorded GPU times only for settings-scroll.
The capture's `missed_deadline` isn't used: a frame that arrives one refresh after its target can
still arrive in step with the frames around it.

## Phase 9 compositor notes

Ladybird surfaces are currently imported into Elaris rendering through the
existing native-surface path while the layered native compositor remains in
place. The frame recorder can correlate external-surface revisions with UI
frames, but does not attribute all imported-surface costs separately from
browser chrome in the GPU pass. Capture data is needed to establish whether
texture sharing/copying, ownership synchronization, producer availability, or
presentation timing explains the prior unified-composition stutter. No
compositor change is justified by the evidence collected here.

## Next steps

On an isolated macOS desktop with an existing Ladybird build, run matched
release captures using the repository runner:

```sh
python3 benchmarks/scripts/native_bench.py ordinary mixed glass-independent --count 10 --runs 5 --refresh-hz <display-hz>
```

Record the actual display mode and diagnostics configuration. Compare the
runner's idle and active distributions and process samples, then use the
Performance Inspector and Instruments to investigate any outliers. Repeat
ordinary workloads on Linux to separate shared renderer costs from AppKit and
WindowServer. Phase 7B should target only a hotspot reproduced in these traces;
capture independent Ladybird surface updates alongside UI-only controls before
planning Phase 9 composition work.
