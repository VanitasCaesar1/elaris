use super::*;
use elaris_core::bookmarks::BookmarkId;
use elaris_core::downloads::{Download, DownloadId, Request, Status};
use elaris_ui::{Env, Mods, Runtime};

fn time(state: AppState, page: &str, rows: u64, first: impl Fn(&AppState) -> String) {
    let mut window = Runtime::new(state, crate::ui::view, (1280.0, 860.0), Env::new(false, 1.0));
    for _ in 0..60 {
        window.frame(1.0 / 60.0);
    }
    let key = first(&window.state);
    window.update(move |_, tx| tx.focus(key, true));
    for (name, key) in [
        ("down", Key::Down),
        ("no-match", Key::Text("q".into())),
        ("down", Key::Down),
        ("next-match", Key::Text("l".into())),
        ("end", Key::End),
        ("no-match", Key::Text("q".into())),
    ] {
        for _ in 0..200 {
            window.frame(1.0 / 60.0);
        }
        let idle = std::time::Instant::now();
        window.frame(1.0 / 60.0);
        let idle = idle.elapsed();
        window.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        let start = std::time::Instant::now();
        window.frame(1.0 / 60.0);
        println!("LETTER {page} {rows} {name} {:?} (idle frame {idle:?})", start.elapsed());
    }
}

#[test]
fn letter_cost() {
    for rows in [500, 5_000, 20_000] {
        let mut state = AppState::new(Some("elaris://bookmarks"));
        state
            .change_bookmarks(|bookmarks| {
                for index in 0..rows {
                    let url = format!("https://example.com/{index}");
                    bookmarks.add_link(BookmarkId::BAR, &format!("Link {index}"), &url, index)?;
                }
                Ok(())
            })
            .unwrap();
        time(state, "bookmarks", rows, |state| {
            format!("bookmarks-row-{}", state.bookmarks().bar()[0].id.get())
        });
        let state = AppState::new(Some("elaris://downloads"));
        let mut last = 0;
        for index in 0..rows {
            let url = format!("https://example.com/link-{index}");
            let id = DownloadId::next().unwrap();
            last = id.get();
            state.browser.seed_download(Download {
                status: Status::Completed,
                destination: Some(format!("/tmp/link-{index}").into()),
                ..Download::pending(id, &Request::new(&url), url)
            });
        }
        time(state, "downloads", rows, move |_| format!("download-{last}"));
    }
}
