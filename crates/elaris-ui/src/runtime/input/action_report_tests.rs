//! Reports of where layout and drawing put elements: the latest one replaces those still queued,
//! and a frame that moves every row of a long list doesn't search the queue for each of them.
use super::{Action, ActionQueue, count_looks};
use crate::{Cx, El, Env, Runtime, ScrollSpec, col, el, row};

/// The kinds of report, then an action that is none.
const KINDS: usize = 4;

/// An action of `kind` for element `path`, telling `value`.
fn action(kind: usize, path: usize, value: usize) -> Action {
    let (path, rect) = (format!("root/{path}"), [value as f32, 0.0, 1.0, 1.0]);
    match kind {
        0 => Action::Layout(path, rect),
        1 => Action::ScreenLayout(path, rect),
        2 => Action::DrawnLayout(path, rect, value.is_multiple_of(2)),
        3 => Action::Visible(path, value.is_multiple_of(2)),
        _ => Action::Hover(path),
    }
}

/// `action`'s kind and element, then all of it.
fn read(action: &Action) -> (usize, String, String) {
    let (kind, path, told) = match action {
        Action::Layout(path, r) => (0, path, format!("{r:?}")),
        Action::ScreenLayout(path, r) => (1, path, format!("{r:?}")),
        Action::DrawnLayout(path, r, live) => (2, path, format!("{r:?} {live}")),
        Action::Visible(path, on) => (3, path, on.to_string()),
        Action::Hover(path) => (KINDS, path, String::new()),
        _ => unreachable!("only the actions this file makes"),
    };
    (kind, path.clone(), told)
}

#[test]
fn a_report_replaces_the_older_one_as_if_it_had_dropped_it_first() {
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut roll = |sides: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % sides
    };
    let (mut dropped, mut twice) = (0, 0);
    for round in 0..4000 {
        // What earlier passes and input left in the queue, then one pass of reports.
        let queued: Vec<_> = (0..roll(12)).map(|value| (roll(KINDS + 1), roll(5), value)).collect();
        let kind = roll(KINDS);
        let pass: Vec<_> = (0..roll(7)).map(|value| (kind, roll(5), 100 + value)).collect();
        let repeated = (0..pass.len()).any(|i| pass[..i].iter().any(|r| r.1 == pass[i].1));

        let mut one_by_one = ActionQueue::default();
        let mut at_once = ActionQueue::default();
        for &(kind, path, value) in &queued {
            one_by_one.push(action(kind, path, value));
            at_once.push(action(kind, path, value));
        }
        for &(kind, path, value) in &pass {
            let report = action(kind, path, value);
            let (_, about, _) = read(&report);
            one_by_one.retain(|a| { let (k, p, _) = read(a); (k, p) != (kind, about.clone()) });
            one_by_one.push(report);
            at_once.push(action(kind, path, value));
        }
        // A pass may say an element could be in it twice when none is.
        at_once.replace_reports(queued.len(), repeated || roll(2) == 0);

        let told = |queue: &ActionQueue| queue.iter().map(read).collect::<Vec<_>>();
        assert_eq!(told(&at_once), told(&one_by_one), "round {round}: {queued:?}, then {pass:?}");
        dropped += usize::from(at_once.len() < queued.len() + pass.len());
        twice += usize::from(repeated);
    }
    assert!(dropped > 500 && twice > 500, "too few rounds replace anything: {dropped}, {twice}");
}

#[derive(Default)]
struct S {
    layout: Vec<(usize, [f32; 4])>,
    screen: Vec<(usize, [f32; 4])>,
    drawn: Vec<(usize, [f32; 4])>,
    visible: Vec<(usize, bool)>,
}

/// An element that hears all four reports.
fn heard(i: usize) -> El {
    el().key(i.to_string())
        .on_layout(move |s: &mut S, r| s.layout.push((i, r)))
        .on_screen_layout(move |s: &mut S, r| s.screen.push((i, r)))
        .on_drawn_layout(move |s: &mut S, r| s.drawn.push((i, r)))
        .on_visible(move |s: &mut S, on, _| s.visible.push((i, on)))
}

#[test]
fn a_frame_that_moves_every_row_looks_at_each_report_a_few_times() {
    const ROWS: usize = 300;
    fn list(_: &S, _: &mut Cx<S>) -> El {
        col().key("list").size(200.0, 200.0).scroll(ScrollSpec::default()).children((0..ROWS).map(|i| heard(i).w_full().h(20.0)))
    }
    let mut rt = Runtime::new(S::default(), list, (200.0, 200.0), Env::new(true, 1.0));
    for _ in 0..3 { rt.frame(1.0 / 60.0); }
    rt.state = S::default();
    rt.set_wheel_glide(false);
    rt.wheel(100.0, 100.0, -60.0);
    let (_, looks) = count_looks(|| for _ in 0..3 { rt.frame(1.0 / 60.0); });
    // Every row heard its new place once from each kind, in order.
    let moved: Vec<_> = (0..ROWS).map(|i| (i, [0.0, i as f32 * 20.0 - 60.0, 200.0, 20.0])).collect();
    assert_eq!((&rt.state.layout, &rt.state.screen, &rt.state.drawn), (&moved, &moved, &moved));
    assert_eq!(rt.state.visible, [(0, false), (1, false), (2, false), (10, true), (11, true), (12, true)]);
    assert!(looks <= 20 * ROWS, "{looks} looks at queued actions to report {ROWS} rows");
}

#[test]
fn moves_between_frames_reach_each_element_once_with_the_latest_place() {
    fn pair(_: &S, _: &mut Cx<S>) -> El {
        row().children((0..2).map(|i| heard(i).size(50.0, 20.0)))
    }
    let mut rt = Runtime::new(S::default(), pair, (200.0, 200.0), Env::new(true, 1.0));
    for _ in 0..3 { rt.frame(1.0 / 60.0); }
    rt.state = S::default();
    // A window dragged faster than it draws.
    for x in [10.0, 20.0, 30.0] { rt.set_window_origin((x, 5.0)); }
    for _ in 0..3 { rt.frame(1.0 / 60.0); }
    assert_eq!(rt.state.screen, [(0, [30.0, 5.0, 50.0, 20.0]), (1, [80.0, 5.0, 50.0, 20.0])]);
    assert!(rt.state.layout.is_empty() && rt.state.drawn.is_empty() && rt.state.visible.is_empty());
}
