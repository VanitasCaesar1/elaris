# Elaris UI performance diagnostics

## Frame measurements

```text
OS event / worker wake
  → host event loop and input routing
  → redraw scheduling and display pacing
  → surface or drawable acquisition
  → Runtime motion update
  → queued events, poll, view, commit, layout, text, paint, apply
  → resource uploads and scene construction
  → GPU command encoding and queue submission
  → platform presentation feedback, where supported
```

`frame-profile` reuses the existing frame recorder and platform hooks. Recording is off by default; enable it through `AppHandle::performance()` or set `RUNE_PERF_CAPTURE` to a local path. The capture is written on orderly shutdown. A frame record contains scalar values only, not a view tree, GPU resource, URL, page title, page content, typed input, credentials, browsing history, or a window key.

Nested stages overlap: `Commit` contains `View`, `Layout`, and `Text`; `Layout` can contain text measurement; `Runtime` contains those phases. Do not sum inclusive stage durations. `Submit` measures CPU queue submission, not GPU execution. CPU budget overrun compares UI-thread CPU time to the current display interval. It does not indicate a presentation miss.

## Redraw causes and frame association

The window keeps a fixed-size pending request batch. At frame entry, the earliest request time and per-cause counters move into that attempt. Further requests during processing accumulate in a fresh pending batch for the next frame. A successful draw consumes the in-flight batch, a missed frame restores it for retry, and a frame that confirms cached pixels are unchanged consumes its batch while keeping later requests pending. This preserves causes across actual retries without attributing a completed no-op attempt to a later rendered frame. A frame without a tracked request uses current host state to classify the fallback cause: active runtime/compositor motion is `animation`, a pending commit is `reactive_state`, a live resize is `window_resize`, and otherwise it is `platform_request`.

| Cause | Meaning and derived request count |
| --- | --- |
| `initial_window` | First window draw; counted as layout and paint work requested. |
| `pointer_input`, `keyboard_input`, `reactive_state`, `animation` | Known host/runtime request sources; counted as paint requests. |
| `window_resize`, `layout_invalidation` | Geometry or explicit layout cause; counted as layout and paint requests. |
| `paint_invalidation`, `theme_change`, `overlay_update` | Known paint-facing change; counted as paint requests. |
| `external_surface_update` | A visible native surface advanced its content revision since the previous presented frame; counted once per changed surface and separately from UI paint. Intermediate latest-wins frames may be coalesced before the UI observes them. |
| `explicit_request`, `platform_request` | Application or platform request; counted as paint requests. |
| `unclassified` | Existing request call sites where the cause cannot be distinguished safely. |

External-surface attribution compares content revisions only with the previous presented frame in the same continuous recording interval. The first compared frame after capture start, resume, or clear establishes a baseline and contributes no external-surface update count; changes before that baseline are intentionally omitted. Frames drawn by the compositor remain excluded.

The derived layout/paint counters describe request categories, not proof that the next frame performed that much work. Existing stage timings show the work that actually ran. `total_requests`, `distinct_causes`, and `coalesced_requests` describe the requests merged into one frame. Counts use fixed-size integers; there are no per-request strings or allocations.

The 600-frame per-window history reports request rate, per-cause request rates and affected frames, layout/paint/external-surface counts, coalescing, and rendered frame rate for frames with active animation tracks. It also separates request counts on frames with and without active store tracks. CPU frame durations and frame intervals can be compared across those groups. A page may keep changing its native surface while browser chrome has no active animation tracks; those updates appear as external surface changes. This is correlation, not evidence that an animation caused the cost.

Elapsed rates, frame intervals, and animation FPS sum only adjacent samples from the same recording generation. Paused, disabled, or cleared capture gaps do not lower rates or appear as frame intervals; the first sample after a gap has no interval to its predecessor.

## Animation measurements

Instrumentation attaches to `AnimationStore`'s existing schedule, retarget, settle, direct-set, and track-removal boundaries. `active_tracks` is the store's active track count after the runtime motion update; it counts tracks, not user-visible interactions, and can include delayed tracks waiting to begin. Started/retargeted/completed/cancelled counts are track events during that recorded frame. One interaction can affect several tracks. On hosts without explicit requests, a scheduled frame is attributed to animation when the runtime or compositor reports active motion.

