use super::mode::ScrollMode;
use super::{GlideTo, NodeId};
use crate::{
    Color, Cx, Direction, El, Env, GrowthSpec, Runtime, ScrollSpec, col, el, row,
};

const DT: f64 = 1.0 / 60.0;

fn element_rect<S: 'static>(rt: &Runtime<S>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing element {key:?}"))
        .rect
}

fn node_id<S: 'static>(rt: &Runtime<S>, key: &str) -> NodeId {
    rt.tree
        .nodes
        .iter()
        .find(|n| n.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing node {key:?}"))
        .id
}

/// How far viewport `key` is scrolled, and how far it goes: `[x, y]` each.
fn scrolled<S: 'static>(rt: &Runtime<S>, key: &str) -> ([f64; 2], [f64; 2]) {
    rt.scroll.scrolls.get(&node_id(rt, key)).map_or(([0.0; 2], [0.0; 2]), |st| ([st.x.offset, st.offset], [st.x.max, st.max]))
}

fn settle<S: 'static>(rt: &mut Runtime<S>, max_frames: usize) {
    for _ in 0..max_frames {
        if !rt.frame(DT) {
            return;
        }
    }
    panic!("runtime did not settle within {max_frames} frames");
}

#[test]
fn vertical_padded_and_border_layout_scroll_range_and_empty_viewport() {
    fn view(_: &(), _: &mut Cx<()>) -> El {
        col()
            .size(200.0, 300.0)
            .child(
                col()
                    .key("padded")
                    .size(200.0, 100.0)
                    .padding(16.0)
                    .scroll(ScrollSpec { stick_bottom: false })
                    .child(el().key("last-padded").w_full().h(200.0).fill(Color::WHITE)),
            )
            .child(
                col()
                    .key("bordered")
                    .size(200.0, 100.0)
                    .padding(16.0)
                    .border(2.0, Color::WHITE)
                    .border_layout()
                    .scroll(ScrollSpec { stick_bottom: false })
                    .child(el().key("last-bordered").w_full().h(200.0).fill(Color::WHITE)),
            )
            .child(
                col()
                    .key("empty")
                    .size(200.0, 40.0)
                    .padding(24.0)
                    .border(2.0, Color::WHITE)
                    .border_layout()
                    .scroll(ScrollSpec { stick_bottom: false }),
            )
    }

    let mut rt = Runtime::new((), view, (200.0, 300.0), Env::new(true, 1.0));
    rt.frame(0.0);

    // Padded viewport: 16 top + 200 child + 16 bottom - 100 viewport = 132.
    assert_eq!(scrolled(&rt, "padded").1[1], 132.0);
    // Padded + laid-out border viewport: 18 top + 200 child + 18 bottom - 100 viewport = 136.
    assert_eq!(scrolled(&rt, "bordered").1[1], 136.0);
    // Empty 0-child padded viewport never scrolls its empty padding even when insets exceed height.
    assert_eq!(scrolled(&rt, "empty").1[1], 0.0);

    rt.update(|_, tx| {
        tx.scroll_to_instant("padded", 0.0, 10_000.0);
        tx.scroll_to_instant("bordered", 0.0, 10_000.0);
        tx.scroll_to_instant("empty", 0.0, 100.0);
    });
    rt.frame(DT);

    assert_eq!(scrolled(&rt, "padded").0[1], 132.0);
    assert_eq!(scrolled(&rt, "bordered").0[1], 136.0);
    assert_eq!(scrolled(&rt, "empty").0[1], 0.0);

    let padded_vp = element_rect(&rt, "padded");
    let last_padded = element_rect(&rt, "last-padded");
    let padded_clearance = (padded_vp[1] + padded_vp[3]) - (last_padded[1] + last_padded[3]);
    assert!(
        (padded_clearance - 16.0).abs() < 1e-3,
        "bottom padding clearance expected 16 pt, got {padded_clearance}"
    );

    let bordered_vp = element_rect(&rt, "bordered");
    let last_bordered = element_rect(&rt, "last-bordered");
    let bordered_clearance =
        (bordered_vp[1] + bordered_vp[3]) - (last_bordered[1] + last_bordered[3]);
    assert!(
        (bordered_clearance - 18.0).abs() < 1e-3,
        "bottom padding + border clearance expected 18 pt, got {bordered_clearance}"
    );
}

