use crate::*;

const DT: f64 = 1.0 / 60.0;
const ROW: f32 = 40.0;
const VIEW: f32 = 400.0;

struct S {
    rows: Vec<u32>,
    /// Rows marked `no_scroll_anchor`.
    marked: Vec<u32>,
    /// The row shown 20 points down by its own `El::offset`.
    nudged: Option<u32>,
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let rows = s.rows.iter().map(|&row| {
        // A row cut off by the top anchors by what is inside it.
        let parts = [("head", 0.75), ("foot", 0.25)].map(|(part, share)| el().key(format!("{part}-{row}")).w_full().h(ROW * share));
        let el = col().key(format!("row-{row}")).w_full().children(parts);
        let el = if s.marked.contains(&row) { el.no_scroll_anchor() } else { el };
        if s.nudged == Some(row) { el.offset(0.0, 20.0) } else { el }
    });
    col().key("list").size(300.0, VIEW).scroll(ScrollSpec::default()).scroll_anchor()
        .child(col().w_full().growth(GrowthSpec::default()).children(rows))
}

/// A list of 100 rows with the top edge of its view a quarter into `row-25`.
fn window() -> Runtime<S> {
    let mut rt = Runtime::new(S { rows: (0..100).collect(), marked: Vec::new(), nudged: None }, view, (300.0, VIEW), Env::default());
    rt.frame(DT);
    rt.update(|_, tx| tx.scroll_to_instant("list", 0.0, 1010.0));
    for _ in 0..60 {
        rt.frame(DT);
    }
    assert_eq!((top_of(&rt, 25), top_of(&rt, 26)), (-10.0, 30.0));
    rt
}

fn top_of(rt: &Runtime<S>, row: u32) -> f32 {
    let key = format!("row-{row}");
    rt.elements().into_iter().find(|e| e.key.as_ref() == Some(&key)).unwrap().rect[1]
}

/// `row` stays at `at` from the change's first frame until everything settled.
#[track_caller]
fn assert_holds(rt: &mut Runtime<S>, row: u32, at: f32) {
    for frame in 0..60 {
        rt.frame(DT);
        let now = top_of(rt, row);
        assert!((now - at).abs() < 0.51, "row {row} is at {now} on frame {frame}, not {at}");
    }
}

type Move = fn(&mut Vec<u32>, u32);

fn to_the_front(rows: &mut Vec<u32>, row: u32) {
    rows.retain(|&other| other != row);
    rows.insert(0, row);
}

fn below_the_view(rows: &mut Vec<u32>, row: u32) {
    rows.retain(|&other| other != row);
    rows.insert(60, row);
}

#[test]
fn a_held_row_stays_until_the_rows_around_it_have_landed() {
    // Rows slide to where another order puts them. The held one does too, by a row's height.
    let moves: [(Move, u32); 2] = [(to_the_front, 28), (below_the_view, 3)];
    for (move_row, row) in moves {
        for again in [None, Some(4)] {
            let mut rt = window();
            rt.update(|s, _| move_row(&mut s.rows, row));
            // A change in between that moves nothing doesn't let go either.
            if let Some(frames) = again {
                for _ in 0..frames {
                    rt.frame(DT);
                    assert!((top_of(&rt, 25) + 10.0).abs() < 0.51, "row {row} moved: {}", top_of(&rt, 25));
                }
                rt.update(|_, _| {});
            }
            assert_holds(&mut rt, 25, -10.0);
            assert!((top_of(&rt, 26) - 30.0).abs() < 0.51);
        }
    }
}

#[test]
fn a_view_goes_with_the_row_it_holds_to_the_front() {
    let mut rt = window();
    rt.update(|s, _| to_the_front(&mut s.rows, 26));
    // The row cut off by the top edge is the one held, and it stays.
    assert_holds(&mut rt, 25, -10.0);

    let mut rt = window();
    rt.update(|_, tx| tx.scroll_to_instant("list", 0.0, 1000.0));
    for _ in 0..60 {
        rt.frame(DT);
    }
    rt.update(|s, _| to_the_front(&mut s.rows, 25));
    assert_holds(&mut rt, 25, 0.0);
    assert_eq!(top_of(&rt, 0), ROW, "the view went to the front");
}

#[test]
fn a_revealed_row_stays_in_view_on_its_way_to_its_place() {
    let moves: [(Move, f32); 2] = [(to_the_front, 0.0), (below_the_view, VIEW - ROW)];
    for (move_row, lands) in moves {
        let mut rt = window();
        rt.update(|s, tx| {
            move_row(&mut s.rows, 28);
            tx.scroll_into_view("row-28");
        });
        for frame in 0..60 {
            rt.frame(DT);
            let top = top_of(&rt, 28);
            assert!(top > -0.51 && top + ROW < VIEW + 0.51, "it is at {top} on frame {frame}");
        }
        assert!((top_of(&rt, 28) - lands).abs() < 0.51, "it is at {}", top_of(&rt, 28));
    }
}

#[test]
fn a_row_the_app_moves_by_its_offset_takes_no_view_along() {
    let mut rt = window();
    rt.update(|s, _| s.nudged = Some(25));
    for _ in 0..60 {
        rt.frame(DT);
    }
    // The first frame may follow it; the rest of the way it moves alone.
    assert!((top_of(&rt, 26) - 30.0).abs() < 2.0, "row 26 went to {}", top_of(&rt, 26));
    assert!((top_of(&rt, 25) - 10.0).abs() < 2.0, "row 25 went to {}", top_of(&rt, 25));
}

#[test]
fn a_view_stays_with_the_rows_a_marked_one_left() {
    // Marked by the change that moves it, the held row goes alone: the next one holds.
    let mut rt = window();
    rt.update(|s, _| {
        to_the_front(&mut s.rows, 25);
        s.marked = vec![25];
    });
    assert_holds(&mut rt, 26, 30.0);
    // The mark goes without moving anything.
    rt.update(|s, _| s.marked.clear());
    assert_holds(&mut rt, 26, 30.0);

    // So it goes with several, and with rows added above at the same time.
    let mut rt = window();
    rt.update(|s, _| {
        for row in [27, 25, 26] {
            to_the_front(&mut s.rows, row);
        }
        s.rows.splice(0..0, 200..205);
        s.marked = vec![25, 26, 27];
    });
    assert_holds(&mut rt, 28, 110.0);
}

#[test]
fn a_view_with_every_row_marked_holds_none() {
    let mut rt = window();
    rt.update(|s, _| {
        s.marked = s.rows.clone();
        s.rows.splice(0..0, 200..203);
    });
    for _ in 0..60 {
        rt.frame(DT);
    }
    assert!((top_of(&rt, 25) - (3.0 * ROW - 10.0)).abs() < 0.51, "the offset stayed, so the rows moved down");
}

#[test]
fn a_row_asked_to_keep_its_place_keeps_it_marked_or_not() {
    let mut rt = window();
    rt.update(|s, tx| {
        s.marked = vec![26];
        s.rows.splice(0..0, 200..203);
        tx.keep_on_screen("row-26");
    });
    assert_holds(&mut rt, 26, 30.0);
}
