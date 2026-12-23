
/// The CPU side of one screen's frames, for a profiler that counts only while `measured` runs.
#[test]
#[ignore = "profiling"]
fn screen_cpu() {
    let name = std::env::var("ELARIS_SCREEN_COSTS").unwrap();
    let frames = std::env::var("ELARIS_SCREEN_FRAMES").map_or(40, |n| n.parse().unwrap());
    let env = elaris_ui::Env::new(false, SCALE);
    let mut runtime = elaris_ui::Runtime::new(screen(&name), crate::ui::view, SIZE, env);
    for frame in 0..WARMUP {
        drive(&name, &mut runtime, frame);
        runtime.frame(1.0 / 60.0);
    }
    let start = std::time::Instant::now();
    for frame in WARMUP..WARMUP + frames {
        measured(&name, &mut runtime, frame);
    }
    println!("CPU {name} {frames} frames {:?} each", start.elapsed() / frames as u32);
}

#[inline(never)]
fn measured(name: &str, runtime: &mut elaris_ui::Runtime<AppState>, frame: usize) {
    drive(name, runtime, frame);
    runtime.frame(1.0 / 60.0);
}
