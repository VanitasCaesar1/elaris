// SPDX-License-Identifier: GPL-3.0-only

//! What one frame of a real Elaris screen costs while someone uses it: hovering tabs, scrolling
//! lists, typing an address. See docs/benchmarks/renderer-performance.md.

use super::*;
use elaris_ui::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer};

const SIZE: (f32, f32) = (1280.0, 860.0);
const SCALE: f32 = 2.0;
const WARMUP: usize = 90;
/// Frames read back for the pixel hash.
const HASHED: usize = 6;
const SCREENS: &[&str] = &[
    "tabs-idle",
    "tabs-hover",
    "tabs-scroll",
    "tabs-loading",
    "omnibox-typing",
    "settings-scroll",
    "settings-hover",
    "bookmarks-scroll",
    "bookmarks-hover",
    // One full rebuild of the window a frame, as any state change makes, by number of tabs.
    "tabs-rebuild-10",
    "tabs-rebuild-60",
    "tabs-rebuild-300",
    "tabs-rebuild-1000",
    "tabs-scroll-60",
    "tabs-scroll-300",
    "tabs-scroll-1000",
    "tabs-hover-300",
    "tabs-switch-60",
    "tabs-switch-300",
    "tabs-loading-1",
    "tabs-loading-300",
    "tabs-loading-1000",
    // A trackpad pull past the top and its return.
    "tabs-bounce-60",
    "settings-bounce",
    "bookmarks-bounce",
    "bookmarks-fling",
    // Every tab but the open one asleep, which draws them fainter.
    "asleep-idle-60",
    "asleep-hover-60",
    "asleep-scroll-60",
    // Between a website and Settings, whose content fades in.
    "pages-switch",
    // Lists of 5,000 rows, and of 200.
    "bookmarks-rebuild",
    "bookmarks-rebuild-200",
    "bookmarks-typing",
    "bookmarks-typing-200",
    "downloads-rebuild",
    "downloads-rebuild-200",
    "downloads-scroll",
    "bookmarks-far",
    "bookmarks-found",
    "tabs-open-60",
    "tabs-open-300",
    "tabs-open-1000",
];

/// Instructions this thread has retired; zero where the system doesn't say.
fn instructions() -> u64 {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn thread_selfcounts(kind: i32, buffer: *mut u64, size: usize) -> i32;
        }
        let mut counts = [0u64; 2];
        // SAFETY: kind 1 (THSC_CPI) writes two u64s, which is what the buffer holds.
        unsafe { thread_selfcounts(1, counts.as_mut_ptr(), size_of_val(&counts)) };
        counts[0]
    }
    #[cfg(not(target_os = "macos"))]
    0
}

fn screen(name: &str) -> AppState {
    use elaris_core::bookmarks::BookmarkId;
    let route = match name.split('-').next().unwrap() {
        "settings" => "elaris://settings/keyboard",
        "bookmarks" => "elaris://bookmarks",
        "downloads" => "elaris://downloads",
        _ => "example.com",
    };
    // The windows of one test share a profile, and so the bookmarks an earlier screen added.
    crate::profiles::ProfileShared::reset_test_windows();
    let mut state = AppState::new(Some(route));
    let active = state.browser.active_tab().unwrap().id();
    if name.starts_with("tabs") || name.starts_with("asleep") || name.starts_with("omnibox") {
        for index in 1..count_in(name, 60) {
            state
                .browser
                .open_tab(&format!("https://site-{index}.example/"))
                .unwrap();
        }
        let ids: Vec<_> = state.browser.tabs().iter().map(|tab| tab.id()).collect();
        for id in ids {
            let icon = elaris_session::SessionFavicon::new(32, 32, vec![200; 32 * 32 * 4]);
            state
                .browser
                .tab_mut(id)
                .unwrap()
                .set_favicon(Some(std::sync::Arc::new(icon)));
        }
        state.browser.activate_tab(active);
    }
    if name.starts_with("asleep") {
        let ids: Vec<_> = state.browser.tabs().iter().map(|tab| tab.id()).collect();
        for id in ids.into_iter().filter(|id| *id != active) {
            state.browser.tab_mut(id).unwrap().asleep = true;
        }
    }
    if name.starts_with("pages") {
        state
            .browser
            .open_tab("elaris://settings/keyboard")
            .unwrap();
        state.browser.activate_tab(active);
    }
    if name.starts_with("downloads") {
        for index in 0..count_in(name, 5_000) {
            let path = format!("/tmp/file-{index}.bin");
            state.browser.add_saved_file(active, Ok(path.into()));
        }
    }
    if name.starts_with("tabs-loading") {
        state.browser.tab_mut(active).unwrap().load_progress.value = 0.6;
    }
    if name.starts_with("bookmarks") || name.starts_with("omnibox") {
        state
            .change_bookmarks(|bookmarks| {
                for index in 0..count_in(name, 5_000) as u64 {
                    let url = format!("https://example.com/{index}");
                    bookmarks.add_link(BookmarkId::BAR, &format!("Link {index}"), &url, index)?;
                }
                Ok(())
            })
            .unwrap();
    }
    if name.starts_with("omnibox") {
        state.open_omnibox(crate::omnibox::Mode::New);
    }
    state
}

