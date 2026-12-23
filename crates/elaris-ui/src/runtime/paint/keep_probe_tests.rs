//! Scratch probes: random walks over pictures and hover groups, and pictures in turned elements.

use crate::{
    Anim, Color, Curve, Cx, Easing, El, Env, ImageCache, ImageFilter, Key, KeyEvent, LoopSpec, Mods, Pixels, PixelsWrap,
    Runtime, ScrollSpec, SurfaceFit, TextStyle, WheelEvent, col, el, row, text,
};

use crate::render::{Instance, KIND_IMAGE};

const DT: f64 = 1.0 / 60.0;

/// How many seeds to walk: fewer when only a broken line has to be noticed.
fn seeds(all: u64) -> u64 {
    if std::env::var_os("PROBE_SHORT").is_some() { all / 3 } else { all }
}

type Rgba = [u8; 4];

/// Walks every seed, then fails with those that did.
fn every_seed(seeds: std::ops::Range<u64>, walk: impl Fn(u64)) {
    let failed: Vec<u64> =
        seeds.filter(|&seed| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| walk(seed))).is_err()).collect();
    assert!(failed.is_empty(), "seeds {failed:?} failed");
}

fn solid(w: u32, h: u32, rgba: Rgba) -> Vec<u8> {
    rgba.repeat((w * h) as usize)
}

fn grey(level: f32) -> Color {
    Color { r: level, g: level, b: level, a: 1.0 }
}

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

/// One view painted three ways, driven alike: checking each copy it would make, making the
/// copies, and painting everything.
struct Three<S: 'static> {
    strict: Runtime<S>,
    copy: Runtime<S>,
    fresh: Runtime<S>,
}

impl<S: Clone + 'static> Three<S> {
    fn new(state: S, view: fn(&S, &mut Cx<S>) -> El, size: (f32, f32), scale: f32) -> Self {
        let make = || {
            let mut rt = Runtime::new(state.clone(), view, size, Env::new(true, scale));
            rt.set_wheel_glide(false);
            rt.set_system_reduced_motion(false);
            rt.set_full_keyboard_access(true);
            rt
        };
        let mut three = Three { strict: make(), copy: make(), fresh: make() };
        three.copy.core_mut().paint.keep.force_copy = true;
        three
    }

    fn each(&mut self, mut act: impl FnMut(&mut Runtime<S>)) {
        act(&mut self.strict);
        act(&mut self.copy);
        act(&mut self.fresh);
    }

    fn frame(&mut self, dt: f64) {
        self.fresh.core_mut().paint.keep.off_once = true;
        self.each(|rt| {
            rt.frame(dt);
        });
    }
}

fn at<S: 'static>(rt: &Runtime<S>, key: &str) -> usize {
    rt.core().tree.nodes.iter().position(|n| n.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no node {key:?}"))
}

fn near(a: [f32; 4], b: [f32; 4], tol: f32) -> bool {
    (0..4).all(|k| a[k] == b[k] || (a[k] - b[k]).abs() <= tol)
}

fn exact_scale(s: f32) -> bool {
    s == 1.0 || s == 2.0 || s == 4.0
}

/// What the copying runtime painted is what the one that paints everything did.
#[track_caller]
fn same<S: 'static>(copy: &Runtime<S>, fresh: &Runtime<S>, label: &str) {
    same_as(copy, fresh, label, |q| *q);
}

/// `q` without where its picture sits in the atlas, which depends on the order the atlas finds its slots in.
fn unplaced(q: &Instance) -> Instance {
    let mut q = *q;
    if q.params[1] == KIND_IMAGE {
        q.params[0] = 0.0;
        q.uv[0] = 0.0;
        q.uv[1] = 0.0;
    }
    q
}

