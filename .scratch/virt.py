"""Upper bound of the gain: mount only the tab rows near the screen."""
import re, pathlib
p = pathlib.Path("src/ui/sidebar/tabs/sections.rs")
s = p.read_text()
old = "    let lines = state\n        .tab_drag\n        .preview_rows(section, &state.folder_outline(section));\n"
assert s.count(old) == 1, s.count(old)
s = s.replace(old, "    rows = rows.virtualize(theme::ROW_HEIGHT + theme::TAB_GAP);\n" + old)
p.write_text(s)
