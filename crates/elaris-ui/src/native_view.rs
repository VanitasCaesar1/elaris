//! Declarative native controls embedded in ordinary Elaris layouts.

use crate::El;

/// Layout children whose native glass surfaces share an AppKit proximity container.
pub struct GlassGroup {
    pub(crate) spacing: f32,
    pub(crate) children: Vec<El>,
}

impl GlassGroup {
    /// Creates an empty group with AppKit's default proximity distance.
    pub fn new() -> Self {
        Self { spacing: 0.0, children: Vec::new() }
    }

    /// Sets the distance at which compatible glass effect views may begin merging.
    pub fn spacing(mut self, points: f32) -> Self {
        if points.is_finite() {
            self.spacing = points.max(0.0);
        }
        self
    }

    /// Adds the group's layout children.
    pub fn children(mut self, children: impl IntoIterator<Item = El>) -> Self {
        self.children = children.into_iter().collect();
        self
    }
}

impl Default for GlassGroup {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for GlassGroup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GlassGroup").field("spacing", &self.spacing).field("children", &self.children.len()).finish()
    }
}

/// AppKit button appearance. Glass styles use AppKit's public bezel styles when available.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NativeStyle {
    #[default]
    Standard,
    Glass,
    Toggle,
}

/// Native AppKit control sizing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NativeControlSize {
    Mini,
    Small,
    #[default]
    Regular,
    Large,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NativeSymbolWeight {
    Ultralight,
    Thin,
    Light,
    #[default]
    Regular,
    Medium,
    Semibold,
    Bold,
    Heavy,
    Black,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NativeSymbolScale {
    Small,
    #[default]
    Medium,
    Large,
}

/// Value reported by an interactive native value control.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NativeValue {
    Boolean(bool),
    Number(f64),
    Selection(usize),
}

/// An AppKit button with native interaction and optional SF Symbol content.
pub struct NativeButton {
    pub(crate) title: String,
    pub(crate) symbol: Option<String>,
    pub(crate) fallback: Option<El>,
    pub(crate) width: Option<f32>,
    pub(crate) height: Option<f32>,
    pub(crate) tooltip: Option<String>,
    pub(crate) accessibility_label: Option<String>,
    pub(crate) style: NativeStyle,
    pub(crate) size: NativeControlSize,
    pub(crate) enabled: bool,
    pub(crate) selected: bool,
    pub(crate) tint: Option<crate::Color>,
    pub(crate) symbol_size: Option<f64>,
    pub(crate) symbol_weight: Option<NativeSymbolWeight>,
    pub(crate) symbol_scale: Option<NativeSymbolScale>,
}

/// Native AppKit switch.
pub struct NativeSwitch {
    pub(crate) value: bool,
    pub(crate) accent: Option<crate::Color>,
    pub(crate) off_track: Option<crate::Color>,
    pub(crate) size: NativeControlSize,
    pub(crate) fallback: Option<El>,
    pub(crate) width: Option<f32>,
    pub(crate) height: Option<f32>,
    pub(crate) enabled: bool,
    pub(crate) accessibility_label: Option<String>,
}
impl NativeSwitch {
    pub fn accent(mut self, color: crate::Color) -> Self {
        self.accent = Some(color);
        self
    }
    pub fn off_track(mut self, color: crate::Color) -> Self {
        self.off_track = Some(color);
        self
    }
    pub fn new(value: bool) -> Self {
        Self {
            value,
            accent: None,
            off_track: None,
            size: NativeControlSize::Regular,
            fallback: None,
            width: None,
            height: None,
            enabled: true,
            accessibility_label: None,
        }
    }
    pub fn control_size(mut self, size: NativeControlSize) -> Self {
        self.size = size;
        self
    }
    pub fn fallback(mut self, el: El) -> Self {
        self.fallback = Some(el);
        self
    }
    pub fn width(mut self, v: f32) -> Self {
        self.width = Some(v);
        self
    }
    pub fn height(mut self, v: f32) -> Self {
        self.height = Some(v);
        self
    }
    pub fn enabled(mut self, v: bool) -> Self {
        self.enabled = v;
        self
    }
    pub fn accessibility_label(mut self, v: impl Into<String>) -> Self {
        self.accessibility_label = Some(v.into());
        self
    }
}

/// Native AppKit slider with a finite, ordered range.
pub struct NativeSlider {
    pub(crate) value: f64,
    pub(crate) min: f64,
    pub(crate) max: f64,
    pub(crate) fallback: Option<El>,
    pub(crate) width: Option<f32>,
    pub(crate) height: Option<f32>,
    pub(crate) enabled: bool,
    pub(crate) accessibility_label: Option<String>,
}
impl NativeSlider {
    pub fn new(value: f64) -> Self {
        Self {
            value: if value.is_finite() { value } else { 0.0 },
            min: 0.0,
            max: 1.0,
            fallback: None,
            width: None,
            height: None,
            enabled: true,
            accessibility_label: None,
        }
    }
    pub fn range(mut self, r: std::ops::RangeInclusive<f64>) -> Self {
        let (min, max) = (*r.start(), *r.end());
        if min.is_finite() && max.is_finite() && min <= max {
            self.min = min;
            self.max = max;
            self.value = self.value.clamp(min, max);
        }
        self
    }
    pub fn fallback(mut self, el: El) -> Self {
        self.fallback = Some(el);
        self
    }
    pub fn width(mut self, v: f32) -> Self {
        self.width = Some(v);
        self
    }
    pub fn height(mut self, v: f32) -> Self {
        self.height = Some(v);
        self
    }
    pub fn enabled(mut self, v: bool) -> Self {
        self.enabled = v;
        self
    }
    pub fn accessibility_label(mut self, v: impl Into<String>) -> Self {
        self.accessibility_label = Some(v.into());
        self
    }
}

