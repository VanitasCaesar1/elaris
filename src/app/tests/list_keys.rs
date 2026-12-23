// SPDX-License-Identifier: GPL-3.0-only

//! The keyboard on the Bookmarks and Downloads pages: into their lists and out again, along rows
//! the list has built or not, and through a row's buttons.

use super::*;
use crate::app::downloads_page::Item;
use crate::engine::{Command, DownloadAction, Engine, FakeEngine};
use crate::ui::{BOOKMARKS_SCROLL, BOOKMARKS_SEARCH, DOWNLOADS_SCROLL, DOWNLOADS_SEARCH};
use elaris_core::bookmarks::BookmarkId;
use elaris_core::downloads::{Download, DownloadId, Request, Status};
use elaris_ui::{Env, Mods, Runtime};

/// A page in its window, and how to use it by hand.
struct Page {
    window: Runtime<AppState>,
    engine: FakeEngine,
    /// The scroller around the page's list, and the search field above it.
    list: &'static str,
    search: &'static str,
}

impl Page {
    fn open(mut state: AppState, list: &'static str, search: &'static str) -> Self {
        let (engine, fake) = Engine::fake();
        state.browser.connect(engine);
        let size = (1280.0, 860.0);
        let mut window = Runtime::new(state, crate::ui::view, size, Env::new(false, 1.0));
        window.on_key = Some(crate::shortcuts::on_key);
        let mut page = Self {
            window,
            engine: fake,
            list,
            search,
        };
        page.settle();
        page.commands();
        page
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.window.frame(1.0 / 60.0);
        }
    }

    /// Draws frames until nothing moves, for two thirds of a second at most.
    fn settle(&mut self) {
        let mut still = 0;
        for _ in 0..20 {
            let moving = self.window.frame(1.0 / 30.0);
            still = if moving { 0 } else { still + 1 };
            if still == 3 {
                return;
            }
        }
    }

    fn commands(&self) -> Vec<Command> {
        self.engine.commands.try_iter().collect()
    }

    /// Presses a key, and draws the few frames before the next.
    fn press(&mut self, key: Key) {
        self.press_with(key, Mods::default());
    }

    fn press_with(&mut self, key: Key, mods: Mods) {
        self.window.key(KeyEvent { key, mods });
        self.frames(3);
    }

    /// Goes on holding a key down.
    fn hold(&mut self, key: Key) {
        for _ in 0..5 {
            let mods = Mods::default();
            self.window.repeat_key(KeyEvent {
                key: key.clone(),
                mods,
            });
            self.frames(1);
        }
    }

    fn click(&mut self, key: &str) {
        let ([x, y, width, height], _) = self.window.presented(key).unwrap();
        let (x, y) = (x + width / 2.0, y + height / 2.0);
        self.window.pointer_move(x, y);
        self.frames(1);
        self.window.pointer_down(x, y);
        self.frames(1);
        self.window.pointer_up(x, y);
        self.frames(3);
    }

    fn focus(&mut self, key: &str) {
        let key = key.to_owned();
        self.window.update(move |_, tx| tx.focus(key, true));
        self.frames(2);
    }

    /// Scrolls to the end of the list, so that its first rows are no longer built.
    fn scroll_to_end(&mut self) {
        let list = self.list;
        self.window
            .update(move |_, tx| tx.scroll_to_instant(list, 0.0, 1.0e6));
        self.frames(3);
    }

    fn focused(&self) -> Option<elaris_ui::ElementInfo> {
        let mut elements = self.window.elements().into_iter();
        elements.find(|element| element.focused)
    }

    fn focused_key(&self) -> String {
        let key = self.focused().and_then(|element| element.key);
        key.unwrap_or_default()
    }

    fn focused_label(&self) -> String {
        let label = self.focused().and_then(|element| element.label);
        label.unwrap_or_default()
    }

    /// Checks that the element keyed `key` has focus, with its ring, and is drawn in the list's
    /// view.
    #[track_caller]
    fn assert_at(&mut self, key: &str, when: &str) {
        self.settle();
        let focused = self.focused().unwrap_or_else(|| panic!("{when}: no focus"));
        assert_eq!(focused.key.as_deref(), Some(key), "{when}");
        assert!(focused.focus_visible, "{when}: {key} shows no ring");
        if key == self.search {
            return;
        }
        let [_, y, _, height] = focused.rect;
        let ([_, top, _, view], _) = self.window.presented(self.list).unwrap();
        let inside = y >= top - 0.5 && y + height <= top + view + 0.5;
        assert!(inside, "{when}: {key} is at {y}, the list shows {top} on");
    }

    /// The Tab stops of the window, from the search field on and around to it.
    fn tab_stops(&mut self) -> Vec<String> {
        let mut stops = Vec::new();
        self.focus(self.search);
        for _ in 0..200 {
            self.press(Key::Tab);
            if self.focused_key() == self.search {
                return stops;
            }
            stops.push(self.focused_key());
        }
        panic!("Tab never came back around: {stops:?}");
    }
}

