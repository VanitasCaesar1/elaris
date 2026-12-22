// SPDX-License-Identifier: GPL-3.0-only

//! Scratch for a review: how often each input over a page runs the view, and whether what it
//! leaves on screen is what a rebuild would show.

use std::cell::Cell;
use std::hash::{DefaultHasher, Hash, Hasher};

use elaris_core::settings::{AddressBarPosition, CompactToolbarStyle};
use elaris_ui::{
    Env, GesturePhase, Key, KeyEvent, MagnifyEvent, Mods, PhysicalInput, PhysicalKeyCode, Runtime,
    WheelEvent,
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
    mods: Mods,
    at: [f32; 2],
    down: bool,
}

impl Window {
    fn new(mut state: AppState, scale: f32) -> Self {
        let (engine, fake) = Engine::fake();
        state.browser.connect(engine);
        let mut runtime = Runtime::new(
            state,
            |state, cx| {
                BUILDS.set(BUILDS.get() + 1);
                crate::ui::view(state, cx)
            },
            (1080.0, 720.0),
            Env::new(false, scale),
        );
        runtime.poll = Some(crate::app::poll);
        runtime.on_key = Some(crate::shortcuts::on_key);
        runtime.set_system_reduced_motion(true);
        runtime.check_live_only(false);
        let mut window = Self {
            runtime,
            fake,
            mods: Mods::default(),
            at: PAGE,
            down: false,
        };
        window.settle();
        window
    }

    fn settle(&mut self) {
        for _ in 0..90 {
            self.runtime.frame(0.016);
        }
    }

    /// How often the view ran in the input's own frame and in the ten after it.
    fn case(&mut self, name: &str, input: impl FnOnce(&mut Runtime<AppState>)) {
        self.settle();
        BUILDS.set(0);
        input(&mut self.runtime);
        self.runtime.frame(0.016);
        let first = BUILDS.get();
        let ime = self.runtime.ime_area;
        BUILDS.set(0);
        for _ in 0..10 {
            self.runtime.frame(0.016);
        }
        let later = BUILDS.get();
        println!(
            "CASE {name}: first={first} later={later} ime={ime:?} ime_later={:?}",
            self.runtime.ime_area
        );
    }

    fn report(&mut self, tab: TabId, update: TabUpdate) {
        self.fake.updates.send(Update::Tab(tab, update)).unwrap();
    }

    fn click(&mut self, [x, y]: [f32; 2]) {
        self.runtime.pointer_move(x, y);
        self.runtime.frame(0.016);
        self.runtime.pointer_down(x, y);
        self.runtime.frame(0.016);
        self.runtime.pointer_up(x, y);
        self.settle();
    }

    fn open_peek(&mut self) {
        let Some(source) = self.runtime.state.browser.active_tab().map(|tab| tab.id()) else {
            return;
        };
        let url = "https://preview.example/";
        self.fake
            .updates
            .send(Update::Peek(source, url.into(), 1))
            .unwrap();
        self.runtime.frame(0.016);
        self.runtime.frame(0.016);
        let Some(peek) = self
            .runtime
            .state
            .browser
            .peek
            .as_ref()
            .map(|peek| peek.page.id())
        else {
            return;
        };
        self.report(peek, TabUpdate::NavigationCommitted(url.into()));
        self.report(peek, TabUpdate::Loading(false));
    }

    /// The commands the engine was sent for its views.
    fn sent(&self) -> Vec<ViewCommand> {
        self.fake
            .commands
            .try_iter()
            .filter_map(|command| match command {
                Command::View(_, command) => Some(command),
                _ => None,
            })
            .collect()
    }
}

fn plain(name: Key) -> KeyEvent {
    KeyEvent {
        key: name,
        mods: Mods::default(),
    }
}

fn command(name: char) -> KeyEvent {
    KeyEvent {
        key: Key::Command(name),
        mods: Mods {
            cmd: true,
            ctrl: true,
            ..Mods::default()
        },
    }
}

