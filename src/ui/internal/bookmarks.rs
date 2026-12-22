// SPDX-License-Identifier: GPL-3.0-only

//! The bookmarks page: the folder tree, search results and editing actions.

mod drag;
mod selection;

use elaris_ui::tok::{space, type_};
use std::rc::Rc;

use elaris_ui::{El, GrowthSpec, Key, Mods, Tx, col, el, icon, row, text};
use elaris_ui_kit::{Button, ButtonVariant, Checkbox, Dialog, Kit};

use crate::app::{AppState, BookmarkEditorOrigin};
use crate::shortcuts::Shortcut;
use crate::ui::components::menu::{Menu, MenuItem};
use crate::ui::components::{controls, row_keys};
use crate::ui::icons;
use crate::ui::theme::{self, Theme};
use crate::ui::{BOOKMARKS_SCROLL, BOOKMARKS_SEARCH};
use elaris_core::bookmarks::{Bookmark, BookmarkId, Bookmarks};

use super::layout::PageLayout;
use super::widgets;
use super::{PageAction, PageContext};

const SEARCH_WIDTH: f32 = 420.0;

pub(super) const ACTIONS: &[PageAction] = &[
    PageAction {
        label: "Edit bookmarks.toml",
        enabled: AppState::can_edit_bookmark_file,
        run: |state, _| state.open_bookmark_file(),
    },
    PageAction {
        label: "Reload bookmarks.toml",
        enabled: AppState::can_edit_bookmark_file,
        run: AppState::reload_bookmark_file,
    },
];

