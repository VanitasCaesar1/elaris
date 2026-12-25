//! An overlay presented in an AppKit `NSPopover` (`OverlayOptions::popover`).
//!
//! The overlay's panel keeps winit's view while hidden. Shown, the view moves into the
//! popover's view controller: AppKit draws the arrow, material and shadow, animates it in, out
//! and through size changes, and closes it on a click outside. The bridge points the source
//! window's readbacks at the popover's window meanwhile, and the hidden panel's frame follows
//! the view on screen, so pointer sampling, which measures from the panel, stays exact. Once
//! AppKit reports the popover closed the view returns to the panel.

#![allow(unsafe_code)]

mod lifetime;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSAutoresizingMaskOptions, NSPanel, NSPopover, NSPopoverBehavior,
    NSPopoverDelegate, NSScreen, NSView, NSViewController, NSWindow,
};
use objc2_foundation::{NSNotification, NSPoint, NSRect, NSRectEdge, NSSize};

use crate::{NativePopover, PopoverEdge, Waker};
use lifetime::{AfterClose, Phase};

struct Shared {
    panel: Retained<NSPanel>,
    source: Retained<NSWindow>,
    view: Retained<NSView>,
    popover: RefCell<Option<Retained<NSPopover>>>,
    host: RefCell<Option<Retained<NSWindow>>>,
    phase: Cell<Phase>,
    dismiss: Option<Rc<dyn Fn()>>,
    wake: Option<Waker>,
}

impl Shared {
    fn current(&self, notification: &NSNotification) -> bool {
        notification.object().is_some_and(|object| {
            self.popover.borrow().as_ref().is_some_and(|popover| Retained::as_ptr(&object) == Retained::as_ptr(popover).cast())
        })
    }

    fn detach(&self) {
        if let Some(popover) = self.popover.take() {
            popover.setDelegate(None);
            super::panel_bridge::set_host(&self.source, None);
            self.host.take();
            self.view.removeFromSuperview();
            self.panel.setContentView(Some(&self.view));
        }
    }

    fn closed(&self) {
        let (phase, action) = self.phase.get().closed();
        self.phase.set(phase);
        self.detach();
        match action {
            AfterClose::Dismiss => if let Some(dismiss) = &self.dismiss { dismiss(); },
            AfterClose::Reopen => if let Some(wake) = &self.wake { wake(); },
            AfterClose::Hide => {}
        }
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RunePopoverDelegate"]
    #[ivars = Shared]
    struct Delegate;

    // SAFETY: Delegate inherits NSObject's implementation.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: Both notification selectors have AppKit's signatures and run on the main thread.
    unsafe impl NSPopoverDelegate for Delegate {
        #[unsafe(method(popoverWillClose:))]
        fn will_close(&self, notification: &NSNotification) {
            let shared = self.ivars();
            if shared.current(notification) {
                shared.phase.set(shared.phase.get().will_close());
            }
        }

        #[unsafe(method(popoverDidClose:))]
        fn did_close(&self, notification: &NSNotification) {
            if self.ivars().current(notification) { self.ivars().closed(); }
        }
    }
);

pub(super) struct PopoverHost {
    delegate: Retained<Delegate>,
}

impl PopoverHost {
    pub(super) fn new(
        panel: &Retained<NSPanel>,
        source: &Retained<NSWindow>,
        view: &Retained<NSView>,
        wake: Option<Waker>,
        dismiss: Option<Rc<dyn Fn()>>,
    ) -> Self {
        let this = panel.mtm().alloc::<Delegate>().set_ivars(Shared {
            panel: panel.clone(),
            source: source.clone(),
            view: view.clone(),
            popover: RefCell::new(None),
            host: RefCell::new(None),
            phase: Cell::new(Phase::Hidden),
            dismiss,
            wake,
        });
        // SAFETY: NSObject's designated initializer on the newly allocated delegate.
        let delegate = unsafe { msg_send![super(this), init] };
        Self { delegate }
    }

    pub(super) fn shown(&self) -> bool { self.delegate.ivars().phase.get() == Phase::Visible }

    pub(super) fn closing(&self) -> bool {
        matches!(self.delegate.ivars().phase.get(), Phase::Closing(_))
    }

    pub(super) fn waiting_for_frame(&self) -> bool {
        self.delegate.ivars().phase.get() == Phase::WaitingForFrame
    }

