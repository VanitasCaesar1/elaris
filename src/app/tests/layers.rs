// SPDX-License-Identifier: GPL-3.0-only

//! What a window costs the GPU beyond its one pass. A layer is a texture of its own and at least
//! one more pass, on every frame that shows it.

use elaris_core::settings::AddressBarPosition;
use elaris_ui::render::Kind;
use elaris_ui::{Env, Runtime};

use super::*;

fn window(state: AppState) -> Runtime<AppState> {
    let mut window = Runtime::new(state, crate::ui::view, (1200.0, 760.0), Env::new(true, 2.0));
    window.poll = Some(crate::app::poll);
    window.frame(0.0);
    window.frame(1.0);
    window
}

fn layers(window: &Runtime<AppState>) -> usize {
    window
        .instances
        .iter()
        .filter(|draw| draw.kind() == Some(Kind::Layer))
        .count()
}

#[test]
fn a_loading_page_adds_no_layer_until_its_bar_fades_out() {
    for position in AddressBarPosition::ALL {
        let mut state = AppState::new(Some("https://example.org/"));
        state.set_address_bar(position);
        let tab = state.browser.active_tab().unwrap().id();
        let mut window = window(state);
        let (quiet, draws) = (layers(&window), window.instances.len());
        let reach = |window: &mut Runtime<AppState>, progress: f32| {
            window.update(|state, _| {
                state.browser.tab_mut(tab).unwrap().load_progress.value = progress;
            });
        };
        for progress in [0.1, 0.35, 0.6, 0.8] {
            reach(&mut window, progress);
            // Longer than one sweep of the pulse.
            for frame in 0..90 {
                window.frame(1.0 / 60.0);
                assert_eq!(
                    layers(&window),
                    quiet,
                    "{position:?} at {progress}, frame {frame}"
                );
            }
            assert!(
                window.instances.len() >= draws + 8,
                "{position:?} at {progress}: the bar and its lights are drawn"
            );
        }
        // Then the bar fades as one picture.
        reach(&mut window, 1.0);
        let most = (0..120)
            .map(|_| {
                window.frame(1.0 / 60.0);
                layers(&window)
            })
            .max();
        assert!(most <= Some(quiet + 1), "{position:?}: {most:?}");
        assert_eq!(
            (layers(&window), window.instances.len()),
            (quiet, draws),
            "{position:?}: once it is gone"
        );
    }
}
