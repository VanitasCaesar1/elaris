// SPDX-License-Identifier: GPL-3.0-only

//! Liquid Glass for in-window panels on macOS. Glass in a window sits under everything Rune draws
//! there, so it can't blur the interface around a panel. This overlay is a child window over the
//! key window that draws a copy of the panel's layer, glass and all, so the system blurs the
//! window beneath like a popover. The window keeps the real layer, laid out but unpainted
//! (`El::unpainted`): typing, focus and clicks, which pass through the overlay, stay there.

use std::cell::RefCell;

use elaris_ui::{
    App, Cx, El, OverlayHandle, OverlayInput, OverlayOptions, OverlayPlacement, OverlaySpec,
};

use crate::app::AppState;

/// The layer the overlay draws, from the window that owns it. Overlays run on the main thread
/// with the windows, so the view reads it here; an `OverlayHandle::update` only redraws.
struct Layer {
    window: u64,
    el: El,
}

struct Host {
    handle: OverlayHandle<()>,
    /// The window it's showing over, and where.
    shown: Option<(u64, [f32; 4])>,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static LAYER: RefCell<Option<Layer>> = const { RefCell::new(None) };
}

pub(crate) fn install(app: &mut App<AppState>) {
    let spec = OverlaySpec::new("Elaris glass", (1.0, 1.0), view).options(OverlayOptions {
        input: OverlayInput::None,
        attach_to_key_window: true,
        ..OverlayOptions::default()
    });
    let handle = app.overlay(spec, ());
    HOST.replace(Some(Host {
        handle,
        shown: None,
    }));
}

fn view(_: &(), _: &mut Cx<()>) -> El {
    LAYER.with_borrow(|layer| {
        layer
            .as_ref()
            .map_or_else(elaris_ui::el, |layer| layer.el.clone())
    })
}

/// Hands the overlay `layer` to draw over `window`, the size of its content.
pub(crate) fn draw(window: u64, layer: El) {
    LAYER.replace(Some(Layer { window, el: layer }));
}

/// Drops `window`'s layer, if the overlay has it: its next poll hides the overlay.
pub(crate) fn clear(window: u64) {
    LAYER.with_borrow_mut(|layer| {
        if layer.as_ref().is_some_and(|layer| layer.window == window) {
            *layer = None;
        }
    });
}

/// Shows the layer the window last drew over its `frame` (global screen points), or hides it.
/// Returns whether anything changed.
pub(crate) fn poll(state: &AppState) -> bool {
    // Taken out while it's driven: showing it can draw and wake windows, whose polls come back here.
    let Some(mut host) = HOST.take() else {
        return false;
    };
    let changed = host.poll(state);
    HOST.replace(Some(host));
    changed
}

impl Host {
    fn poll(&mut self, state: &AppState) -> bool {
        let window = state.window_id;
        let layer = LAYER.with_borrow(|layer| layer.as_ref().map(|layer| layer.window));
        let frame = state.glass_mirror_frame.filter(|_| layer == Some(window));
        match (frame, self.shown) {
            (Some(frame), shown) => {
                if shown != Some((window, frame)) {
                    let [x, y, width, height] = frame;
                    self.handle.set_placement(Some(OverlayPlacement::Rect {
                        x,
                        y,
                        width,
                        height,
                    }));
                    self.handle.resize((width, height));
                }
                self.handle.update(|_, tx| tx.animated());
                if shown.is_none() {
                    self.handle.show();
                }
                self.shown = Some((window, frame));
                shown.is_none()
            }
            // Only the window it's showing over hides it.
            (None, Some((owner, _))) if owner == window => {
                self.shown = None;
                self.handle.hide();
                true
            }
            _ => false,
        }
    }
}
