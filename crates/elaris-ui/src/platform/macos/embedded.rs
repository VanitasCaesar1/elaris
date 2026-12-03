//! A transparent drawable for a subtree of the owning AppKit window.

#![allow(unsafe_code)]

use std::{collections::{HashMap, HashSet}, sync::{Arc, Mutex}};
#[cfg(feature = "native-swiftui")]
use std::ffi::{CString, c_void};

use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_app_kit::NSBezelStyle;
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize, NSString};

use crate::render::{Gpu, Renderer};
use crate::runtime::{RuntimeCore, Waker};

#[derive(Default)]
pub(crate) struct Hosts {
    by_key: HashMap<&'static str, Embedded>,
    native_by_key: HashMap<String, NativeButtonHost>,
    native_actions: Arc<Mutex<Vec<String>>>,
}

struct NativeButtonHost {
    button: Retained<AnyObject>,
    _target: Option<Retained<NativeButtonTarget>>,
    #[cfg(feature = "native-swiftui")]
    callback: Option<Box<NativeActionContext>>,
    #[cfg(feature = "native-swiftui")]
    kind: crate::native_view::ControlKind,
    label: String,
    symbol: Option<String>,
    tooltip: Option<String>,
    accessibility_label: Option<String>,
    style: crate::native_view::NativeStyle,
    size: crate::native_view::NativeControlSize,
    selected: bool,
    enabled: bool,
    visible: bool,
    frame: Option<NSRect>,
}

impl Drop for NativeButtonHost {
    fn drop(&mut self) {
        #[cfg(feature = "native-swiftui")]
        if self.kind == crate::native_view::ControlKind::SwiftUi {
            // SAFETY: clear Swift's closure before releasing the callback context; teardown runs
            // synchronously on AppKit's main thread.
            unsafe {
                elaris_swiftui_button_update(Retained::as_ptr(&self.button).cast_mut().cast(), c"".as_ptr(), std::ptr::null(), false, None, std::ptr::null_mut());
                let _: () = msg_send![&*self.button, removeFromSuperview];
            }
            return;
        }
        // SAFETY: this host owns the live AppKit button and target on the main thread.
        unsafe {
            let _: () = msg_send![&*self.button, setTarget: std::ptr::null::<AnyObject>()];
            let _: () = msg_send![&*self.button, setAction: None::<objc2::runtime::Sel>];
            let _: () = msg_send![&*self.button, removeFromSuperview];
        }
    }
}

