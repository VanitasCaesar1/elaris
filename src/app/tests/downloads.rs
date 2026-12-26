// SPDX-License-Identifier: GPL-3.0-only

//! What the window shows for a download that is over before it can be seen running.

use super::*;
use crate::engine::FakeEngine;
use elaris_core::context::ContextKey;
use elaris_core::downloads::{DownloadId, Status, Update};
use elaris_ui::Runtime;

const FILE: &str = "book.pdf";

/// A window of this layout whose engine reported a whole download, ending in `end`, in one poll.
fn after_download(end: Status, layout: impl FnOnce(&mut AppState)) -> Runtime<AppState> {
    let (mut window, fake) = page_undo::window();
    window.poll = Some(crate::app::poll);
    layout(&mut window.state);
    settle(&mut window);
    report(&fake, &[Status::Downloading, end]);
    settle(&mut window);
    window
}

fn report(fake: &FakeEngine, steps: &[Status]) {
    let id = DownloadId::next().unwrap();
    for &status in steps {
        let update = Update {
            filename: FILE.into(),
            source_url: "blob:https://example.com/1".into(),
            destination: Some(FILE.into()),
            status,
            bytes_downloaded: 1,
            total_bytes: Some(1),
            error: None,
            private: false,
            can_resume: false,
            retrying: false,
            announced: status == Status::Downloading,
            native_id: 1,
        };
        let key = ContextKey::DEFAULT;
        let update = crate::engine::Update::Download(id, update, key);
        fake.updates.send(update).unwrap();
    }
}

fn shelf(window: &Runtime<AppState>) -> bool {
    let elements = window.elements();
    let mut keys = elements.iter().filter_map(|element| element.key.as_deref());
    keys.any(|key| key == "downloads-strip")
}

fn toasts(window: &Runtime<AppState>) -> Vec<(&str, Option<&str>)> {
    let shown = window.state.toasts.shown.iter();
    shown
        .map(|shown| (shown.toast.message.as_str(), shown.toast.detail.as_deref()))
        .collect()
}

#[test]
fn a_download_over_at_once_shows_in_the_sidebar_for_a_while() {
    for end in [Status::Completed, Status::Failed] {
        let mut window = after_download(end, |state| assert!(!state.sidebar.collapsed));
        assert!(shelf(&window), "{end:?}");
        assert!(toasts(&window).is_empty(), "{end:?}: the shelf says it");

        window.frame(crate::ui::theme::DOWNLOAD_SHELF_LINGER + 1.0);
        settle(&mut window);
        assert!(!shelf(&window), "{end:?}: the shelf leaves by itself");
    }
}

#[test]
fn a_download_over_at_once_is_a_toast_where_no_shelf_shows() {
    let layouts: [fn(&mut AppState); 2] = [
        |state| state.sidebar.collapsed = true,
        |state| state.set_tab_layout(TabLayout::Horizontal),
    ];
    for layout in layouts {
        for (end, message) in [
            (Status::Completed, "Downloaded"),
            (Status::Failed, "Download failed"),
        ] {
            let window = after_download(end, layout);
            assert_eq!(toasts(&window), [(message, Some(FILE))]);
        }
    }
}

#[test]
fn a_running_download_is_left_to_the_count_on_the_horizontal_toolbar() {
    let horizontal = |state: &mut AppState| state.set_tab_layout(TabLayout::Horizontal);
    let window = after_download(Status::Downloading, horizontal);
    assert!(toasts(&window).is_empty());
    assert!(window.state.browser.has_unfinished_downloads());
}
