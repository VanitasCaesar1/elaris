// SPDX-License-Identifier: GPL-3.0-only

//! Scratch: a seeded random walk through the whole browser.

use super::*;
use crate::engine::{Command, Engine, FakeEngine, TabUpdate, Update, ViewCommand};
use crate::shortcuts::Shortcut;
use crate::tab::{Tab, TabId, TabSection};
use crate::ui::{
    BOOKMARKS_SCROLL, BOOKMARKS_SEARCH, DOWNLOADS_SCROLL, DOWNLOADS_SEARCH, HISTORY_SEARCH,
    KEEPS_ROWS,
};
use elaris::engine_api::Favicon;
use elaris_core::bookmarks::BookmarkId;
use elaris_core::downloads::{DownloadId, Request, Status, Update as DownloadUpdate};
use elaris_session::internal::InternalRoute;
use elaris_ui::{Env, GesturePhase, Key, KeyEvent, Mods, Runtime, WheelEvent};
use std::collections::VecDeque;
use std::hash::{Hash, Hasher};
use std::panic::{AssertUnwindSafe, catch_unwind};

type Window = Runtime<AppState>;

// ---- what only our tree has ----

/// Whether this seed draws from copies; the other half checks every copy as it paints.
fn forced(seed: u64) -> bool {
    seed % 2 == u64::from(std::env::var("WALK_FLIP").is_ok())
}

/// The control: nothing copied by force, and every seed's frames painted twice and compared.
fn control() -> bool {
    std::env::var("WALK_NO_FORCE").is_ok()
}

fn set_copies(window: &mut Window, seed: u64) {
    if control() {
    } else if forced(seed) {
        window.set_paint_copies(true);
    } else {
        window.set_paint_keep_strict(true);
    }
}

fn check_copies(window: &mut Window, seed: u64) -> Option<String> {
    if control() || forced(seed) {
        let scrolled = window.painted_scrolled_copies();
        let found = window.check_painted_copies()?;
        Some(format!("({scrolled} scrolled copies) {found}"))
    } else {
        None
    }
}

fn show_folder(state: &mut AppState, folder: BookmarkId, tx: &mut elaris_ui::Tx) {
    state.show_bookmark_folder(folder, tx);
}

