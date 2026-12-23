// SPDX-License-Identifier: GPL-3.0-only

//! The page keys, Space and the arrows with focus in an Elaris page, in its search field or in
//! the browser's own controls: they scroll the page or nothing, and the tab list beside it only
//! while the sidebar has focus or the pointer is on it.

use super::*;
use crate::omnibox;
use crate::ui::{
    BOOKMARKS_SCROLL, BOOKMARKS_SEARCH, DOWNLOADS_SCROLL, DOWNLOADS_SEARCH, HISTORY_SCROLL,
    HISTORY_SEARCH, VIEWPORT, WINDOW_MIN_SIZE,
};
use elaris_core::bookmarks::BookmarkId;
use elaris_ui::{Cx, El, Env, Mods, Runtime};
use std::cell::Cell;

const TABS: &str = "tabs-scroll";
pub(super) const SIZE: (f32, f32) = (1100.0, 640.0);

/// The address, scroll region and search field of the pages that can outgrow their pane.
pub(super) const PAGES: [[&str; 3]; 4] = [
    ["elaris://history", HISTORY_SCROLL, HISTORY_SEARCH],
    ["elaris://bookmarks", BOOKMARKS_SCROLL, BOOKMARKS_SEARCH],
    ["elaris://downloads", DOWNLOADS_SCROLL, DOWNLOADS_SEARCH],
    [
        "elaris://settings/keyboard",
        "settings-scroll",
        "settings-search-field",
    ],
];

thread_local! {
    static BUILDS: Cell<usize> = const { Cell::new(0) };
}

fn view(state: &AppState, cx: &mut Cx<AppState>) -> El {
    BUILDS.set(BUILDS.get() + 1);
    crate::ui::view(state, cx)
}

/// A window's state on `page`, with `rows` visits, bookmarks and downloads, and more tabs than fit.
pub(super) fn state(page: &str, rows: u64) -> AppState {
    let mut state = AppState::new(Some(page));
    let tab = state.browser.active_tab().unwrap().id();
    for index in 0..30 {
        let url = format!("https://tab{index}.example/");
        state.browser.open_tab(&url).unwrap();
    }
    state.browser.activate_tab(tab);
    let history = elaris_core::history::History::open(std::path::Path::new(":memory:")).unwrap();
    for index in 0..rows {
        let (url, title) = (
            format!("https://example.com/{index}"),
            format!("Page {index}"),
        );
        history.record_visit(&url, &title).unwrap();
        let file = format!("/tmp/file-{index}.bin");
        state.browser.add_saved_file(tab, Ok(file.into()));
    }
    state.history_page.page = Some(history.page("", None).unwrap());
    state
        .change_bookmarks(|bookmarks| {
            for index in 0..rows {
                let (url, title) = (
                    format!("https://example.com/{index}"),
                    format!("Link {index}"),
                );
                bookmarks.add_link(BookmarkId::BAR, &title, &url, index)?;
            }
            Ok(())
        })
        .unwrap();
    state
}

fn window(page: &str, rows: u64, size: (f32, f32)) -> Runtime<AppState> {
    let mut window = Runtime::new(state(page, rows), view, size, Env::new(false, 1.0));
    window.on_key = Some(crate::shortcuts::on_key);
    settle(&mut window);
    window
}

/// Draws frames until nothing moves, for two thirds of a second at most.
pub(super) fn settle(window: &mut Runtime<AppState>) {
    let mut still = 0;
    for _ in 0..20 {
        let moving = window.frame(1.0 / 30.0);
        still = if moving { 0 } else { still + 1 };
        if still == 3 {
            return;
        }
    }
}

fn focus(window: &mut Runtime<AppState>, key: &str) {
    let to = key.to_owned();
    window.update(move |_, tx| tx.focus(to, false));
    settle(window);
    let focused = window.elements().into_iter().find(|el| el.focused);
    assert_eq!(focused.and_then(|el| el.key).as_deref(), Some(key));
}

fn press(window: &mut Runtime<AppState>, key: Key) {
    press_with(window, key, false);
}

fn press_with(window: &mut Runtime<AppState>, key: Key, shift: bool) {
    let mods = Mods {
        shift,
        ..Mods::default()
    };
    window.key(KeyEvent { key, mods });
    settle(window);
}

