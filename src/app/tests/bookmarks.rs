// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::profiles::ProfileShared;
use crate::tab::TabSection;
use elaris_core::bookmarks::BookmarkId;
use elaris_session::internal::{InternalPage, InternalRoute};
use elaris_ui::Tx;
use std::sync::Arc;

fn bookmark_on(state: &AppState) -> Option<BookmarkId> {
    let url = state.browser.active_tab()?.url.clone();
    state.bookmarks().find_url(&url).map(|bookmark| bookmark.id)
}

#[test]
fn the_star_bookmarks_the_page_in_the_bar_once_and_opens_its_editor() {
    let mut state = AppState::new(Some("https://example.com/"));
    state.bookmark_active_tab();
    let id = bookmark_on(&state).expect("bookmarked");
    assert_eq!(state.bookmarks().bar()[0].id, id);
    let editor = state.bookmarks.editor.as_ref().unwrap();
    assert_eq!(
        (editor.id, editor.folder, editor.origin),
        (id, BookmarkId::BAR, BookmarkEditorOrigin::Address)
    );

    // Again, it edits the same bookmark rather than adding another.
    state.close_bookmark_editor();
    state.bookmark_active_tab();
    assert_eq!(state.bookmarks().bar().len(), 1);
    assert_eq!(state.bookmarks.editor.as_ref().unwrap().id, id);
}

#[test]
fn the_editor_renames_readdresses_and_moves_its_bookmark() {
    let mut state = AppState::new(Some("https://example.com/"));
    state.bookmark_active_tab();
    let id = bookmark_on(&state).unwrap();
    {
        let editor = state.bookmarks.editor.as_mut().unwrap();
        editor.title.replace_text("Example".to_owned());
        editor.url.replace_text("https://example.org/".to_owned());
        editor.folder = BookmarkId::OTHER;
    }
    state.save_bookmark_editor();
    assert!(state.bookmarks.editor.is_none());
    let bookmarks = state.bookmarks();
    let bookmark = bookmarks.get(id).unwrap();
    assert_eq!(bookmark.title, "Example");
    assert_eq!(bookmark.url(), Some("https://example.org/"));
    assert_eq!(bookmarks.parent(id), Some((BookmarkId::OTHER, 0)));
}

/// The page reads its rows' keys again only once it lists them anew, so it has to for every
/// change to what it lists, even one that leaves as many rows as there were.
#[test]
fn the_page_shows_every_change_to_what_it_lists() {
    let mut state = AppState::new(Some("elaris://bookmarks"));
    let (ids, folder) = state
        .change_bookmarks(|bookmarks| {
            let folder = bookmarks.add_folder(BookmarkId::OTHER, "Docs", 0)?;
            let mut ids = Vec::new();
            for n in 0..60 {
                let url = format!("https://example.com/{n}");
                ids.push(bookmarks.add_link(BookmarkId::BAR, &format!("Link {n}"), &url, 0)?);
                bookmarks.add_link(folder, &format!("Doc {n}"), &url, 0)?;
            }
            Ok((ids, folder))
        })
        .unwrap();
    let (mut other, _) = window_sharing(Some(&state));
    let mut window = elaris_ui::Runtime::new(
        state,
        crate::ui::view,
        (1000.0, 700.0),
        elaris_ui::Env::default(),
    );
    let check = |window: &mut elaris_ui::Runtime<AppState>, change: &str| {
        for _ in 0..3 {
            window.frame(0.5);
        }
        let rows: Vec<_> = window
            .elements()
            .into_iter()
            .filter(|element| !element.exiting)
            .filter_map(|element| Some((element.key?, element.label?)))
            .filter(|(key, _)| key.starts_with("bookmarks-row-"))
            .collect();
        assert!(rows.len() > 10, "{change}: {} rows", rows.len());
        let bookmarks = window.state.bookmarks();
        let page = &window.state.bookmarks.page;
        let listed: Vec<_> = match page.search.text.as_str() {
            "" => bookmarks
                .get(page.folder)
                .unwrap()
                .children()
                .iter()
                .collect(),
            query => bookmarks.search(query),
        };
        let expected: Vec<_> = listed
            .iter()
            .take(rows.len())
            .map(|link| {
                (
                    format!("bookmarks-row-{}", link.id.get()),
                    link.label().to_owned(),
                )
            })
            .collect();
        assert_eq!(rows, expected, "{change}");
    };
    check(&mut window, "opened");
    window.update(|state, _| state.move_bookmark(ids[5], BookmarkId::BAR, 2));
    check(&mut window, "moved");
    window.update(|state, _| {
        state.change_bookmarks(|bookmarks| bookmarks.edit(ids[1], "Renamed", None));
    });
    check(&mut window, "renamed");
    window.update(|state, _| {
        state.change_bookmarks(|bookmarks| {
            bookmarks.remove(ids[0])?;
            bookmarks.add_link(BookmarkId::BAR, "New", "https://example.com/new", 0)
        });
    });
    check(&mut window, "one removed and one added");
    other.move_bookmark(ids[7], BookmarkId::BAR, 0);
    window.update(|state, _| assert!(state.poll_bookmarks()));
    check(&mut window, "moved in another window");
    for query in ["example.com/1", "example.com/2"] {
        window.update(|state, _| state.bookmarks.page.search.replace_text(query));
        check(&mut window, query);
    }
    for folder in [folder, BookmarkId::BAR] {
        window.update(|state, _| {
            state.bookmarks.page.folder = folder;
            state.bookmarks.page.search = Default::default();
        });
        check(&mut window, "another folder");
    }
}

