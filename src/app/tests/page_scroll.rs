// SPDX-License-Identifier: GPL-3.0-only

//! Where an Elaris page opens when it comes back, and what stays in view while its list changes.

use super::page_keys::{PAGES, SIZE, rect, scrolled, settle, state};
use super::*;
use crate::browser::Browser;
use crate::storage::HistoryEvent;
use crate::ui::{BOOKMARKS_SCROLL, DOWNLOADS_SCROLL, HISTORY_SCROLL};
use elaris_core::bookmarks::BookmarkId;
use elaris_core::history::History;
use elaris_session::internal::InternalRoute;
use elaris_ui::{App, AppSpec, Env, Runtime};

const SETTINGS_SCROLL: &str = "settings-scroll";
const FRAME: f64 = 1.0 / 60.0;

type Step = fn(&mut Browser, TabId);

/// The app's own window. In it a change that no input caused, such as an answer from storage,
/// shows at once.
fn window(page: &str, rows: u64, size: (f32, f32)) -> Runtime<AppState> {
    let state = state(page, rows);
    let first = || AppState::new(None);
    let spec = AppSpec::new("Elaris test", size, first, crate::ui::view);
    let mut window = App::new(spec)
        .init(move || state)
        .headless_runtime(size, Env::new(false, 1.0));
    settle(&mut window);
    window
}

/// What the rows of the pages here are keyed with.
const ROWS: [&str; 4] = ["history-entry:", "bookmarks-row-", "download-", "shortcut-"];

/// The rows of `region` in view, from the top, and where each is drawn.
fn rows(window: &Runtime<AppState>, region: &str) -> Vec<(String, f32)> {
    let [_, top, _, height] = rect(window, region);
    let in_view = |[_, y, _, h]: [f32; 4]| y + h > top + 1.0 && y < top + height - 1.0;
    window
        .elements()
        .into_iter()
        .filter(|el| !el.exiting && in_view(el.rect))
        .filter_map(|el| Some((el.key?, el.rect[1])))
        .filter(|(key, _)| ROWS.iter().any(|row| key.starts_with(row)))
        .collect()
}

/// Checks that each of `left` is drawn where it was, to a pixel's rounding.
#[track_caller]
fn assert_in_place(window: &Runtime<AppState>, left: &[(String, f32)], when: &str) {
    assert!(left.len() > 2, "{when}: too few rows: {left:?}");
    for (row, was) in left {
        let at = window.presented(row).map(|(rect, _)| rect[1]);
        let stayed = at.is_some_and(|at| (at - was).abs() < 0.51);
        assert!(stayed, "{when}: {row} was at {was}, is at {at:?}");
    }
}

fn scroll(window: &mut Runtime<AppState>, region: &'static str, to: f32) {
    window.update(move |_, tx| tx.scroll_to_instant(region, 0.0, to));
    settle(window);
}

fn tab(window: &Runtime<AppState>) -> TabId {
    window.state.browser.active_tab().unwrap().id()
}

/// Takes `step` as a person does, with its motion, and draws the one frame in which the page
/// already has to be in place.
fn take(window: &mut Runtime<AppState>, tab: TabId, step: Step) {
    window.update(move |state, tx| {
        step(&mut state.browser, tab);
        tx.animated();
    });
    window.frame(FRAME);
}

fn show(browser: &mut Browser, tab: TabId, address: &str) {
    let route = InternalRoute::parse(address).unwrap();
    browser.navigate_internal(tab, route).unwrap();
}

fn to_website(browser: &mut Browser, tab: TabId) {
    browser.navigate(tab, "https://example.com/").unwrap();
}

fn to_about(browser: &mut Browser, tab: TabId) {
    show(browser, tab, "elaris://about");
}

fn to_another_tab(browser: &mut Browser, tab: TabId) {
    let mut tabs = browser.tabs().iter().map(Tab::id);
    let other = tabs.find(|other| *other != tab).unwrap();
    browser.activate_tab(other);
}