pub(super) fn view(cx: &mut PageContext) -> PageLayout {
    let (state, theme) = (cx.state, cx.theme);
    let kit = &cx.kit;
    if state
        .bookmarks
        .editor
        .as_ref()
        .is_some_and(|editor| editor.origin == BookmarkEditorOrigin::Page)
    {
        edit_dialog(state, theme, cx.overlays);
    }
    let bookmarks = state.bookmarks().clone();
    let page = &state.bookmarks.page;
    let folder = bookmarks
        .get(page.folder)
        .filter(|folder| folder.is_folder())
        .unwrap_or(bookmarks.roots()[0]);
    let query = page.search.text.trim();
    let count = page.refresh(&bookmarks, state.bookmarks_revision(), folder, query);
    if let Some(dialog) = page.dialog() {
        selection::dialog(state, &bookmarks, dialog, theme, cx.overlays);
    }
    let new_folder_in = folder.id;
    let selecting = page.editing_multiple || page.selected_count() > 0;
    let actions = if selecting {
        selection::actions(state, &bookmarks, count, kit, cx.compact)
    } else {
        row()
            .gap(space::S2)
            .flex_wrap()
            .child(
                Button::new("New Folder")
                    .variant(ButtonVariant::Ghost)
                    .disabled(!state.bookmarks_ready())
                    .on_press(move |state: &mut AppState| state.add_bookmark_folder(new_folder_in))
                    .build(kit),
            )
            .child(
                Button::new("Select")
                    .variant(ButtonVariant::Ghost)
                    .disabled(count == 0)
                    .on_press_tx(|state: &mut AppState, tx| {
                        state.bookmarks.page.editing_multiple = true;
                        tx.focus("bookmarks-select-all", false);
                    })
                    .build(kit)
                    .key("bookmarks-select"),
            )
    };
    let toolbar = if cx.compact || selecting {
        col().gap(space::S3)
    } else {
        row().gap(theme::PAGE_GROUP_PADDING).center_y()
    }
    .key("bookmarks-header")
    .w_full()
    .on_key(selection::key)
    .child(search(state, theme, selecting))
    .child(actions);
    let mut content = col()
        .key("bookmarks-content")
        .w_full()
        .role("group")
        .label("Bookmark list")
        .on_key(selection::key)
        .on_press(|state: &mut AppState| {
            if !state.bookmarks.page.editing_multiple {
                state.bookmarks.page.clear_selection();
            }
        })
        .gap(theme::PAGE_SECTION_GAP);
    if let Some(error) = state
        .bookmarks
        .error
        .clone()
        .or_else(|| state.bookmark_file_error())
    {
        content = content.child(
            text(error)
                .font(type_::BODY)
                .color(theme.text)
                .wrap()
                .role("alert"),
        );
    }
    let title = if query.is_empty() {
        bookmarks
            .path(folder.id)
            .iter()
            .chain(std::iter::once(&folder))
            .map(|folder| folder.label())
            .collect::<Vec<_>>()
            .join(" › ")
    } else {
        "Search results".to_owned()
    };
    if count == 0 {
        content = content.child(if !state.bookmarks_ready() {
            widgets::message(
                &icons::STAR,
                "Loading bookmarks",
                "Your saved bookmarks are loading.",
                theme,
            )
        } else if query.is_empty() {
            let mut hint = String::from("Bookmark a page with the star in the address field");
            if let Some(binding) = Shortcut::BookmarkPage.hint() {
                hint.push_str(", or press ");
                hint.push_str(&binding);
            }
            hint.push('.');
            widgets::message(&icons::STAR, "No bookmarks here", &hint, theme)
        } else {
            widgets::message(
                &icons::SEARCH,
                "No matching bookmarks",
                "Try another search.",
                theme,
            )
        });
    } else {
        // The list builds only the rows near the viewport, which cannot push into the overlay
        // layer, so the open More menu is built here instead, anchored to its row's button.
        if let Some(open) = state.bookmarks.row_menu.and_then(|id| bookmarks.get(id)) {
            row_menu(state, &bookmarks, open, theme, cx.overlays);
        }
        let rows = Rc::new(theme.clone());
        let row_kit = Rc::new(kit.clone());
        let compact = cx.compact;
        let list = col()
            .key("bookmarks-rows")
            .w_full()
            .px(space::S1)
            .py(space::S1)
            .gap(space::S1)
            .growth(GrowthSpec::default())
            // At the top of the list, a bookmark that becomes the first shows.
            .scroll_anchor()
            .role("list")
            .label(title.clone())
            .focus_group()
            .virtual_rows(
                count,
                row_height(compact),
                |state: &AppState, index| match state.bookmarks.page.row(index) {
                    Some(item) => row_key(item.id).into(),
                    None => format!("bookmarks-row-missing-{index}").into(),
                },
                move |state: &AppState, index| {
                    let (bookmarks, page) = (state.bookmarks(), &state.bookmarks.page);
                    page.row(index).map_or_else(el, |item| {
                        let folders = page.folders(index);
                        let folders = folders.as_deref();
                        bookmark_row(state, &bookmarks, &item, folders, compact, &rows, &row_kit)
                    })
                },
            )
            // What the rows were listed by, so their keys are read again only when it changes.
            .virtual_rows_version((folder.id, query, state.bookmarks_revision()))
            .virtual_row_labels(|state: &AppState, index| {
                let row = state.bookmarks.page.row(index);
                row.map_or_else(String::new, |item| item.label().to_owned())
                    .into()
            })
            .virtual_row_set_pos(move |index| Some((index + 1, Some(count))));
        content = content.child(widgets::section(
            "bookmarks-list",
            &title,
            theme,
            widgets::group(theme).child(list),
        ));
    }
    if query.is_empty() {
        content = drag::attach(content, state, folder, drag::Site::End, theme);
    }
    PageLayout::new(BOOKMARKS_SCROLL, &icons::STAR, content)
        .description("Your saved pages, in folders.")
        .toolbar(toolbar)
        .nav(folder_tree(state, &bookmarks, folder.id, theme))
        .shows((folder.id.get(), query))
}

fn row_key(id: BookmarkId) -> String {
    format!("bookmarks-row-{}", id.get())
}

fn folder_key(id: BookmarkId) -> String {
    format!("bookmarks-folder-{}", id.get())
}

fn select_key(id: BookmarkId) -> String {
    format!("bookmarks-select-{}", id.get())
}

fn more_key(id: BookmarkId) -> String {
    format!("bookmarks-more-{}", id.get())
}

fn menu_key(id: BookmarkId) -> String {
    format!("bookmarks-menu-{}", id.get())
}

/// Focuses the first row of the More menu of `id`.
fn enter_menu(tx: &mut Tx, id: BookmarkId) {
    tx.focus_when_shown(format!("{}-menu", menu_key(id)), true);
}