impl NativeButtonHost {
    fn new(
        parent: &objc2_app_kit::NSView,
        key: &str,
        declaration: &crate::native_view::Declaration,
        actions: Arc<Mutex<Vec<String>>>,
        wake: Waker,
    ) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        #[cfg(feature = "native-swiftui")]
        if declaration.control == crate::native_view::ControlKind::SwiftUi {
            let callback = Box::new(NativeActionContext { key: declaration.key.clone(), actions, wake });
            let title = CString::new(declaration.label.as_str()).ok()?;
            let symbol = declaration.symbol.as_deref().map(CString::new).transpose().ok()?;
            // SAFETY: the context remains boxed until Drop clears Swift's callback. Creation and
            // destruction both run on AppKit's main thread.
            let host = std::ptr::NonNull::new(unsafe { elaris_swiftui_button_create(title.as_ptr(), symbol.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()), true, Some(native_swiftui_pressed), (&*callback as *const NativeActionContext).cast_mut().cast()) })?;
            // SAFETY: the bridge returns one retained NSHostingView owned by this host.
            let view = unsafe { Retained::from_raw(host.as_ptr().cast::<AnyObject>()) }?;
            // SAFETY: the view and parent are live AppKit objects on the window's main thread.
            unsafe { let _: () = msg_send![parent, addSubview: &*view, positioned: 1isize, relativeTo: std::ptr::null::<AnyObject>()]; }
            return Some(Self { button: view, _target: None, callback: Some(callback), kind: declaration.control, label: declaration.label.clone(), symbol: declaration.symbol.clone(), tooltip: None, accessibility_label: None, style: declaration.style, size: declaration.size, selected: declaration.selected, enabled: true, visible: true, frame: None });
        }
        // SAFETY: the target class uses a valid `NativeButtonIvars` payload and is initialized on
        // AppKit's main thread.
        let target: Retained<NativeButtonTarget> = unsafe {
            msg_send![super(mtm.alloc().set_ivars(NativeButtonIvars { key: key.to_owned(), actions, wake })), init]
        };
        let button_class = AnyClass::get(c"NSButton")?;
        // SAFETY: NSButton's `new` initializer returns an owned AppKit object.
        let button: Retained<AnyObject> = unsafe { msg_send![button_class, new] };
        let title_obj = NSString::from_str(&declaration.label);
        let bezel_style = native_button_bezel_style(declaration.style, AnyClass::get(c"NSGlassEffectView").is_some());
        let image = declaration.symbol.as_deref().and_then(native_symbol_image);
        // SAFETY: AppKit objects are created and attached on the window's main thread. The host
        // retains the target for as long as the button can send its action.
        unsafe {
            let _: () = msg_send![&*button, setTitle: &*title_obj];
            let _: () = msg_send![&*button, setBezelStyle: bezel_style];
            if declaration.style == crate::native_view::NativeStyle::Toggle { let _: () = msg_send![&*button, setButtonType: 2isize]; }
            if let Some(image) = image.as_ref() { let _: () = msg_send![&*button, setImage: &**image]; }
            apply_button_properties(&button, declaration);
            let _: () = msg_send![&*button, setWantsLayer: true];
            let button_layer: Retained<AnyObject> = msg_send![&*button, layer];
            let _: () = msg_send![&*button_layer, setZPosition: 3.0f64];
            let _: () = msg_send![&*button, setTarget: &*target];
            let _: () = msg_send![&*button, setAction: sel!(elarisNativeButtonPressed:)];
            let _: () = msg_send![parent, addSubview: &*button, positioned: 1isize, relativeTo: std::ptr::null::<AnyObject>()];
        }
        Some(Self { button, _target: Some(target), #[cfg(feature = "native-swiftui")] callback: None, #[cfg(feature = "native-swiftui")] kind: declaration.control, label: declaration.label.clone(), symbol: declaration.symbol.clone(), tooltip: declaration.tooltip.clone(), accessibility_label: declaration.accessibility_label.clone(), style: declaration.style, size: declaration.size, selected: declaration.selected, enabled: declaration.enabled, visible: true, frame: None })
    }
}

fn native_button_bezel_style(style: crate::native_view::NativeStyle, glass_available: bool) -> NSBezelStyle {
    if glass_available && matches!(style, crate::native_view::NativeStyle::Glass | crate::native_view::NativeStyle::ProminentGlass) { NSBezelStyle::Glass }
    else { NSBezelStyle::Push }
}

fn native_symbol_image(name: &str) -> Option<Retained<AnyObject>> {
    let name = NSString::from_str(name);
    let class = AnyClass::get(c"NSImage")?;
    // Public AppKit system-symbol lookup; a missing symbol deliberately leaves the text/fallback label intact.
    unsafe { msg_send![class, imageWithSystemSymbolName: &*name, accessibilityDescription: std::ptr::null::<NSString>()] }
}

fn apply_button_properties(button: &AnyObject, declaration: &crate::native_view::Declaration) {
    let tooltip = declaration.tooltip.as_deref().map(NSString::from_str);
    let accessibility = declaration.accessibility_label.as_deref().map(NSString::from_str);
    let control_size = match declaration.size { crate::native_view::NativeControlSize::Mini => 0isize, crate::native_view::NativeControlSize::Small => 1, crate::native_view::NativeControlSize::Regular => 2, crate::native_view::NativeControlSize::Large => 3 };
    unsafe {
        let _: () = msg_send![button, setEnabled: declaration.enabled];
        let _: () = msg_send![button, setState: if declaration.selected { 1isize } else { 0isize }];
        let _: () = msg_send![button, setControlSize: control_size];
        let _: () = msg_send![button, setToolTip: tooltip.as_deref()];
        let _: () = msg_send![button, setAccessibilityLabel: accessibility.as_deref()];
        if declaration.style == crate::native_view::NativeStyle::ProminentGlass { let _: () = msg_send![button, setKeyEquivalent: &*NSString::from_str("\r")]; }
    }
}

#[cfg(feature = "native-swiftui")]
struct NativeActionContext {
    key: String,
    actions: Arc<Mutex<Vec<String>>>,
    wake: Waker,
}

#[cfg(feature = "native-swiftui")]
unsafe extern "C" fn native_swiftui_pressed(context: *mut c_void) {
    if context.is_null() { return; }
    // SAFETY: Swift only calls this with the boxed context supplied at creation. Drop clears the
    // callback synchronously before the box is released.
    let context = unsafe { &*context.cast::<NativeActionContext>() };
    context.actions.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(context.key.clone());
    (context.wake)();
}

