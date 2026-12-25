#![allow(unsafe_code)]

use std::cell::RefCell;
use std::sync::{atomic::{AtomicUsize, Ordering}, mpsc};
use std::time::Duration;

use elaris_ui::{App, AppHandle, AppSpec, Cx, El, NativePopover, OverlayHandle, OverlayOptions, OverlaySpec, el, oklch};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, rc::Retained, runtime::NSObject, sel};
use objc2_app_kit::{
    NSBackingStoreType, NSPopover, NSPopoverDidCloseNotification, NSPopoverWillCloseNotification,
    NSPopoverWillShowNotification, NSScreen, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSPoint, NSRect, NSSize};

use crate::macos_support::{on_main, wait};

#[cfg(feature = "native-swiftui")]
pub(super) mod controls;

const TIMEOUT: Duration = Duration::from_secs(10);
static SHOWS: AtomicUsize = AtomicUsize::new(0);
static CLOSING: AtomicUsize = AtomicUsize::new(0);
static CLOSED: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static OWNER: RefCell<Option<Retained<NSWindow>>> = const { RefCell::new(None) };
    static OBSERVER: RefCell<Option<Retained<Observer>>> = const { RefCell::new(None) };
    static CURRENT: RefCell<Option<Retained<NSPopover>>> = const { RefCell::new(None) };
}

fn conceal(window: &NSWindow) {
    window.setAlphaValue(0.0);
    window.setIgnoresMouseEvents(true);
    window.setLevel(-2_147_483_624);
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RunePopoverTestObserver"]
    struct Observer;

    impl Observer {
        #[unsafe(method(willShow:))]
        fn will_show(&self, notification: &NSNotification) {
            let Some(popover) = notification.object().and_then(|o| o.downcast::<NSPopover>().ok()) else { return };
            if let Some(window) = popover.contentViewController().and_then(|c| c.view().window()) {
                conceal(&window);
            }
            CURRENT.set(Some(popover));
            SHOWS.fetch_add(1, Ordering::SeqCst);
        }

        #[unsafe(method(willClose:))]
        fn will_close(&self, _: &NSNotification) {
            CLOSING.fetch_add(1, Ordering::SeqCst);
        }

        #[unsafe(method(didClose:))]
        fn did_close(&self, _: &NSNotification) {
            CLOSED.fetch_add(1, Ordering::SeqCst);
        }
    }
);

fn install() -> NativePopover {
    let mtm = MainThreadMarker::new().expect("main thread");
    let frame = NSRect::new(NSPoint::new(-4096.0, -4096.0), NSSize::new(600.0, 400.0));
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: All objects and observers live on the event thread for the full test. Each
    // selector takes exactly one NSNotification; the owner remains retained until shutdown.
    let owner = unsafe {
        let observer: Retained<Observer> = objc2::msg_send![mtm.alloc::<Observer>(), init];
        for (name, selector) in [
            (NSPopoverWillShowNotification, sel!(willShow:)),
            (NSPopoverWillCloseNotification, sel!(willClose:)),
            (NSPopoverDidCloseNotification, sel!(didClose:)),
        ] {
            center.addObserver_selector_name_object(&observer, selector, Some(name), None);
        }
        OBSERVER.set(Some(observer));
        let owner = NSWindow::initWithContentRect_styleMask_backing_defer(
            mtm.alloc(), frame, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false,
        );
        owner.setReleasedWhenClosed(false);
        owner
    };
    conceal(&owner);
    owner.orderBack(None);
    let frame = owner.frame();
    let primary = NSScreen::screens(mtm).firstObject().expect("test display").frame();
    let anchor = NativePopover::new([
        frame.origin.x as f32 + 40.0, (primary.origin.y + primary.size.height - frame.origin.y) as f32 - 180.0, 20.0, 20.0,
    ]).owner_window_number(owner.windowNumber() as u32);
    OWNER.set(Some(owner));
    anchor
}

fn hosted_view() -> Option<Retained<NSView>> {
    let popover = CURRENT.with_borrow(Clone::clone)?;
    let root = popover.contentViewController()?.view();
    let child = root.subviews().firstObject()?;
    let window = child.window()?;
    (popover.isShown() && window == root.window()? && child.frame() == root.bounds()).then_some(child)
}