    pub(super) fn needs_reveal(&self) -> bool {
        let phase = self.delegate.ivars().phase.get();
        phase.show() != phase
    }

    pub(super) fn request_show(&self) {
        let phase = &self.delegate.ivars().phase;
        phase.set(phase.get().show());
    }

    pub(super) fn present(&self, at: NativePopover, size: (f32, f32)) {
        let shared = self.delegate.ivars();
        if !self.waiting_for_frame() && !self.shown() { return; }
        let mtm = self.delegate.mtm();
        let Some((content, local)) = anchor_window(mtm, &shared.source, at.anchor, at.owner_window_number)
            .and_then(|(window, rect)| {
                let content = window.contentView()?;
                let local = content.convertRect_fromView(window.convertRectFromScreen(rect), None);
                Some((content, local))
            })
        else {
            self.failed();
            return;
        };
        let edge = NSRectEdge(native_edge(at.edge, content.isFlipped()));
        let size = NSSize::new(f64::from(size.0), f64::from(size.1));
        let popover = if self.waiting_for_frame() {
            let popover = NSPopover::new(mtm);
            let controller = NSViewController::new(mtm);
            let container = NSView::initWithFrame(mtm.alloc(), NSRect::new(NSPoint::ZERO, size));
            shared.panel.setContentView(None);
            shared.view.setFrame(container.bounds());
            shared.view.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
            container.addSubview(&shared.view);
            controller.setView(&container);
            popover.setContentViewController(Some(&controller));
            popover.setBehavior(NSPopoverBehavior::Transient);
            popover.setDelegate(Some(ProtocolObject::from_ref(&*self.delegate)));
            shared.popover.replace(Some(popover.clone()));
            shared.phase.set(Phase::Visible);
            popover
        } else {
            let Some(popover) = shared.popover.borrow().clone() else { return };
            popover
        };
        super::appearance::set_object_appearance(&popover, at.scheme);
        if popover.contentSize() != size { popover.setContentSize(size); }
        popover.showRelativeToRect_ofView_preferredEdge(local, &content, edge);
        if !self.shown() { return; }
        let Some(host) = shared.view.window().filter(|w| !std::ptr::eq(&**w, &**shared.panel)) else {
            self.failed();
            return;
        };
        host.setAcceptsMouseMovedEvents(true);
        super::panel_bridge::set_host(&shared.source, Some(&host));
        shared.host.replace(Some(host));
        self.follow_view();
    }

    fn failed(&self) {
        let shared = self.delegate.ivars();
        let popover = shared.popover.borrow().clone();
        shared.closed();
        if let Some(popover) = popover { popover.close(); }
    }

    pub(super) fn resize(&self, size: (f32, f32)) {
        if !self.shown() { return; }
        let size = NSSize::new(f64::from(size.0), f64::from(size.1));
        let Some(popover) = self.delegate.ivars().popover.borrow().clone() else { return };
        if popover.contentSize() != size { popover.setContentSize(size); }
        self.follow_view();
    }

    pub(super) fn close(&self) {
        let shared = self.delegate.ivars();
        let phase = shared.phase.get();
        shared.phase.set(phase.hide());
        if phase == Phase::Visible {
            let popover = shared.popover.borrow().clone();
            if let Some(popover) = popover { popover.close(); }
        }
    }

