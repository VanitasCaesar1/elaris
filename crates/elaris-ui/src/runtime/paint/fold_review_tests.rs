//! Scratch: pictures of faded groups folded into their draws, against the same groups in a layer.

use crate::render::{FOLD_OFF, Gpu, Instance, Kind, OFFSCREEN_FORMAT, OFFSCREEN_FORMAT_LINEAR, Offscreen, Renderer, cpu_boot};
use crate::el::ScrollSpec;
use crate::{Anim, Color, Cx, El, Env, Family, Icon, LineCap, LoopSpec, Pixels, Runtime, Shadow, Shape, TextStyle, canvas, col, el, icon, row, text};

static ARROW: Icon = Icon {
    name: "fold-review-arrow",
    view: 16.0,
    body: r#"<path d="M3 8h10M8 3l5 5-5 5" stroke="currentColor" stroke-width="1.5" fill="none"/>"#,
};

fn layers(list: &[Instance]) -> usize {
    list.iter().filter(|draw| draw.kind() == Some(Kind::Layer)).count()
}

struct Shots {
    fold: Vec<u8>,
    layer: Vec<u8>,
    cpu: Option<(Vec<u8>, Vec<u8>)>,
    layers: [usize; 2],
    width: usize,
}

/// The window as it is, and with every group of several draws in a layer.
fn shots<S: 'static>(gpu: &Gpu, renderer: &mut Renderer, rt: &mut Runtime<S>, size: (u32, u32)) -> Shots {
    let mut lists: Vec<Vec<Instance>> = Vec::new();
    for off in [false, true] {
        FOLD_OFF.set(off);
        rt.core_mut().paint.keep.off_once = true;
        rt.update(|_, _| ());
        rt.frame(0.0);
        lists.push(rt.instances.clone());
    }
    FOLD_OFF.set(false);
    let clear = [0.0, 0.0, 0.0, 1.0];
    let mut by_cpu = Vec::new();
    for list in &lists {
        let mut pixels = vec![0u8; (size.0 * size.1 * 4) as usize];
        let scene = cpu_boot::Scene::new(list, &rt.text.atlas, &rt.images, size, clear);
        if cpu_boot::paint(&scene, &mut cpu_boot::Target::new(&mut pixels, size.0, size.1), 1).is_ok() {
            by_cpu.push(pixels);
        }
    }
    renderer.upload_images(&gpu.device, &gpu.queue, &mut rt.images);
    let mut by_gpu = Vec::new();
    for list in &lists {
        renderer.prepare(&gpu.device, &gpu.queue, &mut rt.text.atlas, list, size);
        let target = Offscreen::with_format(&gpu.device, size.0, size.1, renderer.format());
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        renderer.draw(&mut encoder, &target.view, clear);
        target.copy(&mut encoder);
        renderer.submit(&gpu.queue, encoder);
        by_gpu.push(target.read(&gpu.device));
    }
    let layer = by_gpu.pop().unwrap();
    let fold = by_gpu.pop().unwrap();
    let cpu = if by_cpu.len() == 2 {
        let b = by_cpu.pop().unwrap();
        Some((by_cpu.pop().unwrap(), b))
    } else {
        None
    };
    Shots { fold, layer, cpu, layers: [layers(&lists[0]), layers(&lists[1])], width: size.0 as usize }
}

/// How far two pictures are apart: the furthest channel, where, and how many pixels by how much.
#[derive(Clone, Copy, Debug, Default)]
#[allow(dead_code)]
struct Off {
    worst: u8,
    at: (usize, usize),
    over2: usize,
    over8: usize,
    over32: usize,
}

fn off(a: &[u8], b: &[u8], width: usize) -> Off {
    let mut o = Off::default();
    for (k, (a, b)) in a.chunks_exact(4).zip(b.chunks_exact(4)).enumerate() {
        let d = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
        if d > o.worst {
            o.worst = d;
            o.at = (k % width, k / width);
        }
        o.over2 += usize::from(d > 2);
        o.over8 += usize::from(d > 8);
        o.over32 += usize::from(d > 32);
    }
    o
}

/// The green of the pixels around `at`, as rows of text.
fn around(p: &[u8], width: usize, at: (usize, usize)) -> String {
    let height = p.len() / 4 / width;
    let mut out = String::new();
    for y in at.1.saturating_sub(2)..(at.1 + 3).min(height) {
        for x in at.0.saturating_sub(4)..(at.0 + 5).min(width) {
            out += &format!("{:4}", p[(y * width + x) * 4 + 1]);
        }
        out += " |";
    }
    out
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[(self.next() % from.len() as u64) as usize]
    }
    fn color(&mut self) -> Color {
        Color { r: self.unit(), g: self.unit(), b: self.unit(), a: self.pick(&[1.0, 1.0, 1.0, 0.6, 0.25]) }
    }
}

