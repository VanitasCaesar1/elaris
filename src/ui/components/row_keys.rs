// SPDX-License-Identifier: GPL-3.0-only

//! The keyboard in a page's list whose rows hold buttons. The list is one Tab stop: its focus group
//! moves between rows, and what's here adds the way through a row's buttons, and the way to the
//! search field above the list and back.

use elaris_ui::{Key, KeyEvent, Mods, Tx};

/// Focuses the row keyed `key`, scrolling to it. A list builds only the rows near its viewport, so
/// focus waits for one that isn't there yet.
pub(crate) fn focus(tx: &mut Tx, key: String) {
    tx.scroll_into_view(key.clone());
    tx.focus_when_shown(key, true);
}

/// Right and Left step from a row through its buttons and back. On a button, Up and Down go to the
/// rows beside its own, and Shift+Tab to its own. Up from the first row goes to the field keyed
/// `search`. `stops` are the keys of the row and then its buttons, and `beside` is the key of the
/// row below (`true`) or above.
pub(crate) fn arrows(
    event: &KeyEvent,
    tx: &mut Tx,
    stops: &[String],
    search: &str,
    beside: impl FnOnce(bool) -> Option<String>,
) -> bool {
    let at = stops
        .iter()
        .position(|stop| tx.focused() == Some(stop.as_str()))
        .unwrap_or(0);
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    if event.key == Key::Tab && event.mods == shift && at > 0 {
        tx.focus(stops[0].clone(), true);
        return true;
    }
    if event.mods != Mods::default() {
        return false;
    }
    match event.key {
        Key::Right if at + 1 < stops.len() => tx.focus(stops[at + 1].clone(), true),
        Key::Left if at > 0 => tx.focus(stops[at - 1].clone(), true),
        Key::Up | Key::Down => match beside(event.key == Key::Down) {
            // From a row itself, the list's focus group moves on.
            Some(_) if at == 0 => return false,
            Some(row) => focus(tx, row),
            None if event.key == Key::Up => tx.focus(search, true),
            None => {}
        },
        _ => return false,
    }
    true
}
