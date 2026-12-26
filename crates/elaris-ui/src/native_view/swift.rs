use std::ops::RangeInclusive;

use super::{
    ControlKind, Declaration, NativeControl, NativeControlSize, NativeStyle, NativeValue, declaration::Control,
};
use crate::El;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SwiftKind {
    Button,
    Toggle,
    Slider,
    Scrubber,
    Stepper,
    Segmented,
    Menu,
    TextField,
    Progress,
    Gauge,
    Custom,
}

/// A keyed SwiftUI view for [`crate::Cx::native_view`]. Rune owns the layout, fallback and
/// application state. SwiftUI owns the native subtree, local state and interaction.
pub struct SwiftView {
    declaration: Declaration,
    fallback: Option<El>,
    width: Option<f32>,
    height: Option<f32>,
}

/// The original SwiftUI button spelling.
pub type SwiftButton = SwiftView;

impl SwiftView {
    fn base(kind: SwiftKind, label: impl Into<String>) -> Self {
        Self {
            declaration: Declaration {
                control: ControlKind::SwiftUi(kind),
                label: label.into(),
                enabled: true,
                ..Default::default()
            },
            fallback: None,
            width: None,
            height: None,
        }
    }

    /// A SwiftUI button. Attach [`El::on_press`] to the returned Rune element.
    pub fn new(label: impl Into<String>) -> Self {
        Self::button(label)
    }

    pub fn button(label: impl Into<String>) -> Self {
        Self::base(SwiftKind::Button, label).style(NativeStyle::Glass)
    }

    pub fn symbol(name: impl Into<String>) -> Self {
        Self::button("").with_symbol(name)
    }

    pub fn with_symbol(mut self, name: impl Into<String>) -> Self {
        self.declaration.symbol = Some(name.into());
        self
    }

    pub fn toggle(label: impl Into<String>, on: bool) -> Self {
        let mut view = Self::base(SwiftKind::Toggle, label);
        view.declaration.value = Some(NativeValue::Boolean(on));
        view
    }

    fn numeric(kind: SwiftKind, label: impl Into<String>, value: f64, range: RangeInclusive<f64>) -> Self {
        let (lo, hi) = range.into_inner();
        let (lo, hi) = if lo < hi && (hi - lo).is_finite() { (lo, hi) } else { (0.0, 1.0) };
        let mut view = Self::base(kind, label);
        view.declaration.range = Some((lo, hi));
        view.declaration.value = Some(NativeValue::Number(if value.is_finite() { value.clamp(lo, hi) } else { lo }));
        view
    }

    pub fn slider(label: impl Into<String>, value: f64, range: RangeInclusive<f64>) -> Self {
        Self::numeric(SwiftKind::Slider, label, value, range)
    }

    /// A SwiftUI slider that previews a drag locally and reports the final value on release.
    pub fn scrubber(label: impl Into<String>, value: f64, range: RangeInclusive<f64>) -> Self {
        Self::numeric(SwiftKind::Scrubber, label, value, range)
    }

    /// Sets the arrow-key and accessibility increment without adding tick marks or snapping drags.
    pub fn keyboard_step(mut self, step: f64) -> Self {
        if matches!(self.declaration.control, ControlKind::SwiftUi(SwiftKind::Slider | SwiftKind::Scrubber))
            && step.is_finite()
            && step > 0.0
        {
            self.declaration.step = step;
        }
        self
    }

    pub fn stepper(label: impl Into<String>, value: f64, range: RangeInclusive<f64>, step: f64) -> Self {
        let mut view = Self::numeric(SwiftKind::Stepper, label, value, range);
        view.declaration.step = if step.is_finite() && step > 0.0 { step } else { 1.0 };
        view
    }

    fn choices(
        kind: SwiftKind,
        label: impl Into<String>,
        items: impl IntoIterator<Item = impl Into<String>>,
        selected: usize,
    ) -> Self {
        let mut view = Self::base(kind, label);
        view.declaration.segments = items.into_iter().map(Into::into).collect();
        let count = view.declaration.segments.len();
        view.declaration.value = Some(NativeValue::Selection(selected.min(count.saturating_sub(1))));
        view.declaration.enabled = count > 0;
        view
    }