pub(super) fn rect(window: &Runtime<AppState>, key: &str) -> [f32; 4] {
    window
        .presented(key)
        .unwrap_or_else(|| panic!("no {key}"))
        .0
}

fn point_at(window: &mut Runtime<AppState>, key: &str) {
    let [x, y, width, height] = rect(window, key);
    window.pointer_move(x + width / 2.0, y + height / 2.0);
    settle(window);
}

/// How far the scroll region keyed `key` has carried its content.
pub(super) fn scrolled(window: &Runtime<AppState>, key: &str) -> f32 {
    let all = window.elements();
    let region = all
        .iter()
        .position(|el| el.key.as_deref() == Some(key) && !el.exiting)
        .unwrap_or_else(|| panic!("no {key}"));
    let content = all.iter().find(|el| el.parent == Some(region));
    content.map_or(0.0, |el| el.scrolled[1] - all[region].scrolled[1])
}

#[test]
fn keys_scroll_the_page_that_has_focus_and_not_the_tabs() {
    let space = || Key::Text(" ".into());
    for [address, region, search] in PAGES {
        let mut window = window(address, 200, SIZE);
        // Where the pointer is left after choosing the page's tab.
        point_at(&mut window, TABS);
        focus(&mut window, VIEWPORT);
        let (tabs, page) = (scrolled(&window, TABS), rect(&window, region)[3] * 0.9);
        let builds = BUILDS.get();
        for (key, shift, to) in [
            (Key::PageDown, false, page),
            (space(), false, 2.0 * page),
            (space(), true, page),
            (Key::Down, false, page + 40.0),
            (Key::Up, false, page),
            (Key::PageUp, false, 0.0),
        ] {
            press_with(&mut window, key.clone(), shift);
            let at = scrolled(&window, region);
            assert!(
                (at - to).abs() < 8.0,
                "{address}: {key:?} went to {at}, not {to}"
            );
        }
        assert_eq!(BUILDS.get(), builds, "{address}: a key rebuilt the window");
        press(&mut window, Key::End);
        assert!(scrolled(&window, region) > 2.0 * page, "{address}: End");
        press(&mut window, Key::Home);
        assert_eq!(scrolled(&window, region), 0.0, "{address}: Home");

        focus(&mut window, search);
        press(&mut window, Key::PageDown);
        assert!(
            (scrolled(&window, region) - page).abs() < 8.0,
            "{address}: Page Down from the search field"
        );
        press(&mut window, Key::PageUp);
        assert_eq!(scrolled(&window, region), 0.0);
        assert_eq!(scrolled(&window, TABS), tabs, "{address}: the tabs stay");
    }
}

#[test]
fn keys_scroll_the_page_from_the_toolbar_and_with_no_focus() {
    for [address, region, _] in PAGES {
        let mut window = window(address, 200, SIZE);
        // Over neither list.
        point_at(&mut window, "toggle-sidebar");
        let page = rect(&window, region)[3] * 0.9;
        for toolbar in [true, false] {
            if toolbar {
                focus(&mut window, "toggle-sidebar");
            } else {
                window.update(|_, tx| tx.blur());
                settle(&mut window);
                assert!(window.elements().iter().all(|el| !el.focused));
            }
            press(&mut window, Key::PageDown);
            assert!(
                (scrolled(&window, region) - page).abs() < 8.0,
                "{address}, toolbar: {toolbar}"
            );
            press(&mut window, Key::PageUp);
            assert_eq!(scrolled(&window, region), 0.0);
            assert_eq!(scrolled(&window, TABS), 0.0, "{address}: the tabs stay");
        }
    }
}

#[test]
fn keys_from_the_toolbar_scroll_the_pane_in_use() {
    for right in [true, false] {
        let mut window = window("elaris://bookmarks", 200, SIZE);
        window.update(move |state, _| {
            let left = state.browser.active_tab().unwrap().id();
            let beside = state.browser.open_tab("elaris://downloads").unwrap();
            state.activate(left);
            state.place_split_tab(beside, 1);
            state.activate(if right { beside } else { left });
        });
        settle(&mut window);
        point_at(&mut window, "toggle-sidebar");
        focus(&mut window, "toggle-sidebar");
        press(&mut window, Key::PageDown);
        let at = [BOOKMARKS_SCROLL, DOWNLOADS_SCROLL].map(|key| scrolled(&window, key) > 0.0);
        assert_eq!(at, [!right, right], "the right pane in use: {right}");
    }
}