fn view(warm: &bool, _: &mut Cx<bool>) -> El {
    el().w_full().h_full().fill(oklch(0.65, 0.18, if *warm { 30.0 } else { 260.0 }))
}

fn fitted_view(height: &f32, _: &mut Cx<f32>) -> El {
    el().w_full().h(*height).fill(oklch(0.72, 0.16, 130.0))
}

fn check_fitted(app: &AppHandle<()>, overlay: &OverlayHandle<f32>, anchor: NativePopover) {
    overlay.set_popover(Some(anchor));
    for height in [136.0, 96.0, 172.0] {
        let next = SHOWS.load(Ordering::SeqCst) + 1;
        let (tx, rx) = mpsc::channel();
        overlay.update(move |h, update| {
            *h = height;
            update.capture_frame(move |_: &mut f32, frame, _| { tx.send(frame).ok(); });
        });
        overlay.show();
        let frame = rx.recv_timeout(TIMEOUT).expect("fitted frame").expect("readable drawable");
        wait("fitted popover", || {
            SHOWS.load(Ordering::SeqCst) == next && on_main(app, move || {
                hosted_view().is_some_and(|view| view.bounds().size.height == f64::from(height))
            })
        });
        assert_eq!(frame.height, (height * frame.scale).round() as u32, "drawable still uses the previous height");
        assert_eq!(frame.rgba.last(), Some(&255));
        overlay.hide();
        wait("fitted close began", || CLOSING.load(Ordering::SeqCst) == next);
    }
    wait("fitted handoff", || CLOSED.load(Ordering::SeqCst) == SHOWS.load(Ordering::SeqCst));
    overlay.close();
}

fn check_presenter_change(app: &AppHandle<()>, overlay: &OverlayHandle<()>, anchor: NativePopover) {
    wait("offscreen panel", || overlay.window_number().is_some());
    let number = overlay.window_number().expect("panel") as isize;
    let panel = move || {
        let mtm = MainThreadMarker::new().expect("main thread");
        objc2_app_kit::NSApplication::sharedApplication(mtm).windowWithWindowNumber(number).expect("retained panel")
    };
    on_main(app, move || {
        let window = panel();
        let rect = window.frame();
        assert!(NSScreen::screens(window.mtm()).iter().all(|screen| rect.origin.x + rect.size.width < screen.frame().origin.x));
        assert!(window.ignoresMouseEvents());
    });
    overlay.show();
    wait("panel order in", || on_main(app, move || panel().isVisible()));
    let (tx, rx) = mpsc::channel();
    overlay.after_hidden(move |_, _| { tx.send(()).ok(); });
    overlay.set_popover(Some(anchor));
    overlay.hide();
    rx.recv_timeout(TIMEOUT).expect("panel hide");
    assert!(!on_main(app, move || panel().isVisible()), "old panel stayed ordered in");
    let next = SHOWS.load(Ordering::SeqCst) + 1;
    overlay.show();
    wait("panel to popover", || SHOWS.load(Ordering::SeqCst) == next && on_main(app, || hosted_view().is_some()));
    overlay.set_popover(None);
    wait("popover removed", || CLOSED.load(Ordering::SeqCst) == next);
    overlay.close();
}

