// SPDX-License-Identifier: GPL-3.0-only

//! The tabs of the strip: its sections, the dividers between them, and each tab.

use std::collections::HashMap;

use super::key;
use super::widths::{full_tab, icon_tab_widens, item_width};
use crate::app::AppState;
use crate::tab::{Tab, TabId, TabSection};
use crate::ui::components::controls::row_button;
use crate::ui::components::rule::HAIRLINE;
use crate::ui::sidebar::drag::PreviewItem;
use crate::ui::sidebar::hover;
use crate::ui::sidebar::tabs::{
    activate_pressed, close_pressed, dim_if_asleep, end_button, tab_drag_handler, tab_icon,
    with_audio,
};
use crate::ui::theme::{self, Theme};
use elaris_ui::{El, Spring, el, row};

/// The hairline before `section`, which sets it apart from the one before, as in the sidebar.
pub(super) fn divider(section: TabSection, theme: &Theme) -> El {
    el().key(match section {
        TabSection::Favourite => "horizontal-divider-favourites",
        TabSection::Pinned => "horizontal-divider-pinned",
        TabSection::Regular => "horizontal-divider-regular",
    })
    .w(HAIRLINE)
    .h(theme::HORIZONTAL_DIVIDER_HEIGHT)
    .mr(theme::HORIZONTAL_DIVIDER_SPACE - HAIRLINE)
    .fill(theme.overlay_border)
    .a11y_hidden()
}

pub(super) fn section_view(
    state: &AppState,
    section: TabSection,
    items: &[PreviewItem],
    widths: &HashMap<TabId, f32>,
    motion: Spring,
    theme: &Theme,
) -> El {
    let mut group = row()
        .key(match section {
            TabSection::Favourite => "horizontal-favourites",
            TabSection::Pinned => "horizontal-pinned",
            TabSection::Regular => "horizontal-regular",
        })
        .h(theme::HORIZONTAL_TAB_HEIGHT)
        .min_w(theme::HORIZONTAL_EMPTY_SECTION)
        .pr(if section != TabSection::Regular {
            theme::TAB_GAP
        } else {
            0.0
        })
        .gap(theme::TAB_GAP)
        .on_layout_tx(move |state: &mut AppState, rect, tx| {
            state.tab_drag.set_section_rect(section, rect);
            // The Pinned section leaves the strip with its last tab; Regular then lays out again.
            if section == TabSection::Regular
                && !state
                    .browser
                    .tabs()
                    .iter()
                    .any(|tab| tab.section() == TabSection::Pinned)
            {
                state.tab_drag.forget_section_rect(TabSection::Pinned);
            }
            tx.live_only();
        });

    if items.is_empty() && state.tab_drag.has_preview() {
        group = group.child(
            el().size(theme::HORIZONTAL_EMPTY_SECTION / 2.0, theme::CLOSE_BUTTON)
                .radius(theme::ROW_RADIUS)
                .fill(theme.hover)
                .a11y_hidden(),
        );
    }
    for (index, item) in items.iter().copied().enumerate() {
        let element = match item {
            PreviewItem::Tab(id) => {
                let Some(tab) = state.browser.tab(id) else {
                    continue;
                };
                tab_view(state, tab, theme)
            }
            PreviewItem::SourceSlot(id) => tab_drag_handler(el().key(key(id)), id, vec![id]),
            PreviewItem::DropSlot(id, same_section) => {
                let slot = el()
                    .key(if same_section {
                        key(id)
                    } else {
                        format!("{}-drop", key(id))
                    })
                    .radius(theme::ROW_RADIUS)
                    .fill(theme.tab_drop_indicator)
                    .opacity(0.38)
                    .on_layout_tx(move |state: &mut AppState, rect, tx| {
                        state.tab_drag.record_placeholder(section, rect);
                        tx.live_only();
                    });
                if same_section {
                    tab_drag_handler(slot, id, vec![id])
                } else {
                    slot
                }
            }
        };
        group = group.child(
            element
                .size(
                    item_width(state, section, item, widths),
                    theme::HORIZONTAL_TAB_HEIGHT,
                )
                .position_in_set(index + 1, items.len())
                .motion(motion)
                .animate_layout(),
        );
    }
    group
}

