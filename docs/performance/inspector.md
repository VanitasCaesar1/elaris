# Native performance inspector

The browser's **Developer → Performance Inspector** menu item opens a separate Elaris UI window. `mod+shift+i` is configurable through the existing keyboard shortcut settings. The inspector starts closed and is not registered as an inspected browser window.

## Snapshot data

The presentation model currently consumes `PerformanceRecorder::snapshot()` and its `WindowSnapshot` values: bounded frame records, rolling metric statistics, per-frame refresh intervals, CPU and wall timings, pipeline stages, presentation target and feedback, animation-active flag, rendering counters, and retained frame bytes. The UI treats absent values as unavailable. In particular, CPU submission time is not shown as GPU execution time.

Invalidation counts, animation lifecycle counts and resource accounting are not present in the `origin/main` snapshot API used by this branch. Those sections explain that the values are unavailable. The expected Phase 2D integration is additive fields in the existing snapshot. This inspector should consume those fields after the Phase 2D API is reviewed; it does not define or modify that contract.

The recorder's versioned, privacy-filtered JSON writer handles exports. The inspector passes the selected local path to that writer and does not add data to the capture schema.

## Refresh and measurement overhead

The inspector polls source handles every 500 ms only while visible and while display updates are enabled. A poll copies the bounded snapshots (at most 600 frame records per tracked window); no browser frame callback copies history or computes rolling statistics. The inspector's own window is omitted from the browser source registry. Hiding the window stops polls, and closing it releases its handle. The display-pause control stops inspector polling while capture can continue.

The graph scale is derived from the measurements and each frame's recorded refresh interval. It has no fixed 16.67 ms budget. Active frame rate excludes intervals longer than twice that frame's target interval, so quiet gaps are not counted as missed frames. Presentation lateness is calculated only when both target and presentation feedback are present.

## Known gaps

- The inspector has no detailed-instrumentation toggle because the current recorder does not expose one.
- The current snapshot has no request-to-processing delay, redraw causes, invalidation history, GPU execution, texture/buffer counts, allocation bytes, or resource peaks.
- A display target rate is unavailable until the recorder has a frame with a reported refresh interval. Observed active frame rate is shown separately.
- Hardware validation for display changes, variable refresh rate, mixed-monitor windows, and GPU/resource metrics remains required. The worktree was based on `origin/main` and was intentionally kept independent of the unmerged diagnostics branch.
- The current framework still has platform scheduling fallback paths outside the inspector that need a separate refresh-rate independence pass: Win32's DWM retry interval can fall back to 16.667 ms, the Linux CPU-first retry defaults to 60 Hz and clamps to 24–480 Hz, and iOS requests a 60–120 Hz range. These are not used to scale inspector measurements, but mean the permanent cross-platform scheduling requirement is not fully satisfied by this inspector change.
- A macOS release launch verified the Developer menu entry, separate utility window, empty capture state, and light/dark appearances. Screenshots and the limited idle overhead sample are in [inspector-overhead.md](inspector-overhead.md). The native input bridge did not deliver content clicks or keypresses during this run, so manual recording-control, frame-selection, resize, and export flows remain unverified; automated state and model tests cover those paths.