fn row(id: BookmarkId) -> String {
    format!("bookmarks-row-{}", id.get())
}

fn more(id: BookmarkId) -> String {
    format!("bookmarks-more-{}", id.get())
}

/// The Bookmarks page on `links` links. The one before the last is named apart from the others.
fn bookmarks(links: u64) -> Page {
    let mut state = AppState::new(Some("elaris://bookmarks"));
    state
        .change_bookmarks(|bookmarks| {
            for index in 0..links {
                let title = match links - index {
                    2 => "Zebra".to_owned(),
                    _ => format!("Link {index}"),
                };
                let url = format!("https://example.com/{index}");
                bookmarks.add_link(BookmarkId::BAR, &title, &url, index)?;
            }
            Ok(())
        })
        .unwrap();
    Page::open(state, BOOKMARKS_SCROLL, BOOKMARKS_SEARCH)
}

/// The bookmarks the page lists, in order.
fn bookmark_rows(page: &Page) -> Vec<BookmarkId> {
    let bookmarks = page.window.state.bookmarks();
    bookmarks.bar().iter().map(|link| link.id).collect()
}

fn download(status: Status, name: &str) -> Download {
    let url = format!("https://example.com/{name}");
    let id = DownloadId::next().unwrap();
    Download {
        filename: name.to_owned(),
        destination: Some(format!("/tmp/{name}").into()),
        status,
        can_resume: true,
        ..Download::pending(id, &Request::new(&url), url)
    }
}

fn downloads(list: impl IntoIterator<Item = Download>) -> Page {
    let state = AppState::new(Some("elaris://downloads"));
    for download in list {
        state.browser.seed_download(download);
    }
    Page::open(state, DOWNLOADS_SCROLL, DOWNLOADS_SEARCH)
}

/// The downloads the page lists, in order.
fn download_rows(page: &Page) -> Vec<DownloadId> {
    let listed = &page.window.state.downloads_page;
    let items = (0..listed.len()).filter_map(|index| listed.item(index));
    let ids = items.filter_map(|item| match item {
        Item::Heading(_) => None,
        Item::Download(download) => Some(download.id),
    });
    ids.collect()
}

fn page_row(id: DownloadId) -> String {
    format!("download-{}", id.get())
}

fn button(id: DownloadId, label: &str) -> String {
    format!("download-{}-{label}", id.get())
}

/// Each page with a list longer than its view, and the keys of its rows.
fn long_lists() -> [(Page, Vec<String>); 2] {
    let links = bookmarks(200);
    let running = (0..3).map(|n| download(Status::Downloading, &format!("part-{n}")));
    let files = (0..200).map(|n| match n {
        1 => download(Status::Completed, "zebra.png"),
        _ => download(Status::Completed, &format!("file-{n}")),
    });
    let files = downloads(running.chain(files));
    let rows = bookmark_rows(&links).into_iter().map(row).collect();
    let file_rows = download_rows(&files).into_iter().map(page_row).collect();
    [(links, rows), (files, file_rows)]
}

