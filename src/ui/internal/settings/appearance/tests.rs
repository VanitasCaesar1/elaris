// SPDX-License-Identifier: GPL-3.0-only

use elaris_core::appearance::{AccentColor, BackgroundColor};
use elaris_ui::{Env, Key, KeyEvent, Mods, Runtime};

use crate::app::AppState;

fn appearance(width: f32, dark: bool) -> Runtime<AppState> {
    let state = AppState::new_in(
        &crate::profiles::ProfileShared::detached(),
        Some("elaris://settings/appearance"),
    );
    let mut ui = Runtime::new(state, crate::ui::view, (width, 1200.0), Env::new(dark, 1.0));
    ui.set_system_reduced_motion(true);
    for _ in 0..5 {
        ui.frame(0.016);
    }
    ui
}

fn rect(ui: &Runtime<AppState>, key: &str) -> [f32; 4] {
    ui.elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(key) && !element.exiting)
        .unwrap_or_else(|| panic!("missing {key}"))
        .rect
}

fn click(ui: &mut Runtime<AppState>, key: &str) {
    let [x, y, w, h] = rect(ui, key);
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    ui.pointer_move(x, y);
    ui.pointer_down(x, y);
    ui.pointer_up(x, y);
    ui.frame(0.016);
    ui.frame(0.016);
}

fn press(ui: &mut Runtime<AppState>, key: Key) {
    ui.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    ui.frame(0.016);
}

#[test]
fn the_picker_shares_customize_state_but_not_the_accent() {
    let mut ui = appearance(1280.0, false);
    let opacity = ui.state.settings.background_opacity;
    click(&mut ui, "customize-square");
    let mixed = ui.state.settings.background_color.unwrap().hex();
    assert_eq!(ui.state.customize_color_input.text, mixed);
    click(&mut ui, "accent-colour-purple");
    press(&mut ui, Key::Right);
    assert_eq!(ui.state.settings.accent_color, AccentColor::Pink);
    click(&mut ui, "background-reset");
    assert!(ui.state.settings.background_color.is_none());
    assert!(ui.state.customize_color_input.text.is_empty());
    assert_eq!(ui.state.settings.accent_color, AccentColor::Pink);
    assert_eq!(ui.state.settings.background_opacity, opacity);
}

#[test]
fn narrow_picker_stacks_without_overflow_and_accepts_rgb() {
    let mut ui = appearance(640.0, true);
    let [left, _, width, _] = rect(&ui, "setting-window-colour");
    let [_, top, _, height] = rect(&ui, "customize-square");
    assert!(rect(&ui, "customize-hue")[1] >= top + height);
    for key in ["customize-square", "customize-hue", "customize-color-code"] {
        let [x, _, w, _] = rect(&ui, key);
        assert!(
            w > 0.0 && x >= left - 1.0 && x + w <= left + width + 1.0,
            "{key}"
        );
    }
    click(&mut ui, "settings-background-color-input");
    ui.paste("rgb(9, 80, 255)");
    ui.frame(0.016);
    assert_eq!(ui.state.settings.background_color.unwrap().hex(), "#0950ff");
    assert_eq!(ui.state.customize_color_input.text, "rgb(9, 80, 255)");
}

#[test]
fn material_slider_endpoints_preserve_the_inverse_tint() {
    let mut ui = appearance(1280.0, false);
    ui.update(|state, _| state.settings.glass_enabled = true);
    ui.frame(0.016);
    click(&mut ui, "transparency-slider");
    press(&mut ui, Key::End);
    assert_eq!(ui.state.settings.tint_opacity, 0);
    press(&mut ui, Key::Home);
    assert_eq!(ui.state.settings.tint_opacity, 100);
}

#[test]
fn the_colour_pickers_belong_to_the_custom_theme_and_other_themes_hide_them() {
    let mut ui = appearance(1280.0, false);
    assert!(ui.find("customize-square").is_some());
    click(&mut ui, "theme-midnight");
    assert_eq!(ui.state.settings.themes.default_id(), "midnight");
    assert!(ui.find("customize-square").is_none());
    assert!(ui.find("accent-colour-purple").is_none());
    click(&mut ui, "theme-elaris");
    assert!(ui.find("customize-square").is_some());
}

