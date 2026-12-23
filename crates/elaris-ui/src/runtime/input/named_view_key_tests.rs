//! The page keys, Space and the arrows with focus on or in an element that names the viewport
//! they scroll (`El::keys_scroll`): a pane whose list lies beside its search field, not around it.
use super::*;
use std::cell::Cell;

use crate::{Cx, El, Env, Key, KeyEvent, Mods, ScrollSpec, TextEdit, TextStyle, col, el, row, text_input};

/// What the pane names, and how tall its header and its list are.
struct Window {
    names: Option<&'static str>,
    header: f32,
    rows: usize,
    query: TextEdit,
    builds: Cell<usize>,
}

fn list(key: &'static str, rows: usize) -> El {
    col().key(key).w_full().grow(1.0).min_h(100.0).scroll(ScrollSpec { stick_bottom: false })
        .children((0..rows).map(|i| el().key(format!("{key}{i}")).w_full().h(40.0).min_h(40.0)))
}

/// A sidebar with a long list, first in the tree, beside a pane that takes focus around a header
/// with a search field and the list under it. The pane's page scrolls once it is too short for both.
fn window(s: &Window, _: &mut Cx<Window>) -> El {
    s.builds.set(s.builds.get() + 1);
    let field = text_input(&s.query, TextStyle::new(14.0, 400.0)).single_line().key("field").w_full().h(24.0)
        .on_edit(|s: &mut Window| &mut s.query);
    let page = col().key("page").w_full().h_full().min_h(0.0).scroll(ScrollSpec { stick_bottom: false })
        .child(col().key("header").w_full().h(s.header).min_h(s.header).child(field))
        .child(list("list", s.rows));
    let pane = col().key("pane").grow(1.0).h_full().min_h(0.0).focusable(true).child(page);
    let pane = match s.names { Some(key) => pane.keys_scroll(key), None => pane };
    row().key("root").w_full().h_full()
        .child(col().key("side").w(100.0).h_full().min_h(0.0).child(list("tabs", 50)))
        .child(pane)
}

const SIDE: (f32, f32) = (50.0, 100.0);
/// On the pane's header, beside its list.
const PANE: (f32, f32) = (300.0, 50.0);

fn open(names: Option<&'static str>, rows: usize, height: f32, focus: &'static str, pointer: (f32, f32)) -> Runtime<Window> {
    let state = Window { names, header: 100.0, rows, query: TextEdit::default(), builds: Cell::new(0) };
    let mut rt = Runtime::new(state, window, (400.0, height), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(pointer.0, pointer.1);
    rt.update(move |_, tx| tx.focus(focus, false));
    rt.frame(0.0);
    assert_eq!(rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key).as_deref(), Some(focus));
    rt
}

fn offset<S>(rt: &Runtime<S>, name: &str) -> f64 {
    let node = rt.tree.nodes.iter().find(|n| n.named(name)).unwrap_or_else(|| panic!("no {name}"));
    rt.scroll.scrolls[&node.id].offset
}

fn max<S>(rt: &Runtime<S>, name: &str) -> f64 {
    let node = rt.tree.nodes.iter().find(|n| n.named(name)).unwrap_or_else(|| panic!("no {name}"));
    rt.scroll.scrolls[&node.id].max
}

/// Presses `key` and says whether anything took it.
fn press<S: 'static>(rt: &mut Runtime<S>, key: Key) -> bool { press_with(rt, key, false) }

fn press_with<S: 'static>(rt: &mut Runtime<S>, key: Key, shift: bool) -> bool {
    rt.key(KeyEvent { key, mods: Mods { shift, ..Mods::default() } });
    rt.frame(0.02);
    rt.core_mut().take_key_consumed()
}

fn space() -> Key { Key::Text(" ".into()) }

