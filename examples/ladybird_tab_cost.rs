//! Opens tabs with and without content-blocking rules and reports how long each page takes to load
//! and what its processes hold. See benchmarks/tab-cost.md.

use elaris::ladybird::{Event, Ladybird};
use std::cell::Cell;
use std::ffi::CString;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let mut next = |name: &'static str| args.next().ok_or(name);
    let resources = PathBuf::from(next("missing Ladybird resource directory")?);
    let profile = PathBuf::from(next("missing empty profile directory")?);
    let page = PathBuf::from(next("missing local HTML page with a title")?).canonicalize()?;
    let tabs: usize = next("missing tab count")?.to_string_lossy().parse()?;
    let mut rules = String::new();
    for list in args {
        rules.push_str(&std::fs::read_to_string(list)?);
        rules.push('\n');
    }
    println!("{} rules, {} bytes", rules.lines().count(), rules.len());
    let rules = CString::new(rules)?;

    std::fs::create_dir_all(&profile)?;
    let loaded = Rc::new(Cell::new(0));
    let seen = Rc::clone(&loaded);
    let mut browser = Ladybird::new(
        Some(&resources),
        &profile.canonicalize()?,
        move |_, event| {
            if matches!(event, Event::Title(title) if !title.is_empty() && !title.starts_with("file:"))
            {
                seen.set(seen.get() + 1);
            }
        },
    )?;
    let mut views = Vec::new();
    let mut times = Vec::new();
    for index in 0..tabs {
        let start = Instant::now();
        let mut view = browser.create_view(index as u64 + 1, 60.0)?;
        if !rules.is_empty() {
            view.set_shields(true, &[], Some(&rules))?;
        }
        view.resize(1280, 720, 2.0)?;
        view.load(&format!("file://{}?{index}", page.display()))?;
        while loaded.get() <= index {
            browser.pump()?;
            if start.elapsed() > Duration::from_secs(60) {
                return Err("timed out waiting for a page title".into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        times.push(start.elapsed());
        views.push(view);
    }
    let settle = Instant::now();
    while settle.elapsed() < Duration::from_secs(4) {
        browser.pump()?;
        std::thread::sleep(Duration::from_millis(5));
    }
    times.sort_unstable();
    println!("load median {:?}, fastest {:?}", times[tabs / 2], times[0]);
    println!("pid {}", std::process::id());
    let processes = Command::new("ps")
        .args(["-axo", "pid=,ppid=,rss=,time=,comm="])
        .output()?;
    for line in String::from_utf8_lossy(&processes.stdout).lines() {
        if line.split_whitespace().nth(1) == Some(&std::process::id().to_string()) {
            println!("{line}");
        }
    }
    if std::env::var_os("ELARIS_TAB_COST_HOLD").is_some() {
        println!("holding");
        std::io::stdin().read_line(&mut String::new())?;
    }
    Ok(())
}
