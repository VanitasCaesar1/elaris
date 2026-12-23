"""What light rows would cost: tab rows past the 55th keep their box and drop their contents."""
import pathlib
p = pathlib.Path("src/ui/sidebar/tabs/sections.rs")
s = p.read_text()
old = "    while let Some(line) = visible.next() {\n"
assert s.count(old) == 1, s.count(old)
s = s.replace(old, old + "        let light = matches!(super::row::light_mode(), 1 | 2) && index >= 55;\n")
old = "                        (PreviewItem::Tab(id), _) => tabs.get(&id).map_or_else(el, |tab| {\n                            tab_row(\n"
assert s.count(old) == 1, s.count(old)
s = s.replace(old, "                        (PreviewItem::Tab(id), _) => tabs.get(&id).map_or_else(el, |tab| {\n                            if light {\n                                return super::row::light_row(state, tab, section, Some(id) == active, index, count);\n                            }\n                            if super::row::light_mode() == 3 {\n                                let look = (id.raw(), Some(id) == active, index, count, state.tab_drag.is_hidden(id), state.tab_selected(id), (tab.loading, tab.asleep, tab.playing_audio, tab.muted), tab.label(), tab.sidebar_title());\n                                return elaris_ui::memo(format!(\"tab-{}\", id.raw()), look, || tab_row(state, tab, section, Some(id) == active, index, count, theme, TabRowStyle::Standalone));\n                            }\n                            tab_row(\n")
p.write_text(s)
p = pathlib.Path("src/ui/sidebar/tabs/row.rs")
s = p.read_text()
s += '''
pub(super) fn light_mode() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| std::env::var("LIGHT").map_or(0, |n| n.parse().unwrap()))
}

pub(super) fn light_row(
    state: &AppState,
    tab: &Tab,
    section: TabSection,
    active: bool,
    index: usize,
    count: usize,
) -> El {
    let id = tab.id();
    let row = el()
        .key(format!("tab-{}", id.raw()))
        .w_full()
        .h(theme::ROW_HEIGHT)
        .on_layout_tx(move |state: &mut AppState, rect, tx| {
            let target_ready = state.tab_drag.record_tab_rect(section, id, rect);
            if target_ready {
                tx.animated();
                tx.motion(theme::TAB_REORDER_MOTION);
                tx.wake_after(std::time::Duration::ZERO);
            } else {
                tx.live_only();
            }
        });
    if light_mode() == 1 {
        return row;
    }
    let row = keyboard_reachable(row)
        .label(tab.label())
        .role("tab")
        .checked(active)
        .focus_selected(active)
        .position_in_set(index + 1, count)
        .on_press_tx(move |state: &mut AppState, tx| activate_pressed(state, id, tx))
        .on_middle_press(move |state: &mut AppState, tx| close_pressed(state, id, tx))
        .on_secondary_press(move |state: &mut AppState, press, tx| {
            open_tab_menu(state, id, press, &format!("tab-{}", id.raw()), tx);
        });
    let _ = state;
    tab_drag_handler(row, id, move |state| {
        split_tabs::members(state, section, id).unwrap_or_else(|| vec![id])
    })
}
'''
p.write_text(s)
