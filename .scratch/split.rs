
/// The first frames of opening and of closing a tab, apart. With ELARIS_PERF_CTL, `perf` samples only the
/// ones `ELARIS_PART` names.
#[test]
#[ignore = "scratch"]
fn open_split() {
    use std::io::Write;
    let set = |name: &str| std::env::var(name).ok();
    let name = set("ELARIS_SCREEN_COSTS").unwrap();
    let rounds: usize = set("ELARIS_ROUNDS").map_or(60, |n| n.parse().unwrap());
    let part = set("ELARIS_PART").map(|p| p.parse::<usize>().unwrap());
    let mut ctl = set("ELARIS_PERF_CTL").map(|p| std::fs::OpenOptions::new().write(true).open(p).unwrap());
    let mut stage = Stage::new(&name, false, 2.0);
    for _ in 0..WARMUP { stage.frame(|_| {}); }
    let mut firsts = [Vec::new(), Vec::new()];
    let mut seconds = [Vec::new(), Vec::new()];
    let mut rest = [Vec::new(), Vec::new()];
    for round in 0..rounds + 6 {
        let back = round % 2;
        let on = part == Some(back) && round >= 6;
        if on && let Some(ctl) = &mut ctl { ctl.write_all(b"enable\n").unwrap(); std::thread::sleep(std::time::Duration::from_micros(300)); }
        let (first, mut more) = stage.frame(|runtime| runtime.update(|state, _| act(&name, state, round)));
        if on && let Some(ctl) = &mut ctl { ctl.write_all(b"disable\n").unwrap(); std::thread::sleep(std::time::Duration::from_micros(300)); }
        let mut times = Vec::new();
        while more && times.len() < 180 {
            let (sample, again) = stage.frame(|_| {});
            times.push(sample.time);
            more = again;
        }
        if round < 6 { continue; }
        firsts[back].push(first.time);
        seconds[back].push(times.first().copied().unwrap_or(0.0));
        rest[back].push(times.iter().skip(1).sum::<f64>() / times.len().max(2) as f64);
    }
    let mid = |v: &mut Vec<f64>| { v.sort_by(f64::total_cmp); v[v.len() / 2] };
    for back in 0..2 {
        println!("SPLIT {name} {} first {:.0} second {:.0} rest {:.0}", ["there", "back"][back], mid(&mut firsts[back]), mid(&mut seconds[back]), mid(&mut rest[back]));
    }
}
