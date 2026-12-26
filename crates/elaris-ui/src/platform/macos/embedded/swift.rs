use objc2::{msg_send, rc::Retained};
use objc2_app_kit::NSControl;
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSString};
use std::ffi::c_void;

use super::appkit::{native_color, native_symbol_image};
use crate::native_view::{ControlKind, Declaration, NativeStyle, NativeValue, SwiftKind};

unsafe extern "C" {
    fn elaris_swiftui_create(name: *const c_void, custom: bool) -> *mut c_void;
}

pub(super) fn make(decl: &Declaration) -> Option<Retained<NSControl>> {
    let name = match decl.control {
        ControlKind::Switch => "switch",
        ControlKind::SwiftUi(kind) => match kind {
            SwiftKind::Button => "button",
            SwiftKind::Toggle => "toggle",
            SwiftKind::Slider => "slider",
            SwiftKind::Scrubber => "scrubber",
            SwiftKind::Stepper => "stepper",
            SwiftKind::Segmented => "segmented",
            SwiftKind::Menu => "menu",
            SwiftKind::TextField => "textField",
            SwiftKind::Progress => "progress",
            SwiftKind::Gauge => "gauge",
            SwiftKind::Custom => &decl.label,
        },
        _ => return None,
    };
    let name = NSString::from_str(name);
    let custom = decl.control == ControlKind::SwiftUi(SwiftKind::Custom);
    // SAFETY: Swift borrows the NSString for this main-thread call and returns a +1 NSControl or nil.
    unsafe { Retained::from_raw(elaris_swiftui_create(Retained::as_ptr(&name).cast(), custom).cast()) }
}

fn number(decl: &Declaration) -> f64 {
    match decl.value {
        Some(NativeValue::Boolean(value)) => f64::from(value),
        Some(NativeValue::Number(value)) => value,
        Some(NativeValue::Selection(index)) => index as f64,
        None => 0.0,
    }
}

pub(super) fn set_value(control: &NSControl, decl: &Declaration) {
    // SAFETY: Only ElarisSwiftControl receives the numeric update.
    unsafe {
        let _: () = msg_send![control, elarisSetValue: number(decl)];
    }
}

pub(super) fn set_content(control: &NSControl, content: Option<[f32; 4]>) {
    let rect = content.map_or(NSRect::ZERO, |[x, y, w, h]| {
        NSRect::new(NSPoint::new(x.into(), y.into()), NSSize::new(w.into(), h.into()))
    });
    // SAFETY: Only Swift hosts have a cropped layout; the selector takes an NSRect by value.
    unsafe {
        let _: () = msg_send![control, elarisSetContentRect: rect];
    }
}

pub(super) fn configure(control: &NSControl, decl: &Declaration) -> bool {
    if decl.symbol.as_deref().is_some_and(|s| native_symbol_image(s, decl).is_none()) {
        return false;
    }
    if matches!(decl.control, ControlKind::SwiftUi(SwiftKind::Menu | SwiftKind::Segmented))
        && decl.segments.is_empty()
    {
        return false;
    }
    let switch = decl.control == ControlKind::Switch;
    let label = NSString::from_str(if switch {
        decl.accessibility_label.as_deref().unwrap_or_default()
    } else {
        &decl.label
    });
    let symbol = decl.symbol.as_deref().map(NSString::from_str);
    let accessibility = decl.accessibility_label.as_deref().map(NSString::from_str);
    let payload = NSString::from_str(&decl.payload);
    let tint = if switch { decl.switch_accent } else { decl.tint }.map(native_color);
    let choices = decl.segments.iter().map(|s| NSString::from_str(s)).collect::<Vec<_>>();
    let choices = NSArray::from_retained_slice(&choices);
    let (min, max) = decl.range.unwrap_or((0.0, 1.0));
    // SAFETY: Host.swift declares this selector on ElarisSwiftControl. Swift copies the
    // values into its model during the call and never retains a Rust address.
    unsafe {
        let _: () = msg_send![control,
            elarisConfigure: &*label, symbol: symbol.as_deref(), accessibility: accessibility.as_deref(),
            choices: &*choices, value: number(decl), min: min, max: max, step: decl.step,
            payload: &*payload, tint: tint.as_deref(), glass: decl.style == NativeStyle::Glass
        ];
    }
    true
}
