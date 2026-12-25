use super::*;
use elaris_ui::{GlassGroup, NativeButton, NativeStyle, NativeSwitch, NativeValue, SwiftView, col, row, text};
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2_app_kit::NSWindowOcclusionState;
use objc2_app_kit::{NSControl, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSObjectProtocol, NSProcessInfo, NSRange, NSString};

fn simulate_uncover() {
    extern "C" fn uncovered(_: &AnyObject, _: Sel) -> usize {
        NSWindowOcclusionState::Visible.bits()
    }
    let window = hosted_view().and_then(|v| v.window()).expect("popover window");
    let method = window.class().instance_method(sel!(occlusionState)).expect("occlusionState");
    // SAFETY: This isolated harness has no visible windows. After the real first reveal only,
    // simulate an uncovered desktop with the NSWindow getter's NSUInteger return type.
    unsafe {
        method.set_implementation(std::mem::transmute::<extern "C" fn(&AnyObject, Sel) -> usize, Imp>(uncovered));
    }
}

#[derive(Default)]
struct State {
    taps: usize,
    disabled: bool,
    clipped: bool,
    hidden: bool,
    switched: bool,
    position: f64,
    choice: usize,
    name: String,
    events: Option<mpsc::Sender<String>>,
    glass: Option<bool>,
}

impl State {
    fn emit(&self, event: String) {
        if let Some(sender) = &self.events {
            sender.send(event).ok();
        }
    }
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    let root = col().w_full().h_full().padding(10.0).gap(4.0);
    if state.hidden {
        return root;
    }
    if let Some(grouped) = state.glass {
        cx.zoom(1.25);
        let name = if grouped { "grouped" } else { "inside" };
        let button = cx
            .native_view("on-glass", SwiftView::button("Inside").tooltip(name))
            .size(112.0, 32.0)
            .on_press(move |s: &mut State| s.emit(name.into()));
        let card = cx.native_glass("panel", 14, col().size(208.0, 100.0).center().child(button));
        return root.child(if grouped {
            cx.native_glass_group("group", GlassGroup::new().children([card]))
        } else {
            card
        });
    }
    let nested = cx.native_view("nested", NativeButton::new("Fallback").tooltip("nested"));
    let backup = cx
        .native_view("backup", NativeButton::new("Backup").tooltip("backup"))
        .size(88.0, 24.0)
        .on_press(|s: &mut State| s.emit("backup".to_owned()));
    let button = SwiftView::button(format!("Tap {}", state.taps))
        .fallback(el().center().child(nested))
        .style(NativeStyle::Standard)
        .tooltip("button")
        .enabled(!state.disabled);
    let count = state.taps as f64;
    let (width, height, x, y) = if state.clipped { (92.0, 24.0, -12.0, -8.0) } else { (116.0, 36.0, 0.0, 0.0) };
    let swift = cx.native_view("swift", button).absolute(x, y).size(116.0, 36.0).on_press_tx(|s: &mut State, tx| {
        assert!(tx.press_point().is_none(), "the invisible fallback received an AppKit click");
        assert!(!s.disabled, "disabled native button fired");
        s.taps += 1;
        s.emit(format!("swift {}", s.taps));
    });
    root.child(
        row().gap(8.0).children([
            el().size(width, height).clip_soft(0.0).child(swift),
            cx.native_view("appkit", NativeButton::new("AppKit").tooltip("appkit"))
                .size(92.0, 36.0)
                .on_press(|s: &mut State| s.emit("appkit".to_owned())),
            cx.native_view("switch", NativeSwitch::new(true).accessibility_label("Switch")).size(60.0, 36.0),
        ]),
    )
    .child(
        cx.native_view(
            "toggle",
            SwiftView::toggle("", state.switched).tooltip("toggle").accessibility_label("Toggle"),
        )
        .size(180.0, 36.0)
        .on_native_value_change(|s: &mut State, value| {
            if let NativeValue::Boolean(on) = value {
                s.switched = on;
                s.emit(format!("toggle {on}"));
            }
        }),
    )
    .child(
        cx.native_view("slider", SwiftView::slider("Speed", count, 0.0..=10.0).keyboard_step(1.0).tooltip("slider"))
            .size(210.0, 22.0)
            .on_native_value_change(|s: &mut State, value| {
                if let NativeValue::Number(speed) = value {
                    s.emit(format!("speed {speed}"));
                }
            }),
    )
    .child(
        cx.native_view(
            "seek",
            SwiftView::scrubber("Position", state.position, 0.0..=120.0)
                .keyboard_step(5.0)
                .control_size(elaris_ui::NativeControlSize::Small)
                .tooltip("seek"),
        )
        .size(210.0, 20.0)
        .on_native_value_change(|s: &mut State, value| {
            if let NativeValue::Number(position) = value {
                s.position = position;
                s.emit(format!("seek {position}"));
            }
        }),
    )
    .child(cx.native_view("stepper", SwiftView::stepper("Count", count, 0.0..=10.0, 1.0)).size(180.0, 32.0))
    .child(cx.native_view("menu", SwiftView::menu("Menu", ["A", "B"], 1)).size(180.0, 32.0))
    .child(
        cx.native_view("segments", SwiftView::segmented("Choice", ["À", "B", "C"], state.choice).tooltip("choice"))
            .size(210.0, 32.0)
            .on_native_value_change(|s: &mut State, value| {
                if let NativeValue::Selection(index) = value {
                    s.choice = index;
                    s.emit(format!("choice {index}"));
                }
            }),
    )
    .child(
        cx.native_view("text", SwiftView::text_field("Name", &state.name).tooltip("name"))
            .size(200.0, 32.0)
            .on_native_message(|s: &mut State, message| {
                s.name.clone_from(&message);
                s.emit(message);
            }),
    )
    .child(row().gap(8.0).children([
        cx.native_view("progress", SwiftView::progress("Progress", 0.6)).size(140.0, 44.0),
        cx.native_view("gauge", SwiftView::gauge("G", 0.7).tooltip("gauge")).size(44.0, 44.0),
        cx.native_view("icon", SwiftView::symbol("plus.circle").accessibility_label("Add")).size(44.0, 44.0),
    ]))
    .child(
        cx.native_view("counter", SwiftView::custom("Counter", &state.name, text("Counter")).tooltip("counter"))
            .size(200.0, 36.0)
            .on_native_message(|s: &mut State, message| s.emit(message)),
    )
    .child(
        cx.native_view(
            "missing",
            SwiftView::custom("unregistered", "", el().fill(oklch(0.61, 0.2, 27.0)).child(backup)).tooltip("missing"),
        )
        .size(100.0, 24.0),
    )
}