#[derive(Clone, Debug)]
enum Kid {
    Box { fill: Color, edge: Color, border: f32, radius: f32, smooth: bool, shadow: f32, spread: f32, inset: bool },
    Sides { fill: Color, edge: Color },
    Fade { from: Color, to: Color, radius: f32, border: f32 },
    Slant { from: Color, to: Color, angle: f32 },
    Glow { from: Color, to: Color },
    Mark { color: Color, turn: f32 },
    Photo { radius: f32, tint: Option<Color> },
    Words { words: &'static str, size: f32, weight: f32, color: Color, tracking: f32, shadow: f32, stroke: f32, strike: bool },
    Dashes { edge: Color, radius: f32 },
    Lines { color: Color, width: f32, many: bool },
    Turned { fill: Color, by: f32 },
    Cut { fill: Color, soft: f32, round: f32 },
    Pair { opacity: f32, fill: Color },
}

#[derive(Clone, Debug)]
struct Placed {
    kid: Kid,
    at: [f32; 2],
    size: [f32; 2],
    snap: bool,
}

#[derive(Clone, Debug)]
struct Scene {
    seed: u64,
    back: Color,
    opacity: f32,
    zoom: f32,
    at: [f32; 2],
    clip: usize,
    settle: usize,
    spun: f32,
    kids: Vec<Placed>,
}

struct World {
    scene: Scene,
    photo: Pixels,
}

const WIDE: f32 = 150.0;
const HIGH: f32 = 110.0;

fn kid(p: &Placed, photo: &Pixels) -> El {
    let [w, h] = p.size;
    let base = el().size(w, h);
    let e = match &p.kid {
        Kid::Box { fill, edge, border, radius, smooth, shadow, spread, inset } => {
            let mut e = base.fill(*fill).radius(*radius);
            if *smooth {
                e = e.continuous_corners();
            }
            if *border > 0.0 {
                e = e.border(*border, *edge);
            }
            if *shadow > 0.0 {
                e = e.box_shadow(Shadow { x: 1.0, y: 2.0, blur: *shadow, spread: *spread, color: Color::BLACK.alpha(0.7), inset: *inset });
            }
            e
        }
        Kid::Sides { fill, edge } => base.fill(*fill).border_sides([0.0, 0.0, 2.0, 0.0], *edge),
        Kid::Fade { from, to, radius, border } => {
            let e = base.gradient(*from, *to).radius(*radius);
            if *border > 0.0 { e.border_gradient(*border, *to, *from) } else { e }
        }
        Kid::Slant { from, to, angle } => base.linear_gradient(*angle, [(0.0, *from), (0.4, *to), (1.0, *from)]),
        Kid::Glow { from, to } => base.radial_gradient([0.5, 0.5], w * 0.5, [(0.0, *from), (1.0, *to)]),
        Kid::Mark { color, turn } => icon(&ARROW, w.min(h)).color(*color).icon_rotation(*turn),
        Kid::Photo { radius, tint } => {
            let e = base.pixels(photo).radius(*radius);
            match tint {
                Some(color) => e.pixels_tint(*color),
                None => e,
            }
        }
        Kid::Words { words, size, weight, color, tracking, shadow, stroke, strike } => {
            let mut e = text(*words).font(TextStyle::new(*size, *weight).lh(*size * 1.3).tracking(*tracking)).color(*color).nowrap();
            if *shadow > 0.0 {
                e = e.text_shadow(0.5, 1.0, *shadow, Color::BLACK);
            }
            if *stroke > 0.0 {
                e = e.text_stroke(*stroke, Color::BLACK);
            }
            if *strike {
                e = e.strike(0, words.len(), None);
            }
            e
        }
        Kid::Dashes { edge, radius } => base.radius(*radius).border(2.0, *edge).border_dash(4.0, 3.0),
        Kid::Lines { color, width, many } => {
            let shape = if *many {
                Shape::new().stroke(vec![[0.0, 0.0], [w * 0.5, h], [w, 0.0]], *width, *color)
            } else {
                Shape::new().line([0.0, 0.0], [w, h], *width, LineCap::Round, *color)
            };
            canvas(shape).size(w, h)
        }
        Kid::Turned { fill, by } => base.fill(*fill).rotate(*by),
        Kid::Cut { fill, soft, round } => {
            let inside = el().absolute(-5.0, -5.0).size(w + 10.0, h + 10.0).fill(*fill);
            if *round > 0.0 { base.clip_rounded(*round).child(inside) } else { base.clip_soft(*soft).child(inside) }
        }
        Kid::Pair { opacity, fill } => base
            .opacity(*opacity)
            .opacity_motion(Anim::INSTANT)
            .child(el().absolute(0.0, 0.0).size(w * 0.35, h).fill(*fill))
            .child(el().absolute(w * 0.6, 0.0).size(w * 0.4, h).fill(*fill).radius(3.0)),
    };
    e.absolute(p.at[0], p.at[1]).pixel_snap(p.snap)
}

thread_local! {
    /// Whether the part around the group keeps a raster of its own (`El::cache`).
    static CACHED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn world(s: &World, _: &mut Cx<World>) -> El {
    let v = &s.scene;
    let mut group = el()
        .key(format!("group-{}", v.seed))
        .absolute(v.at[0], v.at[1])
        .size(120.0, 84.0)
        .opacity(v.opacity)
        .opacity_motion(Anim::INSTANT)
        .children(v.kids.iter().map(|p| kid(p, &s.photo)));
    if v.zoom != 1.0 {
        group = group.scale(v.zoom);
    }
    if v.clip == 4 {
        group = group.clip_soft(0.0);
    }
    if v.spun != 0.0 {
        group = group.rotate(v.spun);
    }
    let inside = el().key(format!("inside-{}", v.seed)).absolute(6.0, 6.0).size(WIDE - 12.0, HIGH - 12.0);
    let inside = match v.clip {
        1 => inside.clip_fade(0.0, 12.0, 0.0, 12.0),
        2 => inside.clip_soft(0.0),
        3 => inside.clip_rounded(9.0),
        _ => inside,
    };
    let inside = if CACHED.get() { inside.cache() } else { inside };
    let back = el().key(format!("back-{}", v.seed)).absolute(0.0, 0.0).size(WIDE, HIGH).fill(v.back);
    el().size(WIDE, HIGH).child(back).child(inside.child(group))
}

fn photo() -> Pixels {
    let px = Pixels::new();
    let rgba = (0..16 * 16).flat_map(|k| [(k % 16 * 16) as u8, (k / 16 * 16) as u8, 90, 255]).collect();
    px.set(16, 16, rgba);
    px
}

/// A random scene. `mixed`: any kinds of pieces, with one text at most; else texts only.
fn scene(rng: &mut Rng, seed: u64, mixed: bool) -> Scene {
    let count = rng.pick(&[2usize, 2, 3, 3, 4]);
    let mut texts = 0;
    let mut kids = Vec::new();
    while kids.len() < count {
        let size = [rng.between(4.0, 40.0), rng.between(4.0, 30.0)];
        let at = [rng.between(-6.0, 104.0), rng.between(-6.0, 70.0)];
        let snap = rng.unit() < 0.6;
        let which = if mixed { rng.next() % 13 } else { 7 };
        let kid = match which {
            0 => Kid::Box {
                fill: rng.color(),
                edge: rng.color(),
                border: rng.pick(&[0.0, 0.0, 1.0, 2.5]),
                radius: rng.pick(&[0.0, 0.0, 4.0, 12.0]),
                smooth: rng.unit() < 0.4,
                shadow: rng.pick(&[0.0, 0.0, 3.0, 10.0]),
                spread: rng.pick(&[0.0, -2.0, 3.0]),
                inset: rng.unit() < 0.3,
            },
            1 => Kid::Sides { fill: rng.color(), edge: rng.color() },
            2 => Kid::Fade { from: rng.color(), to: rng.color(), radius: rng.pick(&[0.0, 6.0]), border: rng.pick(&[0.0, 1.5]) },
            3 => Kid::Slant { from: rng.color(), to: rng.color(), angle: rng.between(0.0, 6.0) },
            4 => Kid::Glow { from: rng.color(), to: rng.color() },
            5 => Kid::Mark { color: rng.color(), turn: rng.pick(&[0.0, 0.0, 0.5, 1.2]) },
            6 => Kid::Photo { radius: rng.pick(&[0.0, 5.0]), tint: (rng.unit() < 0.3).then(|| rng.color()) },
            7 => {
                texts += 1;
                if mixed && texts > 1 {
                    continue;
                }
                if mixed {
                    Kid::Words {
                        words: rng.pick(&["Hill", "mood", "Note 21"]),
                        size: rng.between(12.0, 30.0),
                        weight: rng.pick(&[400.0, 530.0, 700.0]),
                        color: rng.color(),
                        tracking: 3.0,
                        shadow: rng.pick(&[0.0, 0.0, 0.0, 4.0]),
                        stroke: rng.pick(&[0.0, 0.0, 0.0, 1.0]),
                        strike: rng.unit() < 0.1,
                    }
                } else {
                    Kid::Words {
                        words: rng.pick(&["8", "new", "Hi", "42", "mood"]),
                        size: rng.pick(&[9.0, 11.0, 14.0, 24.0, 40.0, 60.0]),
                        weight: 600.0,
                        color: rng.pick(&[Color::WHITE, Color::BLACK]),
                        tracking: 2.0,
                        shadow: 0.0,
                        stroke: 0.0,
                        strike: false,
                    }
                }
            }
            8 => Kid::Dashes { edge: rng.color(), radius: rng.pick(&[0.0, 6.0]) },
            9 => Kid::Lines { color: rng.color(), width: rng.between(1.0, 4.0), many: rng.unit() < 0.3 },
            10 => Kid::Turned { fill: rng.color(), by: rng.between(-1.5, 1.5) },
            11 => Kid::Cut { fill: rng.color(), soft: rng.pick(&[0.0, 0.0, 5.0]), round: rng.pick(&[0.0, 0.0, 5.0]) },
            _ => Kid::Pair { opacity: rng.between(0.2, 0.9), fill: rng.color() },
        };
        kids.push(Placed { kid, at, size, snap });
    }
    Scene {
        seed,
        back: Color { a: 1.0, ..rng.color() },
        opacity: rng.pick(&[0.5, 0.5, 0.15, 0.8, 0.97]),
        zoom: rng.pick(&[1.0, 1.0, 1.0, 0.93, 1.13]),
        at: [rng.between(4.0, 20.0), rng.between(-4.0, 14.0)],
        clip: rng.pick(&[0usize, 0, 1, 2, 3, 4]),
        settle: rng.pick(&[12usize, 12, 3]),
        spun: rng.pick(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.3]),
        kids,
    }
}

/// Draws `count` random scenes a scale, and says how the folded ones compare with their layers.
/// Two pieces a pixel or so apart, side by side or one below the other.
fn pair(rng: &mut Rng, seed: u64) -> Scene {
    let mut s = scene(rng, seed, true);
    while s.kids.iter().filter(|p| !matches!(p.kid, Kid::Words { .. })).count() < 2 {
        s = scene(rng, seed, true);
    }
    s.kids.retain(|p| !matches!(p.kid, Kid::Words { .. }));
    s.kids.truncate(2);
    s.zoom = 1.0;
    s.spun = 0.0;
    let reach = |p: &Placed| match p.kid {
        Kid::Box { shadow, inset: false, .. } if shadow > 0.0 => 1.5 * shadow,
        Kid::Turned { .. } | Kid::Lines { .. } => 4.0,
        _ => 0.0,
    };
    let more = reach(&s.kids[0]) + reach(&s.kids[1]);
    let gap = rng.between(-0.7, 2.6) + if more > 0.0 { rng.between(0.0, 1.4) * more } else { 0.0 };
    s.kids[0].at = [rng.between(8.0, 20.0), rng.between(8.0, 20.0)];
    let ([x, y], [w, h]) = (s.kids[0].at, s.kids[0].size);
    s.kids[1].at = if rng.unit() < 0.5 { [x + w + gap, y + rng.between(-3.0, 3.0)] } else { [x + rng.between(-3.0, 3.0), y + h + gap] };
    s
}

/// `mixed`: any pieces, or texts only; none: pairs of pieces close to each other.
fn sweep(what: &str, count: u64, mixed: Option<bool>, allowed: u8) {
    let scene = |rng: &mut Rng, seed: u64| match mixed {
        Some(mixed) => scene(rng, seed, mixed),
        None => pair(rng, seed),
    };
    let Some(gpu) = Gpu::test_headless() else { return };
    let mut bad = 0;
    for (format, scale) in [(OFFSCREEN_FORMAT, 1.0f32), (OFFSCREEN_FORMAT, 1.25), (OFFSCREEN_FORMAT, 2.0), (OFFSCREEN_FORMAT_LINEAR, 1.5)] {
        let mut renderer = Renderer::new(&gpu.device, format);
        let size = ((WIDE * scale).ceil() as u32, (HIGH * scale).ceil() as u32);
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (scale * 100.0) as u64);
        let first = scene(&mut rng, 0);
        let mut rt = Runtime::new(World { scene: first, photo: photo() }, world, (WIDE, HIGH), Env::new(true, scale));
        rt.core_mut().set_srgb_blend(format == OFFSCREEN_FORMAT);
        rt.frame(0.0);
        let (mut folded, mut kept, mut worst, mut worst_cpu, mut cpus, mut told) = (0, 0, 0u8, 0u8, 0, 0);
        for seed in 1..=count {
            let next = scene(&mut rng, seed);
            rt.update(|w, _| w.scene = next.clone());
            rt.frame(0.0);
            for _ in 0..next.settle {
                rt.frame(0.05);
            }
            let s = shots(&gpu, &mut renderer, &mut rt, size);
            if s.layers[0] == s.layers[1] {
                kept += 1;
                continue;
            }
            folded += 1;
            let o = off(&s.fold, &s.layer, s.width);
            worst = worst.max(o.worst);
            let by_cpu = s.cpu.as_ref().filter(|_| format == OFFSCREEN_FORMAT).map(|(a, b)| off(a, b, s.width));
            if let Some(c) = by_cpu {
                cpus += 1;
                worst_cpu = worst_cpu.max(c.worst);
            }
            if o.worst > allowed || by_cpu.is_some_and(|c| c.worst > allowed) {
                bad += 1;
                told += 1;
                if told <= 14 {
                    eprintln!("FOLD-REVIEW {what} scale={scale} seed={seed} layers={:?} gpu {o:?} cpu {by_cpu:?} scene {next:?}", s.layers);
                }
            }
        }
        eprintln!("FOLD-REVIEW {what} {format:?} scale={scale}: {folded} folded, {kept} as before, {told} differ, worst {worst} (cpu worst {worst_cpu} of {cpus})");
        assert!(folded > 0);
    }
    assert_eq!(bad, 0, "{what}: folded groups that don't look as in their layer");
}

