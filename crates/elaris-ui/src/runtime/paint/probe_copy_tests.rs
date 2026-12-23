//! Scratch probe: random trees scrolled from copies and from full paints.

use super::{PROBE_ROOTS, PROBE_SHIFTED};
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
    if std::env::var_os("PROBE_MIN").is_some() { e = e.min_w(8.0).min_h(8.0); }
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

fn act(rt: &mut Runtime<Tree>, a: &Act) {
    if let Some(phase) = a.swipe {
        rt.wheel_event(WheelEvent::new(0.0, a.dy).at(150.0, 200.0).phase(phase).precise(true));
        return;
    }
    match a.kind {
        0 => rt.pointer_move(a.x, a.y),
        1 => rt.pointer_leave(),
        2..=4 => rt.wheel(150.0, 200.0, a.by),
        5 => scroll_to(rt, a.jump),
        6 => scroll_to(rt, a.near),
        9..=15 => rt.wheel_xy(150.0, 200.0, 0.0, a.by / 4.0),
        _ => {}
    }
}

struct Act { kind: u64, by: f32, x: f32, y: f32, jump: f32, near: f32, swipe: Option<GesturePhase>, dy: f32 }

fn from_copy(found: &str) -> String {
    // "… node N (path)": the copy that holds it.
    let node = found.split("node ").nth(1).and_then(|r| r.split(' ').next()).and_then(|n| n.parse::<usize>().ok());
    let drawn = found.split("instance #").nth(1).and_then(|r| r.split(':').next()).and_then(|n| n.parse::<usize>().ok());
    PROBE_ROOTS.with(|r| r.borrow().iter().find(|c| node.is_some_and(|n| (c.0..c.1).contains(&n)) || drawn.is_some_and(|n| (c.5[0]..c.5[1]).contains(&n))).map_or("painted or unknown".to_string(), |c| format!("{} of nodes {}..{} under clip {:?} by {:?}", c.2, c.0, c.1, c.3, c.4)))
}

/// Walks each tree from copies, from full paints, and as a debug build does; says what differs.
#[test]
fn probe_kinds_of_difference() {
    let number = |k: &str, or: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let (seeds, part) = (number("PROBE_SEEDS", 100), number("PROBE_PART", 0));
    let scales: &[f32] = match part { 1 => &[1.0, 1.75], 2 => &[1.25, 4.0 / 3.0], 3 => &[1.5, 2.0], _ => &[1.0, 1.25, 4.0 / 3.0, 1.5, 1.75, 2.0] };
    let (mut shifted, mut frames, mut walks) = (0usize, 0usize, 0usize);
    let (mut shown, mut state, mut warned) = (Vec::new(), Vec::new(), Vec::new());
    let mut lost = [0usize; 2];
    for seed in 1..=seeds {
        for &scale in scales {
            walks += 1;
            let mut rts = pair(Tree { seed }, scale);
            let [mut debug, _] = pair(Tree { seed }, scale);
            debug.paint.keep.force_copy = false;
            debug.paint.keep.allow_check_mismatch = true;
            let mut rng = Rng::new(seed ^ 0xABCD);
            let mut swiping = 0u64;
            let (mut told, mut frames_off) = (false, 0usize);
            for step in 0..70 {
                let kind = rng.below(18);
                let by = rng.below(1200) as f32 / 8.0 - 75.0;
                let (x, y) = (rng.below(SIZE.0 as u64) as f32, rng.below(SIZE.1 as u64) as f32);
                let jump = rng.below(1200) as f32 + rng.below(8) as f32 * 0.125;
                let near = rng.below(48) as f32 * 0.25;
                let before = swiping;
                swiping = match (swiping, kind) { (0, 7 | 8) => 1, (0, _) => 0, (5, _) => 0, (n, _) => n + 1 };
                let swipe = (before > 0 || swiping > 0).then(|| if before == 0 { GesturePhase::Began } else if swiping == 0 { GesturePhase::Ended } else { GesturePhase::Moved });
                let a = Act { kind, by, x, y, jump, near, swipe, dy: if swiping == 0 { 0.0 } else { by / 5.0 } };
                for rt in rts.iter_mut().chain([&mut debug]) { act(rt, &a); }
                let [copy, fresh] = &mut rts;
                PROBE_SHIFTED.with(|c| c.set(0));
                PROBE_ROOTS.with(|r| r.borrow_mut().clear());
                copy.frame(1.0 / 60.0);
                let count = PROBE_SHIFTED.with(std::cell::Cell::get);
                shifted += count;
                frames += 1;
                let roots = PROBE_ROOTS.with(|r| r.borrow().clone());
                fresh.paint.keep.off_once = true;
                fresh.frame(1.0 / 60.0);
                let had = debug.paint.keep.verify_mismatches;
                debug.frame(1.0 / 60.0);
                let new = debug.paint.keep.verify_mismatches - had;
                if new > 0 {
                    frames_off += 1;
                    if frames_off == 1 { warned.push(format!("seed {seed} scale {scale} step {step} kind {kind}: {new} warnings")); }
                }
                PROBE_ROOTS.with(|r| *r.borrow_mut() = roots);
                if let Some(found) = fresh.core().differs_from(&copy.core().painted()) {
                    let inside = ["handed down", "drawn", "seen", "sticky"].iter().any(|k| found.starts_with(k));
                    let line = format!("seed {seed} scale {scale} step {step} kind {kind}: {found} [{}]", from_copy(&found));
                    if !inside {
                        shown.push(line);
                        break;
                    }
                    if !told { state.push(line); }
                    told = true;
                }
            }
            lost[0] += frames_off;
            lost[1] += usize::from(frames_off > 0);
        }
    }
    println!("PROBE kinds: {walks} walks, {frames} frames, {shifted} nodes shifted; drawn or hit differently in {} walks, only state in {}; the debug check warned in {} walks, {} frames", shown.len(), state.len(), lost[1], lost[0]);
    let mut kinds = std::collections::BTreeMap::new();
    for l in &shown { *kinds.entry(l.split(": ").nth(1).unwrap_or("?").split(' ').map(|w| w.trim_matches(|c: char| !c.is_alphabetic())).filter(|w| !w.is_empty() && w.chars().all(char::is_alphabetic)).take(3).collect::<Vec<_>>().join(" ")).or_insert(0) += 1; }
    println!("PROBE kinds of drawn differences: {kinds:?}");
    for (what, list, most) in [("drawn", &shown, 14), ("state", &state, 8), ("warned", &warned, 4)] {
        for l in list.iter().take(most) { println!("PROBE {what}: {}", l.chars().take(1500).collect::<String>()); }
    }
}

