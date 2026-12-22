//! Scratch probe: random trees scrolled from copies and from full paints.

use super::PROBE_SHIFTED;
use crate::{Color, Cx, El, Env, GesturePhase, Runtime, ScrollSpec, TextStyle, WheelEvent, col, el, row, text};

const SIZE: (f32, f32) = (360.0, 420.0);

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        for _ in 0..8 { rng.step(); }
        rng
    }
    fn step(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 { (self.step() >> 20) % n }
    fn one_in(&mut self, n: u64) -> bool { self.below(n) == 0 }
    fn pick(&mut self, of: &[f32]) -> f32 { of[self.below(of.len() as u64) as usize] }
}

#[derive(Clone, Copy)]
struct Tree {
    seed: u64,
}

fn grey(v: f32) -> Color {
    Color { r: v, g: v, b: v, a: 1.0 }
}

fn label(rng: &mut Rng) -> El {
    let words = ["K", "a row", "a longer row that runs on", "Settings and more of them"];
    let t = text(words[rng.below(4) as usize].to_string())
        .font(TextStyle::new(rng.pick(&[10.0, 12.0, 13.5, 16.0]), 400.0))
        .color(Color::WHITE);
    match rng.below(5) {
        0 => t.truncate().w(rng.pick(&[6.0, 40.0, 70.3])),
        1 => t.truncate_fade().w(rng.pick(&[6.0, 40.0, 70.3])),
        _ => t,
    }
}

fn clipped(rng: &mut Rng, e: El) -> El {
    match rng.below(14) {
        0 | 1 => e.clip_soft(0.0),
        2 => e.clip_rounded(0.0),
        3 | 4 => e.clip_rounded(rng.pick(&[4.0, 8.0, 12.0, 16.0, 30.0])),
        5 => e.clip_rounded(rng.pick(&[8.0, 12.0])).continuous_corners(),
        6 => e.clip_corners([10.0, 4.0, 10.0, 4.0]),
        7 => e.clip_corners([12.0, 12.0, 0.0, 0.0]),
        8 => e.radius(9.0).clip_rounded(9.0).border(1.0, grey(0.5)),
        _ => e,
    }
}

fn node(rng: &mut Rng, depth: u64) -> El {
    if depth == 0 || rng.one_in(4) {
        return match rng.below(3) {
            0 => el().size(rng.pick(&[8.0, 16.0, 24.5]), rng.pick(&[8.0, 16.0, 19.3])).fill(grey(0.6)),
            _ => label(rng),
        };
    }
    let mut e = if rng.one_in(3) { row().gap(4.0) } else { col().gap(rng.pick(&[0.0, 3.0, 5.5])) };
    e = match rng.below(5) {
        0 | 1 => e.w_full(),
        2 => e.w(rng.pick(&[60.0, 133.3, 180.0, 250.5])),
        3 => e.w_full().h(rng.pick(&[20.0, 33.3, 48.0, 90.0])),
        _ => e,
    };
    if rng.one_in(2) {
        let (x, y) = (rng.pick(&[0.0, 4.0, 7.3]), rng.pick(&[0.0, 3.0, 6.7]));
        e = e.px(x).py(y);
    }
    if rng.one_in(2) { e = e.fill(grey(0.3)); }
    if rng.one_in(6) { e = e.shadow(2.0, 8.0, Color::BLACK.alpha(0.4)); }
    if rng.one_in(8) { e = e.outline(1.0, 1.0, grey(0.9)); }
    if rng.one_in(5) { e = e.hover_group(); }
    if rng.one_in(6) { e = e.hover_group().group_opacity(0.0, 1.0); }
    if rng.one_in(7) { e = e.on_press(|_: &mut Tree| {}); }
    if rng.one_in(9) { e = e.help("a hint"); }
    if rng.one_in(9) { e = e.on_drop_files(|_: &mut Tree, _, _| {}); }
    if rng.one_in(14) { e = e.hit(); }
    e = clipped(rng, e);
    for _ in 0..1 + rng.below(4) {
        let child = node(rng, depth - 1);
        let (x, y) = (rng.pick(&[-5.0, 0.0, 10.0, 41.3]), rng.pick(&[-6.0, 0.0, 12.0, 39.5]));
        e = e.child(if rng.one_in(7) { child.absolute(x, y) } else { child });
    }
    e
}

