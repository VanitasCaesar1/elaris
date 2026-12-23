//! Virtual lists keep the view filled while they move: every frame of every way a list scrolls is
//! drawn with rows wherever the list's content reaches into the viewport. In the ordinary cases the
//! rows picked before a frame's scroll step are enough; elsewhere the frame mounts more after it.

use super::*;
use crate::el::{GrowthSpec, ScrollSpec};
use crate::frame::clock::advance_by;
use crate::runtime::frame::LATE_FILLS;
use crate::{GesturePhase, Key, KeyEvent, Mods, TouchPhase, WheelEvent};

/// Rows at the start, enough that the fastest fling stays clear of the far end.
const ROWS: usize = 400;
const FRAMES: usize = 60;

#[derive(Clone, Copy, Debug)]
enum Heights {
    /// Every row as estimated.
    Even,
    /// 20 to 60 points around a 30 point estimate.
    Mixed,
    /// A tenth of the estimate.
    Small,
}

impl Heights {
    fn estimate(self) -> f32 {
        match self {
            Heights::Even | Heights::Mixed => 30.0,
            Heights::Small => 200.0,
        }
    }

    fn of(self, i: usize) -> f32 {
        match self {
            Heights::Even => 30.0,
            Heights::Mixed => 20.0 + (i * 7 % 41) as f32,
            Heights::Small => 20.0,
        }
    }
}

struct List {
    rows: usize,
    heights: Heights,
    /// `El::virtualize` over children rather than `El::virtual_rows`.
    stored: bool,
    stick_bottom: bool,
}

