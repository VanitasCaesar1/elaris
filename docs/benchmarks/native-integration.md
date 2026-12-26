# Native integration performance and reliability

## Native slot layout and occlusion

On an Apple M5 MacBook Air (arm64, macOS 27.3, Rust 1.98.0), the Rust side of
native presentation took the following time per update. The baseline is `07402928a`
with the same fixtures driving its original per-key visibility, subtree and geometry
queries. The current code reuses one paint-order pass for preparation and placement.

| Fully visible buttons | Baseline median / p95 | Batched median / p95 |
| ---: | ---: | ---: |
| 10 | 4.96 / 5.71 µs | 1.21 / 1.58 µs |
| 100 | 124.75 / 128.25 µs | 13.83 / 14.96 µs |
| 500 | 2.25 / 2.43 ms | 0.064 / 0.079 ms |

The [fixture](../../crates/elaris-ui/src/runtime/native_layout_bench.rs) uses a
320-point wide window with a 32-point row per button, plus two Rune siblings per
row. Each process warms the layout and host IDs once, then times 101 updates.
The table gives the median of each statistic from 11 alternating process pairs.
Both builds optimized `elaris-ui` at level 2. To measure the current pass on macOS:

```sh
cargo test --locked --config 'profile.test.package.elaris-ui.opt-level=2' \
  -p elaris-ui --features native-swiftui --lib native_layout_cost -- --ignored --nocapture
```

This measures lookup, occlusion, geometry and synchronizing hosted IDs, **not**
initial view construction, SwiftUI layout, drawing, input latency or total frame time.
In a separate concealed-window stress test, flipping every one of 100 SwiftUI switches
at once cost more to publish through the general-purpose model than to assign the
old specialized roots. Layout and flush times varied across runs; this is not evidence
of a whole-frame speedup. Unchanged controls skip property updates altogether.

For a windowed Rune vs SwiftUI comparison, run
[`benchmark-native-swiftui.sh`](../../scripts/benchmarks/benchmark-native-swiftui.sh)
on an isolated macOS desktop. It builds the same example with and without
`native-swiftui` and measures 1, 5, 10, 25 and 50 buttons in matching slots. Set
`ELARIS_BENCH_REPEATS`, `ELARIS_BENCH_SECONDS` and `ELARIS_BENCH_RESULTS` as needed.

## Original report: environment and evidence

The automated checks in this report ran on an Apple M5 MacBook Air, macOS 27.2.1
(build 26B131), arm64, Rust 1.100.1. The built-in Retina display reports 2880 × 1864;
the refresh rate was not reported by the local system query and is therefore unknown.
Release-mode interactive captures, Instruments traces, and VoiceOver checks were not
collected. No benchmark window was opened on the active desktop. Results below distinguish
automated runtime assertions from measurements that need an isolated owner-side desktop.

