use std::cell::{Cell, RefCell};

use crate::{Cx, El, Env, GrowthSpec, Runtime, ScrollSpec, col, el, memo, text};

thread_local! {
    static VIEWS: Cell<usize> = const { Cell::new(0) };
    static VIEW_NS: Cell<u128> = const { Cell::new(0) };
    static BUILT: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    /// Calls of `grid_rows`' builder for its first row: one per measurement pass.
    static PASSES: Cell<usize> = const { Cell::new(0) };
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// `virtualize` with every row a `memo` the view makes.
    Memo,
    /// `virtual_rows`, each built row a `memo`.
    Index,
}

struct Chat {
    ids: Vec<u64>,
    keys: Vec<String>,
    tick: u64,
    markdown: bool,
    mode: Mode,
    /// Room above the first row, as a timeline's top padding.
    pad: f32,
}

impl Chat {
    fn new(n: u64, markdown: bool, mode: Mode) -> Self {
        let mut chat = Chat { ids: Vec::new(), keys: Vec::new(), tick: 0, markdown, mode, pad: 0.0 };
        chat.splice(0, (0..n).map(|i| 100_000 + i));
        chat
    }

    fn splice(&mut self, at: usize, ids: impl Iterator<Item = u64>) {
        let ids: Vec<u64> = ids.collect();
        self.keys.splice(at..at, ids.iter().map(|id| format!("m{id}")));
        self.ids.splice(at..at, ids);
    }
}

fn body(id: u64, markdown: bool) -> El {
    if !markdown {
        return col().w_full().h(72.0).padding(8.0).gap(4.0).children([
            text(format!("Message {id}")).key("title"),
            text(format!("Body of message {id}, a line of text that is long enough to wrap twice")).wrap().w_full().key("body"),
            text(format!("{id} min ago")).key("time"),
        ]);
    }
    let para = |n: u64| format!("Paragraph {n} of message {id}: {}", "some prose with `code`, **bold** words and links to wrap ".repeat((id % 4 + 1) as usize));
    col().w_full().padding(8.0).gap(6.0).children([
        text(format!("## Heading for message {id}")).key("h"),
        text(para(1)).wrap().w_full().key("p1"),
        text(para(2)).wrap().w_full().key("p2"),
        text(format!("fn message_{id}() -> u64 {{ {id} }}")).key("code"),
    ])
}

fn view(s: &Chat, _: &mut Cx<Chat>) -> El {
    let start = crate::time::now();
    let stack = col().key("rows").w_full().pt(s.pad).growth(GrowthSpec::default());
    let stack = match s.mode {
        Mode::Memo => stack.virtualize(72.0).children(s.ids.iter().map(|&id| memo(format!("m{id}"), 0, || body(id, s.markdown)))),
        Mode::Index => stack.virtual_rows(s.ids.len(), 72.0, |s: &Chat, i| s.keys[i].as_str().into(), |s: &Chat, i| {
            BUILT.with_borrow_mut(|b| b.push(i));
            memo(s.keys[i].as_str(), 0, || body(s.ids[i], s.markdown))
        }),
    };
    let root = col().w_full().h_full().children([
        text(format!("tick {}", s.tick)).key("counter"),
        col().key("scroll").w_full().grow(1.0).scroll(ScrollSpec { stick_bottom: true }).child(stack),
    ]);
    VIEWS.set(VIEWS.get() + 1);
    VIEW_NS.set(VIEW_NS.get() + start.elapsed().as_nanos());
    root
}

fn commit<S: 'static>(rt: &mut Runtime<S>) {
    rt.invalidate();
    rt.frame(1.0 / 120.0);
}

fn chat(n: u64, markdown: bool, mode: Mode) -> Runtime<Chat> {
    let mut rt = Runtime::new(Chat::new(n, markdown, mode), view, (600.0, 800.0), Env::new(true, 2.0));
    rt.frame(0.0);
    rt
}

fn built() -> Vec<usize> {
    let mut b = BUILT.with_borrow_mut(std::mem::take);
    b.sort_unstable();
    b.dedup();
    b
}

/// Visible rows' keys and rects.
fn visible<S: 'static>(rt: &Runtime<S>) -> Vec<(String, [f32; 4])> {
    rt.elements().into_iter()
        .filter(|e| e.visible[3] > 0.0)
        .filter_map(|e| Some((e.path.strip_prefix("#0/scroll/rows/").filter(|k| !k.contains('/'))?.to_owned(), e.rect)))
        .collect()
}

/// Rows `r{i}` of height `s[i]`, estimated at 50 points, in a 500-point viewport that starts
/// at the top.
#[allow(clippy::ptr_arg, reason = "the view's state type is the signature's, by reference")]
fn fixed_view(s: &Vec<u32>, _: &mut Cx<Vec<u32>>) -> El {
    col().w_full().h_full().child(
        col().key("scroll").w_full().grow(1.0).scroll(ScrollSpec { stick_bottom: false }).child(
            col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(s.len(), 50.0,
                |_: &Vec<u32>, i| format!("r{i}").into(),
                |s: &Vec<u32>, i| memo(format!("r{i}"), s[i], || {
                    BUILT.with_borrow_mut(|b| b.push(i));
                    el().w_full().h(s[i] as f32)
                }))),
    )
}

