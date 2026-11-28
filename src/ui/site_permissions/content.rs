// SPDX-License-Identifier: GPL-3.0-only

use rune::tok::type_;
use rune::{El, PointerPress, Spring, Transition, Tx, el, icon, row, text};

use crate::app::{self, AppState};
use crate::platform::haptics::{self, Haptic};
use crate::site_controls::{SiteControlAction, SiteControlPresentation, SiteControlsPage};
use crate::ui::components::controls;
use crate::ui::components::rule::hairline;
use crate::ui::icons;
use crate::ui::site_control_style as design;
use crate::ui::theme::{self, Theme};
use elaris_core::permissions::{AutoplayPolicy, PermissionKind, PermissionState};

use super::menus::permission_label;

pub(super) fn popover(
    state: &AppState,
    theme: &Theme,
    presentation: &SiteControlPresentation,
    reduced_motion: bool,
) -> El {
    let page_transition = if reduced_motion {
        Transition::none()
    } else {
        Transition::opacity()
    };
    let shell = rune::col()
        .key("site-controls-popover")
        .w(design::WIDTH)
        .padding(design::PADDING)
        .gap(0.0)
        .radius(design::OUTER_RADIUS)
        .continuous_corners()
        .fill(theme.overlay_panel)
        .border(1.0, theme.overlay_border)
        .shadow(
            theme::MENU_SHADOW_Y,
            theme::MENU_SHADOW_BLUR,
            theme.overlay_shadow,
        )
        .transition(theme::overlay_reveal(reduced_motion))
        .token_motion(if reduced_motion {
            Spring::NONE
        } else {
            theme::OMNIBOX_MOTION
        });

    if state.site_controls_page == SiteControlsPage::Security {
        return shell.child(
            security_page(theme, presentation)
                .key("site-controls-security-page")
                .transition(page_transition),
        );
    }

    let mut main = rune::col()
        .key("site-controls-main-page")
        .w_full()
        .gap(0.0)
        .transition(page_transition);
    main = main.child(action_tiles(state, presentation, theme, reduced_motion));

    if presentation.origin.is_none() {
        let message = if presentation.url.is_some() {
            "Elaris pages do not use website permissions."
        } else {
            "Open a website to manage its permissions."
        };
        return shell.child(main.child(note(message, theme).mt(design::SECTION_GAP)));
    }

    main = main.child(
        row()
            .key("site-controls-heading")
            .h(design::CAPTION_HEIGHT)
            .px(design::INSET)
            .mt(design::SECTION_GAP / 2.0)
            .center_y()
            .child(
                text("Permissions")
                    .font(design::CAPTION)
                    .color(theme.text_muted)
                    .role("heading"),
            ),
    );
    if presentation.permissions_ready {
        for (kind, permission) in presentation.permissions {
            if !presentation.private || crate::engine::PRIVATE_PERMISSION_KINDS.contains(&kind) {
                main = main.child(permission_row(theme, kind, permission).mb(design::ROW_GAP));
            }
        }
    } else {
        main = main.child(note(
            "Private permissions are available when the page is ready.",
            theme,
        ));
    }
    if !presentation.private {
        main = main.child(autoplay_row(theme, presentation));
    }
    main = main
        .child(separator(theme).my(design::SECTION_GAP / 2.0))
        .child(site_footer(theme, presentation));
    shell.child(main)
}

/// The site's host and connection status at the bottom of its controls.
fn site_footer(theme: &Theme, presentation: &SiteControlPresentation) -> El {
    let (status, glyph) = connection(presentation);
    row()
        .key("site-controls-footer")
        .w_full()
        .h(design::HEADER_HEIGHT)
        .center_y()
        .child(
            row()
                .key("site-security-chip")
                .h_full()
                .grow(1.0)
                .min_w(0.0)
                .px(design::INSET)
                .gap(design::ICON_GAP)
                .center_y()
                .radius(design::INNER_RADIUS)
                .hover(theme.hover)
                .press(theme.press)
                .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
                .label(format!("{}, {status}", hostname(presentation)))
                .help("Show connection security details")
                .help_side(rune::Side::Top)
                .role("button")
                .focusable(true)
                .child(icon(glyph, design::ROW_GLYPH).color(theme.icon))
                .child(title_stack(hostname(presentation), status, theme))
                .child(icon(&icons::CHEVRON_RIGHT, 11.0).color(theme.text_muted))
                .on_press(|state: &mut AppState| {
                    state.site_controls_page = SiteControlsPage::Security;
                    state.site_overflow_open = false;
                }),
        )
}