/// A search finds links in every folder, so each row names the folders its link is in.
#[test]
fn a_found_bookmark_names_the_folders_it_is_in() {
    let mut state = AppState::new(Some("elaris://bookmarks"));
    let news = state
        .change_bookmarks(|bookmarks| {
            let bar = BookmarkId::BAR;
            let news = bookmarks.add_folder(BookmarkId::OTHER, "News", 0)?;
            let local = bookmarks.add_folder(news, "Local", 0)?;
            let empty = bookmarks.add_folder(news, "Empty", 0)?;
            for (at, folder) in [bar, news, local, news, BookmarkId::OTHER, local, bar]
                .into_iter()
                .enumerate()
            {
                let url = format!("https://example.com/{at}");
                bookmarks.add_link(folder, &format!("Link {at}"), &url, 0)?;
            }
            // Links come before and after a folder that has its own.
            bookmarks.move_to(local, news, 1)?;
            bookmarks.move_to(empty, news, 0)?;
            Ok(news)
        })
        .unwrap();
    let mut window = elaris_ui::Runtime::new(
        state,
        crate::ui::view,
        (1000.0, 700.0),
        elaris_ui::Env::default(),
    );
    let check = |window: &mut elaris_ui::Runtime<AppState>, query: &str, links: usize| {
        window.update(|state, _| state.bookmarks.page.search.replace_text(query));
        for _ in 0..3 {
            window.frame(0.5);
        }
        let shown: Vec<String> = window
            .elements()
            .into_iter()
            .filter(|element| !element.exiting)
            .filter_map(|element| element.text)
            .filter(|text| text.contains(" · https://"))
            .collect();
        let bookmarks = window.state.bookmarks();
        let expected: Vec<String> = bookmarks
            .search(query)
            .iter()
            .filter_map(|item| {
                let folders = bookmarks.path(item.id);
                let folders: Vec<_> = folders.iter().map(|folder| folder.label()).collect();
                Some(format!("{} · {}", folders.join(" › "), item.url()?))
            })
            .collect();
        assert_eq!(shown, expected, "{query}");
        assert_eq!(shown.len(), links, "{query}");
    };
    check(&mut window, "link", 7);
    // This finds a folder too, among the links.
    check(&mut window, "l", 7);
    check(&mut window, "link 5", 1);
    window.update(|state, _| {
        state.change_bookmarks(|bookmarks| bookmarks.edit(news, "Papers", None));
    });
    check(&mut window, "link 5", 1);
    check(&mut window, "example", 7);
}

#[test]
fn removing_a_bookmark_closes_its_editor() {
    let mut state = AppState::new(Some("https://example.com/"));
    state.bookmark_active_tab();
    let id = bookmark_on(&state).unwrap();
    state.remove_bookmark(id);
    assert!(state.bookmarks.editor.is_none());
    assert!(state.bookmarks().bar().is_empty());
}

#[test]
fn a_tab_is_bookmarked_from_its_menu_without_the_editor() {
    let mut state = AppState::new(Some("https://example.com/"));
    let other = state.browser.open_tab("https://example.org/").unwrap();
    state.bookmark_tab(other, false);
    assert!(state.bookmarks.editor.is_none());
    assert!(state.bookmarks().find_url("https://example.org/").is_some());
    // Internal pages have nothing to bookmark.
    state
        .browser
        .navigate_internal(other, InternalRoute::Page(InternalPage::History))
        .unwrap();
    state.bookmark_tab(other, false);
    assert_eq!(state.bookmarks().bar().len(), 1);
}

