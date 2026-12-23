// SPDX-License-Identifier: GPL-3.0-only

//! Which input over a page rebuilds the window.

use std::cell::Cell;

use elaris::engine_api::{self, Edit, MouseKind};
use elaris_core::settings::{AddressBarPosition, CompactToolbarStyle};
use elaris_ui::{
    App, AppSpec, Env, Ime, Key, KeyEvent, MagnifyEvent, Mods, PhysicalInput, PhysicalKeyCode,
    Runtime, WheelEvent,
};

use crate::app::AppState;
use crate::browser::split::Split;
use crate::engine::{Command, Engine, FakeEngine, TabUpdate, Update, ViewCommand};
use crate::tab::TabId;

thread_local! {
    static BUILDS: Cell<usize> = const { Cell::new(0) };
}

/// A point over the page, and over the middle of the Peek card.
const PAGE: [f32; 2] = [640.0, 360.0];

struct Window {
    runtime: Runtime<AppState>,
    fake: FakeEngine,
    /// Seconds each frame lasts.
    step: f64,
}

impl Window {
    fn new(state: AppState) -> Self {
        Self::at_scale(state, 1.0)
    }

    /// A window with the app's own hooks for keys and text.
    fn at_scale(mut state: AppState, scale: f32) -> Self {
        let (engine, fake) = Engine::fake();
        state.browser.connect(engine);
        let size = (1080.0, 720.0);
        let spec = AppSpec {
            poll: Some(crate::app::poll),
            on_key: Some(crate::shortcuts::on_key),
            ..AppSpec::new(
                "Elaris test",
                size,
                || AppState::new(None),
                |state, cx| {
                    BUILDS.set(BUILDS.get() + 1);
                    crate::ui::view(state, cx)
                },
            )
        };
        let mut runtime = App::new(spec)
            .init(move || state)
            .on_key_capture(crate::ui::focus_regions::capture)
            .modifier_keys()
            .on_ime(super::ime)
            .headless_runtime(size, Env::new(false, scale));
        runtime.set_system_reduced_motion(true);
        // Debug builds re-run the view after a live-only event, which these tests count.
        runtime.check_live_only(false);
        let mut window = Self {
            runtime,
            fake,
            step: 0.016,
        };
        window.settle();
        window
    }

    fn frame(&mut self) {
        self.runtime.frame(self.step);
    }

    fn settle(&mut self) {
        for _ in 0..60 {
            self.frame();
        }
    }

    /// Delivers one input and returns how often the view ran for it.
    fn builds(&mut self, input: impl FnOnce(&mut Runtime<AppState>)) -> usize {
        BUILDS.set(0);
        input(&mut self.runtime);
        self.frame();
        BUILDS.get()
    }

    /// Has the engine report `tab`'s caret, in device pixels, and returns how often the view ran.
    fn report_caret(&mut self, tab: TabId, rect: Option<[i32; 4]>) -> usize {
        self.fake
            .updates
            .send(Update::Tab(tab, TabUpdate::ImeCaret(rect)))
            .unwrap();
        let builds = self.builds(|_| {});
        self.frame();
        builds
    }

    fn commands(&self) -> Vec<ViewCommand> {
        self.fake
            .commands
            .try_iter()
            .filter_map(|command| match command {
                Command::View(_, command) => Some(command),
                _ => None,
            })
            .collect()
    }

    fn click(&mut self, [x, y]: [f32; 2]) {
        self.runtime.pointer_move(x, y);
        self.frame();
        self.runtime.pointer_down(x, y);
        self.frame();
        self.runtime.pointer_up(x, y);
        self.settle();
    }

    fn open_peek(&mut self) {
        let source = self.runtime.state.browser.active_tab().unwrap().id();
        let url = "https://preview.example/";
        self.fake
            .updates
            .send(Update::Peek(source, url.into(), 1))
            .unwrap();
        self.settle();
        let peek = self.runtime.state.browser.peek.as_ref().unwrap().page.id();
        // Peek shows a status in place of its page until the page has loaded.
        for update in [
            TabUpdate::NavigationCommitted(url.into()),
            TabUpdate::Loading(false),
        ] {
            self.fake.updates.send(Update::Tab(peek, update)).unwrap();
        }
        self.settle();
    }
}

fn key(key: Key, mods: Mods) -> KeyEvent {
    KeyEvent { key, mods }
}

fn plain(name: Key) -> KeyEvent {
    key(name, Mods::default())
}

/// The left Shift key on its own, as a keyboard sends it before and after a capital letter.
fn shift_key(pressed: bool) -> PhysicalInput {
    PhysicalInput::Key {
        key: PhysicalKeyCode::ShiftLeft,
        mods: Mods::default(),
        pressed,
        repeat: false,
        text: None,
        consumed_mods: Mods::default(),
    }
}

