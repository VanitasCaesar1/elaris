//! A target keeps its picture only while a renderer that never drew anything else would draw the
//! same: each way it could go stale, checked against one.
use super::tests::{near, pixels, rect, rgba};
use super::*;
use crate::native_surface::{ByteFrame, ColorInfo, Format, NativeSurface, SurfaceDraw, SurfaceFit};
use crate::pixels::Pixels;
use crate::render::damaged::KeptDraw;
use crate::render::loss_latch::GpuLossLatch;
use crate::runtime::SubtreeCapture;

const SIZE: (u32, u32) = (32, 16);
const BOUNDS: [f32; 4] = [4.0, 4.0, 24.0, 8.0];
const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];

fn begin(bounds: [f32; 4], opacity: f32) -> Instance {
    Instance::begin_layer(bounds, NO_CLIP, LayerSpec { opacity, ..Default::default() })
}

/// A half-opaque group around `content`: a target of its own.
fn around(bounds: [f32; 4], content: Instance) -> Vec<Instance> {
    vec![begin(bounds, 0.5), content, Instance::end_layer()]
}

fn group(bounds: [f32; 4], color: [f32; 4]) -> Vec<Instance> {
    around(bounds, rect(bounds, color))
}

fn glyph(bounds: [f32; 4]) -> Instance {
    Instance { rect: bounds, fill: [1.0; 4], clip: NO_CLIP, params: [0.0, KIND_GLYPH, 0.0, 1.0], ..Instance::zeroed() }
}

/// The atlas page as a recycled glyph leaves it: other texels where `glyph` reads.
fn write_texels(atlas: &mut crate::text::Atlas, coverage: u8) {
    atlas.data.resize((ATLAS_SIZE * ATLAS_SIZE) as usize, 0);
    for row in 0..8 {
        atlas.data[row * ATLAS_SIZE as usize..][..8].fill(coverage);
    }
    atlas.dirty = Some((0, 8));
}

/// The pixel at `(x, y)` of a `SIZE` picture.
fn at(picture: &[u8], x: u32, y: u32) -> &[u8] {
    &picture[((y * SIZE.0 + x) * 4) as usize..][..4]
}

/// A window's texture that a damaged frame copies its kept one into.
struct Screen {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    readback: elaris_ui_staging::Readback,
}

struct Rig {
    gpu: Gpu,
    renderer: Renderer,
    target: Offscreen,
    atlas: crate::text::Atlas,
}

impl Rig {
    fn new() -> Option<Rig> {
        let gpu = Gpu::test_headless()?;
        let renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT_LINEAR);
        let target = Offscreen::with_format(&gpu.device, SIZE.0, SIZE.1, OFFSCREEN_FORMAT_LINEAR);
        Some(Rig { gpu, renderer, target, atlas: crate::text::Atlas::new() })
    }

    fn passes(&self) -> usize {
        self.renderer.layer_stats().extra_passes
    }

    /// Prepares `instances` and says how many layer passes the frame will draw.
    fn prepare(&mut self, instances: &[Instance]) -> usize {
        self.renderer.prepare(&self.gpu.device, &self.gpu.queue, &mut self.atlas, instances, SIZE);
        self.passes()
    }

    fn draw(&self) -> Vec<u8> {
        pixels(&self.gpu, &self.renderer, &self.target)
    }

    fn frame(&mut self, instances: &[Instance]) -> (usize, Vec<u8>) {
        let passes = self.prepare(instances);
        (passes, self.draw())
    }

    /// `instances` as a renderer that drew nothing before shows them.
    fn fresh(&mut self, instances: &[Instance]) -> Vec<u8> {
        let mut renderer = Renderer::new(&self.gpu.device, OFFSCREEN_FORMAT_LINEAR);
        renderer.prepare(&self.gpu.device, &self.gpu.queue, &mut self.atlas, instances, SIZE);
        pixels(&self.gpu, &renderer, &self.target)
    }

    fn encoder(&self) -> wgpu::CommandEncoder {
        self.gpu.device.create_command_encoder(&Default::default())
    }

    fn screen(&self) -> Screen {
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("layer reuse screen"),
            size: wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_FORMAT_LINEAR,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let readback = elaris_ui_staging::Readback::new(&self.gpu.device, "layer reuse screen", SIZE.0, SIZE.1, 4);
        Screen { texture, view, readback }
    }

    /// Redraws `rect` of the kept frame, which `prepare` has already seen.
    fn arm(&mut self, rect: [u32; 4]) {
        self.renderer.arm_damage(&self.gpu.device, &self.gpu.queue, &[rect], [0.0; 4], SIZE, OFFSCREEN_FORMAT_LINEAR, true);
    }

    /// Draws the armed frame, and says how much of it was redrawn.
    fn draw_armed(&mut self, screen: &Screen) -> (Vec<u8>, Result<KeptDraw, &'static str>) {
        let mut encoder = self.encoder();
        assert!(self.renderer.armed() && self.renderer.draw_armed(&mut encoder, &screen.view));
        let drawn = self.renderer.damage_drawn();
        screen.readback.copy_from(&mut encoder, &screen.texture);
        self.renderer.submit(&self.gpu.queue, encoder);
        (screen.readback.read(&self.gpu.device), drawn)
    }
}

