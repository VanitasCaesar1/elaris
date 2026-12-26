use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained, sel};
use objc2_app_kit::NSControl;
use objc2_foundation::NSObject;
use std::sync::{Arc, Mutex};

use crate::{NativeValue, Waker, native_view::ControlKind};

pub(super) type Events = Arc<Mutex<Vec<NativeEvent>>>;

#[derive(Clone, Debug)]
pub(super) enum NativeEvent {
    Press(String, u64),
    Value(String, u64, NativeValue),
    #[cfg(feature = "native-swiftui")]
    Message(String, u64, String),
}

pub(super) fn queue_native_event(queue: &Events, event: NativeEvent) {
    let mut queue = crate::sync::lock_unpoisoned(queue);
    if let NativeEvent::Value(key, host, value) = &event
        && let Some(NativeEvent::Value(k, id, previous)) = queue.last_mut()
        && k == key
        && id == host
    {
        *previous = *value;
        return;
    }
    queue.push(event);
}

pub(super) fn retain_live_native_events(
    events: &mut Vec<NativeEvent>,
    mut active_host: impl FnMut(&str) -> Option<u64>,
) {
    events.retain(|event| match event {
        NativeEvent::Press(key, id) | NativeEvent::Value(key, id, _) => active_host(key) == Some(*id),
        #[cfg(feature = "native-swiftui")]
        NativeEvent::Message(key, id, _) => active_host(key) == Some(*id),
    });
}

pub(super) struct TargetState {
    key: String,
    host_id: u64,
    events: Events,
    wake: Waker,
    kind: ControlKind,
}

impl TargetState {
    fn event(&self, sender: &NSControl) -> Option<NativeEvent> {
        let press = || NativeEvent::Press(self.key.clone(), self.host_id);
        let value = |value| NativeEvent::Value(self.key.clone(), self.host_id, value);
        // SAFETY: This target is installed only on the matching NSControl subclass. All
        // values are read synchronously, before Swift or AppKit can emit another event.
        unsafe {
            Some(match self.kind {
                ControlKind::AppKitButton => press(),
                ControlKind::Slider => value(NativeValue::Number(sender.doubleValue())),
                ControlKind::Segmented => {
                    let index: isize = msg_send![sender, selectedSegment];
                    value(NativeValue::Selection(index.try_into().ok()?))
                }
                #[cfg(not(feature = "native-swiftui"))]
                ControlKind::Switch => {
                    let state: isize = msg_send![sender, state];
                    value(NativeValue::Boolean(state == 1))
                }
                #[cfg(feature = "native-swiftui")]
                ControlKind::Switch | ControlKind::SwiftUi(_) => {
                    use crate::native_view::SwiftKind;
                    let number: f64 = msg_send![sender, elarisValue];
                    match self.kind {
                        ControlKind::SwiftUi(SwiftKind::Button) => press(),
                        ControlKind::SwiftUi(SwiftKind::TextField | SwiftKind::Custom) => {
                            let text: Retained<objc2_foundation::NSString> = msg_send![sender, elarisMessage];
                            NativeEvent::Message(self.key.clone(), self.host_id, text.to_string())
                        }
                        ControlKind::Switch | ControlKind::SwiftUi(SwiftKind::Toggle) => {
                            value(NativeValue::Boolean(number != 0.0))
                        }
                        ControlKind::SwiftUi(SwiftKind::Slider | SwiftKind::Scrubber | SwiftKind::Stepper) => {
                            value(NativeValue::Number(number))
                        }
                        ControlKind::SwiftUi(SwiftKind::Segmented | SwiftKind::Menu) => {
                            value(NativeValue::Selection(number as usize))
                        }
                        _ => return None,
                    }
                }
            })
        }
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ElarisNativeControlTarget"]
    #[ivars = TargetState]
    pub(super) struct Target;

    impl Target {
        #[unsafe(method(elarisNativeAction:))]
        fn pressed(&self, sender: &NSControl) {
            let state = self.ivars();
            if !sender.isEnabled() || sender.isHiddenOrHasHiddenAncestor() { return; }
            if let Some(event) = state.event(sender) {
                queue_native_event(&state.events, event);
                (state.wake)();
            }
        }
    }
);

impl Target {
    pub(super) fn bind(
        view: &NSControl,
        key: String,
        kind: ControlKind,
        host_id: u64,
        events: Events,
        wake: Waker,
    ) -> Retained<Self> {
        let state = TargetState { key, host_id, events, wake, kind };
        let this = view.mtm().alloc().set_ivars(state);
        // SAFETY: The host retains the target until both selectors have been cleared.
        unsafe {
            let target: Retained<Self> = msg_send![super(this), init];
            view.setTarget(Some(&target));
            view.setAction(Some(sel!(elarisNativeAction:)));
            target
        }
    }
}