#[test]
fn bookmarks_open_in_place_or_in_a_new_tab_and_join_the_favourites() {
    let mut state = AppState::new(Some("https://example.com/"));
    let id = {
        let mut bookmarks = state.bookmarks();
        bookmarks
            .add_link(BookmarkId::BAR, "Docs", "https://docs.rs/", 0)
            .unwrap()
    };
    let mut tx = Tx::default();
    state.open_bookmark(id, false, &mut tx);
    assert_eq!(state.browser.tabs().len(), 1);
    assert_eq!(state.browser.active_tab().unwrap().url, "https://docs.rs/");

    state.open_bookmark(id, true, &mut tx);
    assert_eq!(state.browser.tabs().len(), 2);

    state.add_bookmark_to_favourites(id);
    let favourites: Vec<_> = state
        .browser
        .section_tabs(TabSection::Favourite)
        .map(|tab| tab.url.clone())
        .collect();
    assert_eq!(favourites, ["https://docs.rs/"]);
}

#[test]
fn a_new_folder_opens_its_editor_to_be_named() {
    let mut state = AppState::new(Some("https://example.com/"));
    state.add_bookmark_folder(BookmarkId::OTHER, &mut Tx::default());
    let editor = state.bookmarks.editor.as_ref().unwrap();
    assert_eq!(editor.origin, BookmarkEditorOrigin::Page);
    assert_eq!(editor.folder, BookmarkId::OTHER);
    assert!(state.bookmarks().get(editor.id).unwrap().is_folder());
}

#[test]
fn a_change_in_one_window_is_seen_by_the_others() {
    let profile = ProfileShared::detached();
    let mut state = AppState::new_in(&profile, Some("https://example.com/"));
    let mut other = AppState::new_in(&profile, Some("https://example.org/"));
    other.poll_bookmarks();
    state.bookmark_active_tab();
    assert!(other.poll_bookmarks());
}

#[test]
fn a_change_in_one_profile_is_not_seen_by_another() {
    let mut state = AppState::new_in(&ProfileShared::detached(), Some("https://example.com/"));
    let mut other = AppState::new_in(&ProfileShared::detached(), Some("https://example.org/"));
    other.poll_bookmarks();
    let before = other
        .bookmarks()
        .get(BookmarkId::BAR)
        .unwrap()
        .children()
        .len();
    state.bookmark_active_tab();
    assert!(!other.poll_bookmarks());
    assert_eq!(
        other
            .bookmarks()
            .get(BookmarkId::BAR)
            .unwrap()
            .children()
            .len(),
        before
    );
}

#[test]
fn every_web_page_is_saved_to_a_new_folder_named_on_the_bookmarks_page() {
    let mut state = AppState::new(Some("https://example.com/"));
    state.browser.open_tab("https://example.org/").unwrap();
    state.browser.open_tab("elaris://history").unwrap();
    state.bookmark_all_tabs(&mut Tx::default());
    let editor = state.bookmarks.editor.as_ref().expect("naming the folder");
    assert_eq!(editor.origin, BookmarkEditorOrigin::Page);
    let bookmarks = state.bookmarks();
    let folder = bookmarks.get(editor.id).unwrap();
    assert_eq!(folder.title, "Saved Tabs");
    let urls: Vec<_> = folder
        .children()
        .iter()
        .filter_map(|link| link.url())
        .collect();
    assert_eq!(urls, ["https://example.com/", "https://example.org/"]);
    assert_eq!(bookmarks.parent(folder.id).unwrap().0, BookmarkId::OTHER);
    drop(bookmarks);
    assert_eq!(
        state.browser.active_tab().unwrap().internal,
        Some(InternalRoute::Page(InternalPage::Bookmarks))
    );
}

#[test]
#[ignore = "UI-only timing probe, run with --nocapture"]
fn bookmark_details_timings() {
    let mut state = AppState::new(Some("elaris://bookmarks"));
    let (engine, _fake) = crate::engine::Engine::fake();
    state.browser.connect(engine);
    state
        .change_bookmarks(|bookmarks| {
            for i in 0..5_000 {
                bookmarks.add_link(
                    BookmarkId::BAR,
                    "Reading list",
                    &format!("https://example.com/{i}"),
                    0,
                )?;
            }
            Ok(())
        })
        .unwrap();
    state.bookmarks.page.search.text = "reading example".into();
    let mut tx = Tx::default();
    let polled = crate::browser::Polled::default();
    state.poll_bookmark_details(&polled, &mut tx);
    assert!(state.browser.fetching());
    let mut samples = Vec::new();
    for _ in 0..101 {
        let start = std::time::Instant::now();
        std::hint::black_box(state.poll_bookmark_details(&polled, &mut tx));
        samples.push(start.elapsed());
    }
    samples.sort_unstable();
    eprintln!(
        "busy bookmark fetches median {:?} p95 {:?}",
        samples[50], samples[95]
    );
}

