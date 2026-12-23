//! Virtual lists keep the view filled while they move: every frame of every way a list scrolls is
//! drawn with rows wherever the list's content reaches into the viewport. In the ordinary cases the
//! rows picked before a frame's scroll step are enough; elsewhere the frame mounts more after it.

use super::*;
use crate::el::{GrowthSpec, ScrollSpec};
use crate::frame::clock::advance_by;
use crate::runtime::frame::LATE_FILLS;
use crate::{GesturePhase, Key, KeyEvent, Mods, TouchPhase, WheelEvent};

/// Rows at the start: the middle is thousands of points from either end. The fastest momentum
/// still reaches the end it is thrown at.
const ROWS: usize = 400;
const FRAMES: usize = 60;
/// From one heading to the next in a list with headings.
const SECTION: usize = 40;

#[derive(Clone, Copy, Debug)]
enum Heights {
    /// Every row as estimated.
    Even,
    /// 20 to 60 points around a 30 point estimate.
    Mixed,
    /// A tenth of the estimate.
    Small,
    /// The mixed rows, the first of every section a heading that stays at the top as it scrolls.
    Headed,
}

impl Heights {
    fn estimate(self) -> f32 {
        match self {
            Heights::Even | Heights::Mixed | Heights::Headed => 30.0,
            Heights::Small => 200.0,
        }
    }

    fn of(self, i: usize) -> f32 {
        match self {
            Heights::Even => 30.0,
            Heights::Mixed | Heights::Headed => 20.0 + (i * 7 % 41) as f32,
            Heights::Small => 20.0,
        }
    }

    fn is_heading(self, i: usize) -> bool {
        matches!(self, Heights::Headed) && i.is_multiple_of(SECTION)
    }
}

struct List {
    rows: usize,
    heights: Heights,
    /// `El::virtualize` over children rather than `El::virtual_rows`.
    stored: bool,
    stick_bottom: bool,
}

/// A row that joins the list fades in, so one mounted as if it joined shows as a blank.
fn row(heights: Heights, i: usize) -> El {
    let row = el().w_full().h(heights.of(i)).transition(crate::Transition::opacity());
    if heights.is_heading(i) { row.sticky_top(0.0) } else { row }
}

