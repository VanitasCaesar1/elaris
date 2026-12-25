use crate::{Cx, El, Env, NativeControlSize, NativeValue, Runtime, SwiftView, col, text};

#[derive(Default)]
struct State {
    alternate: bool,
    disabled: bool,
    input: String,
    messages: Vec<String>,
    values: Vec<NativeValue>,
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let component = if s.alternate { "Other" } else { "Counter" };
    let custom = SwiftView::custom(component, &s.input, text("Counter fallback")).enabled(!s.disabled);
    let slider = if s.alternate {
        SwiftView::stepper("Steps", 1.0, 0.0..=5.0, 1.0)
    } else {
        SwiftView::slider("Speed", 0.0, 0.0..=10.0)
    };
    col().w_full().children([
        cx.native_view("component", custom)
            .size(120.0, 30.0)
            .on_native_message_tx(|s: &mut State, message, _| s.messages.push(message)),
        cx.native_view("edit", SwiftView::text_field("Title", &s.input))
            .size(120.0, 30.0)
            .on_native_message(|s: &mut State, message| s.input = message),
        cx.native_view("number", slider)
            .size(120.0, 30.0)
            .on_native_value_change(|s: &mut State, value| s.values.push(value)),
        cx.native_view("choices", SwiftView::segmented("Speed", ["A", "B"], 0))
            .size(120.0, 30.0)
            .on_native_value_change(|s: &mut State, value| s.values.push(value)),
        cx.native_view("toggle", SwiftView::toggle("Enabled", false))
            .size(120.0, 30.0)
            .on_native_value_change(|s: &mut State, value| s.values.push(value)),
        cx.native_view("progress", SwiftView::progress("Done", 0.1))
            .size(120.0, 30.0)
            .on_native_value_change(|s: &mut State, value| s.values.push(value)),
    ])
}

fn mounted() -> Runtime<State> {
    let mut rt = Runtime::new(State::default(), view, (320.0, 240.0), Env::default());
    rt.frame(0.0);
    rt
}

#[test]
fn custom_messages_are_lossless_and_editing_refreshes_props_without_remounting() {
    let mut rt = mounted();
    let id = rt.core().native_view_node("component");
    for message in ["é\0☀", "二", "二", ""] {
        assert!(rt.core_mut().queue_native_message("component", message.to_owned()));
    }
    assert!(rt.core_mut().queue_native_message("edit", "Rúnë 🌒".into()));
    assert!(!rt.core_mut().queue_native_message("number", "5".into()));
    rt.frame(0.016);
    assert_eq!(rt.state.messages, ["é\0☀", "二", "二", ""]);
    assert_eq!(rt.state.input, "Rúnë 🌒");
    assert_eq!(rt.core().native_views()[0].payload, "Rúnë 🌒");
    assert_eq!(rt.core().native_views()[1].payload, "Rúnë 🌒");
    assert_eq!(rt.core().native_view_node("component"), id);
}

#[test]
fn swiftui_bindings_clamp_numbers_and_reject_mismatched_or_read_only_actions() {
    use NativeValue::*;
    let mut rt = mounted();
    let core = rt.core_mut();
    assert!(core.queue_native_value("number", Number(3.0)));
    assert!(core.queue_native_value("number", Number(12.0)));
    assert!(core.queue_native_value("choices", Selection(1)));
    assert!(core.queue_native_value("toggle", Boolean(true)));
    assert!(!core.queue_native_value("toggle", Number(1.0)));
    assert!(!core.queue_native_value("number", Number(f64::NAN)));
    assert!(!core.queue_native_value("choices", Selection(2)));
    assert!(!core.queue_native_value("progress", Number(0.3)));
    rt.frame(0.016);
    assert_eq!(rt.state.values, [Number(10.0), Selection(1), Boolean(true)]);
}