#[test]
fn fold_review_random_pieces_look_as_in_a_layer() {
    sweep("pieces", 500, Some(true), 2);
}

#[test]
fn fold_review_random_texts_look_as_in_a_layer() {
    sweep("texts", 300, Some(false), 2);
}

#[test]
fn fold_review_close_pieces_look_as_in_a_layer() {
    sweep("pairs", 700, None, 2);
}

fn near(what: &str, o: Off, allowed: u8) {
    assert!(o.worst <= allowed, "{what}: {} levels apart at {:?}, {} pixels by more than 8", o.worst, o.at, o.over8);
}

#[test]
fn fold_review_a_small_label_over_a_big_digit() {
    fn view(big: &f32, _: &mut Cx<f32>) -> El {
        el().size(80.0, 80.0).fill(Color::BLACK).child(
            el().absolute(10.0, 10.0).size(60.0, 60.0).opacity(0.5).opacity_motion(Anim::INSTANT)
                .child(text("8").font(TextStyle::new(*big, 700.0).lh(60.0)).color(Color::WHITE).absolute(0.0, 0.0))
                .child(text("new").font(TextStyle::new(10.0, 700.0).lh(12.0).tracking(1.0)).color(Color::BLACK).absolute(6.0, 23.0)),
        )
    }
    let Some(gpu) = Gpu::test_headless() else { return };
    let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    let mut furthest = Off::default();
    for scale in [1.0f32, 2.0] {
        for big in [40.0f32, 56.0] {
            let mut rt = Runtime::new(big, view, (80.0, 80.0), Env::new(true, scale));
            rt.frame(0.0);
            let s = shots(&gpu, &mut renderer, &mut rt, ((80.0 * scale) as u32, (80.0 * scale) as u32));
            let o = off(&s.fold, &s.layer, s.width);
            eprintln!("FOLD-REVIEW label over digit scale={scale} big={big} layers={:?} {o:?}", s.layers);
            eprintln!("FOLD-REVIEW   folded {}", around(&s.fold, s.width, o.at));
            eprintln!("FOLD-REVIEW   layer  {}", around(&s.layer, s.width, o.at));
            if o.worst > furthest.worst { furthest = o; }
        }
    }
    near("a label over a digit", furthest, 2);
}

