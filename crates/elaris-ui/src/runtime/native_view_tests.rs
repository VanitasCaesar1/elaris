use crate::{Cx, El, NativeButton, Runtime, el, text};

#[derive(Default)]
struct State {
    mounted: bool,
    presses: u32,
    disabled: bool,
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    let native = state.mounted.then(|| {
        let mut button = cx.native_view(
            "native",
            NativeButton::new(if state.presses == 0 { "Increment" } else { "Again" })
                .fallback(text("Increment")),
        ).on_press(|state: &mut State| state.presses += 1);
        button = button.disabled(state.disabled);
        button
    });
    crate::row().w_full().h_full().child(el().grow(1.0)).children(native)
}

#[test]
fn native_view_keeps_keyed_node_and_dispatches_press_to_runtime_state() {
    let mut rt = Runtime::new(State { mounted: true, presses: 0, disabled: false }, view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    let first = rt.tree.nodes.iter().find(|node| node.key.as_deref() == Some("native")).unwrap().id;
    let rect = rt.core().native_view_rect("native").unwrap();
    assert!(rect[2] > 0.0 && rect[3] > 0.0, "intrinsic fallback content gives the control a layout size");

    assert!(rt.core_mut().queue_native_press("native"));
    rt.frame(0.01);
    assert_eq!(rt.state.presses, 1);
    assert_eq!(rt.core().native_views()[0].title, "Again", "native properties follow the state rebuild");
    let after = rt.tree.nodes.iter().find(|node| node.key.as_deref() == Some("native")).unwrap().id;
    assert_eq!(first, after, "a state rerender reuses the keyed element identity");
}

#[test]
fn removing_native_view_releases_its_declaration_and_callback_target() {
    let mut rt = Runtime::new(State { mounted: true, presses: 0, disabled: false }, view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    rt.update(|state, _| state.mounted = false);
    rt.frame(0.01);

    assert!(rt.core().native_views().is_empty());
    assert!(rt.core().native_view_node("native").is_none());
    assert!(!rt.core_mut().queue_native_press("native"), "a removed native key cannot dispatch stale actions");
}

#[test]
fn native_view_geometry_tracks_responsive_layout_commits() {
    let mut rt = Runtime::new(State { mounted: true, presses: 0, disabled: false }, view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    let initial = rt.core().native_view_rect("native").unwrap();
    rt.set_viewport((360.0, 180.0), 2.0);
    rt.frame(0.01);
    let resized = rt.core().native_view_rect("native").unwrap();

    assert!(initial[2] > 0.0 && initial[3] > 0.0);
    assert!(resized[2] > 0.0 && resized[3] > 0.0);
    assert_ne!(initial, resized, "committed position follows the resized Elaris layout");
}

#[test]
fn native_view_fallback_remains_accessible_when_no_native_host_is_available() {
    let mut rt = Runtime::new(State { mounted: true, presses: 0, disabled: false }, view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);

    assert!(rt.accessibility_tree().nodes.iter().any(|(_, node)| node.author_id() == Some("native")));
}

#[cfg(target_os = "macos")]
#[test]
fn native_fallback_leaves_accessibility_tree_when_native_host_is_ready() {
    let mut rt = Runtime::new(State { mounted: true, presses: 0, disabled: false }, view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    let hosted = rt.core().native_view_subtree("native");
    rt.core_mut().repaint_hosted_native_views(hosted);
    assert!(rt.accessibility_tree().nodes.iter().all(|(_, node)| node.author_id() != Some("native")));
}

#[test]
fn disabled_native_button_cannot_queue_a_press() {
    let mut rt = Runtime::new(State { mounted: true, presses: 0, disabled: true }, view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    assert!(!rt.core_mut().queue_native_press("native"));
    rt.frame(0.01);
    assert_eq!(rt.state.presses, 0);
    assert!(!rt.core().native_view_enabled("native"));
}

#[test]
fn native_button_width_and_height_overrides_set_layout_geometry() {
    let view = |_: &State, cx: &mut Cx<State>| {
        crate::row().w_full().h_full()
            .child(cx.native_view("native", NativeButton::new("Sized").width(170.0).height(44.0)))
            .child(crate::el().grow(1.0))
    };
    let mut rt = Runtime::new(State::default(), view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    let rect = rt.core().native_view_rect("native").unwrap();
    assert_eq!(rect[2..], [170.0, 44.0]);
}

#[test]
fn invisible_native_button_keeps_fallback_and_cannot_dispatch() {
    let view = |_: &State, cx: &mut Cx<State>| {
        crate::row().w_full().h_full()
            .child(cx.native_view("native", NativeButton::new("Hidden"))
                .on_press(|state: &mut State| state.presses += 1)
                .opacity(0.0))
    };
    let mut rt = Runtime::new(State::default(), view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    assert!(!rt.core().native_view_visible("native"));
    assert!(!rt.core_mut().queue_native_press("native"));
    assert!(rt.accessibility_tree().nodes.iter().all(|(_, node)| node.author_id() != Some("native")));
}