// ---- end ----

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    fn pick<T: Clone>(&mut self, from: &[T]) -> Option<T> {
        (!from.is_empty()).then(|| from[self.below(from.len())].clone())
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Class {
    /// May change anything.
    Input,
    /// Only moves a list or the pointer.
    Scroll,
    /// Page news and the like: no list has a reason to move.
    Still,
}

struct Walk {
    seed: u64,
    rng: Rng,
    window: Window,
    engine: FakeEngine,
    size: (f32, f32),
    scale: f32,
    pointer: [f32; 2],
    step: usize,
    frames: usize,
    rests: usize,
    compared: usize,
    log: VecDeque<String>,
    failures: Vec<(String, String)>,
    downloads: Vec<(DownloadId, u64)>,
    /// The last rest came after the last change of content.
    settled: bool,
    /// The last step ended at rest.
    rested: bool,
    class: Class,
    replied: bool,
    dt: f64,
    key_moved_focus: bool,
}

fn icon(seed: u64) -> Favicon {
    let v = (seed * 37 % 251) as u8;
    Favicon {
        width: 4,
        height: 4,
        rgba: [v, 120, 255 - v, 255].repeat(16),
    }
}

fn state(engine: Engine) -> AppState {
    let mut state = AppState::new(Some("https://mail.example/"));
    state.settings.glass_enabled = false;
    state.browser.split_view_limit = 4;
    state.browser.connect(engine);
    let first = state.browser.active_tab().unwrap().id();
    for index in 0..40 {
        let url = format!("https://site-{index}.example/");
        state.browser.open_tab(&url).unwrap();
    }
    let ids: Vec<TabId> = state.browser.tabs().iter().map(Tab::id).collect();
    for (n, &id) in ids.iter().enumerate() {
        let icon = icon(n as u64);
        state.browser.tab_mut(id).unwrap().update(TabUpdate::Favicon(Some(icon)));
    }
    for (n, &id) in ids[1..5].iter().enumerate() {
        state.browser.move_tab_to(id, TabSection::Favourite, n).unwrap();
    }
    for (n, &id) in ids[5..9].iter().enumerate() {
        state.browser.move_tab_to(id, TabSection::Pinned, n).unwrap();
    }
    state.browser.create_folder(&ids[9..14], "Home").unwrap();
    state.browser.create_folder(&ids[12..14], "Food").unwrap();
    for &id in &ids[30..36] {
        state.browser.tab_mut(id).unwrap().asleep = true;
    }
    let work = state.browser.create_space("Work", None, None).unwrap();
    state.browser.focus_space(work);
    for index in 0..4 {
        let url = format!("https://work-{index}.example/");
        state.browser.open_tab(&url).unwrap();
    }
    let home = state.browser.spaces().first();
    state.browser.focus_space(home);
    state.activate(first);
    state
        .change_bookmarks(|bookmarks| {
            let mut n = 0;
            let mut link = |b: &mut elaris_core::bookmarks::Bookmarks, to, at| {
                n += 1;
                let url = format!("https://example.com/{n}");
                b.add_link(to, &format!("Link {n}"), &url, at).map(|_| ())
            };
            for f in 0..5 {
                let folder = bookmarks.add_folder(BookmarkId::BAR, &format!("Folder {f}"), f)?;
                let inner = bookmarks.add_folder(folder, &format!("Inner {f}"), 0)?;
                for i in 0..20 {
                    link(bookmarks, inner, i)?;
                }
                for i in 0..25 {
                    link(bookmarks, folder, i + 1)?;
                }
            }
            for i in 0..120 {
                link(bookmarks, BookmarkId::BAR, i + 5)?;
            }
            Ok(())
        })
        .unwrap();
    for index in 0..300 {
        if index % 41 == 7 {
            state.browser.add_saved_file(first, Err("No space left".into()));
        } else {
            let path = format!("/tmp/file-{index}.bin");
            state.browser.add_saved_file(first, Ok(path.into()));
        }
    }
    state
}

fn center([x, y, w, h]: [f32; 4]) -> [f32; 2] {
    [x + w / 2.0, y + h / 2.0]
}

/// What the window holds in sight, as text, one line a thing.
fn snapshot(window: &Window, (w, h): (f32, f32)) -> Vec<String> {
    let in_sight = |[x, y, rw, rh]: [f32; 4]| rw > 0.0 && rh > 0.0 && x < w && y < h && x + rw > 0.0 && y + rh > 0.0;
    let elements: Vec<_> = window.elements().into_iter().filter(|el| in_sight(el.visible)).collect();
    let paths: std::collections::HashSet<String> = elements.iter().map(|el| el.path.clone()).collect();
    let mut all: Vec<String> = elements
        .into_iter()
        .map(|el| {
            format!(
                "el {:?} {} label {:?} text {:?} rect {:?} opacity {} {} hover {} focus {} {}",
                el.key, el.path, el.label, el.text, el.visible, el.opacity, el.layer_opacity,
                el.hover, el.focused, el.exiting
            )
        })
        .collect();
    let told: Vec<serde_json::Map<String, serde_json::Value>> =
        serde_json::from_str(&window.a11y_json()).unwrap();
    all.extend(told.into_iter().filter_map(|mut item| {
        // A place in the list, which what is out of sight moves.
        item.remove("a");
        if item.get("i").and_then(|i| i.as_str()).is_some_and(|i| i.ends_with("-rows")) {
            item.remove("r");
        }
        let path = item.get("p").and_then(|p| p.as_str()).unwrap_or_default();
        paths.contains(path).then(|| format!("a11y {}", serde_json::Value::Object(item)))
    }));
    all.extend(window.instances.iter().filter(|shape| shape.rect[2] > 2.5).map(|shape| {
        format!(
            "shape rect {:?} radii {:?} fill {:?} border {:?} params {:?} uv {:?} clip {:?} fade {:?}",
            shape.rect, shape.radii, shape.fill, shape.border, shape.params, shape.uv, shape.clip,
            shape.fade
        )
    }));
    all
}

fn drawn(window: &Window) -> u64 {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    for shape in window.instances.iter() {
        let f = |v: [f32; 4]| v.map(f32::to_bits);
        (f(shape.rect), f(shape.fill), f(shape.params), f(shape.uv), f(shape.clip)).hash(&mut hash);
        (f(shape.border), f(shape.radii), shape.fade).hash(&mut hash);
    }
    hash.finish()
}

fn difference(a: &[String], b: &[String]) -> String {
    let count = |lines: &[String]| {
        let mut map = std::collections::BTreeMap::<String, i64>::new();
        for line in lines {
            *map.entry(line.clone()).or_default() += 1;
        }
        map
    };
    let (ca, cb) = (count(a), count(b));
    let only = |x: &std::collections::BTreeMap<String, i64>,
                y: &std::collections::BTreeMap<String, i64>| {
        x.iter()
            .filter(|(k, n)| **n > y.get(*k).copied().unwrap_or(0))
            .map(|(k, _)| k.chars().take(420).collect::<String>())
            .take(5)
            .collect::<Vec<_>>()
    };
    let first = a.iter().zip(b).position(|(a, b)| a != b);
    format!(
        "{} lines before, {} after, first apart at {first:?}\n  only before: {:#?}\n  only after: {:#?}",
        a.len(),
        b.len(),
        only(&ca, &cb),
        only(&cb, &ca)
    )
}

impl Walk {
    fn new(seed: u64) -> Self {
        let (engine, fake) = Engine::fake();
        let size = (1100.0, 700.0);
        let mut window = Runtime::new(state(engine), crate::ui::view, size, Env::new(false, 1.0));
        window.poll = Some(crate::app::poll);
        window.on_key = Some(crate::shortcuts::on_key);
        set_copies(&mut window, seed);
        let mut walk = Self {
            seed,
            rng: Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            window,
            engine: fake,
            size,
            scale: 1.0,
            pointer: [500.0, 300.0],
            step: 0,
            frames: 0,
            rests: 0,
            compared: 0,
            log: VecDeque::new(),
            failures: Vec::new(),
            downloads: Vec::new(),
            settled: false,
            rested: false,
            class: Class::Input,
            replied: false,
            dt: 1.0 / 60.0,
            key_moved_focus: false,
        };
        walk.run(30);
        walk
    }

    fn fail(&mut self, kind: &str, what: String) {
        // Every frame that differs from its second paint is listed, to hold against the control.
        let kind = &if kind == "copies" { format!("copies@{}", self.step) } else { kind.to_owned() };
        let listed = self.failures.iter().filter(|(k, _)| k.starts_with("copies@")).count();
        if self.failures.iter().any(|(k, _)| k == kind) || kind.starts_with("copies@") && listed >= 12 {
            return;
        }
        let log: Vec<_> = self.log.iter().cloned().collect();
        println!(
            "WALK FAIL seed={} step={} kind={kind}: {what}\nWALK last actions: {log:#?}",
            self.seed, self.step
        );
        self.failures.push((kind.to_owned(), format!("step {}: {what}", self.step)));
    }

    /// Answers what the engine was asked.
    fn answer(&mut self) {
        let mut answers = Vec::new();
        for command in self.engine.commands.try_iter() {
            match command {
                Command::View(id, ViewCommand::Sleep { .. }) => answers.push(Update::Tab(
                    id,
                    TabUpdate::Slept {
                        kept: true,
                        blockers: 0,
                    },
                )),
                Command::PreflightClose(id) => answers.push(Update::CloseDecision(id, true)),
                Command::CloseForReset(id, epoch) => answers.push(Update::ViewReset(id, epoch)),
                _ => {}
            }
        }
        self.replied = !answers.is_empty();
        for answer in answers {
            let _ = self.engine.updates.send(answer);
        }
    }

    fn frame_of(&mut self, dt: f64) -> bool {
        let moving = self.window.frame(dt);
        self.frames += 1;
        self.answer();
        if self.window.panic_report().is_some() {
            panic!("the window caught a panic");
        }
        if self.settled && self.class == Class::Scroll {
            self.filled("while scrolling");
        }
        if self.frames % 13 == 0 {
            self.copies("mid step");
        }
        moving
    }

    fn frame(&mut self) -> bool {
        self.frame_of(self.dt)
    }

    fn run(&mut self, frames: usize) {
        for _ in 0..frames {
            self.frame();
        }
    }

    fn some_frames(&mut self) {
        let n = 1 + self.rng.below(20);
        let late = self.rng.chance(8).then(|| self.rng.below(n));
        for i in 0..n {
            let dt = if Some(i) == late { 0.05 } else { self.dt };
            self.frame_of(dt);
        }
    }

    fn copies(&mut self, when: &str) {
        if let Some(what) = check_copies(&mut self.window, self.seed) {
            let what: String = what.chars().take(900).collect();
            self.fail("copies", format!("{when}: {what}"));
        }
    }

    /// The Bookmarks and Downloads lists show rows wherever they reach into the view.
    fn filled(&mut self, when: &str) {
        let pages = [
            (BOOKMARKS_SCROLL, "bookmarks-rows", "bookmarks-row-"),
            (DOWNLOADS_SCROLL, "downloads-rows", "download-"),
        ];
        let active = self.window.state.browser.active_tab();
        let address = active.map(|tab| tab.url.clone()).unwrap_or_default();
        if !(address.starts_with("elaris://bookmarks") || address.starts_with("elaris://downloads")) {
            return;
        }
        let all = self.window.elements();
        for (region, list, prefix) in pages {
            let Some(r) = all.iter().find(|el| el.key.as_deref() == Some(region) && !el.exiting)
            else {
                continue;
            };
            // The downloads panel has a list of the same name: take the page's.
            let inside = |mut at: Option<usize>, key: &str| {
                while let Some(i) = at {
                    if all[i].key.as_deref() == Some(key) {
                        return true;
                    }
                    at = all[i].parent;
                }
                false
            };
            let Some((li, l)) = all.iter().enumerate().find(|(_, el)| {
                el.key.as_deref() == Some(list) && !el.exiting && inside(el.parent, region)
            }) else {
                continue;
            };
            let top = r.rect[1].max(l.rect[1]) + 6.0;
            let bottom = (r.rect[1] + r.rect[3]).min(l.rect[1] + l.rect[3]) - 6.0;
            let row = |key: &str| {
                if key.starts_with("downloads-heading") {
                    return Some(false);
                }
                let id = key.strip_prefix(prefix)?;
                id.chars().all(|c| c.is_ascii_digit()).then_some(true)
            };
            let mut rows: Vec<([f32; 4], f32, bool)> = all
                .iter()
                .filter(|el| !el.exiting && el.parent.is_some())
                .filter_map(|el| Some((el.rect, el.opacity, row(el.key.as_deref()?)?)))
                .filter(|(rect, ..)| rect[1] < bottom + 6.0 && rect[1] + rect[3] > top - 6.0)
                .filter(|_| li < all.len())
                .collect();
            rows.sort_by(|a, b| a.0[1].total_cmp(&b.0[1]));
            if bottom - top < 20.0 {
                continue;
            }
            let mut covered = top;
            let mut hole = None;
            for (rect, opacity, _) in &rows {
                if *opacity < 0.05 {
                    continue;
                }
                if rect[1] > covered + 4.0 && hole.is_none() {
                    hole = Some((covered, rect[1]));
                }
                covered = covered.max(rect[1] + rect[3]);
            }
            if covered < bottom - 4.0 {
                hole = hole.or(Some((covered, bottom)));
            }
            let shown: Vec<_> = rows.iter().filter(|r| r.2).map(|r| r.1).collect();
            let most = shown.iter().copied().fold(0.0_f32, f32::max);
            let least = shown.iter().copied().fold(1.0_f32, f32::min);
            if let Some((from, to)) = hole {
                let spans: Vec<_> = rows.iter().map(|r| (r.0[1], r.0[3], r.1)).collect();
                self.fail(
                    "hole",
                    format!("{when}: {list} empty from {from} to {to}, view {top}..{bottom}: {spans:?}"),
                );
            }
            if !shown.is_empty() && most - least > 0.05 {
                self.fail("faint", format!("{when}: {list} rows drawn at {least} beside {most}"));
            }
        }
    }

    fn places(&self) -> Vec<(String, f64, f64)> {
        self.window.walk_scrolls()
    }

    /// Ends what may keep a window awake by right.
    fn calm(&mut self) {
        let busy: Vec<(TabId, bool, bool)> = self
            .window
            .state
            .browser
            .tabs()
            .iter()
            .filter(|tab| tab.loading || tab.playing_audio)
            .map(|tab| (tab.id(), tab.loading, tab.playing_audio))
            .collect();
        for (id, loading, audio) in busy {
            if loading {
                self.send(id, TabUpdate::Loading(false));
            }
            if audio {
                self.send(id, TabUpdate::PlayingAudio(false));
            }
        }
        for (id, bytes) in std::mem::take(&mut self.downloads) {
            self.download_news(id, Status::Completed, bytes);
        }
    }

    fn send(&mut self, id: TabId, update: TabUpdate) {
        let _ = self.engine.updates.send(Update::Tab(id, update));
    }

    fn download_news(&mut self, id: DownloadId, status: Status, bytes: u64) {
        let _ = self.engine.updates.send(Update::Download(
            id,
            DownloadUpdate {
                filename: format!("live-{}.zip", id.get()),
                source_url: "https://example.com/live.zip".into(),
                destination: (status == Status::Completed).then(|| "/tmp/live.zip".into()),
                status,
                bytes_downloaded: bytes,
                total_bytes: Some(1_000_000),
                error: (status == Status::Failed).then(|| "The connection was lost".into()),
                private: false,
                can_resume: true,
                retrying: false,
                announced: false,
                native_id: id.get(),
            },
            elaris_core::context::ContextKey::DEFAULT,
        ));
    }

    /// Draws until nothing moves and nothing changes for a second.
    fn until_quiet(&mut self) -> bool {
        let mut quiet = 0;
        let mut last = drawn(&self.window);
        let mut was_moving = true;
        let mut moving_frames = 0;
        for n in 0..480 {
            let asleep = !was_moving && self.window.wake_deadline().is_none() && !self.replied;
            let moving = self.frame();
            let now = drawn(&self.window);
            if now != last && asleep && n > 1 {
                self.fail("changed-asleep", "a window with no wake changed".into());
            }
            quiet = if moving { 0 } else { quiet + 1 };
            moving_frames += usize::from(moving);
            last = now;
            was_moving = moving;
            if quiet >= 60 {
                return true;
            }
        }
        let moving: Vec<_> = self
            .window
            .elements()
            .into_iter()
            .filter(|el| el.moving || el.loop_phase.is_some() || el.revealing)
            .map(|el| (el.key, el.path, el.rect))
            .take(6)
            .collect();
        let deadline = self.window.wake_deadline();
        let loading: Vec<_> = self.window.state.browser.tabs().iter()
            .filter(|t| t.loading || t.playing_audio).map(|t| (t.id().raw(), t.loading, t.playing_audio)).collect();
        self.fail(
            "never-rests",
            format!("still awake after 480 frames of {}, {moving_frames} moving; wake {deadline:?}; moving {moving:?}; loading {loading:?}", self.dt),
        );
        false
    }

    fn rest(&mut self) {
        self.calm();
        // Frames as long as the runtime takes them, past toasts and delayed work.
        self.settled = false;
        for n in 0..90 {
            if n % 20 == 10 {
                self.calm();
            }
            self.frame_of(0.5);
        }
        if !self.until_quiet() {
            return;
        }
        self.rests += 1;
        self.settled = true;
        self.copies("at rest");
        self.filled("at rest");
        for (path, offset, max) in self.places() {
            if !offset.is_finite() || !max.is_finite() || offset < -0.5 || offset > max + 0.5 {
                self.fail("scroll-range", format!("{path} at {offset} of 0..={max}"));
            }
        }
        self.focus_check();
        let before = snapshot(&self.window, self.size);
        let places = self.places();
        KEEPS_ROWS.set(false);
        self.window.invalidate_memos_by_prefix("");
        self.window.update(|_, _| {});
        let quiet = self.until_quiet();
        let after = snapshot(&self.window, self.size);
        KEEPS_ROWS.set(true);
        self.compared += 1;
        let ages = |lines: &[String]| {
            let count = |what: &str| lines.iter().filter(|l| l.contains(what)).count();
            [count("Just now"), count("min ago")]
        };
        if quiet && before != after && ages(&before) == ages(&after) {
            self.fail("rebuild", difference(&before, &after));
        }
        let now = self.places();
        for (path, offset, _) in &places {
            if let Some((_, to, _)) = now.iter().find(|p| &p.0 == path)
                && (to - offset).abs() > 0.5
            {
                self.fail("moved-on-rebuild", format!("{path} went from {offset} to {to}"));
            }
        }
    }

    fn focus_check(&mut self) {
        let all = self.window.elements();
        let focused: Vec<_> = all.iter().filter(|el| el.focused && !el.exiting).collect();
        if focused.len() > 1 {
            let keys: Vec<_> = focused.iter().map(|el| (&el.key, &el.path)).collect();
            self.fail("two-focused", format!("{keys:?}"));
        }
        let Some(focused) = focused.first() else {
            return;
        };
        if !self.key_moved_focus {
            return;
        }
        let mut at = focused.parent;
        while let Some(i) = at {
            if all[i].scroll_axes[1] {
                let [_, top, _, height] = all[i].rect;
                let [_, y, _, h] = focused.rect;
                if h <= height && (y < top - 2.0 || y + h > top + height + 2.0) {
                    let what = format!(
                        "{:?} at {y}+{h} outside {:?} {top}+{height}",
                        focused.key, all[i].key
                    );
                    self.fail("focus-out-of-view", what);
                }
                return;
            }
            at = all[i].parent;
        }
    }

    // ---- helpers for actions ----

    /// The keys of what is in sight and starts with `prefix`, and where.
    fn seen(&self, prefix: &str) -> Vec<(String, [f32; 4])> {
        let (w, h) = self.size;
        self.window
            .elements()
            .into_iter()
            .filter(|el| !el.exiting && !el.inert && el.visible[2] > 6.0 && el.visible[3] > 6.0)
            .filter_map(|el| Some((el.key?, el.visible)))
            .filter(|(key, _)| key.starts_with(prefix))
            .filter(|(_, r)| {
                let [x, y] = center(*r);
                x > 0.0 && y > 0.0 && x < w && y < h
            })
            .collect()
    }

    fn tab_rows(&self) -> Vec<(String, [f32; 4])> {
        let digits = |k: &str, p: &str| {
            k.strip_prefix(p).is_some_and(|r| r.chars().all(|c| c.is_ascii_digit()))
        };
        let mut rows = self.seen("tab-");
        rows.retain(|(k, _)| digits(k, "tab-"));
        let mut favourites = self.seen("favourite-");
        favourites.retain(|(k, _)| digits(k, "favourite-"));
        rows.extend(favourites);
        rows
    }

    fn point(&mut self, [x, y]: [f32; 2]) {
        self.pointer = [x, y];
        self.window.pointer_move(x, y);
    }

    fn click_at(&mut self, at: [f32; 2]) {
        self.point(at);
        self.run(1);
        self.window.pointer_down(at[0], at[1]);
        let held = 1 + self.rng.below(3);
        self.run(held);
        self.window.pointer_up(at[0], at[1]);
        self.some_frames();
    }

    fn click_prefix(&mut self, prefix: &str) -> Option<String> {
        let (key, rect) = self.rng.pick(&self.seen(prefix))?;
        self.click_at(center(rect));
        Some(key)
    }

    fn key_with(&mut self, key: Key, mods: Mods) {
        let focus = |w: &Window| {
            let mut all = w.elements().into_iter();
            all.find(|el| el.focused).map(|el| el.path)
        };
        let before = focus(&self.window);
        self.window.key(KeyEvent { key, mods });
        self.frame();
        let after = focus(&self.window);
        self.key_moved_focus = before != after;
    }

    fn press(&mut self, key: Key) {
        self.key_with(key, Mods::default());
    }

    fn command(&mut self, letter: char) {
        let mods = Mods {
            cmd: true,
            ctrl: true,
            ..Mods::default()
        };
        self.key_with(Key::Command(letter), mods);
    }

    fn shortcut(&mut self, shortcut: Shortcut) {
        self.window.update(move |state, tx| {
            crate::shortcuts::dispatch(state, shortcut, tx);
            tx.animated();
        });
        self.some_frames();
    }

    fn change(&mut self, act: impl FnOnce(&mut AppState, &mut elaris_ui::Tx)) {
        self.window.update(|state, tx| {
            act(state, tx);
            tx.animated();
        });
        self.some_frames();
    }

    fn a_tab(&mut self) -> TabId {
        let ids: Vec<TabId> = self.window.state.browser.tabs().iter().map(Tab::id).collect();
        match self.rng.pick(&ids) {
            Some(id) => id,
            None => {
                self.change(|state, _| {
                    let _ = state.open_tab_in_front("https://refill.example/");
                });
                self.window.state.browser.tabs().iter().next().unwrap().id()
            }
        }
    }

    fn active(&self) -> Option<TabId> {
        self.window.state.browser.active_tab().map(Tab::id)
    }

    fn show_page(&mut self, address: &'static str) {
        let history = elaris_core::history::History::open(std::path::Path::new(":memory:")).unwrap();
        for index in 0..150 {
            let url = format!("https://visited.example/{index}");
            history.record_visit(&url, &format!("Visit {index}")).unwrap();
        }
        let page = history.page("", None).unwrap();
        let in_front = self.rng.chance(20) || self.active().is_none();
        let tab = self.active();
        self.change(move |state, _| {
            state.history_page.page = Some(page);
            if in_front {
                let _ = state.open_tab_in_front(address);
            } else if let Some(tab) = tab {
                if let Some(route) = InternalRoute::parse(address) {
                    let _ = state.browser.navigate_internal(tab, route);
                } else {
                    let _ = state.browser.navigate(tab, address);
                }
            }
        });
    }

    fn over_list(&mut self, sidebar: bool) -> [f32; 2] {
        let (w, h) = self.size;
        let key = if sidebar { "tabs-scroll" } else { "viewport" };
        let found = self.seen(key);
        match found.iter().find(|(k, _)| k == key) {
            Some((_, rect)) => {
                let [x, y, rw, rh] = *rect;
                [
                    x + rw * (0.3 + self.rng.below(5) as f32 * 0.1),
                    y + rh * (0.2 + self.rng.below(7) as f32 * 0.1),
                ]
            }
            None if sidebar => [100.0, h / 2.0],
            None => [w * 0.65, h / 2.0],
        }
    }

    fn notches(&mut self, sidebar: bool) {
        let at = self.over_list(sidebar);
        self.point(at);
        let dy = if self.rng.chance(60) { -120.0 } else { 120.0 };
        for _ in 0..1 + self.rng.below(5) {
            self.window.wheel_event(WheelEvent::new(0.0, dy).notch(true).at(at[0], at[1]));
            let between = 1 + self.rng.below(4);
            self.run(between);
        }
    }

    fn swipe(&mut self, sidebar: bool, dx: f32, dy: f32, momentum: bool) {
        let at = self.over_list(sidebar);
        self.point(at);
        let pad = |dx, dy, phase| {
            WheelEvent::new(dx, dy).phase(phase).precise(true).at(at[0], at[1])
        };
        let n = 2 + self.rng.below(6);
        for i in 0..n {
            let phase = if i == 0 { GesturePhase::Began } else { GesturePhase::Moved };
            self.window.wheel_event(pad(dx, dy, phase));
            self.frame();
        }
        self.window.wheel_event(pad(0.0, 0.0, GesturePhase::Ended));
        self.frame();
        if momentum {
            let mut by = 1.0;
            for i in 0..4 + self.rng.below(16) {
                let phase = if i == 0 { GesturePhase::Began } else { GesturePhase::Moved };
                self.window
                    .wheel_event(pad(dx * by, dy * by, phase).momentum(true));
                self.frame();
                by *= 0.85;
            }
            // Sometimes the fingers come back before the momentum ends.
            if self.rng.chance(85) {
                self.window
                    .wheel_event(pad(0.0, 0.0, GesturePhase::Ended).momentum(true));
                self.frame();
            }
        }
    }

    fn drag(&mut self) -> String {
        let rows = self.tab_rows();
        let Some((key, rect)) = self.rng.pick(&rows) else {
            return "drag: no row".into();
        };
        let start = center(rect);
        self.point(start);
        self.run(1);
        self.window.pointer_down(start[0], start[1]);
        self.run(1);
        let list = self.seen("tabs-scroll").first().map_or(rect, |r| r.1);
        let kind = self.rng.below(5);
        let to = match kind {
            0 => [start[0], list[1] + list[3] - 5.0],
            1 => [start[0], (list[1] + list[3] + 20.0).min(self.size.1 - 4.0)],
            2 => [start[0], list[1] + 4.0],
            _ => self.rng.pick(&rows).map_or(start, |r| center(r.1)),
        };
        let steps = 3 + self.rng.below(6);
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            self.point([start[0] + (to[0] - start[0]) * t, start[1] + (to[1] - start[1]) * t]);
            self.frame();
        }
        let hold = if kind == 0 || kind == 2 { 20 + self.rng.below(60) } else { self.rng.below(10) };
        self.run(hold);
        let escaped = self.rng.chance(12);
        if escaped {
            self.press(Key::Escape);
        }
        self.window.pointer_up(self.pointer[0], self.pointer[1]);
        self.some_frames();
        format!("drag {key} to kind {kind} {to:?} held {hold} escaped {escaped}")
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.press(Key::Text(c.to_string().into()));
        }
    }

    fn letter(&mut self) -> String {
        let letters = ["a", "e", "i", "l", "n", "s", "f", "1", "2", " "];
        self.rng.pick(&letters).unwrap().to_owned()
    }

    fn bookmark_ids(&self) -> (Vec<BookmarkId>, Vec<BookmarkId>) {
        let bookmarks = self.window.state.bookmarks();
        let (mut folders, mut links) = (vec![BookmarkId::BAR, BookmarkId::OTHER], Vec::new());
        let mut stack: Vec<_> = bookmarks.roots().to_vec();
        while let Some(item) = stack.pop() {
            for child in item.children() {
                if child.url().is_some() {
                    links.push(child.id);
                } else {
                    folders.push(child.id);
                }
                stack.push(child);
            }
        }
        (folders, links)
    }

    /// One action: what it did, and what it may change.
    fn act(&mut self) -> (String, Class) {
        let roll = self.rng.below(1000);
        use Class::{Input, Scroll, Still};
        match roll {
            0..25 => {
                if self.rng.chance(50) {
                    self.shortcut(Shortcut::NewTab);
                    let text = format!("new{}.example", self.step);
                    self.type_text(&text);
                    self.press(Key::Enter);
                    self.some_frames();
                    (format!("new tab by address bar, type {text}, Enter"), Input)
                } else {
                    let url = format!("https://opened-{}.example/", self.step);
                    let u = url.clone();
                    self.change(move |state, _| {
                        let _ = state.open_tab_in_front(&u);
                    });
                    (format!("open {url}"), Input)
                }
            }
            25..60 => {
                if self.window.state.browser.tabs().len() < 20 {
                    let url = format!("https://refill-{}.example/", self.step);
                    self.change(move |state, _| {
                        let _ = state.open_tab_in_front(&url);
                    });
                    return ("refill a tab".into(), Input);
                }
                if self.rng.chance(60)
                    && let Some((key, rect)) = self.rng.pick(&self.tab_rows())
                {
                    self.point(center(rect));
                    self.some_frames();
                    let close = key.replace("tab-", "close-");
                    if let Some((k, r)) = self.seen(&close).into_iter().find(|(k, _)| k == &close) {
                        self.click_at(center(r));
                        return (format!("hover {key}, click {k}"), Input);
                    }
                    (format!("hover {key}, no close button"), Scroll)
                } else {
                    self.command('w');
                    self.some_frames();
                    ("Cmd+W".into(), Input)
                }
            }
            60..130 => match self.rng.below(3) {
                0 => match self.rng.pick(&self.tab_rows()) {
                    Some((key, rect)) => {
                        self.click_at(center(rect));
                        (format!("click {key}"), Input)
                    }
                    None => ("no row to click".into(), Scroll),
                },
                1 => {
                    let which = self.rng.pick(&[
                        Shortcut::NextTab,
                        Shortcut::PreviousTab,
                        Shortcut::SelectTab(3),
                        Shortcut::SelectLastTab,
                        Shortcut::ReopenClosedTab,
                    ]);
                    self.shortcut(which.unwrap());
                    (format!("shortcut {which:?}"), Input)
                }
                _ => {
                    let id = self.a_tab();
                    self.change(move |state, _| state.activate(id));
                    (format!("activate tab {}", id.raw()), Input)
                }
            },
            130..150 => {
                if self.rng.chance(50) {
                    let id = self.a_tab();
                    self.change(move |state, _| state.sleep_now(id));
                    (format!("sleep tab {}", id.raw()), Input)
                } else {
                    let id = self.a_tab();
                    self.change(move |state, _| {
                        if state.browser.visible_tabs().contains(&Some(id)) {
                            return;
                        }
                        if let Some(tab) = state.browser.tab_mut(id).filter(|t| !t.is_internal()) {
                            tab.asleep = !tab.asleep;
                        }
                    });
                    (format!("flip asleep of {}", id.raw()), Input)
                }
            }
            150..185 => {
                let id = self.a_tab();
                let section = self
                    .rng
                    .pick(&[TabSection::Favourite, TabSection::Pinned, TabSection::Regular])
                    .unwrap();
                let at = self.rng.below(6);
                self.change(move |state, tx| {
                    let _ = state.browser.move_tab_to(id, section, at);
                    tx.motion(crate::ui::TAB_REORDER_MOTION);
                });
                (format!("move tab {} to {section:?} {at}", id.raw()), Input)
            }
            185..220 => {
                let id = self.a_tab();
                let folders: Vec<_> =
                    self.window.state.browser.folders().iter().map(|f| f.id).collect();
                let folder = self.rng.pick(&folders);
                match (self.rng.below(5), folder) {
                    (0, Some(f)) => {
                        self.change(move |state, _| state.move_tab_into_folder(id, f));
                        (format!("tab {} into folder {f:?}", id.raw()), Input)
                    }
                    (1, _) => {
                        self.change(move |state, _| state.move_tab_out_of_folder(id));
                        (format!("tab {} out of folder", id.raw()), Input)
                    }
                    (2, _) => {
                        self.shortcut(Shortcut::FolderWithTab);
                        self.press(Key::Enter);
                        ("folder with tab, Enter".into(), Input)
                    }
                    (_, Some(f)) => {
                        self.change(move |state, _| state.toggle_folder(f));
                        (format!("fold {f:?}"), Input)
                    }
                    _ => {
                        self.shortcut(Shortcut::NewFolder);
                        self.press(Key::Enter);
                        ("new folder".into(), Input)
                    }
                }
            }
            220..240 => {
                let id = self.a_tab();
                self.change(move |state, tx| state.start_tab_rename(id, tx));
                let text = self.letter();
                self.type_text(&text);
                let end = if self.rng.chance(70) { Key::Enter } else { Key::Escape };
                self.press(end.clone());
                (format!("rename tab {} type {text} {end:?}", id.raw()), Input)
            }
            240..260 => {
                if self.rng.chance(60) {
                    let id = self.a_tab();
                    let side = self.rng.below(2);
                    self.change(move |state, _| state.place_split_tab(id, side));
                    (format!("split with {} side {side}", id.raw()), Input)
                } else {
                    self.shortcut(Shortcut::ExitSplit);
                    ("exit split".into(), Input)
                }
            }
            260..340 => {
                let shown = self.active();
                let id = if self.rng.chance(35) { shown.unwrap_or_else(|| self.a_tab()) } else { self.a_tab() };
                if self.window.state.browser.tab(id).is_none_or(|t| t.is_internal()) {
                    return ("news for no page".into(), Still);
                }
                let update = match self.rng.below(4) {
                    0 => TabUpdate::Title(format!("Title {}", self.rng.below(50))),
                    1 => TabUpdate::Favicon(Some(icon(self.rng.next() % 97))),
                    2 => TabUpdate::PlayingAudio(self.rng.chance(50)),
                    _ => TabUpdate::Loading(self.rng.chance(50)),
                };
                let what = format!("page of tab {} says {update:?}", id.raw());
                let what: String = what.chars().take(90).collect();
                self.send(id, update);
                self.some_frames();
                (what, Still)
            }
            340..390 => {
                self.notches(true);
                ("notches in sidebar".into(), Scroll)
            }
            390..430 => {
                let dy = if self.rng.chance(50) { -30.0 } else { 30.0 };
                let dy = if self.rng.chance(15) { dy * 20.0 } else { dy };
                self.swipe(true, 0.0, dy, true);
                (format!("swipe sidebar dy {dy}"), Scroll)
            }
            430..455 => {
                let [x, _] = self.over_list(true);
                for i in 0..12 {
                    let y = 60.0 + i as f32 * (self.size.1 - 80.0) / 12.0;
                    self.point([x, y]);
                    self.frame();
                }
                ("hover sweep sidebar".into(), Scroll)
            }
            455..500 => {
                let what = self.drag();
                (what, Input)
            }
            500..525 => {
                if self.window.state.sidebar.collapsed && self.rng.chance(50) {
                    let y = self.size.1 / 2.0;
                    self.point([2.0, y]);
                    self.run(20);
                    let rows = self.tab_rows();
                    if let Some((key, rect)) = self.rng.pick(&rows) {
                        self.point(center(rect));
                        self.some_frames();
                        if self.rng.chance(50) {
                            self.click_at(center(rect));
                        } else {
                            self.notches(true);
                        }
                        (format!("floating panel over {key}"), Input)
                    } else {
                        ("floating panel".into(), Scroll)
                    }
                } else {
                    self.change(crate::ui::toggle_sidebar);
                    ("toggle sidebar".into(), Input)
                }
            }
            525..545 => {
                let dx = if self.rng.chance(50) { -60.0 } else { 60.0 };
                self.swipe(true, dx, 0.0, false);
                (format!("swipe between spaces dx {dx}"), Input)
            }
            545..640 => {
                let pages = [
                    "elaris://settings",
                    "elaris://settings/keyboard",
                    "elaris://history",
                    "elaris://downloads",
                    "elaris://bookmarks",
                    "elaris://bookmarks",
                    "elaris://downloads",
                    "https://elsewhere.example/",
                ];
                let page = self.rng.pick(&pages).unwrap();
                self.show_page(page);
                (format!("show {page}"), Input)
            }
            640..660 => {
                let forward = self.rng.chance(40);
                if let Some(id) = self.active() {
                    self.change(move |state, _| {
                        if forward {
                            state.browser.go_forward(id);
                        } else {
                            state.browser.go_back(id);
                        }
                    });
                }
                (format!("history forward {forward}"), Input)
            }
            660..695 => {
                self.notches(false);
                ("notches in page".into(), Scroll)
            }
            695..725 => {
                let dy = if self.rng.chance(50) { -45.0 } else { 45.0 };
                let dy = if self.rng.chance(20) { dy * 30.0 } else { dy };
                self.swipe(false, 0.0, dy, true);
                (format!("swipe page dy {dy}"), Scroll)
            }
            725..815 => {
                let keys = [
                    Key::PageDown,
                    Key::PageUp,
                    Key::Text(" ".into()),
                    Key::Home,
                    Key::End,
                    Key::Up,
                    Key::Down,
                    Key::Left,
                    Key::Right,
                    Key::Tab,
                    Key::Tab,
                    Key::Down,
                    Key::Enter,
                    Key::Escape,
                    Key::Text("l".into()),
                ];
                // Into the page's list first, sometimes.
                if self.rng.chance(35) {
                    let search = self.rng.pick(&[BOOKMARKS_SEARCH, DOWNLOADS_SEARCH, HISTORY_SEARCH, "settings-search-field"]).unwrap();
                    if !self.seen(search).is_empty() {
                        self.window.update(move |_, tx| tx.focus(search.to_owned(), true));
                        self.frame();
                        self.press(Key::Tab);
                        self.press(Key::Down);
                    }
                }
                let mut did = Vec::new();
                for _ in 0..1 + self.rng.below(6) {
                    let key = self.rng.pick(&keys).unwrap();
                    let shift = key == Key::Tab && self.rng.chance(30);
                    did.push(format!("{key:?}{}", if shift { "+shift" } else { "" }));
                    self.key_with(key, Mods { shift, ..Mods::default() });
                    let n = self.rng.below(6);
                    self.run(n);
                }
                (format!("keys {did:?}"), Input)
            }
            815..840 => {
                let search = [BOOKMARKS_SEARCH, DOWNLOADS_SEARCH, HISTORY_SEARCH]
                    .into_iter()
                    .find(|key| !self.seen(key).is_empty());
                match search {
                    Some(search) => {
                        self.window.update(move |_, tx| tx.focus(search.to_owned(), true));
                        self.frame();
                        let text = self.letter();
                        self.type_text(&text);
                        self.some_frames();
                        let clear = self.rng.chance(60);
                        if clear {
                            self.press(Key::Backspace);
                        }
                        (format!("search {search} for {text:?} clear {clear}"), Input)
                    }
                    None => ("no search field".into(), Scroll),
                }
            }
            840..885 => {
                let (folders, links) = self.bookmark_ids();
                let folder = self.rng.pick(&folders).unwrap();
                let link = self.rng.pick(&links);
                match self.rng.below(5) {
                    0 => {
                        self.change(move |state, tx| show_folder(state, folder, tx));
                        (format!("show folder {}", folder.get()), Input)
                    }
                    1 => {
                        let n = self.step;
                        let first = self.rng.chance(50);
                        self.change(move |state, _| {
                            state.change_bookmarks(|b| {
                                let id = b.add_link(folder, &format!("Added {n}"), "https://added.example/", 0)?;
                                if first {
                                    b.move_to(id, folder, 0)?;
                                }
                                Ok(())
                            });
                        });
                        (format!("add bookmark to {} first {first}", folder.get()), Input)
                    }
                    2 => {
                        if let Some(id) = link {
                            self.change(move |state, _| {
                                state.change_bookmarks(|b| b.remove(id).map(|_| ()));
                            });
                        }
                        (format!("delete bookmark {:?}", link.map(BookmarkId::get)), Input)
                    }
                    3 => {
                        if let Some(id) = link {
                            let n = self.step;
                            self.change(move |state, _| {
                                state.change_bookmarks(|b| b.edit(id, &format!("Renamed {n}"), None));
                            });
                        }
                        (format!("rename bookmark {:?}", link.map(BookmarkId::get)), Input)
                    }
                    _ => {
                        if let Some(id) = link {
                            self.change(move |state, _| {
                                state.change_bookmarks(|b| b.move_to(id, folder, 0).map(|_| ()));
                            });
                        }
                        (format!("move bookmark {:?} to {}", link.map(BookmarkId::get), folder.get()), Input)
                    }
                }
            }
            885..930 => match self.rng.below(5) {
                0 => {
                    let n = self.step;
                    let mut started = None;
                    self.window.update(|state, _| {
                        let url = format!("https://example.com/live-{n}.zip");
                        started = state.browser.start_download(Request::new(url)).ok();
                    });
                    if let Some(id) = started {
                        self.downloads.push((id, 0));
                        self.download_news(id, Status::Downloading, 10);
                    }
                    self.some_frames();
                    (format!("start a download {:?}", started.map(|id| id.get())), Input)
                }
                1 | 2 => {
                    let at = self.rng.below(self.downloads.len());
                    let Some(entry) = self.downloads.get_mut(at) else {
                        return ("no download".into(), Still);
                    };
                    entry.1 += 90_000;
                    let (id, bytes) = *entry;
                    self.download_news(id, Status::Downloading, bytes);
                    self.some_frames();
                    (format!("download {} progresses", id.get()), Still)
                }
                3 => {
                    let at = self.rng.below(self.downloads.len());
                    if at >= self.downloads.len() {
                        return ("no download".into(), Still);
                    }
                    let (id, bytes) = self.downloads.remove(at);
                    let status = if self.rng.chance(50) { Status::Completed } else { Status::Failed };
                    self.download_news(id, status, bytes);
                    self.some_frames();
                    (format!("download {} ends {status:?}", id.get()), Input)
                }
                _ => {
                    let failed: Vec<_> = self
                        .window
                        .state
                        .browser
                        .downloads()
                        .iter()
                        .filter(|d| d.status == Status::Failed)
                        .map(|d| d.id)
                        .collect();
                    let Some(id) = self.rng.pick(&failed) else {
                        return ("nothing to retry".into(), Still);
                    };
                    let mut retried = None;
                    self.window.update(|state, tx| {
                        retried = state.browser.retry_download(id).ok();
                        tx.animated();
                    });
                    if let Some(new) = retried {
                        self.downloads.push((new, 0));
                        self.download_news(new, Status::Downloading, 5);
                    }
                    self.some_frames();
                    (format!("retry download {}", id.get()), Input)
                }
            },
            930..960 => {
                if self.rng.chance(15) {
                    self.shortcut(Shortcut::OpenDownloads);
                    return ("downloads panel".into(), Input);
                }
                self.shortcut(Shortcut::FocusOmnibox);
                let text = self.letter();
                self.type_text(&text);
                for _ in 0..self.rng.below(4) {
                    let key = if self.rng.chance(60) { Key::Down } else { Key::Up };
                    self.press(key);
                }
                if let Some((_, rect)) = self.rng.pick(&self.seen("omnibox-result-")) {
                    self.point(center(rect));
                    self.some_frames();
                }
                let end = if self.rng.chance(75) { Key::Escape } else { Key::Enter };
                self.press(end.clone());
                self.some_frames();
                (format!("address bar {text:?} then {end:?}"), Input)
            }
            960..975 => {
                let size = self
                    .rng
                    .pick(&[(720.0, 560.0), (1600.0, 900.0), (1100.0, 360.0), (1100.0, 700.0), (1100.0, 700.0)])
                    .unwrap();
                let scale = self.rng.pick(&[1.0, 1.25, 2.0]).unwrap();
                (self.size, self.scale) = (size, scale);
                self.window.set_viewport(size, scale);
                self.some_frames();
                (format!("window {size:?} at {scale}x"), Input)
            }
            975..990 => {
                let what = match self.rng.below(4) {
                    0 => {
                        let dark = self.rng.chance(50);
                        self.window.set_system_dark(dark);
                        format!("dark {dark}")
                    }
                    1 => {
                        let on = self.rng.chance(40);
                        self.window.set_system_reduced_motion(on);
                        format!("reduced motion {on}")
                    }
                    2 => {
                        self.window.window_focus(false);
                        self.window.pointer_leave();
                        self.some_frames();
                        self.window.window_focus(true);
                        "focus lost and gained".into()
                    }
                    _ => {
                        self.dt = if self.rng.chance(50) { 1.0 / 120.0 } else { 1.0 / 60.0 };
                        format!("frames of {}", self.dt)
                    }
                };
                self.some_frames();
                (what, Still)
            }
            _ => match self.click_prefix("") {
                Some(key) => (format!("click {key}"), Input),
                None => ("nothing to click".into(), Scroll),
            },
        }
    }

    fn step(&mut self) {
        let was_settled = std::mem::take(&mut self.rested);
        let places = self.places();
        // The class is known only once the action has run; frames inside it check only for the
        // kinds that scroll.
        let next = {
            let mut peek = Rng(self.rng.0);
            peek.below(1000)
        };
        self.class = if matches!(next, 340..455 | 660..725) {
            Class::Scroll
        } else {
            Class::Input
        };
        if self.class != Class::Scroll {
            self.settled = false;
        }
        let (what, class) = self.act();
        self.class = class;
        if class != Class::Scroll {
            self.settled = false;
        }
        if !matches!(what.split(' ').next(), Some("keys")) && class != Class::Still {
            self.key_moved_focus = false;
        }
        if std::env::var("WALK_TRACE").is_ok() {
            println!("WALK seed={} step={} {what}", self.seed, self.step);
        }
        self.log.push_back(format!("{}: {what}", self.step));
        if self.log.len() > 12 {
            self.log.pop_front();
        }
        self.copies("after the step");
        let rest = class == Class::Still && was_settled || self.rng.chance(22);
        if rest {
            self.rest();
            self.rested = self.settled;
            if class == Class::Still && was_settled && what.starts_with("page of tab") {
                let now = self.places();
                for (path, offset, max) in &places {
                    if let Some((_, to, to_max)) = now.iter().find(|p| &p.0 == path)
                        && (to - offset).abs() > 0.5
                        && max == to_max
                    {
                        self.fail("moved-without-reason", format!("{path} went from {offset} to {to}"));
                    }
                }
            }
        }
    }
}