#[test]
fn composite_changes_draw_over_a_kept_picture() {
    let Some(mut rig) = Rig::new() else { return };
    let mut frame = group(BOUNDS, RED);
    assert_eq!(rig.frame(&frame).0, 1);
    frame[0].fill[3] = 0.25;
    let (passes, kept) = rig.frame(&frame);
    assert_eq!(passes, 0, "opacity belongs to the composite");
    assert_eq!(kept, rig.fresh(&frame));
    frame[0] = frame[0].turned(0.3, [16.0, 8.0]);
    let (_, turned) = rig.frame(&frame);
    assert_eq!(turned, rig.fresh(&frame));
}

#[test]
fn moved_resized_reordered_and_returning_layers_match_a_fresh_renderer() {
    let Some(mut rig) = Rig::new() else { return };
    let (a, b) = (group([4.0, 4.0, 8.0, 8.0], RED), group([16.0, 4.0, 8.0, 8.0], GREEN));
    let wide = group([6.0, 4.0, 12.0, 8.0], RED);
    let frames = [
        [a.clone(), b.clone()].concat(),
        // Each into the other's place in the plan, then one alone in the first.
        [b.clone(), a.clone()].concat(),
        a,
        b,
        group([6.0, 4.0, 8.0, 8.0], RED),
        wide.clone(),
        Vec::new(),
        wide.clone(),
    ];
    for (n, frame) in frames.iter().enumerate() {
        let (_, kept) = rig.frame(frame);
        assert_eq!(kept, rig.fresh(frame), "frame {n}");
    }
    assert_eq!(rig.prepare(&wide), 0, "back in a target, it is kept again");
}

#[test]
fn a_parked_target_is_drawn_again() {
    let Some(mut rig) = Rig::new() else { return };
    let x = group(BOUNDS, RED);
    rig.frame(&x);
    rig.frame(&[]);
    assert_eq!(rig.prepare(&x), 1);
}

#[test]
fn a_prepare_nothing_encoded_is_drawn_by_the_next() {
    let Some(mut rig) = Rig::new() else { return };
    let (x, y) = (group(BOUNDS, RED), group(BOUNDS, GREEN));
    rig.frame(&x);
    assert_eq!(rig.prepare(&y), 1);
    assert_eq!(rig.prepare(&y), 1, "the target still holds the older picture");
    let drawn = rig.draw();
    assert_eq!(drawn, rig.fresh(&y));
}

#[test]
fn a_dropped_encoder_is_drawn_again() {
    let Some(mut rig) = Rig::new() else { return };
    let (x, y) = (group(BOUNDS, RED), group(BOUNDS, GREEN));
    rig.frame(&x);
    rig.prepare(&y);
    // The uploads land on their own, so only the layer passes go with the encoder (as where
    // uploads are written in place).
    rig.renderer.submit(&rig.gpu.queue, rig.encoder());
    let mut dropped = rig.encoder();
    rig.renderer.encode_layers(&mut dropped);
    // Drawn, as far as the next frame can tell, until the encoder goes.
    assert_eq!(rig.prepare(&y), 0);
    drop(dropped);
    assert_eq!(rig.passes(), 1);
    let drawn = rig.draw();
    assert_eq!(drawn, rig.fresh(&y));
    assert_eq!(rig.prepare(&y), 1, "the next frame forgets what the dropped encoder was to draw");
    rig.draw();
    assert_eq!(rig.prepare(&y), 0);
}