/// Focuses the row of `id`, or the search field when the list has none to go to.
pub(crate) fn focus_row(tx: &mut Tx, id: Option<BookmarkId>) {
    match id {
        Some(id) => row_keys::focus(tx, row_key(id)),
        None => tx.focus(BOOKMARKS_SEARCH, true),
    }
}

fn search(state: &AppState, theme: &Theme, selecting: bool) -> El {
    let page = &state.bookmarks.page;
    let field = widgets::search_editor(
        theme,
        &page.search,
        BOOKMARKS_SEARCH,
        "Search bookmarks",
        |state| &mut state.bookmarks.page.search,
    )
    .on_input_key(|state: &mut AppState, event, tx| {
        if event.key == Key::Escape {
            tx.focus(crate::ui::VIEWPORT, false);
            true
        } else if matches!(event.key, Key::Down | Key::Enter)
            && event.mods == Mods::default()
            && let Some(first) = state.bookmarks.page.row(0)
        {
            focus_row(tx, Some(first.id));
            true
        } else {
            false
        }
    });
    let search = widgets::search_field(
        theme,
        field,
        BOOKMARKS_SEARCH,
        "bookmarks-search-clear",
        !page.search.text.is_empty(),
        |state, _| state.bookmarks.page.search.clear(),
    )
    .shrink();
    if selecting {
        search
    } else {
        search.max_w(SEARCH_WIDTH)
    }
}

/// Every folder, indented by depth, the open one highlighted.
fn folder_tree(state: &AppState, bookmarks: &Bookmarks, open: BookmarkId, theme: &Theme) -> El {
    let mut tree = col()
        .key("bookmarks-folders")
        .w_full()
        .gap(theme::PAGE_NAV_GAP)
        .on_key(selection::key)
        .role("tree")
        .label("Bookmark folders")
        .focus_group();
    for (depth, folder) in bookmarks.folders() {
        let id = folder.id;
        let selected = id == open;
        let mut entry = row()
            .key(folder_key(id))
            .w_full()
            .h(theme::PAGE_NAV_ROW_HEIGHT)
            .pl(theme::PAGE_NAV_ROW_PADDING + depth as f32 * theme::BOOKMARKS_TREE_INDENT)
            .pr(theme::PAGE_NAV_ROW_PADDING)
            .gap(space::S2)
            .center_y()
            .radius(theme::PAGE_GROUP_RADIUS - theme::PAGE_NAV_INSET)
            .continuous_corners()
            .role("treeitem")
            .label(folder.label())
            .checked(selected)
            .focusable(true)
            .focus_selected(selected)
            .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
            .hover(theme.hover)
            .press(theme.press)
            .on_press(move |state: &mut AppState| state.bookmarks.page.open_folder(id))
            .child(
                icon(&icons::FOLDER, theme::ICON)
                    .color(if selected { theme.accent } else { theme.icon })
                    .a11y_hidden(),
            )
            .child(
                text(folder.label().to_owned())
                    .font(theme::row_type(selected))
                    .color(theme.text)
                    .single_line()
                    .truncate()
                    .grow(1.0)
                    .min_w(0.0),
            );
        if selected {
            entry = entry.fill(theme.accent.alpha(theme::PAGE_HIGHLIGHT_ALPHA));
        }
        tree = tree.child(drag::attach(
            entry,
            state,
            folder,
            drag::Site::Tree(depth),
            theme,
        ));
    }
    tree
}

fn row_height(compact: bool) -> f32 {
    if compact {
        theme::FIELD_HEIGHT + theme::PAGE_ROW_GAP
    } else {
        theme::FIELD_HEIGHT
    }
}