/// Presses the middle of `key`, drags it by `dx` and `dy`, then presses Escape before
/// releasing. Returns the background as the drag left it, before Escape.
fn escape_mid_drag(
    ui: &mut Runtime<AppState>,
    key: &str,
    dx: f32,
    dy: f32,
) -> (Option<BackgroundColor>, u8) {
    let [x, y, w, h] = rect(ui, key);
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    ui.pointer_move(x, y);
    ui.pointer_down(x, y);
    ui.pointer_move(x + dx, y + dy);
    ui.frame(0.016);
    let dragged = (
        ui.state.settings.background_color,
        ui.state.settings.background_opacity,
    );
    press(ui, Key::Escape);
    ui.pointer_up(x + dx, y + dy);
    ui.frame(0.016);
    dragged
}

#[test]
fn escape_during_a_colour_square_drag_puts_the_default_theme_back() {
    let mut ui = appearance(1280.0, false);
    assert_eq!(ui.state.settings.background_color, None);
    let (dragged, _) = escape_mid_drag(&mut ui, "customize-square", 40.0, -30.0);
    assert!(dragged.is_some(), "the drag picks a colour");
    assert_eq!(ui.state.settings.background_color, None);
    assert!(ui.state.customize_color_input.text.is_empty());
}

#[test]
fn escape_during_a_hue_drag_puts_the_exact_colour_back() {
    let mut ui = appearance(1280.0, false);
    // Near the top of the range, where the slider's position maps back to a different hue.
    let picked = BackgroundColor {
        hue: 3517,
        saturation: 613,
        value: 427,
    };
    ui.update(|state, _| state.settings.background_color = Some(picked));
    ui.frame(0.016);
    let (dragged, _) = escape_mid_drag(&mut ui, "customize-hue", -60.0, 0.0);
    assert_ne!(dragged, Some(picked), "the drag changes the hue");
    assert_eq!(ui.state.settings.background_color, Some(picked));
}

#[test]
fn escape_during_a_hue_drag_puts_the_default_theme_back() {
    let mut ui = appearance(1280.0, false);
    let (dragged, _) = escape_mid_drag(&mut ui, "customize-hue", -60.0, 0.0);
    assert!(dragged.is_some(), "the drag picks a colour");
    assert_eq!(ui.state.settings.background_color, None);
}

#[test]
fn escape_during_an_opacity_drag_keeps_the_colour_and_puts_the_opacity_back() {
    let mut ui = appearance(1280.0, false);
    let picked = BackgroundColor {
        hue: 300,
        saturation: 450,
        value: 700,
    };
    ui.update(|state, _| state.settings.background_color = Some(picked));
    ui.frame(0.016);
    let opacity = ui.state.settings.background_opacity;
    let (_, dragged) = escape_mid_drag(&mut ui, "customize-opacity-slider", -50.0, 0.0);
    assert_ne!(dragged, opacity, "the drag moves the opacity");
    assert_eq!(ui.state.settings.background_color, Some(picked));
    assert_eq!(ui.state.settings.background_opacity, opacity);
}

#[test]
fn escape_during_an_opacity_drag_takes_back_the_colour_it_set() {
    let mut ui = appearance(1280.0, false);
    let opacity = ui.state.settings.background_opacity;
    let (color, dragged) = escape_mid_drag(&mut ui, "customize-opacity-slider", -50.0, 0.0);
    assert!(color.is_some() && dragged != opacity, "the drag sets both");
    assert_eq!(ui.state.settings.background_color, None);
    assert_eq!(ui.state.settings.background_opacity, opacity);
}

#[test]
fn a_cancelled_press_puts_back_the_colour_it_jumped_from() {
    let mut ui = appearance(1280.0, false);
    let picked = BackgroundColor {
        hue: 1200,
        saturation: 900,
        value: 150,
    };
    ui.update(|state, _| state.settings.background_color = Some(picked));
    ui.frame(0.016);
    // A press alone jumps the colour to the pointer; the window losing focus then cancels it.
    let [x, y, w, h] = rect(&ui, "customize-square");
    ui.pointer_down(x + w * 0.2, y + h * 0.2);
    ui.frame(0.016);
    assert_ne!(ui.state.settings.background_color, Some(picked));
    ui.window_focus(false);
    ui.frame(0.016);
    assert_eq!(ui.state.settings.background_color, Some(picked));
}

#[test]
fn a_released_colour_drag_keeps_its_colour() {
    let mut ui = appearance(1280.0, false);
    let [x, y, w, h] = rect(&ui, "customize-square");
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    ui.pointer_move(x, y);
    ui.pointer_down(x, y);
    ui.pointer_move(x + 40.0, y - 30.0);
    ui.frame(0.016);
    let dragged = ui.state.settings.background_color;
    ui.pointer_up(x + 40.0, y - 30.0);
    ui.frame(0.016);
    assert!(dragged.is_some());
    assert_eq!(ui.state.settings.background_color, dragged);
}