fn controls() -> Vec<Retained<NSControl>> {
    let Some(view) = hosted_view() else { return Vec::new() };
    view.subviews().iter().filter_map(|v| v.downcast::<NSControl>().ok()).collect()
}

fn find(name: &str) -> Option<Retained<NSControl>> {
    fn named(view: &NSView, name: &str) -> Option<Retained<NSControl>> {
        view.subviews().iter().find_map(|v| {
            if v.toolTip().is_some_and(|t| t.to_string() == name) { v.downcast().ok() } else { named(&v, name) }
        })
    }
    named(&*hosted_view()?, name)
}

fn drawn(v: &NSView) -> bool {
    let Some(rep) = v.bitmapImageRepForCachingDisplayInRect(v.bounds()) else { return false };
    v.cacheDisplayInRect_toBitmapImageRep(v.bounds(), &rep);
    (0..rep.pixelsHigh()).step_by(4).any(|y| {
        (0..rep.pixelsWide()).step_by(4).any(|x| rep.colorAtX_y(x, y).is_some_and(|p| p.alphaComponent() > 0.1))
    })
}

fn click(name: &str) {
    let control = find(name).expect("mounted control");
    let window = control.window().expect("popover");
    let size = control.bounds().size;
    let point = control.convertPoint_toView(NSPoint::new(size.width * 0.5, size.height * 0.5), None);
    let root = hosted_view().expect("Rune host");
    // SAFETY: The winit view is attached to the retained popover controller on the main thread.
    let parent = unsafe { root.superview() }.expect("container");
    let hit = root.hitTest(parent.convertPoint_fromView(point, None));
    if control.isEnabled() {
        assert!(
            hit.as_ref().is_some_and(|view| view.isDescendantOf(&control)),
            "missed {name} at {point:?}: {hit:?}"
        );
    }
    let now = NSProcessInfo::processInfo().systemUptime();
    let event = |kind, at| {
        NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind, point, NSEventModifierFlags::empty(), at, window.windowNumber(), None, 1, 1, 1.0,
        ).expect("in-process mouse event")
    };
    window.postEvent_atStart(&event(NSEventType::LeftMouseUp, now + 0.01), true);
    window.sendEvent(&event(NSEventType::LeftMouseDown, now));
    // SAFETY: The default mode is a process-lifetime Foundation constant. Controls
    // without a tracking loop leave their synthetic release in this test's queue.
    let mode = unsafe { NSDefaultRunLoopMode };
    if let Some(up) = window.nextEventMatchingMask_untilDate_inMode_dequeue(
        NSEventMask::LeftMouseUp,
        Some(&NSDate::distantPast()),
        mode,
        true,
    ) {
        window.sendEvent(&up);
    }
}

