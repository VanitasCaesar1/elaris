//! Scratch probe: a page drawn from by copies alone is not taken for an idle one.

use super::*;

#[test]
fn probe_a_held_page_is_not_started_over() {
    let mut atlas = ImageAtlas::default();
    let [a, b] = [[10, 20, 30, 255], [40, 50, 60, 255]].map(|c: [u8; 4]| {
        let image = Pixels::new();
        image.set(1000, 1000, c.repeat(1000 * 1000));
        image
    });
    let (placed, _, held) = atlas.place_at_filtered_held(&a, [1000.0; 2], Some(0.0), ImageFilter::Linear).unwrap();
    let held = held.expect("still image yields Held");
    atlas.end_frame();
    for _ in 0..2 {
        assert!(atlas.hold_all(&[held]));
        atlas.end_frame();
    }
    assert!(atlas.hold_all(&[held]));
    let other = atlas.place(&b, [1000.0; 2]).unwrap();
    assert_ne!(other.page, placed.page, "the page still shows the held image");
    assert!(atlas.can_hold(&held));
}
