//! White-box runtime tests for `El::virtual_sticky_headers`:
//! `CommitKind::Remount` fast path, pinned-header reuse, and `PaintKeep` / `PaintShift` parity.
use std::borrow::Cow;
use std::cell::{Cell, RefCell};

use super::*;
use crate::{Cx, Env, GrowthSpec, Runtime, ScrollSpec, col, oklch, row, text};

thread_local! {
    static STICKY_VIEWS: Cell<u32> = const { Cell::new(0) };
    static STICKY_BUILT: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

fn sticky_remount_view(_: &(), _: &mut Cx<()>) -> El {
    STICKY_VIEWS.set(STICKY_VIEWS.get() + 1);
    col().w_full().h_full().child(
        col()
            .key("scroll")
            .w(320.0)
            .h(200.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(
                col()
                    .key("rows")
                    .w_full()
                    .px(8.0)
                    .growth(GrowthSpec::default())
                    .virtual_rows(
                        300,
                        24.0,
                        |_: &(), i| Cow::Owned(format!("r{i}")),
                        |_: &(), i| {
                            STICKY_BUILT.with_borrow_mut(|b| b.push(i));
                            if i % 100 == 0 {
                                row()
                                    .w_full()
                                    .h(30.0)
                                    .fill(oklch(0.26, 0.02, 260.0))
                                    .sticky_top(0.0)
                                    .child(text(format!("Section {}", i / 100)))
                            } else {
                                row()
                                    .w_full()
                                    .h(24.0)
                                    .fill(oklch(0.18, 0.01, 260.0))
                                    .child(text(format!("Row {i}")))
                            }
                        },
                    )
                    .virtual_sticky_headers([0, 100, 200])
                    .virtual_overscan(0.5, 0.25),
            ),
    )
}

fn shown_elements<S>(rt: &Runtime<S>) -> Vec<(String, [i32; 4], Option<String>)> {
    let mut out: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| e.visible[2] > 0.0 && e.visible[3] > 0.0 && !e.virtual_extent)
        .map(|e| (e.path, e.rect.map(|x| (x * 100.0).round() as i32), e.text))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[test]
fn virtual_sticky_headers_use_remount_fast_path_and_reuse_pinned_header() {
    let mut rt = Runtime::new((), sticky_remount_view, (320.0, 200.0), Env::new(true, 1.0));
    let mut full = Runtime::new((), sticky_remount_view, (320.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    full.frame(0.0);
    while rt.frame(1.0 / 120.0) {}
    while full.frame(1.0 / 120.0) {}

    let list_path = "#0/scroll/rows";
    let initial_rebuilds = rt.stats.rebuilds;
    let mut steady_pinned_remounts = 0u32;
    let mut saw_sec0_pinned = false;
    let mut saw_sec1_pinned = false;

    // Scroll down across section 0 into section 1 (40 steps * 80pt = 3200pt).
    for step in 0..40 {
        let views0 = STICKY_VIEWS.get();
        STICKY_BUILT.with_borrow_mut(Vec::clear);
        let remounts0 = rt.stats.remounts;
        let was_pinned = rt.commit.virtuals[list_path].pinned_header;

        rt.wheel(160.0, 100.0, -80.0);
        rt.frame(1.0 / 120.0);

        assert_eq!(STICKY_VIEWS.get() - views0, 0, "down step {step}: scroll must not re-run view");
        assert_eq!(rt.stats.rebuilds, initial_rebuilds, "down step {step}: must stay on Remount fast path");
        let built = STICKY_BUILT.with_borrow_mut(std::mem::take);
        let v = &rt.commit.virtuals[list_path];
        if v.pinned_header == Some(0) {
            saw_sec0_pinned = true;
        }
        if v.pinned_header == Some(100) {
            saw_sec1_pinned = true;
        }
        if rt.stats.remounts > remounts0
            && let Some(pinned) = was_pinned
            && was_pinned == v.pinned_header
        {
            steady_pinned_remounts += 1;
            assert!(
                !built.contains(&pinned),
                "down step {step}: staying pinned header {pinned} must move in place without rebuilding (built={built:?})"
            );
        }

        // Reference runtime forces a full rebuild; visible elements and rects must match identically.
        full.commit.set_reuse_scale(f32::NAN);
        full.wheel(160.0, 100.0, -80.0);
        full.frame(1.0 / 120.0);
        assert_eq!(shown_elements(&rt), shown_elements(&full), "down step {step}: remount vs rebuild parity");
    }

    assert!(saw_sec0_pinned, "must have pinned header 0 out-of-window");
    assert!(saw_sec1_pinned, "must have pinned header 100 out-of-window");
    assert!(steady_pinned_remounts >= 5, "expected steady pinned remounts, got {steady_pinned_remounts}");
    assert!(rt.stats.remounts >= 10, "expected virtual remounts, got {}", rt.stats.remounts);

    // Scroll all the way back up to offset 0, still without a single view rebuild.
    for step in 0..40 {
        let views0 = STICKY_VIEWS.get();
        rt.wheel(160.0, 100.0, 80.0);
        rt.frame(1.0 / 120.0);
        assert_eq!(STICKY_VIEWS.get() - views0, 0, "up step {step}: scroll up must not re-run view");
        assert_eq!(rt.stats.rebuilds, initial_rebuilds, "up step {step}: must stay on Remount fast path");

        full.commit.set_reuse_scale(f32::NAN);
        full.wheel(160.0, 100.0, 80.0);
        full.frame(1.0 / 120.0);
        assert_eq!(shown_elements(&rt), shown_elements(&full), "up step {step}: remount vs rebuild parity");
    }
    assert_eq!(rt.commit.virtuals[list_path].pinned_header, None, "back at top, header 0 is in range");
}

/// Whether header `key`, 30 points tall, is drawn at the viewport's top or, where that is higher,
/// right above header `next`.
fn stops_at<S>(rt: &Runtime<S>, key: &str, next: &str) -> Result<(), String> {
    let elements = rt.elements();
    let top = |key: &str| elements.iter().find(|e| e.key.as_deref() == Some(key)).expect(key).rect[1];
    let (at, place) = (top(key), (top(next) - 30.0).min(0.0));
    if (at - place).abs() < 0.5 { Ok(()) } else { Err(format!("{key} is drawn at {at}, not {place}")) }
}

/// A header above the rows on screen is as tall as estimated until a jump into its section builds
/// it, and the rows drawn with it were placed by the estimate.
#[test]
fn a_header_first_built_above_the_window_stops_at_the_next() {
    let mut rt = Runtime::new((), sticky_remount_view, (320.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    // Row 100, the header over the place this lands on, is taken for 24 points.
    let next = 30.0 + 99.0 * 24.0 + 100.0 * 24.0;
    rt.update(move |_, tx| tx.scroll_to_instant("scroll", 0.0, next - 12.0));
    rt.frame(1.0 / 120.0);
    while rt.frame(1.0 / 120.0) {}
    assert_eq!(rt.commit.virtuals["#0/scroll/rows"].pinned_header, Some(100));
    assert_eq!(stops_at(&rt, "r100", "r200"), Ok(()));
}

/// Rows of two sections, the first of `self.0` rows, under a header each, following their end.
struct Sections(usize);

fn sections_view(s: &Sections, _: &mut Cx<Sections>) -> El {
    let rows = col()
        .key("rows")
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            s.0 + 9,
            24.0,
            |s: &Sections, i| {
                Cow::Owned(match i {
                    0 => "first".into(),
                    i if i <= s.0 => format!("a{i}"),
                    i if i == s.0 + 1 => "second".into(),
                    i => format!("b{}", i - s.0),
                })
            },
            |s: &Sections, i| row().w_full().h(if i == 0 || i == s.0 + 1 { 30.0 } else { 24.0 }),
        )
        .virtual_sticky_headers([0, s.0 + 1]);
    col().w_full().h_full().child(col().key("scroll").w_full().h_full().scroll(ScrollSpec { stick_bottom: true }).child(rows))
}

#[test]
fn a_header_stops_at_the_next_while_rows_between_them_grow_and_fold() {
    // The second section leaves 12 points of the first in view above it.
    let mut rt = Runtime::new(Sections(20), sections_view, (320.0, 210.0), Env::new(true, 1.0));
    rt.frame(0.0);
    while rt.frame(1.0 / 120.0) {}
    assert_eq!(stops_at(&rt, "first", "second"), Ok(()));
    for rows in [23, 20] {
        rt.update(move |s, _| s.0 = rows);
        let (mut frames, mut moving) = (0, 0);
        loop {
            let more = rt.frame(1.0 / 120.0);
            assert_eq!(stops_at(&rt, "first", "second"), Ok(()), "{rows} rows, frame {frames}");
            frames += 1;
            moving += usize::from(rt.motion.grows.values().any(|g| g.moving()));
            if !more { break; }
        }
        assert!(moving > 1, "{rows} rows are there at once");
    }
}

#[test]
fn virtual_sticky_headers_paint_keep_and_shift_are_bit_exact() {
    let mut rt = Runtime::new((), sticky_remount_view, (320.0, 200.0), Env::new(true, 1.0));
    rt.set_paint_keep_strict(true);
    rt.frame(0.0);
    while rt.frame(1.0 / 120.0) {}

    // Exercise small and large scroll steps through pinned, push-out, section switch, and return.
    for delta in [-15.0, -15.0, -300.0, -300.0, -15.0, -15.0, -1750.0, -10.0, -10.0, -10.0, -300.0, 300.0, 10.0, 10.0, 1750.0, 600.0] {
        rt.wheel(160.0, 100.0, delta);
        rt.frame(1.0 / 120.0);
    }
    assert_eq!(rt.paint_keep_mismatches(), 0, "PaintKeep / PaintShift check mismatches");

    // Also exercise actual PaintKeep/PaintShift copies (not just debug verify).
    let mut copy_rt = Runtime::new((), sticky_remount_view, (320.0, 200.0), Env::new(true, 1.0));
    let mut fresh_rt = Runtime::new((), sticky_remount_view, (320.0, 200.0), Env::new(true, 1.0));
    copy_rt.core_mut().paint.keep_mut().force_copy = true;
    copy_rt.frame(0.0);
    fresh_rt.frame(0.0);
    while copy_rt.frame(1.0 / 120.0) {}
    while fresh_rt.frame(1.0 / 120.0) {}
    for step in 0..12 {
        fresh_rt.core_mut().paint.keep_mut().off_once = true;
        copy_rt.wheel(160.0, 100.0, -40.0);
        fresh_rt.wheel(160.0, 100.0, -40.0);
        copy_rt.frame(1.0 / 120.0);
        fresh_rt.frame(1.0 / 120.0);
        assert_eq!(copy_rt.instances.len(), fresh_rt.instances.len(), "step {step}: instance count parity");
        assert_eq!(shown_elements(&copy_rt), shown_elements(&fresh_rt), "step {step}: drawn rects parity");
    }
}
