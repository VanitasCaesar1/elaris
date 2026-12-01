//! The page-load progress bar along the bottom edge of the address field: an accent fill,
//! glowing brightest at its leading tip and clipped to the field's shape. It grows in from
//! zero, creeps toward each next milestone (quickly, then slower as it nears), breathes at the
//! tip while it waits, and on completion sprints to the end before fading away.

use std::f32::consts::FRAC_PI_2;

use rune::{Anim, AnimExt, Color, El, LoopSpec, el};

use crate::tab::{LoadProgress, Tab};
use crate::ui::theme::{self, Theme};

/// The bar for `tab`'s latest load, pinned inside a field of corner `radius`; place it as the
/// field's last child. `None` until the tab has started loading.
pub(in crate::ui) fn loading_bar(
    scope: &str,
    tab: &Tab,
    radius: f32,
    theme: &Theme,
    reduced: bool,
    lit: bool,
) -> Option<El> {
    let progress = tab.load_progress;
    if progress.value <= 0.0 {
        return None;
    }
    // The line and the tip's glow are pinned to the fill's edge, so they share its curve rather
    // than racing ahead on the commit's default spring.
    let motion = if reduced || progress.resetting {
        Anim::INSTANT
    } else if progress.done() {
        theme::LOADING_FINISH
    } else {
        theme::LOADING_CREEP
    };
    let tip = theme.accent.mix(Color::WHITE, theme::LOADING_TIP_WHITE);
    let line = el()
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(theme::LOADING_LINE_HEIGHT)
        .frame_motion(motion)
        .linear_gradient(
            FRAC_PI_2,
            [
                (0.0, theme.accent.alpha(theme::LOADING_TAIL_ALPHA)),
                (theme::LOADING_TIP_START, theme.accent),
                (1.0, tip),
            ],
        );
    let mut glow = el()
        .pin(None, None, Some(-theme::LOADING_GLOW_RADIUS[0]), Some(0.0))
        .w(2.0 * theme::LOADING_GLOW_RADIUS[0])
        .h(theme::LOADING_GLOW_RADIUS[1])
        .frame_motion(motion)
        .radial_gradient(
            [0.5, 1.0],
            theme::LOADING_GLOW_RADIUS,
            [
                (0.0, theme.accent.alpha(theme::LOADING_GLOW_ALPHA)),
                (1.0, theme.accent.alpha(0.0)),
            ],
        );
    if !reduced && !progress.done() {
        glow = glow.looping(LoopSpec::opacity(
            theme::LOADING_PULSE_PERIOD,
            0.0,
            theme::LOADING_PULSE_LOW,
            1.0,
        ));
    }

    // One fill per tab: a new load draws it empty for a frame, then it grows from there.
    let fill = el()
        .key(format!("{scope}-fill-{:?}", tab.id()))
        .pin(Some(0.0), None, None, Some(0.0))
        .w_frac(if progress.resetting {
            0.0
        } else {
            progress.target()
        })
        .h(theme::LOADING_GLOW_RADIUS[1])
        .frame_motion(motion)
        .opacity(if progress.done() { 0.0 } else { 1.0 })
        .opacity_motion(if progress.done() {
            theme::LOADING_FADE.delay(theme::LOADING_FADE_DELAY)
        } else {
            Anim::INSTANT
        })
        .child(glow)
        .child(line);
    let bar = el()
        .key(format!("{scope}-loading"))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .clip_rounded(radius)
        .continuous_corners()
        .a11y_hidden()
        .child(fill);
    if !lit {
        return Some(bar);
    }
    // The bar is clipped to the field, so its light is a sibling that may spill past the edge.
    Some(
        el().key(format!("{scope}-lit-loading"))
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .a11y_hidden()
            .child(bar)
            .child(light(progress, motion, theme, reduced)),
    )
}

/// A soft wash of the accent colour centred on the bar's tip, following it along the field and
/// fading with it when the load is done: the glow, cast as light onto what surrounds it.
fn light(progress: LoadProgress, motion: Anim, theme: &Theme, reduced: bool) -> El {
    let [radius_x, radius_y] = theme::LOADING_LIGHT_RADIUS;
    let color = theme.accent.mix(Color::WHITE, theme::LOADING_LIGHT_WHITE);
    let mut wash = el()
        .pin(None, None, Some(-radius_x), Some(-radius_y))
        .w(2.0 * radius_x)
        .h(2.0 * radius_y)
        .radial_gradient(
            [0.5, 0.5],
            theme::LOADING_LIGHT_RADIUS,
            [
                (0.0, color.alpha(theme::LOADING_LIGHT_ALPHA)),
                (
                    theme::LOADING_LIGHT_FALLOFF,
                    color.alpha(theme::LOADING_LIGHT_ALPHA * theme::LOADING_LIGHT_SHOULDER),
                ),
                (1.0, color.alpha(0.0)),
            ],
        );
    // The tip's own glow, grown and no longer clipped by the field: it leaks out past its edge.
    let core_radius = theme::LOADING_GLOW_RADIUS.map(|r| r * theme::LOADING_LIGHT_CORE_SCALE);
    let core = el()
        .pin(None, None, Some(-core_radius[0]), Some(-core_radius[1]))
        .w(2.0 * core_radius[0])
        .h(2.0 * core_radius[1])
        .radial_gradient(
            [0.5, 0.5],
            core_radius,
            [
                (
                    0.0,
                    color.alpha(theme::LOADING_GLOW_ALPHA * theme::LOADING_LIGHT_CORE_ALPHA),
                ),
                (1.0, color.alpha(0.0)),
            ],
        );
    if !reduced && !progress.done() {
        wash = wash.looping(LoopSpec::opacity(
            theme::LOADING_PULSE_PERIOD,
            0.0,
            theme::LOADING_PULSE_LOW,
            1.0,
        ));
    }
    el().key("loading-light-tip")
        .pin(Some(0.0), None, None, Some(0.0))
        .w_frac(if progress.resetting {
            0.0
        } else {
            progress.target()
        })
        .h(0.0)
        .frame_motion(motion)
        .opacity(if progress.done() { 0.0 } else { 1.0 })
        .opacity_motion(if progress.done() {
            theme::LOADING_FADE.delay(theme::LOADING_FADE_DELAY)
        } else {
            Anim::INSTANT
        })
        .child(wash)
        .child(core)
}
