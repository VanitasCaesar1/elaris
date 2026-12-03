//! Declarative native controls embedded in ordinary Elaris layouts.

use crate::El;

/// An AppKit push button with Liquid Glass styling on supported macOS versions.
pub struct NativeButton {
    pub(crate) title: String,
    pub(crate) fallback: Option<El>,
    pub(crate) width: Option<f32>,
    pub(crate) height: Option<f32>,
}

impl NativeButton {
    /// Creates an AppKit button with the given title.
    pub fn new(title: impl Into<String>) -> Self {
        Self { title: title.into(), fallback: None, width: None, height: None }
    }

    /// Supplies ordinary Elaris content for platforms without native view hosting.
    pub fn fallback(mut self, content: El) -> Self { self.fallback = Some(content); self }
    /// Overrides the button's intrinsic width in logical points.
    pub fn width(mut self, width: f32) -> Self { self.width = Some(width); self }
    /// Overrides the button's intrinsic height in logical points.
    pub fn height(mut self, height: f32) -> Self { self.height = Some(height); self }
}

/// A genuine SwiftUI button hosted in the owning AppKit window on macOS.
#[cfg(feature = "native-swiftui")]
pub struct SwiftButton {
    pub(crate) label: String,
    pub(crate) symbol: Option<String>,
    pub(crate) fallback: Option<El>,
    pub(crate) width: Option<f32>,
    pub(crate) height: Option<f32>,
}

#[cfg(feature = "native-swiftui")]
impl SwiftButton {
    /// Creates a SwiftUI text button.
    pub fn new(label: impl Into<String>) -> Self {
        Self { label: label.into(), symbol: None, fallback: None, width: None, height: None }
    }

    /// Creates a SwiftUI button whose label is a system symbol.
    pub fn symbol(name: impl Into<String>) -> Self {
        Self { label: String::new(), symbol: Some(name.into()), fallback: None, width: None, height: None }
    }

    /// Supplies ordinary Elaris content for platforms without SwiftUI hosting.
    pub fn fallback(mut self, content: El) -> Self { self.fallback = Some(content); self }
    /// Overrides the button's intrinsic width in logical points.
    pub fn width(mut self, width: f32) -> Self { self.width = Some(width); self }
    /// Overrides the button's intrinsic height in logical points.
    pub fn height(mut self, height: f32) -> Self { self.height = Some(height); self }
}

pub(crate) enum Control {
    AppKit { title: String },
    #[cfg(feature = "native-swiftui")]
    SwiftUi { label: String, symbol: Option<String> },
}

#[doc(hidden)]
pub struct NativeControl {
    pub(crate) control: Control,
    pub(crate) fallback: El,
    pub(crate) width: Option<f32>,
    pub(crate) height: Option<f32>,
}

impl From<NativeButton> for NativeControl {
    fn from(button: NativeButton) -> Self {
        let fallback = button.fallback.unwrap_or_else(|| crate::text(button.title.clone()).padding(12.0).py(6.0));
        Self { control: Control::AppKit { title: button.title }, fallback, width: button.width, height: button.height }
    }
}

#[cfg(feature = "native-swiftui")]
impl From<SwiftButton> for NativeControl {
    fn from(button: SwiftButton) -> Self {
        let fallback = button.fallback.unwrap_or_else(|| {
            let text = button.symbol.as_deref().unwrap_or(&button.label);
            crate::text(text).padding(12.0).py(6.0)
        });
        Self { control: Control::SwiftUi { label: button.label, symbol: button.symbol }, fallback, width: button.width, height: button.height }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Declaration {
    pub(crate) key: String,
    pub(crate) control: ControlKind,
    pub(crate) label: String,
    #[cfg(feature = "native-swiftui")]
    pub(crate) symbol: Option<String>,
    pub(crate) width: Option<f32>,
    pub(crate) height: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ControlKind {
    AppKit,
    #[cfg(feature = "native-swiftui")]
    SwiftUi,
}
