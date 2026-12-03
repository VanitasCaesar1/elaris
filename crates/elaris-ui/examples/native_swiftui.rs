//! Compare SwiftUI, AppKit, and Elaris controls against one GPU-rendered backdrop.

use elaris_ui::{App, AppSpec, Color, Cx, El, NativeButton, SwiftButton, TextStyle, col, el, oklch, row, text};

#[derive(Default)]
struct State {
    count: i32,
    disabled: bool,
    show_native: bool,
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    let ink = if cx.system_dark() { Color::WHITE } else { Color::BLACK };
    let native = state.show_native.then(|| {
        let swift_text = cx.native_view("swift-text", SwiftButton::new("SwiftUI +1")
            .fallback(text("SwiftUI +1").padding(12.0).py(6.0)))
            .disabled(state.disabled)
            .on_press(|state: &mut State| state.count += 1);
        let swift_icon = cx.native_view("swift-icon", SwiftButton::symbol("arrow.clockwise")
            .fallback(text("↻").size(36.0, 36.0).center()))
            .disabled(state.disabled)
            .on_press(|state: &mut State| state.count += 1);
        let appkit = cx.native_view("appkit", NativeButton::new("AppKit +1"))
            .disabled(state.disabled)
            .on_press(|state: &mut State| state.count += 1);
        (swift_text, swift_icon, appkit)
    });

    let toggle_disabled = text(if state.disabled { "Enable native controls" } else { "Disable native controls" })
        .padding(8.0).role("button").focusable(true)
        .on_press(|state: &mut State| state.disabled = !state.disabled);
    let toggle_visible = text(if state.show_native { "Remove native controls" } else { "Restore native controls" })
        .padding(8.0).role("button").focusable(true)
        .on_press(|state: &mut State| state.show_native = !state.show_native);
    let elaris = el().size(112.0, 40.0).center().radius(10.0).fill(oklch(0.68, 0.14, 145.0))
        .child(text("Elaris +1").color(ink))
        .on_press(|state: &mut State| state.count += 1);
    let backdrop = row().absolute(0.0, 0.0).w_full().h_full().children((0..7).map(|index| {
        el().grow(1.0).h_full().fill(oklch(0.64, 0.17, index as f32 * 51.0))
    }));

    col().w_full().h_full().child(backdrop)
        .child(col().absolute(28.0, 28.0).w_full().max_w(900.0).padding(22.0).gap(16.0)
            .child(text(format!("Shared Rust counter: {}", state.count)).font(TextStyle::new(23.0, 600.0)).color(ink))
            .child(row().gap(10.0).children([toggle_disabled, toggle_visible]))
            .child(row().w_full().gap(12.0).children(native.map(|controls| vec![controls.0, controls.1, controls.2]).unwrap_or_default()).child(elaris))
            .child(text("Resize this window. Compare native hover and press effects over the animated-color GPU surface. The SwiftUI controls are genuine NSHostingView content on macOS 11 and later; Glass style is available on macOS 26 and later.").color(ink)))
}

fn main() {
    App::new(AppSpec::new("Elaris SwiftUI hosting", (820.0, 420.0), || State { show_native: true, ..State::default() }, view)).run();
}