fn fixed(n: usize) -> Runtime<Vec<u32>> {
    let mut rt = Runtime::new(vec![50; n], fixed_view, (300.0, 500.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt
}

/// Draws frames while the runtime asks for them, as an idle host does.
fn until_idle<S: 'static>(rt: &mut Runtime<S>) -> usize {
    let mut frames = 0;
    while rt.frame(1.0 / 120.0) {
        frames += 1;
        assert!(frames < 60, "never rests");
    }
    frames
}

#[test]
fn only_the_window_builds_and_scrolling_builds_what_comes_in() {
    let mut rt = chat(5000, false, Mode::Index);
    let first = built();
    assert!(!first.is_empty() && first.len() < 60, "built {} rows", first.len());
    assert!(first.iter().all(|&i| i >= 4900), "pinned to the bottom, the tail builds: {first:?}");
    assert!(rt.tree.nodes.len() < 400, "{} nodes", rt.tree.nodes.len());
    let (count, commits) = (first.len(), rt.stats.commits);
    for _ in 0..5 {
        rt.state.tick += 1;
        commit(&mut rt);
    }
    let ticks = built();
    assert!(rt.stats.commits >= commits + 5);
    assert!(ticks.len() <= count, "a tick builds the window only: {}", ticks.len());

    for _ in 0..80 {
        rt.wheel(300.0, 400.0, 400.0);
        rt.frame(1.0 / 120.0);
    }
    assert!(built().iter().any(|&i| i < 4900), "scrolling builds rows it brings in");
    rt.state.tick += 1;
    commit(&mut rt);
    let top = rt.state.keys.iter().position(|k| visible(&rt)[0].0 == *k).unwrap();
    assert!(top < 4600, "{top}");
    // The window is the viewport and two viewports either side; rows here are 72 points.
    let now = built();
    assert!(now.iter().all(|&i| i + 25 >= top && i <= top + 36), "only rows near the viewport build: {now:?} vs top {top}");
}

#[test]
fn index_rows_lay_out_as_virtualize_does_while_paging_and_prepending() {
    let mut a = chat(600, true, Mode::Memo);
    let mut b = chat(600, true, Mode::Index);
    let same = |a: &Runtime<Chat>, b: &Runtime<Chat>, step: &str| {
        let (va, vb) = (visible(a), visible(b));
        assert!(!va.is_empty(), "{step}");
        assert_eq!(va.len(), vb.len(), "{step}");
        for ((ka, ra), (kb, rb)) in va.iter().zip(&vb) {
            assert_eq!(ka, kb, "{step}");
            assert!(ra.iter().zip(rb).all(|(x, y)| (x - y).abs() < 0.05), "{step}: {ka} {ra:?} vs {rb:?}");
        }
    };
    for step in 0..120 {
        same(&a, &b, &format!("step {step}"));
        let dy = if step < 80 { 211.5 } else { -97.0 };
        for rt in [&mut a, &mut b] {
            rt.wheel(300.0, 400.0, dy);
            rt.frame(1.0 / 120.0);
        }
    }
    let before = visible(&b);
    for rt in [&mut a, &mut b] {
        let first = rt.state.ids[0];
        rt.state.splice(0, first - 60..first);
        commit(rt);
    }
    same(&a, &b, "prepended");
    let after = visible(&b);
    assert_eq!(before[0].0, after[0].0, "prepending keeps the reader's row");
    assert!((before[0].1[1] - after[0].1[1]).abs() < 0.05, "in place: {:?} vs {:?}", before[0], after[0]);
    for _ in 0..40 {
        for rt in [&mut a, &mut b] {
            rt.wheel(300.0, 400.0, 3000.0);
            rt.frame(1.0 / 120.0);
        }
    }
    same(&a, &b, "scrolled into the prepended page");
    assert_eq!(visible(&b)[0].0, "m99940", "reached the top");
}

#[test]
fn a_page_prepended_above_the_reader_at_the_top_keeps_them_in_place() {
    let mut rt = chat(300, true, Mode::Index);
    for _ in 0..20 {
        rt.wheel(300.0, 400.0, 100_000.0);
        rt.frame(1.0 / 120.0);
    }
    let before = visible(&rt);
    assert_eq!(before[0].0, "m100000", "at the top");
    built();
    let first = rt.state.ids[0];
    rt.state.splice(0, first - 60..first);
    commit(&mut rt);
    let after = visible(&rt);
    assert_eq!(before.len(), after.len());
    for ((kb, rb), (ka, ra)) in before.iter().zip(&after) {
        assert_eq!(kb, ka);
        assert!(rb.iter().zip(ra).all(|(x, y)| (x - y).abs() < 0.05), "{kb} moved: {rb:?} vs {ra:?}");
    }
    let page = built();
    assert!(page.iter().all(|&i| i < 60 + 40), "{page:?}");
    // The page above mounts a little per frame, not two viewports of new rows at once.
    assert!(page.iter().filter(|&&i| i < 60).count() <= 10, "{page:?}");
    for _ in 0..10 {
        rt.frame(1.0 / 120.0);
    }
    assert_eq!(visible(&rt), after, "and nothing drifts after");
}

#[test]
fn a_page_prepended_while_the_top_padding_shows_keeps_the_reader_in_place() {
    // At the very top the padding above the first row shows, so the reader's row starts
    // below the offset. Once the page lands, that gap is the end of the row above it, still
    // at its estimate: measuring it must not push the reader's row down.
    let mut rt = chat(300, true, Mode::Index);
    rt.state.pad = 8.0;
    commit(&mut rt);
    for _ in 0..20 {
        rt.wheel(300.0, 400.0, 100_000.0);
        rt.frame(1.0 / 120.0);
    }
    let before = visible(&rt);
    assert_eq!(before[0].0, "m100000", "at the top");
    let first = rt.state.ids[0];
    rt.state.splice(0, first - 60..first);
    commit(&mut rt);
    for _ in 0..10 {
        let after = visible(&rt);
        for (key, was) in &before {
            let now = after.iter().find(|(k, _)| k == key).map(|(_, r)| r);
            assert!(now.is_some_and(|now| (now[1] - was[1]).abs() < 0.05), "{key} moved: {was:?} vs {now:?}");
        }
        rt.frame(1.0 / 120.0);
    }
}

#[test]
fn scroll_into_view_reaches_a_row_never_built() {
    let mut rt = chat(5000, true, Mode::Index);
    built();
    rt.update(|s, tx| tx.scroll_into_view(s.keys[10].clone()));
    for _ in 0..3 {
        rt.frame(1.0 / 120.0);
    }
    let shown = visible(&rt);
    assert!(shown.iter().any(|(k, _)| *k == rt.state.keys[10]), "{:?}", shown.iter().map(|(k, _)| k).collect::<Vec<_>>());
    // The update's own commit, before the reveal, builds the tail it was at.
    let now = built();
    assert!(now.iter().all(|&i| !(60..4900).contains(&i)), "only rows near it build: {now:?}");
}

#[test]
fn a_count_shrunk_below_the_offset_shows_the_rows_left_in_the_same_frame() {
    let mut rt = fixed(1000);
    rt.wheel(150.0, 250.0, -40_000.0);
    until_idle(&mut rt);
    assert_eq!(visible(&rt)[0].0, "r800");
    rt.state.truncate(10);
    commit(&mut rt);
    let shown: Vec<_> = visible(&rt).into_iter().map(|(k, _)| k).collect();
    assert_eq!(shown, (0..10).map(|i| format!("r{i}")).collect::<Vec<_>>());
}

#[test]
fn scroll_into_view_lands_a_row_taller_than_its_estimate_in_one_frame() {
    let mut rt = chat(5000, true, Mode::Index);
    for _ in 0..20 {
        rt.wheel(300.0, 400.0, 100_000.0);
        rt.frame(1.0 / 120.0);
    }
    assert_eq!(visible(&rt)[0].0, "m100000", "at the top");
    let key = rt.state.keys[500].clone();
    rt.update(|_, tx| tx.scroll_into_view(key.clone()));
    rt.frame(1.0 / 120.0);
    let viewport = rt.elements().into_iter().find(|e| e.path == "#0/scroll").unwrap().rect;
    let (_, row) = visible(&rt).into_iter().find(|(k, _)| *k == key).expect("revealed");
    assert!(row[3] > 90.0, "taller than the 72-point estimate: {row:?}");
    assert!(row[1] >= viewport[1] - 0.5 && row[1] + row[3] <= viewport[1] + viewport[3] + 0.5, "{row:?} in {viewport:?}");
}

/// Rows shown last commit that the first measurement pass leaves out and a retry brings
/// back keep their memos and stay mounted, and a retry mounts its full overscan.
#[test]
fn a_retry_pass_keeps_what_the_last_commit_showed() {
    let mut rt = fixed(1000);
    rt.wheel(150.0, 250.0, -10_000.0);
    until_idle(&mut rt);
    assert_eq!(rt.commit.virtuals()["#0/scroll/rows"].range, 180..230);
    // Too small a step to move the window.
    rt.wheel(150.0, 250.0, -100.0);
    rt.frame(1.0 / 120.0);
    assert_eq!(rt.commit.virtuals()["#0/scroll/rows"].range, 180..230);
    built();
    // The first pass, at 10,100, leaves out rows 180 and 181. The rows it mounts collapse,
    // which moves the reader's row up and leaves the viewport short, so a retry mounts from
    // row 162 down, 180 and 181 among them.
    for h in &mut rt.state[182..232] { *h = 1; }
    commit(&mut rt);
    let v = &rt.commit.virtuals()["#0/scroll/rows"];
    assert_eq!(v.range.start, 162, "a retry isn't held to the per-frame budget");
    let now = built();
    assert!(!now.contains(&180) && !now.contains(&181), "their memos stay: {now:?}");
    assert!(now.len() < 120, "built {} rows", now.len());
    assert!(!rt.commit.virtual_culled().iter().any(|p| p.ends_with("/r180") || p.ends_with("/r181")), "{:?}", rt.commit.virtual_culled());
}

#[test]
fn an_idle_window_mounts_all_its_overscan() {
    let mut rt = fixed(1000);
    assert_eq!(rt.commit.virtuals()["#0/scroll/rows"].range, 0..15, "the first commit mounts the viewport and half a viewport");
    until_idle(&mut rt);
    assert_eq!(rt.commit.virtuals()["#0/scroll/rows"].range, 0..30, "then the full overscan");
    rt.wheel(150.0, 250.0, -10_000.0);
    let frames = until_idle(&mut rt);
    assert_eq!(rt.commit.virtuals()["#0/scroll/rows"].range, 180..230, "after {frames} frames");
    assert!(!rt.frame(1.0 / 120.0), "then it rests");
}

/// A launcher's emoji grid: `s.1` rows of 74.4 points under a 100-point header and above a
/// 50-point footer in a 500-point window, so the viewport is 350 points, under five rows.
/// `s.0` shows the grid; until then the body is a label.
fn grid_view(s: &(bool, usize), _: &mut Cx<(bool, usize)>) -> El {
    let body = if s.0 {
        col().key("scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(grid_rows::<(bool, usize)>(s.1, 74.4))
    } else {
        text("root").key("root")
    };
    col().w_full().h_full().children([el().key("header").w_full().h(100.0), body, el().key("footer").w_full().h(50.0)])
}

/// `n` index-built rows `g{i}` that lay out at 74.4 points, estimated at `estimate`.
fn grid_rows<S: 'static>(n: usize, estimate: f32) -> El {
    col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(n, estimate,
        |_: &S, i| format!("g{i}").into(),
        |_: &S, i| {
            if i == 0 { PASSES.set(PASSES.get() + 1) }
            memo(format!("g{i}"), 0, || {
                BUILT.with_borrow_mut(|b| b.push(i));
                el().w_full().h(74.4)
            })
        })
}

/// The viewport's rows: none missing between its top and bottom.
fn assert_covered<S: 'static>(rt: &Runtime<S>, step: &str) {
    let viewport = rt.elements().into_iter().find(|e| e.path == "#0/scroll").expect("scroll").rect;
    let mut rows: Vec<_> = visible(rt).into_iter().map(|(_, r)| (r[1], r[1] + r[3])).collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut y = viewport[1];
    for (top, bottom) in rows {
        assert!(top <= y + 0.5, "{step}: blank from {y} to {top} in {viewport:?}");
        y = y.max(bottom);
    }
    assert!(y >= viewport[1] + viewport[3] - 0.5, "{step}: blank below {y} in {viewport:?}");
}

#[test]
fn a_first_showing_builds_its_viewport_not_the_window_times_overscan() {
    let mut rt = Runtime::new((false, 20), grid_view, (300.0, 500.0), Env::new(true, 1.0));
    rt.frame(0.0);
    built();
    rt.update(|s, _| s.0 = true);
    rt.frame(1.0 / 120.0);
    assert_covered(&rt, "first showing");
    let first = built();
    // The viewport's rows and half a viewport of overscan, from its 350 points, not the
    // window's 500 times the full overscan.
    assert_eq!(first, (0..8).collect::<Vec<_>>());
    // The rows' entrance outlasts the fill; the overscan fills within a few frames of it.
    for frame in 1..=6 {
        rt.frame(1.0 / 120.0);
        assert_covered(&rt, &format!("frame {frame}"));
    }
    assert_eq!(rt.commit.virtuals()["#0/scroll/rows"].range, 0..14, "then rows until its edge is 1.75 viewports away");
    assert_eq!(built(), (8..14).collect::<Vec<_>>(), "building only rows new to it");
}

