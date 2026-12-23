// SPDX-License-Identifier: GPL-3.0-only

//! What a window costs the GPU beyond its one pass. A layer is a texture of its own and at least
//! one more pass, on every frame that shows it.

use elaris_core::settings::AddressBarPosition;
use elaris_ui::render::Kind;
use elaris_ui::{Env, Runtime};

use super::screen_costs::{act, drive, screen};
use super::*;

/// The most layers any frame of a screen shows, by the names of `screen_costs`. Keep these low:
/// give a screen another layer only when its picture can't do without, and lower its number when a
/// change takes one away.
const MOST: &[(&str, usize)] = &[
    ("tabs-idle-60", 0),
    ("tabs-hover-60", 0),
    ("tabs-scroll-60", 0),
    ("tabs-bounce-60", 0),
    ("tabs-loading-60", 0),
    ("asleep-idle-60", 0),
    ("asleep-hover-60", 0),
    ("asleep-scroll-60", 0),
    ("omnibox-typing-60", 0),
    ("settings-scroll", 0),
    ("settings-hover", 0),
    ("settings-bounce", 0),
    ("bookmarks-scroll-200", 0),
    ("bookmarks-hover-200", 0),
    ("bookmarks-bounce-200", 0),
    ("bookmarks-typing-200", 0),
    ("downloads-scroll-200", 0),
    ("downloads-hover-200", 0),
    ("downloads-bounce-200", 0),
];
/// The same for what happens once, up to when it has settled.
const MOST_ONCE: &[(&str, usize)] = &[
    ("tabs-switch-60", 0),
    ("tabs-open-60", 0),
    ("tabs-folder", 0),
    ("omnibox-open-60", 0),
    ("pages-switch", 0),
];

fn window(state: AppState) -> Runtime<AppState> {
    let mut window = Runtime::new(state, crate::ui::view, (1200.0, 760.0), Env::new(true, 2.0));
    window.poll = Some(crate::app::poll);
    window.frame(0.0);
    window.frame(1.0);
    window
}

fn layers(window: &Runtime<AppState>) -> usize {
    window
        .instances
        .iter()
        .filter(|draw| draw.kind() == Some(Kind::Layer))
        .count()
}

/// The most layers any of the next `frames` shows.
fn most_layers(window: &mut Runtime<AppState>, frames: usize) -> usize {
    let shown = (0..frames).map(|_| {
        window.frame(1.0 / 60.0);
        layers(window)
    });
    shown.max().unwrap_or(0)
}

#[test]
fn a_loading_page_takes_a_layer_only_while_its_bar_fades() {
    for position in AddressBarPosition::ALL {
        let mut state = AppState::new(Some("https://example.org/"));
        state.set_address_bar(position);
        let tab = state.browser.active_tab().unwrap().id();
        let mut window = window(state);
        let (quiet, draws) = (layers(&window), window.instances.len());
        let reach = |window: &mut Runtime<AppState>, progress: f32| {
            window.update(|state, _| {
                state.browser.tab_mut(tab).unwrap().load_progress.value = progress;
            });
        };
        // It fades in and out as one picture, since its lights lie over each other.
        reach(&mut window, 0.1);
        let arriving = most_layers(&mut window, 60);
        assert!(arriving <= quiet + 1, "{position:?}: {arriving}");
        for progress in [0.1, 0.35, 0.6, 0.8] {
            reach(&mut window, progress);
            // Longer than one sweep of the pulse.
            let loading = most_layers(&mut window, 90);
            assert_eq!(loading, quiet, "{position:?} at {progress}");
            assert!(
                window.instances.len() >= draws + 8,
                "{position:?} at {progress}: the bar and its lights are drawn"
            );
        }
        reach(&mut window, 1.0);
        let leaving = most_layers(&mut window, 120);
        assert!(leaving <= quiet + 1, "{position:?}: {leaving}");
        assert_eq!(
            (layers(&window), window.instances.len()),
            (quiet, draws),
            "{position:?}: once it is gone"
        );
    }
}

/// Which of `table` show another number of layers than it says, counted by `count`.
fn changed(
    table: &[(&str, usize)],
    count: impl Fn(&str, &mut Runtime<AppState>) -> usize,
) -> String {
    let mut changed = String::new();
    for &(name, most) in table {
        let mut window = window(screen(name));
        most_layers(&mut window, 30);
        let shown = count(name, &mut window);
        if shown != most {
            changed += &format!("{name}: {shown} layers, not {most}\n");
        }
    }
    changed
}

#[test]
fn no_screen_takes_more_layers_than_it_needs() {
    let changed = changed(MOST, |name, window| {
        let shown = (0..90).map(|frame| {
            drive(name, window, frame);
            most_layers(window, 1)
        });
        shown.max().unwrap()
    });
    assert!(changed.is_empty(), "{changed}");
}

