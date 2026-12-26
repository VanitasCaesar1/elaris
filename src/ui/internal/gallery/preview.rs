// SPDX-License-Identifier: GPL-3.0-only

use super::{Gallery, PALETTES, SCENES, SKIES};
use crate::ui::theme;
use elaris_ui::{
    Color, El, col, el, text,
    tok::{space, type_},
};
use std::f32::consts::{FRAC_PI_2, PI};

fn tint(hex: &str) -> Color {
    elaris_ui::color::hex(hex).unwrap_or(Color::WHITE)
}

fn layer() -> El {
    el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .a11y_hidden()
}

fn hill(center: [f32; 2], radius: [f32; 2], ink: Color) -> El {
    layer().radial_gradient(
        center,
        radius,
        [(0.0, ink), (0.99, ink), (1.0, Color::TRANSPARENT)],
    )
}

pub(super) fn view(g: &Gallery, width: f32, compact: bool) -> El {
    let [night, haze, horizon, sun] = [
        ["#302958", "#bb5874", "#ffac6e", "#fff2be"],
        ["#0b3658", "#137a97", "#73e4cd", "#d5fff6"],
        ["#242058", "#855bc9", "#ff9cc0", "#ffecf8"],
    ][g.palette]
        .map(tint);
    let height = if compact { 132.0 } else { 164.0 };
    let light = g.light / 100.0;
    let top = [night.mix(haze, 0.24), haze.mix(sun, 0.22), night][g.sky];
    let base = tint("#101128");
    let sky = base.mix(top, light);
    let glow = night.mix(horizon, light);
    let x = if compact { 0.8 } else { 0.76 };
    let y = [0.50, 0.32, 0.59][g.sky];
    let center = [x, y];
    let radius = (16.0 + light * 24.0) * (height / 164.0);
    let disc = horizon.mix(sun, light);
    let mut scene = col()
        .key("gallery-preview")
        .w_full()
        .h(height)
        .clip_rounded(theme::PAGE_GROUP_RADIUS)
        .radius(theme::PAGE_GROUP_RADIUS)
        .linear_gradient(
            PI,
            [
                (0.0, sky),
                (0.53, night.mix(haze, light)),
                (0.74, glow),
                (1.0, night),
            ],
        )
        .child(layer().radial_gradient(
            center,
            [240.0, 128.0],
            [
                (0.0, disc.alpha(light)),
                (0.44, horizon.alpha(light * 0.56)),
                (1.0, Color::TRANSPARENT),
            ],
        ));
    if g.stars {
        scene = scene.children((0..g.count).map(|i| {
            let x = (i * 71 + 37) % 263;
            let y = (i * 29 + 15) % 56;
            let d = if i % 4 == 0 { 2.5 } else { 1.5 };
            el().pin(None, Some(y as f32), Some(x as f32 + 14.0), None)
                .size(d, d)
                .radius(d)
                .fill(sun.alpha(0.8))
                .a11y_hidden()
        }));
    }
    scene = scene.child(layer().radial_gradient(
        center,
        radius,
        [(0.0, disc), (0.97, disc), (1.0, Color::TRANSPARENT)],
    ));
    if g.scene != 1 {
        let water = el()
            .pin(Some(0.0), Some(height * 0.71), Some(0.0), Some(0.0))
            .gradient(night.mix(glow, 0.48), night)
            .child(layer().radial_gradient(
                [x, 0.0],
                [70.0, 55.0],
                [(0.0, disc.alpha(0.85)), (1.0, Color::TRANSPARENT)],
            ))
            .children((0..8).map(|i| {
                let w = 0.08 + 0.018 * ((i * 7) % 5) as f32;
                el().pin(Some(0.0), Some(4.0 + i as f32 * 4.5), Some(0.0), None)
                    .h(1.0)
                    .linear_gradient(
                        FRAC_PI_2,
                        [
                            (x - w, Color::TRANSPARENT),
                            (x, sun.alpha(0.75)),
                            (x + w, Color::TRANSPARENT),
                        ],
                    )
            }));
        scene = scene.child(water);
    }
    if g.scene != 2 {
        scene = scene
            .child(hill(
                [0.36, 1.18],
                [width * 0.33, height * 0.56],
                night.mix(haze, 0.4),
            ))
            .child(hill(
                [1.1, 1.24],
                [width * 0.25, height * 0.65],
                night.mix(base, 0.18),
            ))
            .child(hill(
                [0.0, 1.38],
                [width * 0.54, height * 0.89],
                night.mix(base, 0.4),
            ));
    }
    let details = format!(
        "{}  ·  {}  ·  {}",
        PALETTES[g.palette], SCENES[g.scene], SKIES[g.sky]
    );
    scene
        .child(layer().linear_gradient(
            FRAC_PI_2,
            [
                (0.0, base.alpha(0.82)),
                (0.36, base.alpha(0.48)),
                (0.7, Color::TRANSPARENT),
            ],
        ))
        .child(
            col()
                .w_frac(0.7)
                .h_full()
                .justify_center()
                .gap(space::S1)
                .px(if compact {
                    space::S3
                } else {
                    theme::PAGE_SECTION_GAP
                })
                .child(
                    text(g.title())
                        .font(if compact {
                            theme::PAGE_CATEGORY_TITLE
                        } else {
                            theme::PAGE_TITLE
                        })
                        .key("gallery-title")
                        .truncate()
                        .color(Color::WHITE),
                )
                .child(
                    text(details)
                        .font(type_::BODY)
                        .wrap()
                        .color(Color::WHITE.alpha(0.9)),
                ),
        )
}