#[test]
fn keys_scroll_the_page_from_the_find_bar() {
    let mut window = window("elaris://downloads", 200, SIZE);
    point_at(&mut window, TABS);
    window.update(|state, tx| state.open_find(tx));
    settle(&mut window);
    focus(&mut window, "find-close-button");
    press(&mut window, Key::PageDown);
    let page = rect(&window, DOWNLOADS_SCROLL)[3] * 0.9;
    assert!((scrolled(&window, DOWNLOADS_SCROLL) - page).abs() < 8.0);
    assert_eq!(scrolled(&window, TABS), 0.0);
}

#[test]
fn keys_with_nothing_to_scroll_leave_the_tabs_alone() {
    for address in [
        "elaris://newtab",
        "elaris://history",
        "https://example.com/",
    ] {
        let mut window = window(address, 0, SIZE);
        point_at(&mut window, VIEWPORT);
        for place in [VIEWPORT, "toggle-sidebar"] {
            focus(&mut window, place);
            for key in [Key::PageDown, Key::End, Key::PageDown] {
                press(&mut window, key.clone());
                assert_eq!(scrolled(&window, TABS), 0.0, "{address}: {place}, {key:?}");
            }
        }
        // The pointer still picks them.
        point_at(&mut window, TABS);
        press(&mut window, Key::PageDown);
        assert!(scrolled(&window, TABS) > 0.0, "{address}: pointed at");
    }
}

#[test]
fn keys_page_the_tabs_while_the_sidebar_has_focus() {
    let mut window = window("elaris://downloads", 200, SIZE);
    point_at(&mut window, VIEWPORT);
    let tab = window.state.browser.active_tab().unwrap().id();
    for place in ["omnibox-launcher".to_owned(), format!("tab-{}", tab.raw())] {
        focus(&mut window, &place);
        press(&mut window, Key::PageDown);
        let page = rect(&window, TABS)[3] * 0.9;
        assert!((scrolled(&window, TABS) - page).abs() < 8.0, "{place}");
        press(&mut window, Key::PageUp);
        assert_eq!(scrolled(&window, TABS), 0.0, "{place}");
        assert_eq!(scrolled(&window, DOWNLOADS_SCROLL), 0.0, "{place}");
    }
}

#[test]
fn a_page_too_short_for_its_list_scrolls_away_its_header_first() {
    let mut window = window("elaris://bookmarks", 200, WINDOW_MIN_SIZE);
    point_at(&mut window, TABS);
    let place = |window: &Runtime<AppState>| {
        [
            scrolled(window, "internal-page"),
            scrolled(window, BOOKMARKS_SCROLL),
        ]
    };
    for from in [VIEWPORT, BOOKMARKS_SEARCH] {
        focus(&mut window, from);
        let mut places = vec![place(&window)];
        for _ in 0..5 {
            press(&mut window, Key::PageDown);
            places.push(place(&window));
        }
        assert_eq!(places[0], [0.0, 0.0]);
        assert!(places[1][0] > 0.0 && places[1][1] == 0.0, "{places:?}");
        assert!(places[5][1] > places[1][1], "{places:?}");
        // Back up the same way.
        for there in places.iter().rev().skip(1) {
            press(&mut window, Key::PageUp);
            let back = place(&window);
            let near = (0..2).all(|axis| (back[axis] - there[axis]).abs() < 1.0);
            assert!(near, "{from}: {back:?} is not {there:?} of {places:?}");
        }
    }
    assert_eq!(scrolled(&window, TABS), 0.0);
}

