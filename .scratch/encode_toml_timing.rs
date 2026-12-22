// Paste inside `mod tests` in crates/elaris-core/src/bookmarks.rs (it uses the module's
// `use super::*`). The same text works on origin/main and on perf/bookmark-encoding. Run each
// version with:
//
//   cargo test --release -p elaris-core encode_toml_timing -- --ignored --nocapture
//
// Do not commit it.

#[test]
#[ignore = "manual encoding timing, run with --nocapture"]
fn encode_toml_timing() {
    let mut bookmarks = Bookmarks::default();
    let pixels: Vec<u8> = (0..32 * 32 * 4).map(|at| (at % 256) as u8).collect();
    let icon = Favicon::new(32, 32, &pixels).unwrap();
    for index in 0..1_000 {
        let url = format!("https://example.com/articles/{index}");
        bookmarks
            .add_link(BookmarkId::BAR, &format!("Article {index}"), &url, 0)
            .unwrap();
        assert!(bookmarks.fill_details(&url, None, Some(&icon)));
    }
    // The icons must be in the text, or this would time something else.
    assert!(bookmarks.encode_toml().len() > 1_000 * pixels.len() * 2);
    let mut samples = Vec::new();
    for _ in 0..101 {
        let start = std::time::Instant::now();
        std::hint::black_box(std::hint::black_box(&bookmarks).encode_toml());
        samples.push(start.elapsed());
    }
    samples.sort_unstable();
    eprintln!(
        "encode_toml 1000 links: median {:?} p95 {:?}",
        samples[50], samples[95]
    );
}
