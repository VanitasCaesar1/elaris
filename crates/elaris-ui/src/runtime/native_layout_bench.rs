use crate::{Cx, El, Env, NativeButton, Runtime, col, el, row};

fn view(count: &usize, cx: &mut Cx<usize>) -> El {
    col().w_full().children((0..*count).map(|i| {
        row().h(32.0).w_full().children([
            el().w(140.0).h(20.0),
            cx.native_view(format!("native-{i}"), NativeButton::new("Run").width(70.0).height(24.0)),
            el().grow(1.0),
        ])
    }))
}

#[test]
#[ignore = "native host CPU benchmark"]
fn native_layout_cost() {
    use std::hint::black_box;
    for count in [10, 100, 500] {
        let mut rt = Runtime::new(count, view, (320.0, count as f32 * 32.0), Env::default());
        rt.frame(0.0);
        let rt = rt.core_mut();
        let mut layout = super::NativeLayout::default();
        let mut ready = super::HashSet::default();
        let mut sample = || {
            ready.clear();
            layout.update(rt);
            for slot in &layout.slots {
                black_box(slot.enabled);
                if slot.presentation.is_some() {
                    rt.extend_native_subtree(slot.index, &mut ready);
                }
            }
            assert!(ready.len() >= count);
            rt.sync_native_subtrees(&mut ready);
            for slot in &layout.slots {
                black_box(slot.node);
                black_box(slot.presentation);
            }
        };
        sample();
        let mut times = Vec::new();
        for _ in 0..101 {
            let start = crate::time::now();
            sample();
            times.push(start.elapsed());
        }
        times.sort_unstable();
        eprintln!("{count} controls: median {:?}, p95 {:?}", times[50], times[95]);
    }
}
