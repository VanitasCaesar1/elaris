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

Elaris UI already has several instrumentation seams. `App::on_frame_stage` reports nested CPU wall-time boundaries, `on_frame_encoded` reports frame outcome, sequence, refresh rate and update/encode duration, and `on_frame_presented` reports real presentation timestamps when the platform supplies them. `WindowHandle::surface_stats` reports redraw/pacing and acquisition counts. `frame-profile` enables detailed frame logs with stage timings, thread CPU readings, node/instance counts, commit causes and redraw scheduling reasons. Its `RUNE_FRAME_LOG` JSONL file is opt-in; ordinary builds do not write a frame log. `elaris-core::perf` separately measures browser/UI and Ladybird bridge stages when `ELARIS_PERF` is enabled.

Nested stages overlap: `Commit` contains `View`, `Layout`, and `Text`; `Layout` can contain text measurement; `Runtime` contains those phases. Do not sum inclusive stage durations. `Submit` is CPU queue submission duration, not GPU execution. The existing live frame log does not include presentation feedback or a reliable refresh target. `FrameEncoded` has refresh rate on macOS display-link frames and monitor-reported values on other supported hosts, but no target for unpaced or first-after-idle work.

## Backend and integration boundaries

| Platform | Rendering and presentation observability |
| --- | --- |
| macOS | Metal by default (or wgpu); display-link refresh rate; drawable presentation callback timestamps. |
| Linux Wayland | wgpu; refresh rate when reported; presentation timestamps only when `wp_presentation` is available. Ladybird page surfaces are separate native/subsurface composition. |
| Linux X11 | wgpu and surface pacing counts; no reliable per-frame scanout timestamp. |
| Windows | DX12/wgpu path; DXGI frame-statistics feedback on supported flip-model swap chains. CPU-first/bitblt paths do not claim scanout timing. |
| Web/headless | CPU stage/frame timing where enabled; no physical presentation measurement. |

Ladybird page layout, scripting and page rendering are not Elaris UI timings. Browser `elaris-core::perf` has explicit engine stages such as `Pump`, `Copy`, and `FrameInterval`; keep those separate from Elaris UI frame records. Native webview surface updates may enter UI composition, but their production cost belongs to the engine.

## Capturing a local frame log

Build with the existing profiling feature and set `RUNE_FRAME_LOG` to a local JSONL path. Then convert the log to the versioned, privacy-filtered capture format:

```sh
RUNE_FRAME_LOG=/tmp/elaris-frames.jsonl cargo run --features elaris-ui/frame-profile
python3 tools/perf/frame_capture.py /tmp/elaris-frames.jsonl /tmp/elaris-capture.json --backend Metal
```

The converter keeps an allow-list of frame fields, drops the frame-log footer, source paths and wake call sites, and computes bounded-input summary statistics for available CPU timings. Captures stay local. The source frame log itself can contain caller paths; review it before sharing. GPU execution timing, display target/deadline data, component-level invalidation and resource lifetime accounting are not currently represented in this capture.

## Reproducible scenario methodology

The repository's `benchmarks/` directory contains deterministic pages for idle, CSS/JS animation, scrolling and links, but these primarily exercise Ladybird. For Elaris UI comparisons, use a fixed build/profile, same machine and display, same window geometry, warm up before recording, and capture repeated runs for: idle window, startup, tab open/close, large tab collections, tab reorder, sidebar transition/resize, favourites reflow, split resize and overlay open/close. Keep browser state fixed and report distributions rather than gating CI on device-dependent timing. Compare diagnostics disabled, `frame-profile` enabled, and profiling plus visible diagnostic UI once an inspector exists; no inspector-overhead result is available yet.

## Current gaps

The existing hooks provide useful measurement but are not yet a unified framework diagnostics store. There is no native performance inspector, redraw-cause history, complete resource lifetime accounting, reliable cross-backend GPU execution query, or exported presentation-deadline analysis. GPU execution and total GPU residency must remain unavailable unless backend-specific asynchronous data is added. Those are follow-up implementation items; the capture converter does not fill missing measurements with zeros or estimates.