#[test]
fn a_focused_pane_scrolls_the_list_it_names_and_no_other() {
    let mut rt = open(Some("list"), 50, 400.0, "pane", SIDE);
    let end = max(&rt, "list");
    assert_eq!((max(&rt, "page"), end), (0.0, 2000.0 - 300.0), "the header and the list fit the pane");
    let builds = rt.state.builds.get();
    let steps = [
        (Key::PageDown, false, 270.0), (space(), false, 540.0), (space(), true, 270.0), (Key::Down, false, 310.0),
        (Key::Up, false, 270.0), (Key::PageUp, false, 0.0), (Key::End, false, end), (Key::PageDown, false, end),
        (Key::Down, false, end), (Key::Home, false, 0.0), (Key::Up, false, 0.0),
    ];
    for (key, shift, to) in steps {
        assert!(press_with(&mut rt, key.clone(), shift), "{key:?} is the list's, at its edge too");
        assert_eq!(offset(&rt, "list"), to, "after {key:?}");
        assert_eq!(offset(&rt, "tabs"), 0.0, "{key:?} left the list under the pointer alone");
    }
    assert_eq!(rt.state.builds.get(), builds, "scrolling builds no view");

    // With nothing named, the page keys are the pointer's, and Space and the arrows do nothing.
    let mut plain = open(None, 50, 400.0, "pane", SIDE);
    press(&mut plain, space());
    press(&mut plain, Key::Down);
    assert_eq!((offset(&plain, "tabs"), offset(&plain, "list")), (0.0, 0.0));
    press(&mut plain, Key::PageDown);
    assert_eq!((offset(&plain, "tabs"), offset(&plain, "list")), (360.0, 0.0));
}

#[test]
fn a_field_beside_the_list_types_and_leaves_the_page_keys_to_it() {
    let mut rt = open(Some("list"), 50, 400.0, "field", SIDE);
    for key in [Key::Text("a".into()), space(), Key::Text("b".into()), Key::Home, Key::Down, Key::End] {
        press(&mut rt, key.clone());
        assert_eq!(offset(&rt, "list"), 0.0, "{key:?} is the field's");
    }
    assert_eq!(rt.state.query.text, "a b");
    press(&mut rt, Key::PageDown);
    press(&mut rt, Key::PageDown);
    assert_eq!(offset(&rt, "list"), 540.0);
    press(&mut rt, Key::PageUp);
    assert_eq!((offset(&rt, "list"), offset(&rt, "tabs")), (270.0, 0.0));
    assert_eq!(rt.state.query.text, "a b");
}

#[test]
fn with_nothing_to_scroll_in_the_pane_only_a_pointed_list_moves() {
    for focus in ["pane", "field"] {
        let mut rt = open(Some("list"), 3, 400.0, focus, PANE);
        assert_eq!(max(&rt, "list"), 0.0);
        assert!(!press(&mut rt, Key::PageDown), "nothing took it");
        assert_eq!(offset(&rt, "tabs"), 0.0, "a list neither focus nor pointer is at stays put");
        rt.pointer_move(SIDE.0, SIDE.1);
        assert!(press(&mut rt, Key::PageDown));
        assert_eq!(offset(&rt, "tabs"), 360.0, "the pointer still picks one");
        // A name nothing carries is one with nothing to scroll.
        let mut absent = open(Some("nowhere"), 50, 400.0, focus, PANE);
        assert!(!press(&mut absent, Key::PageDown));
        assert_eq!((offset(&absent, "tabs"), offset(&absent, "list")), (0.0, 0.0));
        // Unnamed, the first in the tree is still what they fall back to.
        let mut plain = open(None, 3, 400.0, focus, PANE);
        assert!(press(&mut plain, Key::PageDown));
        assert_eq!(offset(&plain, "tabs"), 360.0);
    }
}

#[test]
fn a_pane_too_short_for_its_list_scrolls_as_one_long_page() {
    for focus in ["pane", "field"] {
        let mut rt = open(Some("list"), 50, 150.0, focus, SIDE);
        let at = |rt: &Runtime<Window>| (offset(rt, "page"), offset(rt, "list"));
        let end = (max(&rt, "page"), max(&rt, "list"));
        assert_eq!(end, (50.0, 1900.0), "the header scrolls away over a list at its least height");
        // Down, the page runs out before the list moves. Up goes back the way it came.
        let down = [(50.0, 0.0), (50.0, 90.0), (50.0, 180.0)];
        for to in down {
            press(&mut rt, Key::PageDown);
            assert_eq!(at(&rt), to, "{focus}");
        }
        for to in [(50.0, 90.0), (50.0, 0.0), (0.0, 0.0), (0.0, 0.0)] {
            press(&mut rt, Key::PageUp);
            assert_eq!(at(&rt), to, "{focus}");
        }
        if focus == "field" { continue; }
        press(&mut rt, Key::End);
        assert_eq!(at(&rt), end, "End goes to the end of all of it");
        press(&mut rt, Key::Up);
        assert_eq!(at(&rt), (50.0, end.1 - 40.0));
        press(&mut rt, Key::Home);
        assert_eq!(at(&rt), (0.0, 0.0));
        press(&mut rt, Key::Down);
        assert_eq!(at(&rt), (40.0, 0.0));
        press(&mut rt, space());
        assert_eq!(at(&rt), (50.0, 0.0));
        press(&mut rt, space());
        assert_eq!(at(&rt), (50.0, 90.0));
        assert_eq!(offset(&rt, "tabs"), 0.0);
    }
}