The original report below is for `40b80b01` (PR #363). Ladybird was not rebuilt. The macOS
browser now enables `native-swiftui`; the isolation result in that table is historical.

## Reproduction

Build the repeatable UI workload and the browser with the existing diagnostics:

```sh
cargo build --locked --release -p elaris-ui --example native_integration_bench --features frame-profile
cargo build --locked --release --features 'ladybird-bridge,elaris-ui/frame-profile'
```

Set `ELARIS_LADYBIRD_LIB_DIR`, `ELARIS_LADYBIRD_RESOURCE_DIR`, and
`DYLD_LIBRARY_PATH` to an existing Ladybird build as described in
[`ui-performance.md`](../../benchmarks/ui-performance.md). Use an isolated data/profile
directory and fixture content on an isolated or offscreen macOS desktop. For each count,
run five captures of each applicable workload from the same release binary, display mode,
window size, appearance, and profile:

```sh
mkdir -p captures
for workload in ordinary native mixed glass-independent glass-grouped; do
  for count in 1 5 10 25 50 100; do
    ELARIS_NATIVE_BENCH_WORKLOAD="$workload" \
    ELARIS_NATIVE_BENCH_COUNT="$count" \
    RUNE_PERF_CAPTURE="$PWD/captures/$workload-$count-1.raw.json" \
    target/release/examples/native_integration_bench
  done
done
```

Repeat the loop with run suffixes `2` through `5`. Normalize with the existing schema
converter (`ordinary` and `native` use `native_control_scaling`, `mixed` uses
`native_mixed_content`, and the glass workloads use `native_glass_independent` or
`native_glass_grouped`):

```sh
python3 tools/benchmarks/frame_capture.py --scenario native_control_scaling \
  --build-configuration release --backend Metal --display-refresh-hz "$REFRESH_HZ" \
  captures/native-10-1.raw.json captures/native-10-1.json
```

In the Performance Inspector, record
60 settled seconds, then a separate 30-second interaction/animation phase. Export the
capture once at the end of each phase. The example's Run animation control starts a finite
layout transition; capture it once in each direction and allow it to settle. Normalize each
capture with the existing converter, passing the workload scenario, `--build-configuration
release`, backend, Ladybird revision where applicable, and the physical display rate. The
converter stores p50/median, p95, p99, variance, presentation classifications, invalidation
counts, and available Elaris CPU/GPU timings. Missing timings remain unavailable.

For browser workloads, use `downloads_panel_transitions` and the Omnibox open/close path
from the main browser. Repeat the same five-run procedure. Do not compare those browser
captures with the UI-only example. Sample process CPU and memory with
`python3 benchmarks/scripts/sample-processes.py <elaris-pid> <scenario> --samples 61 --interval 1`
and use Instruments Time Profiler / Allocations for work
outside Elaris and WindowServer. Elaris render-pass timestamps are not total system GPU
time.

## Results collected here

| Validation | Result |
| --- | --- |
| Capture converter tests | 13 passed |
| Elaris UI framework suite | 5,631 passed; 17 ignored; no failures |
| Browser package suite | 498 passed; 1 ignored; no failures |
| Locked workspace check | Passed |
| Strict workspace Clippy | Passed |
| Strict `elaris-ui` all-target Clippy | Passed |
| Changed Rust formatting / manifest validation | Passed |
| Release benchmark example | Built successfully; binary not launched |
| Default browser release | Built successfully; binary not launched |
| Opt-in SwiftUI example | Built successfully as a separate feature build |
| Production SwiftUI isolation | No SwiftUI dylib or experimental bridge symbols; feature absent from dependency graph |
| Native view create/remove stress | 1,000 cycles passed in the macOS framework test target |
| Glass surface/group create/remove stress | 1,000 cycles passed in the macOS framework test target |
| Synthetic refresh coverage | Existing scheduler tests cover 60, 75, 90, 120, 144, 165, 240, and 360 Hz, unknown rates, variable intervals, and rate changes |
| Physical high-refresh / multi-display | Unverified; local display rate was unavailable |
| Native control scaling and glass comparisons | Workload added; no interactive captures collected |
| Downloads / Omnibox frame timing | No matched browser captures collected |
| Instruments, memory, input latency | Not measured |
| VoiceOver, keyboard traversal, reduced transparency | Not owner-validated |

There are no before/after performance numbers because profiling did not establish a
production bottleneck in this run. Existing code inspection confirms property updates are
skipped when declarations are unchanged, geometry is committed only when the AppKit frame
changes, and glass group spacing is updated only when its value changes. No speculative
optimization was made.

The workspace-wide `cargo fmt --all -- --check` reports pre-existing formatting differences
in vendored `tiny-skia-path`; those vendor files were restored untouched. The changed Rust
files pass `rustfmt --check` individually.

The stress tests validate runtime declaration, group membership, and stale-action cleanup;
they do not create AppKit objects and cannot prove native view counts or allocator behavior.
Resource baselines, process memory, WindowServer activity, and delayed framework releases
still require native-host measurements.

## Compatibility and accessibility

The Swift compiler runs only for macOS targets with `native-swiftui`. The macOS browser
enables it; standalone framework builds can still use AppKit without Swift. See
[SwiftUI in Rune](../swiftui.md) for current build and native test commands. The existing native
fallback tests check that the fallback remains accessible without a host and is removed
from the accessibility tree when hosted. Tests also cover button roles, disabled/hidden
controls, switch/slider/segment values, and coalescing of continuous slider updates.
Actual AppKit accessibility announcements and duplicate VoiceOver exposure require
owner-side validation.

The local machine can build Apple Silicon macOS. Intel macOS, Linux, and Windows runtime
compatibility were not exercised by this report; use existing CI for cross-target builds.
macOS 26+ glass container lookup is runtime-checked, with `NSVisualEffectView` material
fallback on older systems as documented in [native glass groups](../native-glass-groups.md).
The minimum deployment target remains unchanged. Issue #350 is closed; its reported stack
is in ImageIO/IconServices while constructing an `NSAlert` during `quit_guard`, not in the
embedded native control or glass host. The issue report leaves the root cause unresolved, so
this milestone does not claim to fix it.

## Owner-side validation

- Run the five-repeat count matrix and the matched Downloads / Omnibox captures on each
  available display mode; report refresh rate and variability.
- Capture idle and active phases with diagnostics disabled, basic recording, and GPU
  diagnostics enabled to quantify instrumentation cost.
- Use Instruments to separate Elaris, AppKit, Metal, and WindowServer work and sample memory
  after 1,000 open/close cycles and parent-window destruction.
- Verify physical display migration, VoiceOver announcements, keyboard/responder behavior,
  reduced motion/transparency, and macOS 14.4–25 material fallback.
- Record Intel, Linux, and Windows CI results and mark cross-compilation separately from
  runtime testing.
