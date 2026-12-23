//! Scratch probes: the smallest tests for lines that no test of the branch notices.

use super::*;

/// Rows with a picture each; row 8 has its own.
fn list(s: &[Pixels; 2], _: &mut Cx<[Pixels; 2]>) -> El {
    let rows = (0..30).map(|i| {
        row().key(format!("r{i}")).w_full().h(20.0).child(el().size(16.0, 16.0).pixels(&s[usize::from(i == 8)]))
    });
    col().child(col().key("list").size(100.0, 200.0).scroll(ScrollSpec { stick_bottom: false }).children(rows))
}

#[test]
fn probe_gap_a_moved_row_shows_its_new_picture() {
    let px = [[9, 9, 9, 255], [200, 0, 0, 255]].map(|c| Pixels::from_rgba(8, 8, solid(8, 8, c)));
    let mut three = Three::new(px.clone(), list, (100.0, 200.0), 1.0);
    three.frame(0.0);
    for _ in 0..3 {
        three.each(|rt| rt.wheel(50.0, 100.0, -20.0));
        three.frame(DT);
    }
    assert!(three.copy.core().paint.keep.last_kept > 6, "the rows move as one");
    let new = [0, 200, 0, 255];
    px[1].set(8, 8, solid(8, 8, new));
    three.each(|rt| rt.wheel(50.0, 100.0, -4.0));
    three.frame(DT);
    let [copy, fresh] = [&three.copy, &three.fresh].map(|rt| -> Vec<Rgba> { pictures(rt).iter().map(|q| sampled(rt, None, q)[0]).collect() });
    assert!(fresh.contains(&new), "row 8 is on screen: {fresh:?}");
    assert_eq!(copy, fresh);
}

#[derive(Clone)]
struct Nothing;

/// A list taller than the hover group around it, which stays put, and in it a row that holds a
/// button the group hides.
fn card(_: &Nothing, _: &mut Cx<Nothing>) -> El {
    let button =
        row().key("button").size(120.0, 20.0).fill(grey(0.5)).group_opacity(0.0, 1.0).on_press(|_: &mut Nothing| {});
    let content = col()
        .w_full()
        .child(el().size(200.0, 70.0))
        .child(row().key("holder").child(button))
        .child(el().size(200.0, 140.0));
    let list = col()
        .key("list")
        .absolute(0.0, 0.0)
        .size(260.0, 140.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(content);
    col().size(300.0, 200.0).child(col().size(260.0, 80.0).hover_group().child(list))
}

#[test]
fn probe_gap_a_hidden_button_in_a_row_cut_off_by_a_group_that_stays_put() {
    let mut three = Three::new(Nothing, card, (300.0, 200.0), 1.0);
    three.frame(0.0);
    for step in 0..3 {
        // Below the card, so nothing in it is hovered.
        three.each(|rt| rt.wheel(130.0, 100.0, -5.0));
        three.frame(DT);
        same(&three.copy, &three.fresh, &format!("step {step}"));
    }
}