fn rounded_list(rows: &(f32, f32), _: &mut Cx<(f32, f32)>) -> El {
    let mut list = col().w_full();
    for _ in 0..30 {
        list = list.child(row().items_start().w_full().h(24.0).clip_soft(0.0).child(el().size(20.0, 8.0).fill(grey(0.6)).child(el().size(4.0, 4.0).fill(grey(0.9)))));
    }
    el().child(col().key("scroll").size(200.0, 200.0).scroll(ScrollSpec { stick_bottom: false }).clip_rounded(rows.0).child(list))
}

/// A rounded list of rows that clip what they hold, as a table's cells do, scrolled two points a frame.
#[test]
fn probe_rounded_list_of_clipped_rows() {
    for (radius, scale) in [(0.0, 1.0), (8.0, 1.0), (14.0, 1.0), (8.0, 1.25), (8.0, 2.0)] {
        let mut rts = [(); 3].map(|_| Runtime::new((radius, 0.0), rounded_list, (200.0, 200.0), Env::new(true, scale)));
        for rt in &mut rts { rt.frame(0.0); rt.frame(1.0 / 60.0); }
        rts[0].paint.keep.force_copy = true;
        rts[2].paint.keep.allow_check_mismatch = true;
        let (mut drawn, mut state, mut copied) = (Vec::new(), Vec::new(), 0);
        for step in 1..=60 {
            for rt in &mut rts {
                rt.update_if(|_, tx| { tx.scroll_to_instant("scroll", 0.0, step as f32 * 2.0); false });
            }
            PROBE_SHIFTED.with(|c| c.set(0));
            PROBE_ROOTS.with(|r| r.borrow_mut().clear());
            rts[0].frame(1.0 / 60.0);
            copied += PROBE_SHIFTED.with(std::cell::Cell::get);
            let roots = PROBE_ROOTS.with(|r| r.borrow().clone());
            rts[1].paint.keep.off_once = true;
            rts[1].frame(1.0 / 60.0);
            rts[2].frame(1.0 / 60.0);
            PROBE_ROOTS.with(|r| *r.borrow_mut() = roots);
            if let Some(found) = rts[1].core().differs_from(&rts[0].core().painted()) {
                let line = format!("step {step}: {found} [{}]", from_copy(&found));
                if found.starts_with("handed down") { state.push(line) } else { drawn.push(line) }
            }
        }
        println!("PROBE rounded list radius {radius} at {scale}x: {copied} nodes shifted in 60 frames; {} frames drawn differently, {} with other state, {} warnings of the debug check", drawn.len(), state.len(), rts[2].paint.keep.verify_mismatches);
        for l in drawn.iter().take(2).chain(state.iter().take(2)) { println!("PROBE   {}", l.chars().take(900).collect::<String>()); }
    }
}