fn view(s: &List, _: &mut Cx<List>) -> El {
    let rows = col().key("rows").w_full().growth(GrowthSpec::default());
    let rows = if s.stored {
        rows.virtualize(s.heights.estimate())
            .children((0..s.rows).map(|i| el().key(format!("row-{i}")).w_full().h(s.heights.of(i))))
    } else {
        rows.virtual_rows(s.rows, s.heights.estimate(), |_: &List, i| format!("row-{i}").into(),
            |s: &List, i| el().w_full().h(s.heights.of(i)))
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
    /// Page Down or Page Up repeating 30 times a second.
    Pages { down: bool },
    HomeEnd,
    Glides,
    Jumps,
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
    (Input::Pages { down: true }, Start::Middle, 300.0),
    (Input::Pages { down: false }, Start::Middle, 300.0),
    (Input::HomeEnd, Start::Middle, 300.0),
    (Input::Glides, Start::Middle, 300.0),
    (Input::Jumps, Start::Middle, 300.0),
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
        Input::Notches { down } => {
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
        Input::Jumps => {
            if let Some(y) = match frame { 5 => Some(1.0e8), 20 => Some(0.0), 35 => Some(12_000.0), 36 => Some(3_000.0), _ => None } {
                rt.update(|_, tx| tx.scroll_to_instant("scroll", 0.0, y));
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
    if matches!(input, Input::Appends | Input::AppendsWhileFlinging) && frame >= 2 {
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
/// and how far the mounted rows reach past the viewport where the list goes on.
fn drawn(rt: &Runtime<List>) -> (Option<(f32, f32)>, f32) {
    let (mut view, mut list) = (None, None);
    let mut rows = Vec::new();
    for e in rt.elements().into_iter().filter(|e| !e.exiting) {
        let span = (e.rect[1], e.rect[1] + e.rect[3]);
        match e.key.as_deref() {
            Some("scroll") => view = Some(span),
            Some("rows") => list = Some(span),
            Some(key) => {
                if let Some(id) = key.strip_prefix("row-") {
                    rows.push((id.parse::<usize>().expect("a row"), span));
                }
            }
            None => {}
        }
    }
    let (view, list) = (view.expect("viewport"), list.expect("list"));
    rows.sort_by(|a, b| a.1.0.total_cmp(&b.1.0));
    let goes_on_above = rows.first().is_some_and(|r| r.0 > 0);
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
    let above = rows.first().filter(|r| r.0 > 0).map_or(f32::INFINITY, |r| view.0 - r.1.0);
    let below = rows.last().filter(|r| r.0 + 1 < rt.state.rows).map_or(f32::INFINITY, |r| r.1.1 - view.1);
    (blank, above.min(below))
}

/// A stored list builds every child each commit, so it runs without 120 Hz, whose frames move half
/// as far as 60 Hz ones.
fn every_frame_is_filled(stored: bool, heights: Heights) {
    let (failures, closest) = failing(CASES, stored, heights);
    assert!(failures.is_empty(), "closest {closest:?}\n{} cases failed:\n{}", failures.len(), failures.join("\n"));
}

fn failing(cases: &[(Input, Start, f32)], stored: bool, heights: Heights) -> (Vec<String>, (f32, String)) {
    let mut failures = Vec::new();
    let mut closest = (f32::INFINITY, String::new());
    for &(input, start, height) in cases {
        for cadence in [Cadence::Hz60, Cadence::Hz120, Cadence::Hitch] {
            if stored && cadence == Cadence::Hz120 {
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
                let (blank, margin) = drawn(&rt);
                if picked_in_time && margin < closest.0 {
                    closest = (margin, format!("{case}, frame {frame}"));
                }
                let uncovered = rt.core().virtual_viewport_uncovered();
                if blank.is_some() || uncovered {
                    failures.push(format!("{case}, frame {frame}: blank {blank:?}, uncovered {uncovered}"));
                    break;
                }
            }
            // A list pulled past its end and let back travels least.
            if input != Input::Grows && travel < 50.0 {
                failures.push(format!("{case}: moved only {travel} points"));
            }
        }
    }
    (failures, closest)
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

/// Inputs the table leaves out in a short viewport, and far jumps in a tall one.
const MORE: &[(Input, Start, f32)] = &[
    (Input::Momentum { speed: 8_000.0, down: false }, Start::Middle, 100.0),
    (Input::Touch { down: false }, Start::Middle, 100.0),
    (Input::Notches { down: false }, Start::Middle, 100.0),
    (Input::Appends, Start::End, 100.0),
    (Input::AppendsWhileFlinging, Start::End, 100.0),
    (Input::Pages { down: true }, Start::Middle, 100.0),
    (Input::Pages { down: false }, Start::Middle, 100.0),
    (Input::HomeEnd, Start::Middle, 100.0),
    (Input::Glides, Start::Middle, 100.0),
    (Input::Jumps, Start::Middle, 100.0),
    (Input::Bar, Start::Top, 100.0),
    (Input::Fling { down: false }, Start::Middle, 900.0),
    (Input::Notches { down: false }, Start::Middle, 900.0),
    (Input::Notches { down: true }, Start::Top, 900.0),
    (Input::HomeEnd, Start::Middle, 900.0),
    (Input::Glides, Start::Middle, 900.0),
    (Input::Jumps, Start::Middle, 900.0),
    (Input::Bar, Start::Top, 900.0),
];

#[test]
fn probe_more_cases_keep_the_viewport_filled() {
    let mut all = Vec::new();
    for (stored, heights) in [(false, Heights::Even), (false, Heights::Mixed), (false, Heights::Small), (true, Heights::Even), (true, Heights::Small)] {
        for line in failing(MORE, stored, heights).0 {
            all.push(format!("stored {stored}: {line}"));
        }
    }
    assert!(all.is_empty(), "{} more cases failed:\n{}", all.len(), all.join("\n"));
}

struct Fade {
    rows: usize,
    fades: bool,
    stored: bool,
    hears: bool,
    mounted: Vec<usize>,
}

fn fade_row(s: &Fade, i: usize) -> El {
    let mut row = el().w_full().h(20.0);
    if s.fades {
        row = row.transition(crate::Transition::opacity());
    }
    if s.hears {
        row = row.on_mount(move |s: &mut Fade, _: &mut crate::Tx| s.mounted.push(i));
    }
    row
}

fn fade_view(s: &Fade, _: &mut Cx<Fade>) -> El {
    let rows = col().key("rows").w_full().growth(GrowthSpec::default());
    let rows = if s.stored {
        rows.virtualize(200.0).children((0..s.rows).map(|i| fade_row(s, i).key(format!("row-{i}"))))
    } else {
        rows.virtual_rows(s.rows, 200.0, |_: &Fade, i| format!("row-{i}").into(), fade_row)
    };
    col().w_full().h_full().child(
        col().key("scroll").w_full().h_full().scroll(ScrollSpec { stick_bottom: false }).child(rows),
    )
}

/// The rows in view as `(id, top, bottom, opacity)`.
fn shown(rt: &Runtime<Fade>) -> Vec<(usize, f32, f32, f32)> {
    let mut rows = Vec::new();
    for e in rt.elements().into_iter().filter(|e| !e.exiting) {
        let Some(id) = e.key.as_deref().and_then(|k| k.strip_prefix("row-")) else { continue };
        let (top, bottom) = (e.rect[1], e.rect[1] + e.rect[3]);
        if bottom > 0.5 && top < 299.5 {
            rows.push((id.parse::<usize>().expect("a row"), top, bottom, e.opacity));
        }
    }
    rows.sort_by(|a, b| a.1.total_cmp(&b.1));
    rows
}

/// An instant far jump onto rows a tenth of their estimate, a row joining in the same frame when
/// `joins`: what each frame after it draws.
fn jump(name: &str, joins: bool, reduced: bool, list: Fade) -> String {
    let mut rt = Runtime::new(list, fade_view, (300.0, 300.0), Env::new(true, 2.0));
    if reduced {
        rt.set_system_reduced_motion(true);
    }
    rt.frame(0.0);
    for y in [40_000.0_f32, 1.0e8, 0.0] {
        rt.update(|_, tx| tx.scroll_to_instant("scroll", 0.0, y));
        for _ in 0..30 {
            advance_by(&mut rt, 1.0 / 60.0);
        }
    }
    let late = LATE_FILLS.get();
    rt.update(|s, tx| {
        if joins {
            s.rows += 1;
        }
        tx.scroll_to_instant("scroll", 0.0, 12_000.0);
    });
    let mut out = format!("JUMP {name}:");
    for frame in 0..18 {
        let asks = advance_by(&mut rt, 1.0 / 60.0);
        let rows = shown(&rt);
        let (mut y, mut blank, mut faintest) = (0.0_f32, 0.0_f32, 1.0_f32);
        for r in &rows {
            blank += (r.1 - y).max(0.0);
            y = y.max(r.2);
            faintest = faintest.min(r.3);
        }
        blank += (300.0 - y).max(0.0);
        let untold = rows.iter().filter(|r| rt.state.hears && !rt.state.mounted.contains(&r.0)).count();
        out += &format!(
            "\n  JUMP frame {frame}: {} rows in view, blank {blank:.1}, faintest {faintest:.2}, late fills {}, rows without their on_mount {untold}, asks for another frame {asks}",
            rows.len(), LATE_FILLS.get() - late,
        );
    }
    out
}

#[test]
fn probe_what_a_late_fill_draws() {
    let mut out = Vec::new();
    for stored in [false, true] {
        let list = |fades: bool, hears: bool| Fade { rows: ROWS, fades, stored, hears, mounted: Vec::new() };
        out.push(jump(&format!("stored {stored}, plain rows"), false, false, list(false, false)));
        out.push(jump(&format!("stored {stored}, rows fade in"), false, false, list(true, false)));
        out.push(jump(&format!("stored {stored}, rows fade in, one joins"), true, false, list(true, false)));
        out.push(jump(&format!("stored {stored}, reduced motion, one joins"), true, true, list(false, false)));
        out.push(jump(&format!("stored {stored}, rows hear their mount"), false, false, list(false, true)));
    }
    panic!("probe\n{}", out.join("\n"));
}

/// A list of 40 rows above 200 points of other content. Row 33 is a line of text that wraps when
/// the window narrows, or a row that grows.
struct Page {
    wraps: bool,
    taller: bool,
}

fn page_view(_: &Page, _: &mut Cx<Page>) -> El {
    let rows = col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(
        40, 30.0, |_: &Page, i| format!("row-{i}").into(),
        |s: &Page, i| {
            if i == 33 && s.wraps {
                col().w_full().child(crate::text("word ".repeat(24)).wrap())
            } else {
                el().w_full().h(if i == 33 && s.taller { 90.0 } else { 30.0 })
            }
        },
    );
    col().w_full().h_full().child(
        col().key("scroll").w_full().h_full().scroll(ScrollSpec { stick_bottom: false })
            .child(rows).child(el().key("foot").w_full().h(200.0)),
    )
}

fn page_tops(rt: &Runtime<Page>) -> Vec<(String, f32)> {
    let mut rows = Vec::new();
    for e in rt.elements().into_iter().filter(|e| !e.exiting) {
        let Some(key) = e.key.clone() else { continue };
        if (key.starts_with("row-") || key == "foot") && e.rect[1] + e.rect[3] > 0.0 && e.rect[1] < 300.0 {
            rows.push((key, e.rect[1]));
        }
    }
    rows.sort_by(|a, b| a.1.total_cmp(&b.1));
    rows
}

/// A reader past the list's own last window position, other content below it in view, and row 33
/// above the view getting taller: by its own change, then by the window narrowing.
#[test]
fn probe_a_row_above_a_reader_past_the_lists_end() {
    let mut out = Vec::new();
    for wraps in [false, true] {
        let mut rt = Runtime::new(Page { wraps, taller: false }, page_view, (900.0, 300.0), Env::new(true, 2.0));
        rt.frame(0.0);
        for y in [1.0e8_f32, 1_085.0] {
            rt.update(|_, tx| tx.scroll_to_instant("scroll", 0.0, y));
            for _ in 0..40 {
                advance_by(&mut rt, 1.0 / 60.0);
            }
        }
        let before = page_tops(&rt);
        if wraps {
            rt.set_viewport((300.0, 300.0), 2.0);
        } else {
            rt.update(|s, _| s.taller = true);
        }
        let mut furthest = 0.0_f32;
        for _ in 0..40 {
            advance_by(&mut rt, 1.0 / 60.0);
            let now = page_tops(&rt);
            for (key, top) in &before {
                if let Some(row) = now.iter().find(|r| r.0 == *key) {
                    furthest = if (row.1 - top).abs() > furthest.abs() { row.1 - top } else { furthest };
                }
            }
        }
        let by = if wraps { "the window narrowing" } else { "its own change" };
        out.push(format!("PAGE row 33 taller by {by}: the view moved {furthest:.1} pt; {before:?} became {:?}", page_tops(&rt)));
    }
    panic!("probe\n{}", out.join("\n"));
}

/// 30 point rows, as estimated.
struct Feed {
    rows: usize,
    fades: bool,
}

fn feed_view(s: &Feed, _: &mut Cx<Feed>) -> El {
    let rows = col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(
        s.rows, 30.0, |_: &Feed, i| format!("row-{i}").into(),
        |s: &Feed, _| {
            let row = el().w_full().h(30.0);
            if s.fades { row.transition(crate::Transition::opacity()) } else { row }
        },
    );
    col().w_full().h_full().child(
        col().key("scroll").w_full().h_full().scroll(ScrollSpec { stick_bottom: false }).child(rows),
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Joins {
    Never,
    Once,
    Always,
}

/// A fling or a wheel in a list, rows joining its far end in every frame when `joins`: how much of
/// the viewport each frame leaves blank, and how much shows only rows under half opacity.
fn feed(name: &str, height: f32, notches: bool, joins: Joins, reduced: bool, fades: bool) -> String {
    let mut rt = Runtime::new(Feed { rows: ROWS, fades }, feed_view, (300.0, height), Env::new(true, 2.0));
    if reduced {
        rt.set_system_reduced_motion(true);
    }
    rt.set_trackpad_momentum(true);
    rt.frame(0.0);
    rt.update(|_, tx| tx.scroll_to_instant("scroll", 0.0, 3_000.0));
    for _ in 0..60 {
        advance_by(&mut rt, 1.0 / 60.0);
    }
    rt.pointer_move(150.0, 50.0);
    let gap = 1.0 / 60.0_f32;
    let mut lines = Vec::new();
    let (mut faint_frames, mut most_faint, mut most_blank, mut fills) = (0, 0.0_f32, 0.0_f32, 0);
    let at = |rt: &Runtime<Feed>| rt.scroll.scrolls.values().next().expect("one viewport").offset;
    let from = at(&rt);
    for frame in 0..60 {
        if notches {
            if frame < 30 {
                for _ in 0..if frame % 3 == 2 { 1 } else { 2 } {
                    rt.wheel_event(wheel(-120.0).notch(true));
                }
            }
        } else {
            match frame {
                0 => rt.wheel_event(wheel(-9_000.0 * gap).phase(GesturePhase::Began).precise(true)),
                1..=6 => rt.wheel_event(wheel(-9_000.0 * gap).phase(GesturePhase::Moved).precise(true)),
                7 => rt.wheel_event(wheel(0.0).phase(GesturePhase::Ended).precise(true)),
                _ => {}
            }
        }
        if joins == Joins::Always && frame >= 2 {
            rt.update(|s, _| s.rows += 3);
        }
        if joins == Joins::Once && frame == 12 {
            rt.update(|s, _| s.rows += 1);
        }
        let late = LATE_FILLS.get();
        advance_by(&mut rt, f64::from(gap));
        let filled = LATE_FILLS.get() - late;
        fills += filled;
        let mut rows: Vec<(f32, f32, f32)> = rt.elements().into_iter().filter(|e| !e.exiting)
            .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("row-")))
            .map(|e| (e.rect[1].max(0.0), (e.rect[1] + e.rect[3]).min(height), e.opacity))
            .filter(|r| r.1 > r.0).collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut y, mut blank, mut faint) = (0.0_f32, 0.0_f32, 0.0_f32);
        for r in &rows {
            blank += (r.0 - y).max(0.0);
            y = y.max(r.1);
            if r.2 < 0.5 { faint += r.1 - r.0; }
        }
        blank += (height - y).max(0.0);
        let faintest = rows.iter().fold(1.0_f32, |a, r| a.min(r.2));
        if faint > 0.5 { faint_frames += 1; }
        most_faint = most_faint.max(faint);
        most_blank = most_blank.max(blank);
        if (faint > 0.5 || blank > 0.5) && lines.len() < 6 {
            lines.push(format!("FEED   frame {frame}: blank {blank:.1}, under half opacity {faint:.1} of {height}, faintest {faintest:.2}, second draws {filled}"));
        }
    }
    let went = at(&rt) - from;
    lines.insert(0, format!("FEED {name}: went {went:.0}, second draws {fills}, frames with a faint strip {faint_frames}, largest {most_faint:.1}, largest blank {most_blank:.1}"));
    lines.join("\n")
}

#[test]
fn probe_rows_joining_while_a_list_moves() {
    let mut out = Vec::new();
    for (height, notches) in [(100.0, false), (100.0, true), (300.0, false), (300.0, true)] {
        let by = if notches { "wheel" } else { "fling" };
        for (what, joins, reduced, fades) in [
            ("plain rows, rows joining", Joins::Always, false, false),
            ("rows that fade in, none joining", Joins::Never, false, true),
            ("rows that fade in, one row joining once", Joins::Once, false, true),
            ("rows that fade in, rows joining", Joins::Always, false, true),
            ("reduced motion, none joining", Joins::Never, true, false),
            ("reduced motion, one row joining once", Joins::Once, true, false),
            ("reduced motion, rows joining", Joins::Always, true, false),
        ] {
            out.push(feed(&format!("{by}, viewport {height}, {what}"), height, notches, joins, reduced, fades));
        }
    }
    panic!("probe\n{}", out.join("\n"));
}