fn security_page(theme: &Theme, presentation: &SiteControlPresentation) -> El {
    let (status, glyph) = connection(presentation);
    let description = if presentation.https_scheme {
        "Your information, such as passwords and payment details, is encrypted when sent to this site."
    } else {
        "Avoid sending passwords or payment information to this site."
    };
    let header = row()
        .key("site-security-header")
        .w_full()
        .h(design::HEADER_HEIGHT)
        .gap(design::ROW_GAP)
        .center_y()
        .child(
            controls::icon_button(
                "site-security-back",
                "Back to site settings",
                &icons::BACK,
                theme::ICON_BUTTON,
                theme,
            )
            .on_press(|state: &mut AppState| {
                state.site_controls_page = SiteControlsPage::Main;
            }),
        )
        .child(title_stack("Security", hostname(presentation), theme).px(design::ROW_GAP))
        .child(
            controls::icon_button(
                "site-security-close",
                "Close site controls",
                &icons::CLOSE,
                theme::ICON_BUTTON,
                theme,
            )
            .on_press(|state: &mut AppState| {
                state.site_permissions_open = false;
                state.site_controls_page = SiteControlsPage::Main;
            }),
        );

    rune::col()
        .w_full()
        .gap(0.0)
        .child(header)
        .child(separator(theme).my(design::SECTION_GAP / 2.0))
        .child(
            row()
                .key("site-security-status")
                .w_full()
                .px(design::INSET)
                .py(design::SECTION_GAP)
                .gap(design::ICON_GAP)
                .items_start()
                .child(icon(glyph, design::ROW_GLYPH).color(theme.icon))
                .child(
                    rune::col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(design::ROW_GAP * 2.0)
                        .child(text(status).font(design::TITLE).color(theme.text))
                        .child(
                            text(description)
                                .font(design::SUBTITLE.lh(16.0))
                                .color(theme.text_muted)
                                .wrap(),
                        ),
                ),
        )
}

/// A bold line above a muted one, truncated to the space beside them.
fn title_stack(title: &str, subtitle: &str, theme: &Theme) -> El {
    rune::col()
        .grow(1.0)
        .min_w(0.0)
        .gap(design::ROW_GAP)
        .child(
            text(title.to_owned())
                .font(design::TITLE)
                .color(theme.text)
                .single_line()
                .truncate(),
        )
        .child(
            text(subtitle.to_owned())
                .font(design::SUBTITLE)
                .color(theme.text_muted)
                .single_line()
                .truncate(),
        )
}

fn note(message: &str, theme: &Theme) -> El {
    text(message.to_owned())
        .w_full()
        .font(type_::BODY.lh(18.0))
        .color(theme.text_muted)
        .wrap()
        .px(design::INSET)
        .py(design::SECTION_GAP / 2.0)
}

fn hostname(presentation: &SiteControlPresentation) -> &str {
    presentation
        .origin
        .as_deref()
        .and_then(|origin| origin.rsplit("//").next())
        .unwrap_or("This site")
}

fn connection(presentation: &SiteControlPresentation) -> (&'static str, &'static rune::Icon) {
    if presentation.https_scheme {
        ("Connection is secure", &icons::LOCK)
    } else {
        ("Connection is not secure", &icons::INFO)
    }
}

fn action_tiles(
    state: &AppState,
    presentation: &SiteControlPresentation,
    theme: &Theme,
    reduced: bool,
) -> El {
    let mut actions = row()
        .key("site-control-actions")
        .w_full()
        .gap(design::ACTION_GAP);
    let has_overflow = presentation.origin.is_some();
    let action_count = SiteControlAction::ALL.len();
    let button_count = action_count + usize::from(has_overflow);
    let overflow_width = if has_overflow {
        theme::ICON_BUTTON
    } else {
        0.0
    };
    let action_width = (design::WIDTH
        - design::PADDING * 2.0
        - design::ACTION_GAP * (button_count - 1) as f32
        - overflow_width)
        / action_count as f32;
    for action in SiteControlAction::ALL {
        let confirmed = state
            .site_action_done
            .is_some_and(|(done, _)| done == action);
        let glyph = match action {
            SiteControlAction::CopyUrl => controls::confirm_glyph(
                "site-action-copy",
                &icons::COPY,
                design::GLYPH,
                confirmed,
                theme,
                reduced,
            ),
            SiteControlAction::DuplicateTab => {
                icon(&icons::DUPLICATE, design::GLYPH).color(theme.text)
            }
            SiteControlAction::Reload => icon(&icons::RELOAD, design::GLYPH).color(theme.text),
            SiteControlAction::Settings => {
                icon(&icons::SITE_CONTROLS, design::GLYPH).color(theme.text)
            }
        };
        let url = presentation.url.clone();
        let tab = presentation.tab;
        let tile = el()
            .key(format!("site-action-{}", action as usize))
            .w(action_width)
            .h(design::ACTION_HEIGHT)
            .center()
            .radius(design::INNER_RADIUS)
            .fill(theme.overlay_control)
            .hover(theme.overlay_control_hover)
            .press(theme.press)
            .press_scale(theme::PRESS_SCALE)
            .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
            .label(action.label())
            .help(if confirmed {
                action.confirmation().unwrap_or(action.label())
            } else {
                action.label()
            })
            .help_side(rune::Side::Right)
            .help_open(confirmed)
            .role("button")
            .focusable(true)
            .child(glyph)
            .on_press_tx(move |state: &mut AppState, tx: &mut Tx| {
                match action {
                    SiteControlAction::CopyUrl => {
                        if let Some(url) = url.as_deref() {
                            state.toasts.copy_url(tx, url);
                        }
                    }
                    SiteControlAction::Reload => {
                        if let Some(tab) = tab {
                            state.browser.reload(tab);
                        }
                    }
                    SiteControlAction::DuplicateTab => {
                        if let Some(tab) = tab {
                            state.duplicate(tab);
                        }
                    }
                    SiteControlAction::Settings => app::open_settings(state, tx),
                }
                if action.confirmation().is_some() {
                    haptics::play(Haptic::Tap);
                    state.site_action_done = Some((action, tx.clock() + theme::COPY_LINK_CONFIRM));
                    tx.wake_after(std::time::Duration::from_secs_f64(theme::COPY_LINK_CONFIRM));
                }
                tx.animated();
            });
        actions = actions.child(tile);
    }
    if has_overflow {
        actions = actions.child(
            controls::icon_button_style(
                "site-controls-overflow",
                "More site actions",
                &icons::MORE,
                theme::ICON_BUTTON,
                theme,
            )
            .hover(theme.overlay_control_hover)
            .role("button")
            .focusable(true)
            .on_press(|state: &mut AppState| state.site_overflow_open = true)
            .on_layout_tx(|state: &mut AppState, rect, tx| {
                state.site_overflow_anchor = Some(PointerPress {
                    x: rect[0] + rect[2] / 2.0,
                    y: rect[1] + rect[3] / 2.0,
                });
                tx.live_only();
            }),
        );
    }
    actions
}

