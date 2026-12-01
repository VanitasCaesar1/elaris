// SPDX-License-Identifier: GPL-3.0-only

//! Frosted panels that float over the page and blur it.

use rune::{Color, El, SystemMaterial};

pub(crate) trait Frosted {
    /// With `on`, blurs what Rune draws behind the element by `sigma` and tints it with `tint`;
    /// otherwise the element keeps its own fill.
    fn frosted(self, on: bool, tint: Color, sigma: f32) -> Self;

    /// With `on`, backs the element with Liquid Glass. The native glass sits under Rune's layer,
    /// where it refracts the page's native surface, and the in-window blur replaces whatever Rune
    /// drew under the element, so both blur. Otherwise the element keeps its own fill, which
    /// also shows wherever the glass can't be drawn.
    fn liquid_glass(self, on: bool, sigma: f32) -> Self;
}

impl Frosted for El {
    fn frosted(self, on: bool, tint: Color, sigma: f32) -> Self {
        if on {
            self.backdrop_blur(sigma).fill(tint)
        } else {
            self
        }
    }

    fn liquid_glass(self, on: bool, sigma: f32) -> Self {
        if on {
            self.backdrop_blur(sigma)
                .system_material(SystemMaterial::Glass)
        } else {
            self
        }
    }
}