`animation_update` brackets `Scene::frame`: track sampling plus the scene's animation/presence bookkeeping. Its wall and UI-thread CPU durations exclude the following view commit, layout, text, paint, and apply scopes. The runtime may step motion more than once during a frame; measurements are accumulated once. Scroll, compositor, and native web content activity can keep a window active without increasing the animation-store track count.

With `frame-profile`, `AnimationStore` track lifecycle counters carry a fixed source id: `unclassified`, `sidebar`, `tabs`, `hover`, `panels`, `split_view`, `favourites`, `downloads`, `loading`, `animated_icons`, `viewport`, or `browser_chrome`. The id is an enum value; the exported label comes from a static table. Captures include starts, retargets, completions, cancellations, active tracks, and active tracks whose node was not painted. If one source is active or changing in a frame, animation redraw requests are associated with that source as a temporal correlation, not proof that it caused the request. A fixed-size source table is stored with the frame; source ids do not add per-frame strings or allocations. The recorder and source counters remain off unless performance recording is enabled.

These lifecycle counters cover `AnimationStore` tracks. Animated SVG icon playback uses separate `PaintState` playback clocks and is not yet included in these per-source counts or lifecycle events; the `animated_icons` id labels only track-backed motion carrying that tag. The older captures predate both the source ids and this instrumentation boundary, so neither identifies SVG-clock activity.

## Scheduling and presentation

The recorder preserves monotonic timestamps for the earliest redraw request, CPU processing start, CPU present-path completion, requested presentation target, and actual presentation feedback. `request_to_processing` measures request-to-processing delay. Existing acquire, submit, frame-start interval, and stage measurements remain separate. Missing targets, refresh intervals, thread CPU readings, or feedback remain `null`.

When both target and actual feedback exist, each frame receives one classification:

| Classification | Rule |
| --- | --- |
| `on_time` | Actual presentation is at or before target. |
| `late_within_refresh` | Actual is after target by less than the frame's refresh interval. |
| `late_by_refresh` | Actual is at least one refresh interval after target. |

The compatibility field `missed_deadline` is `true` only for `late_by_refresh`, `false` for the other classifiable cases, and `null` when classification is unavailable. `observed_present_interval` is the gap between actual presentation timestamps in feedback-time order, even if callbacks arrive out of frame-sequence order. A late target classification is not by itself proof that a user saw a dropped frame; inspect actual presentation intervals, active/idle state, and the interaction. Intentional idle time is not counted as a dropped frame.