#[test]
fn the_search_field_and_the_list_lead_to_each_other() {
    for (mut page, rows) in long_lists() {
        let (list, search) = (page.list, page.search);
        for key in [Key::Down, Key::Enter] {
            page.focus(search);
            page.press(key.clone());
            page.assert_at(&rows[0], &format!("{list}: {key:?} in the field"));
            page.press(Key::Up);
            page.assert_at(search, &format!("{list}: Up from the first row"));
        }
        page.scroll_to_end();
        assert!(page.window.find(&rows[0]).is_none(), "{list}: still built");
        page.press(Key::Down);
        page.assert_at(&rows[0], &format!("{list}: Down, the first row unbuilt"));
        page.press(Key::Down);
        page.assert_at(&rows[1], &format!("{list}: Down again"));
        page.press(Key::Up);
        page.assert_at(&rows[0], &format!("{list}: Up again"));
    }
}

#[test]
fn a_search_leads_to_its_first_result() {
    let (mut links, rows) = long_lists().into_iter().next().unwrap();
    links.focus(BOOKMARKS_SEARCH);
    links.press(Key::Text("Zebra".into()));
    links.press(Key::Down);
    let zebra = &rows[rows.len() - 2];
    links.assert_at(zebra, "Down in a search");
    links.press(Key::Down);
    links.assert_at(zebra, "Down on its only result");
}

#[test]
fn the_ends_and_a_letter_reach_rows_the_list_has_not_built() {
    for (mut page, rows) in long_lists() {
        let list = page.list;
        let last = rows.last().unwrap();
        page.focus(&rows[0]);
        assert!(page.window.find(last).is_none(), "{list}: built already");
        page.press(Key::End);
        page.assert_at(last, &format!("{list}: End"));
        page.press(Key::Home);
        page.assert_at(&rows[0], &format!("{list}: Home"));
        page.press(Key::Text("z".into()));
        page.assert_at(&rows[rows.len() - 2], &format!("{list}: a letter"));
    }
}

#[test]
fn a_list_is_one_tab_stop_whatever_its_rows_hold() {
    for (mut page, rows) in long_lists() {
        // Every control on Linux and Windows. On macOS lists alone, unless its setting is on.
        for every_control in [true, false] {
            page.window.set_full_keyboard_access(every_control);
            let stops = page.tab_stops();
            let of = |start: &str| stops.iter().filter(|stop| stop.starts_with(start)).count();
            assert_eq!(
                of("bookmarks-row-") + of("bookmarks-more-") + of("download-"),
                1,
                "{stops:?}"
            );
            assert!(stops.contains(&rows[0]), "{stops:?}");
            if page.list == BOOKMARKS_SCROLL {
                assert_eq!(of("bookmarks-folder-"), 1, "{stops:?}");
                let open = format!("bookmarks-folder-{}", BookmarkId::BAR.get());
                assert!(stops.contains(&open), "{stops:?}");
            }
        }
    }
}

#[test]
fn the_arrows_go_through_a_bookmarks_row_and_its_button() {
    let mut page = bookmarks(200);
    let ids = bookmark_rows(&page);
    page.focus(&row(ids[1]));
    page.press(Key::Right);
    page.assert_at(&more(ids[1]), "Right from a row");
    page.press(Key::Right);
    page.assert_at(&more(ids[1]), "Right from its last button");
    page.press(Key::Left);
    page.assert_at(&row(ids[1]), "Left from its button");
    page.press(Key::Left);
    page.assert_at(&row(ids[1]), "Left from a row");
    for (key, to) in [(Key::Down, ids[2]), (Key::Up, ids[1])] {
        page.press(Key::Right);
        page.press(key.clone());
        page.assert_at(&row(to), &format!("{key:?} from a button"));
    }
    page.press(Key::Right);
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    page.press_with(Key::Tab, shift);
    page.assert_at(&row(ids[1]), "Shift+Tab from a button");
    page.press(Key::Up);
    page.press(Key::Right);
    page.press(Key::Up);
    page.assert_at(BOOKMARKS_SEARCH, "Up from the first row's button");
}

