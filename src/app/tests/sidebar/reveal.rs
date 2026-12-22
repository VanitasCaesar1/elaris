// SPDX-License-Identifier: GPL-3.0-only

//! The list scrolls to the active tab's row when the tab on screen changes, and only then.

use super::{AppState, click};
use crate::browser::split::Split;
use crate::engine::{Engine, TabUpdate, Update};
use crate::shortcuts::Shortcut;
use crate::tab::{Tab, TabId};
use elaris_core::settings::NewTabPosition;
use elaris_ui::{Env, Runtime};

/// Far more rows than the list has room for.
const TABS: usize = 40;

/// `state` with `TABS` tabs in its space, and their ids in list order.
fn many_tabs(mut state: AppState) -> (AppState, Vec<TabId>) {
    for index in 1..TABS {
        state
            .browser
            .open_tab(&format!("tab-{index}.example"))
            .unwrap();
    }
    let tabs: Vec<_> = state.browser.space_tabs().map(Tab::id).collect();
    state.activate(tabs[0]);
    (state, tabs)
}

/// A second of frames, long enough for rows and the list to come to rest.
fn run(window: &mut Runtime<AppState>) {
    for _ in 0..60 {
        window.frame(1.0 / 60.0);
    }
}

/// A window that polls each frame, as the browser's does.
fn window(state: AppState) -> Runtime<AppState> {
    let mut window = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    window.poll = Some(crate::app::poll);
    run(&mut window);
    window
}

fn row(id: TabId) -> String {
    format!("tab-{}", id.raw())
}

fn row_top(window: &Runtime<AppState>, id: TabId) -> f32 {
    window.presented(&row(id)).unwrap().0[1]
}

/// Whether the whole of tab `id`'s row shows in the list.
fn in_view(window: &Runtime<AppState>, id: TabId) -> bool {
    let [_, top, _, height] = window.presented("tabs-scroll").unwrap().0;
    let [_, y, _, h] = window.presented(&row(id)).unwrap().0;
    y >= top - 0.5 && y + h <= top + height + 0.5
}

fn select_last(window: &mut Runtime<AppState>) {
    window.update(|state, tx| crate::shortcuts::dispatch(state, Shortcut::SelectLastTab, tx));
}

/// Wheels the list all the way up.
fn wheel_to_top(window: &mut Runtime<AppState>) {
    let [x, y, w, h] = window.presented("tabs-scroll").unwrap().0;
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    window.pointer_move(x, y);
    window.wheel(x, y, 5000.0);
    run(window);
}

#[test]
fn selecting_the_last_tab_scrolls_to_it_in_the_same_frame() {
    let (state, tabs) = many_tabs(AppState::new(Some("tab-0.example")));
    let mut window = window(state);
    let last = tabs[TABS - 1];
    assert!(!in_view(&window, last));

    select_last(&mut window);
    window.frame(0.0);
    assert!(in_view(&window, last));
    run(&mut window);
    // Nothing changed since, so the next poll asks for no frame.
    assert!(!window.update_if(crate::ui::reveal_active_tab));
}

#[test]
fn a_new_tab_at_the_end_of_the_list_is_scrolled_to() {
    let mut state = AppState::new(Some("tab-0.example"));
    state.settings.new_tab_position = NewTabPosition::Bottom;
    let (state, _) = many_tabs(state);
    let mut window = window(state);

    window.update(|state, _| {
        state.open_tab_in_front("new.example").unwrap();
    });
    run(&mut window);
    let new = window.state.browser.active_tab().unwrap().id();
    assert_eq!(
        window.state.browser.space_tabs().last().map(Tab::id),
        Some(new)
    );
    assert!(in_view(&window, new));
}

/// Only a reveal builds a frame while no one sees the window, and it needs the new row in it.
#[test]
fn a_tab_opened_in_a_hidden_window_is_scrolled_to() {
    let mut state = AppState::new(Some("tab-0.example"));
    state.settings.new_tab_position = NewTabPosition::Bottom;
    let (state, _) = many_tabs(state);
    let mut window = window(state);
    window.set_live_visible(false);
    run(&mut window);

    // Not through `update`, which would build the frame itself.
    let new = window.state.open_tab_in_front("new.example").unwrap();
    run(&mut window);
    assert!(window.presented(&row(new)).is_some());
    assert!(in_view(&window, new));
}

