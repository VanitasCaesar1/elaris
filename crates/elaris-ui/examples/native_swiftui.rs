//! Compare SwiftUI, AppKit, and Elaris controls against one GPU-rendered backdrop.

use elaris_ui::{App, AppSpec, Color, Cx, El, TextStyle, col, el, oklch, row, text};
#[cfg(feature = "native-swiftui")]
use elaris_ui::{NativeButton, NativeValue, SwiftView};

#[derive(Default)]
struct State {
    count: i32,
    benchmark_controls: Option<usize>,
    #[cfg(feature = "native-swiftui")]
    message: String,
    #[cfg(feature = "native-swiftui")]
    disabled: bool,
    #[cfg(feature = "native-swiftui")]
    hidden: bool,
}

#[cfg(feature = "native-swiftui")]
fn buttons(state: &State, cx: &mut Cx<State>) -> El {
    let add = |state: &mut State| state.count += 1;
    let swift = cx.native_view("swift", SwiftView::button("SwiftUI +1")).size(120.0, 36.0).on_press(add);
    let appkit = cx.native_view("appkit", NativeButton::new("AppKit +1")).size(120.0, 36.0).on_press(add);
    let fallback = text("Rune fallback +1").role("button").focusable(true).center().on_press(add);
    let counter = cx
        .native_view("counter", SwiftView::custom("Counter", "Local taps", fallback))
        .size(168.0, 36.0)
        .on_native_message(|state: &mut State, message| {
            state.message = message;
            state.count += 1;
        });
    row().center_y().gap(12.0).children([swift, appkit, counter].map(|button| button.disabled(state.disabled)))
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    #[cfg(feature = "native-swiftui")]
    if state.benchmark_controls.is_none() {
        return demo(state, cx);
    }
    benchmark_view(state, cx, state.benchmark_controls.unwrap_or(10))
}

#[cfg(feature = "native-swiftui")]
fn demo(state: &State, cx: &mut Cx<State>) -> El {
    let ink = if cx.system_dark() { Color::WHITE } else { Color::BLACK };
    let fallback = text(if state.disabled { "Enable native controls" } else { "Disable native controls" })
        .padding(8.0)
        .role("button")
        .focusable(true)
        .on_press(|state: &mut State| state.disabled = !state.disabled);
    let toggle_disabled = cx
        .native_view("disabled", SwiftView::toggle("Disable native controls", state.disabled).fallback(fallback))
        .size(208.0, 36.0)
        .on_native_value_change(|state: &mut State, value| {
            if let NativeValue::Boolean(disabled) = value {
                state.disabled = disabled;
            }
        });
    let toggle_visible = text(if state.hidden { "Restore native controls" } else { "Remove native controls" })
        .padding(8.0)
        .role("button")
        .focusable(true)
        .on_press(|state: &mut State| state.hidden = !state.hidden);
    let elaris = el()
        .size(112.0, 40.0)
        .center()
        .radius(10.0)
        .fill(oklch(0.68, 0.14, 145.0))
        .child(text("Elaris +1").color(ink))
        .on_press(|state: &mut State| state.count += 1);
    let native = (!state.hidden).then(|| buttons(state, cx));
    col().w_full().h_full().child(backdrop()).child(
        col()
            .absolute(28.0, 28.0)
            .w_full()
            .max_w(900.0)
            .padding(22.0)
            .gap(16.0)
            .child(text(format!("Shared Rust counter: {}", state.count)).font(TextStyle::new(23.0, 600.0)).color(ink))
            .child(row().center_y().gap(10.0).children([toggle_disabled, toggle_visible]))
            .child(row().w_full().center_y().gap(12.0).children(native).child(elaris))
            .child(text(format!("Last SwiftUI message: {}", state.message)).color(ink))
            .child(text("Resize the window to compare native controls with their Rune fallbacks.").color(ink)),
    )
}

fn backdrop() -> El {
    row()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .children((0..7).map(|index| el().grow(1.0).h_full().fill(oklch(0.64, 0.17, index as f32 * 51.0))))
}

fn benchmark_view(state: &State, cx: &mut Cx<State>, count: usize) -> El {
    let ink = if cx.system_dark() { Color::WHITE } else { Color::BLACK };
    let controls = (0..count).map(|index| {
        let key = format!("benchmark-{index}");
        let label = format!("Button {}", index + 1);
        let fallback = el()
            .role("button")
            .focusable(true)
            .center()
            .radius(8.0)
            .fill(Color::WHITE.alpha(0.8))
            .child(text(label.clone()).color(Color::BLACK));
        #[cfg(feature = "native-swiftui")]
        let button = cx.native_view(key, SwiftView::button(label).fallback(fallback));
        #[cfg(not(feature = "native-swiftui"))]
        let button = fallback.key(key);
        button.size(132.0, 32.0).on_press(|state: &mut State| state.count += 1)
    });
    let mut rows = Vec::new();
    let mut current = row().gap(8.0);
    for (index, control) in controls.enumerate() {
        current = current.child(control);
        if (index + 1) % 5 == 0 {
            rows.push(current);
            current = row().gap(8.0);
        }
    }
    if !count.is_multiple_of(5) {
        rows.push(current);
    }
    col().w_full().h_full().child(backdrop()).child(
        col()
            .absolute(24.0, 24.0)
            .gap(14.0)
            .padding(20.0)
            .child(
                text(format!("{} controls · shared Rust activations: {}", count, state.count))
                    .font(TextStyle::new(20.0, 600.0))
                    .color(ink),
            )
            .children(rows),
    )
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let benchmark_controls = option(&args, "--benchmark-controls");
    let duration_seconds = option(&args, "--duration-seconds");
    let height = if benchmark_controls.is_some() { 600.0 } else { 420.0 };
    let app = App::new(AppSpec::new("Elaris SwiftUI hosting", (820.0, height), State::default, view))
        .init(move || State { benchmark_controls, ..State::default() })
        .args(std::iter::empty());
    if let Some(seconds) = duration_seconds {
        let handle = app.handle();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(seconds));
            handle.quit();
        });
    }
    app.run();
}

fn option<T: std::str::FromStr>(args: &[String], flag: &str) -> Option<T> {
    args.windows(2).find(|pair| pair[0] == flag).and_then(|pair| pair[1].parse().ok())
}
