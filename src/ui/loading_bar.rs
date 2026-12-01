//! The page-load progress bar along the bottom edge of the address field: an accent fill that
//! springs to the load's progress, glowing brightest at its leading tip and clipped to the
//! field's shape. Once the load completes it fills the field, then fades away.

use std::f32::consts::FRAC_PI_2;

use rune::{AnimExt, Color, El, Spring, el};

use crate::tab::Tab;
use crate::ui::theme::{self, Theme};

/// The bar for `tab`'s latest load, pinned inside a field of corner `radius`; place it as the
/// field's last child. `None` until the tab has started loading.
pub(in crate::ui) fn loading_bar(
    scope: &str,
    tab: &Tab,
    radius: f32,
    theme: &Theme,
    reduced: bool,
) -> Option<El> {
    let progress = tab.load_progress;
    if progress.value <= 0.0 {
        return None;
    }
    let tip = theme.accent.mix(Color::WHITE, theme::LOADING_TIP_WHITE);
    let line = el()
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(theme::LOADING_LINE_HEIGHT)
        .linear_gradient(
            FRAC_PI_2,
            [
                (0.0, theme.accent.alpha(theme::LOADING_TAIL_ALPHA)),
                (theme::LOADING_TIP_START, theme.accent),
                (1.0, tip),
            ],
        );
    let glow = el()
        .pin(None, None, Some(-theme::LOADING_GLOW_RADIUS[0]), Some(0.0))
        .w(2.0 * theme::LOADING_GLOW_RADIUS[0])
        .h(theme::LOADING_GLOW_RADIUS[1])
        .radial_gradient(
            [0.5, 1.0],
            theme::LOADING_GLOW_RADIUS,
            [
                (0.0, theme.accent.alpha(theme::LOADING_GLOW_ALPHA)),
                (1.0, theme.accent.alpha(0.0)),
            ],
        );
    let fill = el()
        .key(format!(
            "{scope}-fill-{:?}-{}",
            tab.id(),
            progress.generation
        ))
        .pin(Some(0.0), None, None, Some(0.0))
        .w_frac(progress.value)
        .h(theme::LOADING_GLOW_RADIUS[1])
        .token_motion(if reduced {
            Spring::NONE
        } else {
            theme::LOADING_PROGRESS_MOTION
        })
        .opacity(if progress.done() { 0.0 } else { 1.0 })
        .opacity_motion(theme::LOADING_FADE_MOTION.delay(theme::LOADING_FADE_DELAY))
        .child(glow)
        .child(line);
    Some(
        el().key(format!("{scope}-loading"))
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .clip_rounded(radius)
            .continuous_corners()
            .a11y_hidden()
            .child(fill),
    )
}