fn page_cases(window: &mut Window, place: &str) {
    let [x, y] = PAGE;
    let tab = window.runtime.state.browser.input_page().unwrap();
    window.runtime.pointer_move(x, y);
    window.case(&format!("{place} letter"), |ui| {
        ui.key(plain(Key::Text("a".into())));
    });
    window.case(&format!("{place} released letter"), |ui| {
        ui.key_up(plain(Key::Text("a".into())));
    });
    window.case(&format!("{place} keyboard letter"), |ui| {
        ui.key_with(plain(Key::Text("b".into())), PhysicalKeyCode::KeyB, None);
    });
    for (name, key) in [
        ("Home", Key::Home),
        ("Page Up", Key::PageUp),
        ("Up", Key::Up),
        ("Down", Key::Down),
        ("Enter", Key::Enter),
        ("Backspace", Key::Backspace),
    ] {
        window.case(&format!("{place} {name}"), |ui| ui.key(plain(key)));
    }
    for (name, key) in [("Select All", 'a'), ("Copy", 'c'), ("Cut", 'x')] {
        window.case(&format!("{place} {name}"), |ui| ui.key(command(key)));
    }
    window.case(&format!("{place} committed text"), |ui| {
        ui.key(plain(Key::Text("かな".into())));
    });
    window.case(&format!("{place} pointer move"), |ui| {
        ui.pointer_move(x + 8.0, y + 8.0);
    });
    window.case(&format!("{place} wheel"), |ui| {
        ui.wheel_event(WheelEvent::new(0.0, 12.0).at(x, y));
    });
    window.case(&format!("{place} press"), |ui| ui.pointer_down(x, y));
    window.case(&format!("{place} drag move"), |ui| {
        ui.pointer_move(x + 20.0, y);
    });
    window.case(&format!("{place} second drag move"), |ui| {
        ui.pointer_move(x + 40.0, y);
    });
    window.case(&format!("{place} release"), |ui| ui.pointer_up(x + 40.0, y));
    window.case(&format!("{place} pinch"), |ui| {
        ui.magnify_event(MagnifyEvent::new(0.1).at(x, y));
    });
    window.case(&format!("{place} Ctrl + wheel notch"), |ui| {
        ui.magnify_event(MagnifyEvent::new(0.2).at(x, y).wheel(true));
    });
    window.case(&format!("{place} Ctrl + wheel, part of a notch"), |ui| {
        ui.magnify_event(MagnifyEvent::new(0.02).at(x, y).wheel(true));
    });
    for (name, rect) in [
        ("caret appears", Some([40, 80, 4, 32])),
        ("caret moves", Some([240, 180, 4, 32])),
        ("caret moves again", Some([260, 180, 4, 32])),
        ("caret grows", Some([260, 180, 4, 48])),
        ("caret goes", None),
    ] {
        window.report(tab, TabUpdate::ImeCaret(rect));
        window.settle();
        println!(
            "CARET {place} {name}: settled ime={:?}",
            window.runtime.ime_area
        );
    }
    // The same, read right after the frame that polled the report.
    for (name, rect) in [
        ("caret appears", Some([40, 80, 4, 32])),
        ("caret moves", Some([240, 180, 4, 32])),
        ("caret moves again", Some([260, 180, 4, 32])),
        ("caret grows", Some([260, 180, 4, 48])),
        ("caret goes", None),
    ] {
        window.settle();
        let updates = window.fake.updates.clone();
        window.case(&format!("{place} {name}"), move |_| {
            updates
                .send(Update::Tab(tab, TabUpdate::ImeCaret(rect)))
                .unwrap();
        });
    }
}