#[track_caller]
fn same_as<S: 'static>(copy: &Runtime<S>, fresh: &Runtime<S>, label: &str, seen: fn(&Instance) -> Instance) {
    let (a, b) = (copy.core(), fresh.core());
    let tol = if exact_scale(b.env.scale) { 0.0 } else { 1e-3 };
    assert_eq!(a.instances.len(), b.instances.len(), "{label}: instance count");
    for (k, (x, y)) in a.instances.iter().zip(&b.instances).enumerate() {
        assert!(
            bytemuck::bytes_of(&seen(x)) == bytemuck::bytes_of(&seen(y)),
            "{label}: instance {k} of kind {} differs: rect {:?} not {:?}, border {:?} not {:?}, uv {:?} not {:?}, clip {:?} not {:?}",
            y.params[1], x.rect, y.rect, x.border, y.border, x.uv, y.uv, x.clip, y.clip,
        );
    }
    assert_eq!(a.hit.hits.len(), b.hit.hits.len(), "{label}: hit count");
    for (x, y) in a.hit.hits.iter().zip(&b.hit.hits) {
        assert!(x.0 == y.0 && near(x.1, y.1, tol), "{label}: hit {:?} not {:?}", x.1, y.1);
    }
    assert_eq!(a.hit.wheel_hits.len(), b.hit.wheel_hits.len(), "{label}: wheel hit count");
    for (x, y) in a.hit.wheel_hits.iter().zip(&b.hit.wheel_hits) {
        assert!(x.0 == y.0 && near(x.1, y.1, tol), "{label}: wheel hit {:?} not {:?}", x.1, y.1);
    }
    assert_eq!(a.hit.help_hits.len(), b.hit.help_hits.len(), "{label}: help hit count");
    for (x, y) in a.hit.help_hits.iter().zip(&b.hit.help_hits) {
        assert!(x.0 == y.0 && near(x.1, y.1, tol) && (x.2, x.3) == (y.2, y.3), "{label}: help hit {x:?} not {y:?}");
    }
    assert_eq!(a.hit.drop_hits.len(), b.hit.drop_hits.len(), "{label}: drop hit count");
    for (x, y) in a.hit.drop_hits.iter().zip(&b.hit.drop_hits) {
        assert!(x.0 == y.0 && near(x.1, y.1, tol) && x.2 == y.2, "{label}: drop hit {x:?} not {y:?}");
    }
    assert_eq!(a.paint.seen, b.paint.seen, "{label}: seen flags");
    for i in 0..b.tree.nodes.len() {
        let (x, y) = (a.paint.drawn[i], b.paint.drawn[i]);
        assert!(near(x, y, tol), "{label}: {:?} drawn at {x:?} not {y:?}", b.tree.nodes[i].key);
        let [x, y] = [a, b].map(|c| c.paint.inh_cold_of(&c.paint.inh_scratch[i]).group_rect);
        assert!(near(x, y, tol), "{label}: {:?} has group rect {x:?} not {y:?}", b.tree.nodes[i].key);
    }
    if b.tree.has_sticky {
        for i in 0..b.tree.nodes.len() {
            let (x, y) = (a.scroll.sticky_frame[i], b.scroll.sticky_frame[i]);
            assert!((0..8).all(|k| x[k] == y[k] || (x[k] - y[k]).abs() <= tol), "{label}: sticky frame {x:?} not {y:?}");
        }
    }
}

// ---- Pictures ----

const SIZES: [(u32, u32); 8] = [(1, 1), (8, 8), (16, 8), (8, 20), (64, 64), (300, 200), (700, 690), (1000, 900)];
const SCALES: [f32; 5] = [1.0, 2.0, 1.25, 1.5, 1.1];
const PICTURES: usize = 18;

#[derive(Clone)]
struct Pics {
    px: Vec<Pixels>,
    order: Vec<usize>,
    /// Rows land where they go at once, so no two boxes overlap, instead of gliding there.
    lands: bool,
}

/// Rows of two pictures, each picture in two rows at two sizes.
fn pics(s: &Pics, _: &mut Cx<Pics>) -> El {
    let rows = s.order.iter().map(|&k| {
        let fill = el().key(format!("fill{k}")).size(30.0, 20.0).pixels(&s.px[(k + 1) % PICTURES]);
        let fill = if k % 3 == 0 { fill.image_filter(ImageFilter::Nearest) } else { fill };
        row()
            .key(format!("r{k}"))
            .w_full()
            .h(36.0)
            .gap(6.0)
            .child(el().key(format!("fit{k}")).size(24.0, 24.0).pixels_fit(&s.px[k], SurfaceFit::Fit))
            .child(fill)
            .child(text(format!("Row {k}")).font(TextStyle::new(12.0, 400.0)))
    });
    let page = col()
        .w_full()
        .h_full()
        .child(col().key("list").w_full().h(220.0).scroll(ScrollSpec { stick_bottom: false }).children(rows))
        .child(el().key("spinner").size(12.0, 12.0).fill(Color::WHITE).looping(LoopSpec::rotation(1.0)));
    if s.lands { page.instant_changes() } else { page }
}

/// The page textures, filled as the renderer fills them (`Renderer::upload_images_inner`).
#[derive(Default)]
struct Gpu(Vec<(u32, u32, Vec<u8>)>);

