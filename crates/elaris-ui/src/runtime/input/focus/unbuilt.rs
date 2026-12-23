//! Focus stops outside a virtual list's window: a focus group's keys, and Tab into the group,
//! reach every row of the list, whether or not it has nodes.

use std::ops::Range;

use super::*;
use crate::El;
use crate::runtime::selectable::virtual_selection::Source;

/// A stop of a focus group: one of its items, or a run of virtual rows without nodes, which may
/// hold more.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Stop {
    Item(usize),
    Rows { list: usize, rows: Range<usize> },
}

/// Where a key takes focus: an item, or one in row `row` of the virtual list at node `list`, which
/// is to be built first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Target {
    Item(usize),
    Row { list: usize, row: usize },
}

impl Stop {
    /// Where focus lands coming to this stop: going `back`, on the last of its rows.
    pub(super) fn target(&self, back: bool) -> Target {
        match self {
            Stop::Item(item) => Target::Item(*item),
            Stop::Rows { list, rows } => Target::Row { list: *list, row: if back { rows.end - 1 } else { rows.start } },
        }
    }
}

impl RuntimeCore {
    /// The stops of focus group `g` in order, each with its place among the nodes, doubled so
    /// that unbuilt rows sort before the node they precede (`2 * node`) and an item at its own
    /// (`2 * node + 1`).
    pub(super) fn group_stops(&self, g: usize) -> Vec<(usize, Stop)> {
        let nodes = &self.tree.nodes;
        let mut stops: Vec<_> = (0..nodes.len())
            .filter(|&j| self.can_focus(j) && self.focus_group(j) == Some(g))
            .map(|j| (2 * j + 1, Stop::Item(j)))
            .collect();
        for list in self.group_lists(g) {
            let Some(v) = self.commit.virtuals.get(&nodes[list].path) else { continue };
            let (mut from, mut end) = (0, list + 1);
            for c in (list + 1..nodes.len()).take_while(|&j| nodes[j].parent >= Some(list)) {
                end = c + 1;
                if nodes[c].parent != Some(list) { continue; }
                // A row on its way out has left the keys.
                let Some(row) = nodes[c].key.as_deref().and_then(|key| v.index_of(key)) else { continue };
                if row > from { stops.push((2 * c, Stop::Rows { list, rows: from..row })); }
                from = from.max(row + 1);
            }
            if from < v.keys.len() { stops.push((2 * end, Stop::Rows { list, rows: from..v.keys.len() })); }
        }
        stops.sort_by_key(|&(at, _)| at);
        stops
    }