#[test]
fn a_cases() {
    println!();
    let mut window = Window::new(AppState::new(Some("input.example")), 2.0);
    window.click(PAGE);
    page_cases(&mut window, "page");
    window.open_peek();
    window.settle();
    page_cases(&mut window, "Peek");

    // The recent tabs' switcher.
    let mut state = AppState::new(Some("a.example"));
    let a = state.browser.active_tab().unwrap().id();
    state.browser.open_tab("b.example").unwrap();
    let c = state.browser.open_tab("c.example").unwrap();
    let mut window = Window::new(state, 1.0);
    window.click(PAGE);
    let control = Mods {
        ctrl: true,
        ..Mods::default()
    };
    window.runtime.key(KeyEvent {
        key: Key::Tab,
        mods: control,
    });
    window.settle();
    let row = |id: TabId| format!("quick-tab-{}", id.raw());
    row_cases(&mut window, "switcher", &row(a), &row(c));

    // The tabs of a collapsed folder.
    let mut state = AppState::new(Some("outside.example"));
    let outside = state.browser.active_tab().unwrap().id();
    let inside = ["one.example", "two.example"].map(|url| state.browser.open_tab(url).unwrap());
    let folder = state.browser.create_folder(&inside, "Work").unwrap();
    state.browser.set_folder_collapsed(folder, true);
    state.browser.activate_tab(outside);
    let mut window = Window::new(state, 1.0);
    let header = format!("folder-{}", folder.raw());
    if let Some(([x, y, w, h], _)) = window.runtime.presented(&header) {
        window.runtime.pointer_move(x + w / 2.0, y + h / 2.0);
        window.settle();
        let row = |id: TabId| format!("folder-panel-tab-{}", id.raw());
        row_cases(&mut window, "folder", &row(inside[0]), &row(inside[1]));
    }

    // The tabs an empty split pane offers.
    let mut state = AppState::new(Some("a.example"));
    let a = state.browser.active_tab().unwrap().id();
    let b = state.browser.open_tab("b.example").unwrap();
    let c = state.browser.open_tab("c.example").unwrap();
    state.browser.activate_tab(a);
    state.begin_split_picker(a, 1);
    let mut window = Window::new(state, 1.0);
    let row = |id: TabId| format!("split-choice-{}", id.raw());
    row_cases(&mut window, "picker", &row(b), &row(c));
}

fn row_cases(window: &mut Window, place: &str, from: &str, to: &str) {
    let center = |window: &Window, key: &str| {
        window
            .runtime
            .presented(key)
            .map(|([x, y, w, h], _)| [x + w / 2.0, y + h / 2.0])
    };
    let Some([x, y]) = center(window, from) else {
        println!("CASE {place}: no row {from}");
        return;
    };
    window.runtime.pointer_move(x, y);
    window.settle();
    let Some([x, y]) = center(window, to) else {
        println!("CASE {place}: no row {to}");
        return;
    };
    window.case(&format!("{place} onto another row"), |ui| {
        ui.pointer_move(x, y);
    });
    window.case(&format!("{place} within the row"), |ui| {
        ui.pointer_move(x + 2.0, y);
    });
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 16
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }

    fn pick<T: Clone>(&mut self, of: &[T]) -> T {
        of[self.below(of.len() as u64) as usize].clone()
    }
}

/// What the window shows: its elements, what it draws and where the input method's window goes.
struct Shot {
    elements: Vec<String>,
    drawn: Vec<[[u32; 4]; 8]>,
    ime: Option<[f32; 4]>,
}

fn mark(value: &impl Hash) -> u16 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish() as u16
}

impl Shot {
    fn of(ui: &Runtime<AppState>) -> Self {
        let bits = |v: [f32; 4]| v.map(f32::to_bits);
        Self {
            elements: ui
                .elements()
                .iter()
                .map(|e| {
                    format!(
                        "{} at {:?} drawn {:?} text {:?} opacity {:.3} fill {:?} focused {}",
                        e.path, e.target, e.rect, e.text, e.opacity, e.fill, e.focused
                    )
                })
                .collect(),
            drawn: ui
                .instances
                .iter()
                .map(|i| {
                    [
                        bits(i.rect),
                        bits(i.radii),
                        bits(i.fill),
                        bits(i.border),
                        bits(i.params),
                        bits(i.uv),
                        bits(i.clip),
                        i.fade,
                    ]
                })
                .collect(),
            ime: ui.ime_area,
        }
    }

    fn difference(&self, now: &Self) -> Option<String> {
        if self.ime != now.ime {
            return Some(format!("ime {:?} -> {:?}", self.ime, now.ime));
        }
        if self.elements != now.elements {
            let at = self
                .elements
                .iter()
                .zip(&now.elements)
                .position(|(a, b)| a != b)
                .unwrap_or(self.elements.len().min(now.elements.len()));
            return Some(format!(
                "element {:?} -> {:?}",
                self.elements.get(at),
                now.elements.get(at)
            ));
        }
        if self.drawn != now.drawn {
            let at = self
                .drawn
                .iter()
                .zip(&now.drawn)
                .position(|(a, b)| a != b)
                .unwrap_or(self.drawn.len().min(now.drawn.len()));
            let rect = |list: &[[[u32; 4]; 8]]| list.get(at).map(|i| i[0].map(f32::from_bits));
            return Some(format!(
                "drawn {at} of {} and {}: {:?} -> {:?}",
                self.drawn.len(),
                now.drawn.len(),
                rect(&self.drawn),
                rect(&now.drawn)
            ));
        }
        None
    }
}