fn walk(seed: u64) {
    let steps: usize = std::env::var("WALK_STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(120);
    let start = std::time::Instant::now();
    let mut walk = Walk::new(seed);
    while walk.step < steps && start.elapsed().as_secs() < 400 {
        let done = catch_unwind(AssertUnwindSafe(|| walk.step()));
        if let Err(panic) = done {
            let what = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_default();
            walk.log.push_back(format!("{}: (the step that panicked)", walk.step));
            walk.fail("panic", what.chars().take(1500).collect());
            break;
        }
        walk.step += 1;
    }
    KEEPS_ROWS.set(true);
    println!(
        "WALK done seed={} steps={} frames={} rests={} compared={} secs={} failures={:?}",
        seed,
        walk.step,
        walk.frames,
        walk.rests,
        walk.compared,
        start.elapsed().as_secs(),
        walk.failures.iter().map(|f| &f.0).collect::<Vec<_>>()
    );
    assert!(walk.failures.is_empty(), "seed {seed}: {:#?}", walk.failures.iter().map(|f| &f.0).collect::<Vec<_>>());
}

macro_rules! seeds {
    ($($name:ident = $seed:expr;)*) => {$(
        #[test]
        fn $name() {
            walk($seed);
        }
    )*};
}

seeds! {
    s01 = 1; s02 = 2; s03 = 3; s04 = 4; s05 = 5; s06 = 6; s07 = 7; s08 = 8;
    s09 = 9; s10 = 10; s11 = 11; s12 = 12; s13 = 13; s14 = 14; s15 = 15; s16 = 16;
    s17 = 17; s18 = 18; s19 = 19; s20 = 20; s21 = 21; s22 = 22; s23 = 23; s24 = 24;
    s25 = 25; s26 = 26; s27 = 27; s28 = 28; s29 = 29; s30 = 30; s31 = 31; s32 = 32;
}