#[test]
fn choosing_a_row_already_in_view_does_not_move_the_list() {
    let (state, tabs) = many_tabs(AppState::new(Some("tab-0.example")));
    let mut window = window(state);
    select_last(&mut window);
    run(&mut window);
    let (chosen, last) = (tabs[TABS - 4], tabs[TABS - 1]);
    assert!(in_view(&window, last) && in_view(&window, chosen));
    let before = row_top(&window, last);

    click(&mut window, &row(chosen));
    assert_eq!(window.state.browser.active_tab().map(Tab::id), Some(chosen));
    assert!((row_top(&window, last) - before).abs() < 0.1);
}

#[test]
fn a_list_wheeled_away_from_the_active_tab_stays_there() {
    let (state, tabs) = many_tabs(AppState::new(Some("tab-0.example")));
    let mut window = window(state);
    select_last(&mut window);
    run(&mut window);
    assert!(in_view(&window, tabs[TABS - 1]));

    wheel_to_top(&mut window);
    assert!(in_view(&window, tabs[0]));
    assert!(!in_view(&window, tabs[TABS - 1]));
}

#[test]
fn coming_back_to_a_space_scrolls_to_its_active_tab() {
    let mut state = AppState::new(Some("tab-0.example"));
    let home = state.browser.spaces().first();
    let work = state.browser.create_space("Work", None, None).unwrap();
    let (state, tabs) = many_tabs(state);
    let mut window = window(state);
    let last = tabs[TABS - 1];
    select_last(&mut window);
    run(&mut window);

    for space in [work, home] {
        window.update(|state, tx| state.switch_space(space, tx));
        run(&mut window);
    }
    assert_eq!(window.state.browser.active_tab().map(Tab::id), Some(last));
    assert!(in_view(&window, last));
}

#[test]
fn a_peeking_sidebar_opens_at_the_active_tab() {
    let (mut state, tabs) = many_tabs(AppState::new(Some("tab-0.example")));
    let last = tabs[TABS - 1];
    state.activate(last);
    state.sidebar.collapsed = true;
    let mut window = window(state);

    window.pointer_move(2.0, 320.0);
    run(&mut window);
    assert!(window.presented("sidebar-peek").is_some());
    assert!(in_view(&window, last));
}

#[test]
fn coming_back_to_a_closing_peek_leaves_its_list_alone() {
    let (mut state, tabs) = many_tabs(AppState::new(Some("tab-0.example")));
    state.activate(tabs[TABS - 1]);
    state.sidebar.collapsed = true;
    let mut window = window(state);
    window.pointer_move(2.0, 320.0);
    run(&mut window);
    wheel_to_top(&mut window);
    assert!(in_view(&window, tabs[0]));

    let left = |window: &Runtime<AppState>| window.presented("sidebar-peek").unwrap().0[0];
    let open = left(&window);
    window.pointer_move(480.0, 320.0);
    for _ in 0..30 {
        window.frame(1.0 / 60.0);
        if left(&window) < open - 1.0 {
            break;
        }
    }
    assert!(left(&window) < open - 1.0, "it is sliding out");
    window.pointer_move(60.0, 320.0);
    run(&mut window);
    assert!((left(&window) - open).abs() < 0.5, "it came back");
    assert!(in_view(&window, tabs[0]));
}

#[test]
fn leaving_page_fullscreen_opens_the_list_at_the_active_tab() {
    let mut state = AppState::new(Some("tab-0.example"));
    let (engine, fake) = Engine::fake();
    state.browser.connect(engine);
    let (state, tabs) = many_tabs(state);
    let mut window = window(state);
    let last = tabs[TABS - 1];
    select_last(&mut window);
    run(&mut window);

    for full in [true, false] {
        fake.updates
            .send(Update::Tab(last, TabUpdate::WebFullscreen(full)))
            .unwrap();
        run(&mut window);
        assert_eq!(window.presented("tabs-scroll").is_none(), full);
    }
    assert!(in_view(&window, last));
}

#[test]
fn a_restored_session_opens_at_its_active_tab() {
    let (mut state, tabs) = many_tabs(AppState::new(Some("tab-0.example")));
    state.activate(tabs[TABS - 1]);
    let mut restored = AppState::new(None);
    restored.restore_session(&state.session_snapshot());
    let active = restored.browser.active_tab().unwrap().id();

    let window = window(restored);
    assert!(in_view(&window, active));
}

#[test]
fn a_split_pane_below_the_fold_is_scrolled_to() {
    let (state, tabs) = many_tabs(AppState::new(Some("tab-0.example")));
    let mut window = window(state);
    let (left, right) = (tabs[TABS - 2], tabs[TABS - 1]);

    window.update(move |state, _| {
        state.browser.split = Split::of(&[left, right], 0.5);
        state.activate(right);
    });
    run(&mut window);
    assert!(in_view(&window, right));
}
