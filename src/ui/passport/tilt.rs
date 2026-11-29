// SPDX-License-Identifier: GPL-3.0-only

//! The card's hover: it lifts, leans toward the pointer and catches a light that follows it.
//! Live values drive it, so the pointer moving rebuilds nothing.

use rune::{Color, El, Live, PointerEvent, el};

use super::card;
use crate::app::AppState;
use crate::ui::theme;

/// The lean at the card's side edges, in radians.
const MAX_LEAN: f32 = 0.035;
const LIFT: f32 = 1.025;
/// The light's diameter, as a share of the card's width.
const LIGHT_SIZE: f32 = 1.4;
const LIGHT_ALPHA: f32 = 0.3;

/// Where the pointer last was over the card, shared with the view that draws it.
#[derive(Clone)]
pub(crate) struct Tilt {
    lean: Live<f32>,
    lift: Live<f32>,
    light: Live<[f32; 2]>,
    glow: Live<f32>,
}

impl Default for Tilt {
    fn default() -> Self {
        Self {
            lean: Live::new(0.0),
            lift: Live::new(1.0),
            light: Live::new([0.0; 2]),
            glow: Live::new(0.0),
        }
    }
}

impl Tilt {
    fn follow(&self, pointer: PointerEvent) {
        let across = (pointer.x / pointer.w.max(1.0)).clamp(0.0, 1.0) - 0.5;
        self.lean.set(across * 2.0 * MAX_LEAN);
        self.lift.set(LIFT);
        self.light.set([pointer.x, pointer.y]);
        self.glow.set(1.0);
    }

    /// Settles the card flat, as when the pointer leaves or the card is swapped out.
    pub(crate) fn rest(&self) {
        self.lean.set(0.0);
        self.lift.set(1.0);
        self.glow.set(0.0);
    }
}

/// `card`, drawn at `width`, with the hover tilt and light.
pub(crate) fn tilting(tilt: &Tilt, card: El, width: f32) -> El {
    let motion = theme::PASSPORT_TILT_MOTION;
    let light = width * LIGHT_SIZE;
    let shine = el()
        .size(light, light)
        .radius(light / 2.0)
        .radial_gradient(
            [0.5, 0.5],
            [light / 2.0, light / 2.0],
            [
                (0.0, Color::WHITE.alpha(LIGHT_ALPHA)),
                (1.0, Color::WHITE.alpha(0.0)),
            ],
        )
        .offset(-light / 2.0, -light / 2.0)
        .live_offset(tilt.light.smooth(motion));
    let glare = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .clip_rounded(card::corner(width))
        .live_opacity(tilt.glow.smooth(motion))
        .a11y_hidden()
        .child(shine);
    let follow = tilt.clone();
    let rest = tilt.clone();
    card.child(glare)
        .live_rotation(tilt.lean.smooth(motion))
        .live_scale(tilt.lift.smooth(motion))
        .on_pointer_move_local(move |_: &mut AppState, pointer, tx| {
            follow.follow(pointer);
            tx.live_only();
        })
        .on_hover_change(move |_: &mut AppState, inside, tx| {
            if !inside {
                rest.rest();
            }
            tx.live_only();
        })
}
