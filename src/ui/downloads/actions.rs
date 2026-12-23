// SPDX-License-Identifier: GPL-3.0-only

//! What can be done with a download, as the buttons of its row in the panel and on the page, and
//! as the keys that stand for them.

use elaris_core::downloads::{Download, DownloadId, Status};
use elaris_ui::{El, Icon, Tx, row};

use crate::app::AppState;
use crate::ui::components::{controls, row_keys};
use crate::ui::icons;
use crate::ui::theme::{self, Theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Resume,
    Pause,
    Cancel,
    Open,
    Reveal,
    Retry,
    Remove,
}

impl Action {
    /// What a row offers for `download`, in the order of its buttons.
    pub(crate) fn of(download: &Download) -> &'static [Self] {
        match download.status {
            Status::Paused => &[Self::Resume, Self::Cancel],
            Status::Pending | Status::Downloading if download.can_resume => {
                &[Self::Pause, Self::Cancel]
            }
            Status::Pending | Status::Downloading => &[Self::Cancel],
            Status::Completed => &[Self::Open, Self::Reveal, Self::Remove],
            // A private download can't be tried again.
            Status::Failed | Status::Cancelled if download.private => &[Self::Remove],
            Status::Failed | Status::Cancelled => &[Self::Retry, Self::Remove],
            _ => &[],
        }
    }

    /// What Return does with `download`: opens it, continues it or tries it again.
    pub(crate) fn on_return(download: &Download) -> Option<Self> {
        let first = Self::of(download).first().copied();
        first.filter(|action| matches!(action, Self::Open | Self::Resume | Self::Retry))
    }

    /// What Delete does with `download`: cancels it, or takes it off the list.
    pub(crate) fn on_delete(download: &Download) -> Option<Self> {
        Self::of(download).last().copied()
    }

    fn label(self) -> &'static str {
        match self {
            Self::Resume => "Resume download",
            Self::Pause => "Pause download",
            Self::Cancel => "Cancel download",
            Self::Open => "Open file",
            Self::Reveal => "Reveal in file manager",
            Self::Retry => "Retry download",
            Self::Remove => "Remove from list",
        }
    }

    fn glyph(self) -> &'static Icon {
        match self {
            Self::Resume => &icons::RESUME,
            Self::Pause => &icons::PAUSE,
            Self::Cancel | Self::Remove => &icons::CLOSE,
            Self::Open => &icons::OPEN,
            Self::Reveal => &icons::FOLDER,
            Self::Retry => &icons::RELOAD,
        }
    }

    /// The key of this button in the row of download `id` on the page. The panel and the sidebar's
    /// shelf can show the same download beside it, with keys of their own.
    pub(crate) fn page_key(self, id: DownloadId) -> String {
        format!("{}-{}", super::page_row_key(id), self.label())
    }

    pub(crate) fn run(self, state: &mut AppState, id: DownloadId, tx: &mut Tx) {
        let browser = &mut state.browser;
        let _ = match self {
            Self::Resume => browser.resume_download(id),
            Self::Pause => browser.pause_download(id),
            Self::Cancel => browser.cancel_download(id),
            Self::Open => browser.open_download(id),
            Self::Reveal => browser.reveal_download(id),
            Self::Retry => browser.retry_download(id).map(|retried| {
                // On the page, the keyboard stays with the download as it starts over in a new row.
                if tx.focus_within(&super::page_row_key(id)) {
                    row_keys::focus(tx, super::page_row_key(retried));
                }
            }),
            Self::Remove => browser.remove_download(id).map(|()| {
                state.toasts.show(tx, "Download removed from list");
            }),
        };
    }

    fn button(self, state: &AppState, id: DownloadId, key: String, theme: &Theme) -> El {
        let button = controls::icon_button_style(
            &key,
            self.label(),
            self.glyph(),
            theme::DOWNLOAD_ACTION,
            theme,
        )
        .on_press_tx(move |state: &mut AppState, tx| self.run(state, id, tx));
        super::hoverable(button, state, key, theme)
    }
}

/// The buttons of `download`'s row, `on_page` or in the panel and the sidebar's shelf.
pub(super) fn buttons(state: &AppState, download: &Download, theme: &Theme, on_page: bool) -> El {
    let id = download.id;
    let buttons = Action::of(download).iter().map(|&action| {
        if on_page {
            // The arrows go on to these from the row, which is the list's Tab stop.
            action
                .button(state, id, action.page_key(id), theme)
                .tab_index(-1)
        } else {
            let key = format!("download-action-{}-{}", id.get(), action.label());
            action.button(state, id, key, theme)
        }
    });
    row()
        .key(format!("download-actions-{}", id.get()))
        .gap(2.0)
        .children(buttons)
}