#[cfg(feature = "native-swiftui")]
unsafe extern "C" {
    fn elaris_swiftui_button_create(title: *const std::ffi::c_char, symbol: *const std::ffi::c_char, enabled: bool, action: Option<unsafe extern "C" fn(*mut c_void)>, context: *mut c_void) -> *mut c_void;
    fn elaris_swiftui_button_update(host: *mut c_void, title: *const std::ffi::c_char, symbol: *const std::ffi::c_char, enabled: bool, action: Option<unsafe extern "C" fn(*mut c_void)>, context: *mut c_void);
}

struct NativeButtonIvars {
    key: String,
    actions: Arc<Mutex<Vec<String>>>,
    wake: Waker,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ElarisNativeButtonTarget"]
    #[ivars = NativeButtonIvars]
    struct NativeButtonTarget;

    impl NativeButtonTarget {
        #[unsafe(method(elarisNativeButtonPressed:))]
        fn pressed(&self, _sender: Option<&AnyObject>) {
            let ivars = self.ivars();
            ivars.actions.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(ivars.key.clone());
            (ivars.wake)();
        }
    }
);

#[cfg(test)]
mod native_button_tests {
    use super::*;

    #[test]
    fn native_button_uses_liquid_glass_when_appkit_supports_it() {
        assert_eq!(native_button_bezel_style(crate::native_view::NativeStyle::Glass, true), NSBezelStyle::Glass);
    }

    #[test]
    fn native_button_keeps_standard_bezel_on_older_macos() {
        assert_eq!(native_button_bezel_style(crate::native_view::NativeStyle::Glass, false), NSBezelStyle::Push);
    }
}

struct Embedded {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    container: Retained<AnyObject>,
    layer: Retained<AnyObject>,
    device: crate::compose::DeviceKey,
    srgb: bool,
    geometry: Option<(NSRect, f64, u32, usize)>,
    pending: Option<(wgpu::SurfaceTexture, crate::runtime::SubtreeCapture)>,
}

impl Drop for Embedded {
    fn drop(&mut self) {
        // SAFETY: the window host owns this view on the AppKit main thread.
        unsafe { let _: () = msg_send![&*self.container, removeFromSuperview]; }
    }
}

impl Embedded {
    fn new(window: &winit::window::Window, gpu: &Gpu, device: crate::compose::DeviceKey, size: (u32, u32), srgb: bool) -> Option<Self> {
        let parent = super::content_view(window)?;
        let host_class = crate::system_material::macos::host_class()?;
        let glass = AnyClass::get(c"NSGlassEffectView");
        // SAFETY: all AppKit objects are created and used on the window event thread. The
        // wrapper opts out of hit testing so the existing winit view handles input and IME.
        let (container, layer): (Retained<AnyObject>, Retained<AnyObject>) = unsafe {
            let container: Retained<AnyObject> = msg_send![host_class, new];
            let effect: Retained<AnyObject> = msg_send![glass.or_else(|| AnyClass::get(c"NSVisualEffectView"))?, new];
            let content: Retained<AnyObject> = msg_send![AnyClass::get(c"NSView")?, new];
            let layer: Retained<AnyObject> = msg_send![AnyClass::get(c"CAMetalLayer")?, new];
            let _: () = msg_send![&*layer, setOpaque: false];
            let _: () = msg_send![&*content, setLayer: &*layer];
            let _: () = msg_send![&*content, setWantsLayer: true];
            if glass.is_some() {
                let _: () = msg_send![&*effect, setContentView: &*content];
            } else {
                let _: () = msg_send![&*effect, setBlendingMode: 1isize]; // WithinWindow
                let _: () = msg_send![&*effect, setMaterial: 6isize]; // Popover
                let _: () = msg_send![&*effect, addSubview: &*content];
            }
            // Width and height sizable, relative to the enclosing view.
            let _: () = msg_send![&*content, setAutoresizingMask: 18usize];
            let _: () = msg_send![&*effect, setAutoresizingMask: 18usize];
            let _: () = msg_send![&*container, setWantsLayer: true];
            let backing: Retained<AnyObject> = msg_send![&*container, layer];
            // The window material host puts the main Metal layer at z = 1.
            let _: () = msg_send![&*backing, setZPosition: 2.0f64];
            let _: () = msg_send![&*container, addSubview: &*effect];
            (container, layer)
        };
        // SAFETY: the retained layer outlives the surface (field drop order) and is used on
        // the window thread.
        let surface = unsafe {
            gpu.instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(
                Retained::as_ptr(&layer).cast_mut().cast(),
            )).ok()?
        };
        let (mut config, alpha) = crate::window::surface_config(&surface, &gpu.adapter, size, srgb, false)?;
        config.alpha_mode = alpha?;
        crate::window::configure(&surface, gpu, &config).ok()?;
        // SAFETY: addSubview:positioned:relativeTo: accepts NSWindowAbove and nil.
        unsafe {
            let _: () = msg_send![&*parent, addSubview: &*container, positioned: 1isize, relativeTo: std::ptr::null::<AnyObject>()];
        }
        Some(Self { surface, config, container, layer, device, srgb, geometry: None, pending: None })
    }
}