#[test]
fn horizontal_padded_viewport_ltr_and_rtl_reveal_and_scroll_slots() {
    #[derive(Clone, Copy)]
    struct StripState {
        dir: Direction,
        start_pad: f32,
        end_pad: f32,
    }

    fn strip_view(s: &StripState, _: &mut Cx<StripState>) -> El {
        col()
            .size(200.0, 120.0)
            .child(
                col()
                    .key("strip")
                    .size(200.0, 60.0)
                    .dir(s.dir)
                    .pl(s.start_pad)
                    .pr(s.end_pad)
                    .scroll_x()
                    .scroll_margin(s.end_pad)
                    .child(
                        row()
                            .child(el().key("first").size(120.0, 40.0).fill(Color::WHITE))
                            .child(el().key("last").size(120.0, 40.0).fill(Color::WHITE)),
                    ),
            )
            .child(
                col()
                    .key("empty")
                    .size(200.0, 40.0)
                    .dir(s.dir)
                    .pl(s.start_pad)
                    .pr(s.end_pad)
                    .scroll_x(),
            )
    }

    // Both LTR (`ins[2] == 20`) and RTL (`pl`/`pr` mirror to `ins[0] == 20`) include the 20 pt end
    // inset in `st.x.max` and let `Tx::scroll_into_view` reach the end padding.
    for dir in [Direction::Ltr, Direction::Rtl] {
        let mut rt = Runtime::new(
            StripState { dir, start_pad: 4.0, end_pad: 20.0 },
            strip_view,
            (200.0, 120.0),
            Env::new(true, 1.0),
        );
        rt.frame(0.0);

        // 4 start + 240 items + 20 end - 200 viewport = 64.
        assert_eq!(scrolled(&rt, "strip").1[0], 64.0, "{dir:?}");
        assert_eq!(scrolled(&rt, "empty").1[0], 0.0, "{dir:?}");

        rt.update(|_, tx| tx.scroll_into_view("last"));
        rt.frame(DT);
        assert_eq!(
            scrolled(&rt, "strip").0[0],
            64.0,
            "{dir:?}: scroll_into_view on last item must reach end padding"
        );

        let vp = element_rect(&rt, "strip");
        let last = element_rect(&rt, "last");
        let end_clearance = match dir {
            Direction::Ltr => (vp[0] + vp[2]) - (last[0] + last[2]),
            Direction::Rtl => last[0] - vp[0],
            Direction::Auto => unreachable!(),
        };
        assert!(
            (end_clearance - 20.0).abs() < 1e-3,
            "{dir:?}: expected 20 pt end clearance, got {end_clearance}"
        );
    }

    // RTL with start-only padding (`pl(20.0)` -> physical right `ins[2] == 20.0`, physical left
    // `ins[0] == 0.0`): start padding shifts content once and is not double-counted as end padding.
    let mut rt_rtl_start = Runtime::new(
        StripState { dir: Direction::Rtl, start_pad: 20.0, end_pad: 0.0 },
        strip_view,
        (200.0, 120.0),
        Env::new(true, 1.0),
    );
    rt_rtl_start.frame(0.0);
    assert_eq!(scrolled(&rt_rtl_start, "strip").1[0], 60.0);
    rt_rtl_start.update(|_, tx| tx.scroll_to_x("strip", 9_999.0));
    rt_rtl_start.frame(DT);
    let last_rtl = element_rect(&rt_rtl_start, "last");
    assert!(last_rtl[0].abs() < 1e-3, "zero physical-left end inset lands flush at 0, got {}", last_rtl[0]);
}

