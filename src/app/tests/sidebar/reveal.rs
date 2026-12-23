// SPDX-License-Identifier: GPL-3.0-only

//! The list scrolls to the active tab's row when another tab, or another list, takes the screen,
//! when the row moves elsewhere or loses its place on screen, and only then.

use super::{AppState, click};
use crate::browser::split::Split;
use crate::engine::{Engine, TabUpdate, Update};
use crate::shortcuts::Shortcut;
use crate::tab::{Tab, TabId};
use elaris_core::downloads::{Download, DownloadId, Request};
use elaris_core::settings::NewTabPosition;
use elaris_ui::{Env, GesturePhase, Runtime, Tx, WheelEvent};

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
    shows(window, &row(id))
}

/// Whether the whole of the row keyed `key` shows in the list.
fn shows(window: &Runtime<AppState>, key: &str) -> bool {
    let [_, top, _, height] = window.presented("tabs-scroll").unwrap().0;
    let [_, y, _, h] = window.presented(key).unwrap().0;
    y >= top - 0.5 && y + h <= top + height + 0.5
}

fn center(window: &Runtime<AppState>, key: &str) -> (f32, f32) {
    let [x, y, w, h] = window.presented(key).unwrap().0;
    (x + w / 2.0, y + h / 2.0)
}

fn press_shortcut(window: &mut Runtime<AppState>, shortcut: Shortcut) {
    window.update(move |state, tx| crate::shortcuts::dispatch(state, shortcut, tx));
}

fn select_last(window: &mut Runtime<AppState>) {
    press_shortcut(window, Shortcut::SelectLastTab);
}

