//! Declarative native controls embedded in ordinary Elaris layouts.

use crate::El;

/// An AppKit push button with Liquid Glass styling on macOS 26 and later.
///
/// Earlier macOS releases use the standard push style; unsupported platforms render its Elaris fallback.
pub struct NativeButton {
    pub(crate) title: String,
    pub(crate) fallback: Option<El>,
}

impl NativeButton {
    /// Creates a native button with the given title.
    pub fn new(title: impl Into<String>) -> Self {
        Self { title: title.into(), fallback: None }
    }

    /// Supplies ordinary Elaris content for platforms without native view hosting.
    pub fn fallback(mut self, content: El) -> Self {
        self.fallback = Some(content);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Declaration {
    pub(crate) key: String,
    pub(crate) title: String,
}
