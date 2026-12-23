// SPDX-License-Identifier: GPL-3.0-only

//! Scratch: prints what the same steps give on two versions of the browser.

use super::*;
use crate::browser::split::Split;
use crate::tab::{TabId, TabSection};
use elaris_core::bookmarks::BookmarkId;
use elaris_core::settings::SidebarSide;
use elaris_ui::{Env, Key, KeyEvent, Mods, Runtime};

const FRAME: f64 = 1.0 / 60.0;
const TABS: &str = "tabs-scroll";
const BOOKMARKS: &str = "bookmarks-scroll";
const TOGGLE: &str = "toggle-sidebar";

fn frames(window: &mut Runtime<AppState>, count: usize) {
    for _ in 0..count {
        window.frame(FRAME);
    }
}

fn press(window: &mut Runtime<AppState>, key: Key) {
    let mods = Mods::default();
    window.key(KeyEvent { key, mods });
    frames(window, 40);
}

/// The middle of the element keyed `key`, of the one furthest left when there are several.
fn middle(window: &Runtime<AppState>, key: &str) -> (f32, f32) {
    let mut found: Option<[f32; 4]> = None;
    for element in window.elements() {
        let named = element.key.as_deref() == Some(key) && !element.exiting;
        if named && found.is_none_or(|rect| element.rect[0] < rect[0]) {
            found = Some(element.rect);
        }
    }
    let [x, y, width, height] = found.unwrap_or_else(|| panic!("no {key}"));
    (x + width / 2.0, y + height / 2.0)
}

fn point_at(window: &mut Runtime<AppState>, key: &str) {
    let (x, y) = middle(window, key);
    window.pointer_move(x, y);
    frames(window, 5);
}

/// How far each scroll region keyed `key` has carried its content.
fn offsets(window: &Runtime<AppState>, key: &str) -> Vec<f32> {
    let all = window.elements();
    let mut found = Vec::new();
    for (at, element) in all.iter().enumerate() {
        if element.key.as_deref() == Some(key) && !element.exiting {
            let content = all.iter().find(|child| child.parent == Some(at));
            found.push(content.map_or(0.0, |child| child.scrolled[1] - element.scrolled[1]));
        }
    }
    found
}

fn focus_of(window: &Runtime<AppState>) -> String {
    let focused = window.elements().into_iter().find(|element| element.focused);
    focused.map_or_else(
        || "nothing".to_owned(),
        |it| format!("{} {:?} {:?} at {}", it.role, it.key, it.label, it.path),
    )
}

/// The Bookmarks page with focus in it, among `tabs` tabs. The bar holds a folder of two links, a
/// folder of 200 and 200 links.
fn open(tabs: usize, side: SidebarSide) -> (Runtime<AppState>, [BookmarkId; 2]) {
    crate::profiles::ProfileShared::reset_test_windows();
    let mut state = AppState::new(Some("elaris://bookmarks"));
    let page = state.browser.active_tab().unwrap().id();
    for index in 1..tabs {
        let url = format!("https://tab{index}.example/");
        state.browser.open_tab(&url).unwrap();
    }
    state.browser.activate_tab(page);
    state.set_sidebar_side(side);
    let folders = state
        .change_bookmarks(|bookmarks| {
            let short = bookmarks.add_folder(BookmarkId::BAR, "Short", 0)?;
            let long = bookmarks.add_folder(BookmarkId::BAR, "Long", 0)?;
            for (folder, links) in [(short, 2_u64), (long, 200), (BookmarkId::BAR, 200)] {
                for index in 0..links {
                    let url = format!("https://example.com/{}/{index}", folder.get());
                    bookmarks.add_link(folder, &format!("Link {index}"), &url, index)?;
                }
            }
            Ok([short, long])
        })
        .unwrap();
    let size = (1100.0, 640.0);
    let mut window = Runtime::new(state, crate::ui::view, size, Env::new(false, 1.0));
    window.poll = Some(crate::app::poll);
    window.on_key = Some(crate::shortcuts::on_key);
    frames(&mut window, 60);
    window.update(|state, tx| {
        tx.focus(crate::ui::viewport::page_focus_key(&state.browser), false);
    });
    frames(&mut window, 10);
    (window, folders)
}

fn row(id: BookmarkId) -> String {
    format!("bookmarks-row-{}", id.get())
}

/// Clicks the element keyed `key`, with `held` frames between press and release.
fn click(window: &mut Runtime<AppState>, key: &str, held: usize) {
    let (x, y) = middle(window, key);
    window.pointer_move(x, y);
    frames(window, 5);
    window.pointer_down(x, y);
    frames(window, held);
    window.pointer_up(x, y);
    frames(window, 40);
}