On macOS the target comes from Core Video's display-link output timestamp, which Apple describes as the display time for a frame, and actual feedback comes from Metal's drawable `presentedTime`, the host time when it was displayed onscreen ([Core Video](https://developer.apple.com/documentation/corevideo/cvdisplaylinkoutputcallback), [Metal](https://developer.apple.com/documentation/metal/mtldrawable/presentedtime)). Targets and feedback are converted to the same host monotonic clock and correlated through the drawable/frame sequence. The callback reports `presentedTime == 0` for an unpresented or dropped drawable; those values remain unavailable. Other platform paths report feedback only when their existing presentation source can match an individual frame. The refresh interval is read per frame; the recorder does not assume a fixed rate.

### Phase 2B late-presentation investigation

The Phase 2B macOS capture has 193 classifiable frames: 165 actual timestamps are about 16.67 ms after target, despite a 2.655 ms mean and 5.091 ms p95 CPU frame time. In that file the median actual presentation interval is 16.667 ms; 11 adjacent intervals exceed 25 ms, but the capture lacks causes needed to distinguish idle gaps from active misses. The bounded follow-up capture is materially different: only 5 of 553 classifiable frames are a full refresh late, with a 16.667 ms median presentation interval.

The source timestamps have distinct semantics and use the host monotonic clock: Core Video supplies the time for the frame to output, while Metal reports when the drawable appeared onscreen. The existing hook associates target and feedback through the recorded frame and drawable sequences. The two captures do not support one fixed clock-conversion offset or a universal association error. The first capture's roughly one-refresh target offset is present in the measurements; CPU work and drawable acquisition are too short to explain it. GPU execution time is unavailable, and request-to-processing time was not recorded in Phase 2B, so a missed CPU-side schedule versus late GPU or platform presentation cannot be separated. The mostly refresh-paced on-screen cadence does not prove that users saw a dropped frame. Keep target offset, actual interval, and CPU budget as separate measurements.

Phase 2C adds the missing timing context and uses three presentation classes. In the quiet static-page capture below, none of the 98 frames with feedback was a full refresh late. This does not retroactively identify the cause of the Phase 2B offsets; it shows that they are not a constant offset reproduced by every macOS run. No scheduling rewrite was made.

### Phase 2C macOS runtime captures

Captures use the release browser with the local static fixture. They contain scalar timing and cause data only; the page address and page content are absent.

| Capture | Frames | Requests and activity | CPU and presentation |
| --- | ---: | --- | --- |
| [`phase-2c-macos-idle-static.json`](captures/phase-2c-macos-idle-static.json) | 112 over 138.8 s | 126 requests (0.91/s); 93 animation-attributed, 27 unclassified; 97 frames had active tracks (6 started, 4 retargeted, 6 completed). No external surface changes. | CPU mean 0.918 ms, p95 1.488 ms. Of 100 frames with actual feedback, 98 had targets: 90 on time, 8 late within one refresh, none at least one refresh late. Twelve frames lack actual feedback. Presented interval p50 16.667 ms, p95 16.671 ms. |
| [`phase-2c-macos-tab-open-close.json`](captures/phase-2c-macos-tab-open-close.json) | 12 | Tab opened with the static fixture and closed; 21 requests, mostly pointer and keyboard input. | CPU mean 1.143 ms, p95 5.189 ms. Seven frames have actual presentation timestamps and six observed intervals; targets are unavailable for all frames, so target-based classification is unavailable. Interval p50 1,033.330 ms, p95 20,583.269 ms. |

The old static capture has no source ids, but its timeline separates startup settling from steady idle. All 93 animation-attributed redraw requests occur in the first 1.952 s; 92 are on frames with active tracks and one is on the frame where the final three tracks complete. Those frames contain six starts, four retargets, and six completions. The remaining 136.9 s contain no animation-attributed redraws, though nine frames still occur for other causes. There are no external surface updates. This rules out a recurring animation loop in that capture; it does not identify which UI source owned the startup tracks because the file predates source attribution. The 27 unclassified requests remain unattributed. The tab capture has real presentation feedback but no target timestamps; its long observed intervals span time between actions and do not provide a target-offset comparison.

A prior native release-browser session loaded the same local fixture and exercised tab creation, drag reordering and closure; sidebar resizing and collapse/expand; favourite add/remove; split-view entry and divider resizing; and the Downloads panel opening/closing. That process exited with SIGBUS and produced no configured export. These actions are not represented in the two capture files above, so no per-scenario metric comparison is claimed.

### Phase 2C.1 validation status

Three macOS release-browser crash reports from 2026-12-02 have the same main-thread ARM64 `EXC_BAD_ACCESS` / SIGBUS. `ESR` reports `(PC alignment)`; the program counter, fault address, and `x16` all equal `0x0bad4007`, an invalid instruction target rather than a normal data address. The stack reaches it during ImageIO `PNGReadPlugin::InitializePluginData`, through IconServices' `ISIcns` image decode, while AppKit instantiates an `NSAlert` nib and its placeholder `NSImageView`; `quit_guard` from the Cmd+Q key equivalent created the alert. The alert is constructed before Elaris requests tab closure, so the active stack is not in window/renderer teardown. The app bundle is ad-hoc/linker-signed without the hardened-runtime flag; that is an environment condition to match in a controlled comparison, not an established cause. Earlier corruption or an indirect callback/lifetime issue remains possible. The quit guard is unchanged on pre-Phase-2C `main`, but a matched runtime reproduction on that build is still needed before calling this pre-existing or unrelated.

Release binaries were built for Phase 2C with profiling enabled, Phase 2C without the `frame-profile` feature, and pre-Phase-2C `main`, all with Ladybird integration. Runtime A/B could not be completed in this session: the CUA bridge reported `cgWindowNotFound` for the browser and Finder, so no reproducible SIGBUS run or ordered quit/export could be driven. A first temporary bundle also failed at launch with a separate `dyld` SIGABRT because its Ladybird library search path was wrong; that report is a harness setup failure, not the reported SIGBUS. The corrected profile bundle launched with Ladybird helper processes and isolated profiles, but no native window was exposed and no capture was exported. The crash root cause remains undetermined; no unrelated bug issue has been filed.

The new source ids and lifecycle fields compile and pass the feature-gated UI tests, but no post-instrumentation release capture was collected. The legacy static and tab captures remain the only runtime data. Individual captures for tab open/close, tab reorder, sidebar resize, sidebar expand/collapse, favourite add/remove, split-view resize, and Downloads panel open/close remain outstanding. The SIGBUS root cause remains unconfirmed, so no animation lifecycle bug or crash fix has been claimed from runtime evidence.

The Phase 2B one-refresh target offset also remains unresolved: the available CPU processing, drawable acquisition, submission, target, and actual presentation measurements do not isolate a scheduling cause. GPU execution timing is unavailable and remains a Phase 2D investigation; no scheduler change is justified by current evidence.

## Capture format and local conversion

The runtime recorder writes schema version 2 JSON. Schema version 1 files remain readable. Version 2 adds request delay, per-cause counts and rates, per-window invalidation aggregates, active animation counts and update time, signed presentation offset, observed presentation interval, a classification string, and allow-listed animation source ids and lifecycle counters. Unsupported values stay `null`. Frame slot size is recorded in capture metadata as `frame_record_slot_bytes`; total reserved history is bounded by 16 windows × 600 records.

The older `RUNE_FRAME_LOG` JSONL profiler remains available. It may contain local source paths and wake call sites, so keep that input private. The converter accepts JSONL and version 1 or 2 captures, applies a field allow-list, filters nested cause labels to the fixed enum, and writes version 2 JSON:

```sh
RUNE_FRAME_LOG=/tmp/elaris-frames.jsonl cargo run --features elaris-ui/frame-profile
python3 tools/perf/frame_capture.py /tmp/elaris-frames.jsonl /tmp/elaris-capture.json --backend Metal
```

## Platform limits and measurements

| Platform | Presentation feedback |
| --- | --- |
| macOS | Metal drawable feedback and Core Video target on paced frames. |
| Linux Wayland | Refresh interval when reported; actual timestamps only with `wp_presentation`. Ladybird page surfaces are separately composed. |
| Linux X11 | wgpu surface pacing; no reliable per-frame scanout timestamp. |
| Windows | DXGI frame statistics on supported flip-model swap chains; CPU-first/bitblt paths do not claim scanout timing. |
| Web/headless | CPU frame and stage timing only; no physical presentation measurement. |

Ladybird page layout, scripting, video decode, and page rendering are outside Elaris UI stage costs. A video or animated page can update its external surface while browser chrome is visually idle; those updates must not be attributed to chrome animation.

The Phase 2B frame record occupied 512 bytes per slot (307,200 bytes per window, 4,915,200 bytes for 16 windows). Phase 2C occupies 664 bytes per slot (398,400 bytes per window, 6,374,400 bytes for 16 windows): +152 bytes per slot, or +29.7%.

The 30,000-frame debug microbenchmark measured Phase 2B at 31 ns/frame disabled, 944 ns/frame recording, and 5.28 µs/frame snapshotting every 60 frames. Phase 2C measured 9.8 ns/frame disabled, 467.7 ns/frame basic recording, 472.1 ns/frame with invalidation and animation data, and 10.70 µs/frame snapshotting every 60 frames. The optimized Phase 2C test harness with debug assertions enabled measured 4.3 ns/frame disabled, 112.4 ns/frame basic recording, 118.5 ns/frame with invalidation and animation data, and 1.60 µs/frame snapshotting every 60 frames. Insertion allocated zero times in every mode; 500 snapshots allocated 70,686 times in Phase 2B and 90,602 times in Phase 2C. These are recorder-path measurements, not full browser-frame costs, and single-run timings are noisy. The release browser captures above are real application measurements, not equivalent disabled-versus-enabled browser benchmarks or CI performance gates.

## Reproducible interaction runs

Use the local fixture in `captures/fixtures/static.html`, the same display and window geometry, and the full Ladybird browser build. Separate startup and settling frames from a later steady-idle window. One deterministic scenario per file is required for idle, tab open/close, tab drag reorder, sidebar resize, sidebar expand/collapse, favourite add/remove, split-view resize, and Downloads panel open/close. Repeat each interaction enough to expose inconsistent behavior. Compare request causes, per-source lifecycle and hidden tracks, active tracks, external surface updates, platform frame requests, total rendered frames, animation update duration, CPU stage distributions, request-to-processing delay, target offsets, and actual presentation intervals. Record focus state when comparing focused and unfocused windows. Never label an interaction as tested unless it was performed in the browser build. Record unsupported gestures explicitly.