fn page(tree: &Tree, _: &mut Cx<Tree>) -> El {
    let mut rng = Rng::new(tree.seed);
    let rng = &mut rng;
    let (gap, px, py) = (rng.pick(&[0.0, 6.0, 9.5]), rng.pick(&[0.0, 6.0, 12.0]), rng.pick(&[0.0, 8.0]));
    let mut content = col().w_full().px(px).py(py).gap(gap);
    for _ in 0..10 + rng.below(12) {
        let child = if rng.one_in(4) {
            // A section of rows, which may cut them.
            let mut section = clipped(rng, col().w_full());
            for _ in 0..2 + rng.below(6) { section = section.child(node(rng, 2)); }
            section
        } else {
            node(rng, 3)
        };
        content = content.child(child);
    }
    content = content.child(el().size(10.0, 700.0).fill(grey(0.1)));
    let header = rng.one_in(3);
    let height = if header { SIZE.1 - 40.0 } else { SIZE.1 };
    let mut scroll = col().key("scroll").size(SIZE.0, height).scroll(ScrollSpec { stick_bottom: false });
    if rng.one_in(4) { scroll = scroll.clip_rounded(10.0); }
    if rng.one_in(6) { scroll = scroll.scroll_edge_fade(16.0); }
    if rng.one_in(4) { scroll = scroll.hover_group(); }
    let scroll = scroll.child(content);
    let mut outer = col().size(SIZE.0, SIZE.1);
    outer = match rng.below(5) {
        0 => outer.clip_rounded(14.0),
        1 => outer.clip_rounded(14.0).continuous_corners(),
        2 => outer.clip_corners([0.0, 0.0, 16.0, 16.0]),
        3 => outer.clip_rounded(0.0),
        _ => outer,
    };
    if rng.one_in(4) { outer = outer.hover_group(); }
    if header { outer = outer.child(el().size(SIZE.0, 40.0).fill(grey(0.15))); }
    outer.child(scroll)
}

fn pair(tree: Tree, scale: f32) -> [Runtime<Tree>; 2] {
    let mut both = [(); 2].map(|_| {
        let mut rt = Runtime::new(tree, page, SIZE, Env::new(true, scale));
        rt.set_trackpad_momentum(true);
        for _ in 0..4 { rt.frame(1.0 / 60.0); }
        rt
    });
    both[0].paint.keep.force_copy = true;
    both
}

fn scroll_to(rt: &mut Runtime<Tree>, y: f32) {
    rt.update_if(|_, tx| {
        tx.scroll_to_instant("scroll", 0.0, y);
        false
    });
}

#[test]
fn probe_random_trees_scroll_alike() {
    let seeds = std::env::var("PROBE_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(120u64);
    let (mut shifted, mut frames, mut failures) = (0usize, 0usize, Vec::new());
    for seed in 1..=seeds {
        for scale in [1.0, 1.25, 4.0 / 3.0, 1.5, 1.75, 2.0] {
            let mut rts = pair(Tree { seed }, scale);
            let mut rng = Rng::new(seed ^ 0xABCD);
            let mut swiping = 0u64;
            for step in 0..70 {
                let kind = rng.below(18);
                let by = rng.below(1200) as f32 / 8.0 - 75.0;
                let (x, y) = (rng.below(SIZE.0 as u64) as f32, rng.below(SIZE.1 as u64) as f32);
                let jump = rng.below(1200) as f32 + rng.below(8) as f32 * 0.125;
                let near = rng.below(48) as f32 * 0.25;
                let before = swiping;
                swiping = match (swiping, kind) { (0, 7 | 8) => 1, (0, _) => 0, (5, _) => 0, (n, _) => n + 1 };
                for rt in &mut rts {
                    if before > 0 || swiping > 0 {
                        // A two-finger swipe, one step a frame.
                        let phase = if before == 0 { GesturePhase::Began } else if swiping == 0 { GesturePhase::Ended } else { GesturePhase::Moved };
                        let dy = if swiping == 0 { 0.0 } else { by / 5.0 };
                        rt.wheel_event(WheelEvent::new(0.0, dy).at(150.0, 200.0).phase(phase).precise(true));
                        continue;
                    }
                    match kind {
                        0 => rt.pointer_move(x, y),
                        1 => rt.pointer_leave(),
                        2..=4 => rt.wheel(150.0, 200.0, by),
                        5 => scroll_to(rt, jump),
                        6 => scroll_to(rt, near),
                        9..=15 => rt.wheel_xy(150.0, 200.0, 0.0, by / 4.0),
                        _ => {}
                    }
                }
                let [copy, fresh] = &mut rts;
                PROBE_SHIFTED.with(|c| c.set(0));
                copy.frame(1.0 / 60.0);
                shifted += PROBE_SHIFTED.with(std::cell::Cell::get);
                frames += 1;
                fresh.paint.keep.off_once = true;
                fresh.frame(1.0 / 60.0);
                if let Some(found) = fresh.core().differs_from(&copy.core().painted()) {
                    failures.push(format!("seed {seed} scale {scale} step {step} kind {kind}: {found}"));
                    break;
                }
            }
        }
    }
    println!("PROBE random trees: {frames} frames, {shifted} nodes shifted, {} of {} walks differ", failures.len(), seeds * 6);
    for f in failures.iter().take(40) {
        println!("PROBE   {}", f.chars().take(900).collect::<String>());
    }
    assert!(failures.is_empty(), "{} walks differ", failures.len());
}