#[test]
fn selecting_adds_a_checkbox_to_the_arrows_but_no_tab_stop() {
    let mut page = bookmarks(200);
    let ids = bookmark_rows(&page);
    page.window
        .update(|state, _| state.bookmarks.page.editing_multiple = true);
    page.settle();
    let select = |id: BookmarkId| format!("bookmarks-select-{}", id.get());
    let stops = page.tab_stops();
    let in_rows = stops.iter().filter(|stop| {
        ["bookmarks-row-", "bookmarks-more-"]
            .iter()
            .any(|start| stop.starts_with(start))
            || ids.iter().any(|&id| **stop == select(id))
    });
    assert_eq!(in_rows.count(), 1, "{stops:?}");

    page.focus(&row(ids[1]));
    page.press(Key::Enter);
    assert!(page.window.state.bookmarks.page.selected(ids[1]));
    page.assert_at(&row(ids[1]), "Return selects a row");
    page.press(Key::Down);
    page.press(Key::Right);
    page.assert_at(&select(ids[2]), "Right from a row");
    page.press(Key::Enter);
    assert_eq!(page.window.state.bookmarks.page.selected_count(), 2);
    page.press(Key::Right);
    page.assert_at(&more(ids[2]), "Right from its checkbox");
}

#[test]
fn deleting_selected_bookmarks_keeps_the_keyboard_in_the_list() {
    let mut page = bookmarks(5);
    let mut left = bookmark_rows(&page);
    let select = |page: &mut Page, ids: &[BookmarkId]| {
        let mods = Mods {
            cmd: true,
            ..Mods::default()
        };
        for &id in ids {
            let selected = |state: &mut AppState, _: &mut _| {
                state.bookmarks.page.select_row(id, mods);
            };
            page.window.update(selected);
        }
        page.focus(&row(ids[0]));
    };
    select(&mut page, &[left[1]]);
    page.press(Key::Delete);
    left.remove(1);
    assert_eq!(bookmark_rows(&page), left);
    page.assert_at(&row(left[1]), "deleted one");

    // More than one asks first.
    select(&mut page, &[left[2], left[3]]);
    page.press(Key::Delete);
    page.settle();
    assert_eq!(page.focused_key(), "bookmarks-cancel");
    page.press(Key::Tab);
    assert_eq!(page.focused_key(), "bookmarks-confirm");
    page.press(Key::Enter);
    left.truncate(2);
    assert_eq!(bookmark_rows(&page), left);
    page.assert_at(&row(left[1]), "deleted the last two");
}

/// A search lists what is in a folder below it, and that leaves with the folder.
#[test]
fn deleting_a_found_folder_goes_on_from_a_row_that_is_left() {
    for by_menu in [true, false] {
        let mut state = AppState::new(Some("elaris://bookmarks"));
        let (first, folder, other) = state
            .change_bookmarks(|bookmarks| {
                // The windows of one test share their bookmarks.
                *bookmarks = Default::default();
                let url = "https://example.com/";
                let first = bookmarks.add_link(BookmarkId::BAR, "First", url, 0)?;
                let folder = bookmarks.add_folder(BookmarkId::BAR, "Example", 0)?;
                bookmarks.add_link(folder, "Inside", url, 0)?;
                let other = bookmarks.add_link(BookmarkId::BAR, "Other", url, 0)?;
                Ok((first, folder, other))
            })
            .unwrap();
        state.bookmarks.page.search.replace_text("example");
        let mut page = Page::open(state, BOOKMARKS_SCROLL, BOOKMARKS_SEARCH);
        if by_menu {
            page.focus(&row(folder));
            for key in [Key::Right, Key::Enter] {
                page.press(key);
                page.settle();
            }
            page.press(Key::End);
            assert_eq!(page.focused_label(), "Delete");
        } else {
            let mods = Mods {
                cmd: true,
                ..Mods::default()
            };
            page.window.update(|state, _| {
                state.bookmarks.page.select_row(first, mods);
                state.bookmarks.page.select_row(folder, mods);
            });
            page.focus(&row(folder));
            page.press(Key::Delete);
            page.settle();
            page.press(Key::Tab);
            assert_eq!(page.focused_key(), "bookmarks-confirm");
        }
        page.press(Key::Enter);
        let left = if by_menu {
            vec![first, other]
        } else {
            vec![other]
        };
        assert_eq!(bookmark_rows(&page), left);
        page.assert_at(&row(other), "deleted a found folder");
    }
}

