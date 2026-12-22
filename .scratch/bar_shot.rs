use super::*;
use elaris_core::settings::AddressBarPosition;
use elaris_ui::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer, write_png};
use elaris_ui::{Env, Runtime};

#[test]
fn bar_shots() {
    let dir = std::path::PathBuf::from(std::env::var_os("BAR_SHOTS").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let gpu = Gpu::headless();
    for dark in [true, false] {
        for scale in [1.0f32, 1.5, 2.0] {
            for (place, key, position) in [
                ("sidebar", "sidebar-address-loading", AddressBarPosition::Sidebar),
                ("toolbar", "address-loading", AddressBarPosition::Toolbar),
            ] {
                let mut state = AppState::new(Some("https://example.org/"));
                state.settings.glass_enabled = false;
                state.set_address_bar(position);
                let tab = state.browser.active_tab().unwrap().id();
                let size = (1000.0f32, 420.0f32);
                let mut window = Runtime::new(state, crate::ui::view, size, Env::new(dark, scale));
                window.poll = Some(crate::app::poll);
                for _ in 0..90 {
                    window.frame(1.0 / 60.0);
                }
                let (w, h) = ((size.0 * scale) as u32, (size.1 * scale) as u32);
                let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
                let target = Offscreen::new(&gpu.device, w, h);
                for progress in [0.1f32, 0.35, 0.6, 0.8] {
                    window.update(|state, _| {
                        state.browser.tab_mut(tab).unwrap().load_progress.value = progress;
                    });
                    for shot in 0..4 {
                        for _ in 0..17 {
                            window.frame(1.0 / 60.0);
                        }
                        renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, &mut window);
                        let stats = renderer.layer_stats();
                        let ([x, y, bw, bh], _) = window.presented(key).unwrap();
                        let edge = |v: f32, max: u32| (v * scale).round().clamp(0.0, max as f32) as u32;
                        let (x0, y0, x1, y1) = (edge(x - 4.0, w), edge(y - 4.0, h), edge(x + bw + 4.0, w), edge(y + bh + 4.0, h));
                        let all = target.read(&gpu.device);
                        let mut crop = Vec::new();
                        for row in y0..y1 {
                            crop.extend_from_slice(&all[((row * w + x0) * 4) as usize..((row * w + x1) * 4) as usize]);
                        }
                        let name = format!("{}-{scale}-{place}-{progress}-{shot}.png", if dark { "dark" } else { "light" });
                        println!("SHOT {name} {}x{} passes={} targets={} {stats:?}", x1 - x0, y1 - y0, stats.extra_passes, stats.targets);
                        write_png(&dir.join(name), x1 - x0, y1 - y0, &crop).unwrap();
                    }
                }
            }
        }
    }
}
