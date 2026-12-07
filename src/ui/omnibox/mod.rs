// SPDX-License-Identifier: GPL-3.0-only

//! The shared omnibox: a centred panel for the sidebar layout and an in-place address bar for the
//! toolbar, both drawing the same editor and suggestions.

use elaris_core::internal::{InternalPage, InternalRoute};

mod address_bar;
mod editor;
mod panel;
mod results;

pub(in crate::ui) use address_bar::{address_bar, editing};
pub(crate) use panel::view;
pub(in crate::ui) use panel::{
    centered_native_glass_scrim, centered_scrim, scrim, surface, surface_with_glass,
};

/// The address shown in the launcher, if this tab has one to display.
pub(in crate::ui) fn display_address(tab: Option<&crate::tab::Tab>) -> Option<&str> {
    let tab = tab?;
    let is_new_tab = matches!(
        tab.internal.as_ref(),
        Some(InternalRoute::Page(InternalPage::NewTab))
    );
    (!is_new_tab && !tab.url.is_empty() && tab.url != "about:blank").then_some(&tab.url)
}
