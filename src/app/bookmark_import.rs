// SPDX-License-Identifier: GPL-3.0-only

//! Bringing bookmarks in from other browsers, and writing them out for them. Reading happens off
//! the UI thread; the result is merged into the shared list when it lands.

use std::cell::OnceCell;
use std::path::PathBuf;

use elaris_bookmark_import::{Import, Source};
use elaris_ui::{FileDialogOptions, Latest, Tx};

use super::AppState;

/// The file types an import accepts and an export writes.
const IMPORT_TYPES: [&str; 5] = ["html", "htm", "json", "plist", ""];
const EXPORT_NAME: &str = "Elaris Bookmarks.html";

/// A read that finished: what was read, and the name its folder takes.
type Loaded = Result<(String, Import), String>;

#[derive(Default)]
pub(crate) struct BookmarkImport {
    work: Latest<Loaded>,
    /// What the read in flight is from, which the page shows while it runs.
    pub(crate) running: Option<String>,
    /// How the last import or export went, kept on the page until the next one.
    pub(crate) status: Option<Status>,
    /// The browsers found on this device, looked for once.
    available: OnceCell<Vec<Source>>,
}

pub(crate) struct Status {
    pub(crate) message: String,
    pub(crate) failed: bool,
}

impl BookmarkImport {
    /// Whether `source` has bookmarks on this device.
    pub(crate) fn is_available(&self, source: Source) -> bool {
        self.available
            .get_or_init(|| {
                Source::ALL
                    .into_iter()
                    .filter(|s| s.is_available())
                    .collect()
            })
            .contains(&source)
    }

    fn finish(&mut self, message: String, failed: bool) {
        self.running = None;
        self.status = Some(Status { message, failed });
    }
}

impl AppState {
    /// Imports `source`'s bookmarks in one step.
    pub(crate) fn import_bookmarks_from(&mut self, source: Source) {
        if self.bookmark_import.running.is_some() {
            return;
        }
        self.bookmark_import.status = None;
        self.bookmark_import.running = Some(source.label().to_owned());
        self.bookmark_import.work.request((), move |()| {
            let import = source.load().map_err(|error| error.to_string())?;
            Ok((source.label().to_owned(), import))
        });
    }

    /// Asks for a bookmarks file, then imports it.
    pub(crate) fn import_bookmarks_from_file(&mut self, tx: &mut Tx) {
        if self.bookmark_import.running.is_some() {
            return;
        }
        let options = FileDialogOptions {
            title: "Import Bookmarks".to_owned(),
            ..Default::default()
        }
        .filter("Bookmarks", &IMPORT_TYPES);
        tx.open_file(options, |state: &mut AppState, result, _| match result {
            Ok(Some(path)) => state.import_bookmark_file(path),
            Ok(None) => {}
            Err(error) => state.bookmark_import.finish(error.to_string(), true),
        });
    }

    fn import_bookmark_file(&mut self, path: PathBuf) {
        let name = path.file_name().map_or_else(
            || "file".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        self.bookmark_import.status = None;
        self.bookmark_import.running = Some(name.clone());
        self.bookmark_import.work.request((), move |()| {
            let import =
                elaris_bookmark_import::read_file(&path).map_err(|error| error.to_string())?;
            Ok((name, import))
        });
    }

    /// Asks where to save the bookmarks, then writes them in the format other browsers import.
    pub(crate) fn export_bookmarks(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Export Bookmarks".to_owned(),
            file_name: Some(EXPORT_NAME.to_owned()),
            ..Default::default()
        }
        .filter("Bookmarks HTML", &["html"]);
        tx.save_file(options, |state: &mut AppState, result, tx| match result {
            Ok(Some(path)) => {
                let html = elaris_bookmark_import::export_html(&state.bookmarks());
                match std::fs::write(&path, html) {
                    Ok(()) => {
                        state.bookmark_import.status = None;
                        state.toasts.show(tx, "Bookmarks exported");
                    }
                    Err(error) => state
                        .bookmark_import
                        .finish(format!("Couldn't save the file: {error}"), true),
                }
            }
            Ok(None) => {}
            Err(error) => state.bookmark_import.finish(error.to_string(), true),
        });
    }

    /// Merges a finished read into the bookmarks. Returns whether anything changed on screen.
    pub(super) fn poll_bookmark_import(&mut self, tx: &mut Tx) -> bool {
        let Some(loaded) = self.bookmark_import.work.take() else {
            return false;
        };
        let (name, import) = match loaded {
            Ok(loaded) => loaded,
            Err(message) => {
                self.bookmark_import.finish(message, true);
                return true;
            }
        };
        let now = super::bookmarks::now();
        let merged = self.change_bookmarks(|bookmarks| {
            elaris_bookmark_import::merge(bookmarks, import, &name, now)
        });
        match merged {
            Some(summary) => {
                self.bookmark_import.status = None;
                self.bookmark_import.running = None;
                let noun = if summary.added == 1 {
                    "bookmark"
                } else {
                    "bookmarks"
                };
                let mut toast = crate::toast::Toast::new(format!(
                    "Imported {} {noun} from {name}",
                    summary.added
                ))
                .icon(&crate::ui::icons::STAR);
                if summary.skipped > 0 {
                    toast = toast.detail(format!("{} already in Elaris", summary.skipped));
                }
                self.toasts.show(tx, toast);
            }
            None => {
                let reason = self.bookmarks.error.take().unwrap_or_default();
                self.bookmark_import
                    .finish(format!("Couldn't import bookmarks. {reason}"), true);
            }
        }
        true
    }
}