#[test]
fn stick_bottom_padded_growth_stack_threshold_and_shrunk_end() {
    struct GrowthState {
        rows: Vec<f32>,
        stick_bottom: bool,
    }

    fn view(s: &GrowthState, _: &mut Cx<GrowthState>) -> El {
        let stack = s.rows.iter().enumerate().fold(
            col().key("stack").w_full().growth(GrowthSpec::default()),
            |c, (idx, &h)| c.child(el().key(format!("r{idx}")).w_full().h(h).fill(Color::WHITE)),
        );
        col().size(200.0, 120.0).child(
            col()
                .key("vp")
                .size(200.0, 120.0)
                .padding(16.0)
                .scroll(ScrollSpec { stick_bottom: s.stick_bottom })
                .child(stack),
        )
    }

    // 1. Pinned stick_bottom viewport crossing the bottom-padding threshold (`16 + 100 = 116 < 120`,
    //    but `16 + 100 + 16 = 132 > 120`, so `max = 12`).
    let mut rt = Runtime::new(
        GrowthState { rows: vec![40.0, 40.0], stick_bottom: true },
        view,
        (200.0, 120.0),
        Env::new(true, 1.0),
    );
    rt.set_system_reduced_motion(false);
    rt.frame(0.0);
    let vp_id = node_id(&rt, "vp");
    assert_eq!(scrolled(&rt, "vp").1[1], 0.0);
    assert_eq!(scrolled(&rt, "vp").0[1], 0.0);
    assert!(rt.scroll.scrolls[&vp_id].pinned());

    rt.update(|s, _| s.rows.push(20.0));
    settle(&mut rt, 300);
    assert!((scrolled(&rt, "vp").1[1] - 12.0).abs() < 1e-3);
    assert!((scrolled(&rt, "vp").0[1] - 12.0).abs() < 1e-3);
    assert!(rt.scroll.scrolls[&vp_id].pinned());
    let r2 = element_rect(&rt, "r2");
    assert!(
        ((r2[1] + r2[3]) - 104.0).abs() < 1e-2,
        "last row must rest 16 pt above 120 pt bottom edge, got bottom {}",
        r2[1] + r2[3]
    );

    // Grow further past the viewport, then shrink back to the threshold: stays pinned with 16 pt
    // bottom padding intact.
    rt.update(|s, _| s.rows.extend([40.0, 40.0, 40.0]));
    settle(&mut rt, 300);
    assert!((scrolled(&rt, "vp").1[1] - 132.0).abs() < 1e-3);
    assert!((scrolled(&rt, "vp").0[1] - 132.0).abs() < 1e-3);

    rt.update(|s, _| s.rows.truncate(3));
    settle(&mut rt, 300);
    assert!((scrolled(&rt, "vp").1[1] - 12.0).abs() < 1e-3);
    assert!((scrolled(&rt, "vp").0[1] - 12.0).abs() < 1e-3);
    assert!(rt.scroll.scrolls[&vp_id].pinned());

    // 2. Unpinned viewport scrolled past the new end (100.0 < 132.0, > 12.0) when growth stack
    //    shrinks: `ease_to_shrunk_end` targets `12.0` (including the 16 pt bottom padding), not `0.0`.
    let mut rt_shrink = Runtime::new(
        GrowthState { rows: vec![40.0, 40.0, 20.0, 40.0, 40.0, 40.0], stick_bottom: false },
        view,
        (200.0, 120.0),
        Env::new(true, 1.0),
    );
    rt_shrink.set_system_reduced_motion(false);
    rt_shrink.frame(0.0);
    let shrink_id = node_id(&rt_shrink, "vp");
    assert!((scrolled(&rt_shrink, "vp").1[1] - 132.0).abs() < 1e-3);

    rt_shrink.update(|_, tx| tx.scroll_to_instant("vp", 0.0, 100.0));
    rt_shrink.frame(DT);
    assert!((scrolled(&rt_shrink, "vp").0[1] - 100.0).abs() < 1e-3);

    rt_shrink.update(|s, _| s.rows.truncate(3));
    rt_shrink.frame(DT);
    let mode = rt_shrink.scroll.scrolls[&shrink_id].mode;
    match mode {
        ScrollMode::Glide { to: GlideTo::ShrunkEnd(end), .. } => {
            assert!(
                (end - 12.0).abs() < 1e-3,
                "ease_to_shrunk_end must include bottom padding (expected 12.0, got {end})"
            );
        }
        other => panic!("expected GlideTo::ShrunkEnd while rows close, got {other:?}"),
    }

    settle(&mut rt_shrink, 300);
    assert!((scrolled(&rt_shrink, "vp").1[1] - 12.0).abs() < 1e-3);
    assert!((scrolled(&rt_shrink, "vp").0[1] - 12.0).abs() < 1e-3);
    let last_after = element_rect(&rt_shrink, "r2");
    assert!(
        ((last_after[1] + last_after[3]) - 104.0).abs() < 1e-2,
        "shrunk-end landing must preserve 16 pt bottom padding, got bottom {}",
        last_after[1] + last_after[3]
    );
}

