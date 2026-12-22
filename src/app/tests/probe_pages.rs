// SPDX-License-Identifier: GPL-3.0-only

//! Scratch: how many layers Elaris's own pages take.

use elaris_ui::{Env, Runtime};

use super::*;

const SIZE: (f32, f32) = (1100.0, 760.0);

#[test]
fn probe_pages_take_layers() {
    for scale in [1.0, 1.25, 2.0] {
        for (route, list) in [
            ("elaris://settings", "settings-scroll"),
            ("elaris://bookmarks", crate::ui::BOOKMARKS_SCROLL),
            ("elaris://history", ""),
            ("elaris://downloads", ""),
            ("elaris://extensions", ""),
            ("elaris://about", ""),
            ("elaris://newtab", ""),
        ] {
            let mut state = AppState::new_in(&crate::profiles::ProfileShared::detached(), Some(route));
            state.settings.glass_enabled = false;
            let page = state.browser.active_tab().unwrap().id();
            for index in 0..30 {
                state.browser.open_tab(&format!("https://example.com/{index}")).unwrap();
            }
            state.browser.activate_tab(page);
            let mut runtime = Runtime::new(state, crate::ui::view, SIZE, Env::new(true, scale));
            for _ in 0..90 {
                runtime.frame(1.0 / 60.0);
            }
            let mut line = Vec::new();
            for to in [0.0, 60.0, 203.0, 611.5] {
                if !list.is_empty() {
                    runtime.update_if(|_, tx| {
                        tx.scroll_to_instant(list.to_owned(), 0.0, to);
                        false
                    });
                    runtime.frame(1.0 / 60.0);
                    runtime.frame(1.0 / 60.0);
                }
                let (count, area) = runtime.probe_layers((SIZE.0 * scale, SIZE.1 * scale));
                line.push(format!("{count} ({:.1} MB)", area as f64 * 8.0 / 1e6));
                if list.is_empty() {
                    break;
                }
            }
            println!("PROBE layers {route} {scale}x: {}", line.join(", "));
        }
    }
}
