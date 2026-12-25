use super::{Action, RuntimeCore};
#[cfg(feature = "native-swiftui")]
use crate::native_view::SwiftKind;
use crate::{
    NativeValue, NodeId,
    native_view::{ControlKind, Declaration},
};

#[derive(PartialEq)]
pub(in crate::runtime) struct Target {
    node: NodeId,
    kind: ControlKind,
    hosted: bool,
    #[cfg(feature = "native-swiftui")]
    component: Option<String>,
}

impl Target {
    fn new(rt: &RuntimeCore, node: NodeId, decl: &Declaration) -> Self {
        Self {
            node,
            kind: decl.control,
            hosted: rt.native_view_is_hosted(node),
            #[cfg(feature = "native-swiftui")]
            component: decl.component().map(str::to_owned),
        }
    }

    pub(super) fn resolve<'a>(&self, rt: &'a RuntimeCore, path: &str) -> Option<(usize, &'a Declaration)> {
        let node = &rt.tree.nodes[rt.live_index(path)?];
        if self.node != node.id || self.hosted != rt.native_view_is_hosted(node.id) {
            return None;
        }
        let (index, decl) = rt.active_native(node.key.as_deref()?)?;
        if rt.tree.nodes[index].id != self.node || self.kind != decl.control {
            return None;
        }
        #[cfg(feature = "native-swiftui")]
        if self.component.as_deref() != decl.component() {
            return None;
        }
        Some((index, decl))
    }
}

impl Declaration {
    pub(super) fn checked_value(&self, value: NativeValue) -> Option<NativeValue> {
        #[cfg(feature = "native-swiftui")]
        if matches!(self.control, ControlKind::SwiftUi(SwiftKind::Progress | SwiftKind::Gauge)) {
            return None;
        }
        match (self.value, value) {
            (Some(NativeValue::Boolean(_)), NativeValue::Boolean(_)) => Some(value),
            (Some(NativeValue::Number(_)), NativeValue::Number(n)) if n.is_finite() => {
                let (min, max) = self.range?;
                Some(NativeValue::Number(n.clamp(min, max)))
            }
            (Some(NativeValue::Selection(_)), NativeValue::Selection(i))
                if i < self.segments.len() && !self.disabled_segments.contains(&i) =>
            {
                Some(value)
            }
            _ => None,
        }
    }
}

impl RuntimeCore {
    fn active_native(&self, key: &str) -> Option<(usize, &Declaration)> {
        let decl = self.native_views().iter().find(|d| d.key == key)?;
        let index = self.live_named(None, key)?;
        let viewport = self.native_view_is_hosted(self.tree.nodes[index].id).then_some(self.viewport);
        (decl.enabled
            && !self.node_disabled(index)
            && self.native_presentation(index, decl.control, viewport).is_some())
        .then_some((index, decl))
    }

    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn queue_native_press(&mut self, key: &str) -> bool {
        let Some((i, decl)) = self.active_native(key) else { return false };
        match decl.control {
            ControlKind::AppKitButton => {}
            #[cfg(feature = "native-swiftui")]
            ControlKind::SwiftUi(SwiftKind::Button) => {}
            _ => return false,
        }
        let node = &self.tree.nodes[i];
        if node.handlers.on_press.is_none() {
            return false;
        }
        let action = Action::NativePress(Target::new(self, node.id, decl), node.path.clone());
        self.frame.queue.push(action);
        true
    }

    #[cfg(feature = "native-swiftui")]
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn queue_native_message(&mut self, key: &str, message: String) -> bool {
        let Some((i, decl)) = self.active_native(key) else { return false };
        if !matches!(decl.control, ControlKind::SwiftUi(SwiftKind::Custom | SwiftKind::TextField)) {
            return false;
        }
        let node = &self.tree.nodes[i];
        if node.handlers.on_native_message.is_none() {
            return false;
        }
        let action = Action::NativeMessage(Target::new(self, node.id, decl), node.path.clone(), message);
        self.frame.queue.push(action);
        true
    }

    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn queue_native_value(&mut self, key: &str, value: NativeValue) -> bool {
        let Some((i, decl)) = self.active_native(key) else { return false };
        let Some(value) = decl.checked_value(value) else { return false };
        let node = &self.tree.nodes[i];
        if node.handlers.on_native_value.is_none() {
            return false;
        }
        let target = Target::new(self, node.id, decl);
        if let Some(Action::NativeValue(previous, _, pending)) = self.frame.queue.last_mut()
            && *previous == target
        {
            *pending = value;
        } else {
            self.frame.queue.push(Action::NativeValue(target, node.path.clone(), value));
        }
        true
    }
}