#[test]
fn a_page_opens_where_it_was_left() {
    let trips: [(&str, Step, Step); 4] = [
        ("Back from a website", to_website, Browser::go_back),
        ("Back from another page", to_about, Browser::go_back),
        ("Forward to it", Browser::go_back, Browser::go_forward),
        ("its tab again", to_another_tab, Browser::activate_tab),
    ];
    for [address, region, _] in PAGES {
        let mut window = window("elaris://about", 200, SIZE);
        let tab = tab(&window);
        window.update(move |state, _| show(&mut state.browser, tab, address));
        settle(&mut window);
        for (nth, (trip, leave, come_back)) in trips.into_iter().enumerate() {
            scroll(&mut window, region, 500.0 + 77.0 * nth as f32);
            let left = rows(&window, region);
            take(&mut window, tab, leave);
            settle(&mut window);
            assert!(window.presented(region).is_none(), "{address}: {trip}");
            take(&mut window, tab, come_back);
            assert_in_place(&window, &left, &format!("{address}: {trip}, first frame"));
            settle(&mut window);
            assert_in_place(&window, &left, &format!("{address}: {trip}, settled"));
        }
    }
}

#[test]
fn two_tabs_on_one_page_each_keep_their_place() {
    let mut window = window("elaris://downloads", 200, SIZE);
    let first = tab(&window);
    scroll(&mut window, DOWNLOADS_SCROLL, 700.0);
    let first_left = rows(&window, DOWNLOADS_SCROLL);
    take(&mut window, first, to_another_tab);
    let second = tab(&window);
    take(&mut window, second, |browser, tab| {
        show(browser, tab, "elaris://downloads");
    });
    assert_eq!(scrolled(&window, DOWNLOADS_SCROLL), 0.0);
    scroll(&mut window, DOWNLOADS_SCROLL, 1500.0);
    let second_left = rows(&window, DOWNLOADS_SCROLL);
    for _ in 0..2 {
        take(&mut window, first, Browser::activate_tab);
        assert_in_place(&window, &first_left, "the first tab");
        take(&mut window, second, Browser::activate_tab);
        assert_in_place(&window, &second_left, "the second tab");
    }
}

#[test]
fn settings_categories_each_keep_their_place() {
    const CATEGORIES: &str = "settings-nav-scroll";
    // Too short for the list of categories.
    let mut window = window("elaris://settings/keyboard", 0, (1100.0, 400.0));
    let tab = tab(&window);
    scroll(&mut window, SETTINGS_SCROLL, 500.0);
    scroll(&mut window, CATEGORIES, 1000.0);
    let keyboard = rows(&window, SETTINGS_SCROLL);
    let categories = scrolled(&window, CATEGORIES);
    assert!(categories > 0.0);

    window.update(|state, tx| state.select_settings_category("settings-layout", tx));
    window.frame(FRAME);
    assert_eq!(scrolled(&window, SETTINGS_SCROLL), 0.0, "not seen before");
    scroll(&mut window, SETTINGS_SCROLL, 120.0);
    for _ in 0..2 {
        take(&mut window, tab, Browser::go_back);
        assert_in_place(&window, &keyboard, "Back");
        take(&mut window, tab, Browser::go_forward);
        assert_eq!(scrolled(&window, SETTINGS_SCROLL), 120.0, "Forward");
    }
    assert_eq!(scrolled(&window, CATEGORIES), categories);
}

#[test]
fn a_setting_found_by_search_shows_wherever_its_page_was_left() {
    let mut window = window("elaris://settings/keyboard", 0, SIZE);
    let (first, _) = rows(&window, SETTINGS_SCROLL).swap_remove(0);
    scroll(&mut window, SETTINGS_SCROLL, 1.0e6);
    window.update(|state, _| state.settings_search.replace_text("tab"));
    settle(&mut window);
    let target = first.clone();
    window.update(move |state, tx| state.open_setting("settings-keyboard", target, tx));
    settle(&mut window);
    let shown = rows(&window, SETTINGS_SCROLL);
    assert!(shown.iter().any(|(row, _)| *row == first), "{shown:?}");
}