impl Hosts {
    pub(crate) fn is_empty(&self) -> bool {
        self.by_key.is_empty() && self.native_by_key.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.by_key.clear();
        self.native_by_key.clear();
        self.native_actions.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clear();
    }

    pub(crate) fn take_native_actions(&self) -> Vec<String> {
        std::mem::take(&mut *self.native_actions.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    pub(crate) fn prepare(
        &mut self,
        window: &winit::window::Window,
        gpu: &Gpu,
        renderer: &mut Renderer,
        rt: &mut RuntimeCore,
        wake: Waker,
    ) {
        self.prepare_native_views(window, rt, wake);
        if rt.native_glass().is_empty() || gpu.is_lost() {
            self.by_key.clear();
            rt.repaint_hosted_glass(Vec::new());
            return;
        }
        let declarations = rt.native_glass().to_vec();
        let mut ready = Vec::with_capacity(declarations.len());
        let mut seen = HashSet::with_capacity(declarations.len());
        for (order, (key, radius)) in declarations.into_iter().enumerate() {
            if !seen.insert(key) { continue; }
            let Some(node) = rt.native_glass_node(key) else { continue };
            if self.prepare_draw(key, radius, order, window, gpu, renderer, rt) {
                ready.push((key, node));
            }
        }

        // Failed and unmounted hosts release their swapchains and remove their views before
        // the parent drawable is encoded. Its normal paint pass covers all of those subtrees.
        self.by_key.retain(|key, _| ready.iter().any(|(active, _)| active == key));
        rt.repaint_hosted_glass(ready.into_iter().map(|(_, node)| node).collect());
    }

    fn prepare_native_views(&mut self, window: &winit::window::Window, rt: &mut RuntimeCore, wake: Waker) {
        let mut seen = HashSet::with_capacity(rt.native_views().len());
        let mut declared = HashSet::with_capacity(rt.native_views().len());
        let mut hosted = Vec::new();
        let Some(parent) = super::content_view(window) else {
            self.native_by_key.clear();
            rt.repaint_hosted_native_views(Vec::new());
            return;
        };
        let bounds = parent.bounds();
        let flipped = parent.isFlipped();
        for declaration in rt.native_views() {
            if !declared.insert(declaration.key.as_str()) { continue; }
            if rt.native_view_node(&declaration.key).is_none() { continue; }
            seen.insert(declaration.key.as_str());
            let visible = rt.native_view_visible(&declaration.key);
            let mut rect = rt.native_view_rect(&declaration.key).unwrap_or([0.0; 4]);
            if let Some(width) = declaration.width { rect[2] = width; }
            if let Some(height) = declaration.height { rect[3] = height; }
            #[cfg(feature = "native-swiftui")]
            if self.native_by_key.get(&declaration.key).is_some_and(|host| host.kind != declaration.control) {
                self.native_by_key.remove(&declaration.key);
            }
            if !self.native_by_key.contains_key(&declaration.key) {
                if !visible || rect[2] <= 0.0 || rect[3] <= 0.0 { continue; }
                let Some(host) = NativeButtonHost::new(&parent, &declaration.key, declaration, Arc::clone(&self.native_actions), wake.clone()) else { continue };
                self.native_by_key.insert(declaration.key.clone(), host);
            }
            let Some(host) = self.native_by_key.get_mut(&declaration.key) else { continue };
            if host.visible != visible {
                // SAFETY: the retained button is live and AppKit is on its main thread.
                unsafe { let _: () = msg_send![&*host.button, setHidden: !visible]; }
                host.visible = visible;
            }
            if !visible || rect[2] <= 0.0 || rect[3] <= 0.0 { continue; }
            let enabled = rt.native_view_enabled(&declaration.key) && declaration.enabled;
            let changed = host.label != declaration.label || host.enabled != enabled || host.symbol != declaration.symbol || host.tooltip != declaration.tooltip || host.accessibility_label != declaration.accessibility_label || host.style != declaration.style || host.size != declaration.size || host.selected != declaration.selected;
            if changed {
                #[cfg(feature = "native-swiftui")]
                if declaration.control == crate::native_view::ControlKind::SwiftUi {
                    if let (Ok(title), Ok(symbol)) = (CString::new(declaration.label.as_str()), declaration.symbol.as_deref().map(CString::new).transpose()) {
                        let context = host.callback.as_deref_mut().map_or(std::ptr::null_mut(), |value| (value as *mut NativeActionContext).cast());
                        // SAFETY: the view and callback context are owned by this main-thread host.
                        unsafe { elaris_swiftui_button_update(Retained::as_ptr(&host.button).cast_mut().cast(), title.as_ptr(), symbol.as_ref().map_or(std::ptr::null(), |value| value.as_ptr()), enabled, Some(native_swiftui_pressed), context); }
                    }
                } else {
                    update_appkit_button(&host.button, declaration);
                }
                #[cfg(not(feature = "native-swiftui"))]
                update_appkit_button(&host.button, declaration);
                host.label.clone_from(&declaration.label);
                #[cfg(feature = "native-swiftui")]
                host.symbol.clone_from(&declaration.symbol);
                host.enabled = enabled;
                host.tooltip.clone_from(&declaration.tooltip);
                host.accessibility_label.clone_from(&declaration.accessibility_label);
                host.style = declaration.style;
                host.size = declaration.size;
                host.selected = declaration.selected;
                #[cfg(not(feature = "native-swiftui"))]
                host.symbol.clone_from(&declaration.symbol);
            }
            let frame = frame_for_rect(bounds, flipped, rect);
            if host.frame != Some(frame) {
                // SAFETY: the retained button is a live child of this content view.
                unsafe { let _: () = msg_send![&*host.button, setFrame: frame]; }
                host.frame = Some(frame);
            }
            hosted.extend(rt.native_view_subtree(&declaration.key));
        }
        self.native_by_key.retain(|key, _| seen.contains(key.as_str()));
        self.native_actions.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain(|key| self.native_by_key.contains_key(key));
        rt.repaint_hosted_native_views(hosted);
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_draw(
        &mut self,
        key: &'static str,
        radius: u32,
        order: usize,
        window: &winit::window::Window,
        gpu: &Gpu,
        renderer: &mut Renderer,
        rt: &mut RuntimeCore,
    ) -> bool {
        if gpu.is_lost() { return false; }
        let Ok(capture) = rt.prepare_subtree_capture(key) else { return false };
        if capture.has_surfaces || capture.size.0.max(capture.size.1) > gpu.device.limits().max_texture_dimension_2d {
            return false;
        }
        let device = renderer.device_key();
        if self.by_key.get(key).is_some_and(|host| host.device != device || host.srgb != capture.srgb_blend) {
            self.by_key.remove(key);
        }
        let host = match self.by_key.entry(key) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let Some(host) = Embedded::new(window, gpu, device, capture.size, capture.srgb_blend) else { return false };
                entry.insert(host)
            }
        };
        let scale = window.scale_factor();
        let Some(parent) = super::content_view(window) else { return false };
        let frame = frame_in_parent(parent.bounds(), parent.isFlipped(), capture.origin_px, capture.size, scale);
        let geometry = (frame, scale, radius, order);
        if host.geometry != Some(geometry) {
            // SAFETY: the host owns these live AppKit objects on the main thread.
            unsafe {
                let _: () = msg_send![&*host.container, setFrame: frame];
                let _: () = msg_send![&*host.layer, setContentsScale: scale];
                let backing: Retained<AnyObject> = msg_send![&*host.container, layer];
                let _: () = msg_send![&*backing, setZPosition: 2.0 + order as f64];
                let views: Retained<objc2_foundation::NSArray<AnyObject>> = msg_send![&*host.container, subviews];
                if let Some(effect) = views.firstObject()
                    && let Some(glass) = AnyClass::get(c"NSGlassEffectView")
                    && msg_send![&*effect, isKindOfClass: glass]
                {
                    let _: () = msg_send![&*effect, setCornerRadius: f64::from(radius)];
                }
            }
            host.geometry = Some(geometry);
        }
        if (host.config.width, host.config.height) != capture.size {
            let mut config = host.config.clone();
            (config.width, config.height) = capture.size;
            if crate::window::configure(&host.surface, gpu, &config).is_err() {
                return false;
            }
            host.config = config;
        }
        let drawable = match host.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            _ => return false,
        };
        host.pending = Some((drawable, capture));
        true
    }

