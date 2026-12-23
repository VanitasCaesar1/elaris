//! A focus group's keys, typed letters and Tab reach virtual rows that have no nodes.

use super::*;
use crate::{Cx, El, Env, GrowthSpec, Mods, Runtime, ScrollSpec, col, el, row};

const ROW: f32 = 40.0;
const VIEW: [f32; 2] = [20.0, 220.0];

/// A long list between two buttons. Every tenth row is a heading without a control, and the ones
/// halfway between hold two.
struct S {
    rows: usize,
    role: &'static str,
    /// Children the view builds (`El::virtualize`) instead of rows by index.
    eager: bool,
    overscan: Option<(f32, f32)>,
    selected: Option<usize>,
    headers: Vec<usize>,
    /// The list gives its rows' labels (`El::virtual_row_labels`).
    labels: bool,
    built: std::cell::Cell<usize>,
    pressed: Vec<String>,
}

impl Default for S {
    fn default() -> Self {
        S { rows: 1000, role: "listbox", eager: false, overscan: None, selected: None, headers: Vec::new(), labels: false, built: Default::default(), pressed: Vec::new() }
    }
}

fn name(i: usize) -> String {
    match i { 703 => "Zebra".into(), 804 => "Zebu".into(), _ => format!("Row {i}") }
}

/// The names of row `i`'s controls.
fn names(i: usize) -> Vec<String> {
    match i % 10 { 0 => Vec::new(), 5 => vec![format!("L{i}"), format!("R{i}")], _ => vec![name(i)] }
}

fn button(name: String, selected: bool) -> El {
    let pressed = name.clone();
    el().key(name.clone()).label(name).size(80.0, 20.0).focusable(true).focus_selected(selected)
        .on_press(move |s: &mut S| s.pressed.push(pressed.clone()))
}

fn list_row(s: &S, i: usize) -> El {
    s.built.set(s.built.get() + 1);
    row().h(ROW).w_full().children(names(i).into_iter().map(|name| {
        let control = button(name, s.selected == Some(i));
        if s.role == "tablist" { control.role("tab") } else { control }
    }))
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let rows = col().key("rows").w_full().role(s.role).growth(GrowthSpec::default()).focus_group()
        .virtual_selected_row(s.selected.map(|i| format!("r{i}")).as_deref())
        .virtual_sticky_headers(s.headers.iter().copied());
    let rows = if s.eager {
        rows.virtualize(ROW).children((0..s.rows).map(|i| list_row(s, i).key(format!("r{i}"))))
    } else {
        rows.virtual_rows(s.rows, ROW, |_: &S, i| format!("r{i}").into(), list_row)
    };
    let rows = if s.labels {
        rows.virtual_row_labels(|_: &S, i| names(i).pop().unwrap_or_default().into())
    } else {
        rows
    };
    let rows = match s.overscan { Some((over, edge)) => rows.virtual_overscan(over, edge), None => rows };
    col().size(200.0, 240.0)
        .child(el().key("top").role("banner").child(button("before".into(), false)))
        .child(col().key("viewport").role("navigation").size(200.0, VIEW[1] - VIEW[0]).scroll(ScrollSpec { stick_bottom: false }).child(rows))
        .child(button("after".into(), false))
}

fn runtime(s: S) -> Runtime<S> {
    let mut rt = Runtime::new(s, view, (200.0, 240.0), Env::new(true, 1.0));
    rest(&mut rt);
    rt
}

fn rest(rt: &mut Runtime<S>) {
    assert!((0..300).any(|_| !rt.frame(1.0 / 120.0)), "never rests");
}

fn press(rt: &mut Runtime<S>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    rest(rt);
}

fn focus_on(rt: &mut Runtime<S>, key: &str) {
    let key = key.to_owned();
    rt.update(move |_, tx| tx.focus(key, true));
    rest(rt);
}

/// The focused control's name, which must be wholly in view when it is in the list.
#[track_caller]
fn focused(rt: &Runtime<S>) -> String {
    let i = rt.core().focused_index().expect("focus is on a control that is built");
    let name = rt.core().tree.nodes[i].label.as_deref().unwrap().to_owned();
    if !["before", "after"].contains(&name.as_str()) {
        let [_, y, _, h] = rt.elements().into_iter().find(|e| e.label.as_deref() == Some(name.as_str())).unwrap().rect;
        assert!(y >= VIEW[0] - 0.5 && y + h <= VIEW[1] + 0.5, "{name} is out of view at {y}");
    }
    name
}