#[test]
fn fold_review_a_letter_over_its_own_soft_shadow() {
    fn view(_: &(), _: &mut Cx<()>) -> El {
        let grey = Color { r: 0.5, g: 0.5, b: 0.5, a: 1.0 };
        el().size(80.0, 40.0).fill(grey).child(
            row().absolute(8.0, 4.0).size(60.0, 32.0).gap(8.0).center_y().opacity(0.5).opacity_motion(Anim::INSTANT)
                .child(icon(&ARROW, 16.0).color(Color::WHITE))
                .child(text("3").font(TextStyle::new(13.0, 600.0).lh(20.0)).color(Color::WHITE).text_shadow(0.0, 1.0, 12.0, Color::BLACK)),
        )
    }
    let Some(gpu) = Gpu::test_headless() else { return };
    let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    let mut rt = Runtime::new((), view, (80.0, 40.0), Env::new(true, 2.0));
    rt.frame(0.0);
    let s = shots(&gpu, &mut renderer, &mut rt, (160, 80));
    let o = off(&s.fold, &s.layer, s.width);
    eprintln!("FOLD-REVIEW letter over its shadow layers={:?} {o:?}", s.layers);
    near("a letter over its shadow", o, 2);
}

#[test]
fn fold_review_two_digits_rolling_past_each_other() {
    fn view(by: &f32, _: &mut Cx<f32>) -> El {
        let digit = |d: &'static str, y: f32| text(d).font(TextStyle::new(20.0, 600.0).lh(24.0)).color(Color::WHITE).absolute(4.0, y);
        el().size(40.0, 60.0).fill(Color::BLACK).child(
            el().absolute(4.0, 4.0).size(30.0, 50.0).opacity(0.5).opacity_motion(Anim::INSTANT).child(digit("7", 4.0)).child(digit("8", 4.0 + *by)),
        )
    }
    let Some(gpu) = Gpu::test_headless() else { return };
    let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    let mut furthest = Off::default();
    for by in [7.0f32, 8.0, 9.0, 10.0, 12.0] {
        let mut rt = Runtime::new(by, view, (40.0, 60.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let s = shots(&gpu, &mut renderer, &mut rt, (80, 120));
        let o = off(&s.fold, &s.layer, s.width);
        eprintln!("FOLD-REVIEW rolling digits by={by} layers={:?} {o:?}", s.layers);
        if o.worst > furthest.worst { furthest = o; }
    }
    near("digits rolling past each other", furthest, 2);
}

#[test]
fn fold_review_texts_of_a_dissolve() {
    fn view(mix: &f32, _: &mut Cx<f32>) -> El {
        let label = |words: &'static str, opacity: f32, y: f32| {
            text(words).font(TextStyle::new(13.0, 600.0).lh(20.0)).color(Color::WHITE).absolute(8.0, y).opacity(opacity).opacity_motion(Anim::INSTANT)
        };
        el().size(160.0, 60.0).fill(Color::BLACK).child(
            el().absolute(0.0, 0.0).size(160.0, 60.0).dissolve()
                .child(label("AVATAR, Tyrol raft", 1.0 - mix, 6.0))
                .child(label("rattle, ffi, Wavy", *mix, 32.0)),
        )
    }
    let Some(gpu) = Gpu::test_headless() else { return };
    let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    let mut furthest = Off::default();
    for scale in [1.0f32, 1.25, 2.0] {
        let size = ((160.0 * scale) as u32, (60.0 * scale) as u32);
        let mut at = |mix: f32| {
            let mut rt = Runtime::new(mix, view, (160.0, 60.0), Env::new(true, scale));
            rt.frame(0.0);
            shots(&gpu, &mut renderer, &mut rt, size)
        };
        let rest = at(0.0);
        for mix in [0.002f32, 0.25, 0.5] {
            let s = at(mix);
            let o = off(&s.fold, &s.layer, s.width);
            eprintln!("FOLD-REVIEW dissolve scale={scale} mix={mix} layers={:?} {o:?}", s.layers);
            if mix == 0.002 {
                eprintln!("FOLD-REVIEW   first frame against rest: folded {:?}", off(&rest.fold, &s.fold, s.width));
                eprintln!("FOLD-REVIEW   first frame against rest: layer  {:?}", off(&rest.layer, &s.layer, s.width));
            }
            if o.worst > furthest.worst { furthest = o; }
        }
    }
    near("texts of a dissolve", furthest, 2);
}

#[test]
fn fold_review_clips_that_meet_inside_a_pixel() {
    fn view(edge: &f32, _: &mut Cx<f32>) -> El {
        let half = |x: f32, w: f32| {
            el().absolute(x, 10.0).size(w, 20.0).clip_soft(0.0).pixel_snap(false)
                .child(el().absolute(-4.0, -4.0).size(w + 8.0, 28.0).fill(Color::WHITE))
        };
        el().size(80.0, 40.0).fill(Color::BLACK).child(
            el().absolute(0.0, 0.0).size(80.0, 40.0).opacity(0.5).opacity_motion(Anim::INSTANT)
                .child(half(10.0, *edge - 10.0)).child(half(*edge, 60.0 - *edge)),
        )
    }
    let Some(gpu) = Gpu::test_headless() else { return };
    let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    let mut furthest = Off::default();
    for edge in [30.0f32, 30.25, 30.5] {
        let mut rt = Runtime::new(edge, view, (80.0, 40.0), Env::new(true, 1.0));
        rt.frame(0.0);
        let s = shots(&gpu, &mut renderer, &mut rt, (80, 40));
        let o = off(&s.fold, &s.layer, s.width);
        eprintln!("FOLD-REVIEW clips meeting at {edge} layers={:?} {o:?} folded {} layer {}", s.layers, around(&s.fold, 80, (30, 20)), around(&s.layer, 80, (30, 20)));
        if o.worst > furthest.worst { furthest = o; }
    }
    near("clips that meet inside a pixel", furthest, 2);
}

struct Tab {
    title: &'static str,
    style: TextStyle,
    ink: Color,
    back: Color,
}

/// A sleeping tab: an icon and a title, at half opacity.
fn tab(s: &Tab, _: &mut Cx<Tab>) -> El {
    el().size(300.0, 34.0).fill(s.back).child(
        row().absolute(0.0, 0.0).size(300.0, 34.0).px(8.0).gap(8.0).center_y().opacity(0.5).opacity_motion(Anim::INSTANT)
            .child(icon(&ARROW, 16.0).color(s.ink))
            .child(text(s.title).font(s.style).color(s.ink).nowrap()),
    )
}

/// The most two neighbouring letters' boxes share across, in device pixels, and how many pairs share any.
fn shared(list: &[Instance]) -> (f32, usize) {
    let boxes = list.iter().filter(|draw| draw.kind() == Some(Kind::Glyph)).map(|draw| draw.layer_bounds()).collect::<Vec<_>>();
    boxes.windows(2).fold((0.0f32, 0), |(most, pairs), w| {
        let by = (w[0][2].min(w[1][2]) - w[0][0].max(w[1][0])).max(0.0);
        (most.max(by), pairs + usize::from(by > 0.0))
    })
}

fn tabs(gpu: &Gpu, what: &str, titles: &[&'static str], style: TextStyle) -> Off {
    let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    let mut furthest = Off::default();
    let dark = (Color::WHITE, Color { r: 0.01, g: 0.01, b: 0.012, a: 1.0 });
    let light = (Color { r: 0.01, g: 0.01, b: 0.012, a: 1.0 }, Color::WHITE);
    for scale in [1.0f32, 1.25, 1.5, 2.0] {
        for &title in titles {
            for (theme, (ink, back)) in [("dark", dark), ("light", light)] {
                let mut rt = Runtime::new(Tab { title, style, ink, back }, tab, (300.0, 34.0), Env::new(true, scale));
                for _ in 0..3 {
                    rt.frame(0.1);
                }
                let letters = rt.instances.iter().filter(|draw| draw.kind() == Some(Kind::Glyph)).count();
                let boxes = shared(&rt.instances);
                let s = shots(gpu, &mut renderer, &mut rt, ((300.0 * scale) as u32, (34.0 * scale) as u32));
                let o = off(&s.fold, &s.layer, s.width);
                eprintln!("FOLD-REVIEW {what} scale={scale} {theme} {title:?} letters={letters} shared={boxes:?} layers={:?} {o:?}", s.layers);
                if o.worst > 24 && theme == "dark" {
                    eprintln!("FOLD-REVIEW   folded {}", around(&s.fold, s.width, o.at));
                    eprintln!("FOLD-REVIEW   layer  {}", around(&s.layer, s.width, o.at));
                }
                if o.worst > furthest.worst { furthest = o; }
            }
        }
    }
    furthest
}

#[test]
fn fold_review_titles_of_sleeping_tabs() {
    let Some(gpu) = Gpu::test_headless() else { return };
    let titles = ["Weekly planning", "GitHub - elaris pull requests", "AVATAR: The Way of Water", "r/programming (3)", "Wikipedia, the free encyclopedia"];
    let furthest = tabs(&gpu, "titles", &titles, TextStyle::new(13.0, 530.0).lh(20.0));
    near("titles", furthest, 16);
}

#[test]
fn fold_review_titles_in_scripts_whose_letters_join() {
    let Some(gpu) = Gpu::test_headless() else { return };
    let mut furthest = Off::default();
    let mut seen = 0;
    for (file, family, title) in [
        ("NotoSansArabic-Regular.ttf", "Noto Sans Arabic", "مرحبا بالعالم"),
        ("NotoNaskhArabic-Regular.ttf", "Noto Naskh Arabic", "ويكيبيديا الموسوعة الحرة"),
        ("NotoSansDevanagari-Regular.ttf", "Noto Sans Devanagari", "विकिपीडिया एक मुक्त ज्ञानकोश"),
        ("NotoSansBengali-Regular.ttf", "Noto Sans Bengali", "উইকিপিডিয়া একটি মুক্ত বিশ্বকোষ"),
        ("NotoSansArabic-Regular.ttf", "Noto Sans Arabic", "ویکی‌پدیا دانشنامه آزاد"),
        ("NotoSansArabic-Regular.ttf", "Noto Sans Arabic", "اردو ویکیپیڈیا"),
        ("NotoSansDevanagari-Regular.ttf", "Noto Sans Devanagari", "समाचार भारत"),
        ("NotoSansDevanagari-Regular.ttf", "Noto Sans Devanagari", "नया टैब"),
        ("NotoSansBengali-Regular.ttf", "Noto Sans Bengali", "বাংলা খবর"),
    ] {
        let Ok(bytes) = std::fs::read(format!("/usr/share/fonts/truetype/noto/{file}")) else {
            eprintln!("FOLD-REVIEW {family}: not installed");
            continue;
        };
        seen += 1;
        let mut rt = Runtime::new((), |_: &(), _: &mut Cx<()>| el(), (10.0, 10.0), Env::new(true, 1.0));
        eprintln!("FOLD-REVIEW {family}: registered {:?}", rt.add_font(bytes));
        rt.frame(0.0);
        let style = TextStyle { family: Family::Named(family), ..TextStyle::new(13.0, 500.0).lh(20.0) };
        let o = tabs(&gpu, family, &[title], style);
        if o.worst > furthest.worst { furthest = o; }
    }
    eprintln!("FOLD-REVIEW joined scripts: {seen} fonts, {furthest:?}");
    near("joined scripts", furthest, 16);
}

const DT: f64 = 1.0 / 60.0;
const WORDS: [&str; 5] = ["Hill", "Weekly planning", "AVATAR, Tyrol", "3", "a"];

/// A row of a list, any part of which may change between two frames.
#[derive(Clone, Debug)]
struct Line {
    id: u64,
    opacity: f32,
    spring: bool,
    fill: bool,
    badge: bool,
    words: usize,
    parts: usize,
    nested: Option<f32>,
    cut: bool,
    raised: bool,
    spin: bool,
    pulse: bool,
    shimmer: bool,
}

#[derive(Clone, Debug)]
struct List {
    lines: Vec<Line>,
    soft: bool,
    all: f32,
}

fn line(rng: &mut Rng, id: u64) -> Line {
    let yes = |rng: &mut Rng, p: f32| rng.unit() < p;
    Line {
        id,
        opacity: rng.pick(&[0.5, 0.5, 0.5, 0.8, 1.0]),
        spring: yes(rng, 0.4),
        fill: yes(rng, 0.2),
        badge: yes(rng, 0.2),
        words: (rng.next() % 5) as usize,
        parts: rng.pick(&[0usize, 0, 1, 2, 5, 18]),
        nested: rng.pick(&[None, None, None, Some(0.6)]),
        cut: yes(rng, 0.2),
        raised: yes(rng, 0.1),
        spin: yes(rng, 0.15),
        pulse: yes(rng, 0.15),
        shimmer: yes(rng, 0.1),
    }
}

/// A window over content that slides back inside it: a text shimmer's shape.
fn shimmer() -> El {
    let w = 24.0f32;
    let spec = |a: f32, b: f32| LoopSpec::slide(1.0, [a, 0.0], [b, 0.0]).easing(elaris_ui_motion::Easing::LINEAR);
    let lit = el().absolute(0.0, 0.0).w(w).h(12.0).looping(spec(1.0, -40.0 / w)).child(el().absolute(0.0, 0.0).size(40.0, 12.0).fill(Color::WHITE));
    el().size(40.0, 12.0).child(el().absolute(0.0, 0.0).w(w).h(12.0).clip_fade(6.0, 0.0, 6.0, 0.0).looping(spec(-1.0, 40.0 / w)).child(lit))
}

fn list(s: &List, _: &mut Cx<List>) -> El {
    let rows = s.lines.iter().map(|l| {
        let mut mark = icon(&ARROW, 16.0).color(Color::WHITE);
        if l.spin {
            mark = mark.looping(LoopSpec::rotation(1.0));
        }
        let mut lead = el().size(16.0, 16.0).child(mark);
        if l.badge {
            lead = lead.child(el().absolute(10.0, 10.0).size(8.0, 8.0).radius(4.0).fill(Color { r: 1.0, g: 0.2, b: 0.2, a: 1.0 }));
        }
        let label = text(WORDS[l.words]).font(TextStyle::new(13.0, 530.0).lh(20.0)).color(Color::WHITE).nowrap();
        let label = if l.cut { el().size(40.0, 20.0).clip_fade(0.0, 0.0, 12.0, 0.0).child(label) } else { label };
        let mut body = row().gap(6.0).center_y().child(label).children((0..l.parts).map(|_| el().size(3.0, 3.0).fill(Color::WHITE)));
        if l.pulse {
            body = body.child(el().size(6.0, 6.0).fill(Color::WHITE).a11y_hidden().cycle(crate::Cycle {
                period: 1.0,
                phase: 0.0,
                stops: &[(0.0, 0.2), (0.5, 1.0), (1.0, 0.2)],
                still: 0.5,
                fps: 0.0,
            }));
        }
        if l.shimmer {
            body = body.child(shimmer());
        }
        if let Some(o) = l.nested {
            body = body.opacity(o).opacity_motion(Anim::INSTANT);
        }
        let mut r = row().key(format!("line-{}", l.id)).w_full().h(30.0).px(8.0).gap(8.0).center_y()
            .hover(Color::WHITE.alpha(0.1)).opacity(l.opacity).child(lead).child(body);
        if !l.spring {
            r = r.opacity_motion(Anim::INSTANT);
        }
        if l.fill {
            r = r.fill(Color::WHITE.alpha(0.08)).radius(6.0);
        }
        if l.raised {
            r = r.raise();
        }
        r
    });
    let list = col().key("list").size(240.0, 160.0).scroll(ScrollSpec { stick_bottom: false });
    let list = if s.soft { list.clip_fade(0.0, 14.0, 0.0, 14.0) } else { list };
    el().size(240.0, 160.0).fill(Color { r: 0.05, g: 0.06, b: 0.1, a: 1.0 })
        .child(el().key("all").size(240.0, 160.0).opacity(s.all).opacity_motion(Anim::INSTANT).child(list.children(rows)))
}

/// One thing about the list changes.
fn change(rng: &mut Rng, s: &mut List, ids: &mut u64) {
    let at = (rng.next() % s.lines.len() as u64) as usize;
    match rng.next() % 14 {
        0 => s.soft = !s.soft,
        1 => s.all = rng.pick(&[1.0, 1.0, 0.7]),
        2 => {
            *ids += 1;
            let new = line(rng, *ids);
            s.lines.insert(at, new);
        }
        3 if s.lines.len() > 4 => {
            s.lines.remove(at);
        }
        4 => {
            let to = (rng.next() % s.lines.len() as u64) as usize;
            s.lines.swap(at, to);
        }
        5 => s.lines[at].fill ^= true,
        6 => s.lines[at].badge ^= true,
        7 => s.lines[at].opacity = rng.pick(&[0.5, 0.8, 1.0]),
        8 => s.lines[at].words = (rng.next() % 5) as usize,
        9 => s.lines[at].parts = rng.pick(&[0usize, 1, 2, 5, 18]),
        10 => s.lines[at].nested = rng.pick(&[None, Some(0.6), Some(0.3)]),
        11 => s.lines[at].spin ^= true,
        12 => s.lines[at].pulse ^= true,
        _ => {
            let id = s.lines[at].id;
            s.lines[at] = line(rng, id);
        }
    }
}

/// How many frames of random lists a copying paint drew otherwise than a fresh one.
fn copies(off: bool, steps: usize) -> usize {
    FOLD_OFF.set(off);
    let mut wrong = 0;
    // A raised row, a loop or a row 0.7 list stops copies: `calm` lists have none.
    let calm_line = |rng: &mut Rng, id: u64| Line { raised: false, spin: false, pulse: false, shimmer: false, ..line(rng, id) };
    for (k, (scale, calm)) in [1.0f32, 1.25, 1.5, 2.0].into_iter().flat_map(|s| [(s, true), (s, false)]).enumerate() {
        let mut rng = Rng(0xA5A5_1234_9876_0001 + k as u64);
        let mut ids = 0u64;
        let mut model = List { lines: Vec::new(), soft: true, all: 1.0 };
        for _ in 0..14 {
            ids += 1;
            let new = if calm { calm_line(&mut rng, ids) } else { line(&mut rng, ids) };
            model.lines.push(new);
        }
        let make = |model: &List| {
            let mut rt = Runtime::new(model.clone(), list, (240.0, 160.0), Env::new(true, scale));
            rt.frame(0.0);
            rt.frame(DT);
            rt
        };
        let (mut strict, mut copy, mut fresh) = (make(&model), make(&model), make(&model));
        #[cfg(debug_assertions)]
        strict.set_paint_keep_strict(true);
        copy.core_mut().paint.keep.force_copy = true;
        let (mut kept, mut frames, mut seen, mut folded) = (0, 0, [0usize; 2], 0);
        'steps: for step in 0..steps {
            let before = model.clone();
            if rng.unit() < 0.6 {
                change(&mut rng, &mut model, &mut ids);
                if calm {
                    for l in &mut model.lines {
                        (l.raised, l.spin, l.pulse, l.shimmer) = (false, false, false, false);
                    }
                }
            }
            let wheel = if rng.unit() < 0.5 { rng.between(-60.0, 60.0) } else { 0.0 };
            let pointer = (rng.unit() < 0.3).then(|| (rng.between(0.0, 240.0), rng.between(-20.0, 160.0)));
            for rt in [&mut strict, &mut copy, &mut fresh] {
                let model = model.clone();
                rt.update(move |s, _| *s = model);
                if let Some((x, y)) = pointer {
                    rt.pointer_move(x, y);
                }
                if wheel != 0.0 {
                    rt.wheel(120.0, 80.0, wheel);
                }
            }
            for sub in 0..1 + rng.next() % 4 {
                strict.frame(DT);
                copy.frame(DT);
                fresh.core_mut().paint.keep.off_once = true;
                fresh.frame(DT);
                frames += 1;
                kept += copy.core().paint.keep.last_kept;
                seen[layers(&fresh.core().instances).min(1)] += 1;
                folded += usize::from(layers(&fresh.core().instances) < model.lines.iter().filter(|l| l.opacity < 1.0).count());
                let same = bytemuck::cast_slice::<Instance, u8>(&copy.core().instances) == bytemuck::cast_slice::<Instance, u8>(&fresh.core().instances)
                    && copy.core().hit.hits == fresh.core().hit.hits
                    && copy.core().paint.drawn == fresh.core().paint.drawn;
                if !same || strict.paint_keep_mismatches() > 0 {
                    wrong += 1;
                    let at = copy.core().instances.iter().zip(&fresh.core().instances).position(|(a, b)| bytemuck::bytes_of(a) != bytemuck::bytes_of(b));
                    eprintln!(
                        "FOLD-REVIEW copies off={off} scale={scale} step={step} sub={sub}: same={same} strict={} first difference {at:?} of {} / {}\n  before {before:?}\n  after {model:?}\n  wheel {wheel} pointer {pointer:?}",
                        strict.paint_keep_mismatches(),
                        copy.core().instances.len(),
                        fresh.core().instances.len(),
                    );
                    break 'steps;
                }
            }
        }
        eprintln!("FOLD-REVIEW copies off={off} scale={scale} calm={calm}: {frames} frames, {kept} nodes copied, layers {seen:?} (none, some), {folded} frames with a folded row, {wrong} wrong so far");
    }
    FOLD_OFF.set(false);
    wrong
}

#[test]
fn fold_review_random_lists_copy_as_they_paint() {
    let (with, without) = (copies(false, 300), copies(true, 80));
    assert_eq!((with, without), (0, 0));
}

/// How many loop-only steps of random lists drew otherwise than an ordinary frame.
fn steps(off: bool, seeds: u64) -> usize {
    FOLD_OFF.set(off);
    let (mut stepped, mut refused, mut wrong, mut folds) = (0, 0, 0, 0);
    for (k, scale) in [1.0f32, 1.5, 2.0].into_iter().enumerate() {
        let mut rng = Rng(0x0BAD_CAFE_0000_0001 + k as u64);
        for seed in 0..seeds {
            let mut lines = Vec::new();
            for at in 0..1 + rng.next() % 4 {
                let mut new = line(&mut rng, seed * 10 + at);
                new.spring = false;
                lines.push(new);
            }
            let s = List { lines, soft: rng.unit() < 0.5, all: rng.pick(&[1.0, 1.0, 0.7]) };
            let mut rt = Runtime::new(s.clone(), list, (240.0, 160.0), Env::new(true, scale));
            rt.frame(0.0);
            rt.frame(DT);
            folds += usize::from(layers(&rt.instances) < s.lines.iter().filter(|l| l.opacity < 1.0).count());
            for step in 0..8 {
                let _ = rt.core_mut().loop_step_checked(DT);
                rt.frame(DT);
                match rt.core_mut().loop_checked() {
                    Some((0, _)) => stepped += 1,
                    Some((differ, worst)) => {
                        wrong += 1;
                        if wrong < 6 {
                            eprintln!("FOLD-REVIEW steps off={off} scale={scale} seed={seed} step={step}: {differ} differ by {worst} in {s:?}");
                        }
                    }
                    None => refused += 1,
                }
            }
        }
    }
    eprintln!("FOLD-REVIEW steps off={off}: {stepped} as a frame, {wrong} not, {refused} not taken, {folds} lists with a folded row");
    FOLD_OFF.set(false);
    assert!(stepped > 100);
    wrong
}

#[test]
fn fold_review_random_loops_step_as_they_paint() {
    let (with, without) = (steps(false, 150), steps(true, 150));
    assert_eq!((with, without), (0, 0));
}

#[test]
fn fold_fonts_titles_in_handwriting_fonts() {
    let Some(gpu) = Gpu::test_headless() else { return };
    let mut files = Vec::new();
    let mut folders = vec![std::path::PathBuf::from("/usr/share/fonts")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = path.file_name().unwrap().to_string_lossy().to_lowercase();
            if path.is_dir() {
                folders.push(path);
            } else if ["dancing", "ecolier", "vibes", "pacifico", "notosansarabic-reg", "notosansdevanagari-reg", "notosansbengali-reg"].iter().any(|part| name.contains(part)) && !name.contains("bold") {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut furthest = Off::default();
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        let mut families = Vec::new();
        let mut rt = Runtime::new((), |_, _| el(), (10.0, 10.0), Env::new(true, 1.0));
        rt.update(|_, tx| families = tx.add_font(bytes).iter().map(|family| family.to_string()).collect());
        rt.frame(0.0);
        eprintln!("FOLD-REVIEW {path:?}: registered {families:?}");
        let Some(family) = families.into_iter().next() else { continue };
        let family: &'static str = family.leak();
        let titles: &[&'static str] = match family {
            "Noto Sans Arabic" => &["\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645}"],
            "Noto Sans Devanagari" => &["\u{938}\u{92e}\u{93e}\u{91a}\u{93e}\u{930} \u{92d}\u{93e}\u{930}\u{924}"],
            "Noto Sans Bengali" => &["\u{9ac}\u{9be}\u{982}\u{9b2}\u{9be} \u{996}\u{9ac}\u{9b0}"],
            _ => &["Weekly planning", "hello world", "New tab"],
        };
        let style = TextStyle { family: Family::Named(family), ..TextStyle::new(13.0, 500.0).lh(20.0) };
        let o = tabs(&gpu, family, titles, style);
        eprintln!("FOLD-REVIEW {family}: furthest {o:?}");
        if o.worst > furthest.worst { furthest = o; }
    }
    near("handwriting fonts", furthest, 16);
}

#[test]
fn fold_fonts_tight_titles() {
    let Some(gpu) = Gpu::test_headless() else { return };
    let titles = ["AVATAR Wavy Type", "Weekly planning", "Fjord, ff fi 1471"];
    let mut furthest = Off::default();
    for style in [TextStyle::new(13.0, 530.0).lh(20.0), TextStyle::new(13.0, 530.0).lh(20.0).tracking(-0.3), TextStyle::new(22.0, 700.0).lh(28.0).tracking(-0.4)] {
        let o = tabs(&gpu, &format!("tight size={} tracking={}", style.size, style.tracking), &titles, style);
        if o.worst > furthest.worst { furthest = o; }
    }
    near("tight titles", furthest, 16);
}

#[test]
fn fold_fonts_random_pieces_inside_a_cached_part() {
    CACHED.set(true);
    sweep("cached", 500, Some(true), 2);
    CACHED.set(false);
}
