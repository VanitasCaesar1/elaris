// SPDX-License-Identifier: GPL-3.0-only

//! A tab held at the list's edge scrolls it, driven through the app's poll.

use super::{AppState, TabSection, element_rect, settle};
use elaris_ui::{Env, Key, KeyEvent, Mods, Runtime};

const FRAME: f64 = 1.0 / 60.0;

/// How far the tab list is scrolled.
fn offset(window: &Runtime<AppState>) -> f32 {
    let top = |key| window.presented(key).unwrap().0[1];
    top("tabs-scroll") - top("tabs-scroll-content")
}

/// Runs polls and frames with the pointer left where it is, and returns the offset after each.
fn hold(window: &mut Runtime<AppState>, clock: &mut f64, frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|_| {
            *clock += FRAME;
            let now = *clock;
            window.update_if(|state, tx| crate::app::poll(state, now, tx));
            window.frame(FRAME);
            offset(window)
        })
        .collect()
}

/// Whether the window asked for the very next frame, as it must to keep moving on its own.
fn wants_next_frame(window: &Runtime<AppState>) -> bool {
    window.wake_deadline().is_some_and(|at| at <= window.clock)
}

/// Leaves the pointer where it is until the list has stopped, and returns the offset then.
fn hold_until_still(window: &mut Runtime<AppState>, clock: &mut f64) -> f32 {
    for _ in 0..400 {
        let at = hold(window, clock, 1)[0];
        if !wants_next_frame(window) {
            return at;
        }
    }
    panic!("the list never rests");
}

fn drag_to(window: &mut Runtime<AppState>, x: f32, y: f32) {
    window.pointer_move(x, y);
    window.frame(FRAME);
}

#[test]
fn a_held_tab_scrolls_the_list_to_its_ends_until_it_leaves_or_the_drag_ends() {
    for escape in [false, true] {
        let mut state = AppState::new(Some("one.example"));
        // A pinned tab, so no spot to pin into comes and goes with the drag.
        let pinned = state.browser.active_tab().unwrap().id();
        state
            .browser
            .move_tab_to(pinned, TabSection::Pinned, 0)
            .unwrap();
        let first = state.browser.open_tab("two.example").unwrap();
        for index in 0..24 {
            state
                .browser
                .open_tab(&format!("tab-{index}.example"))
                .unwrap();
        }
        let mut window = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
        settle(&mut window);
        let mut clock = 0.0;
        // As in a real window, polls ran before the drag.
        hold(&mut window, &mut clock, 2);
        let [left, top, _, height] =
            element_rect(&window, &format!("tab-{}", first.raw())).unwrap();
        let (x, y) = (left + 24.0, top + height / 2.0);
        let [_, list_top, _, list_height] = element_rect(&window, "tabs-scroll").unwrap();
        let (near_top, near_bottom) = (list_top + 10.0, list_top + list_height - 10.0);
        window.pointer_move(x, y);
        window.pointer_down(x, y);
        window.frame(0.0);
        drag_to(&mut window, x, near_bottom);
        assert!(window.state.tab_drag.is_dragging());

        // The pointer stays still from here: the list has to keep going by itself.
        let early = *hold(&mut window, &mut clock, 10).last().unwrap();
        let later = *hold(&mut window, &mut clock, 10).last().unwrap();
        assert!(early > 20.0 && later > early + 20.0, "{early} then {later}");
        assert!(wants_next_frame(&window));

        // Level with the same edge, but over the page.
        drag_to(&mut window, 700.0, near_bottom);
        let parked = offset(&window);
        let over_page = hold(&mut window, &mut clock, 10);
        assert!(
            over_page.iter().all(|at| (at - parked).abs() < 0.5),
            "{parked} then {over_page:?}"
        );

        drag_to(&mut window, x, near_bottom);
        let end = hold_until_still(&mut window, &mut clock);
        let content = element_rect(&window, "tabs-scroll-content").unwrap()[3];
        assert!((end - (content - list_height)).abs() < 1.0, "{end}");

        drag_to(&mut window, x, near_top);
        let start = hold_until_still(&mut window, &mut clock);
        assert!(start.abs() < 0.5, "{start}");

        drag_to(&mut window, x, near_bottom);
        hold(&mut window, &mut clock, 30);
        if escape {
            window.key(KeyEvent {
                key: Key::Escape,
                mods: Mods::default(),
            });
        } else {
            window.pointer_up(x, near_bottom);
        }
        window.frame(FRAME);
        assert!(!window.state.tab_drag.is_dragging());
        let stopped = offset(&window);
        assert!(stopped > 0.0);
        let after = hold(&mut window, &mut clock, 20);
        assert!(
            after.iter().all(|at| (at - stopped).abs() < 0.5),
            "escape {escape}: {stopped} then {after:?}"
        );
    }
}
