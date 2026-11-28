// SPDX-License-Identifier: GPL-3.0-only

//! Liquid Glass for surfaces that float over the page. With glass on, a surface sits on tinted
//! glass that refracts the page beneath it; its `overlay_panel` fill stands in wherever the
//! system can't show the material (opaque windows, older macOS, other platforms).

use rune::{Color, El, GlassLook, SystemMaterial};

use crate::app::AppState;
use crate::ui::theme::Theme;
/// Whether surfaces floating over the page sit on Liquid Glass. It doesn't follow the
/// window's glass style, but needs glass on: only a see-through window shows native materials.
pub(crate) fn enabled(state: &AppState) -> bool {
    state.settings.glass_enabled && state.settings.floating_glass
}

/// A small control, such as an icon button, lightly tinted.
pub(crate) fn control(surface: El, glass: bool, theme: &Theme) -> El {
    styled(surface, glass, theme.floating_glass_tint)
}

/// A panel carrying text, such as a bar, prompt or toast, tinted a little more than a control.
pub(crate) fn panel(surface: El, glass: bool, theme: &Theme) -> El {
    styled(surface, glass, theme.floating_glass_panel_tint)
}

/// Callers keep their own fill: it draws only where the native glass can't.
fn styled(surface: El, glass: bool, tint: Color) -> El {
    if glass {
        surface.system_material(SystemMaterial::StyledGlass(GlassLook::new().tint(tint)))
    } else {
        surface
    }
}
