use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject},
    sel,
};
use objc2_app_kit::{NSBezelStyle, NSColor, NSControl, NSControlSize};
use objc2_foundation::NSString;

use crate::native_view::{ControlKind, Declaration, NativeStyle, NativeValue};

pub(super) fn native_button_bezel_style(
    style: crate::native_view::NativeStyle,
    glass_available: bool,
) -> NSBezelStyle {
    if glass_available && style == crate::native_view::NativeStyle::Glass {
        NSBezelStyle::Glass
    } else {
        NSBezelStyle::Push
    }
}

pub(super) fn native_symbol_image(
    name: &str,
    declaration: &crate::native_view::Declaration,
) -> Option<Retained<AnyObject>> {
    let name = NSString::from_str(name);
    let class = AnyClass::get(c"NSImage")?;
    // SAFETY: class lookup succeeded and this is a runtime selector availability query.
    let supported: bool =
        unsafe { msg_send![class, respondsToSelector: sel!(imageWithSystemSymbolName:accessibilityDescription:)] };
    if !supported {
        return None;
    }
    // Public AppKit system-symbol lookup; a missing symbol deliberately leaves the text/fallback label intact.
    // SAFETY: NSImage exposes this public symbol lookup selector on supported systems.
    let image: Option<Retained<AnyObject>> = unsafe {
        msg_send![class, imageWithSystemSymbolName: &*name, accessibilityDescription: std::ptr::null::<NSString>()]
    };
    let image = image?;
    let (point_size, weight, scale) = (declaration.symbol_size, declaration.symbol_weight, declaration.symbol_scale);
    if point_size.is_none() && weight.is_none() && scale.is_none() {
        return Some(image);
    }
    let point_size = point_size.unwrap_or(16.0);
    let Some(config_class) = AnyClass::get(c"NSImageSymbolConfiguration") else { return Some(image) };
    let weight = match weight.unwrap_or_default() {
        crate::NativeSymbolWeight::Ultralight => -0.8f64,
        crate::NativeSymbolWeight::Thin => -0.6,
        crate::NativeSymbolWeight::Light => -0.4,
        crate::NativeSymbolWeight::Regular => 0.0,
        crate::NativeSymbolWeight::Medium => 0.23,
        crate::NativeSymbolWeight::Semibold => 0.3,
        crate::NativeSymbolWeight::Bold => 0.4,
        crate::NativeSymbolWeight::Heavy => 0.56,
        crate::NativeSymbolWeight::Black => 0.62,
    };
    let scale = match scale.unwrap_or_default() {
        crate::NativeSymbolScale::Small => 1isize,
        crate::NativeSymbolScale::Medium => 2,
        crate::NativeSymbolScale::Large => 3,
    };
    // SAFETY: the configuration class and symbol image are retained AppKit objects.
    let config: Retained<AnyObject> =
        unsafe { msg_send![config_class, configurationWithPointSize: point_size, weight: weight, scale: scale] };
    // SAFETY: AppKit returns a retained image configured from the live symbol image.
    unsafe { msg_send![&*image, imageWithSymbolConfiguration: &*config] }
}

pub(super) fn native_color(c: crate::Color) -> Retained<NSColor> {
    objc2_app_kit::NSColor::colorWithSRGBRed_green_blue_alpha(
        crate::color::srgb_encode(c.r).into(),
        crate::color::srgb_encode(c.g).into(),
        crate::color::srgb_encode(c.b).into(),
        c.a.into(),
    )
}

pub(super) fn make(decl: &Declaration) -> Option<Retained<NSControl>> {
    let name = match decl.control {
        ControlKind::AppKitButton => c"NSButton",
        ControlKind::Slider => c"NSSlider",
        ControlKind::Segmented => c"NSSegmentedControl",
        #[cfg(not(feature = "native-swiftui"))]
        ControlKind::Switch => c"NSSwitch",
        #[cfg(feature = "native-swiftui")]
        ControlKind::Switch | ControlKind::SwiftUi(_) => return super::swift::make(decl),
    };
    let class = AnyClass::get(name)?;
    // SAFETY: Only the NSControl subclasses above are allocated, on the main thread.
    Some(unsafe { msg_send![class, new] })
}

