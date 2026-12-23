//! Layers that keep their picture: a target of its own isn't drawn again while it holds, byte for
//! byte, what the frame would draw into it. Opacity, clip, turn and place on screen belong to the
//! composite, written every frame, so they change over a kept picture.
//!
//! What a target's pixels come from, and what keeps a stale one from showing:
//! - the layer's instances, rect and blend, and what each layer inside does: its [`Picture`];
//! - glyph pages, outlines, globals, bind groups and pipelines: every picture is forgotten where
//!   one changes (`Layers::forget_pictures`);
//! - image pages: the pictures that sample one are (`Layers::forget_image_pictures`);
//! - video, effect slots, custom shaders, blurs, caches and GPU springs: never kept;
//! - an encoder dropped unsubmitted: its targets never got their pictures ([`Unsent`]);
//! - a submission wgpu refused: `prepare` forgets every picture once the device reports an error.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::plan::{Disposition, Layer};
use super::*;
use crate::render::upload::{BLOCK, same};

/// What a layer's target was last given to draw.
#[derive(Default)]
pub(super) struct Picture {
    /// The fields below describe the target's last planned pass.
    held: bool,
    /// An encode recorded that pass: until then the texture holds an older one.
    pub(super) drawn: AtomicBool,
    /// The last `prepare` found the texture already holds this frame's picture.
    kept: bool,
    rect: [f32; 4],
    blend: Blend,
    /// What each layer inside did and how it composited. Their instances say neither once the
    /// plan or a breaker has had its say.
    inner: Vec<(Disposition, Blend)>,
    instances: Vec<Instance>,
    /// One of the instances samples an image page.
    images: bool,
}

impl Picture {
    /// The target is drawn again, whatever its instances say.
    fn forget(&mut self) {
        self.held = false;
        self.kept = false;
        *self.drawn.get_mut() = false;
    }

    /// Keeps the target's texture if it was drawn from exactly this; else notes this, to be drawn.
    fn keep(&mut self, rect: [f32; 4], blend: Blend, inner: impl Iterator<Item = (Disposition, Blend)> + Clone,
        instances: &[Instance]) {
        // Lengths first: `same` compares two equally long lists. In blocks, so a layer that changed
        // near its start isn't read to its end.
        let unchanged = self.held && self.rect == rect && self.blend == blend && self.instances.len() == instances.len()
            && self.inner.iter().copied().eq(inner.clone())
            && self.instances.chunks(BLOCK).zip(instances.chunks(BLOCK)).all(|(a, b)| same(a, b));
        self.kept = unchanged && *self.drawn.get_mut();
        if unchanged { return; }
        self.held = true;
        *self.drawn.get_mut() = false;
        self.rect = rect;
        self.blend = blend;
        self.inner.clear();
        self.inner.extend(inner);
        self.instances.clear();
        self.instances.extend_from_slice(instances);
        self.images = instances.iter().any(|i| i.kind() == Some(Kind::Image));
    }
}

/// Rides an encoder that holds layer passes. Dropped unsubmitted, the encoder drops its callback
/// unrun, and the targets never got their pictures (`Staging::lost` watches the uploads the same
/// way).
struct Unsent {
    done: bool,
    lost: Arc<AtomicBool>,
}

impl Unsent {
    fn complete(&mut self) {
        self.done = true;
    }
}

impl Drop for Unsent {
    fn drop(&mut self) {
        if !self.done { self.lost.store(true, Ordering::Release); }
    }
}

impl Layers {
    /// Something any picture may draw from changed: every target is drawn again.
    pub(in crate::render) fn forget_pictures(&mut self) {
        for t in self.targets.iter_mut().flatten() { t.picture.forget(); }
    }

    /// An image page's texels or texture changed: the targets that sample one are drawn again.
    pub(in crate::render) fn forget_image_pictures(&mut self) {
        for t in self.targets.iter_mut().flatten() {
            if t.picture.images { t.picture.forget(); }
        }
    }

    /// Whether `encode_layers` draws into `t` this frame.
    pub(super) fn redraws(&self, t: &Target) -> bool {
        !t.picture.kept || self.lost_pass.load(Ordering::Acquire)
    }