/// One bookmark: a link opens on press, a folder opens in the list. Its menu edits, moves and
/// removes it.
fn bookmark_row(
    state: &AppState,
    bookmarks: &Bookmarks,
    bookmark: &Bookmark,
    folders: Option<&str>,
    compact: bool,
    theme: &Theme,
    kit: &Kit,
) -> El {
    let id = bookmark.id;
    let detail = match bookmark.url() {
        Some(url) => folders.map_or_else(|| url.to_owned(), |folders| format!("{folders} · {url}")),
        None => {
            let count = bookmark.children().len();
            if count == 1 {
                "1 item".to_owned()
            } else {
                format!("{count} items")
            }
        }
    };
    let title = text(bookmark.label().to_owned())
        .font(theme::PAGE_ROW_TITLE)
        .color(theme.text)
        .single_line()
        .truncate();
    let detail = text(detail)
        .font(type_::BODY)
        .color(theme.text_muted)
        .single_line()
        .truncate();
    let copy = if compact {
        col()
            .gap(theme::PAGE_ROW_COPY_GAP)
            .child(title)
            .child(detail)
    } else {
        row()
            .gap(theme::PAGE_ROW_GAP)
            .center_y()
            .child(title.w(0.0).grow(1.0).min_w(0.0))
            .child(detail.w(0.0).grow(1.0).min_w(0.0))
    };
    let name = row()
        .grow(1.0)
        .min_w(0.0)
        .gap(space::S2)
        .center_y()
        .child(crate::ui::bookmarks::mark(state, bookmark, theme))
        .child(copy.grow(1.0).min_w(0.0));
    let folder = bookmark.is_folder();
    let selected = state.bookmarks.page.selected(id);
    let mut row = row()
        .key(row_key(id))
        .w_full()
        .h(row_height(compact))
        .center_y()
        .px(theme::PAGE_GROUP_PADDING - space::S1)
        .gap(space::S2)
        .radius(theme::ROW_RADIUS)
        .continuous_corners()
        .hover(theme.hover)
        .focusable(true)
        .focus_ring(theme::FOCUS_WIDTH, -1.0, theme.focus)
        .role("button")
        .label(bookmark.label())
        .checked(selected)
        .on_key(move |state: &mut AppState, event, tx| {
            if let Some(open) = state.bookmarks.row_menu
                && matches!(event.key, Key::Up | Key::Down)
            {
                enter_menu(tx, open);
                return true;
            }
            let page = &state.bookmarks.page;
            let mut stops = vec![row_key(id)];
            stops.extend(page.editing_multiple.then(|| select_key(id)));
            stops.push(more_key(id));
            row_keys::arrows(event, tx, &stops, BOOKMARKS_SEARCH, |below| {
                page.beside(id, below).map(row_key)
            })
        })
        .children(state.bookmarks.page.editing_multiple.then(|| {
            Checkbox::new(selected)
                .label(format!("Select {}", bookmark.label()))
                .hide_label()
                .on_toggle_tx(move |state: &mut AppState, tx| {
                    state.bookmarks.page.select_row(id, tx.mods());
                })
                .build(kit)
                .key(select_key(id))
                // Right from the row goes here, so the list is one Tab stop.
                .tab_index(-1)
        }))
        .child(name)
        .child(row_menu(state, bookmarks, bookmark, theme, &mut Vec::new()))
        .on_secondary_press(move |state: &mut AppState, _, _| {
            selection::show_menu(state, id);
        })
        .on_press_tx(move |state: &mut AppState, tx| {
            if state.bookmarks.page.select_row(id, tx.mods()) {
                return;
            }
            if !folder {
                state.open_bookmark(id, false, tx);
                return;
            }
            state.bookmarks.page.open_folder(id);
            // The row makes way for what's in the folder, so the keyboard goes on from there, or
            // from the folder in the tree when nothing is in it.
            if tx.by_keys() {
                let bookmarks = state.bookmarks();
                let first = bookmarks
                    .get(id)
                    .and_then(|folder| folder.children().first());
                match first {
                    Some(bookmark) => focus_row(tx, Some(bookmark.id)),
                    None => tx.focus(folder_key(id), true),
                }
            }
        });
    if selected {
        row = row.fill(theme.accent.alpha(theme::PAGE_HIGHLIGHT_ALPHA));
    }
    if !folder {
        row =
            row.on_middle_press(move |state: &mut AppState, tx| state.open_bookmark(id, true, tx));
    }
    let site = if folders.is_some() {
        drag::Site::Search
    } else {
        drag::Site::Row
    };
    drag::attach(row, state, bookmark, site, theme)
}

