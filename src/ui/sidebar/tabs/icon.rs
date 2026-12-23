// SPDX-License-Identifier: GPL-3.0-only

//! The leading mark: favicon, page glyph, spinner, or a sleep indicator. Sleeping tabs use a
//! greyscale favicon when available; favourites always keep theirs in colour. The speaker button
//! sits beside the mark.

use elaris_ui::{El, el, icon, row};

use crate::app::AppState;
use crate::tab::{Tab, TabSection};
use crate::ui::components::controls::icon_button_frame;
use crate::ui::icons;
use crate::ui::theme::{self, Theme};

pub(in crate::ui) fn tab_icon(
    state: &AppState,
    tab: &Tab,
    active: bool,
    size: f32,
    theme: &Theme,
) -> El {
    let color = if active { theme.text } else { theme.text_muted };
    if looks_asleep(tab) {
        if let Some(favicon) = tab.sleeping_favicon() {
            return el().size(size, size).center().pixels(favicon);
        }
        return icon(&icons::BED, size).color(color).label("Hibernated");
    }
    if tab.loading {
        let mark = icon(&icons::LOADING, size).color(color).label("Loading");
        return if state.reduced_motion() {
            mark
        } else {
            mark.looping(elaris_ui::LoopSpec::rotation(theme::LOADING_PERIOD))
        };
    }
    if let Some(favicon) = &tab.favicon {
        return el().size(size, size).center().pixels(favicon);
    }
    let glyph = crate::ui::internal::page_icon(tab.internal.as_ref());
    icon(glyph, size).color(color)
}

/// `leading`, followed by a speaker button while the tab plays sound or is muted. Pressing it mutes
/// or unmutes the tab.
pub(in crate::ui) fn with_audio(leading: El, tab: &Tab, active: bool, theme: &Theme) -> El {
    if !tab.playing_audio && !tab.muted {
        return leading;
    }
    let id = tab.id();
    let (glyph, label) = if tab.muted {
        (&icons::MUTED, "Unmute tab")
    } else {
        (&icons::AUTOPLAY, "Mute tab")
    };
    let color = if active { theme.text } else { theme.text_muted };
    let button = icon_button_frame(
        &format!("audio-{}", id.raw()),
        label,
        theme::AUDIO_BUTTON,
        theme,
    )
    .hover(theme.hover)
    .child(icon(glyph, theme::AUDIO_ICON).color(color))
    .on_press(move |state: &mut AppState| state.browser.toggle_muted(id));
    row()
        .center_y()
        .gap(theme::AUDIO_GAP)
        .child(leading)
        .child(button)
}

/// Fades a sleeping tab, so the tabs still holding memory stand out.
pub(in crate::ui) fn dim_if_asleep(element: El, tab: &Tab) -> El {
    if looks_asleep(tab) {
        element.opacity(theme::ASLEEP_OPACITY)
    } else {
        element
    }
}

/// Whether the tab shows that it sleeps. Favourites never do: people find them by their icons.
fn looks_asleep(tab: &Tab) -> bool {
    tab.asleep && tab.section() != TabSection::Favourite
}

#[cfg(test)]
mod tests {
    use elaris_ui::{Env, Runtime};

    use super::*;
    use crate::engine::TabUpdate;

    fn favicon() -> TabUpdate {
        TabUpdate::Favicon(Some(elaris::engine_api::Favicon {
            width: 1,
            height: 1,
            rgba: vec![255, 0, 0, 255],
        }))
    }

