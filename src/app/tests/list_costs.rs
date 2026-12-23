use super::*;
use elaris_core::bookmarks::BookmarkId;
use elaris_ui::{Env, Mods, Runtime};
use std::time::{Duration, Instant};

fn frame(window: &mut Runtime<AppState>) -> Duration {
    let start = Instant::now();
    window.frame(1.0 / 60.0);
    start.elapsed()
}

fn show(what: &str, mut samples: Vec<Duration>) {
    samples.sort();
    let ms = |time: Duration| time.as_secs_f64() * 1e3;
    let (middle, worst) = (samples[samples.len() / 2], samples[samples.len() - 1]);
    println!("LIST {what} median {:.3} worst {:.3}", ms(middle), ms(worst));
}

fn scroll(window: &mut Runtime<AppState>, up: bool) -> Vec<Duration> {
    window.pointer_move(700.0, 500.0);
    (0..90)
        .map(|_| {
            window.wheel(700.0, 500.0, if up { 9.0 } else { -9.0 });
            frame(window)
        })
        .collect()
}

#[test]
fn list_costs() {
    for rows in [500u64, 5_000, 20_000] {
        for nested in [false, true] {
            let mut state = AppState::new(Some("elaris://bookmarks"));
            state
                .change_bookmarks(|bookmarks| {
                    let mut folder = BookmarkId::BAR;
                    for index in 0..rows {
                        if nested && index % 100 == 0 {
                            let outer = bookmarks.add_folder(BookmarkId::BAR, "Outer", 0)?;
                            folder = bookmarks.add_folder(outer, "Inner", 0)?;
                        }
                        let url = format!("https://example.com/{index}");
                        bookmarks.add_link(folder, &format!("Link {index}"), &url, index)?;
                    }
                    Ok(())
                })
                .unwrap();
            let env = Env::new(false, 1.0);
            let mut window = Runtime::new(state, crate::ui::view, (1280.0, 860.0), env);
            window.on_key = Some(crate::shortcuts::on_key);
            for _ in 0..90 {
                frame(&mut window);
            }
            let name = if nested { "found" } else { "listed" };
            let redraw = |window: &mut Runtime<AppState>| {
                (0..30)
                    .map(|_| {
                        window.update(|_, _| {});
                        frame(window)
                    })
                    .collect()
            };
            if nested {
                let mut typed = Vec::new();
                for text in ["e", "ex", "exa", "exam", "examp", "exampl", "example"] {
                    window.update(move |state, _| state.bookmarks.page.search.replace_text(text));
                    typed.push(frame(&mut window));
                    for _ in 0..20 {
                        frame(&mut window);
                    }
                }
                show(&format!("{name} {rows} type"), typed);
            } else {
                let first = window.state.bookmarks().bar()[0].id.get();
                window.update(move |_, tx| tx.focus(format!("bookmarks-row-{first}"), true));
                for _ in 0..90 {
                    frame(&mut window);
                }
                for letter in ["q", "l"] {
                    window.key(KeyEvent {
                        key: Key::Text(letter.into()),
                        mods: Mods::default(),
                    });
                    show(&format!("{name} {rows} letter-{letter}"), vec![frame(&mut window)]);
                    for _ in 0..90 {
                        frame(&mut window);
                    }
                }
            }
            show(&format!("{name} {rows} redraw"), redraw(&mut window));
            show(&format!("{name} {rows} scroll"), scroll(&mut window, false));
            window.update(|_, tx| tx.scroll_to_instant(crate::ui::BOOKMARKS_SCROLL, 0.0, 1.0e7));
            for _ in 0..90 {
                frame(&mut window);
            }
            show(&format!("{name} {rows} redraw-at-end"), redraw(&mut window));
            show(&format!("{name} {rows} scroll-at-end"), scroll(&mut window, true));
            show(
                &format!("{name} {rows} rename"),
                (0..5)
                    .map(|n| {
                        window.update(move |state, _| {
                            let id = state.bookmarks().links().next().unwrap().id;
                            state.change_bookmarks(|b| b.edit(id, &format!("Name {n}"), None));
                        });
                        frame(&mut window)
                    })
                    .collect(),
            );
        }
    }
}