#[test]
fn nothing_that_happens_once_takes_more_layers_than_it_needs() {
    let changed = changed(MOST_ONCE, |name, window| {
        let shown = (0..4).map(|round| {
            window.update(|state, _| act(name, state, round));
            most_layers(window, 60)
        });
        shown.max().unwrap()
    });
    assert!(changed.is_empty(), "{changed}");
}

/// Scratch: what each layer of the frame shown now is.
fn describe(window: &Runtime<AppState>) -> Vec<String> {
    let elements = window.elements();
    let mut open: Vec<(usize, Vec<String>, usize)> = Vec::new();
    let mut found = Vec::new();
    for (at, draw) in window.instances.iter().enumerate() {
        match draw.kind() {
            Some(Kind::Layer) => {
                if let Some(above) = open.last_mut() {
                    above.2 += 1;
                }
                open.push((at, Vec::new(), 0));
            }
            Some(Kind::LayerEnd) => {
                let (at, draws, inner) = open.pop().unwrap();
                let mark = window.instances[at];
                let near =
                    |rect: [f32; 4]| (0..4).all(|k| (rect[k] * 2.0 - mark.rect[k]).abs() <= 1.5);
                let mut of: Vec<_> = elements
                    .iter()
                    .filter(|el| near(el.rect))
                    .map(|el| format!("{} ({:.2})", el.path, el.opacity))
                    .collect();
                of.truncate(4);
                let mut kinds: Vec<(String, usize)> = Vec::new();
                for kind in &draws {
                    match kinds.iter_mut().find(|(k, _)| k == kind) {
                        Some((_, n)) => *n += 1,
                        None => kinds.push((kind.clone(), 1)),
                    }
                }
                found.push((at, format!(
                    "rect {:?} opacity {:.3} blur {} additive {} soft {:?} corners {:?} clip {:?} depth {} holds {kinds:?} and {inner} layers; {}",
                    mark.rect, mark.fill[3], mark.params[2], mark.params[0], &mark.fade[..3],
                    elaris_ui::render::unpack_clip_radii(mark.fade[3]), mark.clip, open.len(), of.join(" | "),
                )));
            }
            kind => {
                if let Some(top) = open.last_mut() {
                    top.1.push(format!("{kind:?}"));
                }
            }
        }
    }
    found.sort();
    found.into_iter().map(|(_, line)| line).collect()
}

/// Scratch: the layers of the frame of each screen that shows the most.
#[test]
fn zz_layer_details() {
    for &(name, _) in MOST.iter().chain(MOST_ONCE) {
        let once = MOST_ONCE.iter().any(|(other, _)| *other == name);
        let mut window = window(screen(name));
        most_layers(&mut window, 30);
        let mut most: Vec<String> = Vec::new();
        let mut counts = Vec::new();
        for step in 0..if once { 4 * 60 } else { 90 } {
            if once && step % 60 == 0 {
                window.update(|state, _| act(name, state, step / 60));
            } else if !once {
                drive(name, &mut window, step);
            }
            window.frame(1.0 / 60.0);
            counts.push(layers(&window));
            if layers(&window) > most.len() {
                most = describe(&window);
            }
        }
        println!("LAYER {name}: {} at most; {counts:?}", most.len());
        for line in most {
            println!("LAYER {name}   {line}");
        }
    }
}

/// Scratch: how many of the layers each frame draws hold just what they held in the frame before.
#[test]
fn zz_layers_drawn_again() {
    use std::hash::{Hash, Hasher};
    for &(name, _) in MOST.iter().chain(MOST_ONCE) {
        let once = MOST_ONCE.iter().any(|(other, _)| *other == name);
        let mut window = window(screen(name));
        most_layers(&mut window, 30);
        let (mut before, mut drawn, mut again, mut frames) = (Vec::new(), 0, 0, 0);
        for step in 0..if once { 4 * 60 } else { 90 } {
            if once && step % 60 == 0 {
                window.update(|state, _| act(name, state, step / 60));
            } else if !once {
                drive(name, &mut window, step);
            }
            let moving = window.frame(1.0 / 60.0);
            if once && !moving {
                continue;
            }
            frames += 1;
            let mut open = Vec::new();
            let mut held = Vec::new();
            for draw in &window.instances {
                match draw.kind() {
                    Some(Kind::Layer) => open.push(std::hash::DefaultHasher::new()),
                    Some(Kind::LayerEnd) => held.push(open.pop().unwrap().finish()),
                    _ => {
                        for layer in &mut open {
                            format!("{draw:?}").hash(layer);
                        }
                    }
                }
            }
            drawn += held.len();
            again += held.iter().filter(|layer| before.contains(*layer)).count();
            before = held;
        }
        println!(
            "LAYER {name}: {drawn} drawn in {frames} frames, {again} of them hold what they held a frame before"
        );
    }
}