#[test]
fn a_list_that_changed_while_away_opens_at_the_same_rows() {
    for [address, region, _] in [PAGES[1], PAGES[2]] {
        let mut window = window(address, 200, SIZE);
        let tab = tab(&window);
        for at in [700.0, 0.0] {
            scroll(&mut window, region, at);
            let left = rows(&window, region);
            take(&mut window, tab, to_website);
            // Another download goes first in the list, and the first bookmark goes.
            window.update(move |state, _| {
                let file = format!("/tmp/another-{at}.bin");
                state.browser.add_saved_file(tab, Ok(file.into()));
                state
                    .change_bookmarks(|bookmarks| {
                        let bar = bookmarks.get(BookmarkId::BAR).unwrap();
                        let first = bar.children()[0].id;
                        bookmarks.remove(first)
                    })
                    .unwrap();
            });
            take(&mut window, tab, Browser::go_back);
            if at > 0.0 {
                assert_in_place(&window, &left, address);
                settle(&mut window);
                assert_in_place(&window, &left, address);
            } else {
                assert_eq!(scrolled(&window, region), 0.0);
                let now = rows(&window, region);
                assert_ne!(now[0].0, left[0].0, "{address}: the top shows what's new");
            }
        }
    }
}

#[test]
fn a_page_that_lists_something_else_opens_at_its_top() {
    let mut window = window("elaris://bookmarks", 200, SIZE);
    let tab = tab(&window);
    scroll(&mut window, BOOKMARKS_SCROLL, 700.0);
    take(&mut window, tab, to_website);
    window.update(|state, _| {
        let folder = state.change_bookmarks(|bookmarks| {
            let folder = bookmarks.add_folder(BookmarkId::OTHER, "Reading", 0)?;
            for index in 0..100 {
                let url = format!("https://example.com/reading/{index}");
                bookmarks.add_link(folder, "Chapter", &url, index)?;
            }
            Ok(folder)
        });
        state.bookmarks.page.folder = folder.unwrap();
    });
    take(&mut window, tab, Browser::go_back);
    assert_eq!(scrolled(&window, BOOKMARKS_SCROLL), 0.0);
}

#[test]
fn bookmarks_keeps_its_place_as_the_folders_move_above_it() {
    let mut window = window("elaris://bookmarks", 200, SIZE);
    scroll(&mut window, BOOKMARKS_SCROLL, 700.0);
    let (first, _) = rows(&window, BOOKMARKS_SCROLL).swap_remove(0);
    for width in [900.0, SIZE.0] {
        window.set_viewport((width, SIZE.1), 1.0);
        settle(&mut window);
        let now = rows(&window, BOOKMARKS_SCROLL);
        assert_eq!(now[0].0, first, "{width} wide: {now:?}");
    }
}

#[test]
fn a_page_made_wide_and_narrow_again_is_where_it_was() {
    // In a pane this narrow and short the whole page scrolls, in a wide one only its list.
    const PAGE: &str = "internal-page";
    let (narrow, wide) = ((820.0, 260.0), (1100.0, 260.0));
    let mut window = window("elaris://bookmarks", 200, narrow);
    scroll(&mut window, PAGE, 60.0);
    let header = |window: &Runtime<AppState>| rect(window, "internal-page-header")[1];
    let (left, scrolled) = (header(&window), scrolled(&window, PAGE));
    assert_eq!(scrolled, 60.0);
    for _ in 0..2 {
        window.set_viewport(wide, 1.0);
        settle(&mut window);
        assert_eq!(
            header(&window),
            left + scrolled,
            "the wide page is at its top"
        );
        window.set_viewport(narrow, 1.0);
        settle(&mut window);
        assert_eq!(header(&window), left, "the narrow one is where it was");
    }
}

