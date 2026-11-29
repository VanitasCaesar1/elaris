// SPDX-License-Identifier: GPL-3.0-only

//! The card's hover: a parallax tilt, its layers shifting by depth toward the pointer, under a
//! foil sheen that slides the other way, as a card turned in the light. Rune draws no
//! perspective, so depth comes from parallax, light and shadow. Live values drive it, so the
//! pointer moving rebuilds nothing.

use std::f32::consts::PI;

use elaris_core::passport::card::Card;
use rune::{Color, El, Live, PointerEvent, el};

use super::card::{self, Layer};
use crate::app::AppState;
use crate::ui::theme;

/// How far each layer shifts at the card's edge, in points at the card's base width; nearer
/// layers shift further.
const fn depth(layer: Layer) -> f32 {
    match layer {
        Layer::Art => 3.0,
        Layer::Footer => 4.0,
        Layer::Title => 6.0,
        Layer::Stamps => 8.0,
    }
}
const LIFT: f32 = 1.03;
/// The sheen band's size, and how far it slides at the card's edge, as shares of its width.
const SHEEN_SIZE: f32 = 2.4;
const SHEEN_TRAVEL: f32 = 0.6;
/// The glint's diameter, as a share of the card's width.
const GLINT_SIZE: f32 = 1.2;

/// The pointer over the card, normalised to -1..1 on each axis, and what follows it.
#[derive(Clone)]
pub(crate) struct Tilt {
    /// The pointer, normalised; each layer scales it by its depth when the card is built.
    layers: [Live<[f32; 2]>; 4],
    sheen: Live<[f32; 2]>,
    glint: Live<[f32; 2]>,
    lift: Live<f32>,
    glow: Live<f32>,
    shadow: Live<Color>,
}

impl Default for Tilt {
    fn default() -> Self {
        Self {
            layers: std::array::from_fn(|_| Live::new([0.0; 2])),
            sheen: Live::new([0.0; 2]),
            glint: Live::new([0.0; 2]),
            lift: Live::new(1.0),
            glow: Live::new(0.0),
            shadow: Live::new(Color::TRANSPARENT),
        }
    }
}

const LAYERS: [Layer; 4] = [Layer::Art, Layer::Title, Layer::Stamps, Layer::Footer];

impl Tilt {
    fn follow(&self, pointer: PointerEvent) {
        let unit = |at: f32, size: f32| ((at / size.max(1.0)) * 2.0 - 1.0).clamp(-1.0, 1.0);
        let [x, y] = [unit(pointer.x, pointer.w), unit(pointer.y, pointer.h)];
        let k = pointer.w / card::BASE_WIDTH;
        for (live, layer) in self.layers.iter().zip(LAYERS) {
            live.set([x * depth(layer) * k, y * depth(layer) * k]);
        }
        let travel = pointer.w * SHEEN_TRAVEL;
        self.sheen.set([-x * travel, -y * travel]);
        self.glint.set([pointer.x, pointer.y]);
        self.lift.set(LIFT);
        self.glow.set(1.0);
        let (_, _, alpha) = theme::PASSPORT_SHADOW;
        self.shadow.set(Color::BLACK.alpha(alpha));
    }

    /// Settles the card flat, as when the pointer leaves or the card is swapped out.
    pub(crate) fn rest(&self) {
        for live in &self.layers {
            live.set([0.0; 2]);
        }
        self.sheen.set([0.0; 2]);
        self.lift.set(1.0);
        self.glow.set(0.0);
        self.shadow.set(Color::TRANSPARENT);
    }
}

/// `card` at `width` with the hover tilt and light; pressing it runs `on_press`.
pub(crate) fn tilting(
    tilt: &Tilt,
    card: &Card,
    width: f32,
    fresh: &[&str],
    on_press: fn(&mut AppState),
) -> El {
    let motion = theme::PASSPORT_TILT_MOTION;
    let layered = card::layered(card, width, fresh, |layer, part| {
        let index = LAYERS.iter().position(|l| *l == layer).unwrap_or(0);
        part.live_offset(tilt.layers[index].smooth(motion))
    });
    let (shadow_y, shadow_blur, _) = theme::PASSPORT_SHADOW;
    let follow = tilt.clone();
    let rest = tilt.clone();
    layered
        .child(foil(tilt, width))
        .shadow(shadow_y, shadow_blur, Color::TRANSPARENT)
        .live_shadow(tilt.shadow.smooth(motion))
        .live_scale(tilt.lift.smooth(motion))
        .cursor(rune::Cursor::Pointer)
        .on_press(on_press)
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

/// The light on the card: a diagonal foil band and a glint under the pointer.
fn foil(tilt: &Tilt, width: f32) -> El {
    let motion = theme::PASSPORT_TILT_MOTION;
    let height = width * card::ASPECT;
    let color = |hex: &str, alpha: f32| {
        rune::color::hex(hex)
            .expect("Passport sheen colours are valid hex")
            .alpha(alpha)
    };
    let stops = theme::PASSPORT_SHEEN.map(|(at, hex, alpha)| (at, color(hex, alpha)));
    let band = width * SHEEN_SIZE;
    let sheen = el()
        .size(band, band)
        .linear_gradient(3.0 * PI / 4.0, stops)
        .offset((width - band) / 2.0, (height - band) / 2.0)
        .live_offset(tilt.sheen.smooth(motion));
    let glint_size = width * GLINT_SIZE;
    let glint = el()
        .size(glint_size, glint_size)
        .radius(glint_size / 2.0)
        .radial_gradient(
            [0.5, 0.5],
            [glint_size / 2.0, glint_size / 2.0],
            [
                (0.0, Color::WHITE.alpha(theme::PASSPORT_GLINT_ALPHA)),
                (1.0, Color::WHITE.alpha(0.0)),
            ],
        )
        .offset(-glint_size / 2.0, -glint_size / 2.0)
        .live_offset(tilt.glint.smooth(motion));
    el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .clip_rounded(card::corner(width))
        .live_opacity(tilt.glow.smooth(motion))
        .a11y_hidden()
        .child(sheen.absolute(0.0, 0.0))
        .child(glint.absolute(0.0, 0.0))
}
