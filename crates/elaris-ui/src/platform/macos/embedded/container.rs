use std::cell::OnceCell;

use elaris_ui_glass::{GlassStyle, Panel};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, rc::Retained, runtime::AnyObject,
};
use objc2_app_kit::NSView;
use objc2_foundation::{NSArray, NSPoint, NSRect};

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "ElarisEmbeddedGlassHost"]
    #[ivars = OnceCell<Retained<NSView>>]
    struct GlassHost;

    impl GlassHost {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool { true }

        #[unsafe(method_id(hitTest:))]
        fn hit(&self, point: NSPoint) -> Option<Retained<NSView>> {
            self.hit_content(point)
        }

        #[unsafe(method_id(accessibilityChildren))]
        fn children(&self) -> Option<Retained<NSArray>> {
            self.native_children()
        }

        #[unsafe(method_id(accessibilityChildrenInNavigationOrder))]
        fn ordered_children(&self) -> Option<Retained<NSArray>> { self.native_children() }

        #[unsafe(method_id(accessibilityHitTest:))]
        fn accessible_hit(&self, point: NSPoint) -> Option<Retained<AnyObject>> {
            self.native_accessibility_hit(point)
        }
    }
);

impl GlassHost {
    fn native_children(&self) -> Option<Retained<NSArray>> {
        if self.isHiddenOrHasHiddenAncestor() {
            return None;
        }
        let content = self.ivars().get()?;
        // SAFETY: The retained NSView supplies its unignored AppKit descendants.
        unsafe { msg_send![&**content, accessibilityChildren] }
    }

    fn native_accessibility_hit(&self, point: NSPoint) -> Option<Retained<AnyObject>> {
        let local = self.window()?.convertPointFromScreen(point);
        // SAFETY: The attached view and its parent are retained on the main thread.
        let parent = unsafe { self.superview()? };
        self.hit_content(parent.convertPoint_fromView(local, None))?;
        let content = self.ivars().get()?;
        // SAFETY: AppKit passes a screen point, unchanged through the view hierarchy.
        unsafe { msg_send![&**content, accessibilityHitTest: point] }
    }

    fn hit_content(&self, point: NSPoint) -> Option<Retained<NSView>> {
        if self.isHiddenOrHasHiddenAncestor() {
            return None;
        }
        let content = self.ivars().get()?;
        // SAFETY: Both views are retained on the main thread. hitTest: takes the
        // point in the receiver's superview, not in its own (possibly flipped) bounds.
        let local = unsafe { content.superview()?.convertPoint_fromView(point, self.superview().as_deref()) };
        content.hitTest(local).filter(|hit| !std::ptr::eq(&**hit, &**content))
    }
}

pub(super) fn panel(mtm: MainThreadMarker, style: GlassStyle) -> Option<Panel> {
    let this = mtm.alloc::<GlassHost>().set_ivars(OnceCell::new());
    // SAFETY: NSView's designated initializer on this main-thread allocation.
    let view: Retained<GlassHost> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
    let panel = Panel::new(mtm, style, view.clone().into_super())?;
    view.ivars().set(panel.content().retain()).ok()?;
    Some(panel)
}
