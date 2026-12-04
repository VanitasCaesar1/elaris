// SPDX-License-Identifier: GPL-3.0-only

//! Native About status and sidebar entry point for application updates.

use elaris_ui::tok::type_;
use elaris_ui::{El, text};
use elaris_ui_kit::Progress;
use elaris_updater::{Failure, State};

use crate::ui::components::widgets;
use crate::ui::internal::PageContext;
use crate::ui::theme::Theme;

pub(crate) fn section(cx: &PageContext) -> El {
    let state = state();
    let title = status(state);
    let mut rows = vec![
        text(format!("Release channel · {}", env!("ELARIS_CHANNEL")))
            .font(type_::LABEL)
            .color(cx.theme.text_muted)
            .wrap(),
        text(title).font(type_::BODY).color(cx.theme.text).wrap(),
    ];
    let release = match state {
        State::Available(release)
        | State::Verifying(release)
        | State::Ready(release)
        | State::Downloading { release, .. } => Some(release),
        _ => None,
    };
    if let Some(release) = release {
        rows.push(
            text(format!("{} · {}", release.version, release.notes))
                .font(type_::BODY)
                .color(cx.theme.text_muted)
                .wrap(),
        );
    }
    if let State::Downloading { bytes, release } = state {
        let fraction = release
            .size
            .filter(|size| *size != 0)
            .map(|size| *bytes as f32 / size as f32);
        rows.push(if let Some(fraction) = fraction {
            Progress::new(Some(fraction))
                .label(title)
                .show_value()
                .build(&cx.kit)
        } else {
            text("Download size unavailable")
                .font(type_::LABEL)
                .color(cx.theme.text_muted)
        });
    }
    widgets::section(
        "about-updates",
        "Software updates",
        cx.theme,
        widgets::rows(cx.theme, rows),
    )
}

pub(crate) fn indicator(theme: &Theme) -> Option<El> {
    let state = state();
    if !matches!(
        state,
        State::Available(_)
            | State::Downloading { .. }
            | State::Verifying(_)
            | State::Ready(_)
            | State::Failed(Failure::Installation | Failure::ReadOnly)
    ) {
        return None;
    }
    Some(
        crate::ui::components::controls::icon_button(
            "sidebar-update",
            status(state),
            &crate::ui::icons::CHEVRON_UP,
            crate::ui::theme::ICON_BUTTON,
            theme,
        )
        .on_press_tx(|state: &mut crate::app::AppState, tx| {
            crate::app::open_settings(state, tx);
            state.page_category = Some(crate::ui::internal::SETTINGS_ABOUT);
        }),
    )
}

fn status(state: &State) -> &'static str {
    match state {
        State::Unsupported => "Automatic updates are unavailable in this build",
        State::Idle => "Check for updates",
        State::Checking => "Checking for updates",
        State::UpToDate => "Elaris is up to date",
        State::Available(_) => "Update available",
        State::Downloading { .. } => "Downloading update",
        State::Verifying(_) => "Verifying update",
        State::Ready(_) => "Ready to restart",
        State::Installing => "Installing update",
        State::Failed(Failure::Check) => "Unable to check for updates",
        State::Failed(Failure::Download) => "Download interrupted",
        State::Failed(Failure::Verification) => "Update verification failed",
        State::Failed(Failure::Installation) => "Installation could not be completed",
        State::Failed(Failure::ReadOnly) => "Installation location is read-only",
    }
}

#[cfg(not(all(feature = "update-preview", debug_assertions)))]
fn state() -> &'static State {
    &State::Unsupported
}

#[cfg(all(feature = "update-preview", debug_assertions))]
fn state() -> &'static State {
    use elaris_updater::{Channel, Release};
    use std::sync::OnceLock;

    static PREVIEW: OnceLock<State> = OnceLock::new();
    PREVIEW.get_or_init(|| {
        let release = Release {
            version: "0.1.0-alpha.6".parse().expect("valid preview version"),
            channel: Channel::Alpha,
            notes: "Preview release with browser stability improvements.".into(),
            size: Some(100),
        };
        match std::env::var("ELARIS_UPDATE_PREVIEW").as_deref() {
            Ok("available") => State::Available(release),
            Ok("downloading") => State::Downloading { release, bytes: 45 },
            Ok("verifying") => State::Verifying(release),
            Ok("ready") => State::Ready(release),
            Ok("failed") => State::Failed(Failure::Installation),
            Ok("read-only") => State::Failed(Failure::ReadOnly),
            Ok("up-to-date") => State::UpToDate,
            _ => State::Unsupported,
        }
    })
}
