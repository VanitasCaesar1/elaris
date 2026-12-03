//! An AppKit button beside Elaris-rendered controls, sharing one Rust state value.

use elaris_ui::{
    App, AppSpec, Color, Cx, El, NativeButton, TextStyle, Tx, col, el, oklch, row, text,
};

#[derive(Default)]
struct State {
    count: u32,
    show_native: bool,
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    let ink = if cx.system_dark() { Color::WHITE } else { Color::BLACK };
    let native_fallback = el()
        .size(132.0, 34.0)
        .center()
        .radius(8.0)
        .fill(oklch(0.68, 0.08, 240.0))
        .child(text("Native +1").color(ink));
    let native = state.show_native.then(|| {
        cx.native_view(
            "native-increment",
            NativeButton::new("Native +1").fallback(native_fallback),
        )
        .on_press(|state: &mut State| state.count += 1)
    });
    let toggle = text(if state.show_native { "Remove native button" } else { "Add native button" })
        .font(TextStyle::new(14.0, 500.0))
        .padding(8.0)
        .role("button")
        .focusable(true)
        .on_press_tx(|state: &mut State, tx: &mut Tx| {
            state.show_native = !state.show_native;
            tx.animated();
        });
    let rust_button = el()
        .size(132.0, 34.0)
        .center()
        .radius(8.0)
        .fill(oklch(0.68, 0.08, 145.0))
        .child(text("Elaris +1").color(ink))
        .on_press(|state: &mut State| state.count += 1);

    col()
        .w_full()
        .h_full()
        .padding(24.0)
        .gap(14.0)
        .child(text(format!("Shared Rust counter: {}", state.count)).font(TextStyle::new(20.0, 600.0)).color(ink))
        .child(toggle)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .child(el().grow(1.0))
                .children(native)
                .child(rust_button),
        )
        .child(text("Resize the window to watch the native button follow Elaris layout.").color(ink))
}

fn main() {
    App::new(AppSpec::new(
        "Elaris native layout",
        (620.0, 260.0),
        State::default,
        view,
    ))
    .run();
}
