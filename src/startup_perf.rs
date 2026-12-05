// SPDX-License-Identifier: GPL-3.0-only

//! Opt-in startup timing. Samples stay in memory until the app exits so measurement does not add
//! filesystem work to the startup path.

use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

struct Sample {
    name: &'static str,
    start_ns: u128,
    duration_ns: Option<u128>,
}

#[derive(Default)]
struct Samples {
    names: HashSet<&'static str>,
    values: Vec<Sample>,
}

struct Recorder {
    started: Instant,
    output: Option<PathBuf>,
    samples: Mutex<Samples>,
}

static RECORDER: OnceLock<Option<Recorder>> = OnceLock::new();

fn recorder() -> Option<&'static Recorder> {
    RECORDER
        .get_or_init(|| {
            std::env::var_os("ELARIS_STARTUP_PERF")
                .filter(|value| value != "0")
                .map(|_| Recorder {
                    started: Instant::now(),
                    output: std::env::var_os("ELARIS_STARTUP_PERF_FILE").map(PathBuf::from),
                    samples: Mutex::default(),
                })
        })
        .as_ref()
}

/// Enables recording before application construction begins.
pub(crate) fn start() {
    mark_once("rust_main");
}

pub(crate) fn mark_once(name: &'static str) {
    let Some(recorder) = recorder() else {
        return;
    };
    let mut samples = recorder
        .samples
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if samples.names.insert(name) {
        samples.values.push(Sample {
            name,
            start_ns: recorder.started.elapsed().as_nanos(),
            duration_ns: None,
        });
    }
}

pub(crate) fn measure_once<T>(name: &'static str, action: impl FnOnce() -> T) -> T {
    let Some(recorder) = recorder() else {
        return action();
    };
    let started = Instant::now();
    let start_ns = recorder.started.elapsed().as_nanos();
    let sample = {
        let mut samples = recorder
            .samples
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        samples.names.insert(name)
    };
    let result = action();
    if sample {
        recorder
            .samples
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .values
            .push(Sample {
                name,
                start_ns,
                duration_ns: Some(started.elapsed().as_nanos()),
            });
    }
    result
}

/// Writes the completed trace after the startup measurements are over.
pub(crate) fn write_report() {
    let Some(recorder) = recorder() else {
        return;
    };
    let samples = recorder
        .samples
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut output: Box<dyn Write> = match &recorder.output {
        Some(path) => match fs::File::create(path) {
            Ok(file) => Box::new(file),
            Err(error) => {
                eprintln!("Elaris: cannot write startup timings: {error}");
                return;
            }
        },
        None => Box::new(std::io::stderr()),
    };
    if writeln!(output, "event,start_ms,duration_ms").is_err() {
        return;
    }
    for sample in &samples.values {
        let start_ms = sample.start_ns as f64 / 1_000_000.0;
        match sample.duration_ns {
            Some(duration_ns) => {
                let duration_ms = duration_ns as f64 / 1_000_000.0;
                let _ = writeln!(output, "{},{start_ms:.3},{duration_ms:.3}", sample.name);
            }
            None => {
                let _ = writeln!(output, "{},{start_ms:.3},", sample.name);
            }
        }
    }
}