/// Types, edits, drags and pinches over the focused page, and checks that each reaches the engine
/// without the view running.
fn type_drag_and_pinch(window: &mut Window, quiet: bool) {
    let check = |builds: usize, what: &str| {
        if quiet {
            assert_eq!(builds, 0, "{what} rebuilt the window");
        }
    };
    let [x, y] = PAGE;
    window.runtime.pointer_move(x, y);
    window.settle();
    window.commands();
    let command = Mods {
        cmd: true,
        ..Mods::default()
    };
    check(
        window.builds(|ui| ui.key(plain(Key::Text("a".into())))),
        "a letter",
    );
    check(
        window.builds(|ui| {
            ui.key_up(plain(Key::Text("a".into())));
        }),
        "a released letter",
    );
    check(
        window.builds(|ui| {
            ui.key_with(plain(Key::Text("b".into())), PhysicalKeyCode::KeyB, None);
        }),
        "a letter from a keyboard",
    );
    for (pressed, what) in [(true, "a Shift press"), (false, "a released Shift")] {
        check(
            window.builds(|ui| ui.physical_input(shift_key(pressed))),
            what,
        );
    }
    check(
        window.builds(|ui| ui.key(plain(Key::Home))),
        "Home under a full toolbar",
    );
    check(
        window.builds(|ui| ui.key(key(Key::Command('a'), command))),
        "Select All",
    );
    check(
        window.builds(|ui| ui.key(plain(Key::Text("かな".into())))),
        "committed text",
    );
    let commands = window.commands();
    let keys = commands
        .iter()
        .filter(|command| {
            matches!(command, ViewCommand::Key(event) if event.key != engine_api::Key::ShiftLeft)
        })
        .count();
    assert_eq!(keys, 4, "{commands:?}");
    assert!(commands.contains(&ViewCommand::Edit(Edit::SelectAll)));
    assert!(commands.contains(&ViewCommand::Edit(Edit::Commit("かな".into()))));

    window.runtime.pointer_down(x, y);
    window.settle();
    window.commands();
    for step in [20.0, 40.0] {
        check(
            window.builds(|ui| ui.pointer_move(x + step, y)),
            "a drag move",
        );
    }
    let moves = window
        .commands()
        .iter()
        .filter(
            |command| matches!(command, ViewCommand::Mouse(event) if event.kind == MouseKind::Move),
        )
        .count();
    assert_eq!(moves, 2);
    window.runtime.pointer_up(x + 40.0, y);
    window.settle();
    window.commands();

    check(
        window.builds(|ui| ui.magnify_event(MagnifyEvent::new(0.1).at(x + 40.0, y))),
        "a pinch",
    );
    assert!(
        window
            .commands()
            .iter()
            .any(|command| matches!(command, ViewCommand::Pinch(_)))
    );
}

/// Moves, scrolls and lets go of a key over a Peek.
fn move_over_peek(window: &mut Window, quiet: bool) {
    let check = |builds: usize, what: &str| {
        if quiet {
            assert_eq!(builds, 0, "{what} rebuilt the window");
        }
    };
    let [x, y] = PAGE;
    check(
        window.builds(|ui| ui.pointer_move(x + 8.0, y + 8.0)),
        "a move over Peek",
    );
    check(
        window.builds(|ui| ui.wheel_event(WheelEvent::new(0.0, 12.0).at(x, y))),
        "a wheel over Peek",
    );
    assert!(window.commands().iter().any(
        |command| matches!(command, ViewCommand::Mouse(event) if event.kind == MouseKind::Wheel)
    ));
}

#[test]
fn typing_dragging_and_pinching_in_a_page_do_not_rebuild_the_window() {
    let mut window = Window::new(AppState::new(Some("input.example")));
    window.click(PAGE);
    type_drag_and_pinch(&mut window, true);
    window.open_peek();
    type_drag_and_pinch(&mut window, true);
    move_over_peek(&mut window, true);
}

/// Debug builds run the view a quarter second after a commit to find a handler that left the
/// window stale.
#[test]
fn page_input_leaves_nothing_stale() {
    let mut window = Window::new(AppState::new(Some("input.example")));
    window.click(PAGE);
    window.runtime.check_live_only(true);
    window.step = 0.5;
    type_drag_and_pinch(&mut window, false);
    window.open_peek();
    type_drag_and_pinch(&mut window, false);
    move_over_peek(&mut window, false);
    assert_eq!(window.runtime.live_only_warnings(), [] as [String; 0]);
}