/// Presses Page Down and then End, and tells where the tab list and the page stand after each.
fn page_keys(window: &mut Runtime<AppState>) -> String {
    let mut seen = String::new();
    for (name, key) in [("PageDown", Key::PageDown), ("End", Key::End)] {
        press(window, key);
        let (tabs, page) = (offsets(window, TABS), offsets(window, BOOKMARKS));
        seen.push_str(&format!(" {name}: tabs {tabs:.0?} page {page:.0?};"));
    }
    seen
}

const LAYOUTS: [(usize, SidebarSide); 3] = [
    (60, SidebarSide::Left),
    (3, SidebarSide::Left),
    (60, SidebarSide::Right),
];

#[test]
fn a_click_opens_a_folder() {
    for (tabs, side) in LAYOUTS {
        for (at, name) in [(0, "short"), (1, "long")] {
            for off in [false, true] {
                let (mut window, folders) = open(tabs, side);
                click(&mut window, &row(folders[at]), 2);
                let opened = window.state.bookmarks.page.folder == folders[at];
                let focus = focus_of(&window);
                if off {
                    point_at(&mut window, TOGGLE);
                }
                let seen = page_keys(&mut window);
                println!(
                    "\nPROBE F1 {tabs} tabs {side:?}, {name} folder (opened {opened}), pointer \
                     off the list {off}: focus {focus};{seen}"
                );
            }
        }
    }
}

#[test]
fn how_long_the_button_is_held() {
    for held in [0, 1, 2, 10] {
        let (mut window, folders) = open(60, SidebarSide::Left);
        click(&mut window, &row(folders[0]), held);
        let focus = focus_of(&window);
        println!("\nPROBE F1 button held for {held} frames: focus {focus}");
    }
}

#[test]
fn other_keys_after_a_click() {
    let space = Key::Text(" ".into());
    for (name, key) in [("Tab", Key::Tab), ("Space", space), ("Down", Key::Down)] {
        let (mut window, folders) = open(60, SidebarSide::Left);
        click(&mut window, &row(folders[0]), 2);
        let links = |window: &Runtime<AppState>| {
            let bookmarks = window.state.bookmarks().clone();
            bookmarks.get(folders[0]).map_or(0, |it| it.children().len())
        };
        let (before, had) = (focus_of(&window), links(&window));
        press(&mut window, key);
        let (after, has) = (focus_of(&window), links(&window));
        let (tabs, page) = (offsets(&window, TABS), offsets(&window, BOOKMARKS));
        println!(
            "\nPROBE F1 then {name}: focus {before} -> {after}; folder holds {had} -> {has}; tabs \
             {tabs:.0?} page {page:.0?}"
        );
    }
}

#[test]
fn page_keys_from_the_toolbar() {
    for (tabs, side) in LAYOUTS {
        let (mut window, _) = open(tabs, side);
        point_at(&mut window, TOGGLE);
        window.update(|_, tx| tx.focus(TOGGLE, true));
        frames(&mut window, 10);
        let focus = focus_of(&window);
        let seen = page_keys(&mut window);
        println!("\nPROBE F3 {tabs} tabs {side:?}, focus {focus};{seen}");
    }
    let (mut window, _) = open(3, SidebarSide::Left);
    point_at(&mut window, TOGGLE);
    window.update(|state, tx| {
        crate::shortcuts::dispatch(state, crate::shortcuts::Shortcut::Find, tx);
    });
    frames(&mut window, 20);
    let focus = focus_of(&window);
    let seen = page_keys(&mut window);
    println!("\nPROBE F3 find bar open, focus {focus};{seen}");
}

#[test]
fn two_pages_in_a_split() {
    for toolbar in [true, false] {
        let (mut window, folders) = open(3, SidebarSide::Left);
        window.update(|state, _| {
            let left = state.browser.active_tab().unwrap().id();
            let right = state.browser.open_tab("elaris://bookmarks").unwrap();
            state.browser.split = Split::of(&[left, right], 0.5);
            state.activate(right);
        });
        frames(&mut window, 60);
        let side = window.state.browser.focused_side();
        if toolbar {
            point_at(&mut window, TOGGLE);
            window.update(|_, tx| tx.focus(TOGGLE, true));
            frames(&mut window, 10);
        } else {
            window.update(|state, tx| {
                tx.focus(crate::ui::viewport::page_focus_key(&state.browser), false);
            });
            frames(&mut window, 10);
            click(&mut window, &row(folders[1]), 2);
        }
        let (focus, now) = (focus_of(&window), window.state.browser.focused_side());
        let seen = page_keys(&mut window);
        println!(
            "\nPROBE split, toolbar {toolbar}: side {side} -> {now}, focus {focus};{seen}"
        );
    }
}