fn walk_to_difference(seed: u64, scale: f32) -> Option<([Runtime<Tree>; 2], String)> {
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
        let swipe = (before > 0 || swiping > 0).then(|| if before == 0 { GesturePhase::Began } else if swiping == 0 { GesturePhase::Ended } else { GesturePhase::Moved });
        let a = Act { kind, by, x, y, jump, near, swipe, dy: if swiping == 0 { 0.0 } else { by / 5.0 } };
        for rt in rts.iter_mut() { act(rt, &a); }
        PROBE_ROOTS.with(|r| r.borrow_mut().clear());
        rts[0].frame(1.0 / 60.0);
        let roots = PROBE_ROOTS.with(|r| r.borrow().clone());
        rts[1].paint.keep.off_once = true;
        rts[1].frame(1.0 / 60.0);
        PROBE_ROOTS.with(|r| *r.borrow_mut() = roots);
        if let Some(found) = rts[1].core().differs_from(&rts[0].core().painted()) {
            if ["handed down", "drawn", "seen", "sticky"].iter().any(|k| found.starts_with(k)) { continue; }
            return Some((rts, format!("step {step} kind {kind}: {}", found.chars().take(120).collect::<String>())));
        }
    }
    None
}

fn explain(gpu: &crate::render::Gpu, rts: &mut [Runtime<Tree>; 2], scale: f32) {
    let roots = PROBE_ROOTS.with(|r| r.borrow().clone());
    let lists = [rts[0].core().instances.clone(), rts[1].core().instances.clone()];
    let [a, b] = &lists;
    let same = |p: &crate::render::Instance, q: &crate::render::Instance| bytemuck::bytes_of(p) == bytemuck::bytes_of(q);
    let at = a.iter().zip(b).position(|(p, q)| !same(p, q)).unwrap_or(a.len().min(b.len()));
    let tail = a.iter().rev().zip(b.iter().rev()).position(|(p, q)| !same(p, q)).unwrap_or(0).min(a.len() - at).min(b.len() - at);
    println!("PROBE   the lists part from #{at}, the copy's to #{} and the paint's to #{}", a.len() - tail, b.len() - tail);
    for (who, l) in [("copy ", a), ("paint", b)] {
        for (k, q) in l.iter().enumerate().take((l.len() - tail + 1).min(at + 12)).skip(at.saturating_sub(1)) {
            println!("PROBE     {who} #{k}: {:?} rect {:?} clip {:?} fade {:?} params {:?} fill {:?}", q.kind(), q.rect, q.clip, q.fade, q.params, q.fill);
        }
    }
    for (who, rt) in ["copy ", "paint"].into_iter().zip(rts.iter()) {
        let core = rt.core();
        let recs = &core.paint.keep.recs;
        let n = core.tree.nodes.len().min(recs.len());
        let mut chain = Vec::new();
        let mut node = (0..n).rev().find(|&i| recs[i].inst[0] as usize <= at && at < recs[i].inst[1] as usize);
        while let Some(i) = node { chain.push(i); node = core.tree.nodes[i].parent; }
        for &i in chain.iter().rev() {
            let node = &core.tree.nodes[i];
            let inh = core.paint.inh_scratch[i];
            let cold = core.paint.inh_cold_of(&inh);
            let how = roots.iter().find(|c| (c.0..c.1).contains(&i)).map_or("painted".to_string(), |c| format!("{} of {}..{} by {:?}", c.2, c.0, c.1, c.4));
            let text = node.text.as_ref().map(|t| (t.truncate, t.truncate_fade));
            println!("PROBE     {who} node {i} ({}) inst {:?} at px {:?} seen {} text {text:?} clip {:?} radius {:?} corners {:?}; hands down clip {:?} rounded {:?} [{how}]", node.path, recs[i].inst, core.paint.drawn[i].map(|v| v * scale), core.paint.seen[i], node.vis.clip, node.vis.clip_radius, node.vis.clip_corners, inh.paint_clip, cold.rounded);
        }
    }
    let size = ((SIZE.0 * scale) as u32, (SIZE.1 * scale) as u32);
    let mut shots = Vec::new();
    for (rt, list) in rts.iter_mut().zip(&lists) { shots.push(crate::render::probe_draw(gpu, &mut rt.core_mut().text.atlas, list, size)); }
    let (mut most, mut where_, mut count) = (0u8, 0usize, 0usize);
    for p in 0..shots[0].len() / 4 {
        let d = (0..4).map(|c| shots[0][p * 4 + c].abs_diff(shots[1][p * 4 + c])).max().unwrap();
        count += usize::from(d > 0);
        if d > most { (most, where_) = (d, p); }
    }
    let w = size.0 as usize;
    println!("PROBE   pixels: {count} differ, by up to {most} of 255 at ({}, {}): copy {:?}, paint {:?}", where_ % w, where_ / w, &shots[0][where_ * 4..where_ * 4 + 4], &shots[1][where_ * 4..where_ * 4 + 4]);
}