pub(super) fn configure(control: &NSControl, decl: &Declaration, enabled: bool, old: Option<&Declaration>) -> bool {
    use crate::NativeControlSize;
    control.setEnabled(enabled);
    if old.is_none_or(|o| o.size != decl.size) {
        control.setControlSize(match decl.size {
            NativeControlSize::Mini => NSControlSize::Mini,
            NativeControlSize::Small => NSControlSize::Small,
            NativeControlSize::Regular => NSControlSize::Regular,
            NativeControlSize::Large => NSControlSize::Large,
        });
    }
    if old.is_none_or(|o| o.tooltip != decl.tooltip) {
        let tip = decl.tooltip.as_deref().map(NSString::from_str);
        control.setToolTip(tip.as_deref());
    }
    #[cfg(feature = "native-swiftui")]
    if matches!(decl.control, ControlKind::Switch | ControlKind::SwiftUi(_)) {
        if old.map_or(crate::ColorScheme::System, |d| d.scheme) != decl.scheme {
            super::super::appearance::set_object_appearance(control, decl.scheme);
        }
        return super::swift::configure(control, decl);
    }
    // SAFETY: The control kind determines the NSControl subclass in make().
    unsafe {
        if old.is_none_or(|o| o.accessibility_label != decl.accessibility_label) {
            let label = decl.accessibility_label.as_deref().map(NSString::from_str);
            let _: () = msg_send![control, setAccessibilityLabel: label.as_deref()];
        }
        match decl.control {
            ControlKind::AppKitButton => return button(control, decl, old),
            ControlKind::Slider => {
                if old.is_none_or(|o| o.range != decl.range)
                    && let Some((min, max)) = decl.range
                {
                    let _: () = msg_send![control, setMinValue: min];
                    let _: () = msg_send![control, setMaxValue: max];
                }
                control.setContinuous(true);
            }
            ControlKind::Segmented => segments(control, decl, old),
            _ => {}
        }
    }
    set_value(control, decl);
    true
}

pub(super) fn set_value(control: &NSControl, decl: &Declaration) {
    // SAFETY: The selector matches the NSControl subclass allocated by make().
    unsafe {
        match (decl.control, decl.value) {
            (ControlKind::Slider, Some(NativeValue::Number(value))) => control.setDoubleValue(value),
            (ControlKind::Segmented, Some(NativeValue::Selection(value))) => {
                let index = if value < decl.segments.len() { value as isize } else { -1 };
                let _: () = msg_send![control, setSelectedSegment: index];
            }
            #[cfg(not(feature = "native-swiftui"))]
            (ControlKind::Switch, Some(NativeValue::Boolean(on))) => {
                let _: () = msg_send![control, setState: isize::from(on)];
            }
            #[cfg(feature = "native-swiftui")]
            (ControlKind::Switch | ControlKind::SwiftUi(_), _) => super::swift::set_value(control, decl),
            _ => {}
        }
    }
}

fn button(control: &NSControl, decl: &Declaration, old: Option<&Declaration>) -> bool {
    let style = native_button_bezel_style(decl.style, AnyClass::get(c"NSGlassEffectView").is_some());
    // SAFETY: This is the NSButton returned by make(); the properties have their native types.
    unsafe {
        if old.is_none_or(|o| {
            o.symbol != decl.symbol
                || o.symbol_size != decl.symbol_size
                || o.symbol_weight != decl.symbol_weight
                || o.symbol_scale != decl.symbol_scale
        }) {
            let image = decl.symbol.as_deref().and_then(|name| native_symbol_image(name, decl));
            if decl.symbol.is_some() && image.is_none() {
                return false;
            }
            let _: () = msg_send![control, setImage: image.as_deref()];
        }
        if old.is_none_or(|o| o.label != decl.label) {
            let title = NSString::from_str(&decl.label);
            let _: () = msg_send![control, setTitle: &*title];
        }
        if old.is_none_or(|o| o.style != decl.style) {
            let _: () =
                msg_send![control, setButtonType: if decl.style == NativeStyle::Toggle { 2usize } else { 0usize }];
            let _: () = msg_send![control, setBezelStyle: style];
        }
        let _: () = msg_send![control, setState: isize::from(decl.selected)];
        if old.is_none_or(|o| o.tint != decl.tint) {
            let tint = decl.tint.map(native_color);
            let _: () = msg_send![control, setContentTintColor: tint.as_deref()];
        }
    }
    true
}

fn segments(control: &NSControl, decl: &Declaration, old: Option<&Declaration>) {
    let changed = old.is_none_or(|o| o.segments != decl.segments || o.segment_symbols != decl.segment_symbols);
    // SAFETY: The control is an NSSegmentedControl, indexed within the new segment count.
    unsafe {
        if changed {
            let _: () = msg_send![control, setSegmentCount: decl.segments.len() as isize];
        }
        for (index, label) in decl.segments.iter().enumerate() {
            if changed {
                let label = NSString::from_str(label);
                let _: () = msg_send![control, setLabel: &*label, forSegment: index as isize];
                let image = decl
                    .segment_symbols
                    .get(index)
                    .and_then(Option::as_deref)
                    .and_then(|name| native_symbol_image(name, decl));
                let _: () = msg_send![control, setImage: image.as_deref(), forSegment: index as isize];
            }
            let _: () =
                msg_send![control, setEnabled: !decl.disabled_segments.contains(&index), forSegment: index as isize];
        }
    }
}
