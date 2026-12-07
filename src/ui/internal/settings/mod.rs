// SPDX-License-Identifier: GPL-3.0-only

//! The browser's native settings page: side navigation over one module per category.
//!
//! To add a category, write a module whose `sections` returns its sections and list it in
//! [`CATEGORIES`].

mod about;
mod advanced;
mod appearance;
mod general;
mod keyboard;
mod layout;
mod memory;
mod privacy;
mod sketch;
mod versions;
mod web;

use elaris_ui::tok::{radius, space, type_};
use elaris_ui::{El, GrowthSpec, Transition, col, row, text};

use crate::app::AppState;
use crate::ui::icons;
use crate::ui::theme::{self, Theme};

use super::layout::PageLayout;
use super::widgets::{self, NavItem};
use super::{PageAction, PageContext};

const SCROLL: &str = "settings-scroll";
pub(crate) const ABOUT_CATEGORY: &str = "settings-about";

pub(super) const ACTIONS: &[PageAction] = &[
    PageAction {
        label: "Edit config.toml",
        enabled: |_| true,
        run: |state, _| state.open_config_file(),
    },
    PageAction {
        label: "Reload config.toml",
        enabled: |_| true,
        run: |state, _| state.reload_configuration(),
    },
    PageAction {
        label: "Reset to defaults",
        enabled: |_| true,
        run: |state, _| state.reset_settings(),
    },
];

struct Category {
    nav: NavItem,
    sections: fn(&mut PageContext) -> Vec<El>,
}

static CATEGORIES: &[Category] = &[
    Category {
        nav: NavItem {
            key: "settings-general",
            title: "General",
            short: "General",
            icon: &icons::SETTINGS,
        },
        sections: general::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-appearance",
            title: "Appearance",
            short: "Look",
            icon: &icons::PALETTE,
        },
        sections: appearance::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-layout",
            title: "Tabs & layout",
            short: "Layout",
            icon: &icons::SIDEBAR,
        },
        sections: layout::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-web",
            title: "Web content",
            short: "Web",
            icon: &icons::PAGE,
        },
        sections: web::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-privacy",
            title: "Privacy & security",
            short: "Privacy",
            icon: &icons::LOCK,
        },
        sections: privacy::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-performance",
            title: "Performance",
            short: "Speed",
            icon: &icons::ACTIVITY,
        },
        sections: memory::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-keyboard",
            title: "Keyboard shortcuts",
            short: "Keyboard",
            icon: &icons::KEYBOARD,
        },
        sections: keyboard::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-advanced",
            title: "Advanced",
            short: "Advanced",
            icon: &icons::SYSTEM,
        },
        sections: advanced::sections,
    },
    Category {
        nav: NavItem {
            key: ABOUT_CATEGORY,
            title: "About",
            short: "About",
            icon: &icons::INFO,
        },
        sections: about::sections,
    },
];

pub(super) fn view(cx: &mut PageContext) -> PageLayout {
    let current = cx
        .state
        .page_category
        .and_then(|key| CATEGORIES.iter().find(|category| category.nav.key == key))
        .unwrap_or(&CATEGORIES[0]);
    let nav = widgets::nav(
        "Settings categories",
        SCROLL,
        &CATEGORIES
            .iter()
            .map(|category| &category.nav)
            .collect::<Vec<_>>(),
        current.nav.key,
        cx,
    );
    let sections = (current.sections)(cx);
    let page = PageLayout::new(
        SCROLL,
        &icons::SITE_CONTROLS,
        widgets::category(current.nav.key, current.nav.title, sections, cx.theme),
    )
    .nav(nav);
    if current.nav.key == ABOUT_CATEGORY {
        page
    } else {
        page.footnote(versions::summary())
    }
}

/// A settings section, keyed by its title so tests and focus can find it.
fn section(title: &str, theme: &Theme, rows: impl IntoIterator<Item = El>) -> El {
    widgets::section(
        format!("settings-section-{title}"),
        title,
        theme,
        settings_rows(theme, rows),
    )
}

/// A [`section`] whose card opens with a live `preview`, which the Preview button beside its
/// title folds shut and open. `shut` is the fold; `toggle` flips it. A shut preview isn't built.
fn previewed_section(
    title: &str,
    theme: &Theme,
    shut: bool,
    toggle: fn(&mut AppState),
    preview: impl FnOnce() -> El,
    rows: impl IntoIterator<Item = El>,
) -> El {
    let chevron = elaris_ui::icon(&icons::CHEVRON_DOWN, 12.0)
        .color(theme.icon)
        .rotate(if shut {
            -std::f32::consts::FRAC_PI_2
        } else {
            0.0
        })
        .rotate_motion(theme::TAB_PRESENCE_MOTION);
    let button = row()
        .key(format!("settings-preview-toggle-{title}"))
        .h(23.0)
        // Overhangs the title's line so the heading keeps its height.
        .my(-2.0)
        .px(space::S2)
        .gap(space::S1)
        .center_y()
        .radius(radius::SM)
        .hover(theme.hover)
        .press(theme.press)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .focusable(true)
        .role("button")
        .label(format!("{title} preview"))
        .expanded(!shut)
        .on_press_tx(move |state: &mut AppState, tx| {
            toggle(state);
            tx.animated();
        })
        .child(
            text("Preview")
                .font(type_::LABEL)
                .color(theme.text_muted)
                .a11y_hidden(),
        )
        .child(chevron);
    let header = row()
        .w_full()
        .center_y()
        .px(theme::PAGE_GROUP_PADDING)
        .child(
            text(title)
                .font(theme::PAGE_SECTION_TITLE)
                .color(theme.text_muted)
                .role("heading")
                .w(0.0)
                .grow(1.0),
        )
        .child(button);
    let preview = (!shut).then(|| {
        col()
            .key(format!("settings-preview-{title}"))
            .w_full()
            .fold_glide(theme::TAB_PRESENCE_MOTION)
            .transition(Transition::opacity())
            .child(
                col()
                    .w_full()
                    .padding(theme::PAGE_GROUP_PADDING)
                    .child(preview()),
            )
            .child(widgets::separator(theme))
    });
    col()
        .key(format!("settings-section-{title}"))
        .w_full()
        .gap(theme::PAGE_SECTION_TITLE_GAP)
        .child(header)
        .child(
            // The preview folds on the group's growth while the rows below snap, as in any
            // other settings group. Each is keyed, so neither takes the other's place.
            widgets::group(theme)
                .growth(GrowthSpec::default())
                .children(preview)
                .child(
                    col()
                        .key(format!("settings-rows-{title}"))
                        .w_full()
                        .instant_changes()
                        .children(widgets::padded_rows(theme, rows)),
                ),
        )
}

/// Settings groups resize immediately when their contents change.
fn settings_rows(theme: &Theme, rows: impl IntoIterator<Item = El>) -> El {
    widgets::rows(theme, rows).instant_changes()
}