    /// The virtual lists whose rows are items of focus group `g`, itself included.
    fn group_lists(&self, g: usize) -> impl Iterator<Item = usize> + '_ {
        let lists = if self.commit.virtuals.is_empty() { 0..0 } else { g..self.tree.nodes.len() };
        lists.filter(move |&j| self.tree.nodes[j].virtual_list && (j == g || self.focus_group(j) == Some(g)) && self.reachable(j))
    }

    /// Builds row `row` of the virtual list at node `list`, scrolls to it, and returns the item
    /// there to focus: the first that `pick` takes, else the row's first, or going `back` its
    /// last. A row without one is passed over, on in the same direction.
    pub(super) fn build_stop(&mut self, app: &mut dyn AppDriver, list: usize, mut row: usize, back: bool, pick: impl Fn(&Node) -> bool) -> Option<usize> {
        let mut list = self.tree.nodes[list].path.clone();
        // Each pass builds a window of rows, so a few get past any run of headings.
        for _ in 0..4 {
            let key = self.commit.virtuals.get(&list)?.keys.get(row)?.clone();
            let path = element_path::node_path(&list, Some(&key), 0);
            self.reveal_row(app, &crate::runtime::ScrollReveal::into_view(None, path.clone()), true);
            self.step_scroll(0.0);
            let at = self.node_index(&path)?;
            let nodes = &self.tree.nodes;
            let end = (at + 1..nodes.len()).take_while(|&j| nodes[j].parent >= Some(at)).last().unwrap_or(at) + 1;
            let l = self.node_index(&list)?;
            let g = nodes[l].focus.group.then_some(l).or_else(|| self.focus_group(l))?;
            let stops = self.group_stops(g);
            let picked = stops.iter().filter(|&&(k, _)| k > 2 * at && k < 2 * end)
                .find_map(|(_, stop)| match *stop { Stop::Item(j) if pick(&nodes[j]) => Some(j), _ => None });
            if picked.is_some() { return picked; }
            let next = if back {
                stops.iter().rfind(|&&(k, _)| k < 2 * end)
            } else {
                stops.iter().find(|&&(k, _)| k > 2 * at)
            };
            match next?.1.target(back) {
                Target::Item(item) => return Some(item),
                Target::Row { list: on, row: next } => (list, row) = (nodes[on].path.clone(), next),
            }
        }
        None
    }

    /// `target`, the stop Tab or F6 comes to, unless it stands for a focus group whose selected
    /// row ([`El::virtual_selected_row`]) has no nodes: then that row's item, as when it has.
    pub(super) fn selected_stop(&mut self, app: &mut dyn AppDriver, target: usize) -> Option<usize> {
        let n = &self.tree.nodes[target];
        if n.focus.selected || self.kbd.focus.is(&n.path) { return Some(target); }
        let away = self.focus_group(target).and_then(|g| self.group_lists(g).find_map(|list| {
            let v = self.commit.virtuals.get(&self.tree.nodes[list].path)?;
            let row = v.index_of(v.selected.as_deref()?)?;
            (!v.is_mounted(row)).then_some((list, row))
        }));
        let Some((list, row)) = away else { return Some(target) };
        let path = n.path.clone();
        self.build_stop(app, list, row, false, |n| n.focus.selected).or_else(|| self.node_index(&path))
    }

    /// The first stop whose label starts with `prefix`, in order from the first, or from past
    /// `pos` and around to it when a repeated letter `cycles` through the stops it starts.
    pub(super) fn typed_target(&self, app: &dyn ViewDriver, stops: &[(usize, Stop)], pos: Option<usize>, prefix: &str, cycles: bool) -> Option<Target> {
        if prefix.is_empty() { return None; }
        let from = pos.filter(|_| cycles).map_or(0, |p| p + 1);
        (0..stops.len()).map(|k| &stops[(from + k) % stops.len()].1).find_map(|stop| match stop {
            Stop::Item(item) => label_starts(self.tree.nodes[*item].label.as_deref(), prefix).then_some(Target::Item(*item)),
            Stop::Rows { list, rows } => rows.clone()
                .find(|&row| self.unbuilt_label_starts(app, *list, row, prefix))
                .map(|row| Target::Row { list: *list, row }),
        })
    }

    /// Whether an item in row `row` of the virtual list at node `list`, which has no nodes, is
    /// labelled with `prefix` first. Without [`El::virtual_row_labels`] a row built by index is
    /// built for this and dropped.
    fn unbuilt_label_starts(&self, app: &dyn ViewDriver, list: usize, row: usize, prefix: &str) -> bool {
        let Some(v) = self.commit.virtuals.get(&self.tree.nodes[list].path) else { return false };
        if let Some(labels) = &v.row_labels {
            return label_starts(Some(&labels.get(app.states_ref(), row)), prefix);
        }
        match v.selection.pins.source() {
            Some(Source::Rebuild(rows)) => self.item_label_starts(&(rows.build)(app.states_ref(), row), prefix),
            Some(Source::Stored) => v.selection.stored.get(&row).is_some_and(|el| self.item_label_starts(el, prefix)),
            None => false,
        }
    }

    /// [`Self::unbuilt_label_starts`] for `el` and what is inside it. A control inside an item is
    /// none, and a group inside this one keeps its own.
    fn item_label_starts(&self, el: &El, prefix: &str) -> bool {
        let focus = &el.cold.focus;
        let presses = self.commit.defaults.web_focus && el.handlers.on_press.is_some() && PRESSABLE_ROLES.contains(&el.role_name());
        if !focus.disabled && !focus.opt_out && (focus.enabled || presses) {
            return label_starts(el.cold.label.as_deref(), prefix);
        }
        let shared = el.memo_built().map_or(&[][..], |built| &built.children.children);
        !focus.group && shared.iter().chain(&el.children).any(|child| self.item_label_starts(child, prefix))
    }
}

/// Whether `label` starts with `prefix`, which is lowercase already.
pub(super) fn label_starts(label: Option<&str>, prefix: &str) -> bool {
    let label = label.unwrap_or("");
    // Most labels in a long list part at the first letter, before a lowercase copy is made.
    let first = |text: &str| text.chars().next().and_then(|c| c.to_lowercase().next());
    first(label) == first(prefix) && label.to_lowercase().starts_with(prefix)
}