fn right_arrow() {
    let window = hosted_view().and_then(|v| v.window()).expect("popover");
    let key = NSString::from_str("\u{f703}");
    let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        NSEventType::KeyDown, NSPoint::ZERO, NSEventModifierFlags::Function,
        NSProcessInfo::processInfo().systemUptime(), window.windowNumber(), None, &key, &key, false, 124,
    ).expect("in-process key event");
    window.sendEvent(&event);
}

fn type_name() {
    fn field(view: &NSView, class: &AnyClass) -> Option<Retained<NSControl>> {
        view.subviews().iter().find_map(|v| if v.isKindOfClass(class) { v.downcast().ok() } else { field(&v, class) })
    }
    let host = find("name").expect("text host");
    let field = field(&host, AnyClass::get(c"NSTextField").expect("AppKit")).expect("text field");
    let window = field.window().expect("popover");
    assert!(window.makeFirstResponder(Some(&field)));
    let value = NSString::from_str("Rúnë ✪");
    let all = NSRange::new(0, field.stringValue().length());
    // SAFETY: The first responder is an NSTextField. Its field editor implements NSTextInputClient.
    unsafe {
        let editor: Retained<AnyObject> = objc2::msg_send![&*field, currentEditor];
        let _: () = objc2::msg_send![&*editor, insertText: &*value, replacementRange: all];
    }
}