impl Gpu {
    fn upload(&mut self, images: &mut crate::pixels::ImageAtlas) {
        self.0.resize_with(images.pages.len(), || (0, 0, Vec::new()));
        for index in 0..images.pages.len() {
            let (active, w, h) = {
                let page = &images.pages[index];
                (page.is_active(), page.width, page.height)
            };
            if !active {
                self.0[index] = (0, 0, Vec::new());
                images.clear_page_uploads(index);
                continue;
            }
            let recreated = (self.0[index].0, self.0[index].1) != (w, h);
            if recreated {
                self.0[index] = (w, h, vec![0x77; (w * h * 4) as usize]);
            }
            let texture = &mut self.0[index].2;
            images.drain_page_uploads(index, recreated, |x, y, uw, uh, bytes| {
                let len = uw as usize * 4;
                for line in 0..uh as usize {
                    let from = line * len;
                    let to = ((y as usize + line) * w as usize + x as usize) * 4;
                    texture[to..to + len].copy_from_slice(&bytes[from..from + len]);
                }
            });
        }
        images.release_cpu_pages();
    }
}

/// The pictures drawn, in paint order.
fn pictures<S: 'static>(rt: &Runtime<S>) -> Vec<Instance> {
    rt.core().instances.iter().filter(|q| q.params[1] == KIND_IMAGE).copied().collect()
}

/// What `q` samples at the first, the middle and the last texel of its picture.
fn sampled<S: 'static>(rt: &Runtime<S>, gpu: Option<&Gpu>, q: &Instance) -> [Rgba; 3] {
    let core = rt.core();
    let page = q.params[0] as usize;
    let (w, data): (u32, &[u8]) = match gpu {
        Some(gpu) => (gpu.0[page].0, gpu.0[page].2.as_slice()),
        None => (core.images.pages[page].width, core.images.pages[page].data.as_slice()),
    };
    [0.0_f32, 0.5, 1.0].map(|f| {
        let x = (q.uv[0] + (q.uv[2] - 1.0) * f) as usize;
        let y = (q.uv[1] + (q.uv[3] - 1.0) * f) as usize;
        let o = (y * w as usize + x) * 4;
        [data[o], data[o + 1], data[o + 2], data[o + 3]]
    })
}

/// Every picture drawn samples the colour its handle has now.
fn check_pictures(rt: &Runtime<Pics>, gpu: Option<&Gpu>, colours: &[Option<Rgba>], label: &str) {
    let core = rt.core();
    let s = core.env.scale;
    let mut boxes: Vec<(usize, [f32; 4])> = Vec::new();
    for (i, n) in core.tree.nodes.iter().enumerate() {
        let Some(key) = n.key.as_deref() else { continue };
        let k = if let Some(k) = key.strip_prefix("fit") {
            k.parse::<usize>().unwrap()
        } else if let Some(k) = key.strip_prefix("fill") {
            (k.parse::<usize>().unwrap() + 1) % PICTURES
        } else {
            continue;
        };
        boxes.push((k, core.paint.drawn[i]));
    }
    for q in pictures(rt) {
        let (cx, cy) = ((q.rect[0] + q.rect[2] * 0.5) / s, (q.rect[1] + q.rect[3] * 0.5) / s);
        let inside: Vec<usize> = boxes
            .iter()
            .filter(|(_, d)| d[0] <= cx && cx <= d[0] + d[2] && d[1] <= cy && cy <= d[1] + d[3])
            .map(|&(k, _)| k)
            .collect();
        let &[k] = inside.as_slice() else {
            panic!("{label}: a picture at {:?} lies in the boxes of {inside:?}", q.rect);
        };
        let Some(want) = colours[k] else {
            panic!("{label}: picture {k} was cleared and is still drawn");
        };
        for got in sampled(rt, gpu, &q) {
            assert!(
                (0..4).all(|c| got[c].abs_diff(want[c]) <= 2),
                "{label}: picture {k} shows {got:?} not {want:?}, at {:?} of page {}",
                q.uv,
                q.params[0],
            );
        }
    }
}

/// Both draw the same pictures: the same texels, wherever each atlas holds them.
fn same_texels(a: (&Runtime<Pics>, Option<&Gpu>), b: (&Runtime<Pics>, Option<&Gpu>), label: &str) {
    let (pa, pb) = (pictures(a.0), pictures(b.0));
    assert_eq!(pa.len(), pb.len(), "{label}: picture count");
    for (n, (x, y)) in pa.iter().zip(&pb).enumerate() {
        assert_eq!((x.uv[2], x.uv[3]), (y.uv[2], y.uv[3]), "{label}: size of drawing {n} at {:?}", y.rect);
        assert_eq!(sampled(a.0, a.1, x), sampled(b.0, b.1, y), "{label}: texels of drawing {n} at {:?}", y.rect);
    }
}

