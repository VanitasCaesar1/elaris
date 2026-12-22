//! Virtual rows inserted or removed above a reader whom a pan, a fling or a wheel is moving, and
//! the end of a very long list.

use super::*;
use crate::el::{GrowthSpec, ScrollSpec};
use crate::{GesturePhase, WheelEvent};

const DT: f64 = 1.0 / 60.0;

struct List {
    ids: Vec<u32>,
}

/// 20.5 to 60.5 points, so measuring a row moves it off the 30 point estimate, and rows sit on
/// half points: whole device pixels here, and the finest step an `f32` has 6 million points down.
fn height(id: u32) -> f32 {
    20.5 + (id % 5) as f32 * 10.0
}

fn list_view(s: &List, _: &mut Cx<List>) -> El {
    let rows = col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(
        s.ids.len(), 30.0,
        |s: &List, i| format!("row-{}", s.ids[i]).into(),
        |s: &List, i| el().w_full().h(height(s.ids[i])),
    );
    col().size(300.0, 300.0).child(
        col().key("scroll").size(300.0, 300.0).scroll(ScrollSpec { stick_bottom: false }).child(rows),
    )
}

/// `len` rows scrolled to `y`, the rows around it mounted and measured.
fn list_at(len: u32, y: f32) -> Runtime<List> {
    let mut rt = Runtime::new(List { ids: (0..len).collect() }, list_view, (300.0, 300.0), Env::new(true, 2.0));
    rt.frame(0.0);
    rt.update(|_, tx| tx.scroll_to_instant("scroll", 0.0, y));
    for _ in 0..60 {
        rt.frame(DT);
    }
    rt
}

fn offset(rt: &Runtime<List>) -> f64 {
    rt.scroll.scrolls.values().next().unwrap().offset
}

/// The mounted rows as `(id, top, height)`, top to bottom.
fn mounted(rt: &Runtime<List>) -> Vec<(u32, f32, f32)> {
    let mut rows: Vec<(u32, f32, f32)> = rt.elements().into_iter()
        .filter(|e| !e.exiting)
        .filter_map(|e| {
            let id = e.key.as_deref()?.strip_prefix("row-")?.parse::<u32>().ok()?;
            Some((id, e.rect[1], e.rect[3]))
        })
        .collect();
    rows.sort_by(|a, b| a.1.total_cmp(&b.1));
    rows
}

#[derive(Clone, Copy, Debug)]
enum Motion {
    /// Fingers still on the trackpad when the rows change.
    Pan,
    Fling,
    Wheel,
}

#[derive(Clone, Copy, Debug)]
enum Change {
    Nothing,
    Insert,
    Remove,
}

/// Each frame's step of the row at the middle of the viewport, `change` landing on the fourth
/// frame, and the offset at the end.
fn run(motion: Motion, change: Change) -> (Vec<(u32, f32)>, f64) {
    let mut rt = list_at(2_000, 8_000.0);
    rt.pointer_move(150.0, 150.0);
    let swipe = |dy: f32, phase: GesturePhase| WheelEvent::new(0.0, dy).at(150.0, 150.0).phase(phase).precise(true);
    match motion {
        Motion::Pan | Motion::Fling => {
            rt.set_trackpad_momentum(true);
            rt.wheel_event(swipe(-40.0, GesturePhase::Began));
            rt.frame(DT);
            for _ in 0..3 {
                rt.wheel_event(swipe(-40.0, GesturePhase::Moved));
                rt.frame(DT);
            }
            if matches!(motion, Motion::Fling) {
                rt.wheel_event(swipe(0.0, GesturePhase::Ended));
            }
        }
        Motion::Wheel => rt.wheel_event(WheelEvent::new(0.0, -120.0).at(150.0, 150.0).notch(true)),
    }
    let mut steps = Vec::new();
    for frame in 0..20 {
        let (id, top, _) = mounted(&rt).into_iter()
            .find(|r| r.1 <= 150.0 && r.1 + r.2 > 150.0)
            .expect("a row at the middle");
        if frame == 3 {
            let first = mounted(&rt).into_iter().find(|r| r.1 + r.2 > 0.0).expect("a row in view").0;
            let at = rt.state.ids.iter().position(|&i| i == first).expect("in the list");
            match change {
                Change::Nothing => {}
                Change::Insert => rt.update(|s, _| {
                    s.ids.splice(at..at, 10_000..10_020);
                }),
                Change::Remove => rt.update(|s, _| {
                    s.ids.drain(at - 12..at - 2);
                }),
            }
        }
        if matches!(motion, Motion::Pan) {
            rt.wheel_event(swipe(-40.0, GesturePhase::Moved));
        }
        rt.frame(DT);
        let after = mounted(&rt).into_iter().find(|r| r.0 == id).expect("still mounted").1;
        steps.push((id, after - top));
    }
    (steps, offset(&rt))
}

