// SPDX-License-Identifier: GPL-3.0-only

//! Frosted panels that float over the page and blur it.

use rune::{Color, El};

pub(crate) trait Frosted {
    /// With `on`, blurs what Rune draws behind the element by `sigma` and tints it with `tint`;
    /// otherwise the element keeps its own fill.
    fn frosted(self, on: bool, tint: Color, sigma: f32) -> Self;
}

impl Frosted for El {
    fn frosted(self, on: bool, tint: Color, sigma: f32) -> Self {
        if on {
            self.backdrop_blur(sigma).fill(tint)
        } else {
            self
        }
    }
}