#[test]
fn scrubbers_keep_fractional_positions_and_limit_edits_to_the_current_range() {
    let view = |s: &State, cx: &mut Cx<State>| {
        let slider = if s.alternate {
            SwiftView::slider("Position", 10.0, 0.0..=10.0).keyboard_step(f64::NAN)
        } else {
            SwiftView::scrubber("Position", 10.25, 0.0..=60.5).keyboard_step(5.0)
        };
        cx.native_view("position", slider)
            .size(200.0, 20.0)
            .on_native_value_change(|s: &mut State, value| s.values.push(value))
    };
    let mut rt = Runtime::new(State::default(), view, (260.0, 60.0), Env::default());
    rt.frame(0.0);
    let scrubber = &rt.core().native_views()[0];
    assert_eq!(scrubber.value, Some(NativeValue::Number(10.25)));
    assert_eq!(scrubber.step, 5.0);
    assert!(rt.core_mut().queue_native_value("position", NativeValue::Number(18.75)));
    rt.frame(0.016);
    assert!(rt.core_mut().queue_native_value("position", NativeValue::Number(90.0)));
    rt.frame(0.016);
    assert_eq!(rt.state.values, [NativeValue::Number(18.75), NativeValue::Number(60.5)]);

    assert!(rt.core_mut().queue_native_value("position", NativeValue::Number(1.0)));
    let pending = std::mem::take(&mut rt.core_mut().frame.queue);
    rt.update(|s, _| s.alternate = true);
    rt.frame(0.016);
    rt.core_mut().frame.queue.extend(pending);
    rt.frame(0.016);
    assert_eq!(rt.core().native_views()[0].step, 0.0);
    assert_eq!(rt.state.values.len(), 2);
}

#[test]
fn queued_messages_and_values_cannot_cross_a_component_replacement_or_disable() {
    let mut rt = mounted();
    assert!(rt.core_mut().queue_native_message("component", "stale".into()));
    assert!(rt.core_mut().queue_native_value("number", NativeValue::Number(5.0)));
    let pending = std::mem::take(&mut rt.core_mut().frame.queue);
    rt.update(|s, _| s.alternate = true);
    rt.frame(0.016);
    rt.core_mut().frame.queue.extend(pending);
    rt.frame(0.016);
    assert!(rt.state.messages.is_empty() && rt.state.values.is_empty());
    assert!(rt.core_mut().queue_native_message("component", "disabled".into()));
    let pending = std::mem::take(&mut rt.core_mut().frame.queue);
    rt.update(|s, _| s.disabled = true);
    rt.frame(0.016);
    assert!(!rt.core_mut().queue_native_message("component", "later".into()));
    rt.core_mut().frame.queue.extend(pending);
    rt.frame(0.016);
    assert!(rt.state.messages.is_empty());
}

#[test]
fn invalid_ranges_and_empty_options_never_reach_the_swift_runtime_unchecked() {
    let view = |_: &(), cx: &mut Cx<()>| {
        col().children([
            cx.native_view("steps", SwiftView::stepper("Steps", f64::NAN, f64::INFINITY..=2.0, -1.0)),
            cx.native_view("gauge", SwiftView::gauge("Level", 9.0).control_size(NativeControlSize::Large)),
            cx.native_view("empty", SwiftView::menu("Empty", Vec::<String>::new(), 8).enabled(true)),
            cx.native_view("menu", SwiftView::menu("Pick", ["A", "B"], usize::MAX)),
        ])
    };
    let mut rt = Runtime::new((), view, (260.0, 300.0), Env::default());
    rt.frame(0.0);
    let views = rt.core().native_views();
    assert_eq!(views[0].range, Some((0.0, 1.0)));
    assert_eq!(views[0].step, 1.0);
    assert_eq!(views[0].value, Some(NativeValue::Number(0.0)));
    assert_eq!(views[1].value, Some(NativeValue::Number(1.0)));
    assert_eq!(views[1].size, NativeControlSize::Large);
    assert!(!views[2].enabled);
    assert_eq!(views[3].value, Some(NativeValue::Selection(1)));
}
