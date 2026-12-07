// SPDX-License-Identifier: GPL-3.0-only

//! How wide each tab in the strip is, from its title and the room left.

use std::collections::HashMap;

use super::key;
use crate::app::AppState;
use crate::tab::{Tab, TabId, TabSection};
use crate::ui::components::hover_highlight;
use crate::ui::sidebar::drag::PreviewItem;
use crate::ui::theme;
use elaris_core::settings::PinnedClose;

pub(super) fn regular_section_width(count: usize, tab_width: f32) -> f32 {
    (count as f32 * tab_width + count.saturating_sub(1) as f32 * theme::TAB_GAP)
        .max(theme::HORIZONTAL_EMPTY_SECTION)
}

pub(super) fn regular_widths(state: &AppState, spare: f32) -> HashMap<TabId, f32> {
    let tabs = state.browser.tabs();
    let mut preferred = state.sidebar.preferred_tab_widths.borrow_mut();
    let freeze = state.tab_drag.has_preview();
    let mut widths = HashMap::with_capacity(tabs.len());
    let mut extra = 0.0;
    for tab in tabs {
        let id = tab.id();
        let width = if freeze || tab.loading {
            preferred
                .get(&id)
                .copied()
                .unwrap_or_else(|| preferred_width(tab.label()))
        } else {
            preferred_width(tab.label())
        };
        preferred.insert(id, width);
        widths.insert(id, width);
        if full_tab(state, tab.section()) {
            extra += width - theme::HORIZONTAL_TAB_MIN;
        }
    }
    preferred.retain(|id, _| widths.contains_key(id));
    let fraction = if extra > 0.0 {
        (spare / extra).clamp(0.0, 1.0)
    } else {
        0.0
    };
    for width in widths.values_mut() {
        *width = theme::HORIZONTAL_TAB_MIN + (*width - theme::HORIZONTAL_TAB_MIN) * fraction;
    }
    widths
}

pub(super) fn preferred_width(title: &str) -> f32 {
    use elaris_ui::tok::space;
    // Approximate the single-line label in points. Rune truncates the actual shaped text.
    let label = title
        .chars()
        .take(32)
        .map(|ch| match ch {
            'i' | 'l' | 'I' | ' ' | '.' | ':' | '!' => space::S1,
            'm' | 'w' | 'M' | 'W' => space::S3,
            ch if ch.is_ascii() => space::S2,
            _ => theme::ICON,
        })
        .sum::<f32>();
    let chrome = theme::ICON
        + theme::HORIZONTAL_CLOSE_BUTTON
        + 1.5 * theme::ROW_PADDING
        + 2.0 * theme::ROW_GAP;
    (label + chrome).clamp(theme::HORIZONTAL_TAB_MIN, theme::HORIZONTAL_TAB_MAX)
}

/// Whether `section` shows its tabs with titles; the others show only their icons.
pub(super) fn full_tab(state: &AppState, section: TabSection) -> bool {
    section == TabSection::Regular
        || section == TabSection::Pinned && state.settings.horizontal_full_pinned_tabs
}

/// Whether `tab`, shown as its icon in `section`, grows to hold a button: a pinned tab away from
/// its pinned page holds its back arrow, and a hovered one holds its close button when closing it
/// really closes it.
pub(super) fn icon_tab_widens(state: &AppState, tab: &Tab, section: TabSection) -> bool {
    section == TabSection::Pinned && tab.left_pinned_page()
        || state.settings.pinned_close == PinnedClose::Close
            && hover_highlight::hovered(state, &key(tab.id()))
}

pub(super) fn icon_tab_width(state: &AppState, tab: &Tab, section: TabSection) -> f32 {
    if section == TabSection::Pinned && tab.left_pinned_page() {
        theme::HORIZONTAL_AWAY_TAB
    } else if icon_tab_widens(state, tab, section) {
        theme::HORIZONTAL_CLOSE_TAB
    } else {
        theme::HORIZONTAL_COMPACT_TAB
    }
}

pub(super) fn item_width(
    state: &AppState,
    section: TabSection,
    item: PreviewItem,
    widths: &HashMap<TabId, f32>,
) -> f32 {
    let id = match item {
        PreviewItem::Tab(id) | PreviewItem::SourceSlot(id) | PreviewItem::DropSlot(id, _) => id,
    };
    if full_tab(state, section) {
        return widths
            .get(&id)
            .copied()
            .unwrap_or(theme::HORIZONTAL_TAB_MIN);
    }
    state
        .browser
        .tab(id)
        .map_or(theme::HORIZONTAL_COMPACT_TAB, |tab| {
            icon_tab_width(state, tab, section)
        })
}