pub(super) fn tab_view(state: &AppState, tab: &Tab, theme: &Theme) -> El {
    let id = tab.id();
    let active = state.browser.active_tab().is_some_and(|tab| tab.id() == id);
    let section = tab.section();
    let label = tab.label();
    let icon = tab_icon(state, tab, active, theme::ICON, theme);
    let mut tile = if full_tab(state, section) {
        row_button(
            &key(id),
            with_audio(icon, tab, active, theme),
            label,
            if active { theme.text } else { theme.text_muted },
            theme,
        )
        .hover_group()
        .children(end_button(state, tab, section, active, theme))
    } else if icon_tab_widens(state, tab, section)
        && let Some(button) = end_button(state, tab, section, true, theme)
    {
        // The icon keeps the spot it has at rest, and the button follows it.
        row()
            .key(key(id))
            .center_y()
            .pl((theme::HORIZONTAL_COMPACT_TAB - theme::ICON) / 2.0)
            .pr((theme::HORIZONTAL_TAB_HEIGHT - theme::CLOSE_BUTTON) / 2.0)
            .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
            .child(icon)
            .child(el().grow(1.0))
            .child(button)
    } else {
        el().key(key(id))
            .center()
            .radius(theme::ROW_RADIUS)
            .continuous_corners()
            .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
            .child(icon)
    };
    tile = dim_if_asleep(
        tile.radius(theme::HORIZONTAL_TAB_RADIUS)
            .continuous_corners(),
        tab,
    );
    if active {
        tile = tile.fill(theme.tab_active).shadow(
            theme::ACTIVE_SHADOW_Y,
            theme::ACTIVE_SHADOW_BLUR,
            theme.tab_active_shadow,
        );
    } else if state.tab_selected(id) {
        tile = tile.fill(theme.tab_drag);
    } else if section == TabSection::Favourite {
        tile = tile.fill(theme.address_field);
    }
    if state.browser.displayed_split().is_some_and(|split| {
        split
            .panes(state.browser.split_view_limit)
            .iter()
            .all(Option::is_some)
            && split.panes.contains(&Some(id))
    }) {
        tile = tile.child(
            row()
                .pin(
                    Some(0.0),
                    None,
                    Some(0.0),
                    Some(theme::HORIZONTAL_SPLIT_MARKER_HEIGHT),
                )
                .justify_center()
                .inert()
                .a11y_hidden()
                .child(
                    el().key(format!("split-tab-marker-{}", id.raw()))
                        .size(theme::ICON, theme::HORIZONTAL_SPLIT_MARKER_HEIGHT)
                        .radius(theme::HORIZONTAL_SPLIT_MARKER_HEIGHT / 2.0)
                        .fill(if active {
                            theme.accent
                        } else {
                            theme.text_muted
                        }),
                ),
        );
    }
    if state.tab_drag.is_hidden(id) {
        tile = tile.opacity(0.0).opacity_motion(elaris_ui::Anim::INSTANT);
    }
    let tile = tile
        .label(label)
        .role("tab")
        .checked(active)
        .focusable(true)
        .on_press_tx(move |state: &mut AppState, tx| {
            activate_pressed(state, id, tx);
        })
        .on_middle_press(move |state: &mut AppState, tx| {
            close_pressed(state, id, tx);
        })
        .on_secondary_press(move |state: &mut AppState, press, _| {
            state.open_context_menu(Some(id), press)
        })
        .on_layout_tx(move |state: &mut AppState, rect, tx| {
            let settled = state.tab_drag.record_tab_rect(section, id, rect);
            if settled {
                tx.animated();
                tx.motion(theme::TAB_REORDER_MOTION);
                tx.wake_after(std::time::Duration::ZERO);
            } else {
                tx.live_only();
            }
        });
    hover::attach(tab_drag_handler(tile, id, vec![id]), id)
}