fn view(s: &List, _: &mut Cx<List>) -> El {
    let rows = col().key("rows").w_full().growth(GrowthSpec::default());
    let rows = if s.stored {
        rows.virtualize(s.heights.estimate())
            .children((0..s.rows).map(|i| row(s.heights, i).key(format!("row-{i}"))))
    } else {
        rows.virtual_rows(s.rows, s.heights.estimate(), |_: &List, i| format!("row-{i}").into(),
            |s: &List, i| row(s.heights, i))
            .virtual_sticky_headers((0..s.rows).filter(|&i| s.heights.is_heading(i)))
    };
    col().w_full().h_full().child(
        col().key("scroll").w_full().h_full().scroll(ScrollSpec { stick_bottom: s.stick_bottom }).child(rows),
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Input {
    /// macOS: fingers, then the momentum events the system sends, from `speed` points a second.
    Momentum { speed: f32, down: bool },
    /// Linux: fingers lifting past the fling cap of 8,000 points a second.
    Fling { down: bool },
    /// A finger flinging at the same cap.
    Touch { down: bool },
    /// A free-spinning wheel: 100 notches of 120 points a second for half a second.
    Notches { down: bool },
    /// The same notches as rows join the far end.
    NotchesAsRowsJoin,
    /// Page Down or Page Up repeating 30 times a second.
    Pages { down: bool },
    HomeEnd,
    Glides,
    Jumps,
    /// The same jumps under reduced motion, a row joining the list with each.
    JumpsAsRowsJoin,
    /// A scroll bar dragged from one end to the other in five frames, and back.
    Bar,
    /// The window grows from the viewport's height to 1,200 points.
    Grows,
    FlingWhileGrowing,
    /// Rows join a list following its end.
    Appends,
    /// Rows join a list following its end while its reader flings away from it.
    AppendsWhileFlinging,
}

#[derive(Clone, Copy, Debug)]
enum Start {
    Top,
    Middle,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cadence {
    Hz60,
    Hz120,
    /// 60 Hz with a 49 ms frame early in the motion, while it's fast, and another halfway.
    Hitch,
}

impl Cadence {
    fn gap(self, frame: usize) -> f64 {
        match self {
            Cadence::Hz120 => 1.0 / 120.0,
            Cadence::Hitch if frame == 9 || frame == 30 => 0.049,
            Cadence::Hz60 | Cadence::Hitch => 1.0 / 60.0,
        }
    }
}

/// Every input, where the list stands before it, and the viewport's height.
const CASES: &[(Input, Start, f32)] = &[
    (Input::Momentum { speed: 8_000.0, down: true }, Start::Middle, 300.0),
    (Input::Momentum { speed: 8_000.0, down: false }, Start::Middle, 300.0),
    (Input::Momentum { speed: 20_000.0, down: true }, Start::Middle, 300.0),
    (Input::Momentum { speed: 20_000.0, down: false }, Start::Middle, 300.0),
    (Input::Fling { down: true }, Start::Middle, 300.0),
    (Input::Fling { down: false }, Start::Middle, 300.0),
    (Input::Touch { down: true }, Start::Middle, 300.0),
    (Input::Touch { down: false }, Start::Middle, 300.0),
    (Input::Notches { down: true }, Start::Middle, 300.0),
    (Input::Notches { down: false }, Start::Middle, 300.0),
    (Input::NotchesAsRowsJoin, Start::Middle, 300.0),
    (Input::Pages { down: true }, Start::Middle, 300.0),
    (Input::Pages { down: false }, Start::Middle, 300.0),
    (Input::HomeEnd, Start::Middle, 300.0),
    (Input::Glides, Start::Middle, 300.0),
    (Input::Jumps, Start::Middle, 300.0),
    (Input::JumpsAsRowsJoin, Start::Middle, 300.0),
    (Input::Bar, Start::Top, 300.0),
    (Input::Grows, Start::Middle, 300.0),
    (Input::FlingWhileGrowing, Start::Middle, 300.0),
    // Each end, pulled past and let back.
    (Input::Momentum { speed: 8_000.0, down: false }, Start::Top, 300.0),
    (Input::Momentum { speed: 8_000.0, down: true }, Start::End, 300.0),
    (Input::Fling { down: false }, Start::Top, 300.0),
    (Input::Fling { down: true }, Start::End, 300.0),
    (Input::Appends, Start::End, 300.0),
    (Input::AppendsWhileFlinging, Start::End, 300.0),
    // A short list, where half a viewport of new rows is little.
    (Input::Momentum { speed: 8_000.0, down: true }, Start::Middle, 100.0),
    (Input::Fling { down: true }, Start::Middle, 100.0),
    (Input::Fling { down: false }, Start::Middle, 100.0),
    (Input::Touch { down: true }, Start::Middle, 100.0),
    (Input::Notches { down: true }, Start::Middle, 100.0),
    (Input::Momentum { speed: 8_000.0, down: false }, Start::Middle, 100.0),
    (Input::Touch { down: false }, Start::Middle, 100.0),
    (Input::Notches { down: false }, Start::Middle, 100.0),
    (Input::NotchesAsRowsJoin, Start::Middle, 100.0),
    (Input::AppendsWhileFlinging, Start::End, 100.0),
];

fn offset(rt: &Runtime<List>) -> f64 {
    rt.scroll.scrolls.values().next().expect("one viewport").offset
}

fn wheel(dy: f32) -> WheelEvent {
    WheelEvent::new(0.0, dy).at(150.0, 50.0)
}

/// What the host delivers before frame `frame`, `from..to` seconds into the input.
fn deliver(rt: &mut Runtime<List>, input: Input, frame: usize, from: f64, to: f64) {
    let gap = (to - from) as f32;
    // A positive wheel or finger delta moves toward the start.
    let toward = |down: bool| if down { -1.0 } else { 1.0 };
    // The host's event times at `hz` in `from..to`.
    let ticks = |hz: f64| (from * hz - 1e-6).ceil() as usize..(to * hz - 1e-6).ceil() as usize;
    match input {
        Input::Momentum { speed, down } => {
            for k in ticks(120.0) {
                let (by, phase, momentum) = match k {
                    0 => (speed / 120.0, GesturePhase::Began, false),
                    1..=5 => (speed / 120.0, GesturePhase::Moved, false),
                    6 => (0.0, GesturePhase::Ended, false),
                    7 => (speed / 120.0, GesturePhase::Began, true),
                    8..=119 => (speed / 120.0 * (-2.0 * (k - 7) as f32 / 120.0).exp(), GesturePhase::Moved, true),
                    120 => (0.0, GesturePhase::Ended, true),
                    _ => continue,
                };
                rt.wheel_event(wheel(toward(down) * by).phase(phase).precise(true).momentum(momentum));
            }
        }
        Input::Fling { down } => fling(rt, toward(down), frame, gap),
        Input::FlingWhileGrowing => fling(rt, toward(true), frame, gap),
        Input::AppendsWhileFlinging => fling(rt, toward(false), frame, gap),
        Input::Touch { down } => {
            // The finger starts inside the viewport and goes on past the window.
            let start = rt.viewport.1 - 20.0;
            let y = start + toward(down) * 9_000.0 * to as f32;
            match frame {
                0 => rt.touch(1, TouchPhase::Started, 150.0, start, from),
                1..=6 => rt.touch(1, TouchPhase::Moved, 150.0, y, to),
                7 => rt.touch(1, TouchPhase::Ended, 150.0, y - toward(down) * 9_000.0 * gap, from),
                _ => {}
            }
        }
        Input::Notches { .. } | Input::NotchesAsRowsJoin => {
            let down = input != Input::Notches { down: false };
            for _ in ticks(100.0).filter(|&k| k < 50) {
                rt.wheel_event(wheel(toward(down) * 120.0).notch(true));
            }
        }
        Input::Pages { down } => {
            for _ in ticks(30.0).filter(|&k| k < 30) {
                let key = if down { Key::PageDown } else { Key::PageUp };
                rt.key(KeyEvent { key, mods: Mods::default() });
            }
        }
        Input::HomeEnd => {
            if let Some(key) = match frame { 5 | 45 => Some(Key::End), 25 => Some(Key::Home), _ => None } {
                rt.key(KeyEvent { key, mods: Mods::default() });
            }
        }
        Input::Glides => match frame {
            2 => rt.update(|_, tx| tx.scroll_to("scroll", 0.0, 1.0e8)),
            32 => rt.update(|_, tx| tx.scroll_to("scroll", 0.0, 0.0)),
            _ => {}
        },
        Input::Jumps | Input::JumpsAsRowsJoin => {
            if let Some(y) = match frame { 5 => Some(1.0e8), 20 => Some(0.0), 35 => Some(12_000.0), 36 => Some(3_000.0), _ => None } {
                rt.update(|s, tx| {
                    if input == Input::JumpsAsRowsJoin { s.rows += 1; }
                    tx.scroll_to_instant("scroll", 0.0, y);
                });
            }
        }
        Input::Bar => {
            let max = rt.scroll.scrolls.values().next().expect("one viewport").max as f32;
            let at = match frame {
                2..=6 => Some((frame - 1) as f32 / 5.0),
                22..=26 => Some((26 - frame) as f32 / 5.0),
                _ => None,
            };
            if let Some(at) = at {
                rt.update(|_, tx| tx.scroll_bar_to("scroll", 0.0, max * at));
            }
        }
        Input::Grows => {}
        Input::Appends => {}
    }
    if matches!(input, Input::Grows | Input::FlingWhileGrowing) && frame == 12 {
        rt.set_viewport((300.0, 1_200.0), 2.0);
    }
    if matches!(input, Input::Appends | Input::AppendsWhileFlinging | Input::NotchesAsRowsJoin) && frame >= 2 {
        rt.update(|s, _| s.rows += 3);
    }
}

/// Fingers moving 9,000 points a second for six frames, then lifting.
fn fling(rt: &mut Runtime<List>, sign: f32, frame: usize, gap: f32) {
    let (by, phase) = match frame {
        0 => (9_000.0 * gap, GesturePhase::Began),
        1..=6 => (9_000.0 * gap, GesturePhase::Moved),
        7 => (0.0, GesturePhase::Ended),
        _ => return,
    };
    rt.wheel_event(wheel(sign * by).phase(phase).precise(true));
}

/// The blank strip `(from, to)` in the part of the viewport the list's content reaches, if any,
/// how far the mounted rows reach past the viewport where the list goes on, and what is wrong
/// with the heading of the section at the top, if anything.
fn drawn(rt: &Runtime<List>) -> (Option<(f32, f32)>, f32, Option<String>) {
    let (mut view, mut list) = (None, None);
    let mut rows = Vec::new();
    for e in rt.elements().into_iter().filter(|e| !e.exiting) {
        let span = (e.rect[1], e.rect[1] + e.rect[3]);
        match e.key.as_deref() {
            Some("scroll") => view = Some(span),
            Some("rows") => list = Some(span),
            Some(key) => {
                if let Some(id) = key.strip_prefix("row-") {
                    let id = id.parse::<usize>().expect("a row");
                    // An old row fading in from nothing leaves its place as blank as a missing one.
                    if e.opacity > 0.5 || id >= ROWS { rows.push((id, span)); }
                }
            }
            None => {}
        }
    }
    let (view, list) = (view.expect("viewport"), list.expect("list"));
    rows.sort_by(|a, b| a.1.0.total_cmp(&b.1.0));
    let heights = rt.state.heights;
    // A heading held at the top stands apart from the rows mounted around the viewport.
    let first = rows.iter().filter(|r| !heights.is_heading(r.0)).min_by_key(|r| r.0).copied();
    // The list is drawn from its first mounted row, so rows missing above it don't show in its frame.
    let goes_on_above = first.is_some_and(|r| r.0 > usize::from(heights.is_heading(0)));
    let (top, bottom) = (if goes_on_above { view.0 } else { view.0.max(list.0) }, view.1.min(list.1));
    let (mut y, mut blank) = (top, None);
    for &(_, (from, to)) in &rows {
        if from > y + 0.5 && y < bottom - 0.5 {
            blank = blank.or(Some((y, from.min(bottom))));
        }
        y = y.max(to);
    }
    if y < bottom - 0.5 {
        blank = blank.or(Some((y, bottom)));
    }
    let above = first.filter(|_| goes_on_above).map_or(f32::INFINITY, |r| view.0 - r.1.0);
    let below = rows.last().filter(|r| r.0 + 1 < rt.state.rows).map_or(f32::INFINITY, |r| r.1.1 - view.1);
    let heading = rows.iter().filter(|r| !heights.is_heading(r.0) && r.1.1 > top + 0.5).min_by_key(|r| r.0)
        .map(|r| r.0 / SECTION * SECTION).filter(|&i| heights.is_heading(i))
        .and_then(|i| {
            let span = |i: usize| rows.iter().find(|r| r.0 == i).map(|r| r.1);
            // The next heading, or the list's end pulled this far up, pushes it out from below. A
            // heading that joins is as tall as it has grown.
            let end = span(i + SECTION).map_or(list.1, |next| next.0);
            let Some((from, to)) = span(i) else { return Some(format!("{i} is missing")) };
            let place = top.min(end - (to - from));
            ((from - place).abs() > 0.5).then(|| format!("{i} is at {from}, not {place}"))
        });
    (blank, above.min(below), heading)
}

/// A stored list builds every child each commit, so it skips the plain 60 Hz run, whose frames
/// the late-frame run repeats. So does the list with headings, whose rows are the mixed ones.
fn every_frame_is_filled(stored: bool, heights: Heights) {
    let mut failures = Vec::new();
    let mut closest = (f32::INFINITY, String::new());
    for &(input, start, height) in CASES {
        for cadence in [Cadence::Hz60, Cadence::Hz120, Cadence::Hitch] {
            if (stored || heights.is_heading(0)) && cadence == Cadence::Hz60 {
                continue;
            }
            let case = format!("{input:?} from {start:?}, viewport {height}, {heights:?} rows, {cadence:?}");
            let stick_bottom = matches!(input, Input::Appends | Input::AppendsWhileFlinging);
            let list = List { rows: ROWS, heights, stored, stick_bottom };
            let mut rt = Runtime::new(list, view, (300.0, height), Env::new(true, 2.0));
            match input {
                Input::Momentum { .. } => rt.core_mut().enable_host_trackpad(),
                _ => rt.set_trackpad_momentum(true),
            }
            if input == Input::JumpsAsRowsJoin {
                rt.set_system_reduced_motion(true);
            }
            rt.frame(0.0);
            let y = match start {
                Start::Top => 200.0,
                Start::Middle => ROWS as f32 * heights.estimate() / 2.0,
                Start::End => 1.0e8,
            };
            rt.update(|_, tx| tx.scroll_to_instant("scroll", 0.0, y));
            for _ in 0..30 {
                advance_by(&mut rt, 1.0 / 60.0);
            }
            rt.pointer_move(150.0, 50.0);
            let (mut time, mut travel) = (0.0, 0.0);
            // A short list's half viewport of new rows, or rows far under their estimate, can
            // be less than one step scrolls; a far jump lands on rows never measured.
            let picked_in_time = height == 300.0 && !matches!(heights, Heights::Small);
            for frame in 0..FRAMES {
                let gap = cadence.gap(frame);
                let before = offset(&rt);
                deliver(&mut rt, input, frame, time, time + gap);
                let late = LATE_FILLS.get();
                advance_by(&mut rt, gap);
                if picked_in_time && LATE_FILLS.get() != late {
                    failures.push(format!("{case}, frame {frame}: the step scrolled past the rows picked for it"));
                    break;
                }
                travel += (offset(&rt) - before).abs();
                time += gap;
                let (blank, margin, heading) = drawn(&rt);
                if picked_in_time && margin < closest.0 {
                    closest = (margin, format!("{case}, frame {frame}"));
                }
                let uncovered = rt.core().virtual_viewport_uncovered();
                if blank.is_some() || uncovered || heading.is_some() {
                    failures.push(format!("{case}, frame {frame}: blank {blank:?}, uncovered {uncovered}, heading {heading:?}"));
                    break;
                }
            }
            // A list pulled past its end and let back travels least.
            if input != Input::Grows && travel < 50.0 {
                failures.push(format!("{case}: moved only {travel} points"));
            }
        }
    }
    assert!(failures.is_empty(), "closest {closest:?}\n{} cases failed:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn a_moving_list_of_even_rows_keeps_its_viewport_filled() {
    every_frame_is_filled(false, Heights::Even);
}

#[test]
fn a_moving_list_of_mixed_rows_keeps_its_viewport_filled() {
    every_frame_is_filled(false, Heights::Mixed);
}

#[test]
fn a_moving_list_keeps_its_viewport_filled_and_its_heading_at_the_top() {
    every_frame_is_filled(false, Heights::Headed);
}

#[test]
fn a_moving_list_of_rows_far_under_their_estimate_keeps_its_viewport_filled() {
    every_frame_is_filled(false, Heights::Small);
}

#[test]
fn a_moving_stored_list_of_even_rows_keeps_its_viewport_filled() {
    every_frame_is_filled(true, Heights::Even);
}

#[test]
fn a_moving_stored_list_of_rows_far_under_their_estimate_keeps_its_viewport_filled() {
    every_frame_is_filled(true, Heights::Small);
}