    pub fn segmented(
        label: impl Into<String>,
        items: impl IntoIterator<Item = impl Into<String>>,
        selected: usize,
    ) -> Self {
        Self::choices(SwiftKind::Segmented, label, items, selected)
    }

    pub fn menu(
        label: impl Into<String>,
        items: impl IntoIterator<Item = impl Into<String>>,
        selected: usize,
    ) -> Self {
        Self::choices(SwiftKind::Menu, label, items, selected)
    }

    pub fn progress(label: impl Into<String>, fraction: f64) -> Self {
        Self::numeric(SwiftKind::Progress, label, fraction, 0.0..=1.0)
    }

    pub fn gauge(label: impl Into<String>, fraction: f64) -> Self {
        Self::numeric(SwiftKind::Gauge, label, fraction, 0.0..=1.0)
    }

    /// Reports edits via [`El::on_native_message`].
    pub fn text_field(placeholder: impl Into<String>, value: impl Into<String>) -> Self {
        let mut view = Self::base(SwiftKind::TextField, placeholder);
        view.declaration.payload = value.into();
        view
    }

    /// A view registered with `ElarisViewRegistry` in the app's Swift sources.
    /// `props` and [`El::on_native_message`] carry arbitrary UTF-8, including JSON.
    /// Unregistered and unavailable components keep the supplied Rune element.
    pub fn custom(name: impl Into<String>, props: impl Into<String>, fallback: El) -> Self {
        let mut view = Self::base(SwiftKind::Custom, name);
        view.declaration.payload = props.into();
        view.fallback(fallback)
    }

    pub fn fallback(mut self, content: El) -> Self {
        self.fallback = Some(content);
        self
    }
    pub fn width(mut self, points: f32) -> Self {
        self.width = Some(points);
        self
    }
    pub fn height(mut self, points: f32) -> Self {
        self.height = Some(points);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.declaration.enabled = enabled
            && !(matches!(self.declaration.control, ControlKind::SwiftUi(SwiftKind::Segmented | SwiftKind::Menu))
                && self.declaration.segments.is_empty());
        self
    }
    pub fn color_scheme(mut self, scheme: crate::ColorScheme) -> Self {
        self.declaration.scheme = scheme;
        self
    }
    pub fn style(mut self, style: NativeStyle) -> Self {
        self.declaration.style = style;
        self
    }
    pub fn tint(mut self, color: crate::Color) -> Self {
        self.declaration.tint = Some(color);
        self
    }
    pub fn control_size(mut self, size: NativeControlSize) -> Self {
        self.declaration.size = size;
        self
    }
    pub fn tooltip(mut self, help: impl Into<String>) -> Self {
        self.declaration.tooltip = Some(help.into());
        self
    }
    pub fn accessibility_label(mut self, label: impl Into<String>) -> Self {
        self.declaration.accessibility_label = Some(label.into());
        self
    }
}

impl From<SwiftView> for NativeControl {
    fn from(view: SwiftView) -> Self {
        let decl = view.declaration;
        let mut fallback = view.fallback.unwrap_or_else(|| {
            let text = match decl.value {
                Some(NativeValue::Selection(i)) => decl.segments.get(i).unwrap_or(&decl.label).clone(),
                Some(NativeValue::Boolean(value)) => format!("{}: {}", decl.label, if value { "On" } else { "Off" }),
                Some(NativeValue::Number(value)) => format!("{}: {value:.2}", decl.label),
                None if !decl.payload.is_empty() => decl.payload.clone(),
                None if decl.label.is_empty() => {
                    decl.accessibility_label.clone().or_else(|| decl.symbol.clone()).unwrap_or_default()
                }
                None => decl.label.clone(),
            };
            crate::text(text).padding(12.0).py(6.0)
        });
        if decl.control == ControlKind::SwiftUi(SwiftKind::Button) {
            fallback = fallback.role("button").focusable(true);
        }
        if let Some(label) = &decl.accessibility_label {
            fallback = fallback.label(label.clone());
        }
        Self { control: Control::SwiftUi(decl), fallback, width: view.width, height: view.height }
    }
}
