use crate::*;

const DT: f64 = 1.0 / 60.0;
const VIEW: (f32, f32) = (300.0, 400.0);

#[derive(Clone, Copy, Debug, PartialEq)]
enum List {
    Plain,
    /// `scroll_anchor`, plain.
    Anchored,
    Virtual,
    /// `stick_bottom`, virtual.
    Chat,
    Sideways,
}

struct Page {
    list: List,
    rows: Vec<u32>,
    shows: u64,
    memory: ScrollMemory,
}

/// Pages that take turns in one viewport.
struct S {
    page: Option<usize>,
    pages: Vec<Page>,
}

impl S {
    fn row(&self, i: usize) -> u32 {
        self.page.and_then(|p| self.pages[p].rows.get(i).copied()).unwrap_or_default()
    }
}

/// Rows of many heights, all well off the estimate.
fn height(row: u32) -> f32 {
    51.0 + (row * 7 % 5) as f32 * 9.0
}

fn key(row: u32) -> String {
    format!("row-{row}")
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let root = col().size(VIEW.0, VIEW.1);
    let Some(page) = s.page.map(|p| &s.pages[p]) else { return root.child(el().key("elsewhere").size(10.0, 10.0)) };
    let spec = ScrollSpec { stick_bottom: page.list == List::Chat };
    let viewport = col().key("list").size(VIEW.0, VIEW.1);
    let rows = || page.rows.iter().map(|&row| el().key(key(row)));
    let viewport = match page.list {
        List::Sideways => viewport.scroll_x().child(row().children(rows().map(|r| r.size(90.0, 60.0)))),
        List::Plain | List::Anchored => {
            let viewport = viewport.scroll(spec).children(page.rows.iter().zip(rows()).map(|(&row, r)| r.w_full().h(height(row))));
            if page.list == List::Anchored { viewport.scroll_anchor() } else { viewport }
        }
        List::Virtual | List::Chat => viewport.scroll(spec).child(el().h(50.0)).child(
            col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(
                page.rows.len(), 40.0,
                |s: &S, i| key(s.row(i)).into(),
                |s: &S, i| el().w_full().h(height(s.row(i))),
            ),
        ),
    };
    root.child(viewport.scroll_memory(&page.memory, page.shows))
}

fn page(list: List, rows: std::ops::Range<u32>) -> Page {
    Page { list, rows: rows.collect(), shows: 0, memory: ScrollMemory::new() }
}

fn window(pages: Vec<Page>) -> Runtime<S> {
    let mut rt = Runtime::new(S { page: Some(0), pages }, view, VIEW, Env::default());
    settle(&mut rt);
    rt
}

fn settle(rt: &mut Runtime<S>) {
    for _ in 0..60 {
        rt.frame(DT);
    }
}

/// Shows `page` and draws one frame, which already has to be in place.
fn show(rt: &mut Runtime<S>, page: Option<usize>) {
    rt.update(|s, _| s.page = page);
    rt.frame(DT);
}

/// Leaves the page: for so long that it is gone, or (`quick`) for a frame of its fade.
fn leave(rt: &mut Runtime<S>, quick: bool) {
    show(rt, None);
    if !quick {
        settle(rt);
        assert!(rt.elements().iter().all(|e| e.key.as_deref() != Some("list")));
    }
}

fn scroll_to(rt: &mut Runtime<S>, at: f32) {
    rt.update(|_, tx| tx.scroll_to_instant("list", at, at));
    settle(rt);
}

/// The rows in view and where each starts, along the way the list scrolls.
fn rows_in_view(rt: &Runtime<S>, axis: usize) -> Vec<(String, f32)> {
    let end = [VIEW.0, VIEW.1][axis];
    let mut rows: Vec<_> = rt.elements().into_iter()
        .filter_map(|e| Some((e.key.filter(|key| key.starts_with("row-"))?, e.rect[axis], e.rect[axis + 2])))
        .filter(|(_, at, size)| at + size > 0.5 && *at < end - 0.5)
        .map(|(key, at, _)| (key, at))
        .collect();
    rows.sort_by(|a, b| a.1.total_cmp(&b.1));
    rows
}

/// Where `row` starts in `rows`, which came from [`rows_in_view`].
fn start_of(rows: &[(String, f32)], row: &str) -> f32 {
    rows.iter().find(|(key, _)| key == row).unwrap_or_else(|| panic!("{row} isn't in view: {rows:?}")).1
}