fn walk_pictures(seed: u64, on_gpu: bool, steps: usize) {
    let mut rng = Rng::new(seed);
    let cache = ImageCache::new(std::sync::Arc::new(|| {}));
    let mut painted = 0u32;
    let mut colour = || -> Rgba {
        painted += 1;
        [painted as u8, ((painted >> 8) * 40) as u8, (painted as u8).wrapping_mul(37), 255]
    };
    let mut colours: Vec<Option<Rgba>> = Vec::new();
    let mut px: Vec<Pixels> = Vec::new();
    for _ in 0..PICTURES {
        let c = colour();
        colours.push(Some(c));
        px.push(Pixels::from_rgba(8, 8, solid(8, 8, c)));
    }
    let mut order: Vec<usize> = (0..PICTURES).collect();
    let lands = seed % 3 != 2;
    let mut three =
        Three::new(Pics { px: px.clone(), order: order.clone(), lands }, pics, (300.0, 260.0), SCALES[(seed % 5) as usize]);
    three.strict.set_paint_keep_strict(true);
    let mut gpus = [Gpu::default(), Gpu::default(), Gpu::default()];
    if on_gpu {
        three.each(|rt| rt.core_mut().images.set_backing(crate::pixels::Backing::Gpu));
    }
    three.frame(0.0);
    let (mut drawn, mut kept) = (0usize, 0usize);
    for step in 0..steps {
        let mut did = String::new();
        for _ in 0..1 + rng.below(3) {
            let k = rng.below(PICTURES);
            let op = rng.below(26);
            did.push_str(&format!(" {op}/{k}"));
            match op {
                0..=3 => {
                    let (w, h) = px[k].size();
                    if w > 0 {
                        let c = colour();
                        px[k].set(w, h, solid(w, h, c));
                        colours[k] = Some(c);
                    }
                }
                4..=7 => {
                    let (w, h) = SIZES[if rng.chance(70) { rng.below(5) } else { rng.below(8) }];
                    let c = colour();
                    if op == 7 {
                        let _ = px[k].replace(w, h, solid(w, h, c));
                    } else {
                        px[k].set(w, h, solid(w, h, c));
                    }
                    colours[k] = Some(c);
                }
                8 => {
                    px[k].set(0, 0, Vec::new());
                    colours[k] = None;
                }
                9 => {
                    let c = colour();
                    px[k] = Pixels::from_rgba(12, 12, solid(12, 12, c));
                    colours[k] = Some(c);
                    three.each(|rt| {
                        let new = px[k].clone();
                        rt.update(|s, _| s.px[k] = new);
                    });
                }
                10 | 11 => {
                    let (w, h) = SIZES[rng.below(6)];
                    let c = colour();
                    let before = px[k].signature();
                    cache.rgba_into(&px[k], w, h, solid(w, h, c));
                    for _ in 0..10_000 {
                        if px[k].signature() != before { break; }
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                    assert_ne!(px[k].signature(), before, "the mips arrive");
                    colours[k] = Some(c);
                }
                12..=18 => {
                    let dy = [-1.0_f32, 1.0, -3.0, 3.0, -7.5, 7.5, -36.0, 36.0, -180.0, 180.0][rng.below(10)];
                    three.each(|rt| rt.wheel(150.0, 120.0, dy));
                }
                19 => {
                    if order.len() > 9 && rng.chance(50) {
                        order.remove(rng.below(order.len()));
                    } else if let Some(missing) = (0..PICTURES).find(|k| !order.contains(k)) {
                        order.insert(rng.below(order.len() + 1), missing);
                    }
                    three.each(|rt| {
                        let new = order.clone();
                        rt.update(|s, _| s.order = new);
                    });
                }
                20 => {
                    let scale = SCALES[rng.below(5)];
                    three.each(|rt| rt.set_viewport((300.0, 260.0), scale));
                }
                21 => three.each(|rt| rt.core_mut().images.rest()),
                22 => {
                    // A lost device: what the textures held is gone.
                    three.each(|rt| rt.core_mut().images.invalidate());
                    for gpu in &mut gpus {
                        for (_, _, texture) in &mut gpu.0 { texture.fill(0x77); }
                    }
                }
                23 => {
                    // Another renderer, or an atlas started over.
                    if on_gpu {
                        gpus = [Gpu::default(), Gpu::default(), Gpu::default()];
                    } else {
                        three.each(|rt| { rt.core_mut().images.clear(); });
                    }
                }
                24 => three.each(|rt| rt.core_mut().drop_images()),
                _ => {
                    let key = format!("r{}", order[rng.below(order.len())]);
                    three.each(|rt| { let _ = rt.core_mut().prepare_subtree_capture(&key); });
                }
            }
        }
        let label = format!("seed {seed}, gpu {on_gpu}, step {step}:{did}");
        three.frame(DT);
        if on_gpu {
            for (rt, gpu) in [&mut three.strict, &mut three.copy, &mut three.fresh].into_iter().zip(&mut gpus) {
                gpu.upload(&mut rt.core_mut().images);
            }
        }
        let [strict_gpu, copy_gpu, fresh_gpu] = [0, 1, 2].map(|n| on_gpu.then_some(&gpus[n]));
        for (name, rt, gpu) in
            [("strict", &three.strict, strict_gpu), ("copy", &three.copy, copy_gpu), ("fresh", &three.fresh, fresh_gpu)]
        {
            drawn += pictures(rt).len();
            if lands { check_pictures(rt, gpu, &colours, &format!("{label}, {name}")); }
        }
        same_as(&three.copy, &three.fresh, &label, unplaced);
        same_texels((&three.copy, copy_gpu), (&three.fresh, fresh_gpu), &label);
        same_texels((&three.strict, strict_gpu), (&three.fresh, fresh_gpu), &label);
        kept = kept.max(three.copy.core().paint.keep.last_kept);
    }
    assert!(drawn > steps * 6, "seed {seed}: only {drawn} pictures in {steps} steps");
    println!("walk seed {seed} gpu {on_gpu}: {drawn} pictures, at most {kept} nodes copied");
    assert!(kept > 3, "seed {seed}: nothing was copied");
}

#[test]
fn probe_pictures_walk_cpu() {
    every_seed(0..seeds(24), |seed| walk_pictures(seed, false, 400));
}

#[test]
fn probe_pictures_walk_gpu() {
    every_seed(100..100 + seeds(24), |seed| walk_pictures(seed, true, 400));
}

/// A thread's last update is on screen in the first frame after it.
#[test]
fn probe_the_last_threaded_update_lands() {
    let sizes = [(16u32, 16u32), (8, 16), (32, 16), (64, 64)];
    let px = vec![Pixels::from_rgba(16, 16, solid(16, 16, [1, 1, 1, 255])), Pixels::from_rgba(16, 16, solid(16, 16, [2, 2, 2, 255]))];
    let view = |px: &Vec<Pixels>, _: &mut Cx<Vec<Pixels>>| {
        col()
            .child(el().size(64.0, 64.0).pixels_fit(&px[0], SurfaceFit::Fit))
            .child(el().size(40.0, 30.0).pixels(&px[0]))
            .child(el().size(20.0, 20.0).pixels_fit(&px[1], SurfaceFit::Fit))
    };
    let mut rt = Runtime::new(px.clone(), view, (200.0, 200.0), Env::new(true, 1.0));
    rt.core_mut().paint.keep.force_copy = true;
    rt.frame(0.0);
    for round in 0..400u32 {
        let (a, b) = (px[0].clone(), px[1].clone());
        let worker = std::thread::spawn(move || {
            for s in 0..12u32 {
                let (w, h) = sizes[((round + s) % 4) as usize];
                a.set(w, h, solid(w, h, [(s * 20) as u8, round as u8, 7, 255]));
                let _ = b.replace(16, 16, solid(16, 16, [round as u8, (s * 20) as u8, 9, 255]));
            }
        });
        while !worker.is_finished() { rt.frame(DT); }
        worker.join().expect("the worker ends");
        rt.frame(DT);
        let core = rt.core();
        let drawn: Vec<_> = core.instances.iter().filter(|q| q.params[1] == crate::render::KIND_IMAGE).collect();
        assert_eq!(drawn.len(), 3, "round {round}");
        let (w, h) = sizes[((round + 11) % 4) as usize];
        let wants = [([220, round as u8, 7, 255], (w, h)), ([220, round as u8, 7, 255], (w, h)), ([round as u8, 220, 9, 255], (16, 16))];
        for (q, (want, (w, h))) in drawn.into_iter().zip(wants) {
            let page = &core.images.pages[q.params[0] as usize];
            let o = (q.uv[1] as usize * page.width as usize + q.uv[0] as usize) * 4;
            assert_eq!(page.data[o..o + 4], want, "round {round}: an old picture");
            assert_eq!((q.uv[2], q.uv[3]), (w as f32, h as f32), "round {round}: an old size");
        }
    }
}

/// A wrapped picture whose tile starts at a fraction of a device pixel, scrolled.
#[test]
fn probe_wrapped_fraction_scrolls_without_alarm() {
    fn view(s: &Pixels, _: &mut Cx<Pixels>) -> El {
        let rows = (0..40).map(|i| {
            row().key(format!("r{i}")).w_full().h(28.0).child(
                el().size(40.0, 20.0).pixels_wrap(s, [2.2, 1.1, 8.0, 8.0], PixelsWrap::Repeat),
            )
        });
        col().w_full().h_full().child(col().key("list").w_full().h(600.0).scroll(ScrollSpec { stick_bottom: false }).children(rows))
    }
    let mut found = Vec::new();
    for scale in [1.0_f32, 2.0, 1.25, 1.5] {
        let icon = Pixels::from_rgba(8, 8, solid(8, 8, [9, 8, 7, 255]));
        let mut three = Three::new(icon, view, (300.0, 600.0), scale);
        three.frame(0.0);
        three.frame(DT);
        for step in 0..120 {
            three.each(|rt| rt.wheel(150.0, 120.0, -1.0));
            three.frame(DT);
            let alarms = three.strict.paint_keep_mismatches();
            if alarms > 0 {
                found.push(format!("scale {scale}: {alarms} alarms by step {step}"));
                break;
            }
        }
        let worst = three.copy.core().instances.iter().zip(&three.fresh.core().instances)
            .flat_map(|(a, b)| (0..4).map(move |k| (a.border[k] - b.border[k]).abs()))
            .fold(0.0_f32, f32::max);
        found.push(format!("scale {scale}: off by {worst} px at most"));
    }
    println!("wrapped: {found:?}");
    assert!(!found.iter().any(|f| f.contains("alarms")), "{found:?}");
}

// ---- Turned elements ----

#[derive(Clone)]
struct Turned {
    angle: f32,
    picture: Option<Pixels>,
}

/// A turned card with one thing in it: a picture, or a plain box.
fn turned(s: &Turned, _: &mut Cx<Turned>) -> El {
    let inner = el().key("inner").size(20.0, 20.0).hover(Color::BLACK).hover_motion(Anim::INSTANT, Anim::INSTANT);
    let inner = match &s.picture {
        Some(px) => inner.pixels(px),
        None => inner.fill(Color::WHITE),
    };
    let card = row()
        .key("card")
        .size(100.0, 40.0)
        .padding(5.0)
        .fill(grey(0.3))
        .rotate(s.angle)
        .rotate_motion(Curve::tween(0.4, Easing::LINEAR))
        .on_press(|_: &mut Turned| {})
        .child(inner);
    col()
        .w_full()
        .h_full()
        .padding(60.0)
        .items_start()
        .child(card)
        .child(el().key("spinner").size(12.0, 12.0).fill(Color::WHITE).looping(LoopSpec::rotation(1.0)))
}

fn turned_three(picture: bool, angle: f32) -> Three<Turned> {
    let picture = picture.then(|| Pixels::from_rgba(4, 4, solid(4, 4, [200, 90, 30, 255])));
    let mut three = Three::new(Turned { angle, picture }, turned, (240.0, 240.0), 1.0);
    three.frame(0.0);
    three.frame(DT);
    three
}

/// At rest in a turned card: the upright box it is hit by, and its hover.
fn check_turned_at_rest(picture: bool) {
    let mut three = turned_three(picture, 0.5);
    let i = at(&three.copy, "inner");
    let r = three.fresh.core().paint.drawn[i];
    let (x, y) = (r[0] + r[2] * 0.5, r[1] + r[3] * 0.5);
    let mut wrong = Vec::new();
    for f in 0..6 {
        three.frame(DT);
        let [a, b] = [&three.copy, &three.fresh].map(|rt| (rt.core().paint.unturned_drawn[i].0, rt.core().node_contains(i, x, y), rt.core().to_local(i, x, y)));
        if a != b { wrong.push(format!("frame {f}: box, contains, local {a:?} not {b:?}")); }
    }
    let mut lit = Vec::new();
    for f in 0..8 {
        three.each(|rt| rt.pointer_move(x + f as f32 * 0.1, y));
        three.frame(DT);
        let [a, b] = [&three.copy, &three.fresh].map(|rt| {
            rt.elements().iter().find(|e| e.key.as_deref() == Some("inner")).map(|e| e.hover).unwrap()
        });
        lit.push((a, b));
    }
    println!("turned at rest, picture {picture}: {wrong:?}; hover (copied, painted): {lit:?}");
    assert!(lit.iter().any(|l| l.1 == 1.0), "the pointer is over it: {lit:?}");
    assert!(wrong.is_empty() && lit.iter().all(|l| l.0 == l.1), "{wrong:?}; hover {lit:?}");
    assert_eq!(three.strict.paint_keep_mismatches(), 0);
}

/// While its card turns: where it is drawn.
fn check_turning(picture: bool) {
    let mut three = turned_three(picture, 0.2);
    three.each(|rt| rt.update(|s, _| s.angle = 1.2));
    let mut wrong = Vec::new();
    for f in 0..40 {
        three.frame(DT);
        let i = at(&three.copy, "inner");
        let [a, b] = [&three.copy, &three.fresh].map(|rt| rt.core().paint.drawn[i]);
        if a != b { wrong.push(format!("frame {f}: {a:?} not {b:?}")); }
    }
    println!("turning, picture {picture}: {} frames wrong, {:?}", wrong.len(), wrong.last());
    assert_eq!((wrong.first(), three.strict.paint_keep_mismatches()), (None, 0), "{} frames", wrong.len());
}

#[test]
fn probe_a_picture_at_rest_in_a_turned_card() { check_turned_at_rest(true); }

#[test]
fn probe_a_box_at_rest_in_a_turned_card() { check_turned_at_rest(false); }

#[test]
fn probe_a_picture_in_a_turning_card() { check_turning(true); }

#[test]
fn probe_a_box_in_a_turning_card() { check_turning(false); }

// ---- Hover groups ----

#[derive(Clone)]
struct Bar {
    icon: Pixels,
    rows: Vec<usize>,
    /// The list is in a hover group that stays put, shorter than the list when `short`.
    outer: bool,
    short: bool,
    sticky: bool,
    fades: bool,
    spins: bool,
    closed: Vec<usize>,
}

fn bar(s: &Bar, _: &mut Cx<Bar>) -> El {
    let fade = Curve::tween(0.15, Easing::LINEAR);
    let rows = s.rows.iter().map(|&i| {
        let button = row()
            .key(format!("x{i}"))
            .size(20.0, 20.0)
            .center()
            .group_opacity(0.0, 1.0)
            .hover_motion(Anim::INSTANT, Anim::INSTANT)
            .focusable(i % 2 == 0)
            .on_press(move |s: &mut Bar| s.closed.push(i))
            .help(format!("Close {i}"))
            .child(el().key(format!("g{i}")).size(12.0, 12.0).fill(grey(0.4)));
        let button = match i % 4 {
            0 => button.hover_group_pointer().hover(grey(0.07)),
            1 => button.hover(grey(0.07)),
            2 => button.hover_group(),
            _ => button,
        };
        let button = if s.fades { button.group_motion(fade, fade) } else { button.group_motion(Anim::INSTANT, Anim::INSTANT) };
        let line = row()
            .key(format!("row{i}"))
            .w_full()
            .h(28.0)
            .px(8.0)
            .gap(6.0)
            .center_y()
            .fill(grey(0.02))
            .hover(grey(0.04))
            .hover_motion(Anim::INSTANT, Anim::INSTANT)
            .child(el().size(16.0, 16.0).pixels(&s.icon))
            .on_drop_files(|_: &mut Bar, _, _| {})
            .child(text(format!("Item {i}")).font(TextStyle::new(12.0, 400.0)).color(Color::WHITE).grow(1.0))
            .child(if i % 3 == 0 { row().key(format!("holder{i}")).child(button) } else { button });
        let line = if i % 5 == 4 { line } else { line.hover_group() };
        let line = if i % 6 == 5 { line.clip_rounded(6.0) } else { line };
        if i % 7 == 3 {
            // A group in a group, with something of its own to show.
            let badge = el().key(format!("badge{i}")).size(8.0, 8.0).fill(Color::WHITE).group_opacity(0.0, 1.0);
            row().key(format!("wrap{i}")).w_full().hover_group().child(line).child(badge)
        } else {
            line
        }
    });
    let mut content = col().w_full().px(12.0);
    if s.sticky {
        content = content.child(row().key("head").w_full().h(24.0).fill(grey(0.1)).sticky_top(0.0).child(text("Head")));
    }
    let list = col()
        .key("list")
        .absolute(0.0, 0.0)
        .size(260.0, 300.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(content.children(rows));
    let card = col().key("card").size(260.0, if s.short { 160.0 } else { 300.0 }).child(list);
    let card = if s.outer { card.hover_group() } else { card };
    let page = col().size(300.0, 340.0).child(card);
    if s.spins {
        page.child(el().key("spinner").size(12.0, 12.0).fill(Color::WHITE).looping(LoopSpec::rotation(1.0)))
    } else {
        page
    }
}

fn walk_groups(seed: u64, steps: usize) {
    let mut rng = Rng::new(seed ^ 0xABCD);
    let state = Bar {
        icon: Pixels::from_rgba(8, 8, solid(8, 8, [120, 40, 200, 255])),
        rows: (0..30).collect(),
        outer: seed % 2 == 0,
        short: seed % 3 == 0,
        sticky: seed % 4 == 1,
        fades: seed % 5 == 2,
        spins: seed % 3 == 1,
        closed: Vec::new(),
    };
    let mut three = Three::new(state, bar, (300.0, 340.0), [1.0, 2.0, 1.5, 1.25][(seed % 4) as usize]);
    three.strict.set_paint_keep_strict(true);
    three.frame(0.0);
    let (mut kept, mut lit) = (0usize, 0usize);
    for step in 0..steps {
        let mut did = String::new();
        for _ in 0..1 + rng.below(2) {
            let op = rng.below(26);
            did.push_str(&format!(" {op}"));
            let (x, y) = (rng.below(300) as f32 + 0.5, rng.below(330) as f32 + 0.5);
            match op {
                0..=8 => {
                    let dy = [-1.0_f32, 1.0, -2.5, 2.5, -5.0, 5.0, -28.0, 28.0, -56.0, 0.5][rng.below(10)];
                    // Over the card, or over the part of the list below a short one, which hovers nothing.
                    let y = [120.0_f32, 250.0][rng.below(2)];
                    three.each(|rt| rt.wheel(130.0, y, dy));
                }
                9 | 10 => {
                    let dy = [-28.0_f32, 28.0][rng.below(2)];
                    three.each(|rt| rt.wheel_event(WheelEvent::new(0.0, dy).at(4.0, 150.0).notch(true)));
                }
                11..=14 => three.each(|rt| rt.pointer_move(x, y)),
                15 => three.each(|rt| rt.pointer_leave()),
                16 => three.each(|rt| {
                    rt.pointer_move(x, y);
                    rt.pointer_down(x, y);
                    rt.pointer_up(x, y);
                }),
                17 => three.each(|rt| rt.pointer_down(x, y)),
                18 => three.each(|rt| rt.pointer_up(x, y)),
                19 | 20 => three.each(|rt| rt.key(KeyEvent { key: Key::Tab, mods: Mods::default() })),
                21 => {
                    let which = rng.below(4);
                    three.each(|rt| {
                        rt.update(|s, _| match which {
                            0 => s.outer = !s.outer,
                            1 => s.short = !s.short,
                            2 => s.sticky = !s.sticky,
                            _ => s.fades = !s.fades,
                        })
                    });
                }
                22 => {
                    let gone = rng.below(20);
                    three.each(|rt| rt.update(|s, _| { if s.rows.len() > 24 { s.rows.remove(gone); } }));
                }
                23 => {
                    let scale = [1.0_f32, 2.0, 1.5, 1.25][rng.below(4)];
                    three.each(|rt| rt.set_viewport((300.0, 340.0), scale));
                }
                _ => {}
            }
        }
        let label = format!("groups seed {seed}, step {step}:{did}");
        three.frame(DT);
        same(&three.copy, &three.fresh, &label);
        let tools = |rt: &Runtime<Bar>| -> Vec<_> {
            rt.elements()
                .into_iter()
                .map(|e| (e.key, e.rect, e.visible, e.hover, e.press, e.opacity, e.focused, e.focus_visible))
                .collect()
        };
        if exact_scale(three.fresh.core().env.scale) {
            let (a, b) = (tools(&three.copy), tools(&three.fresh));
            assert_eq!(a.len(), b.len(), "{label}: elements");
            for (a, b) in a.iter().zip(&b) { assert_eq!(a, b, "{label}: what tools see"); }
            lit += b.iter().filter(|e| e.0.as_deref().is_some_and(|k| k.starts_with('x')) && e.5 > 0.0).count();
        }
        assert_eq!(three.copy.state.closed, three.fresh.state.closed, "{label}: presses");
        kept = kept.max(three.copy.core().paint.keep.last_kept);
    }
    println!("groups seed {seed}: at most {kept} nodes copied, buttons lit {lit} times, {} presses", three.fresh.state.closed.len());
    assert!(kept > 20, "seed {seed}: only {kept} nodes were copied");
}

#[test]
fn probe_hover_groups_walk() {
    every_seed(0..seeds(36), |seed| walk_groups(seed, 260));
}

#[path = "keep_probe_glyph_tests.rs"] mod glyphs;
#[path = "keep_probe_gap_tests.rs"] mod gaps;
