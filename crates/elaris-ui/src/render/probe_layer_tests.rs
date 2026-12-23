//! Scratch probe: random nested clips drawn with every layer, and with the ones a paint keeps.
use super::*;
use super::tests::pixels;
use crate::{Color, Cx, El, Env, Runtime, TextEdit, TextStyle, el, text, text_input};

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

type State = (u64, bool, TextEdit);
thread_local! { static WHOLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

fn colour(rng: &mut Rng) -> Color {
    let (r, g, b) = (rng.pick(&[0.0, 0.2, 0.7, 1.0]), rng.pick(&[0.0, 0.3, 0.8, 1.0]), rng.pick(&[0.0, 0.4, 0.9]));
    Color { r, g, b, a: 1.0 }
}

fn clipped(rng: &mut Rng, e: El) -> El {
    match rng.below(12) {
        0 => e.clip_soft(0.0),
        1 => e.clip_rounded(0.0),
        2 | 3 => e.clip_rounded(rng.pick(&[3.0, 6.0, 8.0, 12.0, 16.0, 24.0, 60.0])),
        4 | 5 => e.clip_rounded(rng.pick(&[4.0, 8.0, 12.0, 16.0])).continuous_corners(),
        6 => e.clip_corners([10.0, 4.0, 10.0, 4.0]),
        7 => e.clip_corners([12.0, 12.0, 0.0, 0.0]),
        8 => e.clip_corners([16.0, 0.0, 16.0, 0.0]).continuous_corners(),
        _ => e,
    }
}

fn node(rng: &mut Rng, edit: &TextEdit, words: bool, depth: u64) -> El {
    let (x, y) = (rng.pick(&[-6.0, 0.0, 0.0, 1.0, 2.0, 4.0, 5.0, 6.0, 10.0, 16.5]), rng.pick(&[-6.0, 0.0, 0.0, 1.0, 2.0, 4.0, 5.0, 6.0, 12.0, 20.5]));
    let (x, y) = if WHOLE.with(std::cell::Cell::get) { (x.floor(), y.floor()) } else { (x, y) };
    if words && rng.one_in(3) {
        let style = TextStyle::new(rng.pick(&[11.0, 14.0, 20.0]), 700.0);
        let (w, h) = (rng.pick(&[6.0, 40.0, 80.0, 120.3]), rng.pick(&[14.0, 20.0, 30.0]));
        let t = if rng.one_in(3) {
            text_input(edit, style).single_line()
        } else {
            let t = text("MMjgMMÅMMMMMMMMMM").font(style).color(Color::WHITE);
            if rng.one_in(2) { t.truncate() } else { t.truncate_fade() }
        };
        return t.size(w, h).absolute(x, y);
    }
    let (w, h) = (rng.pick(&[20.0, 40.0, 64.0, 90.0, 120.0, 150.0, 164.0]), rng.pick(&[16.0, 24.0, 40.0, 60.0, 90.0, 114.0]));
    let mut e = el().size(w, h).absolute(x, y);
    if rng.one_in(2) { let c = colour(rng); e = e.fill(c); }
    if depth == 0 { let c = colour(rng); return e.fill(c); }
    if rng.one_in(6) { e = e.shadow(2.0, 6.0, Color::BLACK.alpha(0.5)); }
    if rng.one_in(8) { let c = colour(rng); e = e.outline(2.0, 1.0, c); }
    if rng.one_in(5) { let c = colour(rng); e = e.radius(8.0).border(1.0, c); }
    e = clipped(rng, e);
    for _ in 0..1 + rng.below(3) { e = e.child(node(rng, edit, words, depth - 1)); }
    e
}

fn view(s: &State, _: &mut Cx<State>) -> El {
    let mut rng = Rng::new(s.0);
    let rng = &mut rng;
    let mut page = clipped(rng, el().size(164.0, 114.0).absolute(8.0, 8.0));
    for _ in 0..2 + rng.below(3) { page = page.child(node(rng, &s.2, s.1, 3)); }
    el().child(page)
}

#[test]
fn probe_random_nested_clips_draw_like_every_layer() {
    let gpu = Gpu::test_headless().expect("a GPU");
    let seeds = std::env::var("PROBE_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(400u64);
    for words in [false, true] {
        let mut worst: Vec<(u8, String)> = Vec::new();
        let (mut kept, mut every, mut most_of) = (0, 0, [0usize; 256]);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let size = ((180.0 * scale) as u32, (130.0 * scale) as u32);
            let target = Offscreen::new(&gpu.device, size.0, size.1);
            let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
            for seed in 1..=seeds {
                let mut counts = [0usize; 2];
                let frames = [false, true].map(|all| {
                    crate::render::PROBE_ALL_LAYERS.with(|c| c.set(all));
                    let mut rt = Runtime::new((seed, words, TextEdit::new("MMMMMMMMjgMMM")), view, (180.0, 130.0), Env::new(true, scale));
                    rt.frame(0.0);
                    counts[usize::from(all)] = rt.instances.iter().filter(|i| i.params[1] == KIND_LAYER).count();
                    renderer.prepare(&gpu.device, &gpu.queue, &mut rt.text.atlas, &rt.instances, size);
                    pixels(&gpu, &renderer, &target)
                });
                crate::render::PROBE_ALL_LAYERS.with(|c| c.set(false));
                let (mut most, mut at, mut over) = (0u8, 0usize, 0usize);
                for (k, (a, b)) in frames[0].iter().zip(&frames[1]).enumerate() {
                    let d = a.abs_diff(*b);
                    if d > most { (most, at) = (d, k); }
                    over += usize::from(d > 2);
                }
                most_of[most as usize] += 1;
                kept += counts[0];
                every += counts[1];
                if most > 2 {
                    let p = at / 4;
                    worst.push((most, format!("seed {seed} scale {scale}: off by {most} at ({}, {}) byte {}, {over} bytes off by over 2, layers {} of {}", p % size.0 as usize, p / size.0 as usize, at % 4, counts[0], counts[1])));
                }
            }
        }
        worst.sort_by(|a, b| b.0.cmp(&a.0));
        let spread: Vec<_> = most_of.iter().enumerate().filter(|(_, n)| **n > 0).map(|(d, n)| format!("{d}:{n}")).collect();
        println!("PROBE nested clips, words {words}: {kept} layers kept of {every}; frames by their largest difference {}", spread.join(" "));
        for (_, w) in worst.iter().take(25) { println!("PROBE   {w}"); }
    }
}

fn shot(gpu: &Gpu, (renderer, target): (&mut Renderer, &Offscreen), seed: u64, scale: f32, all: bool) -> Vec<u8> {
    let size = ((180.0 * scale) as u32, (130.0 * scale) as u32);
    crate::render::PROBE_ALL_LAYERS.with(|c| c.set(all));
    let mut rt = Runtime::new((seed, false, TextEdit::new("")), view, (180.0, 130.0), Env::new(true, scale));
    rt.frame(0.0);
    crate::render::PROBE_ALL_LAYERS.with(|c| c.set(false));
    renderer.prepare(&gpu.device, &gpu.queue, &mut rt.text.atlas, &rt.instances, size);
    pixels(gpu, renderer, target)
}

/// Whether a paint that leaves layers out is nearer the exact shapes than one with every layer.
#[test]
fn probe_masks_against_a_finer_render() {
    let gpu = Gpu::test_headless().expect("a GPU");
    WHOLE.with(|w| w.set(true));
    for scale in [1.0f32, 2.0] {
        let w = (180.0 * scale) as usize;
        let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
        let targets = [1.0, 4.0].map(|by| Offscreen::new(&gpu.device, (180.0 * scale * by) as u32, (130.0 * scale * by) as u32));
        let (mut nearer, mut further, mut same) = ([0usize; 3], [0usize; 3], 0usize);
        let (mut sum_kept, mut sum_every, mut worst) = (0u64, 0u64, Vec::new());
        for seed in 1..=240u64 {
            let kept = shot(&gpu, (&mut renderer, &targets[0]), seed, scale, false);
            let every = shot(&gpu, (&mut renderer, &targets[0]), seed, scale, true);
            if kept == every { same += 1; continue; }
            let fine = shot(&gpu, (&mut renderer, &targets[1]), seed, scale * 4.0, true);
            let mut most = (0i32, String::new());
            for p in 0..kept.len() / 4 {
                let at = p * 4;
                let apart = (0..4).map(|c| i32::from(kept[at + c].abs_diff(every[at + c]))).max().unwrap();
                if apart <= 4 { continue; }
                let (x, y) = (p % w, p / w);
                let exact: [f32; 4] = std::array::from_fn(|c| {
                    let mut t = 0u32;
                    for dy in 0..4 { for dx in 0..4 { t += u32::from(fine[((y * 4 + dy) * w * 4 + x * 4 + dx) * 4 + c]); } }
                    t as f32 / 16.0
                });
                let off = |v: &[u8]| (0..4).map(|c| (f32::from(v[at + c]) - exact[c]).abs()).fold(0.0f32, f32::max);
                let (k, e) = (off(&kept), off(&every));
                sum_kept += k as u64;
                sum_every += e as u64;
                let band = if apart > 48 { 2 } else if apart > 16 { 1 } else { 0 };
                if k <= e { nearer[band] += 1 } else { further[band] += 1 }
                let by = (k - e) as i32;
                if by > most.0 { most = (by, format!("seed {seed} at ({x}, {y}): kept {:?}, every layer {:?}, exact {:?}", &kept[at..at + 4], &every[at..at + 4], exact.map(|v| v.round()))); }
            }
            if most.0 > 0 { worst.push(most); }
        }
        worst.sort_by(|a, b| b.0.cmp(&a.0));
        println!("PROBE masks at {scale}x: {same} of 240 the same; pixels the two draw 5-16, 17-48, over 48 levels apart: nearer the exact shapes without the layers {nearer:?}, further {further:?}; total distance {sum_kept} without, {sum_every} with every layer");
        for w in worst.iter().take(8) { println!("PROBE   further by {}: {}", w.0, w.1); }
    }
}

const DUMP: &str = "/tmp/nested-clips.bin";
const SEEDS: u64 = 400;

fn averaged(fine: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h { for x in 0..w { for c in 0..4 {
        let mut t = 0u32;
        for dy in 0..4 { for dx in 0..4 { t += u32::from(fine[((y * 4 + dy) * w * 4 + x * 4 + dx) * 4 + c]); } }
        out.push(((t + 8) / 16) as u8);
    } } }
    out
}

/// Writes what this tree draws and the exact shapes, or, with a file written, compares with both.
#[test]
fn probe_dump_or_compare() {
    use std::io::{Read, Write};
    let compare = std::env::var_os("PROBE_COMPARE").is_some();
    let gpu = Gpu::test_headless().expect("a GPU");
    WHOLE.with(|w| w.set(true));
    let mut out = (!compare).then(|| std::io::BufWriter::new(std::fs::File::create(DUMP).unwrap()));
    let mut from = compare.then(|| std::io::BufReader::new(std::fs::File::open(DUMP).unwrap()));
    for scale in [1.0f32, 2.0] {
        let (w, h) = ((180.0 * scale) as usize, (130.0 * scale) as usize);
        let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
        let targets = [1.0, 4.0].map(|by| Offscreen::new(&gpu.device, (w as f32 * by) as u32, (h as f32 * by) as u32));
        let (mut same, mut nearer, mut further) = (0usize, [0usize; 4], [0usize; 4]);
        let (mut sums, mut worst, mut spread) = ([0u64; 2], Vec::new(), std::collections::BTreeMap::new());
        for seed in 1..=SEEDS {
            let ours = shot(&gpu, (&mut renderer, &targets[0]), seed, scale, false);
            if let Some(out) = &mut out {
                let exact = averaged(&shot(&gpu, (&mut renderer, &targets[1]), seed, scale * 4.0, true), w, h);
                out.write_all(&ours).unwrap();
                out.write_all(&exact).unwrap();
                continue;
            }
            let from = from.as_mut().unwrap();
            let (mut port, mut exact) = (vec![0u8; ours.len()], vec![0u8; ours.len()]);
            from.read_exact(&mut port).unwrap();
            from.read_exact(&mut exact).unwrap();
            if port == ours { same += 1; continue; }
            let (mut most, mut largest) = ((0i32, String::new()), 0u8);
            for p in 0..ours.len() / 4 {
                let at = p * 4..p * 4 + 4;
                let off = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                let apart = off(&port[at.clone()], &ours[at.clone()]);
                largest = largest.max(apart);
                if apart <= 2 { continue; }
                let (port_off, main_off) = (off(&port[at.clone()], &exact[at.clone()]), off(&ours[at.clone()], &exact[at.clone()]));
                sums[0] += u64::from(port_off);
                sums[1] += u64::from(main_off);
                let band = match apart { 0..=8 => 0, 9..=24 => 1, 25..=64 => 2, _ => 3 };
                if port_off <= main_off { nearer[band] += 1 } else { further[band] += 1 }
                let by = i32::from(port_off) - i32::from(main_off);
                if by > most.0 { most = (by, format!("seed {seed} at ({}, {}): port {:?}, main {:?}, exact {:?}", p % w, p / w, &port[at.clone()], &ours[at.clone()], &exact[at.clone()])); }
            }
            *spread.entry(match largest { 0..=2 => "a: 0-2", 3..=8 => "b: 3-8", 9..=24 => "c: 9-24", 25..=64 => "d: 25-64", _ => "e: over 64" }).or_insert(0) += 1;
            if most.0 > 0 { worst.push(most); }
        }
        if !compare { continue; }
        worst.sort_by(|a, b| b.0.cmp(&a.0));
        println!("PROBE port against main at {scale}x: {same} of {SEEDS} the same, the rest by largest difference {spread:?}; pixels apart by 3-8, 9-24, 25-64, over 64: port nearer the exact shapes {nearer:?}, further {further:?}; total distance port {}, main {}", sums[0], sums[1]);
        for (by, l) in worst.iter().take(12) { println!("PROBE   port further by {by}: {l}"); }
    }
}

/// Fills stacked in a corner two clips share: a card in a card, a header flush with a card's top.
#[test]
fn probe_stacked_fills_in_a_shared_corner() {
    let gpu = Gpu::test_headless().expect("a GPU");
    for (what, shape) in [("a rounded clip in the same rounded clip", 0u64), ("a rounded clip in the same one, one fill", 1), ("a clipped header flush with a rounded card's top", 2), ("a rounded header flush with a rounded card's top", 3), ("a rounded card inset by 4", 4)] {
        fn view(shape: &u64, _: &mut Cx<u64>) -> El {
            let white = Color::WHITE;
            let fills = |mut e: El, n: usize, w: f32, h: f32| { for _ in 0..n { e = e.child(el().size(w, h).absolute(0.0, 0.0).fill(white)); } e };
            let outer = el().size(100.0, 80.0).absolute(8.0, 8.0).clip_rounded(16.0);
            el().child(match shape {
                0 => outer.child(fills(el().size(100.0, 80.0).clip_rounded(16.0), 3, 100.0, 80.0)),
                1 => outer.child(fills(el().size(100.0, 80.0).clip_rounded(16.0), 1, 100.0, 80.0)),
                2 => outer.child(fills(el().size(100.0, 40.0).clip_soft(0.0).child(el()), 3, 100.0, 40.0)),
                3 => outer.child(fills(el().size(100.0, 40.0).clip_corners([16.0, 16.0, 0.0, 0.0]), 3, 100.0, 40.0)),
                _ => outer.child(fills(el().size(92.0, 72.0).absolute(4.0, 4.0).clip_rounded(12.0), 3, 92.0, 72.0)),
            })
        }
        let mut line = Vec::new();
        for scale in [1.0f32, 2.0] {
            let size = ((120.0 * scale) as u32, (100.0 * scale) as u32);
            let target = Offscreen::new(&gpu.device, size.0, size.1);
            let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
            let mut rt = Runtime::new(shape, view, (120.0, 100.0), Env::new(true, scale));
            rt.frame(0.0);
            let layers = rt.instances.iter().filter(|i| i.params[1] == KIND_LAYER).count();
            renderer.prepare(&gpu.device, &gpu.queue, &mut rt.text.atlas, &rt.instances, size);
            let shot = pixels(&gpu, &renderer, &target);
            // Along the diagonal of the shared corner, and the pixel (11, 0) of it.
            let alpha = |x: usize, y: usize| shot[(y * size.0 as usize + x) * 4 + 3];
            let from = (8.0 * scale) as usize;
            line.push(format!("{scale}x: {layers} layers, alpha down the diagonal {:?}, along the top {:?}", (2..8).map(|d| alpha(from + d, from + d)).collect::<Vec<_>>(), (6..16).map(|d| alpha(from + d, from)).collect::<Vec<_>>()));
        }
        println!("PROBE corner, {what}: {}", line.join("; "));
    }
}