/// The same rows in view at the same places, to a pixel's rounding.
#[track_caller]
fn assert_same(now: &[(String, f32)], before: &[(String, f32)], what: &str) {
    assert!(before.len() > 2, "{what}: too little was in view");
    // One that shows by less than the rounding may be in one and not in the other.
    let inner = &before[1..before.len() - 1];
    let same = inner.iter().all(|(row, at)| now.iter().any(|(key, now)| key == row && (now - at).abs() < 0.51));
    assert!(same, "{what}:\n  now {now:?}\n  was {before:?}");
}

#[test]
fn a_viewport_opens_where_it_was_left() {
    for (list, axis) in [(List::Plain, 1), (List::Virtual, 1), (List::Chat, 1), (List::Sideways, 0)] {
        let mut rt = window(vec![page(list, 0..200)]);
        for at in [777.0, 3210.0, 1.0e6] {
            scroll_to(&mut rt, at);
            let before = rows_in_view(&rt, axis);
            leave(&mut rt, false);
            show(&mut rt, Some(0));
            assert_same(&rows_in_view(&rt, axis), &before, &format!("{list:?} left at {at}, first frame"));
            settle(&mut rt);
            assert_same(&rows_in_view(&rt, axis), &before, &format!("{list:?} left at {at}, settled"));
        }
    }
}

#[test]
fn a_virtual_list_opens_at_its_row_however_the_rows_above_changed() {
    let mut rt = window(vec![page(List::Virtual, 100..400)]);
    scroll_to(&mut rt, 5000.0);
    let before = rows_in_view(&rt, 1);

    // More above, fewer above, and none of the heights measured before.
    for rows in [(0..400).collect::<Vec<_>>(), (150..400).collect(), (0..400).filter(|row| row % 3 > 0 || *row >= 160).collect()] {
        leave(&mut rt, false);
        rt.update(|s, _| s.pages[0].rows = rows);
        show(&mut rt, Some(0));
        assert_same(&rows_in_view(&rt, 1), &before, "first frame");
        settle(&mut rt);
        assert_same(&rows_in_view(&rt, 1), &before, "settled");
    }

    // The row at the top is gone: the next one took its number, and takes its place.
    let gone: u32 = before[0].0["row-".len()..].parse().unwrap();
    leave(&mut rt, false);
    rt.update(|s, _| s.pages[0].rows.retain(|row| *row != gone));
    show(&mut rt, Some(0));
    assert!((start_of(&rows_in_view(&rt, 1), &before[1].0) - before[0].1).abs() < 0.51, "{:?}", rows_in_view(&rt, 1));

    // So is everything from there on: the last row left ends the view.
    leave(&mut rt, false);
    rt.update(|s, _| s.pages[0].rows.retain(|row| *row < gone));
    show(&mut rt, Some(0));
    let rows = rows_in_view(&rt, 1);
    let (last, at) = rows.last().unwrap();
    assert_eq!(*last, key(gone - 1), "{rows:?}");
    assert!((at + height(gone - 1) - VIEW.1).abs() < 1.01, "{rows:?}");
}

#[test]
fn a_viewport_left_at_an_end_opens_at_that_end() {
    let mut rt = window(vec![page(List::Virtual, 100..300), page(List::Chat, 0..200)]);
    // At the top, what came in above shows.
    for (row, quick) in [(7, false), (8, true)] {
        leave(&mut rt, quick);
        rt.update(|s, _| s.pages[0].rows.insert(0, row));
        show(&mut rt, Some(0));
        assert_eq!(rows_in_view(&rt, 1)[0], (key(row), 50.0));
    }

    // A chat held at its end shows what arrived, and goes on following it.
    show(&mut rt, Some(1));
    settle(&mut rt);
    assert_eq!(rows_in_view(&rt, 1).last().unwrap().0, "row-199");
    leave(&mut rt, false);
    rt.update(|s, _| s.pages[1].rows.extend(200..230));
    show(&mut rt, Some(1));
    assert_eq!(rows_in_view(&rt, 1).last().unwrap().0, "row-229");
    rt.update(|s, _| s.pages[1].rows.push(230));
    settle(&mut rt);
    assert_eq!(rows_in_view(&rt, 1).last().unwrap().0, "row-230");
}