    /// Draws after the parent frame has been submitted. The shared renderer's instance buffer,
    /// glyph atlas and image textures can then be reused without racing the parent's queued work.
    pub(crate) fn draw_pending(&mut self, gpu: &Gpu, renderer: &mut Renderer, rt: &mut RuntimeCore) {
        if gpu.is_lost() { self.clear(); return; }
        for host in self.by_key.values_mut() {
            let Some((drawable, capture)) = host.pending.take() else { continue };
            let format = crate::window::blend_target(host.config.format, capture.srgb_blend);
            let target = drawable.texture.create_view(&wgpu::TextureViewDescriptor {
                format: (format != host.config.format).then_some(format),
                ..Default::default()
            });
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            renderer.draw_subtree(&gpu.device, &gpu.queue, &mut rt.images, &mut rt.text.atlas, &capture, format, &target, &mut encoder);
            renderer.submit(&gpu.queue, encoder);
            if gpu.is_lost() { return; }
            gpu.queue.present(drawable);
        }
    }
}

fn update_appkit_button(button: &AnyObject, declaration: &crate::native_view::Declaration) {
    let title = NSString::from_str(&declaration.label);
    // SAFETY: the retained NSButton is live and AppKit is on its main thread.
    unsafe {
        let _: () = msg_send![button, setTitle: &*title];
        let _: () = msg_send![button, setBezelStyle: native_button_bezel_style(declaration.style, AnyClass::get(c"NSGlassEffectView").is_some())];
        let _: () = msg_send![button, setImage: declaration.symbol.as_deref().and_then(native_symbol_image).as_deref()];
        if declaration.style == crate::native_view::NativeStyle::Toggle { let _: () = msg_send![button, setButtonType: 2isize]; }
        apply_button_properties(button, declaration);
    }
}