#[test]
fn rows_inserted_or_removed_above_a_moving_reader_leave_the_motion_alone() {
    for motion in [Motion::Pan, Motion::Fling, Motion::Wheel] {
        let (still, end) = run(motion, Change::Nothing);
        assert!(still.iter().map(|s| s.1).sum::<f32>() < -100.0, "{motion:?} scrolls: {still:?}");
        // The offset takes up what changed above, and nothing else does.
        for (change, shift) in [(Change::Insert, 500.0..f64::INFINITY), (Change::Remove, f64::NEG_INFINITY..-250.0)] {
            let (steps, changed_end) = run(motion, change);
            assert!(shift.contains(&(changed_end - end)), "{motion:?} {change:?}: {end} became {changed_end}");
            for (frame, (a, b)) in still.iter().zip(&steps).enumerate() {
                assert!(a.0 == b.0 && (a.1 - b.1).abs() <= 0.5, "{motion:?} {change:?} frame {frame}: {b:?}, without it {a:?}");
            }
            // A device pixel at scale 2, over all the frames: small differences don't add up.
            let travel = |steps: &[(u32, f32)]| steps.iter().map(|s| s.1).sum::<f32>();
            let (went, without) = (travel(&steps), travel(&still));
            assert!((went - without).abs() <= 0.5, "{motion:?} {change:?}: went {went}, without it {without}");
        }
    }
}

/// The rows in view, each touching the next and together filling the viewport.
fn filled_view(rt: &Runtime<List>) -> Vec<(u32, f32, f32)> {
    let shown: Vec<_> = mounted(rt).into_iter().filter(|r| r.1 + r.2 > 0.0 && r.1 < 300.0).collect();
    let (first, last) = (shown.first().expect("rows in view"), shown.last().expect("rows in view"));
    assert!(first.1 < 0.05 && last.1 + last.2 > 299.95, "fills the view: {shown:?}");
    for pair in shown.windows(2) {
        assert_eq!(pair[1].0, pair[0].0 + 1, "{shown:?}");
        assert!((pair[0].1 + pair[0].2 - pair[1].1).abs() < 0.05, "{pair:?}");
    }
    shown
}

#[test]
fn a_very_long_list_reaches_its_last_row_and_scrolls_back_by_half_points() {
    let mut rt = list_at(200_000, 1.0e8);
    let mut shown = filled_view(&rt);
    let last = *shown.last().expect("rows in view");
    assert_eq!(last.0, 199_999, "{shown:?}");
    assert!((last.1 + last.2 - 300.0).abs() < 0.05, "{shown:?}");
    rt.pointer_move(150.0, 150.0);
    for step in 0..6 {
        rt.wheel_event(WheelEvent::new(0.0, 0.5).at(150.0, 150.0).precise(true));
        rt.frame(DT);
        let next = filled_view(&rt);
        for (id, top, _) in &next {
            let Some(was) = shown.iter().find(|r| r.0 == *id) else { continue };
            assert!((top - was.1 - 0.5).abs() < 0.05, "step {step}, row {id}: {} to {top}", was.1);
        }
        shown = next;
    }
}