#[test]
fn fetched_pages_and_open_tabs_fill_in_what_bookmarks_lack() {
    let mut state = AppState::new(Some("https://example.com/"));
    let (engine, fake) = crate::engine::Engine::fake();
    state.browser.connect(engine);
    state.bookmarks.sidebar_menu = true;
    let id = {
        let mut bookmarks = state.bookmarks();
        bookmarks
            .add_link(BookmarkId::BAR, "", "https://docs.rs/", 0)
            .unwrap()
    };
    // On show in the bar and lacking a title, its page is fetched, once.
    let mut tx = Tx::default();
    state.poll_bookmark_details(&crate::browser::Polled::default(), &mut tx);
    let loads = |fake: &crate::engine::FakeEngine| {
        fake.commands
            .try_iter()
            .filter(|command| {
                matches!(command, crate::engine::Command::View(_, crate::engine::ViewCommand::Load(url)) if url == "https://docs.rs/")
            })
            .count()
    };
    assert_eq!(loads(&fake), 1);
    state.poll_bookmark_details(&crate::browser::Polled::default(), &mut tx);
    assert_eq!(loads(&fake), 0);

    let polled = crate::browser::Polled {
        fetched: vec![crate::browser::Fetched {
            url: "https://docs.rs/".into(),
            title: Some("Docs.rs".into()),
            favicon: None,
        }],
        ..Default::default()
    };
    assert!(state.poll_bookmark_details(&polled, &mut tx));
    assert_eq!(state.bookmarks().get(id).unwrap().title, "Docs.rs");

    // An open tab at the page gives it its icon.
    let tab = state.browser.active_tab().unwrap().id();
    state.browser.navigate(tab, "https://docs.rs/").unwrap();
    state.browser.restore_favicon(tab, 1, 1, vec![9, 9, 9, 9]);
    let changed = crate::browser::Polled {
        changed: true,
        ..Default::default()
    };
    state.poll_bookmark_details(&changed, &mut tx);
    assert!(state.bookmarks().get(id).unwrap().favicon.is_some());
}

#[test]
fn a_bookmark_readdressed_to_a_page_fetched_before_fetches_it_again() {
    let mut state = AppState::new(Some("https://example.com/"));
    let (engine, fake) = crate::engine::Engine::fake();
    state.browser.connect(engine);
    state.bookmarks.sidebar_menu = true;
    let id = state
        .bookmarks()
        .add_link(BookmarkId::BAR, "", "https://docs.rs/", 0)
        .unwrap();
    let mut tx = Tx::default();
    for url in ["https://docs.rs/", "https://crates.io/", "https://docs.rs/"] {
        if state.bookmarks().get(id).unwrap().url() != Some(url) {
            state.edit_bookmark(id, BookmarkEditorOrigin::Page);
            let editor = state.bookmarks.editor.as_mut().unwrap();
            editor.url.replace_text(url.to_owned());
            state.save_bookmark_editor();
        }
        state.poll_bookmark_details(&crate::browser::Polled::default(), &mut tx);
        let fetches: Vec<_> =
            fake.commands
                .try_iter()
                .filter_map(|command| match command {
                    crate::engine::Command::View(
                        fetch,
                        crate::engine::ViewCommand::Load(loaded),
                    ) if loaded == url => Some(fetch),
                    _ => None,
                })
                .collect();
        assert_eq!(fetches.len(), 1, "{url} is fetched");
        for update in [
            crate::engine::TabUpdate::Title("Page".into()),
            crate::engine::TabUpdate::Favicon(Some(elaris::engine_api::Favicon {
                width: 1,
                height: 1,
                rgba: vec![1, 2, 3, 4],
            })),
        ] {
            fake.updates
                .send(crate::engine::Update::Tab(fetches[0], update))
                .unwrap();
        }
        let polled = state.browser.poll();
        state.poll_bookmark_details(&polled, &mut tx);
        assert!(!state.bookmarks().get(id).unwrap().missing_details());
    }
}

