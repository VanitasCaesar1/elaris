// SPDX-License-Identifier: GPL-3.0-only

//! The Customize popover's controls: sliders, the colour square and their thumbs, each as wide
//! as the popover's content.

use std::f32::consts::FRAC_PI_2;

use rune::tok::type_;
use rune::{Color, Drag, El, Key, KeyEvent, Phase, Shadow, Tx, col, el, row, text};

use super::{Change, inner_width};
use crate::ui::theme::{self, Theme};
use elaris_core::appearance::BackgroundColor;

/// Every saturation (across) and brightness (up) of the colour's hue.
pub(super) fn square<S: 'static>(
    picked: BackgroundColor,
    pure: Color,
    shown: Color,
    apply: fn(&mut S, Change, &mut Tx),
) -> El {
    let side = inner_width();
    let (hue, saturation, value) = picked.hsv();
    let layer = |key: &'static str| {
        el().key(key)
            .absolute(0.0, 0.0)
            .size(side, side)
            .radius(theme::CUSTOMIZE_SQUARE_RADIUS)
            .continuous_corners()
            .a11y_hidden()
    };
    let at = move |drag: &Drag| {
        let unit = |v: f32, of: f32| {
            if of > 0.0 {
                (v / of).clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        BackgroundColor::from_hsv(hue, unit(drag.x, drag.w), 1.0 - unit(drag.y, drag.h))
    };
    el().key("customize-square")
        .role("slider")
        .label("Saturation and brightness")
        .range_value(f64::from(saturation * 100.0).round(), 0.0, 100.0)
        .a11y_value(format!(
            "Saturation {}%, brightness {}%",
            to_percent(saturation),
            to_percent(value)
        ))
        .size(side, side)
        .radius(theme::CUSTOMIZE_SQUARE_RADIUS)
        .continuous_corners()
        .fill(pure)
        .child(layer("customize-whites").linear_gradient(
            FRAC_PI_2,
            [(0.0, Color::WHITE), (1.0, Color::WHITE.alpha(0.0))],
        ))
        .child(layer("customize-blacks").gradient(Color::BLACK.alpha(0.0), Color::BLACK))
        .child(thumb("customize-square-thumb", shown).absolute(
            saturation * side - theme::CUSTOMIZE_THUMB / 2.0,
            (1.0 - value) * side - theme::CUSTOMIZE_THUMB / 2.0,
        ))
        .focusable(true)
        .on_drag(move |state: &mut S, drag: &mut Drag, tx| {
            if drag.phase == Phase::Move {
                tx.instant();
            }
            apply(state, Change::Color(Some(at(drag))), tx);
        })
        .on_key(move |state: &mut S, event: &KeyEvent, tx| {
            let step = step(event);
            let (ds, dv) = match event.key {
                Key::Left => (-step, 0.0),
                Key::Right => (step, 0.0),
                Key::Up => (0.0, step),
                Key::Down => (0.0, -step),
                _ => return false,
            };
            let color = BackgroundColor::from_hsv(hue, saturation + ds, value + dv);
            apply(state, Change::Color(Some(color)), tx);
            true
        })
}

/// A horizontal slider over `track`, its thumb filled with `fill`; `change` gets the new
/// position from 0 to 1.
pub(super) fn slider<S: 'static>(
    key: &'static str,
    label: &'static str,
    fraction: f32,
    track: El,
    fill: Color,
    change: impl Fn(&mut S, f32, &mut Tx) + Clone + 'static,
) -> El {
    let width = inner_width();
    let thumb_size = theme::CUSTOMIZE_THUMB;
    let travel = width - thumb_size;
    let fraction = fraction.clamp(0.0, 1.0);
    let at = move |drag: &Drag| ((drag.x - thumb_size / 2.0) / travel).clamp(0.0, 1.0);
    let keys = change.clone();
    el().key(key)
        .role("slider")
        .label(label)
        .range_value(f64::from(fraction * 100.0).round(), 0.0, 100.0)
        .size(width, thumb_size)
        .focusable(true)
        .child(
            track
                .key(format!("{key}-track"))
                .absolute(0.0, (thumb_size - theme::CUSTOMIZE_TRACK_HEIGHT) / 2.0)
                .size(width, theme::CUSTOMIZE_TRACK_HEIGHT)
                .radius(theme::CUSTOMIZE_TRACK_HEIGHT / 2.0)
                .a11y_hidden(),
        )
        .child(thumb(&format!("{key}-thumb"), fill).absolute(fraction * travel, 0.0))
        .on_drag(move |state: &mut S, drag: &mut Drag, tx| {
            if drag.phase == Phase::Move {
                tx.instant();
            }
            change(state, at(drag), tx);
        })
        .on_key(move |state: &mut S, event: &KeyEvent, tx| {
            let step = match event.key {
                Key::Left | Key::Down => -step(event),
                Key::Right | Key::Up => step(event),
                _ => return false,
            };
            keys(state, (fraction + step).clamp(0.0, 1.0), tx);
            true
        })
}

/// A slider with its name and value in a row under it.
pub(super) fn labelled(key: &'static str, slider: El, label: &str, value: u8, theme: &Theme) -> El {
    let caption = |key: &'static str, copy: String| {
        text(copy)
            .key(key)
            .font(type_::LABEL)
            .color(theme.text_muted)
            .a11y_hidden()
    };
    col()
        .key(key)
        .w(inner_width())
        .gap(theme::CUSTOMIZE_LABEL_GAP)
        .child(slider)
        .child(
            row()
                .key(format!("{key}-caption"))
                .w_full()
                .h(theme::CUSTOMIZE_LABEL_HEIGHT)
                .px(theme::CUSTOMIZE_LABEL_GAP)
                .center_y()
                .child(caption("label", label.to_owned()))
                .child(el().grow(1.0))
                .child(caption("value", format!("{value}%"))),
        )
}

fn thumb(key: &str, fill: Color) -> El {
    el().key(key.to_owned())
        .size(theme::CUSTOMIZE_THUMB, theme::CUSTOMIZE_THUMB)
        .radius(theme::CUSTOMIZE_THUMB / 2.0)
        .fill(fill)
        .border(
            theme::CUSTOMIZE_THUMB_RING,
            theme::CUSTOMIZE_THUMB_RING_COLOR,
        )
        .box_shadow(Shadow {
            blur: theme::CUSTOMIZE_THUMB_SHADOW_BLUR,
            color: Color::BLACK.alpha(theme::CUSTOMIZE_THUMB_SHADOW_ALPHA),
            ..Shadow::default()
        })
        .a11y_hidden()
}

fn step(event: &KeyEvent) -> f32 {
    if event.mods.shift {
        theme::CUSTOMIZE_BIG_STEP
    } else {
        theme::CUSTOMIZE_STEP
    }
}

pub(super) fn percent(value: u8) -> f32 {
    f32::from(value.min(100)) / 100.0
}

pub(super) fn to_percent(fraction: f32) -> u8 {
    (fraction.clamp(0.0, 1.0) * 100.0).round() as u8
}