#[test]
fn page_input_that_changes_the_window_still_rebuilds_it() {
    let [x, y] = PAGE;
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    let mut window = Window::new(AppState::new(Some("input.example")));
    window.click(PAGE);
    assert!(
        window.builds(|ui| {
            ui.magnify_event(MagnifyEvent::new(0.2).at(x, y).wheel(true));
        }) > 0,
        "Ctrl + wheel zooms"
    );
    window.settle();
    let pane = window.runtime.presented(crate::ui::VIEWPORT);
    let ([left, top, ..], _) = pane.expect("the page's pane");
    window
        .runtime
        .physical_input(PhysicalInput::Modifiers(shift));
    window.runtime.pointer_down(x, y);
    window.settle();
    window.runtime.pointer_up(x, y);
    window.settle();
    window
        .runtime
        .physical_input(PhysicalInput::Modifiers(Mods::default()));
    window.open_peek();
    let peek = window.runtime.state.browser.peek.as_ref().unwrap();
    assert_eq!(
        peek.origin,
        [x - left, y - top],
        "Peek opens from the Shift-click"
    );
    assert!(
        window.builds(|ui| ui.key(plain(Key::Escape))) > 0,
        "Escape closes Peek"
    );
}

#[test]
fn a_press_in_another_pane_rebuilds_the_window() {
    let mut state = AppState::new(Some("a.example"));
    let a = state.browser.active_tab().unwrap().id();
    let b = state.browser.open_tab("b.example").unwrap();
    state.browser.split = Split::of(&[a, b], 0.5);
    state.browser.activate_tab(a);
    let mut window = Window::new(state);
    window.runtime.pointer_move(900.0, 360.0);
    window.settle();
    assert!(window.builds(|ui| ui.pointer_down(900.0, 360.0)) > 0);
    assert_eq!(window.runtime.state.browser.active_tab().unwrap().id(), b);
}

#[test]
fn home_rebuilds_the_window_when_it_brings_the_toolbar_back() {
    let mut state = AppState::new(Some("https://example.org"));
    state.set_address_bar(AddressBarPosition::CompactToolbar);
    state.set_compact_toolbar_style(CompactToolbarStyle::Floating);
    let mut window = Window::new(state);
    window.click(PAGE);
    let dy = -crate::ui::theme::TOOLBAR_SCROLL.shrink_after * 2.0;
    window
        .runtime
        .wheel_event(WheelEvent::new(0.0, dy).at(PAGE[0], PAGE[1]));
    window.settle();
    let shrunk = |window: &Window| {
        let tab = window.runtime.state.browser.active_tab().unwrap();
        tab.toolbar_fold.shrunk
    };
    assert!(shrunk(&window));
    assert!(window.builds(|ui| ui.key(plain(Key::Home))) > 0);
    assert!(!shrunk(&window));
}

/// Checks that the input method is told the place of each caret `tab` reports, that its text
/// reaches the engine, and that only a caret that appears, goes away or changes size runs the view.
fn follow_the_caret(window: &mut Window, tab: TabId) {
    assert!(
        window.report_caret(tab, Some([40, 80, 4, 32])) > 0,
        "a caret appears"
    );
    window.settle();
    let [x, y, w, h] = window.runtime.ime_area.expect("the caret's place");
    assert_eq!([w, h], [2.0, 16.0]);
    assert_eq!(
        window.report_caret(tab, Some([240, 180, 4, 32])),
        0,
        "a caret moves"
    );
    assert_eq!(window.runtime.ime_area, Some([x + 100.0, y + 50.0, w, h]));
    window.commands();
    for event in [
        Ime::Preedit("か".into(), None, Vec::new()),
        Ime::Preedit("かな".into(), None, Vec::new()),
        Ime::Commit("仮名".into()),
    ] {
        assert_eq!(window.builds(|ui| ui.ime(event)), 0, "composed text");
    }
    let edits = ["か", "かな"].map(|text| Edit::Mark(text.into()));
    let commit = Edit::Commit("仮名".into());
    assert_eq!(
        window.commands(),
        edits
            .into_iter()
            .chain([commit])
            .map(ViewCommand::Edit)
            .collect::<Vec<_>>()
    );
    assert!(
        window.report_caret(tab, Some([240, 180, 4, 48])) > 0,
        "a caret grows"
    );
    assert_eq!(
        window.runtime.ime_area,
        Some([x + 100.0, y + 50.0, w, 24.0])
    );
    assert!(window.report_caret(tab, None) > 0, "a caret goes away");
    assert_eq!(window.runtime.ime_area, None);
}