/// How many tabs, links or files a screen named `…-N` has, or `usual` for one named without.
fn count_in(name: &str, usual: usize) -> usize {
    name.rsplit('-').next().unwrap().parse().unwrap_or(usual)
}

/// The input of one frame.
fn drive(name: &str, runtime: &mut elaris_ui::Runtime<AppState>, frame: usize) {
    // Down for a second, then back up.
    let down = (frame / 60).is_multiple_of(2);
    let sweep = if down { frame % 60 } else { 59 - frame % 60 } as f32;
    let x = if name.starts_with("tabs") || name.starts_with("asleep") {
        120.0
    } else {
        800.0
    };
    match name.split('-').nth(1).unwrap() {
        "hover" => runtime.pointer_move(x, 200.0 + sweep * 9.0),
        "scroll" => runtime.wheel(x, 500.0, if down { -9.0 } else { 9.0 }),
        "rebuild" => runtime.update(|_, _| {}),
        "far" | "found" => {
            let found = name.contains("found");
            runtime.update(move |state, tx| match frame {
                0 if found => state.bookmarks.page.search.replace_text("example"),
                2 => tx.scroll_to_instant(crate::ui::BOOKMARKS_SCROLL, 0.0, 1e6),
                _ => {}
            });
        }
        "open" if frame.is_multiple_of(30) => runtime.update(move |state, _| {
            if (frame / 30).is_multiple_of(2) {
                state.browser.open_tab("https://opened.example/").unwrap();
            } else {
                let id = state.browser.tabs().last().unwrap().id();
                state.close_now(id);
            }
        }),
        // A page's fade is over well within half a second.
        "switch" if frame.is_multiple_of(if name.starts_with("pages") { 30 } else { 6 }) => runtime
            .update(move |state, _| {
                let tabs = state.browser.tabs();
                let id = tabs[frame / 6 * 7 % tabs.len()].id();
                state.browser.activate_tab(id);
            }),
        "bounce" | "fling" => {
            use elaris_ui::GesturePhase::{Began, Ended, Moved};
            let fling = name.contains("fling");
            let at = frame % 60;
            let (dy, phase) = match at {
                0 => (12.0, Began),
                1..=14 => (if fling { -160.0 } else { 14.0 }, Moved),
                15 => (0.0, Ended),
                _ => return,
            };
            let dy = if fling && (frame / 60) % 2 == 1 {
                -dy
            } else {
                dy
            };
            runtime.pointer_move(x, 500.0);
            runtime.wheel_event(
                elaris_ui::WheelEvent::new(0.0, dy)
                    .at(x, 500.0)
                    .phase(phase)
                    .precise(true),
            );
        }
        "typing" if frame.is_multiple_of(6) => {
            let text: String = "example.com/12"[..1 + frame / 6 % 14].into();
            let bookmarks = name.starts_with("bookmarks");
            runtime.update(|state, tx| {
                if bookmarks {
                    state.bookmarks.page.search.replace_text(&text);
                } else {
                    state.omnibox.input.replace_text(&text);
                    crate::app::omnibox_input_change(state, tx);
                }
            });
        }
        _ => {}
    }
}