#[test]
fn a_groups_keys_reach_rows_that_are_not_built() {
    for (role, eager) in [("tablist", false), ("tablist", true), ("listbox", false), ("listbox", true), ("list", false), ("list", true)] {
        let what = format!("{role}, eager={eager}");
        // The last row, 1000, is a heading.
        let mut rt = runtime(S { rows: 1001, role, eager, ..S::default() });
        focus_on(&mut rt, "Row 1");
        assert!(rt.find("Row 999").is_none(), "{what}: the end is not built");
        press(&mut rt, Key::End);
        assert_eq!(focused(&rt), "Row 999", "{what}: End, past a heading");
        assert!(rt.find("Row 1").is_none(), "{what}: the start is not built");
        press(&mut rt, Key::Down);
        let wraps = role != "list";
        assert_eq!(focused(&rt), if wraps { "Row 1" } else { "Row 999" }, "{what}: Down at the end");
        press(&mut rt, Key::Home);
        assert_eq!(focused(&rt), "Row 1", "{what}: Home, past a heading");
        press(&mut rt, Key::Up);
        assert_eq!(focused(&rt), if wraps { "Row 999" } else { "Row 1" }, "{what}: Up at the start");
        // Tabs are chosen as focus moves; the others wait for Return or Space.
        let chosen: &[&str] = if role == "tablist" { &["Row 999", "Row 1", "Row 1", "Row 999"] } else { &[] };
        assert_eq!(rt.state.pressed, chosen, "{what}");
        press(&mut rt, Key::Text(" ".into()));
        assert_eq!(rt.state.pressed.last(), Some(&focused(&rt)), "{what}: Space presses it");
    }
}

#[test]
fn arrows_go_one_control_at_a_time_where_the_window_ends() {
    // With no overscan every step past the viewport is into a row that isn't built.
    let order: Vec<String> = (0..60).flat_map(names).collect();
    for headers in [vec![], vec![11, 32, 53]] {
        let mut rt = runtime(S { rows: 60, overscan: Some((0.0, 0.0)), headers, ..S::default() });
        focus_on(&mut rt, "Row 1");
        for name in &order[1..] {
            press(&mut rt, Key::Down);
            assert_eq!(focused(&rt), *name);
        }
        for name in order.iter().rev().skip(1) {
            press(&mut rt, Key::Up);
            assert_eq!(focused(&rt), *name);
        }
    }
}

#[test]
fn a_row_with_two_controls_is_entered_at_the_near_one() {
    let mut rt = runtime(S { rows: 996, ..S::default() });
    focus_on(&mut rt, "Row 1");
    press(&mut rt, Key::End);
    assert_eq!(focused(&rt), "R995");
    let mut rt = runtime(S { rows: 16, overscan: Some((0.0, 0.0)), ..S::default() });
    focus_on(&mut rt, "Row 4");
    press(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "L5");
}

#[test]
fn typed_letters_find_a_row_that_is_not_built() {
    for (role, eager, labels) in [("listbox", false, false), ("listbox", true, false), ("tablist", false, false), ("listbox", false, true)] {
        let what = format!("{role}, eager={eager}, labels={labels}");
        let mut rt = runtime(S { role, eager, labels, ..S::default() });
        focus_on(&mut rt, "Row 1");
        assert!(rt.find("Zebra").is_none() && rt.find("Zebu").is_none());
        let typed = |rt: &mut Runtime<S>, letters: &str| {
            rt.kbd.age_type_select(focus_machine::TYPE_SELECT_PAUSE + 0.1);
            for letter in letters.chars() { press(rt, Key::Text(letter.into())); }
        };
        typed(&mut rt, "z");
        assert_eq!(focused(&rt), "Zebra", "{what}");
        typed(&mut rt, "z");
        assert_eq!(focused(&rt), "Zebu", "{what}: the letter again goes on");
        typed(&mut rt, "z");
        assert_eq!(focused(&rt), "Zebra", "{what}: and around");
        if role == "tablist" { assert_eq!(rt.state.pressed, ["Zebra", "Zebu", "Zebra"]); }
        typed(&mut rt, "r905");
        assert_eq!(focused(&rt), "R905", "{what}: the control the letters name");
        typed(&mut rt, "zebu");
        assert_eq!(focused(&rt), "Zebu", "{what}");
        let built = rt.state.built.get();
        typed(&mut rt, "q");
        assert_eq!(focused(&rt), "Zebu", "{what}: nothing starts with it");
        let built = rt.state.built.get() - built;
        assert!(!labels || built < 100, "{what}: a letter built {built} rows to read their labels");
    }
}

#[test]
fn tab_comes_to_a_selected_row_that_is_not_built() {
    let at = |selected| runtime(S { selected, ..S::default() });
    let shift_tab = |rt: &mut Runtime<S>| {
        rt.key(KeyEvent { key: Key::Tab, mods: Mods { shift: true, ..Mods::default() } });
        rest(rt);
    };
    let mut rt = at(Some(501));
    focus_on(&mut rt, "before");
    assert!(rt.find("Row 501").is_none());
    press(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "Row 501");
    press(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after", "the group is one stop");

    let mut rt = at(Some(501));
    focus_on(&mut rt, "after");
    shift_tab(&mut rt);
    assert_eq!(focused(&rt), "Row 501");
    press(&mut rt, Key::Home);
    assert_eq!(focused(&rt), "Row 1");
    press(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "after", "the selected row doesn't take focus back from the group");

    let mut rt = at(Some(501));
    focus_on(&mut rt, "before");
    press(&mut rt, Key::Function(6));
    assert_eq!(focused(&rt), "Row 501", "F6 comes to it too");

    // Nothing selected, or a row that has gone.
    for selected in [None, Some(5000)] {
        let mut rt = at(selected);
        focus_on(&mut rt, "before");
        press(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "Row 1");
    }
}