/// The walks whose copies drew two instances fewer than a paint.
#[test]
fn probe_missing_layers() {
    let gpu = crate::render::Gpu::test_headless().expect("a GPU");
    let third = 4.0 / 3.0;
    for (seed, scale) in [(9u64, 1.0f32), (64, 1.0), (82, 1.0), (60, 1.75), (74, 1.75), (60, third), (82, third), (60, 1.5), (74, 1.5), (60, 2.0), (74, 2.0), (82, 2.0)] {
        match walk_to_difference(seed, scale) {
            None => println!("PROBE seed {seed} at {scale}x: no walk that draws differently"),
            Some((mut rts, found)) => {
                println!("PROBE seed {seed} at {scale}x, {found}");
                explain(&gpu, &mut rts, scale);
            }
        }
    }
}

fn outlined_lines(_: &(f32, f32), _: &mut Cx<(f32, f32)>) -> El {
    let mut list = col().w_full();
    for _ in 0..30 {
        list = list.child(col().w_full().child(el().size(20.0, 23.3).fill(grey(0.6))).child(el().w_full().h(0.0).outline(1.0, 1.0, grey(0.9))));
    }
    el().child(col().key("scroll").size(200.0, 200.0).scroll(ScrollSpec { stick_bottom: false }).child(list))
}

/// Rows parted by outlined boxes with no height, which are never put on whole pixels.
#[test]
fn probe_outlined_lines() {
    for scale in [1.0, 1.25, 2.0] {
        let mut rts = [(); 3].map(|_| Runtime::new((0.0, 0.0), outlined_lines, (200.0, 200.0), Env::new(true, scale)));
        for rt in &mut rts { rt.frame(0.0); rt.frame(1.0 / 60.0); }
        rts[0].paint.keep.force_copy = true;
        rts[2].paint.keep.allow_check_mismatch = true;
        let (mut drawn, mut copied, mut first) = (0, 0, None);
        for step in 1..=40 {
            for rt in &mut rts {
                rt.update_if(|_, tx| { tx.scroll_to_instant("scroll", 0.0, step as f32 * 2.375); false });
            }
            PROBE_SHIFTED.with(|c| c.set(0));
            rts[0].frame(1.0 / 60.0);
            copied += PROBE_SHIFTED.with(std::cell::Cell::get);
            rts[1].paint.keep.off_once = true;
            rts[1].frame(1.0 / 60.0);
            rts[2].frame(1.0 / 60.0);
            if let Some(found) = rts[1].core().differs_from(&rts[0].core().painted()) {
                drawn += 1;
                first.get_or_insert_with(|| format!("step {step}: {}", found.chars().take(420).collect::<String>()));
            }
        }
        println!("PROBE outlined lines at {scale}x: {copied} nodes shifted in 40 frames; {drawn} frames differ, {} warnings of the debug check; first {first:?}", rts[2].paint.keep.verify_mismatches);
    }
}

fn cells_with_badges(_: &(f32, f32), _: &mut Cx<(f32, f32)>) -> El {
    let label = |s: &'static str| text(s).font(TextStyle::new(10.0, 400.0)).color(Color::WHITE);
    let mut list = col().w_full();
    for _ in 0..30 {
        let cell = |e: El| row().items_center().h(24.0).w(90.0).clip_soft(0.0).child(e);
        list = list.child(row().w_full().h(24.0).child(cell(label("A name"))).child(cell(row().px(6.0).h(16.0).radius(8.0).fill(grey(0.4)).child(label("Badge")))));
    }
    el().child(col().key("scroll").size(200.0, 200.0).scroll(ScrollSpec { stick_bottom: false }).child(list))
}

/// Square-cornered table cells that cut what they hold, one of them a badge: a debug build scrolls them.
#[test]
fn probe_cells_with_badges() {
    for scale in [1.0, 1.25, 2.0] {
        let mut rt = Runtime::new((0.0, 0.0), cells_with_badges, (200.0, 200.0), Env::new(true, scale));
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        rt.paint.keep.allow_check_mismatch = true;
        for step in 1..=60 {
            rt.update_if(|_, tx| { tx.scroll_to_instant("scroll", 0.0, step as f32 * 2.0); false });
            rt.frame(1.0 / 60.0);
        }
        println!("PROBE cells with badges at {scale}x: {} warnings of the debug check in 60 frames", rt.paint.keep.verify_mismatches);
    }
}
