// SPDX-License-Identifier: GPL-3.0-only

//! The Downloads page: every transfer, running ones first, with a filter. The sidebar panel stays
//! the quick view; this is where a long list is searched and managed.

use std::rc::Rc;

use elaris_ui::tok::{space, type_};
use elaris_ui::{El, GrowthSpec, Key, KeyEvent, Mods, Tx, col, el, row, text};
use elaris_ui_kit::{Button, ButtonVariant};

use crate::app::AppState;
use crate::app::downloads_page::Item;
use crate::ui::components::{row_keys, widgets};
use crate::ui::downloads::{Action, download_row, page_row_key};
use crate::ui::theme::{self, Theme};
use crate::ui::{DOWNLOADS_SCROLL, DOWNLOADS_SEARCH, icons};
use elaris_core::downloads::Download;

use super::PageContext;
use super::layout::PageLayout;

const SEARCH_WIDTH: f32 = 520.0;

pub(super) fn view(cx: &mut PageContext) -> PageLayout {
    let (state, theme) = (cx.state, cx.theme);
    let filter = state.downloads_route_filter().unwrap_or_default();
    let (total, active) = state.downloads_page.refresh(&state.browser, filter);
    let filtering = !filter.trim().is_empty();

    let content = if total == 0 {
        empty(state, filtering, cx)
    } else {
        list(state, theme, cx.reduced_motion)
    };
    PageLayout::new(DOWNLOADS_SCROLL, &icons::DOWNLOAD, content)
        .description(summary(state, total, active, filtering))
        .toolbar(search(state, theme))
        .shows(filter)
}

/// Every match in one list that builds only the rows near the viewport, so thousands of downloads
/// cost no more than a screenful. Headings are rows of the list, and stay pinned while their
/// section scrolls.
fn list(state: &AppState, theme: &Theme, reduced: bool) -> El {
    let rows = Rc::new(theme.clone());
    let headings = state.downloads_page.heading_rows();
    let positions = state.downloads_page.positions();
    let list = col()
        .key("downloads-rows")
        .w_full()
        .growth(GrowthSpec::default())
        // At the top of the page, a download that starts shows above the finished ones.
        .scroll_anchor()
        .role("list")
        .label("Downloads")
        .focus_group()
        .virtual_rows(
            state.downloads_page.len(),
            theme::DOWNLOAD_ROW_HEIGHT,
            |state: &AppState, index| match state.downloads_page.id(index) {
                Some(id) => page_row_key(id).into(),
                // By title: a heading's index moves with the number of active downloads.
                None => match state.downloads_page.item(index) {
                    Some(Item::Heading(title)) => format!("downloads-heading-{title}").into(),
                    _ => format!("downloads-row-missing-{index}").into(),
                },
            },
            move |state: &AppState, index| match state.downloads_page.item(index) {
                Some(Item::Heading(title)) => heading(title, &rows),
                Some(Item::Download(download)) => {
                    download_row(state, &download, &rows, reduced, None)
                        .focusable(true)
                        // Return and Delete act on the focused row, which only the keyboard shows.
                        .keyboard_focus_only()
                        .focus_ring(theme::FOCUS_WIDTH, -1.0, rows.focus)
                        .on_key(keys(&download))
                }
                None => el(),
            },
        )
        .virtual_rows_version(state.downloads_page.version())
        // A row's own label starts with its file's name.
        .virtual_row_labels(|state: &AppState, index| {
            state.downloads_page.name(index).unwrap_or_default().into()
        })
        .virtual_sticky_headers(headings)
        .virtual_row_set_pos(move |index| positions.get(index).copied().flatten());
    widgets::group(theme).child(list)
}

/// The keys of `download`'s row: Return opens it, continues it or tries it again, Delete cancels it
/// or takes it off the list, and the arrows go on to its buttons.
fn keys(download: &Download) -> impl Fn(&mut AppState, &KeyEvent, &mut Tx) -> bool + 'static {
    let id = download.id;
    let actions = Action::of(download);
    let (on_return, on_delete) = (Action::on_return(download), Action::on_delete(download));
    move |state, event, tx| {
        let mut stops = vec![page_row_key(id)];
        let action = match event.key {
            Key::Enter => on_return,
            Key::Backspace | Key::Delete => on_delete,
            _ => None,
        };
        if let Some(action) = action
            && event.mods == Mods::default()
            && tx.focused() == Some(stops[0].as_str())
        {
            if !tx.key_repeat() {
                action.run(state, id, tx);
            }
            return true;
        }
        stops.extend(actions.iter().map(|action| action.page_key(id)));
        row_keys::arrows(event, tx, &stops, DOWNLOADS_SEARCH, |below| {
            state.downloads_page.beside(id, below).map(page_row_key)
        })
    }
}

fn heading(title: &str, theme: &Theme) -> El {
    row()
        .w_full()
        .h(theme::PAGE_NAV_ROW_HEIGHT + space::S2)
        .px(theme::PAGE_GROUP_PADDING)
        .center_y()
        .fill(theme.settings_surface)
        .child(
            text(title.to_owned())
                .font(type_::LABEL)
                .color(theme.text_muted)
                .role("heading"),
        )
}

fn summary(state: &AppState, total: usize, active: usize, filtering: bool) -> String {
    let noun = |count: usize| if count == 1 { "download" } else { "downloads" };
    match (total, active, filtering) {
        (0, _, false) if state.browser.private => "Not saved in private windows.".into(),
        (0, _, false) => "Everything you download, in one place.".into(),
        (0, _, true) => "Nothing matches your filter.".into(),
        (total, 0, false) => format!("{total} {}", noun(total)),
        (total, active, false) => format!("{total} {}, {active} in progress", noun(total)),
        (total, _, true) => format!("{total} matching {}", noun(total)),
    }
}

fn empty(state: &AppState, filtering: bool, cx: &PageContext) -> El {
    let theme = cx.theme;
    if filtering {
        return widgets::message(
            &icons::SEARCH,
            "No matching downloads",
            "Try another name or site.",
            theme,
        )
        .child(
            Button::new("Clear Filter")
                .variant(ButtonVariant::Ghost)
                .on_press_tx(AppState::clear_downloads_filter)
                .build(&cx.kit),
        );
    }
    let detail = if state.browser.private {
        "Files you download in this private window appear here until it closes."
    } else {
        "Files you download appear here."
    };
    widgets::message(&icons::DOWNLOAD, "No downloads yet", detail, theme).key("downloads-empty")
}

fn search(state: &AppState, theme: &Theme) -> El {
    let field = widgets::search_editor(
        theme,
        &state.downloads_page.input,
        DOWNLOADS_SEARCH,
        "Filter downloads",
        |state| &mut state.downloads_page.input,
    )
    .on_input_change(AppState::downloads_filter_changed)
    .on_input_key(|state: &mut AppState, event, tx| {
        if event.key == Key::Escape {
            tx.focus(crate::ui::VIEWPORT, false);
            true
        } else if matches!(event.key, Key::Down | Key::Enter)
            && event.mods == Mods::default()
            && let Some(first) = state.downloads_page.first()
        {
            row_keys::focus(tx, page_row_key(first));
            true
        } else {
            false
        }
    });
    widgets::search_field(
        theme,
        field,
        DOWNLOADS_SEARCH,
        "downloads-search-clear",
        !state.downloads_page.input.text.is_empty(),
        AppState::clear_downloads_filter,
    )
    .max_w(SEARCH_WIDTH)
    .shrink()
}