fn frame_in_parent(bounds: NSRect, flipped: bool, origin: [f32; 2], size: (u32, u32), scale: f64) -> NSRect {
    let width = f64::from(size.0) / scale;
    let height = f64::from(size.1) / scale;
    let x = f64::from(origin[0]) / scale;
    let y = f64::from(origin[1]) / scale;
    NSRect::new(
        NSPoint::new(bounds.origin.x + x, bounds.origin.y + if flipped { y } else { bounds.size.height - y - height }),
        NSSize::new(width, height),
    )
}

fn frame_for_rect(bounds: NSRect, flipped: bool, rect: [f32; 4]) -> NSRect {
    let (x, y, width, height) = (f64::from(rect[0]), f64::from(rect[1]), f64::from(rect[2]), f64::from(rect[3]));
    NSRect::new(
        NSPoint::new(bounds.origin.x + x, bounds.origin.y + if flipped { y } else { bounds.size.height - y - height }),
        NSSize::new(width, height),
    )
}

#[cfg(test)]
mod tests {
    use super::{NSPoint, NSRect, NSSize, frame_for_rect, frame_in_parent};

    #[test]
    fn frame_converts_pixels_to_parent_points() {
        let bounds = NSRect::new(NSPoint::new(5.0, 10.0), NSSize::new(400.0, 300.0));
        let flipped = frame_in_parent(bounds, true, [20.0, 60.0], (100, 40), 2.0);
        let standard = frame_in_parent(bounds, false, [20.0, 60.0], (100, 40), 2.0);
        assert_eq!(flipped, NSRect::new(NSPoint::new(15.0, 40.0), NSSize::new(50.0, 20.0)));
        assert_eq!(standard.origin, NSPoint::new(15.0, 260.0));
    }

    #[test]
    fn native_control_frame_uses_committed_layout_points_in_both_view_coordinates() {
        let bounds = NSRect::new(NSPoint::new(5.0, 10.0), NSSize::new(400.0, 300.0));
        let rect = [20.0, 60.0, 100.0, 30.0];
        assert_eq!(frame_for_rect(bounds, true, rect), NSRect::new(NSPoint::new(25.0, 70.0), NSSize::new(100.0, 30.0)));
        assert_eq!(frame_for_rect(bounds, false, rect), NSRect::new(NSPoint::new(25.0, 220.0), NSSize::new(100.0, 30.0)));
    }
}
