//! `El::scroll_memory`: where scroll viewports were left, kept by the app while they are gone.
//! The runtime side is in `runtime/scroll/memory.rs`.

use super::*;
use std::cell::RefCell;
use std::rc::Weak;

/// Where scroll viewports were left. A viewport's offset goes with its element, so a page that
/// left the tree would open at its top again. Keep one of these for each page an app comes back
/// to (an entry of its Back list, a tab) and give it to the page's viewports with
/// [`El::scroll_memory`]. Clones share their places.
#[derive(Clone, Default)]
pub struct ScrollMemory(Rc<Places>);

type Places = RefCell<Vec<(String, Place)>>;

/// Names a [`ScrollMemory`] without keeping it: enough to tell whether a viewport has another.
pub(crate) type MemoryId = Weak<Places>;

/// Where one viewport was left.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Place {
    /// What it listed then (`El::scroll_memory`).
    pub shows: u64,
    /// `[x, y]`; `y` is infinite for a `stick_bottom` viewport held at its end.
    pub offset: [f64; 2],
    pub row: Option<TopRow>,
}

/// The virtual row at the top of the view. Rows come and go while the viewport is away, and
/// measure anew when it's back, so it says where the reader was better than an offset.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TopRow {
    pub key: String,
    pub index: usize,
    /// How far its top is below the viewport's.
    pub at: f64,
}

impl ScrollMemory {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn id(&self) -> MemoryId {
        Rc::downgrade(&self.0)
    }

    pub(crate) fn is(&self, id: &MemoryId) -> bool {
        std::ptr::eq(Rc::as_ptr(&self.0), id.as_ptr())
    }

    /// Where `viewport` was left, if it listed `shows` then too.
    pub(crate) fn place(&self, viewport: &str, shows: u64) -> Option<Place> {
        let places = self.0.borrow();
        places.iter().find(|(key, place)| key == viewport && place.shows == shows).map(|(_, place)| place.clone())
    }

    pub(crate) fn keep(&self, viewport: &str, place: Place) {
        let mut places = self.0.borrow_mut();
        match places.iter_mut().find(|(key, _)| key == viewport) {
            Some((_, kept)) => *kept = place,
            None => places.push((viewport.to_owned(), place)),
        }
    }
}

impl std::fmt::Debug for ScrollMemory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ScrollMemory").field(&self.0.borrow()).finish()
    }
}

impl El {
    /// On a scroll viewport: opens it where `memory` last saw it, before its first frame draws,
    /// and keeps that place up to date. Given another memory while it stays mounted (the page of
    /// another tab), it moves to the place that one holds, or to its start. A scroll request in
    /// the same change wins, so a link to a row still lands on it.
    ///
    /// `shows` says what it lists (a hash of its folder, its search): a place kept while it
    /// listed something else isn't used. Pass 0 where that never changes.
    ///
    /// The viewport is known in `memory` by its key, or by its path when it has none. Over a
    /// virtual list the place is the row at the top of the view (the one that took its number, if
    /// it's gone), so it holds when rows were added or measure differently; a viewport left at
    /// its very top opens at its top.
    ///
    /// ```
    /// # use elaris_ui::{El, ScrollMemory, ScrollSpec, col};
    /// # struct Page { scroll: ScrollMemory, folder: u64 }
    /// # fn rows() -> Vec<El> { Vec::new() }
    /// # fn view(page: &Page) -> El {
    /// col().key("list").scroll(ScrollSpec::default()).scroll_memory(&page.scroll, page.folder).children(rows())
    /// # }
    /// ```
    pub fn scroll_memory(mut self, memory: &ScrollMemory, shows: u64) -> Self {
        self.handlers.scroll_memory = Some((memory.clone(), shows));
        self
    }
}