    #[test]
    fn favourites_keep_their_favicon_at_full_strength_while_asleep_or_unloaded() {
        let mut state = AppState::new(Some("https://active.example/"));
        let [asleep, unloaded, regular] = [
            "https://asleep.example/",
            "https://unloaded.example/",
            "https://regular.example/",
        ]
        .map(|url| state.browser.open_tab(url).unwrap());
        for (index, tab) in [asleep, unloaded].into_iter().enumerate() {
            state
                .browser
                .move_tab_to(tab, TabSection::Favourite, index)
                .unwrap();
        }
        // Pinned before its favicon arrived, so its pinned page saved none.
        state.browser.tab_mut(unloaded).unwrap().update(favicon());
        state.browser.reset_to_pinned_page(unloaded, true).unwrap();
        for tab in [asleep, regular] {
            let tab = state.browser.tab_mut(tab).unwrap();
            tab.update(favicon());
            tab.asleep = true;
        }
        for tab in [asleep, unloaded] {
            let tab = state.browser.tab(tab).unwrap();
            assert!(tab.asleep && tab.favicon.is_some());
            assert!(!looks_asleep(tab));
        }
        assert!(looks_asleep(state.browser.tab(regular).unwrap()));

        let mut runtime = Runtime::new(state, crate::ui::view, (1000.0, 640.0), Env::default());
        runtime.set_system_reduced_motion(true);
        runtime.frame(0.0);
        runtime.frame(0.5);
        for tab in [asleep, unloaded] {
            let (_, opacity) = runtime
                .presented(&format!("favourite-{}", tab.raw()))
                .unwrap();
            assert_eq!(opacity, 1.0);
            let icon = runtime
                .elements()
                .into_iter()
                .find(|element| element.key == Some(format!("favourite-icon-{}", tab.raw())))
                .unwrap();
            assert_ne!(icon.label.as_deref(), Some("Hibernated"));
        }
        let (_, opacity) = runtime
            .presented(&format!("tab-{}", regular.raw()))
            .unwrap();
        assert_eq!(opacity, theme::ASLEEP_OPACITY);
    }

    #[test]
    fn a_sleeping_tab_is_composited_apart_only_under_the_pointer() {
        let mut state = AppState::new(Some("https://active.example/"));
        let active = state.browser.active_tab().unwrap().id();
        let tabs = (0..8)
            .map(|index| {
                let id = state
                    .browser
                    .open_tab(&format!("https://site-{index}.example/"))
                    .unwrap();
                let tab = state.browser.tab_mut(id).unwrap();
                tab.update(favicon());
                // Some titles fit their row and some are cut.
                tab.update(TabUpdate::Title(
                    "Weekly planning ".repeat(1 + index % 2 * 6),
                ));
                id
            })
            .collect::<Vec<_>>();
        state.browser.activate_tab(active);
        let mut window = Runtime::new(state, crate::ui::view, (1000.0, 640.0), Env::new(true, 2.0));
        window.set_system_reduced_motion(true);
        let layers = |window: &mut Runtime<AppState>| {
            for _ in 0..30 {
                window.frame(1.0 / 60.0);
            }
            window
                .instances
                .iter()
                .filter(|draw| draw.kind() == Some(elaris_ui::render::Kind::Layer))
                .count()
        };
        let awake = layers(&mut window);
        window.update(|state, _| {
            for &tab in &tabs {
                state.browser.tab_mut(tab).unwrap().asleep = true;
            }
        });
        assert_eq!(layers(&mut window), awake, "sleeping tabs at rest");
        for tab in &tabs {
            let ([x, y, w, h], opacity) = window.presented(&format!("tab-{}", tab.raw())).unwrap();
            assert_eq!(opacity, theme::ASLEEP_OPACITY);
            window.pointer_move(x + w / 2.0, y + h / 2.0);
            assert_eq!(layers(&mut window), awake + 1, "only the row with a fill");
        }
        window.pointer_leave();
        assert_eq!(layers(&mut window), awake);
    }

