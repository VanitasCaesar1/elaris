# Alpha.5 performance pass

Measured on 2026-12-05. This pass found and fixed one confirmed lifecycle cost: restored background tabs opened Ladybird views before the user selected them. The change reduces view-open commands for a three-tab, one-pane restore from three to one. It does not establish an end-to-end startup or frame-time improvement.

## Measurement conditions

| Item | Recorded value |
|---|---|
| Machine | Apple M5 MacBook Air, 24 GB RAM, arm64 |
| OS | macOS 27.2.1, build 26B131 |
| Display | Built-in Liquid Retina, 2880 × 1864; refresh rate was not reported by `system_profiler` |
| Rust | 1.100.1 |
| Starting revision | `4ca523b95` |
| Ladybird | Pinned submodule `621938ed4f5`; not rebuilt for this pass |
| Workload | Headless fake-engine lifecycle tests; one selected page with restored background tabs, plus a two-pane restore |

No native browser window was opened during this pass. The measurements below are command counts from the fake engine, not wall-clock time, CPU, memory, GPU, or presentation measurements. Tests ran in debug and optimized release configurations as noted.

## Measured result

| Workload | Before | After | Evidence |
|---|---:|---:|---|
| Three-tab restored session, one visible tab | 3 `Open` commands | 1 `Open` command | The pre-change fake-engine run observed all three opens; the updated regression test observes only the selected tab. That is 2 fewer opens (66.7%) for this workload. |
| One-pane restored session with 1, 5, 10, 25, or 50 tabs | The old connect loop opened every eligible page | 1 `Open` command in each case | `restored_view_open_count_stays_at_the_visible_tab_count` passes in debug and optimized release. |
| Two visible restored split panes and one background tab | Not separately measured before the change | 2 `Open` commands; background tab remains unopened | `restored_split_opens_both_visible_views_and_defers_other_tabs` passes in debug. |
| Selecting a deferred restored tab | N/A | One `Open`, then that tab's own URL is loaded | `restored_background_tabs_open_their_views_only_when_selected` checks both view identity and URL. |

The 66.7% figure applies only to `Open` command count in the three-tab fake-engine case. It is not a measured percentage for startup time, memory, or user-visible responsiveness.

## Cause and change

`Browser::connect` sent `Open` for every restored non-internal tab even though page loading was deferred for background tabs. This allocated engine views before they were visible. The browser now opens selected and restored split-pane views on connection, then opens a deferred view when that tab becomes visible. Zoom, accessibility, and mute state are applied when the view is created. Closing, display changes, zoom updates, accessibility changes, and close preflight skip tabs that have no engine view.

The fake-engine tests cover deferred creation at 1, 5, 10, 25, and 50 tabs, split panes, tab selection, page association, and closing a never-opened tab. No Ladybird scheduling or memory policy was added.

## Startup and remaining audit findings

Code inspection shows `AppState::build` synchronously calls `Storage::open_shared`. `Storage::open` creates profile directories and reads configuration, the saved session, download history, bookmarks, and Passport data before returning; it then starts the storage worker. This pass did not time these phases, so their contribution to startup is unconfirmed. Moving profile work without a measured phase breakdown could affect profile integrity or first-window behavior, so no speculative asynchronous migration was made.

The existing [macOS startup results](startup-macos.md) are historical: they record a 0.304 s Elaris median on 2026-11-30 at revision `410495e3`, from ten process-cold launches with warm OS/filesystem caches. They are not an alpha.5 before/after comparison.

The current [UI performance guide](ui-performance.md) describes the full native-browser scenarios. The `./elaris bench` command runs a release `elaris-ui` native integration example and is UI-only; it does not measure browser startup or restored-tab lifecycle. Its CLI now forwards `--refresh-hz` so captures can record the display rate when that harness is used.

These requested runtime measurements remain open for a native macOS run: cold and warm startup; first visible frame, interactive UI, and usable webview; new/open/switch/close tab latency; window creation; session restore timing; animation pacing; omnibox responsiveness; idle CPU; and Elaris versus Ladybird memory and resource use at 1, 5, 10, 25, and 50 loaded tabs. Linux x86_64 and ARM64 runtime performance was not tested. No graphical or physical refresh-rate behavior is claimed here.

For owner-side browser measurements, use the same machine, display mode, isolated profiles, local fixtures, and refresh rate for each before/after capture. Follow the exact startup commands and warm-profile procedure in [startup-macos.md](startup-macos.md), then run the scenarios in [ui-performance.md](ui-performance.md). For its UI-only native harness, the command can now record refresh metadata with:

```sh
./elaris bench ordinary --count 10 --runs 5 --idle-seconds 60 --refresh-hz 120
```

Replace `120` with the actual display refresh rate. Do not treat that UI-only capture as a browser lifecycle result.

## Validation

- `cargo test --locked --bin elaris browser::tests`: passed, 76 tests.
- `cargo test --locked 'restored_'`: passed, 8 tests.
- `cargo test --release --locked --bin elaris restored_view_open_count_stays_at_the_visible_tab_count`: passed, optimized release test.
- `cargo test --locked`: passed.
- `cargo check --locked`: passed.
- `cargo clippy --locked -- -D warnings`: passed.
- `cargo fmt --check` and `rustfmt --edition 2024 --check` for changed Rust files: passed.

All validation was headless. The remaining GUI scenarios require owner-side measurement with the native browser and an existing Ladybird build.