fn scene(kind: u64) -> Window {
    let floating = |state: &mut AppState| {
        state.set_address_bar(AddressBarPosition::CompactToolbar);
        state.set_compact_toolbar_style(CompactToolbarStyle::Floating);
    };
    let mut state = AppState::new(Some("https://a.example"));
    let a = state.browser.active_tab().unwrap().id();
    match kind {
        1 => floating(&mut state),
        2 | 3 => {
            let b = state.browser.open_tab("https://b.example").unwrap();
            state.browser.split = Split::of(&[a, b], 0.5);
            state.browser.activate_tab(a);
            if kind == 3 {
                floating(&mut state);
            }
        }
        4 | 5 => {
            state.browser.open_tab("https://b.example").unwrap();
            state.browser.activate_tab(a);
        }
        _ => {}
    }
    let mut window = Window::new(state, if kind % 2 == 0 { 1.0 } else { 2.0 });
    window.click(PAGE);
    if kind >= 4 {
        window.open_peek();
        window.settle();
        window.click(PAGE);
    }
    window
}

impl Window {
    fn random_input(&mut self, random: &mut Random) -> String {
        let [x, y] = self.at;
        let page = self.runtime.state.browser.input_page();
        match random.below(100) {
            0..20 => {
                self.at = if random.chance(65) {
                    [
                        300.0 + random.below(700) as f32,
                        90.0 + random.below(560) as f32,
                    ]
                } else {
                    [random.below(1080) as f32, random.below(720) as f32]
                };
                self.runtime.pointer_move(self.at[0], self.at[1]);
                format!("move {:?} down {}", self.at, self.down)
            }
            20..32 => {
                if self.down {
                    self.runtime.pointer_up(x, y);
                } else {
                    self.runtime.pointer_move(x, y);
                    self.runtime.pointer_down(x, y);
                }
                self.down = !self.down;
                format!("button down {} {:?}", self.down, self.at)
            }
            32..42 => {
                let phase = random.pick(&[
                    GesturePhase::Began,
                    GesturePhase::Moved,
                    GesturePhase::Moved,
                    GesturePhase::Ended,
                ]);
                let precise = random.chance(60);
                let dx = random.pick(&[0.0, 0.0, 30.0, -30.0, 120.0]);
                let dy = random.pick(&[0.0, 12.0, -12.0, -60.0, 60.0, -240.0]);
                self.runtime.wheel_event(
                    WheelEvent::new(dx, dy)
                        .at(x, y)
                        .precise(precise)
                        .phase(phase),
                );
                format!("wheel {dx} {dy} {phase:?} precise {precise}")
            }
            42..47 => {
                let phase = random.pick(&[
                    GesturePhase::Began,
                    GesturePhase::Moved,
                    GesturePhase::Ended,
                ]);
                self.runtime
                    .magnify_event(MagnifyEvent::new(0.1).at(x, y).phase(phase));
                format!("pinch {phase:?}")
            }
            47..50 => {
                let turn = random.pick(&[0.2, -0.2, 0.03]);
                self.runtime
                    .magnify_event(MagnifyEvent::new(turn).at(x, y).wheel(true));
                format!("ctrl wheel {turn}")
            }
            50..66 => {
                let key = random.pick(&[
                    Key::Text("a".into()),
                    Key::Text("b".into()),
                    Key::Text(" ".into()),
                    Key::Text("かな".into()),
                    Key::Home,
                    Key::End,
                    Key::PageUp,
                    Key::PageDown,
                    Key::Up,
                    Key::Down,
                    Key::Left,
                    Key::Enter,
                    Key::Backspace,
                    Key::Escape,
                    Key::Tab,
                ]);
                let event = KeyEvent {
                    key,
                    mods: self.mods,
                };
                let name = format!("key {event:?}");
                self.runtime.key(event.clone());
                if random.chance(50) {
                    self.runtime.frame(0.016);
                    self.runtime.key_up(event);
                }
                name
            }
            66..70 => {
                let key = random.pick(&['a', 'c', 'x', 'f', 'l', '=', '-', '0']);
                self.runtime.key(command(key));
                format!("command {key}")
            }
            70..82 => {
                let Some(page) = page else {
                    return "no page".into();
                };
                let caret = random.chance(80).then(|| {
                    [
                        random.below(900) as i32,
                        random.below(900) as i32,
                        2,
                        random.pick(&[32, 32, 32, 48]),
                    ]
                });
                self.report(page, TabUpdate::ImeCaret(caret));
                format!("caret {caret:?}")
            }
            82..90 => {
                let Some(page) = page else {
                    return "no page".into();
                };
                let update = match random.below(7) {
                    0 => TabUpdate::HoveredLink("https://link.example/a".into()),
                    1 => TabUpdate::HoveredLink(String::new()),
                    2 => TabUpdate::Cursor(random.pick(&["Pointer", "IBeam", "Arrow"]).into()),
                    3 => TabUpdate::Title(format!("Title {}", random.below(4))),
                    4 => TabUpdate::Loading(random.chance(30)),
                    5 => TabUpdate::History {
                        back: true,
                        forward: true,
                    },
                    _ => TabUpdate::WheelResult {
                        cancelled: false,
                        scrolled_horizontally: random.chance(20),
                    },
                };
                let name = format!("{update:?}");
                self.report(page, update);
                name
            }
            90..94 => {
                self.mods = random.pick(&[
                    Mods::default(),
                    Mods::default(),
                    Mods {
                        shift: true,
                        ..Mods::default()
                    },
                    Mods {
                        alt: true,
                        ..Mods::default()
                    },
                ]);
                self.runtime
                    .physical_input(PhysicalInput::Modifiers(self.mods));
                format!("mods {:?}", self.mods)
            }
            94..96 => {
                if self.runtime.state.browser.peek.is_none() {
                    self.open_peek();
                }
                "Peek".into()
            }
            96..98 => {
                self.runtime.pointer_leave();
                "pointer leaves".into()
            }
            _ => {
                let focused = random.chance(70);
                self.runtime.window_focus(focused);
                format!("window focus {focused}")
            }
        }
    }
}