/// A header that takes less than its height (a negative margin) makes the first showing's
/// estimate short, 90 points of a 430-point viewport; one retry, measuring the viewport,
/// fills it before anything is presented.
#[test]
fn a_first_showing_estimated_short_still_fills_its_viewport() {
    fn view(s: &(bool, usize), cx: &mut Cx<(bool, usize)>) -> El {
        let mut root = grid_view(s, cx);
        root.children[0] = el().key("header").w_full().h(360.0).mb(-340.0);
        root
    }
    let mut rt = Runtime::new((false, 20), view, (300.0, 500.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.update(|s, _| s.0 = true);
    PASSES.set(0);
    rt.frame(1.0 / 120.0);
    assert_covered(&rt, "first showing");
    assert_eq!(rt.elements().into_iter().find(|e| e.path == "#0/scroll").unwrap().rect[3], 430.0);
    assert_eq!(PASSES.get(), 2, "the estimate's pass and one retry");
    assert!(rt.commit.virtuals()["#0/scroll/rows"].range.end < 20, "not every row");
}

/// A window that fits its content has no height to bound its root: a results list opening
/// under a 56-point search bar estimates its viewport from its own `max_h`.
#[test]
fn a_first_showing_in_a_window_that_fits_its_content_estimates_from_max_h() {
    fn view(s: &bool, _: &mut Cx<bool>) -> El {
        let results = s.then(|| col().key("scroll").w_full().max_h(350.0).scroll(ScrollSpec { stick_bottom: false })
            .child(grid_rows::<bool>(20, 74.4)));
        col().w_full().child(el().key("search").w_full().h(56.0)).children(results)
    }
    let mut rt = Runtime::new(false, view, (300.0, 500.0), Env::new(true, 1.0));
    rt.host.set_fit_height(true);
    let height = rt.content_height();
    rt.set_viewport((300.0, height), 1.0);
    rt.frame(0.0);
    assert_eq!(rt.viewport.1, 56.0);
    rt.update(|s, _| *s = true);
    PASSES.set(0);
    rt.frame(1.0 / 120.0);
    assert_eq!(PASSES.get(), 1, "measured once");
    assert_eq!(rt.commit.virtuals()["#0/scroll/rows"].range, 0..8, "350 points' rows and the overscan budget");
}

/// An out-of-flow popover isn't bounded by the 32-point header it hangs from, only by its
/// own `max_h`.
#[test]
fn a_first_showing_in_an_absolute_popover_estimates_from_its_own_max_h() {
    fn view(s: &bool, _: &mut Cx<bool>) -> El {
        let popover = s.then(|| col().key("scroll").absolute(0.0, 32.0).w_full().max_h(300.0)
            .scroll(ScrollSpec { stick_bottom: false }).child(grid_rows::<bool>(20, 74.4)));
        col().w_full().h_full().child(el().key("header").w_full().h(32.0).children(popover))
    }
    let mut rt = Runtime::new(false, view, (300.0, 500.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.update(|s, _| *s = true);
    PASSES.set(0);
    rt.frame(1.0 / 120.0);
    assert_eq!(PASSES.get(), 1, "measured once");
    assert_eq!(rt.commit.virtuals()["#0/header/scroll/rows"].range, 0..8, "300 points' rows and the overscan budget");
}

/// Rows estimated short of their height: revealing the last on the first showing measures
/// the rows it mounts on the way, and lands it in view against the end they make.
#[test]
fn a_first_showing_reveals_its_last_row_taller_than_estimated() {
    fn view(s: &(bool, usize), cx: &mut Cx<(bool, usize)>) -> El {
        let mut root = grid_view(s, cx);
        if s.0 { root.children[1].children[0] = grid_rows::<(bool, usize)>(s.1, 50.0) }
        root
    }
    let mut rt = Runtime::new((false, 20), view, (300.0, 500.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.update(|s, tx| { s.0 = true; tx.scroll_into_view("g19") });
    rt.frame(1.0 / 120.0);
    let viewport = rt.elements().into_iter().find(|e| e.path == "#0/scroll").unwrap().rect;
    let (_, row) = visible(&rt).into_iter().find(|(k, _)| k == "g19").expect("g19 mounted");
    assert!(row[1] >= viewport[1] - 0.5 && row[1] + row[3] <= viewport[1] + viewport[3] + 0.5, "{row:?} in {viewport:?}");
    assert_covered(&rt, "revealed");
}

#[test]
fn a_first_showing_reveals_a_row_below_its_first_window() {
    let mut rt = Runtime::new((false, 20), grid_view, (300.0, 500.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.update(|s, tx| { s.0 = true; tx.scroll_into_view("g16") });
    rt.frame(1.0 / 120.0);
    assert_covered(&rt, "revealed");
    let viewport = rt.elements().into_iter().find(|e| e.path == "#0/scroll").unwrap().rect;
    let (_, row) = visible(&rt).into_iter().find(|(k, _)| k == "g16").expect("revealed in the first frame");
    assert!(row[1] >= viewport[1] - 0.5 && row[1] + row[3] <= viewport[1] + viewport[3] + 0.5, "{row:?} in {viewport:?}");
}

#[test]
fn tooling_records_duplicate_keys_inside_a_row() {
    fn view(s: &usize, _: &mut Cx<usize>) -> El {
        col().key("scroll").size(200.0, 200.0).scroll(ScrollSpec { stick_bottom: false }).child(
            col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(*s, 40.0,
                |_: &usize, i| format!("r{i}").into(),
                |_: &usize, i| col().child(el().key("a").h(20.0)).child(el().key(if i == 1 { "a" } else { "b" }).h(20.0))))
    }
    let mut rt = Runtime::new(4, view, (200.0, 200.0), Env::new(true, 1.0));
    rt.commit.enable_key_warnings();
    rt.frame(0.0);
    let warnings = rt.commit.key_warnings().unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("duplicate sibling key \"a\" under \"scroll/rows/r1\""), "{warnings:?}");
    let mut rt = Runtime::new(4, view, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("a#dup1")), "the row lays out with the duplicate renamed");
}

#[test]
fn duplicate_row_keys_are_renamed_instead_of_panicking() {
    fn view(indexed: &bool, _: &mut Cx<bool>) -> El {
        let rows = col().key("rows").w_full().growth(GrowthSpec::default());
        let rows = if *indexed {
            rows.virtual_rows(3, 40.0, |_: &bool, _| "dup".into(), |_: &bool, _| el().h(20.0))
        } else {
            rows.children((0..3).map(|_| el().key("dup").h(20.0))).virtualize(40.0)
        };
        col().key("scroll").size(200.0, 200.0).scroll(ScrollSpec { stick_bottom: false }).child(rows)
    }
    for indexed in [true, false] {
        let mut rt = Runtime::new(indexed, view, (200.0, 200.0), Env::new(true, 1.0));
        rt.commit.enable_key_warnings();
        rt.frame(0.0);
        rt.frame(1.0);
        let keys: Vec<_> = rt.elements().into_iter().filter_map(|e| e.key).filter(|k| k.starts_with("dup")).collect();
        assert_eq!(keys, ["dup", "dup#dup1", "dup#dup2"], "indexed {indexed}");
        let warnings = rt.commit.key_warnings().unwrap();
        assert!(warnings.iter().any(|w| w.contains("duplicate virtual row key \"dup\" under \"scroll/rows\"")), "{warnings:?}");
    }
}

/// A row holding an `aspect_fit` element measures at its fitted height, so rows below it sit
/// where the second layout pass put it.
#[test]
fn rows_measure_an_aspect_fit_element_at_its_fitted_size() {
    fn view(s: &usize, _: &mut Cx<usize>) -> El {
        col().w_full().h_full().child(
            col().key("scroll").w_full().grow(1.0).scroll(ScrollSpec { stick_bottom: false }).child(
                col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(*s, 50.0,
                    |_: &usize, i| format!("r{i}").into(),
                    |_: &usize, _| col().w_full().child(el().key("pic").max_h(80.0).aspect_fit(2.0)))))
    }
    let mut rt = Runtime::new(20, view, (300.0, 500.0), Env::new(true, 1.0));
    rt.frame(0.0);
    until_idle(&mut rt);
    let rects: Vec<_> = rt.elements().into_iter().filter(|e| e.visible[3] > 0.0).map(|e| (e.path, e.rect)).collect();
    for i in 0..6 {
        let pic = rects.iter().find(|(p, _)| *p == format!("#0/scroll/rows/r{i}/pic")).expect("built").1;
        assert_eq!(pic, [0.0, i as f32 * 80.0, 160.0, 80.0], "r{i}");
    }
    assert_eq!(rt.commit.virtuals()["#0/scroll/rows"].height("r3"), 80.0);
}

#[test]
fn heights_persist_for_rows_scrolled_away() {
    let mut rt = chat(800, true, Mode::Index);
    let key = rt.state.keys[795].clone();
    let measured = visible(&rt).into_iter().find(|(k, _)| *k == key).expect("near the tail").1[3];
    assert!((measured - 72.0).abs() > 1.0, "a markdown row isn't the estimate: {measured}");
    for _ in 0..10 {
        rt.wheel(300.0, 400.0, 2000.0);
        rt.frame(1.0 / 120.0);
    }
    assert!(rt.find(&key).is_none(), "scrolled away, unbuilt");
    let v = &rt.commit.virtuals()["#0/scroll/rows"];
    assert_eq!(v.height(&key), measured, "its height stays measured");
    assert_eq!(v.height(&rt.state.keys[400]), 72.0, "a row never seen is estimated");
}

#[test]
fn a_focused_field_in_a_row_scrolled_out_keeps_typing() {
    use crate::{Key, KeyEvent, TextEdit, TextStyle, text_input};
    #[allow(clippy::ptr_arg, reason = "the view's state type is the signature's, by reference")]
    fn view(s: &Vec<TextEdit>, _: &mut Cx<Vec<TextEdit>>) -> El {
        col().key("viewport").size(200.0, 200.0).scroll(ScrollSpec { stick_bottom: false }).clip_soft(0.0)
            .child(col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(s.len(), 40.0,
                // A `/` in a key doesn't lose the row.
                |_: &Vec<TextEdit>, i| format!("row/{i}").into(),
                |s: &Vec<TextEdit>, i| col().size(200.0, 40.0).child(text_input(&s[i], TextStyle::new(14.0, 400.0)).key("field")
                    .size(200.0, 40.0).on_edit(move |s: &mut Vec<TextEdit>| &mut s[i]))))
    }
    let mut state: Vec<_> = (0..1000).map(|_| TextEdit::new("")).collect();
    state[0].focused = true;
    let mut rt = Runtime::new(state, view, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.wheel(100.0, 100.0, -20_000.0);
    rt.frame(0.0);
    assert!(rt.find("row/0/field").is_none(), "the focused row scrolled out");
    rt.key(KeyEvent { key: Key::Text("offscreen".into()), mods: Default::default() });
    rt.frame(0.0);
    assert_eq!(rt.state[0].text, "offscreen");
    assert!(rt.state[0].focused);
    rt.wheel(100.0, 100.0, 20_000.0);
    rt.frame(0.0);
    assert!(rt.find("row/0/field").is_some(), "back in view");
}

#[test]
fn a_focused_row_scrolled_out_keeps_focus_and_its_keys() {
    use crate::{Key, KeyEvent};
    struct S { rows: Vec<usize>, pressed: Vec<usize>, group: bool, plain: Option<usize> }
    fn view(s: &S, _: &mut Cx<S>) -> El {
        let rows = col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(s.rows.len(), 40.0,
            |s: &S, i| format!("row/{}", s.rows[i]).into(),
            |s: &S, i| {
                let row = s.rows[i];
                let control = el().size(200.0, 40.0);
                if s.plain == Some(row) { control } else { control.focusable(true).on_press(move |s: &mut S| s.pressed.push(row)) }
            });
        col().key("viewport").size(200.0, 200.0).scroll(ScrollSpec { stick_bottom: false })
            .child(if s.group { rows.role("listbox").focus_group() } else { rows })
    }
    let key = |rt: &mut Runtime<S>, key: Key| {
        rt.key(KeyEvent { key, mods: Default::default() });
        until_idle(rt);
    };
    let focus = |rt: &Runtime<S>| rt.core().kbd.focus.path().map(|p| p.rsplit("%2F").next().unwrap().to_owned());
    let space = || Key::Text(" ".into());
    for group in [false, true] {
        // A list whose second row has focus, scrolled some rows at a time until it is unbuilt.
        let scrolled = || {
            let mut rt = Runtime::new(S { rows: (0..1000).collect(), pressed: Vec::new(), group, plain: None }, view, (200.0, 200.0), Env::new(true, 1.0));
            rt.frame(0.0);
            key(&mut rt, Key::Tab);
            key(&mut rt, if group { Key::Down } else { Key::Tab });
            assert_eq!(focus(&rt).as_deref(), Some("1"));
            for _ in 0..60 {
                rt.wheel(100.0, 100.0, -40.0);
                rt.frame(1.0 / 60.0);
                assert_eq!(focus(&rt).as_deref(), Some("1"), "group={group}: scrolling moves no focus");
            }
            assert!(rt.find("row/1").is_none(), "the focused row scrolled out");
            rt
        };
        let mut rt = scrolled();
        key(&mut rt, space());
        assert_eq!(rt.state.pressed, [1], "group={group}: Space presses the focused row");
        assert!(rt.find("row/1").is_some(), "back in view");

        let mut rt = scrolled();
        key(&mut rt, if group { Key::Down } else { Key::Tab });
        assert_eq!(focus(&rt).as_deref(), Some("2"), "group={group}: focus goes on from its row");

        // Keys that press or move nothing leave the list where it was.
        let mut rt = scrolled();
        rt.key(KeyEvent { key: space(), mods: crate::Mods { shift: true, ..Default::default() } });
        until_idle(&mut rt);
        assert!(rt.find("row/1").is_none(), "group={group}: Shift+Space jumps nowhere");
        key(&mut rt, Key::Home);
        assert_eq!(focus(&rt).as_deref(), Some(if group { "0" } else { "1" }), "group={group}: Home moves within a group only");

        // Scrolled back by hand, the row still has focus.
        let mut rt = scrolled();
        rt.wheel(100.0, 100.0, 20_000.0);
        until_idle(&mut rt);
        assert!(rt.find("row/1").is_some());
        assert_eq!(focus(&rt).as_deref(), Some("1"));

        // A row deleted while it is away takes no key with it.
        let mut rt = scrolled();
        rt.update(|s, _| { s.rows.remove(1); });
        until_idle(&mut rt);
        key(&mut rt, space());
        assert!(rt.state.pressed.is_empty(), "group={group}: a deleted row isn't pressed, nor a neighbour");

        // Nor does a row that stopped being a control hand its key to a neighbour.
        let mut rt = scrolled();
        rt.update(|s, _| s.plain = Some(1));
        until_idle(&mut rt);
        key(&mut rt, space());
        assert!(rt.state.pressed.is_empty(), "group={group}: nothing else is pressed");
        let now = rt.core().kbd.focus.path().expect("focus goes on to a control").to_owned();
        assert!(rt.core().node_index(&now).is_some_and(|i| rt.core().can_focus(i)), "group={group}: which is there: {now}");
    }
}

#[test]
fn a_focused_row_deleted_while_scrolled_out_hands_focus_to_the_next() {
    use crate::{Key, KeyEvent, Mods, Tx};
    #[derive(Default)]
    struct S { rows: Vec<usize>, group: bool, eager: bool, holds: Option<f32>, list: List, dialog: bool, heard: Vec<(usize, bool)>, pressed: Vec<usize> }
    #[derive(Default, PartialEq)]
    enum List { #[default] Shown, Disabled, Hidden, Gone }
    fn list_row(row: usize) -> El {
        el().size(200.0, 40.0).child(el().key("control").size(100.0, 40.0).focusable(true)
            .on_press(move |s: &mut S| s.pressed.push(row))
            .on_focus_change(move |s: &mut S, on, _: &mut Tx| s.heard.push((row, on))))
    }
    fn view(s: &S, _: &mut Cx<S>) -> El {
        let rows = col().key("rows").w_full().growth(GrowthSpec::default());
        let rows = if s.eager {
            rows.virtualize(40.0).children(s.rows.iter().map(|&row| list_row(row).key(format!("r{row}"))))
        } else {
            rows.virtual_rows(s.rows.len(), 40.0, |s: &S, i| format!("r{}", s.rows[i]).into(), |s: &S, i| list_row(s.rows[i]))
        };
        let rows = if s.group { rows.role("list").focus_group() } else { rows };
        let rows = if let Some(least) = s.holds { rows.focusable(true).min_h(least) } else { rows };
        let list = col().key("viewport").size(200.0, 200.0).scroll(ScrollSpec { stick_bottom: false })
            .child(rows.disabled(s.list == List::Disabled).opacity(if s.list == List::Hidden { 0.0 } else { 1.0 }));
        let button = |key: &'static str| el().key(key).size(200.0, 20.0).focusable(true).on_press(|_: &mut S| {});
        el().size(200.0, 240.0)
            .child(col().child(button("before")).children((s.list != List::Gone).then_some(list)).child(button("after")))
            .children(s.dialog.then(|| col().key("dialog").size(100.0, 40.0).role("dialog").modal(true, |s: &mut S| s.dialog = false).child(button("ok"))))
    }
    let rest = |rt: &mut Runtime<S>| assert!((0..300).any(|_| !rt.frame(1.0 / 120.0)), "never rests");
    let press = |rt: &mut Runtime<S>, key: Key, mods: Mods| {
        rt.key(KeyEvent { key, mods });
        rest(rt);
    };
    let space = |rt: &mut Runtime<S>| press(rt, Key::Text(" ".into()), Mods::default());
    let tab = |rt: &mut Runtime<S>, shift: bool| press(rt, Key::Tab, Mods { shift, ..Mods::default() });
    // The row whose control has focus, or another control's key.
    let focus = |rt: &Runtime<S>| rt.core().kbd.focus.path().map(|p| {
        let keys: Vec<_> = p.split('/').collect();
        keys[keys.len() - if p.ends_with("/control") { 2 } else { 1 }].to_owned()
    });
    // Row 500 has focus, and the list is back at its top.
    let away = |state: S| {
        let mut rt = Runtime::new(S { rows: (0..1000).collect(), ..state }, view, (200.0, 240.0), Env::new(true, 1.0));
        rest(&mut rt);
        rt.update(|_, tx| tx.scroll_into_view("r500"));
        rest(&mut rt);
        rt.update(|_, tx| tx.focus("r500", true));
        rest(&mut rt);
        assert_eq!(focus(&rt).as_deref(), Some("r500"));
        rt.wheel(100.0, 120.0, 100_000.0);
        rest(&mut rt);
        assert!(rt.find("r500").is_none() && rt.find("r0").is_some());
        rt.state.heard.clear();
        rt
    };
    let change = |rt: &mut Runtime<S>, f: fn(&mut S)| {
        let top = rt.find("r0");
        rt.update(move |s, _| f(s));
        rest(rt);
        if top.is_some() && rt.find("r0").is_some() { assert_eq!(rt.find("r0"), top, "the list stays put"); }
    };
    for (group, eager) in [(false, false), (true, false), (false, true), (true, true)] {
        let away = || away(S { group, eager, ..S::default() });
        let what = format!("group={group}, eager={eager}");
        let cases: [(&str, &[fn(&mut S)], usize); 6] = [
            ("the row", &[|s| s.rows.retain(|&r| r != 500)], 501),
            ("rows after it too", &[|s| s.rows.retain(|&r| !(500..=510).contains(&r))], 511),
            ("the next one later", &[|s| s.rows.retain(|&r| r != 500), |s| s.rows.retain(|&r| r != 501)], 502),
            ("it to the end", &[|s| s.rows.truncate(500)], 499),
            ("every row, for new ones", &[|s| s.rows.iter_mut().for_each(|r| *r += 10_000)], 10_500),
            ("every row, for fewer", &[|s| s.rows = (2000..2100).collect()], 2099),
        ];
        for (deleted, changes, heir) in cases {
            let mut rt = away();
            for &f in changes { change(&mut rt, f); }
            assert!(rt.core().focus_anchor().is_some(), "{what}, {deleted}: focus is still in the list");
            assert!(rt.find(&format!("r{heir}")).is_none(), "{what}, {deleted}: the row that takes it isn't built yet");
            space(&mut rt);
            assert_eq!((focus(&rt), rt.state.pressed.len()), (Some(format!("r{heir}")), 0), "{what}, {deleted}: the key shows where focus went");
            assert!(rt.find(&format!("r{heir}")).is_some());
            assert_eq!(rt.state.heard, [(500, false), (heir, true)], "{what}, {deleted}");
            space(&mut rt);
            assert_eq!(rt.state.pressed, [heir], "{what}, {deleted}");
        }

        // Tab goes on from the row that takes focus, and one scrolled to by hand has it.
        let mut rt = away();
        change(&mut rt, |s| s.rows.retain(|&r| r != 500));
        tab(&mut rt, false);
        assert_eq!(focus(&rt).as_deref(), Some(if group { "after" } else { "r502" }), "{what}");
        let mut rt = away();
        change(&mut rt, |s| s.rows.retain(|&r| r != 500));
        rt.update(|_, tx| tx.scroll_into_view("r501"));
        rest(&mut rt);
        assert_eq!(focus(&rt).as_deref(), Some("r501"), "{what}");

        // Put back (an undo), the row has focus as before.
        let mut rt = away();
        change(&mut rt, |s| s.rows.retain(|&r| r != 500));
        change(&mut rt, |s| s.rows.insert(500, 500));
        space(&mut rt);
        assert_eq!((focus(&rt).as_deref(), rt.state.pressed.as_slice()), (Some("r500"), &[500][..]), "{what}");
        assert!(rt.state.heard.is_empty(), "{what}: focus never left");

        // Deleted behind a dialog, focus returns to the list and its next row.
        let mut rt = away();
        change(&mut rt, |s| s.dialog = true);
        assert_eq!(focus(&rt).as_deref(), Some("ok"));
        change(&mut rt, |s| s.rows.retain(|&r| r != 500));
        change(&mut rt, |s| s.dialog = false);
        space(&mut rt);
        assert_eq!((focus(&rt).as_deref(), rt.state.pressed.len()), (Some("r501"), 0), "{what}");

        // A list that can't keep focus hands it to what comes after, as a control does.
        let lost: [(&str, fn(&mut S)); 3] = [("emptied", |s| s.rows.clear()), ("disabled", |s| s.list = List::Disabled), ("gone", |s| s.list = List::Gone)];
        for (how, f) in lost {
            let mut rt = away();
            change(&mut rt, f);
            assert_eq!(focus(&rt).as_deref(), Some("after"), "{what}, {how}");
            assert_eq!(rt.state.heard, [(500, false)], "{what}, {how}");
        }
    }
    // Or it takes focus itself, when it can and shows.
    for (eager, least, holder) in [(false, 40.0, "rows"), (true, 40.0, "rows"), (false, 0.0, "after"), (true, 0.0, "after")] {
        let mut rt = away(S { eager, holds: Some(least), ..S::default() });
        change(&mut rt, |s| s.rows.clear());
        assert_eq!(focus(&rt).as_deref(), Some(holder), "eager={eager}, {least} tall");
    }
    let mut rt = away(S::default());
    change(&mut rt, |s| s.list = List::Hidden);
    assert_eq!(focus(&rt), None, "nothing takes a hidden list's keyboard");
}

#[test]
fn a_control_gone_when_its_row_is_back_hands_focus_to_a_neighbour() {
    // Each row holds one button, and the second row loses its own while it is scrolled out.
    fn view(_: &bool, _: &mut Cx<bool>) -> El {
        let rows = col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(1000, 40.0,
            |_: &bool, i| format!("r{i}").into(),
            |gone: &bool, i| el().size(200.0, 40.0)
                .children((i != 1 || !*gone).then(|| el().key("button").size(100.0, 40.0).focusable(true).on_press(|_: &mut bool| {}))));
        col().key("viewport").size(200.0, 200.0).scroll(ScrollSpec { stick_bottom: false }).child(rows)
    }
    let mut rt = Runtime::new(false, view, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.update(|_, tx| tx.focus("r1", true));
    until_idle(&mut rt);
    for _ in 0..40 {
        rt.wheel(100.0, 100.0, -40.0);
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("r1").is_none(), "the focused row scrolled out");
    rt.update(|gone, _| *gone = true);
    until_idle(&mut rt);
    rt.wheel(100.0, 100.0, 20_000.0);
    until_idle(&mut rt);
    assert!(rt.find("r1").is_some(), "back in view");
    assert!(rt.core().kbd.focus.path().is_some_and(|p| p.ends_with("/r2/button")), "{:?}", rt.core().kbd.focus.path());
}

#[test]
fn a_focused_row_scrolled_out_is_not_built_and_hears_focus_leave() {
    use crate::Tx;
    thread_local! { static BUILDS: Cell<usize> = const { Cell::new(0) }; }
    type S = Vec<(&'static str, bool)>;
    fn view(_: &S, _: &mut Cx<S>) -> El {
        let rows = col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(1000, 40.0,
            |_: &S, i| format!("r{i}").into(),
            |_: &S, i| {
                if i == 1 { BUILDS.set(BUILDS.get() + 1); }
                el().size(200.0, 40.0).on_focus_within_change(|s: &mut S, on, _: &mut Tx| s.push(("row", on)))
                    .child(el().key("button").size(100.0, 40.0).focusable(true).on_press(|_: &mut S| {})
                        .on_focus_change(|s: &mut S, on, _: &mut Tx| s.push(("button", on))))
            });
        col().child(el().key("other").size(200.0, 20.0).focusable(true).on_press(|_: &mut S| {}))
            .child(col().key("viewport").size(200.0, 200.0).scroll(ScrollSpec { stick_bottom: false }).child(rows))
    }
    let mut rt = Runtime::new(Vec::new(), view, (200.0, 220.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.update(|_, tx| tx.focus("r1", true));
    until_idle(&mut rt);
    assert_eq!(rt.state, [("button", true), ("row", true)]);
    for _ in 0..40 {
        rt.wheel(100.0, 100.0, -40.0);
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("r1").is_none());
    BUILDS.set(0);
    for _ in 0..20 {
        rt.wheel(100.0, 100.0, -40.0);
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(BUILDS.get(), 0, "scrolling on builds no row that isn't shown");
    assert_eq!(rt.state.len(), 2, "scrolling is no focus change");
    rt.update(|_, tx| tx.focus("other", true));
    until_idle(&mut rt);
    assert_eq!(rt.state[2..], [("button", false), ("row", false)], "focus leaving is heard once");
}

#[test]
fn a_focused_row_scrolled_out_stays_put_behind_a_key_layer_and_inside_a_modal() {
    use crate::{Key, KeyEvent};
    #[derive(Default)]
    struct S { layer: bool, passes: bool, modal: bool, heard: usize, pressed: Vec<usize> }
    fn view(s: &S, _: &mut Cx<S>) -> El {
        let rows = col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(1000, 40.0,
            |_: &S, i| format!("r{i}").into(),
            |_: &S, i| el().size(200.0, 40.0).focusable(true).on_press(move |s: &mut S| s.pressed.push(i)));
        let list = col().key("viewport").size(200.0, 200.0).scroll(ScrollSpec { stick_bottom: false }).child(rows);
        let first = el().key("first").size(200.0, 20.0).focusable(true).on_press(|_: &mut S| {});
        let page = col().child(first).child(list);
        let page = if s.modal { page.key("dialog").modal(false, |_: &mut S| {}) } else { page };
        el().child(page).children(s.layer.then(|| el().key("layer").size(10.0, 10.0)
            .key_layer(|s: &mut S, _: &KeyEvent, _: &mut crate::Tx| { s.heard += 1; !s.passes })))
    }
    for modal in [false, true] {
        let mut rt = Runtime::new(S { modal, ..S::default() }, view, (200.0, 220.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.update(|_, tx| tx.focus("r1", true));
        until_idle(&mut rt);
        for _ in 0..40 {
            rt.wheel(100.0, 100.0, -40.0);
            rt.frame(1.0 / 60.0);
        }
        let space = || KeyEvent { key: Key::Text(" ".into()), mods: Default::default() };
        if !modal {
            rt.update(|s, _| s.layer = true);
            until_idle(&mut rt);
            rt.key(space());
            until_idle(&mut rt);
            assert_eq!(rt.state.heard, 1, "the layer hears the key");
            assert!(rt.find("r1").is_none() && rt.state.pressed.is_empty(), "the list behind it stays put");
            rt.update(|s, _| s.passes = true);
            until_idle(&mut rt);
        }
        rt.key(space());
        until_idle(&mut rt);
        assert_eq!(rt.state.pressed, [1], "modal={modal}: a key the layer passes on, or with none open, finds the row");
    }
}

#[test]
fn focus_in_a_row_scrolled_out_still_counts_as_focus() {
    use crate::{Key, KeyEvent, Tx};
    #[derive(Default)]
    struct S { dialog: bool, sheet: bool, previewed: usize, keys: usize, selected: usize, pressed: Vec<usize>, left: usize, listens: bool }
    fn view(s: &S, _: &mut Cx<S>) -> El {
        let (selected, listens) = (s.selected, s.listens);
        let rows = col().key("rows").w_full().role("listbox").growth(GrowthSpec::default()).focus_group().focus_follows()
            .virtual_rows(1000, 40.0,
                |_: &S, i| format!("r{i}").into(),
                move |_: &S, i| {
                    let row = el().size(200.0, 40.0).focusable(true).focus_selected(i == selected).on_press(move |s: &mut S| s.pressed.push(i));
                    if listens { row.on_focus_change(|s: &mut S, on, _: &mut Tx| s.left += usize::from(!on)) } else { row }
                });
        let list = col().key("viewport").size(200.0, 200.0).scroll(ScrollSpec { stick_bottom: false }).child(rows)
            .on_key_preview(|s: &mut S, _: &KeyEvent, _: &mut Tx| { s.previewed += 1; false })
            .on_key(|s: &mut S, ev: &KeyEvent, _: &mut Tx| { s.keys += usize::from(ev.key == Key::Delete); false });
        let button = |key: &'static str| el().key(key).size(100.0, 20.0).focusable(true).on_press(|_: &mut S| {});
        let mut pane = col().key("pane").size(200.0, 60.0).child(button("pane-button"));
        if s.sheet {
            pane = pane.child(col().key("sheet").size(100.0, 20.0).role("dialog").modal(true, |s: &mut S| s.sheet = false).modal_scope("pane").child(button("sheet-button")));
        }
        el().size(200.0, 260.0).child(col().child(pane).child(list))
            .children(s.dialog.then(|| col().key("dialog").size(100.0, 40.0).role("dialog").modal(true, |s: &mut S| s.dialog = false).child(button("dialog-button"))))
    }
    // A dialog's entrance outlasts what `until_idle` allows.
    let rest = |rt: &mut Runtime<S>| assert!((0..200).any(|_| !rt.frame(1.0 / 120.0)), "never rests");
    let press = |rt: &mut Runtime<S>, key: Key| {
        rt.key(KeyEvent { key, mods: Default::default() });
        rest(rt);
    };
    let focus = |rt: &Runtime<S>| rt.core().kbd.focus.path().map(|p| crate::runtime::element_path::decode_key_segment(p.rsplit('/').next().unwrap()).unwrap().into_owned());
    // The second row, selected and focused, scrolled away.
    let away = |state: S| {
        let mut rt = Runtime::new(S { selected: 1, ..state }, view, (200.0, 260.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.update(|_, tx| tx.focus("r1", true));
        rest(&mut rt);
        for _ in 0..40 {
            rt.wheel(100.0, 160.0, -40.0);
            rt.frame(1.0 / 60.0);
        }
        assert!(rt.find("r1").is_none());
        assert_eq!(focus(&rt).as_deref(), Some("r1"));
        rt
    };

    let mut rt = away(S::default());
    press(&mut rt, Key::Delete);
    assert_eq!((rt.state.previewed, rt.state.keys), (1, 1), "what is around the list hears its keys");
    assert!(rt.find("r1").is_none(), "and the list stays put");

    // A dialog takes focus and hands it back to the row.
    let mut rt = away(S::default());
    rt.update(|s, _| s.dialog = true);
    rest(&mut rt);
    assert_eq!(focus(&rt).as_deref(), Some("dialog-button"));
    press(&mut rt, Key::Escape);
    assert!(!rt.state.dialog);
    assert_eq!(focus(&rt).as_deref(), Some("r1"), "focus returns to the row");
    press(&mut rt, Key::Text(" ".into()));
    assert_eq!(rt.state.pressed, [1]);

    // A sheet over another pane isn't what Escape dismisses, and takes no focus as it closes.
    let mut rt = away(S { sheet: true, ..S::default() });
    press(&mut rt, Key::Escape);
    assert!(rt.state.sheet, "focus is outside the sheet's pane");
    rt.update(|s, _| s.sheet = false);
    rest(&mut rt);
    assert_eq!(focus(&rt).as_deref(), Some("r1"));

    // Focus follows a selection the app moves.
    let mut rt = away(S::default());
    let shown = (2..1000).find(|i| rt.find(&format!("r{i}")).is_some_and(|(_, y)| y > 80.0)).unwrap();
    rt.update(|s, _| s.selected = shown);
    rest(&mut rt);
    assert_eq!(focus(&rt), Some(format!("r{shown}")));

    // A handler the row no longer has once it is back hears nothing.
    let mut rt = away(S { listens: true, ..S::default() });
    rt.wheel(100.0, 160.0, 20_000.0);
    rest(&mut rt);
    rt.update(|s, _| s.listens = false);
    rest(&mut rt);
    rt.update(|_, tx| tx.focus("pane-button", true));
    rest(&mut rt);
    assert_eq!((focus(&rt).as_deref(), rt.state.left), (Some("pane-button"), 0));
}

#[test]
fn a_press_that_deletes_its_row_hands_focus_on_while_another_row_is_remembered() {
    type S = Vec<usize>;
    fn view(s: &S, _: &mut Cx<S>) -> El {
        col().key("viewport").size(200.0, 200.0).scroll(ScrollSpec { stick_bottom: false }).child(
            col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(s.len(), 40.0,
                |s: &S, i| format!("r{}", s[i]).into(),
                |s: &S, i| {
                    let row = s[i];
                    el().size(200.0, 40.0).focusable(true).on_press(move |s: &mut S| s.retain(|&r| r != row))
                }))
    }
    let mut rt = Runtime::new((0..1000).collect(), view, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.update(|_, tx| tx.focus("r1", true));
    until_idle(&mut rt);
    for _ in 0..40 {
        rt.wheel(100.0, 100.0, -40.0);
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("r1").is_none());
    // Down and up in one frame: the press runs before a commit has seen the row take focus.
    rt.pointer_down(100.0, 100.0);
    rt.pointer_up(100.0, 100.0);
    for _ in 0..200 { rt.frame(1.0 / 120.0); }
    assert_eq!(rt.state.len(), 999, "the press deleted its row");
    let focus = rt.core().kbd.focus.path().expect("focus went to a neighbour").to_owned();
    assert!(rt.core().node_index(&focus).is_some(), "which is there: {focus}");
}

#[test]
fn a_dialog_does_not_return_focus_to_a_field_it_blurred_in_a_row_scrolled_out() {
    use crate::{Key, KeyEvent, TextEdit, TextStyle, Tx, text_input};
    #[derive(Default)]
    struct S { edit: TextEdit, dialog: bool, keys: usize }
    fn view(s: &S, _: &mut Cx<S>) -> El {
        let rows = col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(1000, 40.0,
            |_: &S, i| format!("r{i}").into(),
            |s: &S, i| el().size(200.0, 40.0).children((i == 1).then(|| text_input(&s.edit, TextStyle::new(13.0, 400.0)).key("field").label("Name").w(100.0).on_edit(|s: &mut S| &mut s.edit))));
        el().size(200.0, 200.0)
            .child(col().key("viewport").size(200.0, 200.0).scroll(ScrollSpec { stick_bottom: false }).child(rows)
                .on_key(|s: &mut S, _: &KeyEvent, _: &mut Tx| { s.keys += 1; false }))
            .children(s.dialog.then(|| col().key("dialog").size(100.0, 40.0).role("dialog").modal(true, |s: &mut S| s.dialog = false)
                .child(el().key("ok").label("OK").size(100.0, 20.0).focusable(true).on_press(|_: &mut S| {}))))
    }
    let mut rt = Runtime::new(S::default(), view, (200.0, 200.0), Env::new(true, 1.0));
    let rest = |rt: &mut Runtime<S>| for _ in 0..200 { rt.frame(1.0 / 120.0); };
    rt.frame(0.0);
    let (x, y) = rt.find("r1/field").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rest(&mut rt);
    let away = |rt: &mut Runtime<S>| {
        for _ in 0..40 {
            rt.wheel(100.0, 160.0, -40.0);
            rt.frame(1.0 / 60.0);
        }
        assert!(rt.find("r1").is_none());
    };
    away(&mut rt);
    rt.key(KeyEvent { key: Key::Text("a".into()), mods: Default::default() });
    rest(&mut rt);
    assert_eq!(rt.state.edit.text, "a", "it hears typing from there, which shows it again");
    away(&mut rt);
    rt.update(|s, _| s.dialog = true);
    rest(&mut rt);
    rt.update(|s, _| s.dialog = false);
    rest(&mut rt);
    rt.key(KeyEvent { key: Key::Backspace, mods: Default::default() });
    rest(&mut rt);
    assert_eq!(rt.core().kbd.focus.path(), None);
    assert_eq!(rt.state.keys, 0, "the list isn't handed the field's keys");
}

#[test]
fn a_version_skips_checking_every_key_until_it_changes() {
    thread_local! { static KEYS: Cell<usize> = const { Cell::new(0) }; }
    // (tick, version, key prefix, count)
    type S = (u32, u32, &'static str, usize);
    fn view(s: &S, _: &mut Cx<S>) -> El {
        col().key("scroll").w_full().h_full().scroll(ScrollSpec { stick_bottom: false }).child(
            col().key("rows").w_full().growth(GrowthSpec::default())
                .virtual_rows(s.3, 20.0,
                    |s: &S, i| {
                        KEYS.set(KEYS.get() + 1);
                        format!("{}{i}", s.2).into()
                    },
                    |s: &S, i| text(format!("{} {i}", s.0)).h(20.0))
                .virtual_rows_version(s.1))
    }
    let mut rt = Runtime::new((0, 0, "a", 10_000), view, (300.0, 400.0), Env::default());
    rt.frame(0.0);
    KEYS.set(0);
    rt.state.0 += 1;
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    assert!(KEYS.get() < 1000, "the same version checks no keys: {}", KEYS.get());
    assert!(rt.find("a0").is_some());
    rt.state.2 = "b";
    rt.state.1 += 1;
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    assert!(rt.find("b0").is_some() && rt.find("a0").is_none(), "a new version takes the new keys");
    // Changing the row count refreshes keys even if the caller forgot to bump `version`.
    rt.state.2 = "c";
    rt.state.3 = 10_001;
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    assert!(rt.find("c0").is_some() && rt.find("b0").is_none(), "a count change refreshes keys without a version bump");
}

#[test]
fn visible_rows_reports_range_without_committing_when_unchanged() {
    // (visible range, commit on change)
    type S = (std::ops::Range<usize>, bool);
    fn view(_: &S, _: &mut Cx<S>) -> El {
        col().key("scroll").w_full().h_full().scroll(ScrollSpec { stick_bottom: false }).child(
            col().key("rows").w_full().growth(GrowthSpec::default())
                .virtual_rows(1_000, 20.0,
                    |_: &S, i| format!("r{i}").into(),
                    |_: &S, i| text(format!("row {i}")).h(20.0))
                .virtual_rows_version(0u32)
                .on_visible_rows(|s: &mut S, r| {
                    s.0 = r;
                    s.1
                }))
    }
    let mut rt = Runtime::new((0..0, false), view, (300.0, 200.0), Env::default());
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.state.0, 0..10);
    let commits = rt.stats.commits;
    // Scrolling within the mounted overscan updates the visible range without re-running the view.
    rt.wheel(150.0, 100.0, -40.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.0, 2..12);
    assert_eq!(rt.stats.commits, commits, "returning false from on_visible_rows skips a commit");
    // Returning true triggers a commit when the visible range changes.
    rt.state.1 = true;
    rt.wheel(150.0, 100.0, -40.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.0, 4..14);
    assert_eq!(rt.stats.commits, commits + 1, "returning true commits");
}

#[test]
fn visible_rows_reports_rekeyed_range_same_frame_without_extra_commit() {
    const CELLS: usize = 4000;
    const LINE: f32 = 30.0;
    struct S { per: usize, keys: Vec<String>, report: Option<(usize, usize)> }
    impl S {
        fn rekey(&mut self) {
            self.keys = (0..CELLS.div_ceil(self.per)).map(|l| format!("line{}", l * self.per)).collect();
        }
    }
    fn view(s: &S, _: &mut Cx<S>) -> El {
        col().w_full().h_full().child(
            col().key("vp").w(400.0).h(500.0).scroll(ScrollSpec { stick_bottom: false }).child(
                col().key("rows").w_full().growth(GrowthSpec::default())
                    .virtual_rows(s.keys.len(), LINE,
                        |s: &S, i| std::borrow::Cow::Borrowed(s.keys[i].as_str()),
                        |s: &S, i| {
                            let first = i * s.per;
                            crate::row().h(LINE).w_full().children(
                                (first..(first + s.per).min(CELLS)).map(|c| el().key(format!("c{c}")).w(20.0).h(LINE)),
                            )
                        })
                    .virtual_rows_version(s.per)
                    .on_visible_rows(|s: &mut S, r| {
                        s.report = Some((r.start * s.per, (r.end * s.per).min(CELLS)));
                        false
                    })))
    }
    let mut s = S { per: 5, keys: Vec::new(), report: None };
    s.rekey();
    let mut rt = Runtime::new(s, view, (400.0, 500.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt.update(|_, tx| tx.scroll_to_instant("vp", 0.0, 76.0 * LINE));
    for _ in 0..10 { rt.frame(1.0 / 60.0); }
    assert_eq!(rt.state.report, Some((380, 465)));
    let commits = rt.stats.commits;
    rt.update(|s, _| { s.per = 2; s.rekey(); });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.report, Some((380, 414)), "rekey reports the new range on frame 1");
    assert_eq!(rt.stats.commits, commits + 1, "returning false costs no extra commit");

    // A short list whose overscan fits in one commit needs no extra animating frame either.
    struct Short { version: u32, count: usize, report: Option<std::ops::Range<usize>> }
    fn short_view(s: &Short, _: &mut Cx<Short>) -> El {
        col().key("vp").w(200.0).h(200.0).scroll(ScrollSpec { stick_bottom: false }).child(
            col().key("rows").w_full().growth(GrowthSpec::default())
                .virtual_rows(s.count, 20.0,
                    |s: &Short, i| format!("v{}-{i}", s.version).into(),
                    |_: &Short, i| el().h(20.0).w_full().key(format!("r{i}")))
                .virtual_rows_version(s.version)
                .on_visible_rows(|s: &mut Short, r| { s.report = Some(r); false }))
    }
    let mut rt = Runtime::new(Short { version: 0, count: 10, report: None }, short_view, (200.0, 200.0), Env::new(false, 1.0));
    assert!(!rt.frame(0.0), "first mount with returning-false handler asks for no extra frame");
    assert_eq!(rt.state.report, Some(0..10));
    let commits = rt.stats.commits;
    rt.update(|s, tx| { s.version = 1; s.count = 6; tx.instant(); });
    let animating = rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.report, Some(0..6));
    assert_eq!(rt.stats.commits, commits + 1);
    assert!(!animating, "rekeying with a returning-false handler forces no extra GPU frame");
}

#[test]
fn visible_rows_reports_first_mount_same_frame_and_keeps_follow_up_instant() {
    struct S { range: Option<std::ops::Range<usize>>, commit: bool }
    fn view(s: &S, _: &mut Cx<S>) -> El {
        let hdr = match &s.range {
            Some(r) => format!("hdr-{}..{}", r.start, r.end),
            None => "hdr-none".into(),
        };
        col().w(200.0).h(240.0).children([
            el().key(hdr).h(40.0).w_full().transition(crate::Transition::opacity()),
            col().key("scroll").w(200.0).h(200.0).scroll(ScrollSpec { stick_bottom: false }).child(
                col().key("rows").w_full().growth(GrowthSpec::default())
                    .virtual_rows(10, 20.0,
                        |_: &S, i| format!("r{i}").into(),
                        |_: &S, _| el().h(20.0).w_full())
                    .virtual_rows_version(0u32)
                    .on_visible_rows(|s: &mut S, r| {
                        let changed = s.range.as_ref() != Some(&r);
                        s.range = Some(r);
                        s.commit && changed
                    })),
        ])
    }
    // Returning false delivers on frame 1 with 1 commit and no animation.
    let mut rt = Runtime::new(S { range: None, commit: false }, view, (200.0, 240.0), Env::new(false, 1.0));
    let animating = rt.frame(0.0);
    assert_eq!(rt.state.range, Some(0..10));
    assert_eq!(rt.stats.commits, 1);
    assert!(!animating);

    // Returning true updates derived UI on frame 1 and lands the follow-up commit instantly.
    let mut rt = Runtime::new(S { range: None, commit: true }, view, (200.0, 240.0), Env::new(false, 1.0));
    let animating = rt.frame(0.0);
    assert_eq!(rt.state.range, Some(0..10));
    assert!(rt.find("hdr-0..10").is_some(), "derived header updates on frame 1");
    assert_eq!(rt.stats.commits, 2);
    assert!(!animating, "first-frame follow-up commit must not start enter animations");
}

#[test]
fn visible_rows_returning_true_updates_derived_ui_same_frame() {
    struct S { version: u32, count: usize, visible: std::ops::Range<usize> }
    fn view(s: &S, _: &mut Cx<S>) -> El {
        col().w(200.0).h(240.0).children([
            el().key(format!("hdr-{}..{}", s.visible.start, s.visible.end)).h(40.0).w_full(),
            col().key("scroll").w(200.0).h(200.0).scroll(ScrollSpec { stick_bottom: false }).child(
                col().key("rows").w_full().growth(GrowthSpec::default())
                    .virtual_rows(s.count, 20.0,
                        |s: &S, i| format!("v{}-r{i}", s.version).into(),
                        |_: &S, _| el().h(20.0).w_full())
                    .virtual_rows_version(s.version)
                    .on_visible_rows(|s: &mut S, r| {
                        let changed = s.visible != r;
                        s.visible = r;
                        changed
                    })),
        ])
    }
    let mut rt = Runtime::new(S { version: 0, count: 100, visible: 0..0 }, view, (200.0, 240.0), Env::new(false, 1.0));
    rt.frame(0.0);
    assert!(rt.find("hdr-0..10").is_some());

    // Rekey shrinking the list updates the derived header on the same frame.
    rt.update(|s, _| { s.version = 1; s.count = 4; });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.visible, 0..4);
    assert!(rt.find("hdr-0..4").is_some(), "header reflects rekeyed range on the same frame");

    // Restoring rows and jumping via scroll_to_instant updates the header on the same frame.
    rt.update(|s, tx| {
        s.version = 2;
        s.count = 100;
        tx.scroll_to_instant("scroll", 0.0, 200.0);
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.visible, 10..20);
    assert!(rt.find("hdr-10..20").is_some(), "header reflects scroll_to_instant range on the same frame");
}

#[test]
fn visible_rows_runaway_handler_stops_under_cap_and_quiet_feedback() {
    struct S { version: u32, calls: u32 }
    fn view(s: &S, _: &mut Cx<S>) -> El {
        col().key("scroll").w(200.0).h(200.0).scroll(ScrollSpec { stick_bottom: false }).child(
            col().key("rows").w_full().growth(GrowthSpec::default())
                .virtual_rows(10, 20.0,
                    |s: &S, i| format!("v{}-r{i}", s.version).into(),
                    |_: &S, _| el().h(20.0).w_full())
                .virtual_rows_version(s.version)
                .on_visible_rows(|s: &mut S, _| {
                    s.version += 1;
                    s.calls += 1;
                    true
                }))
    }
    let mut rt = Runtime::new(S { version: 0, calls: 0 }, view, (200.0, 200.0), Env::new(false, 1.0));
    rt.motion.enable_motion_needs_cause();
    assert!(rt.frame(0.0), "still open after 2 follow-up passes, so frame 2 delivers the queued report");
    assert_eq!(rt.stats.commits, 3, "per-frame cap bounds follow-up commits to PASSES (2)");
    assert_eq!(rt.state.calls, 2);
    // Frame 2 completes ECHOES (4) layout-echo commits, enters Feedback::Quiet, and gates
    // step_motion's report_visible_rows queueing so no further frame is requested.
    assert!(!rt.frame(1.0 / 60.0), "runaway handler stops animating once Feedback::Quiet triggers");
    assert_eq!((rt.stats.commits, rt.state.calls), (5, 4));
    for _ in 0..5 {
        assert!(!rt.frame(1.0 / 60.0));
    }
    assert_eq!((rt.stats.commits, rt.state.calls), (5, 4), "quiet runaway does no further work");
}

#[test]
fn culled_rows_unmount_their_whole_subtree_immediately() {
    fn view(_: &(), _: &mut Cx<()>) -> El {
        col().key("scroll").w_full().h_full().scroll(ScrollSpec { stick_bottom: false }).child(
            col().key("rows").w_full().growth(GrowthSpec::default())
                .virtual_rows(500, 20.0,
                    |_: &(), i| format!("r{i}").into(),
                    |_: &(), i| col().h(20.0).child(col().key("cell").child(text(format!("row {i}")).key("txt")))))
    }
    let mut rt = Runtime::new((), view, (300.0, 200.0), Env::default());
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.tree.nodes.iter().any(|n| n.path.ends_with("/r0/cell/txt")));
    // Scroll far enough down that row 0 leaves the mounted overscan window.
    rt.wheel(150.0, 100.0, -2_000.0);
    rt.frame(1.0 / 60.0);
    assert!(
        !rt.tree.nodes.iter().any(|n| n.path.contains("/r0/")),
        "culled row descendants are unmounted immediately, not left orphaned in nodes"
    );
}

#[test]
fn memo_rows_build_once_while_they_stay_in_the_window() {
    thread_local! { static BUILDS: Cell<usize> = const { Cell::new(0) }; }
    fn view(s: &(u32, u32), _: &mut Cx<(u32, u32)>) -> El {
        col().w_full().h_full().children([
            text(format!("tick {}", s.0)).key("counter"),
            col().key("scroll").w_full().grow(1.0).scroll(ScrollSpec { stick_bottom: true }).child(
                col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(s.1 as usize, 40.0,
                    |_: &(u32, u32), i| format!("r{i}").into(),
                    |_: &(u32, u32), i| memo(format!("r{i}"), 0, || {
                        BUILDS.set(BUILDS.get() + 1);
                        text(format!("row {i}")).h(40.0)
                    }))),
        ])
    }
    let mut rt = Runtime::new((0, 2000), view, (300.0, 400.0), Env::default());
    rt.frame(0.0);
    let first = BUILDS.get();
    assert!(first > 0 && first < 60, "{first}");
    for _ in 0..10 {
        rt.state.0 += 1;
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(BUILDS.get(), first, "ticks reuse every mounted row");
    rt.state.1 += 1;
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    assert!(rt.find("r2000").is_some(), "an appended row mounts at the pinned tail");
    assert_eq!(BUILDS.get(), first + 1, "and only it builds");
}

/// `cargo test -p rune --profile perf --lib virtual_rows_time -- --ignored --nocapture`
#[test]
#[ignore]
fn virtual_rows_time() {
    for mode in [Mode::Memo, Mode::Index] {
        let name = if mode == Mode::Memo { "memo " } else { "index" };
        for n in [500, 2000, 5000] {
            let mut rt = chat(n, false, mode);
            for _ in 0..30 {
                rt.state.tick += 1;
                commit(&mut rt);
            }
            let frames = 300;
            VIEW_NS.set(0);
            let start = crate::time::now();
            for _ in 0..frames {
                rt.state.tick += 1;
                commit(&mut rt);
            }
            let per = start.elapsed().as_secs_f64() * 1e6 / f64::from(frames);
            let view = VIEW_NS.get() as f64 / 1e3 / f64::from(frames);
            println!("{name} tick rows {n:5}: {per:8.1} µs per frame ({view:7.1} µs in the view)");
        }

        // Older messages load at the top while the reader is there.
        for _ in 0..3 {
            let mut rt = chat(3700, true, mode);
            for _ in 0..10 {
                rt.wheel(300.0, 400.0, 100_000.0);
                rt.frame(1.0 / 120.0);
            }
            let (views, shaped) = (VIEWS.get(), rt.text.shaped);
            VIEW_NS.set(0);
            let first = rt.state.ids[0];
            rt.state.splice(0, first - 60..first);
            let start = crate::time::now();
            commit(&mut rt);
            let ms = start.elapsed().as_secs_f64() * 1e3;
            // An index-built list mounts the rest of the page above over the next frames.
            let mut after = 0.0f64;
            for _ in 0..30 {
                let start = crate::time::now();
                rt.frame(1.0 / 120.0);
                after = after.max(start.elapsed().as_secs_f64() * 1e3);
            }
            println!("{name} prepend 60 to 3700: {ms:6.2} ms, {} view runs ({:.2} ms), {} shaped, {} nodes; slowest frame after {after:.2} ms",
                VIEWS.get() - views, VIEW_NS.get() as f64 / 1e6, rt.text.shaped - shaped, rt.tree.nodes.len());
        }

        // Reading up through history: which frames are slow, and do they shape?
        let mut rt = chat(3700, true, mode);
        let mut slow = Vec::new();
        let mut times = Vec::new();
        for f in 0..400 {
            rt.wheel(300.0, 400.0, 30.0);
            let (shaped, commits, views) = (rt.text.shaped, rt.stats.commits, VIEWS.get());
            VIEW_NS.set(0);
            let start = crate::time::now();
            rt.frame(1.0 / 120.0);
            let us = start.elapsed().as_secs_f64() * 1e6;
            times.push(us);
            if us > 1000.0 {
                slow.push(format!("f{f}: {us:.0} µs, {} commits, {} views ({:.0} µs), {} shaped",
                    rt.stats.commits - commits, VIEWS.get() - views, VIEW_NS.get() as f64 / 1e3, rt.text.shaped - shaped));
            }
        }
        times.sort_by(f64::total_cmp);
        println!("{name} scroll 400 frames: p50 {:.0} µs, p90 {:.0} µs, max {:.0} µs; {} over 1 ms:", times[200], times[360], times[399], slow.len());
        for s in slow.iter().take(6) { println!("  {s}"); }
    }
}

#[test]
fn unkeyed_virtualize_warns_without_panicking() {
    fn view(_: &usize, _: &mut Cx<usize>) -> El {
        let rows = col().key("rows").w_full().growth(GrowthSpec::default()).virtualize(32.0)
            .children([el().h(40.0), el().key("__unkeyed_0").h(20.0), el().h(30.0)]);
        col().key("scroll").size(200.0, 200.0).scroll(ScrollSpec { stick_bottom: false }).child(rows)
    }
    let mut rt = Runtime::new(0usize, view, (200.0, 200.0), Env::new(true, 1.0));
    rt.commit.enable_key_warnings();
    rt.frame(0.0);
    rt.frame(0.016);
    assert!(rt.commit.key_warnings().unwrap().iter().any(|w| w.contains("unkeyed")), "{:?}", rt.commit.key_warnings());
}

#[test]
fn virtual_list_prefix_and_row_end_clamp_out_of_bounds() {
    let mut v = crate::el::virtual_list::VirtualList::default();
    v.set_estimate(20.0);
    v.set_gap(7.0);
    assert_eq!((v.prefix(999), v.row_end(999)), (0.0, 0.0));
    v.set_keys(vec!["a".into(), "b".into(), "c".into()], 0, None);
    assert_eq!((v.prefix(999), v.row_end(999)), (v.prefix(3), v.row_end(3)));
}