#[test]
fn a_bookmark_readdressed_in_another_window_fetches_its_page_again() {
    let mut shown = AppState::new(Some("https://example.com/"));
    let (engine, fake) = crate::engine::Engine::fake();
    shown.browser.connect(engine);
    shown.bookmarks.sidebar_menu = true;
    let mut editing = AppState::new(Some("https://example.com/"));
    editing.bookmarks =
        crate::app::bookmarks::BookmarksState::with_list(shown.bookmarks.shared_list());
    let id = shown
        .bookmarks()
        .add_link(BookmarkId::BAR, "", "https://docs.rs/", 0)
        .unwrap();
    let mut tx = Tx::default();
    let loads = |fake: &crate::engine::FakeEngine| -> Vec<TabId> {
        fake.commands
            .try_iter()
            .filter_map(|command| match command {
                crate::engine::Command::View(fetch, crate::engine::ViewCommand::Load(url))
                    if url == "https://docs.rs/" =>
                {
                    Some(fetch)
                }
                _ => None,
            })
            .collect()
    };
    shown.poll_bookmark_details(&crate::browser::Polled::default(), &mut tx);
    let fetch = loads(&fake);
    assert_eq!(fetch.len(), 1);
    for update in [
        crate::engine::TabUpdate::Title("Docs".into()),
        crate::engine::TabUpdate::Favicon(Some(elaris::engine_api::Favicon {
            width: 1,
            height: 1,
            rgba: vec![1, 2, 3, 4],
        })),
    ] {
        fake.updates
            .send(crate::engine::Update::Tab(fetch[0], update))
            .unwrap();
    }
    let polled = shown.browser.poll();
    shown.poll_bookmark_details(&polled, &mut tx);
    assert!(!shown.bookmarks().get(id).unwrap().missing_details());

    // The other window moves it away and back, which clears what the first fetch found.
    for url in ["https://crates.io/", "https://docs.rs/"] {
        editing.edit_bookmark(id, BookmarkEditorOrigin::Page);
        let editor = editing.bookmarks.editor.as_mut().unwrap();
        editor.url.replace_text(url.to_owned());
        editing.save_bookmark_editor();
    }
    shown.poll_bookmarks();
    shown.poll_bookmark_details(&crate::browser::Polled::default(), &mut tx);
    assert_eq!(loads(&fake).len(), 1);
}

fn docs_loads(fake: &crate::engine::FakeEngine) -> usize {
    fake.commands
        .try_iter()
        .filter(|command| {
            matches!(
                command,
                crate::engine::Command::View(_, crate::engine::ViewCommand::Load(url))
                    if url == "https://docs.rs/"
            )
        })
        .count()
}

fn window_sharing(list: Option<&AppState>) -> (AppState, crate::engine::FakeEngine) {
    let mut state = AppState::new(Some("https://example.com/"));
    if let Some(other) = list {
        state.bookmarks =
            crate::app::bookmarks::BookmarksState::with_list(other.bookmarks.shared_list());
    }
    let (engine, fake) = crate::engine::Engine::fake();
    state.browser.connect(engine);
    state.bookmarks.sidebar_menu = true;
    (state, fake)
}

#[test]
fn a_window_closed_mid_fetch_wakes_another_window_to_fetch_the_page() {
    let (mut closing, closing_fake) = window_sharing(None);
    let (mut other, other_fake) = window_sharing(Some(&closing));
    let woken = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = Arc::clone(&woken);
    crate::engine::register_window_waker(
        other.window_id,
        Arc::new(move || flag.store(true, std::sync::atomic::Ordering::SeqCst)),
    );
    closing
        .bookmarks()
        .add_link(BookmarkId::BAR, "", "https://docs.rs/", 0)
        .unwrap();
    let mut tx = Tx::default();
    closing.poll_bookmark_details(&crate::browser::Polled::default(), &mut tx);
    assert_eq!(docs_loads(&closing_fake), 1);
    other.poll_bookmark_details(&crate::browser::Polled::default(), &mut tx);
    assert_eq!(docs_loads(&other_fake), 0);
    woken.store(false, std::sync::atomic::Ordering::SeqCst);

    closing.release_bookmark_fetches();
    closing.browser.close_window_views();
    crate::engine::unregister_window_waker(other.window_id);
    assert!(woken.load(std::sync::atomic::Ordering::SeqCst));
    other.poll_bookmark_details(&crate::browser::Polled::default(), &mut tx);
    assert_eq!(docs_loads(&other_fake), 1);
}

#[test]
fn a_window_closed_mid_fetch_keeps_a_newer_claim_from_another_window() {
    let (mut closing, closing_fake) = window_sharing(None);
    let (mut newer, newer_fake) = window_sharing(Some(&closing));
    let (mut third, third_fake) = window_sharing(Some(&closing));
    let id = closing
        .bookmarks()
        .add_link(BookmarkId::BAR, "", "https://docs.rs/", 0)
        .unwrap();
    let mut tx = Tx::default();
    closing.poll_bookmark_details(&crate::browser::Polled::default(), &mut tx);
    assert_eq!(docs_loads(&closing_fake), 1);
    // Moving the bookmark away and back clears the claim, so the newer window fetches too.
    for url in ["https://crates.io/", "https://docs.rs/"] {
        newer.edit_bookmark(id, BookmarkEditorOrigin::Page);
        let editor = newer.bookmarks.editor.as_mut().unwrap();
        editor.url.replace_text(url.to_owned());
        newer.save_bookmark_editor();
    }
    newer.poll_bookmark_details(&crate::browser::Polled::default(), &mut tx);
    assert_eq!(docs_loads(&newer_fake), 1);

    closing.release_bookmark_fetches();
    closing.browser.close_window_views();
    third.poll_bookmark_details(&crate::browser::Polled::default(), &mut tx);
    assert_eq!(docs_loads(&third_fake), 0);
}

