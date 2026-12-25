// SPDX-License-Identifier: GPL-3.0-only

use super::AppState;
use elaris_session::internal::InternalPage;
use elaris_ui::{Env, Key, KeyEvent, Runtime};

fn settle(ui: &mut Runtime<AppState>) {
    ui.frame(0.0);
    ui.frame(1.0);
    ui.frame(0.0);
}

fn page(size: (f32, f32)) -> Runtime<AppState> {
    let shared = crate::profiles::ProfileShared::detached();
    let state = AppState::new_in(&shared, Some(InternalPage::Gallery.address()));
    let mut ui = Runtime::new(state, crate::ui::view, size, Env::default());
    settle(&mut ui);
    ui
}

fn press(ui: &mut Runtime<AppState>, key: &str, position: f32) {
    let ([x, y, w, h], _) = ui.presented(key).unwrap_or_else(|| panic!("missing {key}"));
    let (x, y) = (x + w * position, y + h * 0.5);
    ui.pointer_move(x, y);
    ui.pointer_down(x, y);
    ui.pointer_up(x, y);
    settle(ui);
}

#[test]
fn typing_the_gallery_address_opens_the_local_page() {
    let shared = crate::profiles::ProfileShared::detached();
    let mut state = AppState::new_in(&shared, None);
    state.open_omnibox(crate::omnibox::Mode::New);
    let mut ui = Runtime::new(state, crate::ui::view, (960.0, 720.0), Env::default());
    ui.frame(0.0);
    for key in [Key::Text("elaris://gallery".into()), Key::Enter] {
        ui.key(KeyEvent {
            key,
            mods: Default::default(),
        });
        ui.frame(0.0);
    }
    settle(&mut ui);
    let tab = ui.state.browser.active_tab().unwrap();
    assert!(tab.is_internal());
    assert_eq!(tab.display_address(), Some(InternalPage::Gallery.address()));
    assert!(!ui.state.omnibox.open);
    assert!(ui.presented("gallery-preview").is_some());
}

#[test]
fn gallery_fallbacks_change_the_same_scene_and_reset_in_place() {
    let mut ui = page((1280.0, 860.0));
    assert_eq!(ui.state.gallery.title(), "Afterglow");
    press(&mut ui, "gallery-0-next", 0.5);
    assert_eq!(ui.state.gallery.title(), "Blue hour");
    assert_eq!(ui.state.gallery.scene, 1);
    if cfg!(target_os = "macos") {
        press(&mut ui, "gallery-renderer", 0.75);
        assert!(!ui.state.gallery.native);
        assert_eq!(ui.state.gallery.title(), "Blue hour");
    }
    press(&mut ui, "gallery-0-palette", 0.84);
    assert_eq!(ui.state.gallery.title(), "Daydream");
    press(&mut ui, "gallery-reset", 0.5);
    assert_eq!(ui.state.gallery.title(), "Afterglow");
    assert_eq!(ui.state.gallery.scene, 0);
    assert!(!ui.state.gallery.native);
}

#[test]
fn rune_stepper_only_changes_the_count_when_stars_are_visible() {
    let mut ui = page((1280.0, 1060.0));
    if cfg!(target_os = "macos") {
        press(&mut ui, "gallery-renderer", 0.75);
    }
    press(&mut ui, "gallery-0-count", 0.85);
    assert_eq!(ui.state.gallery.count, 13);
    press(&mut ui, "gallery-0-stars", 0.5);
    assert!(!ui.state.gallery.stars);
    press(&mut ui, "gallery-0-count", 0.85);
    assert_eq!(ui.state.gallery.count, 13);
    press(&mut ui, "gallery-0-stars", 0.5);
    press(&mut ui, "gallery-0-count", 0.15);
    assert_eq!(ui.state.gallery.count, 12);
}

#[test]
fn short_windows_can_scroll_the_preview_out_of_the_way() {
    let mut ui = page((720.0, 360.0));
    let ([x, y, w, h], _) = ui.presented("gallery-scroll").unwrap();
    assert!(h >= 180.0 && y + h <= 360.0);
    ui.wheel(x + w * 0.5, y + h * 0.5, -1800.0);
    settle(&mut ui);
    let ([_, top, _, height], _) = ui.presented("gallery-0-gauge").unwrap();
    assert!(
        top >= y && top + height <= y + h,
        "gauge at {top} in {y}..{}",
        y + h
    );
}

#[test]
fn gallery_controls_fit_both_compact_and_regular_columns() {
    for size in [(640.0, 860.0), (1280.0, 860.0)] {
        let ui = page(size);
        let ([left, _, width, _], _) = ui.presented("gallery-preview").unwrap();
        for id in [
            "next", "palette", "sky", "light", "name", "scene", "stars", "count", "progress",
            "gauge",
        ] {
            let ([x, _, w, h], _) = ui.presented(&format!("gallery-0-{id}")).unwrap();
            assert!(
                w > 0.0 && h > 0.0 && x >= left - 1.0 && x + w <= left + width + 1.0,
                "{id} spans {x}..{} outside the {width} pt gallery at {left}",
                x + w
            );
        }
    }
}