#[test]
fn new_texels_under_the_same_glyph_are_drawn() {
    let Some(mut rig) = Rig::new() else { return };
    let frame = around(BOUNDS, glyph([8.0, 4.0, 8.0, 8.0]));
    write_texels(&mut rig.atlas, 255);
    let (passes, first) = rig.frame(&frame);
    assert_eq!(passes, 1);
    near(at(&first, 10, 8), rgba([0.5; 4]));
    assert_eq!(rig.prepare(&frame), 0);
    write_texels(&mut rig.atlas, 64);
    let (passes, second) = rig.frame(&frame);
    assert_eq!(passes, 1);
    assert_ne!(first, second);
    write_texels(&mut rig.atlas, 64);
    assert_eq!(second, rig.fresh(&frame));
}

#[test]
fn an_image_replaced_after_prepare_is_drawn() {
    let Some(mut rig) = Rig::new() else { return };
    let mut images = ImageAtlas::default();
    let source = Pixels::new();
    source.set(2, 2, [0, 0, 255, 255].repeat(4));
    let placed = images.place(&source, [2.0, 2.0]).unwrap();
    rig.renderer.upload_images(&rig.gpu.device, &rig.gpu.queue, &mut images);
    let image = Instance {
        rect: [6.0, 5.0, 4.0, 4.0], fill: [0.0, 0.0, 0.0, 1.0], clip: NO_CLIP,
        params: [placed.page as f32, KIND_IMAGE, 0.0, 1.0], uv: placed.rect.map(|v| v as f32),
        ..Instance::zeroed()
    };
    let frame = around(BOUNDS, image);
    rig.frame(&frame);
    assert_eq!(rig.prepare(&frame), 0);
    source.set(2, 2, [0, 255, 0, 255].repeat(4));
    assert_eq!(images.place(&source, [2.0, 2.0]).unwrap().rect, placed.rect);
    rig.renderer.upload_images(&rig.gpu.device, &rig.gpu.queue, &mut images);
    assert_eq!(rig.passes(), 1);
    near(at(&rig.draw(), 7, 6), rgba([0.0, 0.5, 0.0, 0.5]));
    assert_eq!(rig.prepare(&frame), 1);
    rig.draw();
    assert_eq!(rig.prepare(&frame), 0);
    rig.renderer.clear_images();
    assert_eq!(rig.passes(), 1, "the page's texture is gone");
}

#[test]
fn blend_mode_and_fade_stops_are_drawn() {
    let Some(mut rig) = Rig::new() else { return };
    let x = group(BOUNDS, RED);
    rig.frame(&x);
    assert_eq!(rig.prepare(&x), 0);
    rig.renderer.set_srgb_blend(true);
    assert_eq!(rig.frame(&x).0, 1);
    rig.renderer.set_fade_stops([0.1, 0.9]);
    assert_eq!(rig.frame(&x).0, 1);
    assert_eq!(rig.prepare(&x), 0);
}

#[test]
fn a_layer_that_turns_additive_draws_its_contents_again() {
    let Some(mut rig) = Rig::new() else { return };
    let frame = |blend| {
        vec![
            Instance::begin_layer(BOUNDS, NO_CLIP, LayerSpec { opacity: 0.9, blend, ..Default::default() }),
            rect(BOUNDS, [0.5, 0.0, 0.0, 0.5]),
            begin(BOUNDS, 0.5),
            rect(BOUNDS, GREEN),
            Instance::end_layer(),
            Instance::end_layer(),
        ]
    };
    assert_eq!(rig.frame(&frame(Blend::SourceOver)).0, 2);
    // Only how the inner layer composites into the outer's target changes.
    let additive = frame(Blend::PlusLighter);
    let (passes, kept) = rig.frame(&additive);
    assert_eq!(passes, 1, "the inner layer's own picture stands");
    assert_eq!(kept, rig.fresh(&additive));
}

#[test]
fn a_change_inside_a_nested_layer_reaches_the_screen() {
    let Some(mut rig) = Rig::new() else { return };
    let frame = |color| {
        let mut frame = vec![begin(BOUNDS, 0.9), rect(BOUNDS, RED)];
        frame.extend(group([8.0, 5.0, 12.0, 6.0], color));
        frame.push(Instance::end_layer());
        frame
    };
    rig.frame(&frame(GREEN));
    let changed = frame([0.0, 0.0, 1.0, 1.0]);
    let (passes, kept) = rig.frame(&changed);
    assert_eq!(passes, 2);
    assert_eq!(kept, rig.fresh(&changed));
}

