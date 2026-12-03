//! Declarative native controls embedded in ordinary Elaris layouts.

use crate::El;

/// An AppKit push button with Liquid Glass styling on macOS 26 and later.
///
/// Earlier macOS releases use the standard push style; unsupported platforms render its Elaris fallback.
pub struct NativeButton {
    pub(crate) title: String,
    pub(crate) fallback: Option<El>,
    pub(crate) width: Option<f32>,
    pub(crate) height: Option<f32>,
}

impl NativeButton {
    /// Creates a native button with the given title.
    pub fn new(title: impl Into<String>) -> Self {
        Self { title: title.into(), fallback: None, width: None, height: None }
    }

    /// Supplies ordinary Elaris content for platforms without native view hosting.
    pub fn fallback(mut self, content: El) -> Self {
        self.fallback = Some(content);
        self
    }

    /// Overrides the button's intrinsic width in logical points.
    pub fn width(mut self, width: f32) -> Self { self.width = Some(width); self }

    /// Overrides the button's intrinsic height in logical points.
    pub fn height(mut self, height: f32) -> Self { self.height = Some(height); self }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Declaration {
    pub(crate) key: String,
    pub(crate) title: String,
    pub(crate) width: Option<f32>,
    pub(crate) height: Option<f32>,
}