#[test]
fn private_windows_do_not_enrich_shared_bookmarks() {
    let mut state = AppState::new(Some("https://example.com/"));
    state.browser.private = true;
    let id = state
        .bookmarks()
        .add_link(BookmarkId::BAR, "", "https://example.com/", 0)
        .unwrap();
    let tab = state.browser.active_tab().unwrap().id();
    state.browser.restore_favicon(tab, 1, 1, vec![9; 4]);
    let polled = crate::browser::Polled {
        changed: true,
        ..Default::default()
    };

    assert!(!state.poll_bookmark_details(&polled, &mut Tx::default()));
    assert!(state.bookmarks().get(id).unwrap().favicon.is_none());
}

#[test]
fn the_tab_menu_removes_a_bookmark_it_made() {
    let mut state = AppState::new(Some("https://example.com/"));
    let tab = state.browser.active_tab().unwrap().id();
    state.bookmark_tab(tab, false);
    let id = bookmark_on(&state).unwrap();
    state.remove_bookmark(id);
    assert!(bookmark_on(&state).is_none());
}

#[test]
fn reload_bookmarks_replaces_the_shared_list_and_invalidates_open_editors() {
    use crate::storage::{Paths, Storage};
    use elaris_core::paths::Platform;
    use std::sync::Arc;

    let data = tempfile::tempdir().unwrap();
    let paths = Paths::resolve_with(
        Platform::MacOs,
        Some(data.path()),
        None,
        None,
        None,
        None,
        false,
    )
    .unwrap();
    let mut state = AppState::new(Some("https://example.com/"));
    let mut other = AppState::new(Some("elaris://bookmarks"));
    state.storage = Some(Arc::new(Storage::open(paths.clone()).unwrap()));
    other.bookmarks =
        crate::app::bookmarks::BookmarksState::with_list(state.bookmarks.shared_list());
    state.bookmark_active_tab();
    let id = bookmark_on(&state).unwrap();
    other.edit_bookmark(id, BookmarkEditorOrigin::Page);

    std::fs::write(&paths.bookmarks_file, "[[bar]]\ntitle = [").unwrap();
    state.reload_bookmark_file(&mut Tx::default());
    assert!(state.bookmarks.error.is_some());
    assert_eq!(bookmark_on(&state), Some(id));

    let tab = state.browser.open_tab("https://unsaved.example/").unwrap();
    state.bookmark_tab(tab, false);
    assert_eq!(state.bookmarks().bar().len(), 1);

    std::fs::write(
        &paths.bookmarks_file,
        "[[bar]]\ntitle = 'From my editor'\nurl = 'https://example.org/'\n",
    )
    .unwrap();
    state.reload_bookmark_file(&mut Tx::default());

    assert!(other.poll_bookmarks());
    assert!(other.bookmarks.editor.is_none());
    assert!(other.bookmarks().get(id).is_none());
    assert_eq!(other.bookmarks().bar()[0].label(), "From my editor");
}

#[test]
fn open_tab_details_fill_all_duplicate_bookmarks_without_overwriting_names() {
    let mut state = AppState::new(Some("https://example.com/"));
    let tab = state.browser.active_tab().unwrap().id();
    state.browser.restore_favicon(tab, 1, 1, vec![9; 4]);
    state.browser.tab_mut(tab).unwrap().title = "From tab".into();
    let (first, second, unrelated) = {
        let mut bookmarks = state.bookmarks();
        (
            bookmarks
                .add_link(BookmarkId::BAR, "", "https://example.com/", 0)
                .unwrap(),
            bookmarks
                .add_link(BookmarkId::OTHER, "Custom", "https://example.com/", 0)
                .unwrap(),
            bookmarks
                .add_link(BookmarkId::OTHER, "", "https://unrelated.example/", 0)
                .unwrap(),
        )
    };
    assert!(state.poll_bookmark_details(
        &crate::browser::Polled {
            changed: true,
            ..Default::default()
        },
        &mut Tx::default()
    ));
    let bookmarks = state.bookmarks();
    assert_eq!(bookmarks.get(first).unwrap().title, "From tab");
    assert_eq!(bookmarks.get(second).unwrap().title, "Custom");
    assert!(bookmarks.get(first).unwrap().favicon.is_some());
    assert!(bookmarks.get(second).unwrap().favicon.is_some());
    assert!(bookmarks.get(unrelated).unwrap().favicon.is_none());
}

