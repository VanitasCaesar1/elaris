use super::*;

pub(crate) enum Control {
    AppKitButton {
        title: String,
        symbol: Option<String>,
        tooltip: Option<String>,
        accessibility_label: Option<String>,
        style: NativeStyle,
        size: NativeControlSize,
        enabled: bool,
        selected: bool,
        tint: Option<crate::Color>,
        symbol_size: Option<f64>,
        symbol_weight: Option<NativeSymbolWeight>,
        symbol_scale: Option<NativeSymbolScale>,
    },
    Switch {
        value: bool,
        accent: Option<crate::Color>,
        off_track: Option<crate::Color>,
        size: NativeControlSize,
        enabled: bool,
        accessibility_label: Option<String>,
    },
    Slider {
        value: f64,
        min: f64,
        max: f64,
        enabled: bool,
        accessibility_label: Option<String>,
    },
    Segmented {
        labels: Vec<String>,
        symbols: Vec<Option<String>>,
        disabled: Vec<usize>,
        accessibility_label: Option<String>,
        selected: usize,
        enabled: bool,
    },
    #[cfg(feature = "native-swiftui")]
    SwiftUi(Declaration),
}
#[doc(hidden)]
pub struct NativeControl {
    pub(crate) control: Control,
    pub(super) fallback: El,
    pub(super) width: Option<f32>,
    pub(super) height: Option<f32>,
}
impl From<NativeButton> for NativeControl {
    fn from(button: NativeButton) -> Self {
        let fallback_label =
            if button.title.is_empty() { button.symbol.as_deref().unwrap_or_default() } else { &button.title };
        let fallback = button
            .fallback
            .unwrap_or_else(|| crate::text(fallback_label).padding(12.0).py(6.0))
            .role("button")
            .focusable(true)
            .disabled(!button.enabled);
        Self {
            control: Control::AppKitButton {
                title: button.title,
                symbol: button.symbol,
                tooltip: button.tooltip,
                accessibility_label: button.accessibility_label,
                style: button.style,
                size: button.size,
                enabled: button.enabled,
                selected: button.selected,
                tint: button.tint,
                symbol_size: button.symbol_size,
                symbol_weight: button.symbol_weight,
                symbol_scale: button.symbol_scale,
            },
            fallback,
            width: button.width,
            height: button.height,
        }
    }
}
impl From<NativeSwitch> for NativeControl {
    fn from(v: NativeSwitch) -> Self {
        let fallback = v.fallback.unwrap_or_else(|| crate::text(if v.value { "On" } else { "Off" }).padding(8.0));
        Self {
            control: Control::Switch {
                value: v.value,
                accent: v.accent,
                off_track: v.off_track,
                size: v.size,
                enabled: v.enabled,
                accessibility_label: v.accessibility_label,
            },
            fallback,
            width: v.width,
            height: v.height,
        }
    }
}
impl From<NativeSlider> for NativeControl {
    fn from(v: NativeSlider) -> Self {
        let value = v.value.clamp(v.min, v.max);
        let fallback = v.fallback.unwrap_or_else(|| crate::text(format!("{value:.2}")).padding(8.0));
        Self {
            control: Control::Slider {
                value,
                min: v.min,
                max: v.max,
                enabled: v.enabled,
                accessibility_label: v.accessibility_label,
            },
            fallback,
            width: v.width,
            height: v.height,
        }
    }
}
impl From<NativeSegmentedControl> for NativeControl {
    fn from(v: NativeSegmentedControl) -> Self {
        let fallback = v.fallback.unwrap_or_else(|| crate::text(v.labels.join("   ")).padding(8.0));
        Self {
            control: Control::Segmented {
                labels: v.labels,
                symbols: v.symbols,
                disabled: v.disabled,
                accessibility_label: v.accessibility_label,
                selected: v.selected,
                enabled: v.enabled,
            },
            fallback,
            width: v.width,
            height: v.height,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Declaration {
    #[cfg(feature = "native-swiftui")]
    pub(crate) payload: String,
    #[cfg(feature = "native-swiftui")]
    pub(crate) scheme: crate::ColorScheme,
    #[cfg(feature = "native-swiftui")]
    pub(crate) step: f64,
    pub(crate) key: String,
    pub(crate) control: ControlKind,
    pub(crate) label: String,
    pub(crate) disabled_segments: Vec<usize>,
    pub(crate) segment_symbols: Vec<Option<String>>,
    pub(crate) value: Option<NativeValue>,
    pub(crate) range: Option<(f64, f64)>,
    pub(crate) segments: Vec<String>,
    pub(crate) symbol: Option<String>,
    pub(crate) tooltip: Option<String>,
    pub(crate) accessibility_label: Option<String>,
    pub(crate) style: NativeStyle,
    pub(crate) size: NativeControlSize,
    pub(crate) enabled: bool,
    pub(crate) selected: bool,
    pub(crate) switch_accent: Option<crate::Color>,
    pub(crate) tint: Option<crate::Color>,
    pub(crate) symbol_size: Option<f64>,
    pub(crate) symbol_weight: Option<NativeSymbolWeight>,
    pub(crate) symbol_scale: Option<NativeSymbolScale>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ControlKind {
    #[default]
    AppKitButton,
    Switch,
    Slider,
    Segmented,
    #[cfg(feature = "native-swiftui")]
    SwiftUi(SwiftKind),
}

#[cfg(feature = "native-swiftui")]
impl Declaration {
    pub(crate) fn component(&self) -> Option<&str> {
        (self.control == ControlKind::SwiftUi(SwiftKind::Custom)).then_some(&self.label)
    }
}

impl NativeControl {
    pub(crate) fn declare(self, key: String) -> (Declaration, El) {
        let mut fallback = self.fallback;
        if let Some(width) = self.width {
            fallback = fallback.w(width);
        }
        if let Some(height) = self.height {
            fallback = fallback.h(height);
        }
        let mut declaration = match self.control {
            Control::AppKitButton {
                title,
                symbol,
                tooltip,
                accessibility_label,
                style,
                size,
                enabled,
                selected,
                tint,
                symbol_size,
                symbol_weight,
                symbol_scale,
            } => Declaration {
                control: ControlKind::AppKitButton,
                label: title,
                symbol,
                tooltip,
                accessibility_label,
                style,
                size,
                enabled,
                selected,
                tint,
                symbol_size,
                symbol_weight,
                symbol_scale,
                ..Default::default()
            },
            Control::Switch { value, accent, off_track, size, enabled, accessibility_label } => Declaration {
                control: ControlKind::Switch,
                value: Some(NativeValue::Boolean(value)),
                switch_accent: accent,
                tint: off_track.filter(|_| !value),
                size,
                enabled,
                accessibility_label,
                ..Default::default()
            },
            Control::Slider { value, min, max, enabled, accessibility_label } => Declaration {
                control: ControlKind::Slider,
                value: Some(NativeValue::Number(value)),
                range: Some((min, max)),
                enabled,
                accessibility_label,
                ..Default::default()
            },
            Control::Segmented { labels, symbols, disabled, accessibility_label, selected, enabled } => Declaration {
                control: ControlKind::Segmented,
                segments: labels,
                segment_symbols: symbols,
                disabled_segments: disabled,
                value: Some(NativeValue::Selection(selected)),
                enabled,
                accessibility_label,
                ..Default::default()
            },
            #[cfg(feature = "native-swiftui")]
            Control::SwiftUi(declaration) => declaration,
        };
        declaration.key.clone_from(&key);
        if !declaration.enabled {
            fallback = fallback.disabled(true);
        }
        (declaration, fallback.key(key))
    }
}