#[test]
fn a_moving_caret_takes_the_input_method_with_it_without_a_rebuild() {
    let mut window = Window::at_scale(AppState::new(Some("input.example")), 2.0);
    window.click(PAGE);
    let page = window.runtime.state.browser.active_tab().unwrap().id();
    follow_the_caret(&mut window, page);
    window.open_peek();
    let peek = window.runtime.state.browser.input_page().unwrap();
    follow_the_caret(&mut window, peek);
}

#[test]
fn the_input_method_follows_a_caret_as_its_pane_moves_and_the_scale_changes() {
    let mut window = Window::at_scale(AppState::new(Some("input.example")), 2.0);
    window.click(PAGE);
    let page = window.runtime.state.browser.active_tab().unwrap().id();
    window.report_caret(page, Some([40, 80, 4, 32]));
    // Settles, checks the caret's place over the page and returns the page's left edge.
    let check = |window: &mut Window, scale: f32, what: &str| {
        window.settle();
        let pane = window.runtime.presented(crate::ui::VIEWPORT);
        let ([left, top, ..], _) = pane.expect("the page's pane");
        let [x, y, ..] = window.runtime.ime_area.expect("the caret's place");
        let error = [x - left - 40.0 / scale, y - top - 80.0 / scale];
        assert!(error.iter().all(|v| v.abs() < 0.01), "{what}: {error:?}");
        left
    };
    let left = check(&mut window, 2.0, "a caret appears");
    window
        .runtime
        .update(|state, _| state.sidebar.collapsed = true);
    assert!(
        check(&mut window, 2.0, "the sidebar hides") < left,
        "the page moved"
    );
    window.runtime.set_viewport((900.0, 600.0), 1.0);
    check(&mut window, 1.0, "the display's scale changes");
}

/// Moves the pointer from the list row `from` to the row `to`, then within it, and checks that
/// only the move that selects a row runs the view.
fn rest_on_row(window: &mut Window, from: &str, to: &str) {
    let center = |window: &Window, key: &str| {
        let ([x, y, w, h], _) = window.runtime.presented(key).expect(key);
        [x + w / 2.0, y + h / 2.0]
    };
    let [x, y] = center(window, from);
    window.runtime.pointer_move(x, y);
    window.settle();
    let [x, y] = center(window, to);
    assert!(
        window.builds(|ui| ui.pointer_move(x, y)) > 0,
        "{to} is selected"
    );
    window.settle();
    assert_eq!(
        window.builds(|ui| ui.pointer_move(x + 2.0, y)),
        0,
        "a move within {to} rebuilt the window"
    );
}

#[test]
fn a_pointer_resting_on_a_selected_list_row_does_not_rebuild_the_window() {
    // The recent tabs' switcher.
    let mut state = AppState::new(Some("a.example"));
    let a = state.browser.active_tab().unwrap().id();
    state.browser.open_tab("b.example").unwrap();
    let c = state.browser.open_tab("c.example").unwrap();
    let mut window = Window::new(state);
    window.click(PAGE);
    let control = Mods {
        ctrl: true,
        ..Mods::default()
    };
    window.builds(|ui| ui.key(key(Key::Tab, control)));
    window.settle();
    let row = |id: TabId| format!("quick-tab-{}", id.raw());
    rest_on_row(&mut window, &row(a), &row(c));

    // The tabs of a collapsed folder.
    let mut state = AppState::new(Some("outside.example"));
    let outside = state.browser.active_tab().unwrap().id();
    let inside = ["one.example", "two.example"].map(|url| state.browser.open_tab(url).unwrap());
    let folder = state.browser.create_folder(&inside, "Work").unwrap();
    state.browser.set_folder_collapsed(folder, true);
    state.browser.activate_tab(outside);
    let mut window = Window::new(state);
    let header = format!("folder-{}", folder.raw());
    let ([x, y, w, h], _) = window.runtime.presented(&header).unwrap();
    window.runtime.pointer_move(x + w / 2.0, y + h / 2.0);
    window.settle();
    let row = |id: TabId| format!("folder-panel-tab-{}", id.raw());
    rest_on_row(&mut window, &row(inside[0]), &row(inside[1]));

    // The tabs an empty split pane offers.
    let mut state = AppState::new(Some("a.example"));
    let a = state.browser.active_tab().unwrap().id();
    let b = state.browser.open_tab("b.example").unwrap();
    let c = state.browser.open_tab("c.example").unwrap();
    state.browser.activate_tab(a);
    state.begin_split_picker(a, 1);
    let mut window = Window::new(state);
    let row = |id: TabId| format!("split-choice-{}", id.raw());
    rest_on_row(&mut window, &row(b), &row(c));
}