fn order(window: &Runtime<AppState>) -> Vec<TabId> {
    window.state.browser.space_tabs().map(|tab| tab.id()).collect()
}

/// Drags a tab `rows` rows along the floating sidebar's list, which is at its end or, unless
/// `wheel`, where it opened. `leave` lets the pointer leave the panel and come back before.
fn drag_in_the_floating_list(wheel: bool, leave: bool, rows: f32, held: usize) {
    crate::profiles::ProfileShared::reset_test_windows();
    let mut state = AppState::new(Some("tab-0.example"));
    for index in 1..40 {
        let url = format!("tab-{index}.example");
        state.browser.open_tab(&url).unwrap();
    }
    let ids: Vec<TabId> = state.browser.space_tabs().map(|tab| tab.id()).collect();
    let pinned = TabSection::Pinned;
    state.browser.move_tab_to(ids[0], pinned, 0).unwrap();
    let last = state.browser.space_tabs().last().unwrap().id();
    state.activate(last);
    state.sidebar.collapsed = true;
    let size = (960.0, 640.0);
    let mut window = Runtime::new(state, crate::ui::view, size, Env::new(false, 1.0));
    window.poll = Some(crate::app::poll);
    frames(&mut window, 60);
    window.pointer_move(2.0, 320.0);
    frames(&mut window, 60);
    if wheel {
        let (x, y) = middle(&window, TABS);
        window.pointer_move(x, y);
        window.wheel(x, y, -5000.0);
        frames(&mut window, 60);
    }
    let left = |window: &Runtime<AppState>| {
        let panel = window.presented("sidebar-peek");
        panel.map_or(f32::NAN, |(rect, _)| rect[0])
    };
    let (open_at, mut moved) = (left(&window), false);
    if leave {
        window.pointer_move(480.0, 320.0);
        for _ in 0..30 {
            window.frame(FRAME);
            if left(&window) < open_at - 1.0 {
                moved = true;
                break;
            }
        }
        window.pointer_move(60.0, 320.0);
        frames(&mut window, 60);
    }
    let back = (left(&window) - open_at).abs() < 0.5;

    let start = order(&window);
    let list = window.presented(TABS).unwrap().0;
    let mut seen = Vec::new();
    for (index, id) in start.iter().enumerate() {
        if let Some((rect, _)) = window.presented(&format!("tab-{}", id.raw()))
            && rect[1] >= list[1]
            && rect[1] + rect[3] <= list[1] + list[3]
        {
            seen.push((index, rect));
        }
    }
    let half = seen.len() / 2;
    let (from, rect) = seen[half];
    let pitch = seen[half + 1].1[1] - rect[1];
    let known = window.state.tab_drag.tab_rect(start[from]);
    let known = known.map_or(f32::NAN, |known| known[1] - rect[1]);
    let scrolled = offsets(&window, TABS);

    let (x, y) = (rect[0] + 24.0, rect[1] + rect[3] / 2.0);
    window.pointer_move(x, y);
    window.frame(FRAME);
    window.pointer_down(x, y);
    window.frame(FRAME);
    let steps = if held == 0 { 1 } else { 20 };
    for step in 1..=steps {
        let part = step as f32 / steps as f32;
        window.pointer_move(x, y + pitch * rows * part);
        window.frame(FRAME);
    }
    frames(&mut window, held);
    let dragging = window.state.tab_drag.is_dragging();
    let stayed = offsets(&window, TABS) == scrolled;
    window.pointer_up(x, y + pitch * rows);
    frames(&mut window, 60);
    let to = order(&window).iter().position(|id| *id == start[from]);
    let section = window.state.browser.tab(start[from]).unwrap().section();
    let pinned = section == TabSection::Pinned;
    println!(
        "\nPROBE F2 wheeled {wheel}, left and came back {leave} (slid {moved}, back {back}), \
         list at {scrolled:.0?}, the drag's row is off by {known:.0}: tab {from} moved by {rows} \
         rows, held {held} frames (dragging {dragging}, list still {stayed}): now at {to:?}, \
         pinned {pinned}"
    );
}

#[test]
fn a_drag_in_the_floating_list() {
    for wheel in [false, true] {
        for leave in [false, true] {
            for (rows, held) in [(2.0, 20), (-2.0, 20), (1.0, 0)] {
                drag_in_the_floating_list(wheel, leave, rows, held);
            }
        }
    }
}