/// Prints each screen's cost per frame: thousands of instructions this thread retired in the
/// runtime's frame and in drawing it, and the passes and memory its layers took.
/// `ELARIS_SCREEN_COSTS` names one screen, `ELARIS_SCREEN_FRAMES` how many frames.
///
/// ```sh
/// cargo test --locked --release screen_costs -- --ignored --nocapture
/// ```
#[test]
#[ignore = "manual screen timing; see docs/benchmarks/renderer-performance.md"]
fn screen_costs() {
    use std::hash::Hasher;
    let only = std::env::var("ELARIS_SCREEN_COSTS").ok();
    let frames = std::env::var("ELARIS_SCREEN_FRAMES").map_or(120, |n| n.parse().unwrap());
    assert!(frames > 0, "ELARIS_SCREEN_FRAMES must be at least 1");
    let gpu = Gpu::headless();
    let (width, height) = ((SIZE.0 * SCALE) as u32, (SIZE.1 * SCALE) as u32);
    println!(
        "{:<18}{:>9}{:>9}{:>9}{:>9}{:>9}{:>9}{:>8}{:>9}  pixels",
        "screen", "frame", "p95", "us", "p95", "render", "commits", "passes", "layer kB"
    );
    for &name in SCREENS {
        if only.as_ref().is_some_and(|only| only != name) {
            continue;
        }
        let env = elaris_ui::Env::new(false, SCALE);
        let mut runtime = elaris_ui::Runtime::new(screen(name), crate::ui::view, SIZE, env);
        let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
        let target = Offscreen::new(&gpu.device, width, height);
        let mut hash = std::hash::DefaultHasher::new();
        let (mut counts, mut times, mut renders) = (Vec::new(), Vec::new(), Vec::new());
        let (mut draws, mut waits) = (Vec::new(), Vec::new());
        let (mut bytes, mut passes, mut commits) = (0, 0, 0);
        for frame in 0..WARMUP + frames {
            let generation = elaris_ui::commit_generation();
            let (count, start) = (instructions(), std::time::Instant::now());
            drive(name, &mut runtime, frame);
            runtime.frame(1.0 / 60.0);
            let (count, time) = (instructions() - count, start.elapsed());
            let (device, queue) = (&gpu.device, &gpu.queue);
            let (render, start) = (instructions(), std::time::Instant::now());
            renderer.render_runtime_to_offscreen(device, queue, &target, &mut runtime);
            let (render, draw) = (instructions() - render, start.elapsed());
            // What the next frame reuses then doesn't depend on how far behind the GPU is.
            device
                .poll(elaris_ui::wgpu::PollType::wait_indefinitely())
                .unwrap();
            let wait = start.elapsed() - draw;
            if frame < WARMUP {
                continue;
            }
            counts.push(count as f64 / 1e3);
            renders.push(render as f64 / 1e3);
            draws.push(draw.as_secs_f64() * 1e6);
            waits.push(wait.as_secs_f64() * 1e6);
            times.push(time.as_secs_f64() * 1e6);
            commits += elaris_ui::commit_generation() - generation;
            let stats = renderer.layer_stats();
            bytes = stats.live_bytes.max(bytes);
            passes = stats.extra_passes.max(passes);
            if (frame - WARMUP).is_multiple_of((frames / HASHED).max(1)) {
                hash.write(&target.read(device));
            }
        }
        let at = |samples: &mut Vec<f64>, part: f64| {
            samples.sort_by(f64::total_cmp);
            samples[((samples.len() - 1) as f64 * part) as usize]
        };
        println!(
            "{name:<20}{:>9.0}{:>9.0}{:>9.0}{:>9.0}{:>9.0}{:>9.2}{passes:>8}{:>9}{:>9.0}{:>9.0}  {:016x}",
            at(&mut counts, 0.5),
            at(&mut counts, 0.95),
            at(&mut times, 0.5),
            at(&mut times, 0.95),
            at(&mut renders, 0.5),
            commits as f64 / frames as f64,
            bytes / 1024,
            at(&mut draws, 0.5),
            at(&mut waits, 0.5),
            hash.finish()
        );
    }
}
