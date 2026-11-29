// SPDX-License-Identifier: GPL-3.0-only

//! The Site Control Centre: [`content`] is the panel. Linux hosts it as a Rune popover below the
//! URL bar ([`view`]); macOS hosts it in a native popover (`platform::macos::site_controls`).

mod content;
#[cfg(not(elaris_ui = "macos"))]
mod view;

pub(crate) use content::{Panel, content, settle_site_action};
#[cfg(not(elaris_ui = "macos"))]
pub(crate) use view::view;

use rune::{Key, KeyEvent};

use crate::app::AppState;
use crate::site_controls::SiteControlsPage;

/// Escape steps back to the main page, then closes the controls.
pub(crate) fn escape(state: &mut AppState, event: &KeyEvent) -> bool {
    if event.key != Key::Escape || !state.site_permissions_open {
        return false;
    }
    if state.site_controls_page == SiteControlsPage::Main {
        state.site_permissions_open = false;
    } else {
        state.site_controls_page = SiteControlsPage::Main;
    }
    true
}
