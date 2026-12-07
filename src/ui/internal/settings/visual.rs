// SPDX-License-Identifier: GPL-3.0-only

//! Visual options: a row of small drawings, one of which is chosen. Also the miniature browser
//! windows those drawings are made of.

use elaris_core::settings::{AddressBarPosition, LayoutPreset, PageStyle, TabLayout};
use elaris_ui::tok::{radius, space, type_};
use elaris_ui::{El, canvas, col, el, row, text};

use crate::ui::icons;
use crate::ui::theme::{self, Theme};

/// A miniature window's outer size, and the gap between its parts.
/// The widest a sketch grows; narrower panes share the width between the options.
const SKETCH_MAX_WIDTH: f32 = 148.0;
const SKETCH_HEIGHT: f32 = 72.0;
const GAP: f32 = 3.0;
const INSET: f32 = 4.0;
const CORNER: f32 = radius::MD;
/// Heights of the toolbar pill and tab shapes, and the width of a sidebar.
const BAR: f32 = 8.0;
const SIDEBAR: f32 = 30.0;
const LINE: f32 = 3.0;
/// How strongly a quiet part of a sketch shows.
const FAINT: f32 = 0.35;
const MARK: f32 = 0.55;

/// One choice, drawn as `sketch` over its label. `index` and `count` place it in its group for
/// assistive technology; the caller adds the press handler.
pub(super) fn option(
    theme: &Theme,
    key: String,
    label: &str,
    selected: bool,
    (index, count): (usize, usize),
    sketch: El,
) -> El {
    let tick = canvas(
        elaris_ui::Shape::new()
            .stroke(icons::TICK.to_vec(), theme::TICK_STROKE, theme.accent)
            .view_box(theme::ICON, theme::ICON),
    )
    .size(theme::ICON, theme::ICON)
    .opacity(if selected { 1.0 } else { 0.0 })
    .a11y_hidden();
    // A thicker accent border and a tick, so selection never rests on colour alone.
    let frame = col()
        .key("frame")
        .w_full()
        .radius(CORNER + theme::SELECTED_BORDER)
        .continuous_corners()
        .padding(theme::SELECTED_BORDER)
        .border(
            theme::SELECTED_BORDER,
            if selected {
                theme.accent
            } else {
                elaris_ui::Color::TRANSPARENT
            },
        )
        .child(sketch);
    col()
        .key(key)
        .w(0.0)
        .grow(1.0)
        .max_w(SKETCH_MAX_WIDTH + 2.0 * theme::SELECTED_BORDER)
        .role("radio")
        .label(label)
        .checked(selected)
        .position_in_set(index + 1, count)
        .focusable(true)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .radius(CORNER)
        .gap(space::S2)
        .child(frame)
        .child(
            row()
                .gap(space::S1)
                .center_y()
                .px(theme::SELECTED_BORDER)
                .child(
                    text(label)
                        .font(type_::LABEL)
                        .color(if selected {
                            theme.text
                        } else {
                            theme.text_muted
                        })
                        .a11y_hidden(),
                )
                .child(tick),
        )
}

/// The choices side by side, wrapping when the pane is narrow.
pub(super) fn group(key: &str, label: &str, options: impl IntoIterator<Item = El>) -> El {
    row()
        .key(key)
        .role("radiogroup")
        .label(label)
        .w_full()
        .gap(theme::PAGE_ROW_GAP)
        .children(options)
}

/// A miniature Elaris window arranged as `preset` says, its page a card or edge to edge.
pub(super) fn layout_sketch(theme: &Theme, preset: &LayoutPreset, page: PageStyle) -> El {
    let faint = |el: El| el.opacity(FAINT);
    let pill = || {
        el().h(BAR)
            .grow(1.0)
            .radius(BAR / 2.0)
            .fill(theme.address_field)
            .border(1.0, theme.control_border)
    };
    let tab = |active: bool| {
        el().w(18.0).h(BAR).radius(radius::SM).fill(if active {
            theme.tab_active
        } else {
            theme.hover
        })
    };
    let lines = || {
        col().gap(GAP).children([14.0, 18.0, 12.0].map(|width| {
            el().w(width)
                .h(LINE)
                .radius(LINE / 2.0)
                .fill(theme.text_muted.alpha(MARK))
        }))
    };
    let body = match preset.tab_layout {
        TabLayout::Vertical => {
            let mut sidebar = col().w(SIDEBAR).h_full().gap(GAP).padding(GAP);
            if preset.address_bar == AddressBarPosition::Sidebar {
                sidebar = sidebar.child(pill().grow(0.0).w_full());
            }
            let sidebar = sidebar.child(lines());
            let toolbar = (preset.address_bar == AddressBarPosition::Toolbar)
                .then(|| row().w_full().px(GAP).pb(GAP).child(pill()));
            col().w_full().h(SKETCH_HEIGHT).children(toolbar).child(
                row()
                    .w_full()
                    .grow(1.0)
                    .child(sidebar)
                    .child(page_area(theme, page)),
            )
        }
        TabLayout::Horizontal => {
            let strip = if preset.compact_tabs {
                // Tabs, navigation and the address field share one row.
                row()
                    .w_full()
                    .gap(GAP)
                    .padding(GAP)
                    .center_y()
                    .child(tab(true))
                    .child(pill())
            } else {
                let tabs = row().w_full().gap(GAP).px(GAP).pt(GAP).children([
                    tab(true),
                    tab(false),
                    tab(false),
                ]);
                let toolbar = row().w_full().px(GAP).py(GAP).child(pill());
                // Hidden until a tab opens, in the layouts that keep the row away when empty.
                col()
                    .w_full()
                    .child(if preset.show_tab_strip_when_empty {
                        tabs
                    } else {
                        faint(tabs)
                    })
                    .child(toolbar)
            };
            col()
                .w_full()
                .h(SKETCH_HEIGHT)
                .child(strip)
                .child(page_area(theme, page))
        }
    };
    body.key("sketch")
        .fill(theme.window)
        .border(1.0, theme.control_border)
        .radius(CORNER)
        .clip_rounded(CORNER)
        .a11y_hidden()
}

/// A small window with a sidebar beside the page, as the Page style choice draws it.
pub(super) fn page_style_sketch(theme: &Theme, style: PageStyle) -> El {
    let lines = col()
        .w(SIDEBAR)
        .h_full()
        .padding(GAP * 2.0)
        .gap(GAP)
        .children([14.0, 12.0, 10.0].map(|width| {
            el().w(width)
                .h(LINE)
                .radius(LINE / 2.0)
                .fill(theme.text_muted.alpha(MARK))
        }));
    row()
        .key("sketch")
        .w_full()
        .h(SKETCH_HEIGHT)
        .fill(theme.window)
        .border(1.0, theme.control_border)
        .radius(CORNER)
        .clip_rounded(CORNER)
        .a11y_hidden()
        .child(lines)
        .child(page_area(theme, style))
}

/// The page: inset with rounded corners, or filling its area with only a hairline beside it.
fn page_area(theme: &Theme, style: PageStyle) -> El {
    match style {
        PageStyle::Card => col().grow(1.0).h_full().padding(INSET - GAP).child(
            el().w_full()
                .h_full()
                .radius(CORNER - INSET)
                .fill(theme.page),
        ),
        PageStyle::EdgeToEdge => row()
            .grow(1.0)
            .h_full()
            .child(el().w(1.0).h_full().fill(theme.control_border))
            .child(el().grow(1.0).h_full().fill(theme.page)),
    }
}
