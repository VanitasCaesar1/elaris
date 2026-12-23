//! Virtual rows inserted or removed above a reader whom a pan, a fling or a wheel is moving, rows
//! above a reader measured for the first time or grown, and the end of a very long list.

use super::*;
use crate::el::{GrowthSpec, ScrollSpec};
use crate::{GesturePhase, TouchPhase, WheelEvent};

const DT: f64 = 1.0 / 60.0;

struct List {
    ids: Vec<u32>,
    /// Every row the 30 points estimated, so none moves another once measured.
    even: bool,
    /// Rows below this id are 60 points.
    grown: u32,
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
        |s: &List, i| {
            let id = s.ids[i];
            el().w_full().h(if id < s.grown || id >= 10_000 { 60.0 } else if s.even { 30.0 } else { height(id) })
        },
    );
    col().size(300.0, 300.0).child(
        col().key("scroll").size(300.0, 300.0).scroll(ScrollSpec { stick_bottom: false }).child(rows),
    )
}

/// `len` rows scrolled to `y`, the rows around it mounted and measured.
fn list_at(len: u32, y: f32) -> Runtime<List> {
    scrolled(List { ids: (0..len).collect(), even: false, grown: 0 }, y)
}

fn scrolled(list: List, y: f32) -> Runtime<List> {
    let mut rt = Runtime::new(list, list_view, (300.0, 300.0), Env::new(true, 2.0));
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

/// 40 rows above 200 points of other content. Row 33 wraps onto more lines in a narrow window.
fn page_view(_: &(), _: &mut Cx<()>) -> El {
    let rows = col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(
        40, 30.0, |_: &(), i| format!("row-{i}").into(),
        |_: &(), i| if i == 33 { col().w_full().child(crate::text("word ".repeat(24)).wrap()) } else { el().w_full().h(30.0) },
    );
    col().w_full().h_full().child(
        col().key("scroll").w_full().h_full().scroll(ScrollSpec { stick_bottom: false })
            .child(rows).child(el().key("foot").w_full().h(200.0)),
    )
}

#[test]
fn a_row_wrapping_above_a_reader_past_the_lists_end_leaves_the_rows_in_view() {
    let mut rt = Runtime::new((), page_view, (900.0, 300.0), Env::new(true, 2.0));
    rt.frame(0.0);
    for y in [1.0e8, 1_085.0] {
        rt.update(|_, tx| tx.scroll_to_instant("scroll", 0.0, y));
        for _ in 0..40 {
            rt.frame(DT);
        }
    }
    let top = |rt: &Runtime<()>, key: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).expect("mounted").rect[1];
    let was = top(&rt, "row-37");
    assert!((0.0..300.0).contains(&was) && top(&rt, "foot") < 300.0, "row 37 and what follows the list show: {was}");
    rt.set_viewport((300.0, 300.0), 2.0);
    for frame in 0..40 {
        rt.frame(DT);
        let now = top(&rt, "row-37");
        assert!((now - was).abs() <= 0.5, "frame {frame}: row 37 went from {was} to {now}");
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

/// The host's own momentum (macOS) or the runtime's (Linux).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Host {
    Mac,
    Linux,
}

fn probe_view(s: &(usize, bool), _: &mut Cx<(usize, bool)>) -> El {
    let rows = col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(
        s.0, 30.0, |_: &(usize, bool), i| format!("row-{i}").into(),
        |s: &(usize, bool), i| el().w_full().h(if i == 33 && s.1 { 90.0 } else { 30.0 }),
    );
    col().w_full().h_full().child(
        col().key("scroll").w_full().h_full().scroll(ScrollSpec { stick_bottom: false })
            .child(rows).child(el().key("foot").w_full().h(200.0)),
    )
}

#[test]
fn probe_growing_row() {
    let mut out = Vec::new();
    for len in [40, 80] {
        let mut rt = Runtime::new((len, false), probe_view, (300.0, 300.0), Env::new(true, 2.0));
        rt.frame(0.0);
        for y in [1.0e8, 1_085.0] {
            rt.update(|_, tx| tx.scroll_to_instant("scroll", 0.0, y));
            for _ in 0..40 {
                rt.frame(DT);
            }
        }
        let top = |rt: &Runtime<(usize, bool)>| rt.elements().into_iter().find(|e| e.key.as_deref() == Some("row-37")).map(|e| e.rect[1]);
        let foot = |rt: &Runtime<(usize, bool)>| rt.elements().into_iter().find(|e| e.key.as_deref() == Some("foot")).map(|e| e.rect[1]);
        let mut feet = vec![foot(&rt)];
        let mut seen = vec![top(&rt)];
        rt.update(|s, _| s.1 = true);
        seen.push(top(&rt));
        for _ in 0..30 {
            rt.frame(DT);
            seen.push(top(&rt));
            feet.push(foot(&rt));
        }
        out.push(format!("PROBE {len} rows, row 37 per frame: {seen:?}"));
        out.push(format!("FOOT {len} rows: {:?}", feet.iter().take(12).collect::<Vec<_>>()));
    }
    panic!("probe\n{}", out.join("\n"));
}

#[derive(Clone, Copy, Debug)]
enum Input {
    Momentum,
    Wheel,
    Touch,
}

fn host(rt: &mut Runtime<List>, host: Host) {
    match host {
        Host::Mac => rt.core_mut().enable_host_trackpad(),
        Host::Linux => rt.set_trackpad_momentum(true),
    }
    rt.pointer_move(150.0, 150.0);
}

/// Frame `frame` of an input moving `by` points a frame toward the start (negative: the end).
fn drive(rt: &mut Runtime<List>, on: Host, input: Input, by: f32, frame: usize) {
    let swipe = |dy: f32, phase: GesturePhase| WheelEvent::new(0.0, dy).at(150.0, 150.0).phase(phase).precise(true);
    let time = frame as f64 * DT;
    match input {
        Input::Momentum => match frame {
            0 => rt.wheel_event(swipe(by, GesturePhase::Began)),
            1..=4 => rt.wheel_event(swipe(by, GesturePhase::Moved)),
            5 => rt.wheel_event(swipe(0.0, GesturePhase::Ended)),
            // Linux coasts by itself; macOS sends the momentum.
            6 if on == Host::Mac => rt.wheel_event(swipe(by, GesturePhase::Began).momentum(true)),
            _ if on == Host::Mac => rt.wheel_event(swipe(by * 0.97_f32.powi(frame as i32 - 6), GesturePhase::Moved).momentum(true)),
            _ => {}
        },
        Input::Wheel => {
            if frame < 20 {
                rt.wheel_event(WheelEvent::new(0.0, by).at(150.0, 150.0).notch(true));
            }
        }
        Input::Touch => match frame {
            0 => rt.touch(1, TouchPhase::Started, 150.0, 150.0, time),
            1..=8 => rt.touch(1, TouchPhase::Moved, 150.0, 150.0 + by * frame as f32, time),
            9 => rt.touch(1, TouchPhase::Ended, 150.0, 150.0 + by * 8.0, time - DT),
            _ => {}
        },
    }
}

/// The rows in view, each as `(id, top)`.
fn in_view(rt: &Runtime<List>) -> Vec<(u32, f32)> {
    mounted(rt).into_iter().filter(|r| r.1 + r.2 > 0.0 && r.1 < 300.0).map(|r| (r.0, r.1)).collect()
}

#[test]
fn rows_first_measured_above_a_reader_moving_up_leave_the_motion_alone() {
    for on in [Host::Mac, Host::Linux] {
        for input in [Input::Momentum, Input::Wheel, Input::Touch] {
            // From the end, and from the middle.
            for from in [1.0e8, 30_000.0] {
                for by in [40.0, 130.0] {
                    let case = format!("{on:?} {input:?} at {by} from {from}");
                    let (mut rt, mut even) = (list_at(2_000, from), scrolled(List { ids: (0..2_000).collect(), even: true, grown: 0 }, from));
                    host(&mut rt, on);
                    host(&mut even, on);
                    let first_at_start = in_view(&rt)[0].0;
                    let (mut went, mut wanted) = (0.0, 0.0);
                    for frame in 0..40 {
                        let (shown, was) = (in_view(&rt), offset(&even));
                        drive(&mut rt, on, input, by, frame);
                        drive(&mut even, on, input, by, frame);
                        rt.frame(DT);
                        even.frame(DT);
                        // A list with nothing to correct moves by the control's own step.
                        let step = (was - offset(&even)) as f32;
                        let now = mounted(&rt);
                        let mut moved = None;
                        for (id, top) in shown {
                            // A row the step took past the mounted window has nothing to compare.
                            let Some(row) = now.iter().find(|r| r.0 == id) else { continue };
                            assert!((row.1 - top - step).abs() <= 0.5, "{case} frame {frame}, row {id}: {top} to {}, step {step}", row.1);
                            moved = Some(row.1 - top);
                        }
                        went += moved.unwrap_or_else(|| panic!("{case} frame {frame}: no row stayed to compare"));
                        wanted += step;
                    }
                    assert!((went - wanted).abs() <= 0.5, "{case}: went {went}, the control {wanted}");
                    assert!(wanted > 200.0, "{case}: moved {wanted}");
                    let first = in_view(&rt)[0].0;
                    assert!(first + 8 <= first_at_start, "{case}: rows never measured came into view, {first_at_start} to {first}");
                }
            }
        }
    }
}

/// What makes the rows above a stretched pan measure taller than the estimate.
#[derive(Clone, Copy, Debug)]
enum Taller {
    Nothing,
    /// The mounted rows above the view grow.
    Grown,
    /// Rows join above the view that turn out twice the estimate.
    Joined,
}

/// The rows in view on each frame of a pan that pulls past the end, holds there with the rows
/// above changing, pulls on and lets go.
fn stretched(on: Host, touch: bool, taller: Taller) -> Vec<Vec<(u32, f32)>> {
    let mut rt = scrolled(List { ids: (0..200).collect(), even: true, grown: 0 }, 1.0e8);
    host(&mut rt, on);
    let swipe = |dy: f32, phase: GesturePhase| WheelEvent::new(0.0, dy).at(150.0, 150.0).phase(phase).precise(true);
    (0..24).map(|frame| {
        let time = frame as f64 * DT;
        let pulled = match frame { 0..=1 => 100.0 * (frame + 1) as f32, 12..=14 => 200.0 + 30.0 * (frame - 11) as f32, _ => 0.0 };
        match frame {
            0 if touch => {
                rt.touch(1, TouchPhase::Started, 150.0, 280.0, time);
                rt.touch(1, TouchPhase::Moved, 150.0, 280.0 - pulled, time);
            }
            1 | 12..=14 if touch => rt.touch(1, TouchPhase::Moved, 150.0, 280.0 - pulled, time),
            18 if touch => rt.touch(1, TouchPhase::Ended, 150.0, -10.0, time),
            0 => rt.wheel_event(swipe(-100.0, GesturePhase::Began)),
            1 => rt.wheel_event(swipe(-100.0, GesturePhase::Moved)),
            12..=14 => rt.wheel_event(swipe(-30.0, GesturePhase::Moved)),
            18 => rt.wheel_event(swipe(0.0, GesturePhase::Ended)),
            _ => {}
        }
        if frame == 5 {
            let first = in_view(&rt)[0].0;
            match taller {
                Taller::Nothing => {}
                Taller::Grown => rt.update(|s, _| s.grown = first),
                Taller::Joined => rt.update(|s, _| {
                    let at = first as usize;
                    s.ids.splice(at..at, 10_000..10_010);
                }),
            }
        }
        rt.frame(DT);
        in_view(&rt)
    }).collect()
}

#[test]
fn rows_measuring_taller_above_a_stretched_pan_leave_the_view_under_the_finger() {
    for (on, touch) in [(Host::Mac, false), (Host::Linux, false), (Host::Mac, true), (Host::Linux, true)] {
        let still = stretched(on, touch, Taller::Nothing);
        let foot = |frame: &[(u32, f32)]| frame.iter().find(|r| r.0 == 199).expect("the last row").1;
        assert!(foot(&still[4]) < 295.0, "{on:?} touch {touch}: pulled past the end, {:?}", still[4]);
        assert!(foot(&still[14]) < foot(&still[11]) - 1.0, "{on:?} touch {touch}: pulls on");
        for taller in [Taller::Grown, Taller::Joined] {
            let changed = stretched(on, touch, taller);
            for (frame, (a, b)) in still.iter().zip(&changed).enumerate() {
                let case = format!("{on:?} touch {touch} {taller:?} frame {frame}: {b:?}, without it {a:?}");
                // Rows that grew or joined above may show in part where the end pulled away.
                for (id, top) in a.iter().filter(|r| r.1 >= 0.0) {
                    let now = b.iter().find(|r| r.0 == *id);
                    assert!(now.is_some_and(|r| (r.1 - top).abs() <= 0.5), "{case}");
                }
            }
        }
    }
}
