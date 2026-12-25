// SPDX-License-Identifier: GPL-3.0-only

use elaris_ui::tok::type_;
use elaris_ui::{Color, Cx, Drag, El, Key, KeyEvent, Phase, Shadow, Tx, col, el, row, text};

use crate::ui::theme::{self, Theme};

pub(super) fn slider<S: 'static>(
    cx: &mut Cx<S>,
    theme: &Theme,
    key: &'static str,
    label: &'static str,
    value: u8,
    track: El,
    change: impl Fn(&mut S, u8, &mut Tx) + Copy + 'static,
) -> El {
    let thumb_size = theme::CUSTOMIZE_THUMB;
    let fraction = f32::from(value.min(100)) / 100.0;
    let at = move |drag: &Drag| {
        ((drag.x - thumb_size / 2.0) / (drag.w - thumb_size).max(1.0)).clamp(0.0, 1.0)
    };
    // The thumb travels the width less its own: spacers sized by fractions of that run.
    let thumb_track = el()
        .pin(Some(0.0), Some(0.0), Some(thumb_size), Some(0.0))
        .child(
            row()
                .w_full()
                .child(el().w_frac(fraction))
                .child(thumb(&format!("{key}-thumb"), theme.overlay_panel)),
        );
    let fallback = el()
        .w_full()
        .h(thumb_size)
        .child(
            track
                .key(format!("{key}-track"))
                .pin(
                    Some(0.0),
                    Some((thumb_size - theme::CUSTOMIZE_TRACK_HEIGHT) / 2.0),
                    Some(0.0),
                    None,
                )
                .h(theme::CUSTOMIZE_TRACK_HEIGHT)
                .radius(theme::CUSTOMIZE_TRACK_HEIGHT / 2.0)
                .a11y_hidden(),
        )
        .child(thumb_track)
        .on_drag(move |state: &mut S, drag: &mut Drag, tx| {
            if drag.phase == Phase::Move {
                tx.instant();
            }
            change(state, to_percent(at(drag)), tx);
        })
        .on_key(move |state: &mut S, event: &KeyEvent, tx| {
            let step = match event.key {
                Key::Left | Key::Down => -step(event),
                Key::Right | Key::Up => step(event),
                _ => return false,
            };
            change(state, to_percent(fraction + step), tx);
            true
        });
    crate::ui::components::controls::percent_slider(cx, theme, key, label, value, fallback, change)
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
        .w_full()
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

fn to_percent(fraction: f32) -> u8 {
    (fraction.clamp(0.0, 1.0) * 100.0).round() as u8
}
