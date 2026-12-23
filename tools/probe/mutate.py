"""mutate.py NAME: breaks (or fixes) one thing in the working tree."""
import sys
K = "crates/elaris-ui/src/runtime/paint/keep.rs"
S = "crates/elaris-ui/src/runtime/paint/shift.rs"
F = "crates/elaris-ui/src/runtime/paint/build/finish.rs"
C = "crates/elaris-ui/src/runtime/paint/content/shape.rs"
A = "crates/elaris-ui-image/src/pixels.rs"
HOLD = "            if let Some(slot) = self.slots.get_mut(&(h.id, h.level)) {\n                slot.touched = true;\n                slot.last_frame = self.frame;\n                self.pages[slot.page].touched = true;\n            }\n"
EDITS = {
    # The upstream fix for turned elements.
    "fix-turned": [(F, "own_turn.is_none() && !opens_snap_layer", "own_turn.is_none() && turn_index == 0 && !opens_snap_layer")],
    # A shifted copy no longer asks whether its pictures still stand, nor marks them used.
    "shift-hold": [(K, "if plan.mode == shift::ShiftMode::Visible && !self.images.hold_all(&self.paint.keep.prev_images[imgs]) {", "if plan.mode == shift::ShiftMode::Visible && self.paint.keep.prev_images[imgs].len() == usize::MAX {")],
    # A copy marks its slots used but not their page.
    "page-touch": [(A, HOLD, HOLD.replace("                self.pages[slot.page].touched = true;\n", ""))],
    # A copy marks its pages used but not their slots.
    "slot-touch": [(A, HOLD, HOLD.replace("                slot.touched = true;\n", ""))],
    "slot-order": [(A, HOLD, HOLD.replace("                slot.last_frame = self.frame;\n", ""))],
    # An image fitted again is kept, with the mip chosen for its old size.
    "refit-kept": [(C, "                    held = None;\n", "")],
    "flag-unset": [(S, "    if info.group_hidden { flags |= INNER_GROUP_HIDDEN; }\n", "")],
    "flag-unfolded": [(S, "CLIP_HIT | HAS_HIT | INNER_GROUP_HIDDEN);", "CLIP_HIT | HAS_HIT);")],
    "live-generation": [(A, "slot.live.upgrade().is_some_and(|i| i.generation.load(Ordering::Acquire) == held.generation)", "slot.live.strong_count() > 0")],
    # The shifted check reports a race on another thread too.
    "shift-race": [(S, " && !(plan.mode == ShiftMode::Visible && rt.held_images_raced(was.images, &differ))", "")],
    # The upstream fix for a glyph page recycled in the middle of a frame.
    "fix-atlas": [
        (K, "    painted: u64,\n", "    painted: u64,\n    /// Glyph pages recycled when this paint began: one recycled since holds other glyphs.\n    glyph_resets: u64,\n"),
        (K, "        let k = &mut self.paint.keep;\n        k.recording = !lifted;\n", "        let glyph_resets = self.text.atlas.resets();\n        let k = &mut self.paint.keep;\n        k.glyph_resets = glyph_resets;\n        k.recording = !lifted;\n"),
        (K, "        let k = &self.paint.keep;\n        if !k.on || !k.clean[i] { return None; }\n", "        if self.text.atlas.resets() != self.paint.keep.glyph_resets { self.paint.keep.on = false; }\n        let k = &self.paint.keep;\n        if !k.on || !k.clean[i] { return None; }\n"),
        (K, "    fn keep_check(&mut self, r: usize) {\n", "    fn keep_check(&mut self, r: usize) {\n        if self.text.atlas.resets() != self.paint.keep.glyph_resets { return; }\n"),
    ],
}
for path, old, new in EDITS[sys.argv[1]]:
    text = open(path).read()
    assert text.count(old) == 1, f"{sys.argv[1]}: {text.count(old)} places in {path}"
    open(path, "w").write(text.replace(old, new))
    print(f"{sys.argv[1]}: changed {path}")