/// Two panes that each key their list `list`, the left one first in the tree.
fn twins(_: &(), _: &mut Cx<()>) -> El {
    let pane = |key: &'static str| col().key(key).grow(1.0).h_full().min_h(0.0).focusable(true).keys_scroll("list").child(list("list", 50));
    row().key("root").w_full().h_full().child(pane("left")).child(pane("right"))
}

#[test]
fn panes_that_key_their_lists_alike_each_scroll_their_own() {
    let mut rt = Runtime::new((), twins, (400.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    for (focus, to) in [("right", (0.0, 180.0)), ("left", (180.0, 180.0)), ("right", (180.0, 360.0))] {
        rt.update(move |_, tx| tx.focus(focus, false));
        rt.frame(0.0);
        press(&mut rt, Key::PageDown);
        assert_eq!((offset(&rt, "root/left/list"), offset(&rt, "root/right/list")), to);
    }
}

/// A pane, which may name its list, beside a button over a list of tabs and a second button in a
/// bar that names the pane, as the root does unless `rootless`.
struct Panes { names: Option<&'static str>, rootless: bool }

fn panes(s: &Panes, _: &mut Cx<Panes>) -> El {
    let button = |key: &'static str| el().key(key).size(80.0, 20.0).focusable(true);
    let pane = col().key("pane").grow(1.0).h_full().min_h(0.0).focusable(true).child(list("list", 50));
    let pane = match s.names { Some(key) => pane.keys_scroll(key), None => pane };
    let side = col().key("side").w(100.0).h_full().min_h(0.0).child(button("button"))
        .child(el().key("bar").keys_scroll("pane").child(button("find"))).child(list("tabs", 50));
    let root = row().key("root").w_full().h_full().child(side).child(pane);
    if s.rootless { root } else { root.keys_scroll("pane") }
}

/// Presses Page Down with `focus`, the pointer on the buttons or on the tabs, and says how far the
/// pane's list and the tabs went.
fn paged(names: Option<&'static str>, rootless: bool, focus: Option<&'static str>, on_tabs: bool) -> (f64, f64) {
    let mut rt = Runtime::new(Panes { names, rootless }, panes, (400.0, 400.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(20.0, if on_tabs { 200.0 } else { 10.0 });
    if let Some(key) = focus { rt.update(move |_, tx| tx.focus(key, false)); }
    rt.frame(0.0);
    let to = (press(&mut rt, Key::PageDown), offset(&rt, "list"), offset(&rt, "tabs"));
    assert_eq!(to.0, to.1 + to.2 > 0.0, "takes the key if it scrolls: {to:?}");
    (to.1, to.2)
}

#[test]
fn what_the_root_names_scrolls_when_neither_focus_nor_pointer_is_at_a_list() {
    for focus in [Some("button"), None] {
        let (list, tabs) = (paged(Some("list"), false, focus, false), paged(Some("list"), false, focus, true));
        assert_eq!(list, (360.0, 0.0), "focus {focus:?}: the pane's list");
        assert_eq!((tabs.0, tabs.1 > 0.0), (0.0, true), "focus {focus:?}: the pointer picks before it");
        // A pane with nothing to scroll leaves the first list in the tree alone.
        assert_eq!(paged(None, false, focus, false), (0.0, 0.0), "focus {focus:?}");
        assert!(paged(None, true, focus, false).1 > 0.0, "focus {focus:?}: with nothing named it is the first");
    }
}

#[test]
fn an_element_may_name_the_pane_that_names_the_list() {
    for on_tabs in [false, true] {
        assert_eq!(paged(Some("list"), true, Some("find"), on_tabs), (360.0, 0.0), "before the pointer's, on the tabs {on_tabs}");
    }
    assert_eq!(paged(None, true, Some("find"), false), (0.0, 0.0), "a pane that names none has nothing to scroll");
}

#[derive(Default)]
struct Nested { note: TextEdit, short: bool, presses: usize }

/// A page that scrolls around a card. The card takes focus, names the list in it and holds a note
/// that scrolls on its own.
fn nested(s: &Nested, _: &mut Cx<Nested>) -> El {
    let note = col().key("note-scroll").w_full().h(60.0).min_h(60.0).scroll(ScrollSpec { stick_bottom: false })
        .child(text_input(&s.note, TextStyle::new(14.0, 400.0)).key("note").w_full().on_edit(|s: &mut Nested| &mut s.note));
    let card = col().key("card").w_full().h(300.0).min_h(300.0).focusable(true).keys_scroll("list")
        .child(note).child(list("list", if s.short { 2 } else { 50 }))
        .child(el().key("button").size(80.0, 20.0).focusable(true).keys_scroll("list").on_press(|s: &mut Nested| s.presses += 1));
    col().key("root").w_full().h_full().scroll(ScrollSpec { stick_bottom: false })
        .child(card).child(el().key("rest").w_full().h(1000.0).min_h(1000.0))
}

fn open_nested(focus: &'static str, short: bool) -> Runtime<Nested> {
    let mut rt = Runtime::new(Nested { note: TextEdit::new(["line"; 12].join("\n")), short, presses: 0 }, nested, (400.0, 400.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.update(move |_, tx| tx.focus(focus, false));
    rt.frame(0.0);
    rt
}

#[test]
fn a_viewport_nearer_the_focus_than_the_named_one_keeps_the_page_keys() {
    let mut rt = open_nested("note", false);
    assert!(max(&rt, "note-scroll") > 0.0);
    for _ in 0..10 { press(&mut rt, Key::PageUp); }
    assert_eq!((offset(&rt, "note-scroll"), offset(&rt, "list"), offset(&rt, "root")), (0.0, 0.0, 0.0));
    for _ in 0..10 { press(&mut rt, Key::PageDown); }
    assert_eq!(offset(&rt, "note-scroll"), max(&rt, "note-scroll"), "and keeps them at its edge");
    assert_eq!((offset(&rt, "list"), offset(&rt, "root")), (0.0, 0.0));
}

#[test]
fn the_page_around_a_card_gets_the_keys_once_the_list_it_names_fits() {
    let mut long = open_nested("card", false);
    press(&mut long, Key::PageDown);
    assert!(offset(&long, "list") > 0.0 && offset(&long, "root") == 0.0, "the card's list, not the page around the card");
    let mut short = open_nested("card", true);
    assert_eq!(max(&short, "list"), 0.0);
    press(&mut short, Key::PageDown);
    assert_eq!(offset(&short, "root"), 360.0);
}

#[test]
fn space_still_presses_a_focused_control_that_names_a_list() {
    let mut rt = open_nested("button", false);
    press(&mut rt, space());
    assert_eq!((rt.state.presses, offset(&rt, "list")), (1, 0.0));
    press(&mut rt, Key::Down);
    assert_eq!((rt.state.presses, offset(&rt, "list")), (1, 40.0));
}

/// A window that names its page's list around a dialog with a field over a list of its own.
fn dialog(s: &TextEdit, _: &mut Cx<TextEdit>) -> El {
    let field = text_input(s, TextStyle::new(14.0, 400.0)).single_line().key("field").w_full().h(24.0).on_edit(|s: &mut TextEdit| s);
    let sheet = col().key("sheet").absolute(100.0, 50.0).size(200.0, 200.0).modal(true, |_: &mut TextEdit| {}).child(field).child(list("results", 50));
    el().key("root").w_full().h_full().keys_scroll("list")
        .child(col().key("pane").w_full().h_full().min_h(0.0).child(list("list", 50)))
        .child(sheet)
}

#[test]
fn a_dialog_is_not_ruled_by_what_the_window_behind_it_names() {
    let mut rt = Runtime::new(TextEdit::default(), dialog, (400.0, 300.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.update(|_, tx| tx.focus("field", false));
    rt.frame(0.0);
    press(&mut rt, Key::PageDown);
    assert!(offset(&rt, "results") > 0.0, "the dialog's own list pages");
    assert_eq!(offset(&rt, "list"), 0.0, "and nothing behind the dialog does");
}
