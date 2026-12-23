//! Scratch: what the copy count says once an element is raised.
use crate::{Color, Cx, El, Env, Runtime, ScrollSpec, col, el};

fn view(raised: &bool, _: &mut Cx<bool>) -> El {
    let mut rows = col().w_full();
    for i in 0..40 { rows = rows.child(el().key(format!("r{i}")).w_full().h(30.0).fill(Color::WHITE)); }
    let list = col().key("scroll").size(200.0, 200.0).scroll(ScrollSpec { stick_bottom: false }).child(rows);
    let mark = el().key("mark").absolute(10.0, 10.0).size(20.0, 20.0).fill(Color::BLACK);
    col().size(200.0, 200.0).child(list).child(if *raised { mark.raise() } else { mark })
}

#[test]
fn probe_count_after_a_raise() {
    let mut rt = Runtime::new(false, view, (200.0, 200.0), Env::new(true, 2.0));
    rt.set_paint_copies(true);
    let mut to = 0.0;
    let mut step = |rt: &mut Runtime<bool>, what: &str| {
        to += 5.0;
        let y = to;
        rt.update_if(|_, tx| { tx.scroll_to_instant("scroll", 0.0, y); false });
        super::PROBE_SHIFTED.with(|c| c.set(0));
        rt.frame(1.0 / 60.0);
        println!("PROBE count {what}: painted_copies {} of {}, really kept {}, recording {}", rt.painted_copies(), rt.tree.nodes.len(), rt.paint.keep.kept, rt.paint.keep.recording);
    };
    for _ in 0..4 { step(&mut rt, "flat"); }
    rt.update(|raised, _| *raised = true);
    for _ in 0..4 { step(&mut rt, "raised"); }
}