#[test]
fn a_layer_with_an_effect_slot_is_always_drawn() {
    let Some(mut rig) = Rig::new() else { return };
    let slot = Instance { rect: BOUNDS, clip: NO_CLIP, params: [0.0, KIND_EFFECT, 0.0, 1.0], ..Instance::zeroed() };
    let frame = around(BOUNDS, slot);
    for _ in 0..3 {
        assert_eq!(rig.frame(&frame).0, 1);
    }
}

#[test]
fn video_in_a_layer_is_drawn_every_frame() {
    let Some(mut rig) = Rig::new() else { return };
    let surface = NativeSurface::new();
    let push = |bgra: [u8; 4], id: u64| {
        let frame = ByteFrame { width: 8, height: 8, format: Format::Bgra, color: ColorInfo::default(),
            planes: [bgra.repeat(64), vec![]] };
        surface.push_bytes(frame, id).unwrap();
    };
    let draws = [SurfaceDraw {
        surface: surface.clone(), fit: SurfaceFit::Fill, before_instance: 2, rect: [8.0, 4.0, 8.0, 8.0],
        radii: [0.0; 4], clip: NO_CLIP, fade: [0; 4], opacity: 1.0,
    }];
    let x = group(BOUNDS, RED);
    push([255; 4], 1);
    let (_, without) = rig.frame(&x);
    assert_eq!(rig.prepare(&x), 0);
    // The list comes after the prepare that would have kept the picture.
    rig.renderer.prepare_surfaces(&rig.gpu.device, &rig.gpu.queue, &draws, SIZE);
    assert_eq!(rig.passes(), 1);
    let first = rig.draw();
    assert_ne!(at(&first, 10, 8), at(&without, 10, 8));
    push([0, 255, 0, 255], 2);
    // The renderer holds the list: the layer's instances are the same and its video isn't.
    assert_eq!(rig.prepare(&x), 1);
    rig.renderer.prepare_surfaces(&rig.gpu.device, &rig.gpu.queue, &draws, SIZE);
    let second = rig.draw();
    assert_ne!(at(&second, 10, 8), at(&first, 10, 8));
    // And on a frame that brings no list.
    rig.prepare(&x);
    rig.draw();
    assert_eq!(rig.prepare(&x), 1);
}

#[test]
fn springs_move_instances_inside_a_layer() {
    use crate::gpu::springs::{Node, Track};
    let Some(mut rig) = Rig::new() else { return };
    let node = |x: f32| Node { x: Track::constant(x), y: Track::constant(0.0), opacity: Track::constant(1.0) };
    let frame = [begin(BOUNDS, 0.5), rect([4.0, 4.0, 8.0, 8.0], RED), Instance::end_layer()];
    // The composite draws through node 0, the rect through node 1.
    rig.renderer = Renderer::with_springs(&rig.gpu.device, OFFSCREEN_FORMAT_LINEAR, &[node(0.0), node(0.0)], &[0, 1, 0]);
    let (_, still) = rig.frame(&frame);
    near(at(&still, 6, 8), rgba([0.5, 0.0, 0.0, 0.5]));
    rig.renderer.write_spring_node(&rig.gpu.queue, 1, &node(12.0));
    let (passes, moved) = rig.frame(&frame);
    assert_eq!(passes, 1);
    near(at(&moved, 6, 8), [0; 4]);
    near(at(&moved, 18, 8), rgba([0.5, 0.0, 0.0, 0.5]));
}

#[test]
fn a_partial_redraw_composites_a_kept_picture() {
    let Some(mut rig) = Rig::new() else { return };
    let screen = rig.screen();
    let frame = |over: f32, inside: [f32; 4]| {
        let mut frame = group(BOUNDS, inside);
        frame.push(rect([over, 6.0, 4.0, 4.0], GREEN));
        frame
    };
    // The passes planned, the whole kept frame and how much of it was redrawn.
    let partial = |rig: &mut Rig, instances: &[Instance], redraw: [u32; 4]| {
        let passes = rig.prepare(instances);
        rig.arm(redraw);
        let (picture, drawn) = rig.draw_armed(&screen);
        (passes, picture, drawn)
    };
    let (_, _, drawn) = partial(&mut rig, &frame(8.0, RED), [0, 0, SIZE.0, SIZE.1]);
    assert_eq!(drawn, Ok(KeptDraw::Whole));

    let moved = frame(12.0, RED);
    let (passes, kept, drawn) = partial(&mut rig, &moved, [8, 6, 8, 4]);
    assert_eq!((passes, drawn), (0, Ok(KeptDraw::Partial)));
    assert_eq!(kept, rig.fresh(&moved));

    let changed = frame(12.0, [0.0, 0.0, 1.0, 1.0]);
    let (passes, kept, drawn) = partial(&mut rig, &changed, [4, 4, 24, 8]);
    assert_eq!((passes, drawn), (1, Ok(KeptDraw::Partial)));
    assert_eq!(kept, rig.fresh(&changed));
}