#[test]
fn b_random_input_leaves_nothing_stale() {
    println!();
    for seed in 1..=36u64 {
        let kind = seed % 6;
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut window = scene(kind);
        window.sent();
        let (mut stale, mut peek_swipes, mut swipes) = (0, 0, 0);
        let mut sent = DefaultHasher::new();
        let mut count = 0;
        let (mut shown, mut drawn, mut places) = (String::new(), String::new(), String::new());
        BUILDS.set(0);
        let mut builds = 0;
        for step in 0..220 {
            let input = window.random_input(&mut random);
            BUILDS.set(0);
            window
                .runtime
                .frame(if random.chance(8) { 0.5 } else { 0.016 });
            builds += BUILDS.get();
            let before = Shot::of(&window.runtime);
            for command in window.sent() {
                format!("{command:?}").hash(&mut sent);
                count += 1;
            }
            let browser = &window.runtime.state.browser;
            swipes += usize::from(browser.swipe().is_some());
            peek_swipes += usize::from(browser.swipe().is_some() && browser.peek.is_some());
            // What a rebuild shows at the same moment.
            window.runtime.update(|_, _| {});
            window.runtime.frame(0.0);
            let after = Shot::of(&window.runtime);
            println!("INPUT seed={seed} step={step} {input}");
            shown += &format!("{:04x}", mark(&before.elements));
            drawn += &format!("{:04x}", mark(&before.drawn));
            places += &format!("{:04x}", mark(&before.ime.map(|v| v.map(f32::to_bits))));
            if let Some(what) = before.difference(&after) {
                stale += 1;
                println!("STALE seed={seed} scene={kind} step={step} [{input}] {what}");
            }
        }
        println!("SHOWN seed={seed} {shown}");
        println!("DRAWN seed={seed} {drawn}");
        println!("PLACES seed={seed} {places}");
        println!(
            "FUZZ seed={seed} scene={kind} stale={stale} builds={builds} sent={count} \
             hash={:016x} swipes={swipes} peek_swipes={peek_swipes}",
            sent.finish()
        );
    }
}