    pub(super) fn follow_view(&self) {
        if !self.shown() { return; }
        let shared = self.delegate.ivars();
        let view = &shared.view;
        let Some(host) = view.window() else { return };
        let rect = host.convertRectToScreen(view.convertRect_toView(view.bounds(), None));
        if shared.panel.frame() != rect {
            shared.source.setFrame_display(rect, false);
            shared.panel.setFrame_display(rect, false);
        }
    }
}

impl Drop for PopoverHost {
    fn drop(&mut self) {
        let shared = self.delegate.ivars();
        let popover = shared.popover.borrow().clone();
        shared.detach();
        if let Some(popover) = popover { popover.close(); }
    }
}

/// The frontmost ordinary window holding the anchor's centre, and the anchor in AppKit's
/// bottom-left screen space.
fn anchor_window(
    mtm: MainThreadMarker,
    source: &NSWindow,
    anchor: [f32; 4],
    owner_window_number: Option<u32>,
) -> Option<(Retained<NSWindow>, NSRect)> {
    let primary = NSScreen::screens(mtm).firstObject()?.frame();
    let top = primary.origin.y + primary.size.height;
    let rect = anchor_rect(anchor, top);
    let centre = NSPoint::new(
        rect.origin.x + rect.size.width / 2.0,
        rect.origin.y + rect.size.height / 2.0,
    );
    // SAFETY: `orderedWindows` returns the app's windows front to back, on the main thread.
    let windows: Retained<objc2_foundation::NSArray<NSWindow>> =
        unsafe { msg_send![&*NSApplication::sharedApplication(mtm), orderedWindows] };
    let contains_anchor = |window: &NSWindow| {
        let frame = window.frame();
        centre.x >= frame.origin.x
            && centre.x <= frame.origin.x + frame.size.width
            && centre.y >= frame.origin.y
            && centre.y <= frame.origin.y + frame.size.height
    };
    let window = windows.iter().find(|window| {
        // SAFETY: `window` is a live AppKit window and `windowNumber` is a read-only message.
        let number: i64 = unsafe { msg_send![&**window, windowNumber] };
        eligible_anchor_window(
            number,
            owner_window_number,
            window.isVisible(),
            std::ptr::eq(&**window, source),
            crate::platform::macos::is_panel_object(window),
            contains_anchor(window),
        )
    })?;
    Some((window, rect))
}

fn eligible_anchor_window(
    window_number: i64,
    owner_window_number: Option<u32>,
    visible: bool,
    is_source: bool,
    is_panel: bool,
    contains_anchor: bool,
) -> bool {
    visible
        && !is_source
        && !is_panel
        && contains_anchor
        && owner_window_number.is_none_or(|owner| window_number == i64::from(owner))
}

/// Converts Elaris's primary-display, top-left point coordinates into AppKit screen coordinates.
fn anchor_rect([x, y, width, height]: [f32; 4], primary_top: f64) -> NSRect {
    NSRect::new(
        NSPoint::new(f64::from(x), primary_top - f64::from(y + height)),
        NSSize::new(f64::from(width), f64::from(height)),
    )
}

/// `NSRectEdge` in the anchor view's own coordinates.
fn native_edge(edge: PopoverEdge, flipped: bool) -> usize {
    const MIN_X: usize = 0;
    const MIN_Y: usize = 1;
    const MAX_X: usize = 2;
    const MAX_Y: usize = 3;
    match (edge, flipped) {
        (PopoverEdge::Left, _) => MIN_X,
        (PopoverEdge::Right, _) => MAX_X,
        (PopoverEdge::Top, false) | (PopoverEdge::Bottom, true) => MAX_Y,
        (PopoverEdge::Top, true) | (PopoverEdge::Bottom, false) => MIN_Y,
    }
}

#[cfg(test)]
mod tests {
    use super::{anchor_rect, eligible_anchor_window, native_edge};
    use crate::PopoverEdge;

    #[test]
    fn anchor_conversion_preserves_global_origin_and_flips_y() {
        let rect = anchor_rect([120.0, 340.0, 24.0, 18.0], 900.0);

        assert_eq!(rect.origin.x, 120.0);
        assert_eq!(rect.origin.y, 542.0);
        assert_eq!(rect.size.width, 24.0);
        assert_eq!(rect.size.height, 18.0);
    }

    #[test]
    fn popover_edge_tracks_flipped_anchor_views() {
        assert_eq!(native_edge(PopoverEdge::Top, false), 3);
        assert_eq!(native_edge(PopoverEdge::Top, true), 1);
        assert_eq!(native_edge(PopoverEdge::Bottom, false), 1);
        assert_eq!(native_edge(PopoverEdge::Bottom, true), 3);
        assert_eq!(native_edge(PopoverEdge::Left, true), 0);
        assert_eq!(native_edge(PopoverEdge::Right, false), 2);
    }

    #[test]
    fn an_explicit_owner_never_falls_back_to_an_overlapping_window() {
        assert!(eligible_anchor_window(42, Some(42), true, false, false, true));
        assert!(!eligible_anchor_window(43, Some(42), true, false, false, true));
        assert!(!eligible_anchor_window(42, Some(42), false, false, false, true));
        assert!(!eligible_anchor_window(42, Some(42), true, false, false, false));
    }
}
