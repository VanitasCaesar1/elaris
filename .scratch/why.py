"""Scratch only: makes paint keep say which rule stops each node from being copied."""
import re
p = 'crates/elaris-ui/src/runtime/paint/shift.rs'
t = open(p).read()
at = t.index('pub(super) fn plan(')
end = t.index('\n#[inline(always)]\nfn shift_instance', at)
body = t[at:end].replace('return None;', 'return no(line!());')
t = t[:at] + body + t[end:]
t += '''
thread_local! { pub(super) static NO: std::cell::Cell<u32> = const { std::cell::Cell::new(0) }; }
fn no(line: u32) -> Option<ShiftPlan> { NO.set(line); None }
'''
open(p, 'w').write(t)
p = 'crates/elaris-ui/src/runtime/paint/keep.rs'
t = open(p).read()
def sub(old, new):
    global t
    assert t.count(old) == 1, (t.count(old), old)
    t = t.replace(old, new)
sub('''        if !self.paint.keep.recording || !self.paint.keep.recs[i].keep { return None; }
''', '''        if !self.paint.keep.recording || !self.paint.keep.recs[i].keep {
            say(self, i, format!("may not be copied: fits {}, dynamic {}, {}", self.paint.keep.fits[i], self.paint.keep.keep_at.get(i).copied().unwrap_or(false), self.why_unfit(i)));
            return None;
        }
''')
sub('''        if !k.on || !k.clean[i] { return None; }
''', '''        if !k.on || !k.clean[i] { say(self, i, format!("not clean: on {}, {}", k.on, self.why_not_clean(i))); return None; }
''')
sub('''        if !r.keep || r.end as usize - o != end - i { return None; }
''', '''        if !r.keep || r.end as usize - o != end - i { say(self, i, format!("last paint may not be copied: keep {}", r.keep)); return None; }
''')
sub('''        let plan = shift::plan(self, i, o, pinh, pcold, inh, inh_base)?;
''', '''        let Some(plan) = shift::plan(self, i, o, pinh, pcold, inh, inh_base) else {
            let sr = self.paint.keep.prev_shift[o];
            say(self, i, format!("no plan, shift.rs:{} flags {:07b}", shift::NO.get(), sr.flags));
            return None;
        };
        say(self, i, format!("copied {:?}", plan.mode == shift::ShiftMode::Offscreen));
''')
sub('''            self.keep_copy(i, o, end, glyph_count);
''', '''            say(self, i, "copied in place".into());
            self.keep_copy(i, o, end, glyph_count);
''')
t += '''
fn say(rt: &RuntimeCore, i: usize, what: String) {
    if crate::WHY.load(std::sync::atomic::Ordering::Relaxed) {
        let n = &rt.tree.nodes[i];
        let off = n.parent.is_some();
        println!("WHY {} | {what} | {off}", n.path);
    }
}
impl RuntimeCore {
    fn why_unfit(&self, i: usize) -> String {
        let n = &self.tree.nodes[i];
        let mut why = Vec::new();
        let mut is = |yes: bool, name: &'static str| if yes { why.push(name); };
        is(n.input.is_some(), "input"); is(n.ime_cursor, "ime"); is(!n.live.is_empty(), "live"); is(n.vis.surface.is_some(), "surface");
        is(n.vis_flags.cache(), "cache"); is(n.vis_flags.raise(), "raise"); is(n.static_scale != 1.0, "scale"); is(n.scale_track, "scale track"); is(n.vis.mark != 0, "mark");
        if let Some(c) = n.cold.get() {
            is(c.scroll.is_some(), "scroll"); is(c.looping.is_some(), "looping"); is(c.material.is_some(), "material"); is(c.sticky.is_some(), "sticky");
            is(c.above.is_some(), "above"); is(c.matched.is_some(), "matched"); is(c.help_open, "help");
        }
        if let Some(c) = n.vis.cold.get() {
            is(c.backdrop_blur > 0.0, "backdrop"); is(c.unpainted, "unpainted"); is(c.effect.is_some(), "effect"); is(c.shader.is_some(), "shader"); is(c.pixels.is_some(), "pixels"); is(c.web_image.is_some(), "web image");
        }
        if let Some(c) = n.text.as_ref().and_then(|t| t.cold.get()) {
            is(!c.links.is_empty(), "links"); is(c.advance_in.is_some(), "advance"); is(c.pills.iter().any(crate::text::PillChip::has_image), "pills");
        }
        is(self.paint.row_mask[i] >= 0.0, "row mask"); is(self.paint.keep.ranged.get(i).copied().unwrap_or(false), "ranged");
        is(self.motion.reveal_fading(n.id), "reveal"); is(self.motion.has_loop(n.id), "loop"); is(self.paint.static_scales.contains_key(&n.id), "static scale");
        is(self.scroll.hold_of(&n.path).is_some(), "hold"); is(self.subtree_exiting(i), "exiting");
        why.join(" ")
    }
    /// The first node of the subtree that is not as it was, and why.
    fn why_not_clean(&self, i: usize) -> String {
        let k = &self.paint.keep;
        let end = k.end.get(i).map_or(i + 1, |&e| e as usize);
        for j in i..end {
            let o = k.old[j];
            let parent = self.tree.nodes[j].parent;
            let up = parent.map_or(0, |p| (j - p) as u32);
            let why = if !k.keep_at.get(j).copied().unwrap_or(false) { format!("unfit (fits {}) {}", k.fits[j], self.why_unfit(j)) }
                else if o == NONE { "new".into() }
                else if k.moved_at[j] { "moved".into() }
                else if k.prev[o as usize].epoch != self.tree.nodes[j].epoch { "rebuilt".into() }
                else if k.prev[o as usize].own != k.own_at[j] { format!("own row values {:?}", (self.paint.row_dy[j], self.paint.row_h[j], self.paint.row_mask[j])) }
                else if k.prev[o as usize].up != up { "parent further".into() }
                else if parent.is_some_and(|p| k.old[p] == NONE || k.old[p] + up != o) { "order".into() }
                else { continue };
            return format!("{} {why}", self.tree.nodes[j].path);
        }
        "nothing".into()
    }
}
'''
open(p, 'w').write(t)

p = 'crates/elaris-ui/src/lib.rs'
t = open(p).read()
open(p, 'w').write(t + '\n#[doc(hidden)]\npub static WHY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);\n')
