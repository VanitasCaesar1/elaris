// SPDX-License-Identifier: GPL-3.0-only

//! The toolbar address bar: the launcher that turns into the omnibox editor in place.

use super::editor::{editor, leading};
use super::results::results;
use crate::app::{self, AppState};
use crate::ui::components::frosted::Frosted;
use crate::ui::theme::{self, Theme};
use elaris_ui::tok::type_;
use elaris_ui::{Cx, El, Transition, col, el, row, text};

pub(in crate::ui) fn address_bar(
    state: &AppState,
    cx: &mut Cx<AppState>,
    theme: &Theme,
    reduced: bool,
    overlays: &mut Vec<El>,
    native_glass_overlays: &mut Vec<(usize, u32)>,
) -> El {
    let address = state
        .browser
        .active_tab()
        .map(|tab| tab.url.as_str())
        .filter(|url| !url.is_empty() && *url != "about:blank");
    let editing =
        state.omnibox.open && state.browser.peek.is_none() && state.tab_switcher.is_none();
    let mut bar = row()
        .key("horizontal-address-bar")
        .no_window_drag()
        .w(0.0)
        .min_w(0.0)
        .grow(1.0)
        .h(theme::HORIZONTAL_FIELD_HEIGHT)
        .px(theme::ROW_PADDING)
        .gap(theme::ROW_GAP)
        .center_y()
        .radius(theme::HORIZONTAL_FIELD_RADIUS)
        .continuous_corners()
        .fill(theme.address_field)
        .token_motion(if reduced {
            elaris_ui::Spring::NONE
        } else {
            theme::OMNIBOX_MOTION
        });
    if !editing && state.browser.active_tab().is_some() {
        bar = bar
            .child(crate::ui::sidebar::site_controls(theme, theme::CLOSE_BUTTON).press_scale(1.0));
    }
    if editing {
        let suggestions = state.suggestions();
        bar =
            bar.children(leading(state, theme, reduced))
                .child(editor(state, &suggestions, theme));
        if let Some([x, y, width, height]) = cx.window_layout("horizontal-address-bar") {
            let top = y + height + theme::NAV_GAP;
            overlays.push(
                el().key("address-results-dismiss")
                    .absolute(0.0, crate::ui::bookmarks::top_chrome_height(state))
                    .w_full()
                    .h_full()
                    .a11y_hidden()
                    .on_press_tx(|state: &mut AppState, tx| {
                        state.omnibox.close();
                        tx.focus(crate::ui::viewport::focus_key(&state.browser), false);
                    }),
            );
            if !suggestions.is_empty() || state.address_error.is_some() {
                let available = cx
                    .layout_size("window")
                    .map_or(theme::OMNIBOX_MAX_HEIGHT, |size| size[1] - top)
                    .min(theme::OMNIBOX_MAX_HEIGHT);
                let native_glass = cfg!(elaris_ui = "macos")
                    && theme::glass(&state.settings)
                    && !cx.system_reduced_transparency();
                let mut panel = col()
                    .key("address-suggestions")
                    .absolute(x, top)
                    .w(width)
                    .padding(theme::OMNIBOX_PADDING)
                    .radius(theme::ADDRESS_SUGGESTIONS_RADIUS)
                    .continuous_corners()
                    .fill(theme.overlay_panel)
                    .border(theme::OMNIBOX_BORDER_WIDTH, theme.overlay_border)
                    .shadow(
                        theme::OMNIBOX_SHADOW_Y,
                        theme::OMNIBOX_SHADOW_BLUR,
                        theme.overlay_shadow,
                    )
                    .preserve_focus_on_press(true)
                    .transition(if reduced {
                        Transition::none()
                    } else {
                        Transition::offset(0.0, -theme::TAB_GAP).combined(Transition::opacity())
                    })
                    .child(results(
                        state,
                        &suggestions,
                        theme,
                        available - 2.0 * theme::OMNIBOX_PADDING,
                    ));
                if native_glass {
                    panel =
                        panel.liquid_glass(true, theme.overlay_glass, theme::OMNIBOX_BACKDROP_BLUR);
                }
                overlays.push(if let Some(error) = &state.address_error {
                    panel.child(
                        text(error)
                            .font(type_::LABEL)
                            .color(theme.text_muted)
                            .px(theme::ROW_PADDING),
                    )
                } else {
                    panel
                });
                if native_glass {
                    let radius = theme::ADDRESS_SUGGESTIONS_RADIUS.round() as u32;
                    native_glass_overlays.push((overlays.len() - 1, radius));
                }
            }
        }
    } else {
        let label = address
            .map(elaris_core::address::compact_address)
            .unwrap_or("Search or type a URL");
        let translate = crate::ui::translate::button(state, theme, overlays);
        let star = crate::ui::bookmarks::star(state, theme, overlays);
        // Standing in for the sidebar's launcher, the vertical layout's bar keeps its copy button.
        let copy_link = address
            .filter(|_| !state.horizontal_tabs())
            .map(|url| crate::ui::sidebar::copy_link(state, url, theme, reduced));
        let zoom = crate::ui::sidebar::header::zoom_indicator(state, theme, overlays);
        let activity = state
            .browser
            .active_tab()
            .map(|tab| crate::ui::permission_prompt::address_indicators(tab, theme))
            .unwrap_or_default();
        bar = bar.child(
            row()
                .key("omnibox-launcher")
                .w(0.0)
                .min_w(0.0)
                .grow(1.0)
                .h_full()
                .center_y()
                .role("button")
                .label("Search or type a URL")
                .help(state.status().or(address).unwrap_or("Search or type a URL"))
                .focusable(true)
                .shortcut_hint("cmd+l")
                .press_scale(theme::PRESS_SCALE)
                .on_press_tx(app::open_from_launcher)
                .child(
                    text(label)
                        .font(type_::BODY)
                        .color(if address.is_some() {
                            theme.text
                        } else {
                            theme.text_muted
                        })
                        .single_line()
                        .truncate()
                        .grow(1.0),
                )
                .children(activity)
                .children(translate)
                .children(star)
                .children(copy_link)
                .children(zoom),
        );
    }
    if !editing {
        bar = bar.children(state.browser.active_tab().and_then(|tab| {
            crate::ui::loading_bar::loading_bar(
                "address",
                tab,
                theme::HORIZONTAL_FIELD_RADIUS,
                theme,
                reduced,
            )
        }));
    }
    bar
}
