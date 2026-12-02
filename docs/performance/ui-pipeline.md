# Elaris UI performance diagnostics

## Current frame lifecycle

```text
OS event / worker wake
  → host event loop and input routing
  → redraw scheduling and display pacing
  → surface or drawable acquisition
  → Runtime: queued events, poll, view, commit, layout, text, paint, apply
  → resource uploads and scene/instance construction
  → GPU command encoding and queue submission
  → platform presentation; asynchronous completion feedback where supported
```

Elaris UI already has several instrumentation seams. `App::on_frame_stage` reports nested CPU wall-time boundaries, `on_frame_encoded` reports frame outcome, sequence, refresh rate and update/encode duration, and `on_frame_presented` reports real presentation timestamps when the platform supplies them. `WindowHandle::surface_stats` reports redraw/pacing and acquisition counts. The `frame-profile` feature reuses the existing monotonic stamps, thread CPU clock, phase scopes, frame counters and platform presentation hooks to feed a bounded runtime recorder. The `AppHandle::performance()` API enables, pauses, clears and snapshots the recorder; capture is disabled by default and never requests a redraw. `elaris-core::perf` separately measures browser/UI and Ladybird bridge stages when `ELARIS_PERF` is enabled.

Nested stages overlap: `Commit` contains `View`, `Layout`, and `Text`; `Layout` can contain text measurement; `Runtime` contains those phases. Do not sum inclusive stage durations. `Submit` is CPU queue submission duration, not GPU execution. The recorder stores stage wall and UI-thread CPU time where available, frame start and completion, render preparation, encode, CPU submit and present path, runtime counts, refresh interval and target. CPU budget overrun means CPU time exceeded the available refresh interval; it is not a missed display deadline. A missed deadline is set only with actual presentation feedback and is true when feedback is at least one refresh interval after the target. Idle intervals are recorded as frame intervals and never counted as missed frames. Animation update time and GPU execution time remain unavailable.

The ring retains at most 600 frames for each of 16 windows. On the tested Apple Silicon target, `Option<FrameRecord>` is 512 bytes: one window reserves 307,200 bytes (300 KiB) for frame slots, and all 16 reserve 4,915,200 bytes (4.69 MiB). `PerformanceSnapshot::retained_frame_bytes` reports the exact frame-slot bytes on the current target, excluding map/key metadata and snapshot copies. A frame record owns only scalar values and durations. New window history allocates its ring once; steady-state insertion does not allocate. Closed window histories remain as value snapshots until evicted by the window cap or cleared.

## Backend and integration boundaries

| Platform | Rendering and presentation observability |
| --- | --- |
| macOS | Metal by default (or wgpu); display-link refresh rate; drawable presentation callback timestamps. |
| Linux Wayland | wgpu; refresh rate when reported; presentation timestamps only when `wp_presentation` is available. Ladybird page surfaces are separate native/subsurface composition. |
| Linux X11 | wgpu and surface pacing counts; no reliable per-frame scanout timestamp. |
| Windows | DX12/wgpu path; DXGI frame-statistics feedback on supported flip-model swap chains. CPU-first/bitblt paths do not claim scanout timing. |
| Web/headless | CPU stage/frame timing where enabled; no physical presentation measurement. |

Ladybird page layout, scripting and page rendering are not Elaris UI timings. Browser `elaris-core::perf` has explicit engine stages such as `Pump`, `Copy`, and `FrameInterval`; keep those separate from Elaris UI frame records. Native webview surface updates may enter UI composition, but their production cost belongs to the engine.

## Capturing a local runtime recording

For a real browser run, build with `frame-profile` and set `RUNE_PERF_CAPTURE` to a local output path. This enables recording at startup and writes one schema version 1 JSON capture from the orderly quit hook before Elaris UI's fast process exit; no disk write happens per frame.

```sh
RUNE_PERF_CAPTURE=/tmp/elaris-runtime.json cargo run --features elaris-ui/frame-profile
```

The capture has numeric window/frame IDs, bounded recent frame rows, per-window and combined statistics, and explicit `null` values for unsupported measurements. It omits browsing URLs, page titles, typed input, cookies, credentials, history, page content and window keys. Runtime controls and snapshots are also available through `app.handle().performance()` when building with the feature.

The first isolated macOS UI-only browser run produced [`phase-2b-macos.json`](captures/phase-2b-macos.json): 224 real framework frames across idle periods, tab open/close and bookmarks-panel interactions. It recorded a 16.67 ms refresh interval, 2.66 ms mean / 5.09 ms p95 CPU frame time, and 3.36 ms mean / 5.43 ms p95 total wall time. Metal feedback supplied actual timestamps for 204 frames; 193 frames had enough target data for deadline classification (165 late, 28 on time). One frame exceeded the CPU refresh budget, demonstrating that CPU budget overruns and display deadline misses are separate measurements.

A second real app run is saved as [`phase-2b-macos-bounded.json`](captures/phase-2b-macos-bounded.json). It contains exactly 600 frames for one window, confirming that exported history stops at the ring capacity; 589 frames have Metal presentation timestamps. The UI automation stopped at the app's quit prompt before sidebar resizing and tab reordering could be confirmed, so those gestures still need a deliberate manual scenario run.

## Converting the legacy live frame log

The existing `RUNE_FRAME_LOG` option remains available for its older JSONL profiler. It writes each line as a run proceeds and may include local source call sites, so keep that diagnostic file private. Convert it to the same versioned, privacy-filtered capture format with:

```sh
RUNE_FRAME_LOG=/tmp/elaris-frames.jsonl cargo run --features elaris-ui/frame-profile
python3 tools/perf/frame_capture.py /tmp/elaris-frames.jsonl /tmp/elaris-capture.json --backend Metal
```

The converter keeps an allow-list of frame fields, drops the frame-log footer, source paths and wake call sites, and computes statistics for available timings. Captures stay local. The runtime recorder output follows the versioned shape directly. GPU execution timing, component-level invalidation and resource lifetime accounting are not represented.

## Reproducible scenario methodology


An initial debug-build recorder check used the same deterministic 30,000-frame workload in one test process: disabled recording measured 31 ns/frame and zero allocations; recording measured 944 ns/frame and zero steady-state allocations; recording plus a snapshot every 60 frames measured 5.28 µs/frame and 70,686 allocations across 500 snapshots. These are recorder-path timings, not full browser-frame costs; snapshots intentionally allocate outside the rendering path. The full Phase 2F comparison should measure complete app runs and include representative browser scenarios. The repository's `benchmarks/` directory contains deterministic pages for idle, CSS/JS animation, scrolling and links, but these primarily exercise Ladybird. For Elaris UI comparisons, use a fixed build/profile, same machine and display, same window geometry, warm up before recording, and capture repeated runs for: idle window, startup, tab open/close, large tab collections, tab reorder, sidebar transition/resize, favourites reflow, split resize and overlay open/close. Keep browser state fixed and report distributions rather than gating CI on device-dependent timing. Compare diagnostics disabled, `frame-profile` enabled, and profiling plus visible diagnostic UI once an inspector exists; no inspector-overhead result is available yet.

## Current gaps

There is no native performance inspector, complete resource lifetime accounting, or cross-backend GPU execution query. Actual presentation feedback depends on the platform source: Metal drawable callbacks on macOS, `wp_presentation` on supported Wayland compositors, and DXGI statistics on supported Windows swap chains. Unsupported paths stay unavailable instead of being estimated. This is an initial recorder overhead check; full scenario benchmarks remain for Phase 2F.
