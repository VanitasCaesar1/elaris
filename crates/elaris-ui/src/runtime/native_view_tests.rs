use crate::{Cx, El, NativeButton, Runtime, el, text};

#[derive(Default)]
struct State {
    mounted: bool,
    presses: u32,
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    let native = state.mounted.then(|| {
        cx.native_view(
            "native",
            NativeButton::new(if state.presses == 0 { "Increment" } else { "Again" })
                .fallback(text("Increment").size(120.0, 30.0)),
        )
        .on_press(|state: &mut State| state.presses += 1)
    });
    crate::row().w_full().h_full().child(el().grow(1.0)).children(native)
}

#[test]
fn native_view_keeps_keyed_node_and_dispatches_press_to_runtime_state() {
    let mut rt = Runtime::new(State { mounted: true, presses: 0 }, view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    let first = rt.tree.nodes.iter().find(|node| node.key.as_deref() == Some("native")).unwrap().id;
    let rect = rt.core().native_view_rect("native").unwrap();
    assert_eq!(rect[2..], [120.0, 30.0]);

    assert!(rt.core_mut().queue_native_press("native"));
    rt.frame(0.01);
    assert_eq!(rt.state.presses, 1);
    assert_eq!(rt.core().native_views()[0].title, "Again", "native properties follow the state rebuild");
    let after = rt.tree.nodes.iter().find(|node| node.key.as_deref() == Some("native")).unwrap().id;
    assert_eq!(first, after, "a state rerender reuses the keyed element identity");
}

#[test]
fn removing_native_view_releases_its_declaration_and_callback_target() {
    let mut rt = Runtime::new(State { mounted: true, presses: 0 }, view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    rt.update(|state, _| state.mounted = false);
    rt.frame(0.01);

    assert!(rt.core().native_views().is_empty());
    assert!(rt.core().native_view_node("native").is_none());
    assert!(!rt.core_mut().queue_native_press("native"), "a removed native key cannot dispatch stale actions");
}

#[test]
fn native_view_geometry_tracks_responsive_layout_commits() {
    let mut rt = Runtime::new(State { mounted: true, presses: 0 }, view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    let initial = rt.core().native_view_rect("native").unwrap();
    rt.set_viewport((360.0, 180.0), 2.0);
    rt.frame(0.01);
    let resized = rt.core().native_view_rect("native").unwrap();

    assert_eq!(initial[2..], [120.0, 30.0]);
    assert_eq!(resized[2..], [120.0, 30.0]);
    assert_ne!(initial, resized, "committed position follows the resized Elaris layout");
}

#[cfg(target_os = "macos")]
#[test]
fn native_view_fallback_does_not_duplicate_the_appkit_accessibility_element() {
    let mut rt = Runtime::new(State { mounted: true, presses: 0 }, view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);

    assert!(rt.accessibility_tree().nodes.iter().all(|(_, node)| node.author_id() != Some("native")));
}
