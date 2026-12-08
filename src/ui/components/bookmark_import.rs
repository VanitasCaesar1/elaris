// SPDX-License-Identifier: GPL-3.0-only

//! The pieces of the bookmark import offer, shared by Settings and any first-run screen: one
//! control per browser, and the line saying how the last attempt went.

use elaris_bookmark_import::Source;
use elaris_ui::tok::type_;
use elaris_ui::{El, text};
use elaris_ui_kit::{Button, ButtonVariant};

use crate::app::AppState;
use crate::ui::internal::PageContext;

/// What trails a browser's row: a one-click import, "Importing…" while it reads, or a note that
/// the browser isn't here.
pub(crate) fn source_control(cx: &PageContext, source: Source) -> El {
    let note = |label: &str| {
        text(label.to_owned())
            .font(type_::LABEL)
            .color(cx.theme.text_muted)
    };
    let import = &cx.state.bookmark_import;
    if import.running.as_deref() == Some(source.label()) {
        note("Importing…")
    } else if import.is_available(source) {
        Button::new("Import")
            .variant(ButtonVariant::Neutral)
            .on_press(move |state: &mut AppState| state.import_bookmarks_from(source))
            .build(&cx.kit)
            .key(format!("bookmark-import-{}", source.label()))
    } else {
        note("Nothing to import")
    }
}

/// How the last import or export failed, when it did.
pub(crate) fn failure(cx: &PageContext) -> Option<El> {
    let status = cx.state.bookmark_import.status.as_ref()?;
    status.failed.then(|| {
        text(status.message.clone())
            .font(type_::BODY)
            .color(cx.theme.danger)
            .wrap()
            .key("bookmark-import-error")
    })
}
