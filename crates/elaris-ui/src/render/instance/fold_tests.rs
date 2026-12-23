use bytemuck::Zeroable;

use super::MOST_SHAPES;
use crate::render::{
    Blend, Instance, KIND_BACKDROP_BLUR, KIND_EFFECT, KIND_GLYPH, KIND_IMAGE, KIND_LAYER, KIND_RECT, LAYER_SHADER_PARAM,
    LETTER, LayerSpec, NO_CLIP, end_layer, pack_fade,
};

const LIST: [f32; 4] = [0.0, 0.0, 400.0, 300.0];

fn draw(kind: f32, rect: [f32; 4]) -> Instance {
    Instance { rect, fill: [1.0; 4], params: [0.0, kind, 0.0, 1.0], clip: NO_CLIP, ..Instance::zeroed() }
}

fn icon(x: f32, y: f32, side: f32) -> Instance {
    draw(KIND_GLYPH, [x, y, side, side])
}

fn letter(x: f32, y: f32, w: f32, h: f32) -> Instance {
    Instance { radii: [0.0, LETTER, 0.0, 0.0], ..draw(KIND_GLYPH, [x, y, w, h]) }
}

/// A line of `count` letters 8 px wide from `x`, each sharing 1.5 px with the one before it.
fn line(x: f32, y: f32, count: usize) -> Vec<Instance> {
    (0..count).map(|k| Instance { radii: [0.0, if k == 0 { 0.0 } else { LETTER }, 0.0, 0.0], ..letter(x + 6.5 * k as f32, y, 8.0, 10.0) }).collect()
}

fn scope(opacity: f32) -> Instance {
    Instance::begin_layer(LIST, LIST, LayerSpec { opacity, ..Default::default() })
}

/// What a scope of `draws` ends as, marks and all, after an unrelated draw.
fn ended(scope: Instance, draws: &[Instance], several: bool) -> Vec<Instance> {
    let before = draw(KIND_RECT, [0.0, 0.0, 400.0, 300.0]);
    let mut list = vec![before, scope];
    list.extend_from_slice(draws);
    let mut marks: Vec<u32> = (0..list.len() as u32).collect();
    end_layer(&mut list, &mut [], &mut marks, 1, 0, several);
    assert_eq!(marks.len(), list.len(), "one mark a record");
    assert_eq!(bytemuck::bytes_of(&list[0]), bytemuck::bytes_of(&before), "what came before stays");
    if list.len() == draws.len() + 1 {
        assert_eq!(marks[1..], (2..draws.len() as u32 + 2).collect::<Vec<_>>(), "each draw keeps its mark");
    }
    list.split_off(1)
}

fn folds(draws: &[Instance]) -> bool {
    let list = ended(scope(0.5), draws, true);
    let folded = list.len() == draws.len();
    assert!(folded || list.len() == draws.len() + 2, "folded whole or not at all");
    if !folded {
        assert_eq!(bytemuck::cast_slice::<Instance, u8>(&list[1..=draws.len()]), bytemuck::cast_slice::<Instance, u8>(draws), "a kept layer's draws are untouched");
    }
    folded
}

#[test]
fn draws_apart_take_the_opacity_and_clip_of_their_scope() {
    let fade = pack_fade([0.0, 12.0, 0.0, 12.0], LIST, LIST);
    let mut group = scope(0.5);
    group.fade = fade;
    let mut draws = vec![draw(KIND_IMAGE, [8.0, 9.0, 16.0, 16.0]), icon(200.0, 9.0, 16.0)];
    draws.extend(line(32.0, 12.0, 12));
    let list = ended(group, &draws, true);
    assert_eq!(list.len(), draws.len());
    for (now, was) in list.iter().zip(&draws) {
        let mut want = Instance { clip: LIST, fade, ..*was };
        want.scale_opacity(0.5);
        assert_eq!(bytemuck::bytes_of(now), bytemuck::bytes_of(&want));
    }

    assert_eq!(ended(group, &draws, false).len(), draws.len() + 2, "only where the painter allows several");
}

#[test]
fn draws_that_meet_keep_their_layer() {
    let label = line(32.0, 12.0, 12);
    let over = |under: Instance| [vec![under], label.clone()].concat();
    assert!(!folds(&over(draw(KIND_RECT, [0.0, 0.0, 220.0, 34.0]))), "a row's own fill");
    assert!(!folds(&[icon(8.0, 9.0, 16.0), icon(18.0, 19.0, 8.0)]), "a badge on an icon's corner");
    assert!(!folds(&[draw(KIND_RECT, [0.0, 0.0, 10.0, 10.0]), draw(KIND_RECT, [10.0, 0.0, 10.0, 10.0])]), "soft edges that share a pixel");
    assert!(folds(&[draw(KIND_RECT, [0.0, 0.0, 10.0, 10.0]), draw(KIND_RECT, [14.0, 0.0, 10.0, 10.0])]));
    // The icons sit where two letters would: no layer for letters, one for icons.
    assert!(folds(&line(32.0, 12.0, 2)));
    assert!(!folds(&line(32.0, 12.0, 2).into_iter().map(|q| Instance { radii: [0.0; 4], ..q }).collect::<Vec<_>>()));
}

