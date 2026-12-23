/// Prints why each node of one frame was not copied from the last.
#[test]
#[ignore = "profiling"]
fn screen_why() {
    let name = std::env::var("ELARIS_SCREEN_COSTS").unwrap();
    let env = elaris_ui::Env::new(false, SCALE);
    let mut runtime = elaris_ui::Runtime::new(screen(&name), crate::ui::view, SIZE, env);
    for frame in 0..WARMUP + 7 {
        drive(&name, &mut runtime, frame);
        runtime.frame(1.0 / 60.0);
    }
    elaris_ui::WHY.store(true, std::sync::atomic::Ordering::Relaxed);
    drive(&name, &mut runtime, WARMUP + 7);
    runtime.frame(1.0 / 60.0);
    elaris_ui::WHY.store(false, std::sync::atomic::Ordering::Relaxed);
}
