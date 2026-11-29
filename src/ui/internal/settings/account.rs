// SPDX-License-Identifier: GPL-3.0-only

use rune::{
    El, col, el, row, text,
    tok::{space, type_},
};
use rune_kit::{Button, ButtonVariant};

use crate::account::Status;
use crate::app::AppState;

use super::{PageContext, section};

pub(super) fn sections(cx: &mut PageContext) -> Vec<El> {
    let body = |value: String| {
        text(value)
            .font(type_::BODY)
            .color(cx.theme.text_muted)
            .wrap()
    };
    let Some(account) = &cx.state.account else {
        let message = if cx.state.browser.private {
            "Open a regular window to manage your account."
        } else {
            "Account sign-in is unavailable in this build."
        };
        return vec![section(
            "Your Elaris account",
            cx.theme,
            [body(message.into())],
        )];
    };
    let view = account.view();
    let mut rows = Vec::new();
    if let Some(profile) = &view.profile {
        let name = if profile.name.trim().is_empty() {
            &profile.email
        } else {
            &profile.name
        };
        let initials: String = name
            .split_whitespace()
            .take(2)
            .filter_map(|word| word.chars().next())
            .flat_map(char::to_uppercase)
            .collect();
        rows.push(
            row()
                .gap(space::S3)
                .center_y()
                .child(
                    el().size(space::S6, space::S6)
                        .center()
                        .radius(crate::ui::theme::PAGE_GROUP_RADIUS)
                        .fill(cx.theme.accent.alpha(0.12))
                        .a11y_hidden()
                        .child(text(initials).font(type_::BODY).color(cx.theme.accent)),
                )
                .child(
                    col()
                        .min_w(0.0)
                        .child(
                            text(name.clone())
                                .font(type_::BODY)
                                .color(cx.theme.text)
                                .wrap(),
                        )
                        .child(body(profile.email.clone())),
                ),
        );

        rows.push(body(
            match view.status {
                Status::SignedIn => "Connected",
                _ => "Offline · Showing saved account information",
            }
            .into(),
        ));
        let local = cx.state.local_passport_id();
        let linked = profile.passport_id.as_deref() == Some(local.as_str());
        rows.push(body(
            if linked {
                "This Passport is linked"
            } else if view.status == Status::SignedIn && !profile.passport_link_available {
                "Passport linking is currently unavailable"
            } else {
                "This Passport is unlinked"
            }
            .into(),
        ));
        if view.status == Status::SignedIn
            && profile.passport_link_available
            && !linked
            && cx.state.passport_editable()
        {
            rows.push(
                row().child(
                    Button::new(if view.linking {
                        "Linking…"
                    } else {
                        "Link this Passport"
                    })
                    .disabled(view.linking)
                    .variant(ButtonVariant::Neutral)
                    .on_press_tx(|state: &mut AppState, _| {
                        if state.passport_editable()
                            && let Some(account) = &state.account
                        {
                            account.link(state.local_passport_id().as_str().into());
                        }
                    })
                    .build(&cx.kit),
                ),
            );
        }
        rows.push(
            row().child(
                Button::new("Manage account")
                    .variant(ButtonVariant::Neutral)
                    .on_press_tx(|state: &mut AppState, tx| {
                        if let Some(account) = &state.account {
                            let _ = tx.open_url(account.manage_url());
                        }
                    })
                    .build(&cx.kit),
            ),
        );
    } else {
        rows.push(body(
            "An optional Elaris account lets you link your Passport.".into(),
        ));
    }
    if let Some(message) = view.message {
        rows.push(body(message.into()));
    }
    let action = match view.status {
        Status::Restoring | Status::SigningOut => {
            rows.push(body(
                if view.status == Status::Restoring {
                    "Checking for a saved session…"
                } else {
                    "Signing out…"
                }
                .into(),
            ));
            return vec![section("Your Elaris account", cx.theme, rows)];
        }
        Status::SigningIn => {
            rows.push(body("Continue in your system browser.".into()));
            Button::new("Cancel sign-in")
                .variant(ButtonVariant::Neutral)
                .on_press_tx(|state: &mut AppState, _| {
                    if let Some(account) = &state.account {
                        account.cancel();
                    }
                })
        }
        Status::SignedIn | Status::Offline => sign_out("Sign out"),
        Status::SignedOut if view.cleanup_required => sign_out("Retry sign-out"),
        Status::SignedOut | Status::Reauthenticate => Button::new("Sign in to Elaris")
            .variant(ButtonVariant::Submit)
            .on_press_tx(|state: &mut AppState, _| {
                if let Some(account) = &state.account {
                    account.sign_in();
                }
            }),
    };
    rows.push(row().child(action.build(&cx.kit)));
    vec![section("Your Elaris account", cx.theme, rows)]
}

fn sign_out(label: &'static str) -> Button {
    Button::new(label)
        .variant(ButtonVariant::Neutral)
        .on_press_tx(|state: &mut AppState, _| {
            if let Some(account) = &state.account {
                account.sign_out();
            }
        })
}