/// Wheels the list all the way up.
fn wheel_to_top(window: &mut Runtime<AppState>) {
    let (x, y) = center(window, "tabs-scroll");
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

/// The pages drawn beside the list show the rows the list itself did or will, so neither jumps
/// when one takes the other's place part-way through the slide.
#[test]
fn swiping_between_spaces_keeps_each_list_where_it_is() {
    let mut state = AppState::new(Some("tab-0.example"));
    let home = state.browser.spaces().first();
    let work = state.browser.create_space("Work", None, None).unwrap();
    let (state, tabs) = many_tabs(state);
    let mut window = window(state);
    let last = tabs[TABS - 1];
    select_last(&mut window);
    run(&mut window);
    let ghost_top = |window: &Runtime<AppState>| {
        let ghost = format!("ghost-{}", last.raw());
        window.presented(&ghost).unwrap().0[1]
    };

    let left = row_top(&window, last);
    window.update(|state, tx| state.switch_space(work, tx));
    window.frame(0.0);
    // The page's spacing differs by a few points from the list's.
    assert!((ghost_top(&window) - left).abs() < crate::ui::theme::ROW_HEIGHT / 2.0);
    run(&mut window);

    // One event has no flick velocity. At half-speed tracking, this moves the page 60%.
    let travel = window.state.sidebar.width * 1.2;
    let pad = |dx, phase| {
        WheelEvent::new(dx, 0.0)
            .phase(phase)
            .precise(true)
            .at(100.0, 300.0)
    };
    window.wheel_event(pad(travel, GesturePhase::Began));
    window.frame(1.0 / 60.0);
    let held = ghost_top(&window);
    window.wheel_event(pad(0.0, GesturePhase::Ended));
    window.frame(0.0);
    assert_eq!(window.state.browser.active_space(), home);
    assert!(in_view(&window, last));
    assert!((row_top(&window, last) - held).abs() < 1.0);
}

/// An abandoned swipe leaves its side behind, and a jump can put another space on that side.
#[test]
fn a_second_swipe_to_the_same_side_scrolls_the_space_it_pulls_in() {
    let mut state = AppState::new(Some("tab-0.example"));
    let home = state.browser.spaces().first();
    let work = state.browser.create_space("Work", None, None).unwrap();
    let far = state.browser.create_space("Far", None, None).unwrap();
    state.browser.focus_space(work);
    let jump = state.browser.open_tab("work.example").unwrap();
    state.browser.focus_space(far);
    let (mut state, tabs) = many_tabs(state);
    let last = *tabs.last().unwrap();
    state.activate(last);
    state.browser.focus_space(home);
    let mut window = window(state);
    let pull = -window.state.sidebar.width * 0.2;
    let pad = |dx, phase| {
        WheelEvent::new(dx, 0.0)
            .phase(phase)
            .precise(true)
            .at(100.0, 300.0)
    };

    window.wheel_event(pad(pull, GesturePhase::Began));
    window.frame(1.0 / 60.0);
    window.wheel_event(pad(0.0, GesturePhase::Ended));
    run(&mut window);
    assert_eq!(window.state.browser.active_space(), home);

    window.update(|state, _| state.activate(jump));
    run(&mut window);
    assert_eq!(window.state.browser.active_space(), work);

    window.wheel_event(pad(pull, GesturePhase::Began));
    window.frame(1.0 / 60.0);
    let [_, top, _, height] = window.presented("space-ghost").unwrap().0;
    let ghost = format!("ghost-{}", last.raw());
    let [_, y, _, h] = window.presented(&ghost).unwrap().0;
    assert!(y >= top - 0.5 && y + h <= top + height + 0.5);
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

    turn_back(&mut window);
    assert!(in_view(&window, tabs[0]));
}

/// Where the floating sidebar's left edge is.
fn panel_left(window: &Runtime<AppState>) -> f32 {
    window.presented("sidebar-peek").unwrap().0[0]
}

/// Takes the pointer off the floating sidebar, and stops as it slides out.
fn slide_out(window: &mut Runtime<AppState>) {
    let open = panel_left(window);
    window.pointer_move(480.0, 320.0);
    for _ in 0..30 {
        window.frame(1.0 / 60.0);
        if panel_left(window) < open - 1.0 {
            let elements = window.elements();
            let lists = elements
                .iter()
                .filter(|element| element.key.as_deref() == Some("tabs-scroll"));
            assert_eq!(lists.count(), 1, "the panel holds the only list");
            return;
        }
    }
    panic!("the floating sidebar stays");
}

/// Takes the pointer off the floating sidebar and brings it back as it slides out.
fn turn_back(window: &mut Runtime<AppState>) {
    let open = panel_left(window);
    slide_out(window);
    window.pointer_move(60.0, 320.0);
    run(window);
    assert!((panel_left(window) - open).abs() < 0.5, "it came back");
}

/// A tab dragged in the floating sidebar goes where the pointer takes it, also once the pointer
/// has left the sidebar and come back before it was gone.
#[test]
fn a_tab_dragged_in_a_panel_that_turned_back_lands_under_the_pointer() {
    // The place in the list of the tab at `from`, dragged `by` rows down.
    let from = TABS - 7;
    let lands = |turns: bool, by: f32| {
        let (mut state, tabs) = many_tabs(AppState::new(Some("tab-0.example")));
        // With a pinned tab there, no spot to pin into opens above the list.
        let pinned = crate::tab::TabSection::Pinned;
        state.browser.move_tab_to(tabs[0], pinned, 0).unwrap();
        state.activate(tabs[TABS - 1]);
        state.sidebar.collapsed = true;
        let mut window = window(state);
        window.pointer_move(2.0, 320.0);
        run(&mut window);
        if turns {
            turn_back(&mut window);
        }

        let (dragged, below) = (tabs[from], tabs[from + 1]);
        assert!(in_view(&window, dragged));
        let (x, y) = center(&window, &row(dragged));
        let step = row_top(&window, below) - row_top(&window, dragged);
        window.pointer_move(x, y);
        window.pointer_down(x, y);
        window.frame(0.0);
        for part in 1..=8 {
            window.pointer_move(x, y + by * step * part as f32 / 8.0);
            window.frame(1.0 / 60.0);
        }
        window.pointer_up(x, y + by * step);
        run(&mut window);
        let mut now = window.state.browser.space_tabs().map(Tab::id);
        now.position(|id| id == dragged).unwrap()
    };
    let (up, down) = (lands(false, -2.0), lands(false, 2.0));
    assert!(up < from && down > from, "{up} and {down} from {from}");
    assert_eq!((lands(true, -2.0), lands(true, 2.0)), (up, down));
}

/// Starts a download, whose shelf opens under the list.
fn start_download(state: &mut AppState) {
    let url = "https://files.example/archive.zip";
    let id = DownloadId::next().unwrap();
    let download = Download::pending(id, &Request::new(url), url.to_owned());
    state.browser.seed_download(download);
}

/// A sidebar shown while its panel slides out has its tabs from the first frame: they were in view
/// a moment ago, so they don't fade in.
#[test]
fn a_sidebar_shown_as_its_panel_slides_out_has_its_tabs_at_once() {
    let (mut state, tabs) = many_tabs(AppState::new(Some("tab-0.example")));
    let last = tabs[TABS - 1];
    state.activate(last);
    state.sidebar.collapsed = true;
    let mut window = window(state);
    window.pointer_move(2.0, 320.0);
    run(&mut window);
    slide_out(&mut window);

    window.update(crate::ui::toggle_sidebar);
    for _ in 0..4 {
        window.frame(1.0 / 60.0);
        assert!(window.presented("sidebar-peek").is_none());
        assert!(in_view(&window, last));
        for part in ["sidebar-surface", row(last).as_str()] {
            assert_eq!(window.presented(part).unwrap().1, 1.0, "{part} shows whole");
        }
    }
    // What joins it later still fades in.
    run(&mut window);
    window.update(|state, _| start_download(state));
    let shelf = (0..10).find_map(|_| {
        window.frame(1.0 / 60.0);
        window.presented("downloads-strip")
    });
    assert!(shelf.unwrap().1 < 1.0, "a download's shelf fades in");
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

/// A split shows as one row where its first tab is, so the active tab's row goes far up the list
/// when the two join, and back down when they part.
#[test]
fn the_active_row_is_followed_in_and_out_of_a_split() {
    type Part = fn(&mut AppState, TabId, TabId, &mut Tx);
    let parts: [(&str, Part); 2] = [
        ("the split ends", |state, _, last, tx| {
            state.exit_split_of(last, tx)
        }),
        ("its first tab closes", |state, near, _, _| {
            state.close_now(near)
        }),
    ];
    for (how, part) in parts {
        let (state, tabs) = many_tabs(AppState::new(Some("tab-0.example")));
        let mut window = window(state);
        let (near, last) = (tabs[1], tabs[TABS - 1]);
        select_last(&mut window);
        run(&mut window);

        window.update(move |state, _| {
            state.browser.split = Split::of(&[near, last], 0.5);
            state.activate(last);
        });
        run(&mut window);
        assert!(in_view(&window, last), "they share a row");
        assert!(shows(&window, &row(tabs[2])), "near the top");

        window.update(move |state, tx| part(state, near, last, tx));
        run(&mut window);
        let active = window.state.browser.active_tab().map(Tab::id);
        assert_eq!(active, Some(last), "{how}");
        assert!(in_view(&window, last), "{how}");
        assert!(window.state.browser.split.is_none(), "{how}");
    }
}

/// A download's shelf, a row of favourites and a shorter window all take the list's height from
/// below or above, a step at a time or at once.
#[test]
fn the_active_row_stays_in_view_as_the_list_gets_shorter() {
    let (state, tabs) = many_tabs(AppState::new(Some("tab-0.example")));
    let mut window = window(state);
    let (first, second, last) = (tabs[0], tabs[1], tabs[TABS - 1]);
    select_last(&mut window);
    run(&mut window);
    let height = |window: &Runtime<AppState>| window.presented("tabs-scroll").unwrap().0[3];
    let squeezed = |window: &mut Runtime<AppState>, by: &str, before: f32| {
        run(window);
        assert!(height(window) < before - 10.0, "{by} takes height");
        assert!(in_view(window, last), "{by} leaves the row in view");
        height(window)
    };

    let before = height(&window);
    window.update(|state, _| start_download(state));
    let before = squeezed(&mut window, "a download", before);
    window.update(move |state, _| {
        let favourite = crate::tab::TabSection::Favourite;
        state.browser.move_tab_to(second, favourite, 0).unwrap();
    });
    let before = squeezed(&mut window, "a favourite", before);
    for step in 1..=20 {
        window.set_viewport((960.0, 640.0 - 5.0 * step as f32), 1.0);
        window.frame(1.0 / 60.0);
    }
    squeezed(&mut window, "a window dragged shorter", before);

    // At once, too: nothing else may wake a window that has been made shorter.
    let before = height(&window);
    window.set_viewport((960.0, 500.0), 1.0);
    for _ in 0..2 {
        window.frame(1.0 / 60.0);
    }
    assert!(height(&window) < before - 10.0);
    assert!(in_view(&window, last));

    // Scrolled away by hand, the row is not fetched back.
    wheel_to_top(&mut window);
    let top = row_top(&window, first);
    window.set_viewport((960.0, 460.0), 1.0);
    run(&mut window);
    assert!((row_top(&window, first) - top).abs() < 0.1);
}

#[test]
fn the_active_row_is_followed_to_another_section_or_folder() {
    let (mut state, tabs) = many_tabs(AppState::new(Some("tab-0.example")));
    let last = tabs[TABS - 1];
    let folder = state.browser.create_folder(&tabs[..2], "Work").unwrap();
    state.activate(last);
    let mut window = window(state);
    assert!(in_view(&window, last));

    // To the end of the pinned tabs above everything, and back below everything.
    for _ in 0..2 {
        press_shortcut(&mut window, Shortcut::TogglePin);
        run(&mut window);
        assert!(in_view(&window, last));
    }
    // A favourite has no row in the list. The one it gets back is at the end.
    press_shortcut(&mut window, Shortcut::ToggleFavourite);
    run(&mut window);
    wheel_to_top(&mut window);
    press_shortcut(&mut window, Shortcut::ToggleFavourite);
    run(&mut window);
    assert!(in_view(&window, last));

    window.update(move |state, _| state.move_tab_into_folder(last, folder));
    run(&mut window);
    assert!(in_view(&window, last));
}

#[test]
fn a_name_field_opens_in_view() {
    let (state, tabs) = many_tabs(AppState::new(Some("tab-0.example")));
    let mut window = window(state);
    let header = |window: &Runtime<AppState>| {
        let folder = window
            .state
            .renaming_folder
            .expect("a folder is being named");
        format!("folder-{}", folder.raw())
    };

    // At the end of a list that shows its top.
    press_shortcut(&mut window, Shortcut::NewFolder);
    run(&mut window);
    assert!(shows(&window, &header(&window)));

    // Around the active tab, wheeled away.
    select_last(&mut window);
    run(&mut window);
    wheel_to_top(&mut window);
    press_shortcut(&mut window, Shortcut::FolderWithTab);
    run(&mut window);
    assert!(shows(&window, &header(&window)));

    let (named, shown) = (tabs[TABS / 2], tabs[TABS / 2 + 1]);
    window.update(move |state, tx| state.start_tab_rename(named, tx));
    run(&mut window);
    assert!(in_view(&window, named));

    // One that opens in view leaves the list where it is.
    let before = row_top(&window, shown);
    assert!(in_view(&window, shown));
    window.update(move |state, tx| state.start_tab_rename(shown, tx));
    run(&mut window);
    assert!((row_top(&window, shown) - before).abs() < 0.1);
}

/// A row the list moves under a still pointer was not pointed at, so nothing opens beside it
/// before the pointer moves.
#[test]
fn a_still_pointer_opens_nothing_on_a_row_that_comes_to_it() {
    let (mut state, tabs) = many_tabs(AppState::new(Some("tab-0.example")));
    let shut = state
        .browser
        .create_folder(&tabs[TABS - 6..TABS - 3], "Work")
        .unwrap();
    state.browser.set_folder_collapsed(shut, true);
    let mut window = window(state);
    let opened = |window: &Runtime<AppState>| {
        let folder = window.presented("folder-panel").is_some();
        (crate::ui::displayed_tab_preview(&window.state), folder)
    };

    let resting = tabs[TABS - 2];
    let folder = format!("folder-{}", shut.raw());
    for (key, opens) in [
        (row(resting), (Some(resting), false)),
        (folder, (None, true)),
    ] {
        select_last(&mut window);
        run(&mut window);
        let (x, y) = center(&window, &key);
        press_shortcut(&mut window, Shortcut::SelectTab(0));
        run(&mut window);
        window.pointer_move(x, y);
        window.frame(1.0 / 60.0);

        select_last(&mut window);
        run(&mut window);
        let (_, at) = center(&window, &key);
        assert!((at - y).abs() < 1.0, "{key} came to the pointer");
        assert_eq!(opened(&window), (None, false), "{key}");
        window.pointer_move(x + 1.0, y);
        run(&mut window);
        assert_eq!(opened(&window), opens, "{key}");
        window.pointer_move(700.0, 300.0);
        run(&mut window);
    }
}

/// The active tab, pinned, and forty rows on the only other awake one, which its "-" shows.
fn unloaded_from_the_list() -> (Runtime<AppState>, Vec<TabId>) {
    let (mut state, tabs) = many_tabs(AppState::new(Some("tab-0.example")));
    let pinned = crate::tab::TabSection::Pinned;
    state.browser.move_tab_to(tabs[0], pinned, 0).unwrap();
    for id in &tabs[1..TABS - 1] {
        state.browser.tab_mut(*id).unwrap().asleep = true;
    }
    let mut window = window(state);
    let top = row_top(&window, tabs[2]);
    click(&mut window, &format!("close-{}", tabs[0].raw()));
    run(&mut window);
    let active = window.state.browser.active_tab().map(Tab::id);
    assert_eq!(active, Some(tabs[TABS - 1]));
    assert!((row_top(&window, tabs[2]) - top).abs() < 0.1);
    (window, tabs)
}

/// The next press on a row's button lands on the row it is aimed at.
#[test]
fn unloading_a_tab_from_the_list_moves_the_list_once_the_pointer_leaves() {
    let (mut window, tabs) = unloaded_from_the_list();
    window.pointer_move(700.0, 300.0);
    run(&mut window);
    assert!(in_view(&window, tabs[TABS - 1]));
}

#[test]
fn a_key_moves_the_list_at_once_after_a_press_on_a_row() {
    let (mut window, tabs) = unloaded_from_the_list();
    press_shortcut(&mut window, Shortcut::PreviousTab);
    run(&mut window);
    let active = window.state.browser.active_tab().unwrap().id();
    assert_ne!(active, tabs[TABS - 1]);
    assert!(in_view(&window, active));
}

#[test]
fn a_list_wheeled_after_a_press_on_a_row_stays_there() {
    let (mut window, tabs) = unloaded_from_the_list();
    let (x, y) = center(&window, "tabs-scroll");
    window.wheel(x, y, -100.0);
    run(&mut window);
    let top = row_top(&window, tabs[10]);
    window.pointer_move(700.0, 300.0);
    run(&mut window);
    assert!((row_top(&window, tabs[10]) - top).abs() < 0.1);
}

/// The list coasts on after the fingers lift, and would carry a tab chosen meanwhile away.
#[test]
fn a_list_still_coasting_stops_at_the_tab_it_is_sent_to() {
    let (state, tabs) = many_tabs(AppState::new(Some("tab-0.example")));
    let mut window = window(state);
    window.set_trackpad_momentum(true);
    let (x, y) = center(&window, "tabs-scroll");
    let swipe = |window: &mut Runtime<AppState>, dy, phase| {
        let event = WheelEvent::new(0.0, dy).phase(phase).precise(true);
        window.wheel_event(event.at(x, y));
        window.frame(1.0 / 60.0);
    };
    let chosen = tabs[TABS / 2];
    for tab in [None, Some(chosen)] {
        window.update(|state, tx| {
            state.activate(tabs[0]);
            tx.scroll_to_instant("tabs-scroll", 0.0, 0.0);
        });
        run(&mut window);
        swipe(&mut window, -30.0, GesturePhase::Began);
        for _ in 0..3 {
            swipe(&mut window, -30.0, GesturePhase::Moved);
        }
        swipe(&mut window, 0.0, GesturePhase::Ended);
        let lifted = row_top(&window, tabs[0]);
        if let Some(tab) = tab {
            window.update(move |state, _| state.activate(tab));
        }
        for _ in 0..4 {
            run(&mut window);
        }
        match tab {
            None => assert!(row_top(&window, tabs[0]) < lifted - 100.0, "it coasts"),
            Some(tab) => assert!(in_view(&window, tab)),
        }
    }
}