#[test]
fn virtual_padded_viewport_reports_end_visible_rows_at_max_scroll() {
    #[derive(Default)]
    struct VirtualState {
        visible: Vec<std::ops::Range<usize>>,
    }

    fn view(_: &VirtualState, _: &mut Cx<VirtualState>) -> El {
        col().size(200.0, 100.0).child(
            col()
                .key("vp")
                .size(200.0, 100.0)
                .pb(20.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(
                    col()
                        .key("rows")
                        .w_full()
                        .growth(GrowthSpec::default())
                        .virtual_rows(
                            10,
                            20.0,
                            |_: &VirtualState, i| std::borrow::Cow::Owned(format!("r{i}")),
                            |_: &VirtualState, _| el().w_full().h(20.0).fill(Color::WHITE),
                        )
                        .on_visible_rows(|s: &mut VirtualState, r| {
                            s.visible.push(r);
                            false
                        }),
                ),
        )
    }

    let mut rt = Runtime::new(VirtualState::default(), view, (200.0, 100.0), Env::new(true, 1.0));
    rt.frame(0.0);
    settle(&mut rt, 60);

    // 10 * 20 pt rows + 20 pt viewport bottom padding - 100 pt viewport = 120 pt max scroll.
    assert_eq!(scrolled(&rt, "vp").1[1], 120.0);
    assert_eq!(rt.state.visible.last(), Some(&(0..5)));

    rt.update(|_, tx| tx.scroll_to_instant("vp", 0.0, 120.0));
    settle(&mut rt, 60);

    assert_eq!(scrolled(&rt, "vp").0[1], 120.0);
    assert_eq!(
        rt.state.visible.last(),
        Some(&(6..10)),
        "scrolling to max 120 with 20 pt bottom padding must report rows 6..10, got {:?}",
        rt.state.visible
    );
    let v = rt.commit.virtuals().values().next().expect("virtual list");
    assert_eq!(v.max_offset(), 120.0);
    assert_eq!(v.visible_range(120.0, false), 6..10);
    assert_eq!(v.visible_range(0.0, true), 6..10);
}

/// Something laid over a viewport, such as its scrim, ends at the viewport's own edge. The padding
/// after it would make a viewport that fits scroll.
#[test]
fn what_is_placed_outside_the_flow_has_no_end_padding() {
    fn view(content: &f32, _: &mut Cx<f32>) -> El {
        let over = || el().absolute(0.0, 0.0).w_full().h_full();
        col()
            .size(200.0, 200.0)
            .child(
                col()
                    .key("down")
                    .size(200.0, 100.0)
                    .padding(16.0)
                    .scroll(ScrollSpec { stick_bottom: false })
                    .child(el().w_full().h(*content))
                    .child(over()),
            )
            .child(row().key("across").size(100.0, 60.0).padding(16.0).scroll_x().child(el().size(*content, 20.0)).child(over()))
    }
    let mut rt = Runtime::new(40.0, view, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    assert_eq!([scrolled(&rt, "down").1, scrolled(&rt, "across").1], [[0.0; 2]; 2]);
    rt.update(|content, _| *content = 200.0);
    settle(&mut rt, 300);
    assert_eq!([scrolled(&rt, "down").1, scrolled(&rt, "across").1], [[0.0, 132.0], [132.0, 0.0]]);
}

/// A sheet takes the height of what it holds and its padding, so it has nothing to scroll. Sums
/// of its parts come out a rounding apart at a fractional scale, which mustn't count.
#[test]
fn a_padded_viewport_as_big_as_its_content_does_not_scroll() {
    fn view(_: &(), _: &mut Cx<()>) -> El {
        let part = |k: usize| 17.3 + k as f32 * 1.13;
        let sheets = (0..40).map(|k| {
            col()
                .key(format!("sheet-{k}"))
                .padding(24.0)
                .gap(12.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .children((0..4).map(|n| el().w_full().h(part(k + n))))
        });
        let strips = (0..40).map(|k| {
            row().key(format!("strip-{k}")).padding(24.0).gap(12.0).scroll_x().children((0..4).map(|n| el().size(part(k + n), 20.0)))
        });
        col()
            .size(900.0, 900.0)
            .child(row().children(sheets.map(|sheet| col().w(60.0).pt(3.7).child(sheet))))
            .children(strips.map(|strip| row().pl(5.9).child(strip)))
    }
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let mut rt = Runtime::new((), view, (900.0, 900.0), Env::new(true, scale));
        rt.frame(0.0);
        for k in 0..40 {
            for kind in ["sheet", "strip"] {
                let key = format!("{kind}-{k}");
                assert_eq!(scrolled(&rt, &key).1, [0.0; 2], "{key} at {scale}");
            }
        }
    }
}