fn drive(app: &AppHandle<()>, overlay: &OverlayHandle<State>) {
    let anchor = on_main(app, install);
    let (tx, rx) = mpsc::channel();
    overlay.set_popover(Some(anchor));
    overlay.update(move |s, _| {
        s.name = "Rune ☀".into();
        s.events = Some(tx);
    });
    overlay.show();
    let custom = std::env::var_os("ELARIS_TEST_SWIFTUI_EXAMPLE").is_some();
    wait("first reveal without capture", || on_main(app, || find("button").is_some_and(|v| drawn(&v))));
    on_main(app, simulate_uncover);
    let host = on_main(app, || {
        assert!(find("missing").is_none());
        assert!(find("nested").is_none(), "a second control mounted over the SwiftUI button");
        let button = find("button").expect("button");
        assert_eq!(button.frame().size, NSSize::new(116.0, 36.0));
        assert!(controls().len() >= 12);
        assert!(drawn(&find("name").expect("text field")));
        let gauge = find("gauge").expect("gauge");
        let wrapper = gauge.subviews().firstObject().expect("fitted wrapper");
        let gauge_view = wrapper.subviews().firstObject().expect("hosting view");
        assert_eq!(wrapper.frame(), gauge.bounds());
        // SAFETY: The retained NSHostingView reports its ideal dimensions as an NSSize.
        let ideal: NSSize = unsafe { objc2::msg_send![&*gauge_view, intrinsicContentSize] };
        assert!(gauge_view.frame().size.height >= ideal.height);
        assert!(gauge_view.frame().size.width >= ideal.width);
        assert!(drawn(&gauge));
        // SAFETY: The button is an ElarisSwiftControl with an accessibilityChildren getter.
        let children: Retained<objc2_foundation::NSArray> =
            unsafe { objc2::msg_send![&*button, accessibilityChildren] };
        assert_eq!(children.len(), 1);
        Retained::as_ptr(&button) as usize
    });
    let press = |key: &'static str, expected: &str| {
        on_main(app, move || click(key));
        let event = rx.recv_timeout(TIMEOUT).unwrap_or_else(|e| panic!("waiting for {key}: {expected}: {e}"));
        assert_eq!(event, expected);
    };
    press("button", "swift 1");
    wait("SwiftUI scalar update", || {
        on_main(app, || {
            let Some(slider) = find("slider") else { return false };
            // SAFETY: This is the SwiftUI slider returned by the bridge on the main thread.
            let value: f64 = unsafe { objc2::msg_send![&*slider, elarisValue] };
            value == 1.0
        })
    });
    press("slider", "speed 5");
    press("seek", "seek 60");
    on_main(app, right_arrow);
    assert_eq!(rx.recv_timeout(TIMEOUT).expect("focused scrubber"), "seek 65");
    press("toggle", "toggle true");
    press("choice", "choice 1");
    press("appkit", "appkit");
    press("backup", "backup");
    if custom {
        press("counter", "Rune ☀ · 1");
    }
    on_main(app, type_name);
    assert_eq!(rx.recv_timeout(TIMEOUT).expect("text edit"), "Rúnë ✪");
    overlay.update(|s, _| {
        s.disabled = true;
        s.name = "更新".into();
    });
    wait("disabled state", || on_main(app, || find("button").is_some_and(|v| !v.isEnabled())));
    on_main(app, || click("button"));
    if custom {
        press("counter", "更新 · 2");
    }
    overlay.hide();
    wait("popover closed", || CLOSED.load(Ordering::SeqCst) == 1);
    overlay.resize((360.0, 430.0));
    overlay.update(|s, _| s.disabled = false);
    overlay.show();
    wait("second reveal", || on_main(app, || find("button").is_some_and(|v| v.isEnabled() && drawn(&v))));
    assert_eq!(host, on_main(app, || Retained::as_ptr(&find("button").expect("reused host")) as usize));
    press("button", "swift 2");
    if custom {
        press("counter", "更新 · 3");
        for (name, disabled, count) in [("é\0☀", true, 4), ("e\u{301}\0☀", false, 5)] {
            overlay.update(move |s, _| {
                s.name = name.into();
                s.disabled = disabled;
            });
            wait("UTF-8 properties", || {
                on_main(app, move || find("button").is_some_and(|v| v.isEnabled() != disabled))
            });
            press("counter", &format!("{name} · {count}"));
        }
    }
    let again = overlay.clone();
    on_main(app, move || {
        let popover = CURRENT.with_borrow(Clone::clone).expect("open popover");
        popover.setAnimates(false);
        click("toggle");
        popover.close();
        again.show();
    });
    wait("reopened controls", || {
        SHOWS.load(Ordering::SeqCst) == 3 && on_main(app, || find("toggle").is_some_and(|v| drawn(&v)))
    });
    let value: f64 = on_main(app, || {
        let toggle = find("toggle").expect("toggle");
        // SAFETY: The toggle is an ElarisSwiftControl retained for the duration of the getter.
        unsafe { objc2::msg_send![&*toggle, elarisValue] }
    });
    assert_eq!(value, 1.0, "the dismissed popover's pending toggle was not rolled back");
    assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
    overlay.update(|s, _| s.clipped = true);
    wait("partially clipped button", || {
        on_main(app, move || {
            let Some(button) = find("button") else { return false };
            if button.isHidden() || button.frame().size != NSSize::new(92.0, 24.0) {
                return false;
            }
            assert_eq!(host, Retained::as_ptr(&button) as usize);
            let view = button.subviews().firstObject().expect("hosting view");
            assert_eq!(view.frame().size, NSSize::new(116.0, 36.0));
            assert_eq!(view.frame().origin.x, -12.0);
            assert_eq!(view.frame().origin.y, if button.isFlipped() { -8.0 } else { -4.0 });
            let point = NSPoint::new(-4.0, 12.0);
            // SAFETY: The button is still attached to its live Rune parent.
            let parent = unsafe { button.superview() }.expect("parent");
            assert!(button.hitTest(button.convertPoint_toView(point, Some(&parent))).is_none());
            drawn(&button)
        })
    });
    press("button", "swift 3");
    overlay.update(|s, _| s.clipped = false);
    wait("restored full button", || {
        on_main(app, || {
            find("button").is_some_and(|button| {
                button.frame().size == NSSize::new(116.0, 36.0)
                    && button.subviews().firstObject().is_some_and(|view| view.frame() == button.bounds())
            })
        })
    });
    for grouped in [false, true] {
        let name = if grouped { "grouped" } else { "inside" };
        overlay.update(move |s, _| s.glass = Some(grouped));
        wait("zoomed glass content", || {
            on_main(app, move || {
                let Some(control) = find(name) else { return false };
                let parent = hosted_view().expect("root view");
                let rect = control.convertRect_toView(control.bounds(), Some(&parent));
                rect.size == NSSize::new(140.0, 40.0)
                    && control.subviews().firstObject().is_some_and(|view| view.frame() == control.bounds())
                    && drawn(&control)
            })
        });
        press(name, name);
    }
    overlay.update(|s, _| s.hidden = true);
    wait("unmount", || {
        on_main(app, || hosted_view().is_some() && controls().is_empty() && find("grouped").is_none())
    });
    assert!(rx.try_recv().is_err());
    overlay.hide();
    wait("last close", || CLOSED.load(Ordering::SeqCst) == 3);
    overlay.close();
    on_main(app, uninstall);
    println!(
        "macos_swiftui: native pixels, in-process clicks, scalar updates, disable, reopen and unmount passed (custom: {custom})"
    );
}

pub fn main() {
    let spec = AppSpec::new("SwiftUI test", (100.0, 100.0), || (), |_, _| el());
    let mut app = App::new(spec).windowless().accessory().args(Vec::new());
    let handle = app.handle();
    let options = OverlayOptions { input: elaris_ui::OverlayInput::All, prewarm: true, ..Default::default() };
    let overlay = app.overlay(OverlaySpec::new("Controls", (320.0, 420.0), view).options(options), State::default());
    std::thread::spawn(move || {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drive(&handle, &overlay))).is_err() {
            std::process::exit(1);
        }
        handle.quit();
    });
    app.run();
}
