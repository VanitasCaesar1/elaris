//! Scratch probes: a glyph page recycled in the middle of a frame.

use super::*;

// ---- Glyph masks, when a page of them is recycled in the middle of a frame ----

/// Square drawings whose masks are their whole canvas: two that fill pages, and one for rows.
static FILL_A: crate::Icon =
    crate::Icon { name: "probe-fill-a", view: 16.0, body: r#"<rect x="0" y="0" width="16" height="16" fill="currentColor"/>"# };
static FILL_B: crate::Icon =
    crate::Icon { name: "probe-fill-b", view: 16.0, body: r#"<rect x="0" y="0" width="16" height="16" fill="currentColor"/>"# };
static BADGE: crate::Icon =
    crate::Icon { name: "probe-badge", view: 16.0, body: r#"<rect x="0" y="0" width="16" height="16" fill="currentColor"/>"# };

/// The rows above the ones on screen, which get a badge while they are out of view.
const ABOVE: usize = 12;

#[derive(Clone)]
struct Titles {
    picture: Option<Pixels>,
    head: &'static str,
    badges: bool,
}

fn titles(s: &Titles, _: &mut Cx<Titles>) -> El {
    let rows = (0..60).map(|i| {
        let mark = el().size(16.0, 16.0);
        let mark = match &s.picture {
            Some(px) => mark.pixels(px),
            None => mark.fill(grey(0.5)),
        };
        let mut r = row().key(format!("t{i}")).w_full().h(if i < ABOVE { 74.0 } else { 28.0 }).gap(6.0).center_y();
        if s.badges && i < ABOVE {
            r = r.child(crate::icon(&BADGE, 60.0 + i as f32).color(Color::WHITE));
        }
        r.child(mark).child(text(format!("tab number {i}")).font(TextStyle::new(13.0, 400.0)).color(Color::WHITE))
    });
    col()
        .w_full()
        .h_full()
        .fill(Color::BLACK)
        .child(text(s.head).key("head").h(24.0).font(TextStyle::new(17.0, 600.0)).color(Color::WHITE))
        .child(col().key("list").w_full().h(376.0).scroll(ScrollSpec { stick_bottom: false }).children(rows))
}

fn drawn_pixels<S: 'static>(rt: &Runtime<S>, w: u32, h: u32) -> Vec<u8> {
    use crate::render::cpu_boot::{self, Scene, Target};
    let core = rt.core();
    let mut px = vec![0u8; (w * h * 4) as usize];
    let scene = Scene::new(&core.instances, &core.text.atlas, &core.images, (w, h), [0.0, 0.0, 0.0, 1.0]);
    cpu_boot::paint(&scene, &mut Target::new(&mut px, w, h), 1).expect("the CPU paints it");
    px
}

/// The list scrolls up to a row with a mask that no page has room for, before anything in this
/// frame has drawn from the page the rows below draw from.
fn check_recycled(picture: bool) {
    let picture = picture.then(|| Pixels::from_rgba(8, 8, solid(8, 8, [120, 40, 200, 255])));
    let with = picture.is_some();
    let mut three = Three::new(Titles { picture, head: "", badges: false }, titles, (300.0, 400.0), 1.0);
    // Counts what a copy would get wrong, so the pictures below are compared as well.
    three.strict.core_mut().paint.keep.allow_check_mismatch = true;
    three.frame(0.0);
    three.frame(DT);
    three.each(|rt| rt.wheel(150.0, 200.0, -(ABOVE as f32 * 74.0 + 28.0)));
    three.frame(DT);
    three.each(|rt| rt.update(|s, _| s.badges = true));
    three.frame(DT);
    let began = three.fresh.core().text.atlas.resets();
    // The titles' letters are the first page's first. Fill it until a second one opens.
    three.each(|rt| {
        let ts = &mut rt.core_mut().text;
        assert_eq!((ts.atlas.page_count(), ts.atlas.resets()), (1, began), "the badges are out of view");
        for px in (900..1001).rev() {
            if ts.atlas.page_count() > 1 { break; }
            assert!(ts.icon_quad(&FILL_A, px, [0.0, 0.0]).is_some());
        }
    });
    // The heading's letters are the second page's, which is then filled too.
    three.each(|rt| rt.update(|s, _| s.head = "HEADQWXZ"));
    three.frame(DT);
    three.each(|rt| {
        let ts = &mut rt.core_mut().text;
        for px in [1000, 990] { assert!(ts.icon_quad(&FILL_B, px, [0.0, 0.0]).is_some()); }
        assert_eq!((ts.atlas.page_count(), ts.atlas.resets()), (2, began));
        assert!(ts.atlas.page_rows(0) > 1990 && ts.atlas.page_rows(1) > 1990, "rows {} and {}", ts.atlas.page_rows(0), ts.atlas.page_rows(1));
    });
    for _ in 0..3 { three.frame(DT); }
    let (w, h) = (300u32, 400u32);
    assert_eq!(three.fresh.core().text.atlas.resets(), began, "nothing is recycled at rest");
    assert!(drawn_pixels(&three.copy, w, h) == drawn_pixels(&three.fresh, w, h), "alike before");
    let kept_before = three.copy.core().paint.keep.last_kept;

    three.each(|rt| rt.wheel(150.0, 200.0, 40.0));
    let mut said = Vec::new();
    for f in 0..3 {
        three.frame(DT);
        let (a, b) = (drawn_pixels(&three.copy, w, h), drawn_pixels(&three.fresh, w, h));
        let mut rows: Vec<usize> = (0..(w * h) as usize).filter(|p| a[p * 4..p * 4 + 4] != b[p * 4..p * 4 + 4]).map(|p| p / w as usize).collect();
        let wrong = rows.len();
        rows.dedup();
        said.push((f, three.copy.core().paint.keep.last_kept, three.copy.core().text.atlas.resets() - began, three.fresh.core().text.atlas.resets() - began, wrong, rows.first().copied(), rows.last().copied()));
    }
    println!("recycled, picture {with}: {kept_before} kept before; (frame, kept, pages recycled in each, wrong pixels, first and last line) {said:?}; alarms {}", three.strict.paint_keep_mismatches());
    assert_eq!((said[0].2, said[0].3), (1, 1), "one page is recycled in the scrolled frame: {said:?}");
    assert!(said.iter().all(|s| s.4 == 0), "wrong pixels: {said:?}");
}

#[test]
fn probe_a_recycled_glyph_page_under_rows_with_a_picture() { check_recycled(true); }

#[test]
fn probe_a_recycled_glyph_page_under_rows_without_one() { check_recycled(false); }