/// The debug check over the same input, with every frame long enough to run it.
#[test]
fn c_random_input_under_the_debug_check() {
    println!();
    for seed in 101..=124u64 {
        let kind = seed % 6;
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut window = scene(kind);
        window.runtime.check_live_only(true);
        BUILDS.set(0);
        for _ in 0..220 {
            window.random_input(&mut random);
            window.runtime.frame(0.3);
        }
        println!(
            "CHECKED seed={seed} scene={kind} builds={} skipped={} warnings={}",
            BUILDS.get(),
            window.runtime.live_only_events(),
            window.runtime.live_only_warnings().len()
        );
        for warning in window.runtime.live_only_warnings() {
            println!("WARNED seed={seed} {warning}");
        }
    }
}

fn shows_bitmap_element(window: &Window) -> bool {
    window
        .runtime
        .elements()
        .iter()
        .any(|e| e.key.as_deref() == Some("page-pixels-surface"))
}

/// The engine thread switches a page from GPU frames to bitmaps while the user types.
#[test]
fn d_bitmaps_while_typing() {
    println!();
    let mut window = Window::new(AppState::new(Some("input.example")), 1.0);
    let surface = window
        .runtime
        .state
        .browser
        .active_tab()
        .unwrap()
        .surface
        .clone();
    surface.fake_frame();
    window.click(PAGE);
    println!(
        "BITMAP gpu={} at first: bitmap element {}",
        surface.gpu.is_some(),
        shows_bitmap_element(&window)
    );
    let Some(gpu) = &surface.gpu else { return };
    gpu.set_bitmap(true);
    surface.fake_frame();
    window.settle();
    println!(
        "BITMAP a second and a half after the switch: bitmap element {}",
        shows_bitmap_element(&window)
    );
    let [x, y] = PAGE;
    window
        .runtime
        .wheel_event(WheelEvent::new(0.0, -12.0).at(x, y));
    window.runtime.frame(0.016);
    window.runtime.pointer_move(x + 4.0, y + 4.0);
    window.runtime.frame(0.016);
    println!(
        "BITMAP after a wheel and a pointer move: bitmap element {}",
        shows_bitmap_element(&window)
    );
    for n in 1..=5 {
        window.runtime.key(plain(Key::Text("a".into())));
        window.runtime.frame(0.016);
        window.runtime.key_up(plain(Key::Text("a".into())));
        window.runtime.frame(0.016);
        println!(
            "BITMAP after letter {n}: bitmap element {}",
            shows_bitmap_element(&window)
        );
    }
    window.runtime.pointer_down(x, y);
    window.runtime.frame(0.016);
    println!(
        "BITMAP after a press: bitmap element {}",
        shows_bitmap_element(&window)
    );
}

/// The input method's place as the page's pane moves, the window resizes and the display changes.
#[test]
fn e_caret_follows_the_pane() {
    println!();
    let mut window = Window::new(AppState::new(Some("input.example")), 2.0);
    window.click(PAGE);
    let tab = window.runtime.state.browser.input_page().unwrap();
    let place = |window: &mut Window, what: &str| {
        window.runtime.frame(0.016);
        let first = window.runtime.ime_area;
        window.settle();
        println!(
            "PLACE {what}: first frame {first:?}, settled {:?}",
            window.runtime.ime_area
        );
    };
    for (what, rect) in [
        ("appears", [40, 80, 4, 32]),
        ("moves", [240, 180, 4, 32]),
        ("moves back", [40, 80, 4, 32]),
        ("moves again", [300, 200, 4, 32]),
    ] {
        window.report(tab, TabUpdate::ImeCaret(Some(rect)));
        place(&mut window, what);
    }
    window
        .runtime
        .update(|state, _| state.sidebar.collapsed = true);
    place(&mut window, "sidebar hidden");
    window
        .runtime
        .update(|state, _| state.sidebar.collapsed = false);
    place(&mut window, "sidebar shown");
    window.runtime.set_viewport((900.0, 600.0), 2.0);
    place(&mut window, "window resized");
    window.runtime.set_viewport((900.0, 600.0), 1.0);
    place(&mut window, "display of scale 1");
    window.report(tab, TabUpdate::ImeCaret(Some([150, 100, 2, 16])));
    place(&mut window, "reported at scale 1");
    window.report(tab, TabUpdate::ImeCaret(Some([170, 100, 2, 16])));
    place(&mut window, "moves at scale 1");
    window.report(tab, TabUpdate::ImeCaret(Some([170, 140, 2, 24])));
    place(&mut window, "page zoomed");
}
