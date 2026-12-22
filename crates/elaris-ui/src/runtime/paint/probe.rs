//! Scratch: counts what the last paint drew.
use super::*;

impl<S: 'static> Runtime<S> {
    /// Layers in the last paint, and the device pixels they cover in a window of `size` pixels.
    #[doc(hidden)]
    pub fn probe_layers(&self, size: (f32, f32)) -> (usize, u64) {
        let core = self.core();
        let layers = core.instances.iter().filter(|i| i.params[1] == crate::render::KIND_LAYER);
        layers.fold((0, 0), |(n, area), i| {
            let r = [i.rect[0].max(i.clip[0]).max(0.0), i.rect[1].max(i.clip[1]).max(0.0),
                (i.rect[0] + i.rect[2]).min(i.clip[2]).min(size.0), (i.rect[1] + i.rect[3]).min(i.clip[3]).min(size.1)];
            (n + 1, area + ((r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0)) as u64)
        })
    }
}
