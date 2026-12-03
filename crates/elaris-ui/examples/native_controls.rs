//! AppKit button showcase over Elaris-rendered colour, with an Elaris fallback comparison.

use elaris_ui::{App, AppSpec, Color, Cx, El, NativeButton, NativeControlSize, NativeStyle, TextStyle, col, el, oklch, row, text};

#[derive(Default)]
struct State { count: u32, disabled: bool, mounted: bool, expanded: bool }

fn view(state: &State, cx: &mut Cx<State>) -> El {
    let ink = if cx.system_dark() { Color::WHITE } else { Color::BLACK };
    let backdrop = row().absolute(0.0, 0.0).w_full().h_full().children((0..8).map(|i| {
        el().grow(1.0).h_full().fill(oklch(0.62, 0.19, i as f32 * 45.0))
    }));
    let native = state.mounted.then(|| vec![
        cx.native_view("native-standard", NativeButton::new("Standard").tooltip("Standard AppKit button").enabled(!state.disabled))
            .on_press(|s: &mut State| s.count += 1),
        cx.native_view("native-glass", NativeButton::symbol("arrow.clockwise").style(NativeStyle::Glass).tooltip("Reload").accessibility_label("Reload page"))
            .on_press(|s: &mut State| s.count += 1),
        cx.native_view("native-prominent", NativeButton::new("Prominent (where available)").style(NativeStyle::ProminentGlass)),
        cx.native_view("native-toggle", NativeButton::new("Toggle").style(NativeStyle::Toggle).selected(state.disabled))
            .on_press(|s: &mut State| s.disabled = !s.disabled),
    ]).unwrap_or_default();
    let actions = row().gap(10.0)
        .child(text(if state.mounted { "Remove native buttons" } else { "Insert native buttons" }).padding(8.0).role("button").focusable(true)
            .on_press(|s: &mut State| s.mounted = !s.mounted))
        .child(text(if state.expanded { "Restore size" } else { "Resize row" }).padding(8.0).role("button").focusable(true)
            .on_press_tx(|s: &mut State, tx: &mut elaris_ui::Tx| { s.expanded = !s.expanded; tx.animated(); }));

    col().w_full().h_full().child(backdrop)
        .child(col().absolute(24.0, 24.0).gap(14.0).padding(20.0)
            .child(text(format!("Shared Rust state · activations: {} · disabled: {}", state.count, state.disabled)).font(TextStyle::new(20.0, 600.0)).color(ink))
            .child(actions)
            .child(row().w_full().gap(10.0).children(native).child(
                el().size(if state.expanded { 180.0 } else { 130.0 }, 40.0).center().radius(10.0).fill(oklch(0.7, 0.13, 150.0))
                    .child(text("Elaris button").color(ink)).on_press(|s: &mut State| s.count += 1)))
            .child(cx.native_view("mini", NativeButton::new("Mini control").control_size(NativeControlSize::Mini).width(130.0).height(24.0)))
            .child(text("AppKit provides native interaction. Glass buttons require macOS 26+. A prominent AppKit glass button style is not currently exposed by the SDK; that request falls back to the regular glass bezel.").color(ink)))
}

fn main() { App::new(AppSpec::new("Elaris native controls", (940.0, 440.0), State::default, view)).run(); }