    /// Scratch: a window whose tabs have `titles`, all but the first asleep if `asleep`.
    fn window_of(titles: &[&str], asleep: bool, dark: bool, scale: f32) -> (Runtime<AppState>, Vec<crate::tab::TabId>) {
        let mut state = AppState::new(Some("https://active.example/"));
        state.settings.glass_enabled = false;
        let active = state.browser.active_tab().unwrap().id();
        let tabs = titles
            .iter()
            .enumerate()
            .map(|(index, title)| {
                let id = state.browser.open_tab(&format!("https://site-{index}.example/")).unwrap();
                let tab = state.browser.tab_mut(id).unwrap();
                tab.update(favicon());
                tab.update(TabUpdate::Title((*title).into()));
                tab.asleep = asleep;
                id
            })
            .collect();
        state.browser.activate_tab(active);
        let mut window = Runtime::new(state, crate::ui::view, (1000.0, 640.0), Env::new(dark, scale));
        window.set_system_reduced_motion(true);
        (window, tabs)
    }

    fn told(what: &str, window: &Runtime<AppState>, passes: usize) {
        use elaris_ui::render::Kind;
        let layers = window.instances.iter().filter(|draw| draw.kind() == Some(Kind::Layer)).collect::<Vec<_>>();
        eprintln!("FOLD-REVIEW {what}: {} records, {} layer scopes, {passes} extra passes", window.instances.len(), layers.len());
        for l in layers.iter().take(12) {
            eprintln!("FOLD-REVIEW   layer rect={:?} opacity={} radii={:?} params={:?} turn={} clip={:?} fade={:?}", l.rect, l.fill[3], l.radii, l.params, l.border[1], l.clip, l.fade);
        }
    }

    fn base64(bytes: &[u8]) -> String {
        const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for c in bytes.chunks(3) {
            let v = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
            for k in 0..4 {
                out.push(if k <= c.len() { ABC[(v >> (18 - 6 * k)) as usize & 63] as char } else { '=' });
            }
        }
        out
    }

    fn crop(pixels: &[u8], width: usize, [x0, y0, x1, y1]: [usize; 4]) -> Vec<u8> {
        (y0..y1).flat_map(|y| pixels[(y * width + x0) * 4..(y * width + x1) * 4].to_vec()).collect()
    }