/// The bookmarks page with its third bookmark focused and scrolled away, and that row's key.
fn focused_bookmark_scrolled_away() -> (elaris_ui::Runtime<AppState>, String) {
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("elaris://bookmarks"));
    state
        .change_bookmarks(|bookmarks| {
            for index in 0..500 {
                let url = format!("https://example.com/{index}");
                bookmarks.add_link(BookmarkId::BAR, &format!("Link {index}"), &url, index)?;
            }
            Ok(())
        })
        .unwrap();
    let mut runtime = Runtime::new(
        state,
        crate::ui::view,
        (1280.0, 860.0),
        Env::new(false, 1.0),
    );
    runtime.frame(0.0);
    let row = runtime
        .elements()
        .into_iter()
        .filter_map(|element| element.key)
        .filter(|key| key.starts_with("bookmarks-row-"))
        .nth(2)
        .expect("a bookmark row");
    runtime.update(|_, tx| tx.focus(row.clone(), true));
    runtime.frame(0.0);
    for _ in 0..80 {
        runtime.wheel(800.0, 600.0, -60.0);
        runtime.frame(1.0 / 60.0);
    }
    assert!(
        runtime.find(&row).is_none(),
        "the focused row scrolled away"
    );
    (runtime, row)
}

/// Presses Return, and returns the address the active tab is on then.
fn url_after_return(runtime: &mut elaris_ui::Runtime<AppState>) -> String {
    runtime.key(elaris_ui::KeyEvent {
        key: elaris_ui::Key::Enter,
        mods: Default::default(),
    });
    runtime.frame(0.0);
    runtime.state.browser.active_tab().unwrap().url.clone()
}

#[test]
fn return_opens_the_focused_bookmark_after_the_list_scrolls_away() {
    let (mut runtime, _) = focused_bookmark_scrolled_away();
    assert_eq!(url_after_return(&mut runtime), "https://example.com/2");
}

#[test]
fn return_shows_the_next_bookmark_when_the_focused_one_was_deleted_elsewhere() {
    let (mut runtime, row) = focused_bookmark_scrolled_away();
    let id = runtime.state.bookmarks().bar()[2].id;
    assert_eq!(row, format!("bookmarks-row-{}", id.get()));
    runtime.update(move |state, _| state.remove_bookmark(id));
    runtime.frame(0.0);
    assert_eq!(url_after_return(&mut runtime), "elaris://bookmarks");
    assert_eq!(url_after_return(&mut runtime), "https://example.com/3");
}

/// The pages the engine was asked to load since the last look, with their views.
fn page_loads(fake: &crate::engine::FakeEngine) -> Vec<(TabId, String)> {
    fake.commands
        .try_iter()
        .filter_map(|command| match command {
            crate::engine::Command::View(id, crate::engine::ViewCommand::Load(url)) => {
                Some((id, url))
            }
            _ => None,
        })
        .collect()
}

fn draw(runtime: &mut elaris_ui::Runtime<AppState>) {
    for _ in 0..40 {
        runtime.frame(0.016);
    }
}

fn scroll_bookmarks(runtime: &mut elaris_ui::Runtime<AppState>, y: f32) {
    runtime.update(|_, tx| tx.scroll_to_instant(crate::ui::BOOKMARKS_SCROLL, 0.0, y));
    draw(runtime);
}

/// The bookmarks page with `count` links without a title or icon in the bar, and as many in
/// Other Bookmarks, once its rows have settled.
fn bookmarks_page_with_links(
    count: usize,
) -> (elaris_ui::Runtime<AppState>, crate::engine::FakeEngine) {
    let mut state = AppState::new(Some("elaris://bookmarks"));
    let (engine, fake) = crate::engine::Engine::fake();
    state.browser.connect(engine);
    {
        let mut bookmarks = state.bookmarks();
        for (folder, host) in [(BookmarkId::BAR, "bar"), (BookmarkId::OTHER, "other")] {
            for index in 0..count {
                let url = format!("https://{host}.example/{index}");
                bookmarks.add_link(folder, "", &url, 0).unwrap();
            }
        }
    }
    let mut runtime = elaris_ui::Runtime::new(
        state,
        crate::ui::view,
        (900.0, 600.0),
        elaris_ui::Env::default(),
    );
    draw(&mut runtime);
    (runtime, fake)
}

/// The addresses of the rows the bookmarks page has on screen.
fn addresses_in_view(state: &AppState) -> Vec<String> {
    let rows = state.bookmarks.page.rows_in_view();
    rows.iter()
        .filter_map(|row| row.url().map(str::to_owned))
        .collect()
}

