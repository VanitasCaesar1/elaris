// SPDX-License-Identifier: GPL-3.0-only

//! Scrolling the tab list to a row: to the active tab's when that changes, and to one whose name
//! field opens. Also when that waits, and what a row it moved under a still pointer does.

use std::cell::Cell;
use std::rc::Rc;

use elaris_session::spaces::SpaceId;
use elaris_ui::{El, ScrollPos, ScrollSource, Tx};

use super::tabs::{folder_key, tab_key};
use super::{folder_panel, hover, pointer_on_sidebar};
use crate::app::AppState;
use crate::tab::{FolderId, Tab, TabId, TabSection};
use crate::ui::split_tabs;

/// Which row stands for the active tab, and in which list. The list goes to the row again when any
/// of it changes.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    tab: TabId,
    space: SpaceId,
    section: TabSection,
    folder: Option<FolderId>,
    /// The first tab of its split in the list, which is where the row they share is.
    leader: Option<TabId>,
    /// In the floating sidebar, which builds a list of its own.
    floating: bool,
}

/// A row the list moved under the pointer.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Row {
    Tab(TabId),
    Folder(FolderId),
}

#[derive(Default)]
pub(super) struct Reveal {
    /// Where the active tab's row was last, or `None` while there is no list or no tab.
    active: Option<Place>,
    /// How tall the list was then.
    height: f32,
    /// The tab whose close button was pressed last, while the pointer stays on the sidebar.
    pressed: Option<TabId>,
    /// The active tab changed under that press, so the list goes to its row once the pointer
    /// leaves: another press on the rows still lands where it is aimed.
    waiting: bool,
    /// A hand scrolled the list since the active tab last changed.
    scrolled: Rc<Cell<bool>>,
    /// The list moved and the pointer has not since, so the row now under it opens nothing.
    still: bool,
    under: Option<Row>,
}

impl Reveal {
    /// The pointer pressed `tab`'s close button.
    pub(super) fn close_pressed(&mut self, tab: TabId) {
        self.pressed = Some(tab);
    }

    /// Notes a hand scrolling the list.
    pub(super) fn watch(&self) -> impl Fn(ScrollPos) + 'static {
        let scrolled = self.scrolled.clone();
        move |at| {
            if matches!(at.source, ScrollSource::Direct | ScrollSource::Momentum) {
                scrolled.set(true);
            }
        }
    }

    /// Whether `row`, which the pointer is over now, only came to it as the list moved. The
    /// pointer enters it with its next move.
    pub(super) fn rests_on(&mut self, row: Row) -> bool {
        if self.still {
            self.under = Some(row);
        }
        self.still
    }

    /// The pointer is over `row` no more.
    pub(super) fn left(&mut self, row: Row) {
        self.under.take_if(|under| *under == row);
    }
}

/// The first tab in the list of the split that shows `tab` in one row with others.
fn split_leader(state: &AppState, tab: &Tab) -> Option<TabId> {
    let panes = split_tabs::members(state, tab.section(), tab.id())?;
    let mut tabs = state.browser.tabs().iter().map(Tab::id);
    tabs.find(|id| panes.contains(id))
}

/// Scrolls the active tab's row into view when another tab, or another list, takes the screen,
/// when the row moves to another section, folder or split, or when the list gets too short for
/// it. Only then, so a list scrolled away by hand stays there. Returns whether it asked.
pub(crate) fn reveal_active(state: &mut AppState, tx: &mut Tx) -> bool {
    // A drag scrolls the list itself.
    if state.tab_drag.drag_over() {
        return false;
    }
    // Setup and a fullscreen page take the sidebar's place, and its list with it.
    let has_list = state.setup.as_ref().is_none_or(|setup| setup.finishing);
    let tab = state
        .browser
        .active_tab()
        .filter(|tab| has_list && !tab.web_fullscreen);
    let active = tab.map(|tab| Place {
        tab: tab.id(),
        space: state.browser.active_space(),
        section: tab.section(),
        folder: tab.folder(),
        leader: split_leader(state, tab),
        // The pointer can come back to a closing panel, which still holds the same list.
        floating: state.sidebar.peeking || state.sidebar.peek_closing,
    });
    let on_sidebar = pointer_on_sidebar(state);
    let height = state.tab_drag.list_height();
    let reveal = &mut state.sidebar.reveal;
    let before = std::mem::replace(&mut reveal.height, height);
    let mut asks = active.is_some_and(|at| state.tab_drag.row_cut_off(at.tab, before));
    if reveal.active != active {
        let left = std::mem::replace(&mut reveal.active, active);
        let pressed = reveal.pressed.take();
        reveal.waiting = on_sidebar && left.is_some_and(|left| pressed == Some(left.tab));
        reveal.scrolled.set(false);
        asks = true;
    }
    if on_sidebar {
        if reveal.waiting {
            // Scrolled by hand meanwhile, the list stays where it was put.
            reveal.waiting = !reveal.scrolled.get();
            return false;
        }
    } else {
        reveal.pressed = None;
        asks |= std::mem::take(&mut reveal.waiting);
    }
    match active {
        Some(at) if asks => {
            // A favourite has no row in the list, so its request finds nothing and moves nothing.
            scroll_to(state, tab_key(at.tab, at.section), tx);
            true
        }
        _ => false,
    }
}

/// Scrolls to `tab`'s row, for the name field that opens in it.
pub(crate) fn reveal_tab(state: &mut AppState, tab: TabId, tx: &mut Tx) {
    if let Some(section) = state.browser.tab(tab).map(Tab::section) {
        scroll_to(state, tab_key(tab, section), tx);
    }
}

/// Scrolls to `folder`'s header, for the name field that opens in it.
pub(crate) fn reveal_folder(state: &mut AppState, folder: FolderId, tx: &mut Tx) {
    scroll_to(state, folder_key(folder), tx);
}

fn scroll_to(state: &mut AppState, row: String, tx: &mut Tx) {
    let still = pointer_on_sidebar(state);
    let reveal = &mut state.sidebar.reveal;
    reveal.still = still;
    reveal.under = None;
    tx.scroll_into_view_in("tabs-scroll", row);
}

/// Has the sidebar's `body` follow the pointer until it moves, after the list moved under it.
pub(super) fn follow_pointer(body: El, state: &AppState) -> El {
    if !state.sidebar.reveal.still {
        return body;
    }
    body.on_pointer_move_local(|state: &mut AppState, _, tx| {
        state.sidebar.reveal.still = false;
        match state.sidebar.reveal.under.take() {
            Some(Row::Tab(id)) => hover::enter(state, id, tx),
            Some(Row::Folder(folder)) => folder_panel::enter(state, folder, tx),
            None => {}
        }
        tx.live_only();
    })
}
