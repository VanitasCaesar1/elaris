// SPDX-License-Identifier: GPL-3.0-only

//! Frosted panels that float over the page and blur it.

use rune::{Color, El};

/// What lies behind a frosted panel, which decides how it can blur it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Beneath {
    /// Rune's own drawing, such as internal pages and the sidebar: Rune blurs it itself.
    Rune,
    /// Pages in native layers of their own, which Rune's drawing can't see: on macOS, Liquid
    /// Glass sits above them and refracts them in place.
    NativePages,
}

impl Beneath {
    pub(crate) fn of(browser: &crate::browser::Browser) -> Self {
        if browser.pages_in_native_layers() {
            Self::NativePages
        } else {
            Self::Rune
        }
    }
}

pub(crate) trait Frosted {
    /// With `on`, backs the element with a blur of what lies `beneath` it, tinted with `tint`;
    /// the element's own fill stays wherever the blur can't show. Liquid Glass needs a
    /// see-through window; Rune's blur uses `sigma`.
    fn frosted(self, on: bool, beneath: Beneath, tint: Color, sigma: f32) -> Self;
}

impl Frosted for El {
    fn frosted(self, on: bool, beneath: Beneath, tint: Color, sigma: f32) -> Self {
        if !on {
            return self;
        }
        // Liquid Glass sits under Rune's drawing, so it only sees native layers.
        if cfg!(elaris_ui = "macos") && beneath == Beneath::NativePages {
            return self.system_material(rune::SystemMaterial::StyledGlass(
                rune::GlassLook::new().tint(tint),
            ));
        }
        self.backdrop_blur(sigma).fill(tint)
    }
}