#[test]
fn pages_that_share_a_viewport_each_keep_their_place() {
    for list in [List::Plain, List::Virtual, List::Chat] {
        let mut rt = window(vec![page(list, 0..200), page(list, 0..200), page(list, 0..200)]);
        scroll_to(&mut rt, 2500.0);
        let first = rows_in_view(&rt, 1);

        // A page not shown yet starts at its start, though the viewport stayed.
        show(&mut rt, Some(1));
        let fresh = rows_in_view(&rt, 1);
        let (row, start) = if list == List::Chat { (fresh.last(), "row-199") } else { (fresh.first(), "row-0") };
        assert_eq!(row.unwrap().0, start, "{list:?}: {fresh:?}");
        settle(&mut rt);
        assert_same(&rows_in_view(&rt, 1), &fresh, "it stays there");

        scroll_to(&mut rt, 4000.0);
        let second = rows_in_view(&rt, 1);
        assert_ne!(first, second);
        for _ in 0..2 {
            show(&mut rt, Some(0));
            assert_same(&rows_in_view(&rt, 1), &first, &format!("{list:?}, first page"));
            show(&mut rt, Some(1));
            assert_same(&rows_in_view(&rt, 1), &second, &format!("{list:?}, second page"));
        }
    }
}

#[test]
fn a_place_is_only_for_what_the_viewport_listed() {
    let mut rt = window(vec![page(List::Virtual, 0..200)]);
    scroll_to(&mut rt, 2500.0);

    for (shows, quick) in [(1, false), (2, true)] {
        leave(&mut rt, quick);
        rt.update(|s, _| s.pages[0].shows = shows);
        show(&mut rt, Some(0));
        assert_eq!(rows_in_view(&rt, 1)[0].0, "row-0", "another list opens at its top");
        scroll_to(&mut rt, 2500.0);
    }

    // Listing something else in place moves nothing by itself: a filter may narrow what is there.
    let before = rows_in_view(&rt, 1);
    assert_ne!(before[0].0, "row-0");
    rt.update(|s, _| s.pages[0].shows = 3);
    settle(&mut rt);
    assert_same(&rows_in_view(&rt, 1), &before, "the viewport stayed");
}

#[test]
fn a_scroll_asked_for_with_the_page_wins() {
    let asks: [(&str, fn(&mut Tx)); 3] = [
        ("instant", |tx| tx.scroll_to_instant("list", 0.0, 0.0)),
        ("a row", |tx| tx.scroll_into_view("row-3")),
        ("placed row", |tx| tx.scroll_key_to("row-3", 0.0)),
    ];
    for list in [List::Plain, List::Virtual] {
        for (what, ask) in asks {
            let mut rt = window(vec![page(list, 0..200), page(list, 0..200)]);
            scroll_to(&mut rt, 2500.0);
            for from in [None, Some(1)] {
                show(&mut rt, from);
                rt.update(|s, tx| { s.page = Some(0); ask(tx); });
                settle(&mut rt);
                let rows = rows_in_view(&rt, 1);
                assert!(rows.iter().any(|(key, _)| key == "row-3"), "{list:?} from {from:?}, {what}: {rows:?}");
                scroll_to(&mut rt, 2500.0);
            }
        }
    }
}

#[test]
fn it_keeps_the_place_a_hand_last_drew() {
    let mut rt = window(vec![page(List::Virtual, 0..400)]);
    for quick in [false, true] {
        let from = rows_in_view(&rt, 1);
        rt.fling(100.0, 100.0, -3000.0);
        for _ in 0..9 {
            rt.frame(DT);
        }
        let mid = rows_in_view(&rt, 1);
        assert_ne!(mid[0].0, from[0].0, "the fling moved");
        leave(&mut rt, quick);
        show(&mut rt, Some(0));
        assert_same(&rows_in_view(&rt, 1), &mid, "left during a fling");
        settle(&mut rt);
        assert_same(&rows_in_view(&rt, 1), &mid, "and the fling is over");
    }
}

#[test]
fn a_change_right_after_it_opened_holds_its_rows() {
    for list in [List::Anchored, List::Virtual] {
        let mut rt = window(vec![page(list, 100..300)]);
        scroll_to(&mut rt, 2500.0);
        let before = rows_in_view(&rt, 1);
        leave(&mut rt, false);
        show(&mut rt, Some(0));
        rt.update(|s, _| { s.pages[0].rows.splice(0..0, [1, 2, 3]); });
        for frame in 0..60 {
            rt.frame(DT);
            assert_same(&rows_in_view(&rt, 1), &before, &format!("{list:?}, frame {frame}"));
        }
    }
}