#[test]
fn a_bookmarks_menu_opens_from_the_keyboard_and_hands_focus_back() {
    let mut page = bookmarks(4);
    let ids = bookmark_rows(&page);
    page.focus(&row(ids[1]));
    page.press(Key::Right);
    page.press(Key::Enter);
    page.settle();
    assert_eq!(page.window.state.bookmarks.row_menu, Some(ids[1]));
    assert_eq!(page.focused_label(), "Open in New Tab");
    page.press(Key::Escape);
    page.settle();
    assert_eq!(page.window.state.bookmarks.row_menu, None);
    page.assert_at(&more(ids[1]), "Escape from the menu");

    // Opened with the mouse, the arrows go into it too, not along the rows under it.
    page.click(&more(ids[2]));
    page.settle();
    assert_eq!(page.window.state.bookmarks.row_menu, Some(ids[2]));
    assert_ne!(page.focused_label(), "Open in New Tab");
    page.press(Key::Down);
    assert_eq!(page.focused_label(), "Open in New Tab");
    page.press(Key::Escape);
    page.settle();

    // Deleting a bookmark there goes on to the one after it, or before it at the end.
    let mut left = ids;
    for (from, to) in [(1, Some(1)), (2, Some(1)), (0, Some(0)), (0, None)] {
        page.focus(&row(left[from]));
        for key in [Key::Right, Key::Enter] {
            page.press(key);
            page.settle();
        }
        page.press(Key::End);
        assert_eq!(page.focused_label(), "Delete");
        page.press(Key::Enter);
        left.remove(from);
        assert_eq!(bookmark_rows(&page), left);
        let to = to.map_or(BOOKMARKS_SEARCH.to_owned(), |to: usize| row(left[to]));
        page.assert_at(&to, &format!("deleted row {from}"));
    }
}

#[test]
fn return_on_a_folder_goes_on_inside_it() {
    let mut state = AppState::new(Some("elaris://bookmarks"));
    let (full, empty, inside) = state
        .change_bookmarks(|bookmarks| {
            let full = bookmarks.add_folder(BookmarkId::BAR, "Full", 0)?;
            let empty = bookmarks.add_folder(BookmarkId::BAR, "Empty", 0)?;
            let inside = bookmarks.add_link(full, "Inside", "https://example.com/", 0)?;
            Ok((full, empty, inside))
        })
        .unwrap();
    let mut page = Page::open(state, BOOKMARKS_SCROLL, BOOKMARKS_SEARCH);
    let folder = |id: BookmarkId| format!("bookmarks-folder-{}", id.get());

    page.focus(&row(full));
    page.press(Key::Enter);
    assert_eq!(page.window.state.bookmarks.page.folder, full);
    page.assert_at(&row(inside), "Return on a folder");

    // The folders beside the list: Tab comes to the open one, and Return opens another.
    page.focus(&folder(BookmarkId::BAR));
    page.press(Key::Down);
    assert_eq!(page.focused_key(), folder(full));
    assert_eq!(page.window.state.bookmarks.page.folder, full);
    page.press(Key::Up);
    page.press(Key::Enter);
    assert_eq!(page.window.state.bookmarks.page.folder, BookmarkId::BAR);
    assert_eq!(page.focused_key(), folder(BookmarkId::BAR));

    page.focus(&row(empty));
    page.press(Key::Enter);
    assert_eq!(page.window.state.bookmarks.page.folder, empty);
    page.settle();
    assert_eq!(page.focused_key(), folder(empty), "an empty folder");
    assert!(page.focused().unwrap().focus_visible, "an empty folder");
}

