//! `El::scroll_memory`: opening a viewport where it was left, and keeping that place as it moves.
use super::*;
use crate::el::scroll_memory::{MemoryId, Place, TopRow};
use crate::el::virtual_list::VirtualList;

/// The memory a viewport opened from.
#[derive(Clone, Debug, Default)]
pub(in crate::runtime) struct Recalled {
    /// None until it opened, and no memory's once it left.
    from: Option<MemoryId>,
    /// The offset last kept in it, and the commit that offset belongs to.
    kept: Option<([f64; 2], u64)>,
}

/// What a viewport's memory knows it by.
fn name(n: &Node) -> &str {
    n.key.as_deref().unwrap_or(&n.path)
}

impl RuntimeCore {
    /// Moves each viewport that mounted, or was given another memory, to the place that memory
    /// holds. The scroll requests of the same change run after this, and win.
    pub(in crate::runtime) fn recall_scrolls(&mut self, app: &mut dyn AppDriver) {
        if !self.tree.has_scroll_memory { return; }
        let lists = self.node_lists();
        let (mut requests, mut opened, mut swapped) = (Vec::new(), Vec::new(), false);
        for &i in &lists.scroll_memory {
            if self.subtree_exiting(i) { continue; }
            let n = &self.tree.nodes[i];
            let Some((memory, shows)) = n.handlers.get().and_then(|h| h.scroll_memory.as_ref()) else { continue };
            let Some(st) = self.scroll.scrolls.get_mut(&n.id) else { continue };
            if st.recalled.from.as_ref().is_some_and(|from| memory.is(from)) { continue; }
            let stayed = std::mem::replace(&mut st.recalled, Recalled { from: Some(memory.id()), kept: None }).from.is_some();
            swapped |= stayed;
            let end = if n.scroll.is_some_and(|s| s.stick_bottom) { f64::INFINITY } else { 0.0 };
            let start = || stayed.then_some(Place { shows: *shows, offset: [0.0, end], row: None });
            let Some(place) = memory.place(name(n), *shows).or_else(start) else { continue };
            let to = |key, x, y, anchor| ScrollRequest { key, x, y: Some(y), glide: None, anchor, source: crate::ScrollSource::Programmatic, hand: false };
            let [x, y] = place.offset;
            opened.push(n.id);
            requests.push(to(n.path.clone(), Some(x), y, ScrollAnchor::None));
            // The row after the offset, so it decides.
            if let Some(top) = place.row
                && let Some(row) = self.row_for(&n.path, &top)
            {
                requests.push(to(row, None, top.at, ScrollAnchor::Top));
            }
        }
        if requests.is_empty() { return; }
        // What it showed before may have left a hold on a row this place shows too.
        if swapped { self.drop_scroll_holds(); }
        self.scroll_to_offsets(app, requests);
        for id in opened {
            if let Some(st) = self.scroll.scrolls.get_mut(&id) { st.opened(); }
        }
    }

    /// Keeps where this frame shows each viewport with a memory.
    pub(in crate::runtime) fn remember_scrolls(&mut self) {
        if !self.tree.has_scroll_memory { return; }
        let (lists, commit) = (self.node_lists(), self.commit.commit_gen());
        for &i in &lists.scroll_memory {
            let n = &self.tree.nodes[i];
            if self.subtree_exiting(i) {
                // Back before it faded out, it opens as if it had gone.
                if let Some(st) = self.scroll.scrolls.get_mut(&n.id) { st.recalled = Recalled { from: Some(MemoryId::new()), kept: None }; }
                continue;
            }
            let Some((memory, shows)) = n.handlers.get().and_then(|h| h.scroll_memory.as_ref()) else { continue };
            let Some(st) = self.scroll.scrolls.get(&n.id) else { continue };
            // Until it opened from this memory, its offset is another page's.
            if !st.recalled.from.as_ref().is_some_and(|from| memory.is(from)) { continue; }
            let y = if st.pinned() { f64::INFINITY } else { st.offset.clamp(0.0, st.max) };
            let kept = ([st.x.offset, y], commit);
            if st.recalled.kept == Some(kept) { continue; }
            let row = if y > 0.5 && y.is_finite() { self.top_row(&n.path, y) } else { None };
            memory.keep(name(n), Place { shows: *shows, offset: kept.0, row });
            if let Some(st) = self.scroll.scrolls.get_mut(&n.id) { st.recalled.kept = Some(kept); }
        }
    }

    /// The vertical virtual lists in `viewport`, by path.
    fn lists_in(&self, viewport: &str) -> impl Iterator<Item = (&String, &VirtualList)> {
        self.commit.virtuals.iter().filter(move |(_, v)| v.scroll_path == viewport && !v.horizontal)
    }

    /// The row at the top of `viewport` scrolled to `y`. None where the view starts above or below
    /// its list: the offset says it all.
    fn top_row(&self, viewport: &str, y: f64) -> Option<TopRow> {
        self.lists_in(viewport).filter(|(_, v)| f64::from(v.top) <= y).find_map(|(_, v)| {
            let (key, start) = v.first_visible(v.at(y as f32, false).0, |_| true)?;
            Some(TopRow { index: v.index_of(&key)?, key, at: f64::from(v.top + start) - y })
        })
    }

    /// The path of row `top` in `viewport`, or of the row that has its number now that it's gone.
    /// Two lists there leave it to the offset which of them that is.
    fn row_for(&self, viewport: &str, top: &TopRow) -> Option<String> {
        let found = self.lists_in(viewport).find(|(_, v)| v.index_of(&top.key).is_some());
        let (list, row) = found.map(|(list, _)| (list, &top.key)).or_else(|| {
            let mut lists = self.lists_in(viewport);
            let ((list, v), None) = (lists.next()?, lists.next()) else { return None };
            Some((list, v.keys.get(top.index).or(v.keys.last())?))
        })?;
        Some(element_path::child_path(list, row))
    }
}

#[cfg(test)]
#[path = "memory_tests.rs"]
mod tests;
