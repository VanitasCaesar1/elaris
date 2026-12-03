//! Declarative native controls embedded in ordinary Elaris layouts.

use crate::El;

/// AppKit button appearance. Glass styles use AppKit's public bezel styles when available.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NativeStyle { #[default] Standard, Glass, ProminentGlass, Toggle }

/// Native AppKit control sizing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NativeControlSize { Mini, Small, #[default] Regular, Large }

/// An AppKit button with native interaction and optional SF Symbol content.
pub struct NativeButton {
    pub(crate) title: String, pub(crate) symbol: Option<String>, pub(crate) fallback: Option<El>,
    pub(crate) width: Option<f32>, pub(crate) height: Option<f32>, pub(crate) tooltip: Option<String>,
    pub(crate) accessibility_label: Option<String>, pub(crate) style: NativeStyle,
    pub(crate) size: NativeControlSize, pub(crate) enabled: bool, pub(crate) selected: bool,
}

impl NativeButton {
    pub fn new(title: impl Into<String>) -> Self { Self::base(title.into(), None) }
    /// Creates a button identified by an SF Symbol name.
    pub fn symbol(name: impl Into<String>) -> Self { Self::base(String::new(), Some(name.into())) }
    fn base(title: String, symbol: Option<String>) -> Self { Self { title, symbol, fallback: None, width: None, height: None, tooltip: None, accessibility_label: None, style: NativeStyle::Standard, size: NativeControlSize::Regular, enabled: true, selected: false } }
    pub fn fallback(mut self, content: El) -> Self { self.fallback = Some(content); self }
    pub fn width(mut self, width: f32) -> Self { self.width = Some(width); self }
    pub fn height(mut self, height: f32) -> Self { self.height = Some(height); self }
    pub fn tooltip(mut self, value: impl Into<String>) -> Self { self.tooltip = Some(value.into()); self }
    pub fn accessibility_label(mut self, value: impl Into<String>) -> Self { self.accessibility_label = Some(value.into()); self }
    pub fn style(mut self, value: NativeStyle) -> Self { self.style = value; self }
    pub fn control_size(mut self, value: NativeControlSize) -> Self { self.size = value; self }
    pub fn enabled(mut self, value: bool) -> Self { self.enabled = value; self }
    pub fn selected(mut self, value: bool) -> Self { self.selected = value; self }
}

/// A genuine SwiftUI button hosted in AppKit; experimental and opt-in.
#[cfg(feature = "native-swiftui")]
pub struct SwiftButton { pub(crate) label: String, pub(crate) symbol: Option<String>, pub(crate) fallback: Option<El>, pub(crate) width: Option<f32>, pub(crate) height: Option<f32> }
#[cfg(feature = "native-swiftui")]
impl SwiftButton {
    pub fn new(label: impl Into<String>) -> Self { Self { label: label.into(), symbol: None, fallback: None, width: None, height: None } }
    pub fn symbol(name: impl Into<String>) -> Self { Self { label: String::new(), symbol: Some(name.into()), fallback: None, width: None, height: None } }
    pub fn fallback(mut self, content: El) -> Self { self.fallback = Some(content); self }
    pub fn width(mut self, width: f32) -> Self { self.width = Some(width); self }
    pub fn height(mut self, height: f32) -> Self { self.height = Some(height); self }
}

pub(crate) enum Control { AppKit { title: String, symbol: Option<String>, tooltip: Option<String>, accessibility_label: Option<String>, style: NativeStyle, size: NativeControlSize, enabled: bool, selected: bool }, #[cfg(feature = "native-swiftui")] SwiftUi { label: String, symbol: Option<String> } }
#[doc(hidden)] pub struct NativeControl { pub(crate) control: Control, pub(crate) fallback: El, pub(crate) width: Option<f32>, pub(crate) height: Option<f32> }
impl From<NativeButton> for NativeControl {
    fn from(button: NativeButton) -> Self {
        let fallback = button.fallback.unwrap_or_else(|| crate::text(if let Some(symbol) = &button.symbol { symbol } else { &button.title }).padding(12.0).py(6.0));
        Self { control: Control::AppKit { title: button.title, symbol: button.symbol, tooltip: button.tooltip, accessibility_label: button.accessibility_label, style: button.style, size: button.size, enabled: button.enabled, selected: button.selected }, fallback, width: button.width, height: button.height }
    }
}
#[cfg(feature = "native-swiftui")]
impl From<SwiftButton> for NativeControl {
    fn from(button: SwiftButton) -> Self { let fallback = button.fallback.unwrap_or_else(|| crate::text(button.symbol.as_deref().unwrap_or(&button.label)).padding(12.0).py(6.0)); Self { control: Control::SwiftUi { label: button.label, symbol: button.symbol }, fallback, width: button.width, height: button.height } }
}

#[derive(Clone, Debug, PartialEq)] pub(crate) struct Declaration {
    pub(crate) key: String, pub(crate) control: ControlKind, pub(crate) label: String,
    pub(crate) symbol: Option<String>, pub(crate) tooltip: Option<String>, pub(crate) accessibility_label: Option<String>,
    pub(crate) style: NativeStyle, pub(crate) size: NativeControlSize, pub(crate) enabled: bool, pub(crate) selected: bool,
    pub(crate) width: Option<f32>, pub(crate) height: Option<f32>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub(crate) enum ControlKind { AppKit, #[cfg(feature = "native-swiftui")] SwiftUi }
