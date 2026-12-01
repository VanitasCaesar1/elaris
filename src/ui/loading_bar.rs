//! The page-load indicator along the bottom edge of the address field: an accent comet that
//! sweeps across, glowing brightest at its leading tip and clipped to the field's shape.

use std::f32::consts::FRAC_PI_2;

use rune::{Color, El, LoopSpec, el};

use crate::ui::theme::{self, Theme};

/// The comet, pinned inside a field of corner `radius`; place it as the field's last child.
pub(in crate::ui) fn loading_bar(key: &str, radius: f32, theme: &Theme, reduced: bool) -> El {
    let tip = theme.accent.mix(Color::WHITE, theme::LOADING_TIP_WHITE);
    let line = el()
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(theme::LOADING_LINE_HEIGHT)
        .linear_gradient(
            FRAC_PI_2,
            [
                (0.0, theme.accent.alpha(0.0)),
                (0.7, theme.accent),
                (1.0, tip),
            ],
        );
    let mut comet = el()
        .key(format!("{key}-comet"))
        .pin(Some(0.0), None, None, Some(0.0))
        .w_frac(theme::LOADING_COMET_WIDTH)
        .h(theme::LOADING_GLOW_HEIGHT)
        .radial_gradient(
            [1.0, 1.0],
            theme::LOADING_GLOW_RADIUS,
            [
                (0.0, theme.accent.alpha(theme::LOADING_GLOW_ALPHA)),
                (1.0, theme.accent.alpha(0.0)),
            ],
        )
        .child(line);
    if !reduced {
        // Slide offsets are in multiples of the comet's width: start fully left, end fully right.
        comet = comet.looping(LoopSpec::slide(
            theme::ADDRESS_LOADING_PERIOD,
            [-1.0, 0.0],
            [1.0 / theme::LOADING_COMET_WIDTH, 0.0],
        ));
    }
    el().key(key.to_owned())
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .clip_rounded(radius)
        .continuous_corners()
        .a11y_hidden()
        .child(comet)
}