#[test]
fn return_and_delete_act_on_the_focused_download_once() {
    use DownloadAction::{Cancel, Open, Resume};

    let open = |name: &str| Open(format!("/tmp/{name}").into());
    let cases: [(Status, Option<DownloadAction>, Option<DownloadAction>); 4] = [
        (Status::Completed, Some(open("file")), None),
        (Status::Paused, Some(Resume), Some(Cancel)),
        (Status::Downloading, None, Some(Cancel)),
        (Status::Pending, None, Some(Cancel)),
    ];
    for (status, on_return, on_delete) in cases {
        for (key, action) in [(Key::Enter, on_return), (Key::Delete, on_delete)] {
            let file = download(status, "file");
            let others = ["other-1", "other-2"].map(|name| download(status, name));
            let id = file.id;
            let mut page = downloads([file].into_iter().chain(others));
            page.focus(&page_row(id));
            page.press(key.clone());
            page.hold(key.clone());
            let sent: Vec<_> = action
                .into_iter()
                .map(|action| Command::DownloadAction(id, action, false))
                .collect();
            assert_eq!(page.commands(), sent, "{status:?}: {key:?}");
            let removed = status == Status::Completed && key == Key::Delete;
            let left = download_rows(&page);
            assert_eq!(left.contains(&id), !removed, "{status:?}: {key:?}");
            assert_eq!(left.len(), if removed { 2 } else { 3 });
        }
    }
}

#[test]
fn return_tries_a_failed_download_again_and_stays_with_it() {
    let failed = download(Status::Failed, "file");
    let id = failed.id;
    let done = (0..60).map(|n| download(Status::Completed, &format!("done-{n}")));
    // The oldest is last, far below where a download that starts over goes.
    let mut page = downloads([failed].into_iter().chain(done));
    page.focus(&page_row(download_rows(&page)[0]));
    page.press(Key::End);
    page.assert_at(&page_row(id), "End");
    page.press(Key::Enter);
    let sent = page.commands();
    let [Command::StartDownload(again, request)] = &sent[..] else {
        panic!("{sent:?}");
    };
    assert_eq!(request.url, "https://example.com/file");
    assert!(!download_rows(&page).contains(&id));
    page.assert_at(&page_row(*again), "Return on a failed download");
}

#[test]
fn taking_downloads_off_the_list_keeps_the_keyboard_in_it() {
    let files = ["a", "b", "c", "d"].map(|name| download(Status::Completed, name));
    let mut page = downloads(files);
    let mut left = download_rows(&page);
    page.focus(&page_row(left[1]));
    page.press(Key::Delete);
    left.remove(1);
    assert_eq!(download_rows(&page), left);
    page.assert_at(&page_row(left[1]), "Delete");

    // By its button, which leaves with the row.
    for label in ["Open file", "Reveal in file manager", "Remove from list"] {
        page.press(Key::Right);
        page.assert_at(&button(left[1], label), "Right");
    }
    page.press(Key::Enter);
    left.remove(1);
    assert_eq!(download_rows(&page), left);
    page.assert_at(&page_row(left[1]), "its Remove button");

    page.press(Key::Backspace);
    left.remove(1);
    page.assert_at(&page_row(left[0]), "Delete on the last row");
    page.press(Key::Delete);
    assert!(download_rows(&page).is_empty());
    page.assert_at(DOWNLOADS_SEARCH, "Delete on the only row");
}

#[test]
fn a_click_gives_no_download_the_keys() {
    let file = download(Status::Completed, "file");
    let id = file.id;
    let mut page = downloads([file]);
    page.focus(DOWNLOADS_SEARCH);
    page.click(&page_row(id));
    assert!(!page.focused_key().starts_with("download-"));
    page.press(Key::Delete);
    assert_eq!(download_rows(&page), [id]);
}