fn drive(app: &AppHandle<()>, overlay: &OverlayHandle<bool>, fitted: &OverlayHandle<f32>, panel: &OverlayHandle<()>) {
    let anchor = on_main(app, install);
    overlay.set_popover(Some(anchor));
    for turn in 0..6 {
        let warm = turn % 2 == 0;
        let width = if warm { 240.0 } else { 320.0 };
        let (tx, rx) = mpsc::channel();
        overlay.resize((width, 120.0));
        overlay.update(move |color, update| {
            *color = warm;
            update.capture_frame(move |_: &mut bool, frame, _| { tx.send(frame).ok(); });
        });
        overlay.show();
        let frame = rx.recv_timeout(TIMEOUT).expect("first frame").expect("readable drawable");
        assert_eq!(frame.width, (width * frame.scale).round() as u32);
        let pixel = &frame.rgba[..4];
        assert!(pixel[3] > 240 && (pixel[0] > pixel[2]) == warm, "stale or empty frame {turn}: {pixel:?}");
        wait("popover attachment", || SHOWS.load(Ordering::SeqCst) == turn + 1 && on_main(app, || hosted_view().is_some()));
        assert_eq!(CLOSED.load(Ordering::SeqCst), turn, "a popover reopened before the previous handoff");
        if turn == 5 {
            overlay.resize((280.0, 150.0));
            let mut moved = anchor;
            moved.anchor[0] += 20.0;
            overlay.set_popover(Some(moved));
            wait("live resize", || on_main(app, || hosted_view().is_some_and(|v| v.bounds().size.width == 280.0)));
            let (tx, rx) = mpsc::channel();
            overlay.after_hidden(move |_, _| { tx.send(()).ok(); });
            let (frame_tx, frame_rx) = mpsc::channel();
            let again = overlay.clone();
            let closed = on_main(app, move || {
                let popover = CURRENT.with_borrow(Clone::clone).expect("open popover");
                popover.setAnimates(false);
                popover.close();
                again.update(move |color, update| {
                    *color = true;
                    update.capture_frame(move |_: &mut bool, frame, _| { frame_tx.send(frame).ok(); });
                });
                again.show();
                popover.delegate().is_none()
            });
            assert!(closed, "AppKit did not complete the non-animated dismissal synchronously");
            wait("same-turn reopen", || SHOWS.load(Ordering::SeqCst) == 7 && on_main(app, || hosted_view().is_some()));
            assert_eq!(CLOSED.load(Ordering::SeqCst), 6);
            let frame = frame_rx.recv_timeout(TIMEOUT).expect("reopened frame").expect("readable drawable");
            assert_eq!(frame.width, (280.0 * frame.scale).round() as u32);
            let pixel = &frame.rgba[..4];
            assert!(pixel[3] > 240 && pixel[0] > pixel[2], "stale or empty reopened frame: {pixel:?}");
            assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
            on_main(app, || {
                let popover = CURRENT.with_borrow(Clone::clone).expect("open popover");
                popover.close();
            });
            rx.recv_timeout(TIMEOUT).expect("native dismissal");
        } else {
            overlay.hide();
            wait("close began", || CLOSING.load(Ordering::SeqCst) == turn + 1);
        }
    }
    wait("final handoff", || CLOSED.load(Ordering::SeqCst) == 7);
    overlay.set_popover(Some(anchor.owner_window_number(u32::MAX)));
    let (tx, rx) = mpsc::channel();
    overlay.show();
    overlay.after_hidden(move |_, _| { tx.send(()).ok(); });
    rx.recv_timeout(TIMEOUT).expect("missing owner cancels reveal");
    assert_eq!(SHOWS.load(Ordering::SeqCst), 7);
    overlay.close();
    check_fitted(app, fitted, anchor);
    check_presenter_change(app, panel, anchor);
    on_main(app, uninstall);
    println!("macos_popover: ten fresh GPU frames, rapid and same-turn reopens, live and fitted resize, dismissal, owner loss and panel handoff passed");
}

fn uninstall() {
    if let Some(observer) = OBSERVER.take() {
        // SAFETY: The registration belongs to this retained observer on the main thread.
        unsafe { NSNotificationCenter::defaultCenter().removeObserver(&observer); }
    }
    CURRENT.take();
    if let Some(owner) = OWNER.take() { owner.close(); }
}

pub fn main() {
    let spec = AppSpec::new("Popover test", (100.0, 100.0), || (), |_, _| el());
    let mut app = App::new(spec).windowless().accessory().args(Vec::new());
    let handle = app.handle();
    let overlay = app.overlay(OverlaySpec::new("Popover", (240.0, 120.0), view).options(OverlayOptions::default()), false);
    let fitted = app.overlay(
        OverlaySpec::new("Prompt", (300.0, 104.0), fitted_view)
            .options(OverlayOptions::default())
            .fit_content_height(),
        104.0,
    );
    let options = OverlayOptions {
        placement: Some(elaris_ui::OverlayPlacement::Rect { x: -16_384.0, y: -16_384.0, width: 120.0, height: 60.0 }),
        input: elaris_ui::OverlayInput::None,
        prewarm: true,
        ..Default::default()
    };
    let panel = app.overlay(
        OverlaySpec::new("Offscreen panel", (120.0, 60.0), |_, _| el()).options(options).macos_level(-2_147_483_624),
        (),
    );
    std::thread::spawn(move || {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drive(&handle, &overlay, &fitted, &panel))).is_err() {
            std::process::exit(1);
        }
        handle.quit();
    });
    app.run();
}