/// Returns the action tiles to their glyphs once their confirmation has shown long enough.
pub(crate) fn settle_site_action(state: &mut AppState, clock: f64) -> bool {
    match state.site_action_done {
        Some((_, until)) if clock >= until => {
            state.site_action_done = None;
            true
        }
        _ => false,
    }
}

fn permission_row(theme: &Theme, kind: PermissionKind, permission: PermissionState) -> El {
    let glyph = match kind {
        PermissionKind::Microphone => &icons::MICROPHONE,
        PermissionKind::Camera => &icons::CAMERA,
        PermissionKind::Location => &icons::LOCATION,
        PermissionKind::Notifications => &icons::NOTIFICATIONS,
    };
    setting_row(
        theme,
        format!("site-permission-{}", kind.key()),
        glyph,
        kind.label(),
        permission_label(permission),
        permission == PermissionState::Allow,
    )
    .help("Choose Ask, Allow or Block")
    .help_side(rune::Side::Right)
    .on_press(move |state: &mut AppState| state.permission_menu = Some(kind))
    .on_layout_tx(move |state: &mut AppState, rect, tx| {
        state.permission_row_anchors[kind.index()] = Some(rect);
        tx.live_only();
    })
}

fn autoplay_row(theme: &Theme, presentation: &SiteControlPresentation) -> El {
    let policy = presentation
        .autoplay
        .unwrap_or(presentation.autoplay_default);
    let label = match presentation.autoplay {
        Some(policy) => policy.label().to_owned(),
        None => format!("{} (default)", presentation.autoplay_default.label()),
    };
    setting_row(
        theme,
        "site-autoplay".to_owned(),
        &icons::AUTOPLAY,
        "Autoplay",
        &label,
        policy == AutoplayPolicy::Allow,
    )
    .help("Choose whether this site may start media on its own")
    .help_side(rune::Side::Right)
    .on_press(|state: &mut AppState| state.autoplay_menu_open = true)
    .on_layout_tx(|state: &mut AppState, rect, tx| {
        state.autoplay_row_anchor = Some(rect);
        tx.live_only();
    })
}

/// A site setting row: an icon, its name and current value, and a cue that it can be changed.
fn setting_row(
    theme: &Theme,
    key: String,
    glyph: &'static rune::Icon,
    title: &str,
    label: &str,
    active: bool,
) -> El {
    let glyph_color = if active { theme.accent } else { theme.icon };
    row()
        .key(key)
        .w_full()
        .h(design::ROW_HEIGHT)
        .px(design::INSET)
        .gap(design::ICON_GAP)
        .center_y()
        .radius(design::INNER_RADIUS)
        .hover(theme.hover)
        .press(theme.press)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .child(icon(glyph, design::ROW_GLYPH).color(glyph_color))
        .child(
            rune::col()
                .grow(1.0)
                .min_w(0.0)
                .gap(design::ROW_GAP)
                .child(
                    text(title.to_owned())
                        .font(design::ROW_TITLE)
                        .color(theme.text),
                )
                .child(
                    text(label.to_owned())
                        .font(design::SUBTITLE)
                        .color(theme.text_muted)
                        .single_line()
                        .truncate(),
                ),
        )
        .child(icon(&icons::CHEVRON_RIGHT, 11.0).color(theme.text_muted))
        .role("button")
        .label(format!("{title}, {label}"))
        .focusable(true)
}

fn separator(theme: &Theme) -> El {
    hairline(theme.overlay_border).key("site-controls-separator")
}