fn visits(count: usize) -> History {
    let history = History::open(std::path::Path::new(":memory:")).unwrap();
    for index in 0..count {
        let url = format!("https://site{index}.example/");
        history.record_visit(&url, "").unwrap();
    }
    history
}

/// Answers the History page with what `history` lists now.
fn refresh(window: &mut Runtime<AppState>, history: &History) {
    let page = history.page("", None).unwrap();
    window.update(move |state, _| {
        let request = state.history_page.request();
        let answer = HistoryEvent::Page(0, request, Ok(page));
        assert!(state.history_page.receive(answer));
    });
}

fn address(row: &str) -> String {
    row["history-entry:".len()..].to_owned()
}

#[test]
fn history_holds_its_rows_while_visits_arrive() {
    // The page visited next, by its place among the rows in view, and the rows that stay.
    let cases = [
        (None, 0..usize::MAX),
        // The row at the top of the view goes to the front of the list, and the next is its top.
        (Some(0), 1..usize::MAX),
        // One in the middle goes, and what is below it closes up.
        (Some(4), 0..4),
    ];
    for (visited, stay) in cases {
        let history = visits(36);
        let mut window = window("elaris://history", 0, SIZE);
        refresh(&mut window, &history);
        settle(&mut window);
        scroll(&mut window, HISTORY_SCROLL, 700.0);
        let mut left = rows(&window, HISTORY_SCROLL);
        let url = visited.map_or("https://new.example/".into(), |row| address(&left[row].0));
        left = left[stay.start..stay.end.min(left.len())].to_vec();
        history.record_visit(&url, "").unwrap();
        refresh(&mut window, &history);
        for frame in 0..40 {
            window.frame(FRAME);
            assert_in_place(&window, &left, &format!("{visited:?}, frame {frame}"));
        }
        // At the very top, what is new shows.
        scroll(&mut window, HISTORY_SCROLL, 0.0);
        history.record_visit("https://newest.example/", "").unwrap();
        refresh(&mut window, &history);
        settle(&mut window);
        let first = &rows(&window, HISTORY_SCROLL)[0].0;
        assert_eq!(address(first), "https://newest.example/");
    }
}

#[test]
fn back_from_an_entry_finds_history_where_it_was() {
    let root = tempfile::tempdir().unwrap();
    let paths = storage::Paths::for_profile_root(root.path());
    let store = std::sync::Arc::new(Storage::open(paths.clone()).unwrap());
    let history = History::open(&paths.history_file).unwrap();
    for index in 0..36 {
        let url = format!("https://site{index}.example/");
        history.record_visit(&url, "").unwrap();
    }
    let mut window = window("elaris://history", 0, SIZE);
    window.state.storage = Some(store.clone());
    // Asks for the list, waits for the answer, and takes it.
    let poll = |window: &mut Runtime<AppState>| {
        for visits_changed in [true, false] {
            window.update(move |state, tx| {
                state.poll_history_page(tx, visits_changed);
            });
            store.flush_on_close().unwrap();
        }
    };
    poll(&mut window);
    settle(&mut window);
    scroll(&mut window, HISTORY_SCROLL, 700.0);
    let mut left = rows(&window, HISTORY_SCROLL);

    let tab = tab(&window);
    let url = address(&left[4].0);
    let opened = url.clone();
    window.update(move |state, tx| state.open_history_entry(&opened, false, tx));
    settle(&mut window);
    assert_eq!(active_url(&window.state), url);
    history.record_visit(&url, "").unwrap();

    take(&mut window, tab, Browser::go_back);
    assert_in_place(&window, &left, "the list as it was");
    poll(&mut window);
    left.truncate(4);
    for frame in 0..40 {
        window.frame(FRAME);
        assert_in_place(&window, &left, &format!("frame {frame} of the new list"));
    }
    let now = rows(&window, HISTORY_SCROLL);
    assert!(now.iter().all(|(row, _)| address(row) != url), "{now:?}");
}