#[test]
fn texels_that_change_on_a_loop_only_frame_are_drawn_by_the_next_full_one() {
    let Some(mut rig) = Rig::new() else { return };
    let screen = rig.screen();
    // The looping rect is far enough from the layer that its redraw never reaches it.
    let frame = |green: f32| {
        let bounds = [4.0, 4.0, 8.0, 8.0];
        let mut frame = around(bounds, glyph(bounds));
        frame.push(rect([22.0, 6.0, 4.0, 4.0], [0.0, green, 0.0, 1.0]));
        frame
    };
    write_texels(&mut rig.atlas, 255);
    rig.renderer.next_instances(1, None);
    rig.prepare(&frame(1.0));
    rig.arm([0, 0, SIZE.0, SIZE.1]);
    assert_eq!(rig.draw_armed(&screen).1, Ok(KeptDraw::Whole));

    write_texels(&mut rig.atlas, 64);
    let looped = frame(0.5);
    rig.renderer.next_instances(1, Some(vec![3]));
    rig.renderer.arm_cycle(&rig.gpu.device, &rig.gpu.queue, 1, &looped, &[3], [0.0; 4], SIZE, OFFSCREEN_FORMAT_LINEAR, true)
        .unwrap();
    assert!(rig.renderer.cycle_leaves_layers());
    rig.prepare(&looped);
    assert_eq!(rig.draw_armed(&screen).1, Ok(KeptDraw::Partial));

    let (passes, full) = rig.frame(&looped);
    assert_eq!(passes, 1);
    write_texels(&mut rig.atlas, 64);
    assert_eq!(full, rig.fresh(&looped));
}

#[test]
fn a_subtree_capture_leaves_no_picture_behind() {
    let Some(mut rig) = Rig::new() else { return };
    let live = group(BOUNDS, RED);
    rig.frame(&live);
    assert_eq!(rig.prepare(&live), 0);
    // It takes the live layer's slot, and changes none of the globals.
    let capture = SubtreeCapture {
        instances: group(BOUNDS, GREEN),
        size: SIZE,
        origin_px: [0.0; 2],
        srgb_blend: rig.renderer.srgb_blend(),
        fade_stops: rig.renderer.fade_stops(),
        font_smoothing: Default::default(),
        has_surfaces: false,
    };
    let format = rig.renderer.subtree_target_format(capture.srgb_blend);
    let mut images = ImageAtlas::default();
    rig.renderer.render_subtree_to_readback(&rig.gpu.device, &rig.gpu.queue, &mut images, &mut rig.atlas, &capture, format);
    let (passes, after) = rig.frame(&live);
    assert_eq!(passes, 1);
    assert_eq!(after, rig.fresh(&live));
}

#[test]
fn a_frame_wgpu_refuses_is_drawn_again() {
    let Some(mut rig) = Rig::new() else { return };
    // As on a window's device: the error is reported and the app carries on.
    rig.renderer.attach_gpu(&rig.gpu);
    rig.gpu.attach_terminal_latch(GpuLossLatch::new());
    let (x, y) = (group(BOUNDS, RED), group(BOUNDS, GREEN));
    rig.frame(&x);
    rig.prepare(&y);
    let mut refused = rig.encoder();
    rig.renderer.encode_layers(&mut refused);
    // Clearing a texture takes a feature the device wasn't asked for.
    refused.clear_texture(&rig.screen().texture, &Default::default());
    rig.renderer.submit(&rig.gpu.queue, refused);
    assert_eq!(rig.prepare(&y), 1);
    let drawn = rig.draw();
    assert_eq!(drawn, rig.fresh(&y));
    assert_eq!(rig.prepare(&y), 0, "one error, one redraw");
}