/// A row's More menu: open, edit, add to Favourites, move up or down, and delete.
fn row_menu(
    state: &AppState,
    bookmarks: &Bookmarks,
    bookmark: &Bookmark,
    theme: &Theme,
    overlays: &mut Vec<El>,
) -> El {
    let id = bookmark.id;
    let open = state.bookmarks.row_menu == Some(id);
    let trigger = controls::icon_button(
        &more_key(id),
        &format!("More for {}", bookmark.label()),
        &icons::MORE,
        theme::CLOSE_BUTTON,
        theme,
    )
    // Right from the row goes here too.
    .tab_index(-1)
    .on_press_tx(move |state: &mut AppState, tx| {
        selection::show_menu(state, id);
        if state.bookmarks.row_menu.is_some() && tx.by_keys() {
            enter_menu(tx, id);
        }
    });
    let mut menu = Menu::new(menu_key(id))
        .trigger(trigger)
        .open(open)
        .on_close(|state: &mut AppState| state.bookmarks.row_menu = None);
    if !open {
        return menu.build(state, theme, overlays);
    }
    if state.bookmarks.page.selected(id) && state.bookmarks.page.selected_count() > 1 {
        let count = bookmarks
            .selected_urls(&state.bookmarks.page.selection())
            .count();
        if count > 0 {
            menu = menu
                .item(
                    MenuItem::new(format!("Open All in New Tabs ({count})"))
                        .on_select(AppState::open_selected_bookmarks),
                )
                .separator();
        }
        return menu
            .item(MenuItem::new("Move to Folder…").on_select(AppState::choose_bookmark_destination))
            .item(MenuItem::new("Delete").on_select_tx(AppState::delete_selected_bookmarks))
            .build(state, theme, overlays);
    }
    let close = |state: &mut AppState| state.bookmarks.row_menu = None;
    if bookmark.is_folder() {
        menu = menu.item(MenuItem::new("Open All in New Tabs").on_select(
            move |state: &mut AppState| {
                close(state);
                state.open_bookmark_folder(id);
            },
        ));
    } else {
        menu = menu.item(
            MenuItem::new("Open in New Tab")
                .icon(&icons::OPEN_TAB)
                .on_select_tx(move |state: &mut AppState, tx| {
                    close(state);
                    state.open_bookmark(id, true, tx);
                }),
        );
        // Private windows keep no favourites.
        if !state.browser.private {
            menu = menu.item(MenuItem::new("Add to Favourites").on_select(
                move |state: &mut AppState| {
                    close(state);
                    state.add_bookmark_to_favourites(id);
                },
            ));
        }
    }
    let (parent, index) = bookmarks.parent(id).unwrap_or((BookmarkId::BAR, 0));
    let count = bookmarks
        .get(parent)
        .map_or(0, |folder| folder.children().len());
    menu = menu
        .separator()
        .item(
            MenuItem::new("Edit…").on_select(move |state: &mut AppState| {
                close(state);
                state.edit_bookmark(id, BookmarkEditorOrigin::Page);
            }),
        )
        .item(MenuItem::new("Move Up").disabled(index == 0).on_select(
            move |state: &mut AppState| {
                close(state);
                state.move_bookmark(id, parent, index.saturating_sub(1));
            },
        ))
        .item(
            MenuItem::new("Move Down")
                .disabled(index + 1 >= count)
                .on_select(move |state: &mut AppState| {
                    close(state);
                    state.move_bookmark(id, parent, index + 1);
                }),
        )
        .separator()
        .item(MenuItem::new("Delete").icon(&icons::CLOSE).on_select_tx(
            move |state: &mut AppState, tx| {
                close(state);
                // The row leaves with the button that opened this, so the keyboard goes on beside it.
                if tx.by_keys() {
                    let page = &state.bookmarks.page;
                    focus_row(tx, page.beside(id, true).or_else(|| page.beside(id, false)));
                }
                state.remove_bookmark_with_toast(id, tx);
            },
        ));
    menu.build(state, theme, overlays)
}

fn edit_dialog(state: &AppState, theme: &Theme, overlays: &mut Vec<El>) {
    let kit = theme.kit(theme.overlay_panel);
    let mut body_layer = Vec::new();
    let body = crate::ui::bookmarks::editor(state, theme, &mut body_layer);
    Dialog::new("bookmarks-edit", "Edit Bookmark")
        .open(true)
        .fit()
        .on_close(|state: &mut AppState| state.close_bookmark_editor())
        .child(
            col()
                .px(theme::DIALOG_INSET)
                .pb(theme::DIALOG_INSET)
                .child(body),
        )
        .build(&kit, overlays);
    overlays.extend(body_layer);
}