    #[test]
    fn fold_review_layers_of_a_starting_window() {
        use elaris_ui::render::{FOLD_OFF, Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer};
        let Some(gpu) = Gpu::test_headless() else { return };
        let titles = ["Weekly planning", "Release notes", "A title much too long for the width of its row in the sidebar", "Mail"];
        for off in [false, true] {
            FOLD_OFF.store(off, std::sync::atomic::Ordering::Relaxed);
            for asleep in [false, true] {
                let (mut window, tabs) = window_of(&titles, asleep, true, 2.0);
                let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
                let target = Offscreen::new(&gpu.device, 2000, 1280);
                let what = format!("fold={} asleep={asleep}", !off);
                let mut shoot = |window: &mut Runtime<AppState>, when: &str, frames: usize| {
                    for _ in 0..frames {
                        window.frame(1.0 / 60.0);
                    }
                    renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, window);
                    told(&format!("{what} {when}"), window, renderer.layer_stats().extra_passes);
                };
                shoot(&mut window, "first frame", 1);
                shoot(&mut window, "at rest", 60);
                let ([x, y, w, h], _) = window.presented(&format!("tab-{}", tabs[1].raw())).unwrap();
                window.pointer_move(x + w / 2.0, y + h / 2.0);
                shoot(&mut window, "first frame under the pointer", 1);
                shoot(&mut window, "under the pointer", 60);
                window.pointer_leave();
                shoot(&mut window, "after it left", 60);
            }
        }
        FOLD_OFF.store(false, std::sync::atomic::Ordering::Relaxed);
    }

    #[test]
    fn fold_review_sleeping_tabs_look_as_in_layers() {
        use elaris_ui::render::{FOLD_OFF, Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer};
        let Some(gpu) = Gpu::test_headless() else { return };
        let titles = [
            "Weekly planning",
            "GitHub - pull requests",
            "AVATAR: The Way of Water",
            "r/programming (3)",
            "\u{648}\u{6cc}\u{6a9}\u{6cc}\u{200c}\u{67e}\u{62f}\u{6cc}\u{627}\u{60c} \u{62f}\u{627}\u{646}\u{634}\u{646}\u{627}\u{645}\u{647}\u{654} \u{622}\u{632}\u{627}\u{62f}",
            "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645}",
            "\u{935}\u{93f}\u{915}\u{93f}\u{92a}\u{940}\u{921}\u{93f}\u{92f}\u{93e} \u{90f}\u{915} \u{92e}\u{941}\u{915}\u{94d}\u{924} \u{91c}\u{94d}\u{91e}\u{93e}\u{928}\u{915}\u{94b}\u{936}",
            "\u{989}\u{987}\u{995}\u{9bf}\u{9aa}\u{9bf}\u{9a1}\u{9bf}\u{9af}\u{9bc}\u{9be}",
        ];
        for (dark, scale) in [(true, 2.0f32), (false, 2.0), (true, 1.0)] {
            let size = ((1000.0 * scale) as u32, (640.0 * scale) as u32);
            let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
            let target = Offscreen::new(&gpu.device, size.0, size.1);
            let mut shots = Vec::new();
            let mut rects = Vec::new();
            for off in [false, true] {
                FOLD_OFF.store(off, std::sync::atomic::Ordering::Relaxed);
                let (mut window, tabs) = window_of(&titles, true, dark, scale);
                for _ in 0..90 {
                    window.frame(1.0 / 60.0);
                }
                renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, &mut window);
                told(&format!("titles dark={dark} scale={scale} fold={}", !off), &window, renderer.layer_stats().extra_passes);
                shots.push(target.read(&gpu.device));
                rects = tabs.iter().map(|tab| window.presented(&format!("tab-{}", tab.raw())).map(|(rect, _)| rect)).collect();
            }
            FOLD_OFF.store(false, std::sync::atomic::Ordering::Relaxed);
            let width = size.0 as usize;
            for (title, rect) in titles.iter().zip(&rects) {
                let Some([x, y, w, h]) = *rect else { eprintln!("FOLD-REVIEW   {title:?}: not on screen"); continue };
                let at = [(x * scale) as usize, (y * scale) as usize, ((x + w) * scale) as usize, ((y + h) * scale) as usize];
                let (fold, layer) = (crop(&shots[0], width, at), crop(&shots[1], width, at));
                let far = fold.chunks_exact(4).zip(layer.chunks_exact(4)).map(|(a, b)| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap()).collect::<Vec<_>>();
                let over = |by: u8| far.iter().filter(|&&d| d > by).count();
                eprintln!("FOLD-REVIEW   {title:?} dark={dark} scale={scale}: worst {} levels, {} pixels by more than 2, {} by more than 16, {} by more than 32", far.iter().max().unwrap(), over(2), over(16), over(32));
            }
            if dark && scale == 2.0 {
                let (Some(Some(first)), Some(Some(last))) = (rects.get(4), rects.last()) else { continue };
                let at = [(first[0] * scale) as usize, (first[1] * scale) as usize, ((first[0] + first[2]) * scale) as usize, ((last[1] + last[3]) * scale) as usize];
                for (name, shot) in ["folded", "layered"].iter().zip(&shots) {
                    let path = std::env::temp_dir().join(format!("fold-review-{name}.png"));
                    elaris_ui::render::write_png(&path, (at[2] - at[0]) as u32, (at[3] - at[1]) as u32, &crop(shot, width, at)).unwrap();
                    eprintln!("FOLD-REVIEW-PNG {name} {}", base64(&std::fs::read(&path).unwrap()));
                }
            }
        }
    }

    /// Scratch: the same comparison with the interface font a user picks in the settings.
    #[test]
    fn fold_fonts_sleeping_tabs_in_a_chosen_font() {
        use elaris_ui::render::{FOLD_OFF, Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer};
        let Some(gpu) = Gpu::test_headless() else { return };
        let mut fonts = vec![elaris_core::settings::DEFAULT_FONT.to_owned()];
        fonts.extend(std::env::var("FOLD_FONTS").unwrap_or_default().split(';').map(str::trim).filter(|font| !font.is_empty()).map(str::to_owned));
        let titles = [
            "Weekly planning",
            "hello world",
            "New tab",
            "\u{938}\u{92e}\u{93e}\u{91a}\u{93e}\u{930} \u{92d}\u{93e}\u{930}\u{924}",
            "\u{928}\u{92f}\u{93e} \u{91f}\u{948}\u{92c}",
            "\u{9ac}\u{9be}\u{982}\u{9b2}\u{9be} \u{996}\u{9ac}\u{9b0}",
            "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645}",
            "\u{627}\u{631}\u{62f}\u{648} \u{648}\u{6cc}\u{6a9}\u{6cc}\u{67e}\u{6cc}\u{688}\u{6cc}\u{627}",
        ];
        for (index, font) in fonts.iter().enumerate() {
            for scale in [1.0f32, 1.25, 1.5, 2.0] {
                let size = ((1000.0 * scale) as u32, (640.0 * scale) as u32);
                let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
                let target = Offscreen::new(&gpu.device, size.0, size.1);
                let (mut shots, mut rects, mut passes) = (Vec::new(), Vec::new(), Vec::new());
                for off in [false, true] {
                    FOLD_OFF.store(off, std::sync::atomic::Ordering::Relaxed);
                    let (mut window, tabs) = window_of(&titles, true, true, scale);
                    window.update(|_, tx| AppState::apply_interface_font(tx, font));
                    for _ in 0..90 {
                        window.frame(1.0 / 60.0);
                    }
                    renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, &mut window);
                    passes.push(renderer.layer_stats().extra_passes);
                    shots.push(target.read(&gpu.device));
                    rects = tabs.iter().map(|tab| window.presented(&format!("tab-{}", tab.raw())).map(|(rect, _)| rect)).collect();
                }
                FOLD_OFF.store(false, std::sync::atomic::Ordering::Relaxed);
                eprintln!("FOLD-FONTS {font:?} scale={scale}: {} extra passes folded, {} in layers", passes[0], passes[1]);
                let width = size.0 as usize;
                for (title, rect) in titles.iter().zip(&rects) {
                    let Some([x, y, w, h]) = *rect else { eprintln!("FOLD-FONTS   {title:?}: not on screen"); continue };
                    let at = [(x * scale) as usize, (y * scale) as usize, ((x + w) * scale) as usize, ((y + h) * scale) as usize];
                    let (fold, layer) = (crop(&shots[0], width, at), crop(&shots[1], width, at));
                    let far = fold.chunks_exact(4).zip(layer.chunks_exact(4)).map(|(a, b)| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap()).collect::<Vec<_>>();
                    let over = |by: u8| far.iter().filter(|&&d| d > by).count();
                    eprintln!("FOLD-FONTS   {font:?} {title:?} scale={scale}: worst {} levels, {} pixels by more than 2, {} by more than 8, {} by more than 16", far.iter().max().unwrap(), over(2), over(8), over(16));
                }
                if scale == 2.0 && index < 3 {
                    let (Some(Some(first)), Some(Some(last))) = (rects.first(), rects.last()) else { continue };
                    let at = [(first[0] * scale) as usize, (first[1] * scale) as usize, ((first[0] + first[2]) * scale) as usize, ((last[1] + last[3]) * scale) as usize];
                    for (name, shot) in ["folded", "layered"].iter().zip(&shots) {
                        let path = std::env::temp_dir().join(format!("fold-fonts-{name}.png"));
                        elaris_ui::render::write_png(&path, (at[2] - at[0]) as u32, (at[3] - at[1]) as u32, &crop(shot, width, at)).unwrap();
                        eprintln!("FOLD-FONTS-PNG {index}-{name} {}", base64(&std::fs::read(&path).unwrap()));
                    }
                }
            }
        }
    }
}