/// Polls until no more pages load, answering each with a title and icon, and returns their
/// addresses in the order they loaded. No frame is drawn in between.
fn fetch_all(state: &mut AppState, fake: &crate::engine::FakeEngine) -> Vec<String> {
    let mut fetched = Vec::new();
    let mut polled = crate::browser::Polled::default();
    loop {
        state.poll_bookmark_details(&polled, &mut Tx::default());
        let loads = page_loads(fake);
        if loads.is_empty() {
            return fetched;
        }
        assert!(loads.len() <= 2, "{loads:?}");
        for (id, url) in loads {
            for update in [
                crate::engine::TabUpdate::Title("Page".into()),
                crate::engine::TabUpdate::Favicon(Some(elaris::engine_api::Favicon {
                    width: 1,
                    height: 1,
                    rgba: vec![1, 2, 3, 4],
                })),
            ] {
                fake.updates
                    .send(crate::engine::Update::Tab(id, update))
                    .unwrap();
            }
            fetched.push(url);
        }
        polled = state.browser.poll();
    }
}

#[test]
fn scrolling_a_long_folder_fetches_only_the_rows_left_on_screen() {
    let (mut runtime, fake) = bookmarks_page_with_links(1_000);
    for step in 1..=10_u16 {
        scroll_bookmarks(&mut runtime, f32::from(step) * 1_000.0);
    }
    scroll_bookmarks(&mut runtime, 1.0e6);
    let in_view = addresses_in_view(&runtime.state);
    assert!(in_view.contains(&"https://bar.example/999".to_owned()));
    assert!(in_view.len() < 30, "{in_view:?}");
    assert_eq!(fetch_all(&mut runtime.state, &fake), in_view);
}

#[test]
fn scrolling_or_opening_a_folder_asks_for_a_poll() {
    use std::sync::atomic::{AtomicBool, Ordering};

    let (mut runtime, fake) = bookmarks_page_with_links(100);
    let woken = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&woken);
    runtime.state.window_waker = Some(Arc::new(move || flag.store(true, Ordering::SeqCst)));

    scroll_bookmarks(&mut runtime, 1.0e6);
    assert!(woken.load(Ordering::SeqCst), "after scrolling");
    scroll_bookmarks(&mut runtime, 0.0);

    // As long as the bar and also at its top, so the same range of rows is in view.
    woken.store(false, Ordering::SeqCst);
    runtime.update(|state, _| state.bookmarks.page.folder = BookmarkId::OTHER);
    draw(&mut runtime);
    assert!(woken.load(Ordering::SeqCst), "after opening a folder");
    let in_view = addresses_in_view(&runtime.state);
    assert_eq!(in_view[0], "https://other.example/0");
    assert_eq!(fetch_all(&mut runtime.state, &fake), in_view);
}

#[test]
fn a_poll_before_the_opened_folder_is_drawn_fetches_none_of_its_rows() {
    let (mut runtime, fake) = bookmarks_page_with_links(100);
    scroll_bookmarks(&mut runtime, 1.0e6);
    runtime.update(|state, tx| {
        state.bookmarks.page.folder = BookmarkId::OTHER;
        tx.scroll_to_instant(crate::ui::BOOKMARKS_SCROLL, 0.0, 0.0);
        // The poll that follows a press runs before the view does.
        state.poll_bookmark_details(&crate::browser::Polled::default(), tx);
    });
    assert!(page_loads(&fake).is_empty());
    draw(&mut runtime);
    let fetched = fetch_all(&mut runtime.state, &fake);
    assert_eq!(fetched, addresses_in_view(&runtime.state));
    assert_eq!(fetched[0], "https://other.example/0");
}

#[test]
fn leaving_a_folder_and_returning_within_a_frame_still_fetches_its_rows() {
    let (mut runtime, fake) = bookmarks_page_with_links(100);
    let in_view = addresses_in_view(&runtime.state);
    assert_eq!(in_view[0], "https://bar.example/0");
    // The list draws the same rows as before, so it does not report them again.
    runtime.update(|state, tx| {
        for folder in [BookmarkId::OTHER, BookmarkId::BAR] {
            state.bookmarks.page.folder = folder;
            state.poll_bookmark_details(&crate::browser::Polled::default(), tx);
        }
    });
    draw(&mut runtime);
    assert_eq!(fetch_all(&mut runtime.state, &fake), in_view);
}

#[test]
fn a_hidden_window_fetches_nothing_until_it_shows() {
    let (mut runtime, fake) = bookmarks_page_with_links(3);
    let poll = |state: &mut AppState, tx: &mut Tx| {
        state.poll_bookmark_details(&crate::browser::Polled::default(), tx);
    };
    runtime.set_live_visible(false);
    runtime.update(poll);
    assert!(page_loads(&fake).is_empty());
    runtime.set_live_visible(true);
    runtime.update(poll);
    assert_eq!(page_loads(&fake).len(), 2);
}