#[test]
fn text_over_text_keeps_its_layer_and_text_beside_text_does_not() {
    let both = |second: Vec<Instance>| [line(32.0, 12.0, 6), second].concat();
    assert!(!folds(&both(line(32.0, 12.0, 6))), "a label crossfading into another");
    assert!(!folds(&both(line(36.0, 15.0, 9))), "one a little lower");
    assert!(!folds(&[letter(32.0, 12.0, 8.0, 10.0), letter(33.0, 12.0, 8.0, 10.0)]), "one letter over another");
    assert!(folds(&both(line(32.0, 26.0, 9))), "a second line");
    assert!(folds(&both(line(300.0, 18.0, 4))), "a figure at the row's end, level with neither");

    // A title, a note under it and a figure between the two lines, at the end of the row.
    let row = [line(32.0, 8.0, 6), line(32.0, 24.0, 20), line(300.0, 16.0, 4)].concat();
    assert!(folds(&row));

    // An accent drawn as a glyph of its own above its letter, and the next letter.
    assert!(folds(&[letter(32.0, 14.0, 8.0, 8.0), letter(34.0, 11.0, 4.0, 3.5), letter(39.0, 14.0, 8.0, 8.0)]));

    // Letters drawn from their outlines are letters too.
    let outline = |x: f32| Instance { radii: [x, 20.0, 1.0, 1.0], ..draw(KIND_GLYPH, [x, 12.0, 8.0, 10.0]) };
    assert!(!folds(&[outline(32.0), outline(38.5), outline(45.0)]));
}

#[test]
fn a_scope_that_does_more_than_fade_keeps_its_layer() {
    let draws = [icon(8.0, 9.0, 16.0), icon(40.0, 9.0, 16.0)];
    let kept = |scope: Instance| ended(scope, &draws, true).len() == draws.len() + 2;
    let spec = LayerSpec { opacity: 0.5, ..Default::default() };
    assert!(!kept(scope(0.5)));
    assert!(!kept(Instance::begin_layer(LIST, NO_CLIP, spec)));
    assert!(kept(Instance::begin_layer(LIST, LIST, LayerSpec { blur: 4.0, ..spec })), "blur");
    assert!(kept(Instance::begin_layer(LIST, LIST, LayerSpec { blend: Blend::PlusLighter, ..spec })), "dissolve");
    assert!(kept(Instance::begin_layer(LIST, LIST, LayerSpec { clip_radius: 8.0, ..spec })), "rounded clip");
    assert!(kept(scope(0.5).turned(0.3, [20.0, 20.0])), "turn");
    assert!(kept(Instance { radii: [20.0, 20.0, 6.0, 0.0], ..scope(0.5) }), "hole");
    for composite in [1.0, LAYER_SHADER_PARAM] {
        let mut marker = scope(0.5);
        marker.params[3] = composite;
        assert!(kept(marker), "cached or shaded: {composite}");
    }
}

#[test]
fn draws_a_record_cannot_fade_or_clip_keep_their_layer() {
    let first = icon(8.0, 9.0, 16.0);
    for kind in [KIND_EFFECT, KIND_BACKDROP_BLUR, 99.0] {
        assert!(!folds(&[first, draw(kind, [40.0, 9.0, 16.0, 16.0])]), "kind {kind}");
    }
    let inner = [first, scope(0.5), icon(40.0, 9.0, 16.0), Instance::end_layer()];
    assert_eq!(inner[1].params[1], KIND_LAYER);
    assert!(!folds(&inner), "a layer inside");

    // A draw holds one clip: its own stays where the scope has none to add.
    let own = [80.0, 0.0, 90.0, 40.0];
    let cut = Instance { clip: own, ..icon(80.0, 9.0, 16.0) };
    assert!(!folds(&[first, cut]));
    let open = Instance::begin_layer(LIST, NO_CLIP, LayerSpec { opacity: 0.5, ..Default::default() });
    let list = ended(open, &[first, cut], true);
    assert_eq!((list.len(), list[0].clip, list[1].clip), (2, NO_CLIP, own));

    // What its clip leaves nothing of can't meet anything.
    let gone = Instance { clip: [0.0; 4], ..first };
    assert_eq!(ended(open, &[first, gone], true).len(), 2);
}

#[test]
fn a_group_of_many_shapes_keeps_its_layer() {
    let shapes = |count: usize| (0..count).map(|k| icon(20.0 * k as f32, 9.0, 16.0)).collect::<Vec<_>>();
    assert!(folds(&shapes(MOST_SHAPES)));
    assert!(!folds(&shapes(MOST_SHAPES + 1)));
    // However long, a line is one of them.
    assert!(folds(&line(0.0, 40.0, 200)));
}

#[test]
fn fold_review_small_letters_on_a_big_one_meet_it() {
    // The boxes of a 56 px "8" and of a 9 px "new" printed on it, in device pixels.
    let first = |q: Instance| Instance { radii: [0.0; 4], ..q };
    assert!(!folds(&[first(letter(0.0, 0.0, 33.0, 43.0)), first(letter(10.0, 15.0, 6.0, 6.0)), letter(15.5, 15.0, 6.0, 6.0)]));
}

#[test]
fn fold_review_a_letter_half_over_another_text_meets_it() {
    let first = |q: Instance| Instance { radii: [0.0; 4], ..q };
    assert!(!folds(&[first(letter(32.0, 12.0, 8.0, 10.0)), first(letter(32.0, 17.0, 8.0, 10.0))]));
}