#[test]
fn the_address_bar_pages_its_suggestions() {
    use elaris_core::settings::AddressBarPosition;
    const RESULTS: &str = "omnibox-results";
    for position in [AddressBarPosition::Sidebar, AddressBarPosition::Toolbar] {
        let mut window = window("elaris://downloads", 200, (1100.0, 400.0));
        point_at(&mut window, TABS);
        window.update(move |state, tx| {
            state.settings.address_bar = position;
            state.settings.collapsed_toolbar = false;
            state.open_omnibox(omnibox::Mode::New);
            state.omnibox.set_scope(omnibox::Scope::Commands);
            tx.focus("omnibox-input", false);
        });
        settle(&mut window);
        assert_eq!(
            window.state.inline_omnibox(),
            position == AddressBarPosition::Toolbar
        );
        press(&mut window, Key::PageDown);
        assert!(scrolled(&window, RESULTS) > 0.0, "{position:?}");
        press(&mut window, Key::PageUp);
        assert_eq!(scrolled(&window, RESULTS), 0.0, "{position:?}");
        for region in [TABS, DOWNLOADS_SCROLL] {
            assert_eq!(scrolled(&window, region), 0.0, "{position:?}: {region}");
        }
    }
}

/// Scratch: a click opens a bookmark folder, and then the page keys, in either pane of a split,
/// whichever pane is in use, with a folder that overflows and with one that fits.
#[test]
fn zz_keys_after_a_click_opens_a_folder() {
    let space = || Key::Text(" ".into());
    for (side, pane) in [VIEWPORT, "right-page-viewport"].into_iter().enumerate() {
        for rows in [200u64, 2] {
            for in_use in [true, false] {
                let what = format!("{pane}, {rows} rows, in use: {in_use}");
                let mut state = state("elaris://bookmarks", 3);
                let folder = state
                    .change_bookmarks(|bookmarks| {
                        let folder = bookmarks.add_folder(BookmarkId::BAR, "Reading", 0)?;
                        for index in 0..rows {
                            let url = format!("https://example.org/{index}");
                            bookmarks.add_link(folder, &format!("Inside {index}"), &url, index)?;
                        }
                        Ok(folder)
                    })
                    .unwrap();
                let page = state.browser.active_tab().unwrap().id();
                let beside = state.browser.open_tab("https://example.com/").unwrap();
                let mut panes = [page, beside];
                panes.rotate_right(side);
                state.activate(panes[0]);
                state.place_split_tab(panes[1], 1);
                state.activate(if in_use { page } else { beside });
                let mut window = Runtime::new(state, view, (1800.0, 640.0), Env::new(false, 1.0));
                window.on_key = Some(crate::shortcuts::on_key);
                window.poll = Some(crate::app::poll);
                settle(&mut window);
                let [x, y, w, h] = rect(&window, &format!("bookmarks-row-{}", folder.get()));
                let (x, y) = (x + w / 2.0, y + h / 2.0);
                window.pointer_move(x, y);
                window.frame(0.0);
                window.pointer_down(x, y);
                window.frame(1.0 / 60.0);
                window.pointer_up(x, y);
                settle(&mut window);
                assert_eq!(window.state.bookmarks.page.folder, folder, "{what}");
                let tabs = scrolled(&window, TABS);
                let page = rect(&window, BOOKMARKS_SCROLL)[3] * 0.9;
                let far = |to: f32| if rows == 2 { 0.0 } else { to };
                for (key, to) in [
                    (Key::PageDown, page),
                    (space(), 2.0 * page),
                    (Key::PageUp, page),
                    (Key::Home, 0.0),
                    (Key::Down, 40.0),
                    (Key::Up, 0.0),
                ] {
                    press(&mut window, key.clone());
                    let at = scrolled(&window, BOOKMARKS_SCROLL);
                    println!("FOLDER {what}: {key:?} {at} (wanted {})", far(to));
                    assert!((at - far(to)).abs() < 8.0, "{what}: {key:?} went to {at}, not {}", far(to));
                    assert_eq!(scrolled(&window, TABS), tabs, "{what}: {key:?} left the tabs");
                }
                press(&mut window, Key::End);
                assert!(scrolled(&window, BOOKMARKS_SCROLL) >= far(2.0 * page), "{what}: End");
                assert_eq!(scrolled(&window, TABS), tabs, "{what}: End left the tabs");
            }
        }
    }
}