    /// Watches `encoder`, which holds layer passes, in case it's never submitted.
    pub(super) fn watch_passes(&self, encoder: &mut wgpu::CommandEncoder) {
        let mut unsent = Unsent { done: false, lost: self.lost_pass.clone() };
        encoder.on_submitted_work_done(move || unsent.complete());
    }
}

/// Whether what draws before instance `at` draws inside layer `l`.
fn holds(l: Layer, at: u32) -> bool {
    at > l.begin && at <= l.end
}

impl Renderer {
    /// Finds the targets that already hold this frame's picture, and notes what the others are
    /// about to draw. Runs once the pools hold each layer's target.
    pub(super) fn keep_pictures(&mut self, instances: &[Instance]) {
        // An encoder with layer passes was dropped: any target may lack its picture.
        if self.layers.lost_pass.swap(false, Ordering::AcqRel) { self.layers.forget_pictures(); }
        for index in 0..self.layers.plan.len() {
            if self.layers.targets[index].is_none() { continue; }
            let source = self.picture_source(index, instances);
            let Layers { plan, planner, targets, .. } = &mut self.layers;
            let Some(target) = &mut targets[index] else { continue };
            let Some((rect, own)) = source else {
                target.picture.forget();
                continue;
            };
            let layer = plan[index];
            let inner = plan[index + 1..].iter().zip(&planner.dispositions[index + 1..])
                .take_while(|(l, _)| l.begin < layer.end)
                .map(|(l, &d)| (d, l.blend));
            target.picture.keep(rect, layer.blend, inner, own);
        }
    }

    /// The rect and instances layer `index`'s picture is made of; None for a layer whose pixels
    /// come from more than those, which every frame draws.
    fn picture_source<'a>(&self, index: usize, instances: &'a [Instance]) -> Option<([f32; 4], &'a [Instance])> {
        let Some(&Disposition::Render { rect, cache: None }) = self.layers.planner.dispositions.get(index) else {
            return None;
        };
        // GPU springs move instances through a buffer their bytes don't show.
        if self.springs.is_some() || !rect.iter().all(|v| v.is_finite()) { return None; }
        let outer = self.layers.plan[index];
        // Here or inside: a cache draws from its texture, a blur and a custom shader from their
        // own scratch, and a shader from its time.
        let more = |l: &Layer| l.cache.is_some() || l.blur != 0.0 || l.shader.is_some();
        if self.layers.plan[index..].iter().take_while(|l| l.begin < outer.end).any(more) { return None; }
        // Effect slots are the host's to paint, and video changes under the same instances
        // (`forget_surface_pictures` covers a list that comes after this `prepare`).
        if self.effects.iter().any(|&(at, _)| holds(outer, at)) { return None; }
        if self.surfaces.as_ref().is_some_and(|s| (0..s.len()).any(|i| holds(outer, s.before_instance(i)))) {
            return None;
        }
        Some((rect, instances.get(outer.begin as usize + 1..outer.end as usize)?))
    }

    /// Video lands in a layer's target from outside its instances: a surface list that comes after
    /// `prepare` forgets the pictures of the layers it draws in.
    pub(in crate::render) fn forget_surface_pictures(&mut self) {
        let Some(s) = &self.surfaces else { return };
        for (&l, t) in self.layers.plan.iter().zip(&mut self.layers.targets) {
            if let Some(t) = t && (0..s.len()).any(|i| holds(l, s.before_instance(i))) { t.picture.forget(); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plan or a breaker can change how an inner layer draws while no instance does.
    #[test]
    fn an_inner_layer_that_composites_another_way_is_drawn() {
        let mut picture = Picture::default();
        let instances = [Instance::end_layer()];
        let mut kept = |inner: (Disposition, Blend)| {
            picture.keep([0.0, 0.0, 8.0, 8.0], Blend::SourceOver, std::iter::once(inner), &instances);
            *picture.drawn.get_mut() = true;
            picture.kept
        };
        assert!(!kept((Disposition::Inline, Blend::SourceOver)));
        assert!(kept((Disposition::Inline, Blend::SourceOver)));
        assert!(!kept((Disposition::Inline, Blend::PlusLighter)));
        assert!(!kept((Disposition::Skip, Blend::PlusLighter)));
        assert!(kept((Disposition::Skip, Blend::PlusLighter)));
    }
}
