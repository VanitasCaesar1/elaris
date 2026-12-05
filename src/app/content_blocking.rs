// SPDX-License-Identifier: GPL-3.0-only

//! User-authored content-blocker subscriptions and rules.

use std::path::Path;

use elaris_core::settings::SettingsChange;
use elaris_ui::{FileDialogOptions, TextEdit, Tx};

use super::AppState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dialog {
    Subscription,
    CustomRules,
}

impl AppState {
    pub(crate) fn open_content_blocker_subscription(&mut self) {
        self.content_blocking_url = TextEdit::default();
        self.content_blocking_error = None;
        self.content_blocking_dialog = Some(Dialog::Subscription);
    }

    pub(crate) fn open_custom_content_blocker_rules(&mut self) {
        self.custom_content_blocker_filters =
            TextEdit::new(self.settings.content_blocking.custom_filters.clone());
        self.content_blocking_error = None;
        self.content_blocking_dialog = Some(Dialog::CustomRules);
    }

    pub(crate) fn close_content_blocking_dialog(&mut self) {
        self.content_blocking_dialog = None;
        self.content_blocking_error = None;
    }

    pub(crate) fn add_content_blocker_subscription(&mut self, tx: &mut Tx) {
        let url = self.content_blocking_url.text.trim();
        if url.contains('\0')
            || elaris_core::permissions::PermissionStore::origin(url).is_none()
            || url.chars().any(char::is_whitespace)
        {
            self.content_blocking_error =
                Some("Enter a valid HTTP or HTTPS filter URL.".to_owned());
            return;
        }

        self.browser
            .send_engine(crate::engine::Command::AddContentBlockerSubscription(
                url.to_owned(),
            ));
        self.content_blocking_dialog = None;
        self.content_blocking_error = None;
        self.toasts.show(tx, "Filter subscription added");
    }

    pub(crate) fn open_content_blocker_file(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Choose Filter List".to_owned(),
            ..Default::default()
        };
        tx.open_file(options, |state: &mut AppState, result, tx| match result {
            Ok(Some(path)) => {
                match read_filter_file(&path) {
                    Ok(contents) => {
                        let name = path
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .filter(|name| !name.is_empty())
                            .unwrap_or_else(|| "Custom filter list".to_owned());
                        state.browser.send_engine(
                            crate::engine::Command::ImportContentBlockerList { name, contents },
                        );
                        state.toasts.show(tx, "Filter list imported");
                    }
                    Err(error) => state.toasts.show(tx, error),
                }
            }
            Ok(None) => {}
            Err(error) => state
                .toasts
                .show(tx, format!("Could not open the filter list: {error}")),
        });
    }

    pub(crate) fn save_custom_content_blocker_rules(&mut self, tx: &mut Tx) {
        let filters = self.custom_content_blocker_filters.text.clone();
        if filters.len() > elaris_core::settings::MAX_CUSTOM_CONTENT_BLOCKER_FILTERS_BYTES {
            self.content_blocking_error = Some("Custom filters must not exceed 4 MiB.".to_owned());
            return;
        }
        if filters.contains('\0') {
            self.content_blocking_error =
                Some("Custom filters cannot contain a NUL character.".to_owned());
            return;
        }
        if self.settings.content_blocking.custom_filters == filters {
            self.content_blocking_dialog = None;
            self.content_blocking_error = None;
            return;
        }

        self.settings.content_blocking.custom_filters = filters.clone();
        self.save_setting(SettingsChange::ContentBlockingCustomFilters(
            filters.clone(),
        ));
        self.browser
            .send_engine(crate::engine::Command::SetCustomContentBlockerFilters(
                filters,
            ));
        self.content_blocking_dialog = None;
        self.content_blocking_error = None;
        self.toasts.show(tx, "Custom filters saved");
    }
}

fn read_filter_file(path: &Path) -> Result<String, String> {
    let metadata =
        std::fs::metadata(path).map_err(|error| format!("Could not read filter list: {error}"))?;
    if metadata.len() > elaris_core::settings::MAX_CONTENT_BLOCKER_LIST_BYTES {
        return Err("Filter lists must not exceed 64 MiB".to_owned());
    }
    let contents = std::fs::read_to_string(path)
        .map_err(|error| format!("Could not read filter list as UTF-8: {error}"))?;
    if contents.len() as u64 > elaris_core::settings::MAX_CONTENT_BLOCKER_LIST_BYTES {
        return Err("Filter lists must not exceed 64 MiB".to_owned());
    }
    if contents.contains('\0') {
        return Err("Filter lists cannot contain a NUL character".to_owned());
    }
    Ok(contents)
}