/// Native AppKit segmented control. Segment identifiers are stable positional indices.
pub struct NativeSegmentedControl {
    pub(crate) labels: Vec<String>,
    pub(crate) symbols: Vec<Option<String>>,
    pub(crate) selected: usize,
    pub(crate) disabled: Vec<usize>,
    pub(crate) accessibility_label: Option<String>,
    pub(crate) fallback: Option<El>,
    pub(crate) width: Option<f32>,
    pub(crate) height: Option<f32>,
    pub(crate) enabled: bool,
}
impl NativeSegmentedControl {
    pub fn new(labels: impl IntoIterator<Item = impl Into<String>>, selected: usize) -> Self {
        let labels: Vec<String> = labels.into_iter().map(Into::into).collect();
        Self {
            symbols: vec![None; labels.len()],
            labels,
            selected,
            disabled: Vec::new(),
            accessibility_label: None,
            fallback: None,
            width: None,
            height: None,
            enabled: true,
        }
    }
    pub fn fallback(mut self, el: El) -> Self {
        self.fallback = Some(el);
        self
    }
    pub fn width(mut self, v: f32) -> Self {
        self.width = Some(v);
        self
    }
    pub fn height(mut self, v: f32) -> Self {
        self.height = Some(v);
        self
    }
    pub fn enabled(mut self, v: bool) -> Self {
        self.enabled = v;
        self
    }
    pub fn disabled_segments(mut self, values: impl IntoIterator<Item = usize>) -> Self {
        self.disabled = values.into_iter().collect();
        self
    }
    pub fn symbol(mut self, index: usize, name: impl Into<String>) -> Self {
        if index < self.labels.len() {
            self.symbols[index] = Some(name.into());
        }
        self
    }
    pub fn accessibility_label(mut self, value: impl Into<String>) -> Self {
        self.accessibility_label = Some(value.into());
        self
    }
}

impl NativeButton {
    pub fn new(title: impl Into<String>) -> Self {
        Self::base(title.into(), None)
    }
    /// Creates a button identified by an SF Symbol name.
    pub fn symbol(name: impl Into<String>) -> Self {
        Self::base(String::new(), Some(name.into()))
    }
    /// Adds an SF Symbol beside this button's text label.
    pub fn with_symbol(mut self, name: impl Into<String>) -> Self {
        self.symbol = Some(name.into());
        self
    }
    fn base(title: String, symbol: Option<String>) -> Self {
        Self {
            title,
            symbol,
            fallback: None,
            width: None,
            height: None,
            tooltip: None,
            accessibility_label: None,
            style: NativeStyle::Standard,
            size: NativeControlSize::Regular,
            enabled: true,
            selected: false,
            tint: None,
            symbol_size: None,
            symbol_weight: None,
            symbol_scale: None,
        }
    }
    pub fn fallback(mut self, content: El) -> Self {
        self.fallback = Some(content);
        self
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }
    pub fn tooltip(mut self, value: impl Into<String>) -> Self {
        self.tooltip = Some(value.into());
        self
    }
    pub fn accessibility_label(mut self, value: impl Into<String>) -> Self {
        self.accessibility_label = Some(value.into());
        self
    }
    pub fn style(mut self, value: NativeStyle) -> Self {
        self.style = value;
        self
    }
    pub fn control_size(mut self, value: NativeControlSize) -> Self {
        self.size = value;
        self
    }
    pub fn enabled(mut self, value: bool) -> Self {
        self.enabled = value;
        self
    }
    pub fn selected(mut self, value: bool) -> Self {
        self.selected = value;
        self
    }
    pub fn tint(mut self, value: crate::Color) -> Self {
        self.tint = Some(value);
        self
    }
    pub fn symbol_size(mut self, points: f64) -> Self {
        if points.is_finite() && points > 0.0 {
            self.symbol_size = Some(points);
        }
        self
    }
    pub fn symbol_weight(mut self, weight: NativeSymbolWeight) -> Self {
        self.symbol_weight = Some(weight);
        self
    }
    pub fn symbol_scale(mut self, scale: NativeSymbolScale) -> Self {
        self.symbol_scale = Some(scale);
        self
    }
}

#[cfg(feature = "native-swiftui")]
mod swift;
#[cfg(feature = "native-swiftui")]
pub(crate) use swift::SwiftKind;
#[cfg(feature = "native-swiftui")]
pub use swift::{SwiftButton, SwiftView};

mod declaration;
#[cfg(test)]
pub(crate) use declaration::Control;
pub use declaration::NativeControl;
pub(crate) use declaration::{ControlKind, Declaration};
