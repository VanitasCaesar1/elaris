// SPDX-License-Identifier: GPL-3.0-only

//! Frosted panels that float over the page and blur it.

use rune::{Color, El};

pub(crate) trait Frosted {
    /// Backs the element with a blur of whatever lies behind it, tinted with `tint`.
    ///
    /// On macOS the page is a native layer outside Rune's drawing, so Rune's own backdrop blur
    /// can't see it; Liquid Glass sits above native layers and blurs the page in place. Elsewhere
    /// Rune draws the page, and blurs it with `sigma`.
    fn frosted(self, tint: Color, sigma: f32) -> Self;
}

impl Frosted for El {
    fn frosted(self, tint: Color, sigma: f32) -> Self {
        #[cfg(elaris_ui = "macos")]
        {
            let _ = sigma;
            self.system_material(rune::SystemMaterial::StyledGlass(
                rune::GlassLook::new().tint(tint),
            ))
        }
        #[cfg(not(elaris_ui = "macos"))]
        {
            self.backdrop_blur(sigma).fill(tint)
        }
    }
}
