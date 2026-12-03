//! Bounded, opt-in runtime frame diagnostics for native windows.
//!
//! The recorder keeps value-only snapshots: 600 records per window, at most 16 windows. Each
//! history reserves `600 * size_of::<Option<FrameRecord>>()` bytes once; frame insertion does not
//! allocate. The exact reserved ring-buffer byte count is available through
//! [`frame_record_size_bytes`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use super::live_log::{self, Frame};

/// Number of most recent drawn frames retained for each window.
pub const FRAME_CAPACITY: usize = 600;
/// Maximum windows whose histories are retained by one app recorder.
pub const WINDOW_CAPACITY: usize = 16;
const PERCENTILES: [f64; 2] = [0.95, 0.99];

/// Stable numeric identity for a window within one recorder's lifetime.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(u64);

impl WindowId {
    /// This identifier's numeric value. It contains no window title or browser data.
    pub fn value(self) -> u64 { self.0 }
}

/// Sequence number for one drawn frame within a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FrameId(u64);

impl FrameId {
    /// This frame's sequence number within its window.
    pub fn value(self) -> u64 { self.0 }

    pub(crate) fn from_value(value: u64) -> Self { Self(value) }
}

/// Nanoseconds on the process's monotonic clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FrameTimestamp(u64);

impl FrameTimestamp {
    /// Nanoseconds since the monotonic clock's platform-defined origin.
    pub fn as_nanos(self) -> u64 { self.0 }

    fn from_instant(at: crate::time::Instant) -> Self {
        let now = crate::time::now();
        let wall = crate::frame::host_clock::now_ns();
        let delta = if at >= now { at.duration_since(now) } else { now.duration_since(at) };
        let delta_ns = delta.as_nanos().min(u128::from(u64::MAX)) as u64;
        Self(if at >= now { wall.saturating_add(delta_ns) } else { wall.saturating_sub(delta_ns) })
    }
}

/// Wall and UI-thread CPU time for one measured pipeline stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct StageTiming {
    /// Monotonic wall time inside the stage.
    pub wall: Duration,
    /// Time spent executing on the UI thread, when the platform CPU clock is available.
    pub cpu: Option<Duration>,
}

/// Timings for the existing Elaris UI runtime phases.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct PipelineTimings {
    /// App view function.
    pub view: Option<StageTiming>,
    /// Tree commit, including nested view and layout work.
    pub commit: Option<StageTiming>,
    /// Layout, including nested text measurement.
    pub layout: Option<StageTiming>,
    /// Text shaping.
    pub text: Option<StageTiming>,
    /// Paint and scene/instance construction.
    pub paint: Option<StageTiming>,
    /// Apply committed layout, scroll, focus and motion state.
    pub apply: Option<StageTiming>,
    /// Animation update has no independent timer yet.
    pub animation_update: Option<StageTiming>,
}

/// CPU and wall intervals around the framework's frame work.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct CpuFrameTimings {
    /// Entry to completed CPU presentation path. This is wall time, not GPU execution time.
    pub total_wall: Option<Duration>,
    /// UI-thread CPU time over the same interval, when supported.
    pub total_cpu: Option<Duration>,
    /// Timer prebuild before drawable acquisition.
    pub prebuild: Option<Duration>,
    /// Drawable acquisition wall interval.
    pub acquire: Option<Duration>,
    /// Runtime update and build interval.
    pub update: Option<Duration>,
    /// Upload and rendering resource preparation.
    pub render_prepare: Option<Duration>,
    /// CPU encoding interval.
    pub encode: Option<Duration>,
    /// CPU submission interval up to the queue submission boundary; not GPU execution time.
    pub gpu_submit: Option<Duration>,
    /// CPU presentation and post-present path interval.
    pub present_path: Option<Duration>,
    /// Interval between drawn frame starts. Intentional idle time is not a missed frame.
    pub frame_interval: Option<Duration>,
}

/// Counters the UI runtime already exposes at the end of a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RenderingCounters {
    /// Nodes in the runtime tree.
    pub nodes: u32,
    /// Text runs shaped in the runtime.
    pub shaped: u32,
    /// Render instances in the prepared scene.
    pub instances: u32,
    /// Whether the runtime reported an active animation.
    pub animating: bool,
}

/// Frame target and presentation timestamps, where platform feedback exists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct PresentationInfo {
    /// Requested display-link target, when one paced this frame.
    pub target: Option<FrameTimestamp>,
    /// Completion of the CPU present path, not the display scanout timestamp.
    pub cpu_completed: Option<FrameTimestamp>,
    /// Actual display presentation feedback, when the platform reports it.
    pub presented: Option<FrameTimestamp>,
    /// `Some(true)` only when actual presentation feedback is at least one refresh interval late.
    pub missed_deadline: Option<bool>,
}

/// One immutable-value record for a successfully drawn frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct FrameRecord {
    /// Window this record belongs to.
    pub window_id: WindowId,
    /// Per-window frame sequence.
    pub frame_id: FrameId,
    /// Monotonic time at frame entry.
    pub started: FrameTimestamp,
    /// Monotonic time at the end of the CPU presentation path.
    pub completed: FrameTimestamp,
    /// CPU and wall intervals.
    pub timings: CpuFrameTimings,
    /// Existing runtime pipeline phases.
    pub stages: PipelineTimings,
    /// Available rendering counters.
    pub counters: RenderingCounters,
    /// Refresh interval for the window's display, when the platform reports its rate.
    pub refresh_interval: Option<Duration>,
    /// Requested and actual presentation data.
    pub presentation: PresentationInfo,
    /// Whether total CPU time alone exceeded one refresh interval. This does not imply a missed
    /// display deadline; only actual presentation feedback can set that field.
    pub cpu_over_budget: Option<bool>,
}

/// Metrics for which the recorder can calculate rolling statistics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Metric {
    TotalWall,
    TotalCpu,
    FrameInterval,
    Update,
    Acquire,
    View,
    ViewCpu,
    Commit,
    CommitCpu,
    Layout,
    LayoutCpu,
    Text,
    TextCpu,
    Paint,
    PaintCpu,
    Apply,
    ApplyCpu,
    RenderPrepare,
    Encode,
    GpuSubmit,
    PresentPath,
}

impl Metric {
    fn name(self) -> &'static str {
        match self {
            Self::TotalWall => "total_ms",
            Self::TotalCpu => "cpu_ms",
            Self::FrameInterval => "frame_interval_ms",
            Self::Update => "update_ms",
            Self::Acquire => "acquire_ms",
            Self::View => "view_ms",
            Self::ViewCpu => "view_cpu_ms",
            Self::Commit => "commit_ms",
            Self::CommitCpu => "commit_cpu_ms",
            Self::Layout => "layout_ms",
            Self::LayoutCpu => "layout_cpu_ms",
            Self::Text => "text_ms",
            Self::TextCpu => "text_cpu_ms",
            Self::Paint => "paint_ms",
            Self::PaintCpu => "paint_cpu_ms",
            Self::Apply => "apply_ms",
            Self::ApplyCpu => "apply_cpu_ms",
            Self::RenderPrepare => "render_prepare_ms",
            Self::Encode => "encode_ms",
            Self::GpuSubmit => "submit_ms",
            Self::PresentPath => "present_ms",
        }
    }

    fn value(self, frame: &FrameRecord) -> Option<f64> {
        let duration = match self {
            Self::TotalWall => frame.timings.total_wall,
            Self::TotalCpu => frame.timings.total_cpu,
            Self::FrameInterval => frame.timings.frame_interval,
            Self::Update => frame.timings.update,
            Self::Acquire => frame.timings.acquire,
            Self::View => frame.stages.view.map(|stage| stage.wall),
            Self::ViewCpu => frame.stages.view.and_then(|stage| stage.cpu),
            Self::Commit => frame.stages.commit.map(|stage| stage.wall),
            Self::CommitCpu => frame.stages.commit.and_then(|stage| stage.cpu),
            Self::Layout => frame.stages.layout.map(|stage| stage.wall),
            Self::LayoutCpu => frame.stages.layout.and_then(|stage| stage.cpu),
            Self::Text => frame.stages.text.map(|stage| stage.wall),
            Self::TextCpu => frame.stages.text.and_then(|stage| stage.cpu),
            Self::Paint => frame.stages.paint.map(|stage| stage.wall),
            Self::PaintCpu => frame.stages.paint.and_then(|stage| stage.cpu),
            Self::Apply => frame.stages.apply.map(|stage| stage.wall),
            Self::ApplyCpu => frame.stages.apply.and_then(|stage| stage.cpu),
            Self::RenderPrepare => frame.timings.render_prepare,
            Self::Encode => frame.timings.encode,
            Self::GpuSubmit => frame.timings.gpu_submit,
            Self::PresentPath => frame.timings.present_path,
        }?;
        Some(duration.as_secs_f64() * 1000.0)
    }
}

/// Distribution over recent available samples. Values are milliseconds; p95/p99 use nearest rank.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct MetricStatistics {
    pub metric: Metric,
    pub sample_count: usize,
    pub mean_ms: Option<f64>,
    pub median_ms: Option<f64>,
    pub minimum_ms: Option<f64>,
    pub maximum_ms: Option<f64>,
    /// Nearest-rank percentile: sorted sample at `ceil(q * n) - 1`.
    pub p95_ms: Option<f64>,
    /// Nearest-rank percentile: sorted sample at `ceil(q * n) - 1`.
    pub p99_ms: Option<f64>,
}

/// Recent frames and statistics for one window.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct WindowSnapshot {
    pub window_id: WindowId,
    pub frames: Vec<FrameRecord>,
    pub statistics: Vec<MetricStatistics>,
    /// Reserved bytes for this window's fixed-capacity frame slots.
    pub retained_frame_bytes: usize,
}

/// Consistent snapshot of every tracked window.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct PerformanceSnapshot {
    pub windows: Vec<WindowSnapshot>,
    /// Reserved bytes occupied by the frame slots across all tracked windows.
    pub retained_frame_bytes: usize,
}

#[derive(Default)]
struct WindowHistory {
    slots: Vec<Option<FrameRecord>>,
    next_slot: usize,
    len: usize,
    last_started: Option<FrameTimestamp>,
    last_used: u64,
}

impl WindowHistory {
    fn new() -> Self {
        Self { slots: (0..FRAME_CAPACITY).map(|_| None).collect(), ..Self::default() }
    }

    fn push(&mut self, mut frame: FrameRecord) {
        frame.timings.frame_interval = self.last_started.map(|previous| {
            Duration::from_nanos(frame.started.0.saturating_sub(previous.0))
        });
        self.last_started = Some(frame.started);
        self.slots[self.next_slot] = Some(frame);
        self.next_slot = (self.next_slot + 1) % FRAME_CAPACITY;
        self.len = (self.len + 1).min(FRAME_CAPACITY);
    }

    fn frames(&self) -> Vec<FrameRecord> {
        let start = (self.next_slot + FRAME_CAPACITY - self.len) % FRAME_CAPACITY;
        (0..self.len)
            .filter_map(|offset| self.slots[(start + offset) % FRAME_CAPACITY])
            .collect()
    }

    fn update_presentation(&mut self, id: FrameId, presented: Option<FrameTimestamp>) {
        if let Some(frame) = self.slots.iter_mut().flatten().find(|frame| frame.frame_id == id) {
            frame.presentation.presented = presented;
            frame.presentation.missed_deadline = match (presented, frame.presentation.target, frame.refresh_interval) {
                (Some(at), Some(target), Some(interval)) => {
                    Some(at.0.saturating_sub(target.0) >= interval.as_nanos().min(u128::from(u64::MAX)) as u64)
                }
                _ => None,
            };
        }
    }
}

#[derive(Default)]
struct RecorderState {
    active_windows: HashMap<String, WindowId>,
    histories: HashMap<WindowId, WindowHistory>,
    next_window_id: u64,
    tick: u64,
}

/// Runtime controls and read-only snapshots for an app's bounded frame recorder.
///
/// Recording starts disabled unless `RUNE_PERF_CAPTURE` is set. It stores no UI elements, GPU
/// resources, browser state, or textual window names in exported records.
pub struct PerformanceRecorder {
    enabled: AtomicBool,
    paused: AtomicBool,
    capture_written: AtomicBool,
    state: Mutex<RecorderState>,
    capture_path: Option<PathBuf>,
}

impl Default for PerformanceRecorder {
    fn default() -> Self {
        let capture_path = std::env::var_os("RUNE_PERF_CAPTURE").map(PathBuf::from);
        Self {
            enabled: AtomicBool::new(capture_path.is_some()),
            paused: AtomicBool::new(false),
            capture_written: AtomicBool::new(false),
            state: Mutex::default(),
            capture_path,
        }
    }
}

impl PerformanceRecorder {
    /// Enable capture. Existing retained records remain available.
    pub fn enable(&self) { self.enabled.store(true, Ordering::Release); }

    /// Whether capture is enabled, including while capture is paused.
    pub fn is_enabled(&self) -> bool { self.enabled.load(Ordering::Acquire) }

    /// Disable capture. Existing retained records remain available.
    pub fn disable(&self) { self.enabled.store(false, Ordering::Release); }

    /// Pause capture without clearing existing records.
    pub fn pause(&self) { self.paused.store(true, Ordering::Release); }

    /// Whether capture is paused. A paused recorder remains enabled.
    pub fn is_paused(&self) -> bool { self.paused.load(Ordering::Acquire) }

    /// Resume capture if it is enabled.
    pub fn resume(&self) { self.paused.store(false, Ordering::Release); }

    /// Whether new frames are currently recorded.
    pub fn is_recording(&self) -> bool {
        self.enabled.load(Ordering::Acquire) && !self.paused.load(Ordering::Acquire)
    }

    /// Clear all retained window histories.
    pub fn clear(&self) {
        let mut state = self.state.lock().expect("performance recorder lock poisoned");
        state.active_windows.clear();
        state.histories.clear();
    }

    /// Copy a consistent snapshot of every window and calculate statistics on the caller's thread.
    pub fn snapshot(&self) -> PerformanceSnapshot {
        let mut windows = {
            let state = self.state.lock().expect("performance recorder lock poisoned");
            state.histories.iter().map(|(&window_id, history)| (window_id, history.frames())).collect::<Vec<_>>()
        };
        windows.sort_by_key(|(window_id, _)| *window_id);
        let windows: Vec<_> = windows.into_iter().map(|(window_id, frames)| {
            let statistics: Vec<_> = [
                Metric::TotalWall, Metric::TotalCpu, Metric::FrameInterval, Metric::Update,
                Metric::Acquire, Metric::View, Metric::ViewCpu, Metric::Commit, Metric::CommitCpu,
                Metric::Layout, Metric::LayoutCpu, Metric::Text, Metric::TextCpu,
                Metric::Paint, Metric::PaintCpu, Metric::Apply, Metric::ApplyCpu, Metric::RenderPrepare,
                Metric::Encode, Metric::GpuSubmit, Metric::PresentPath,
            ].into_iter().map(|metric| statistics_for(metric, &frames)).collect();
            WindowSnapshot {
                window_id,
                retained_frame_bytes: std::mem::size_of::<Option<FrameRecord>>() * FRAME_CAPACITY,
                frames,
                statistics,
            }
        }).collect();
        let retained_frame_bytes = windows.iter().map(|window| window.retained_frame_bytes).sum();
        PerformanceSnapshot { windows, retained_frame_bytes }
    }

    /// Copy up to `limit` most recent records for a window, oldest first.
    pub fn recent_frames(&self, window_id: WindowId, limit: usize) -> Vec<FrameRecord> {
        let state = self.state.lock().expect("performance recorder lock poisoned");
        state.histories.get(&window_id).map_or_else(Vec::new, |history| {
            let mut frames = history.frames();
            if frames.len() > limit { frames.drain(..frames.len() - limit); }
            frames
        })
    }

    /// Write one privacy-filtered schema version 1 capture to disk.
    pub fn write_capture(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        let capture = capture_json(&self.snapshot());
        let mut bytes = serde_json::to_vec_pretty(&capture).map_err(std::io::Error::other)?;
        bytes.push(b'\n');
        std::fs::write(path, bytes)
    }

    /// Export an environment-configured capture at orderly shutdown, before the host's fast exit.
    pub(crate) fn write_configured_capture(&self) -> std::io::Result<()> {
        let Some(path) = self.capture_path.as_ref() else { return Ok(()) };
        if self.capture_written.swap(true, Ordering::AcqRel) { return Ok(()) }
        if let Err(error) = self.write_capture(path) {
            self.capture_written.store(false, Ordering::Release);
            return Err(error);
        }
        Ok(())
    }

    pub(crate) fn record_frame(
        &self,
        window_key: &str,
        frame_id: FrameId,
        frame: &Frame,
        present_returned: Option<live_log::Stamp>,
        target: Option<crate::time::Instant>,
        refresh_hz: Option<f64>,
    ) {
        if !self.is_recording() { return; }
        let record = frame_record(frame_id, frame, present_returned, target, refresh_hz);
        let mut state = self.state.lock().expect("performance recorder lock poisoned");
        if !self.is_recording() { return; }
        let window_id = if let Some(id) = state.active_windows.get(window_key) {
            *id
        } else {
            if state.histories.len() == WINDOW_CAPACITY
                && let Some(oldest) = state.histories.iter().min_by_key(|(_, history)| history.last_used).map(|(&id, _)| id)
            {
                state.histories.remove(&oldest);
                state.active_windows.retain(|_, id| *id != oldest);
            }
            state.next_window_id = state.next_window_id.saturating_add(1);
            let id = WindowId(state.next_window_id);
            state.active_windows.insert(window_key.to_owned(), id);
            state.histories.insert(id, WindowHistory::new());
            id
        };
        state.tick = state.tick.saturating_add(1);
        let tick = state.tick;
        if let Some(history) = state.histories.get_mut(&window_id) {
            history.last_used = tick;
            history.push(FrameRecord { window_id, ..record });
        }
    }

    pub(crate) fn record_presentation(&self, window_key: &str, frame_id: u64, presented: Option<crate::time::Instant>) {
        let presented = presented.map(FrameTimestamp::from_instant);
        let mut state = self.state.lock().expect("performance recorder lock poisoned");
        let Some(&window_id) = state.active_windows.get(window_key) else { return };
        // Presentation feedback is asynchronous. Mutate under the same lock used by snapshots so
        // readers observe either the old record or the complete updated presentation fields.
        if let Some(history) = state.histories.get_mut(&window_id) {
            history.update_presentation(FrameId(frame_id), presented);
        }
    }

    pub(crate) fn close_window(&self, window_key: &str) {
        let mut state = self.state.lock().expect("performance recorder lock poisoned");
        state.active_windows.remove(window_key);
    }
}

impl Drop for PerformanceRecorder {
    fn drop(&mut self) {
        if let Err(error) = self.write_configured_capture() {
            let Some(path) = self.capture_path.as_ref() else { return };
            eprintln!("rune: RUNE_PERF_CAPTURE {}: {error}", path.display());
        }
    }
}

fn frame_record(
    frame_id: FrameId,
    frame: &Frame,
    present_returned: Option<live_log::Stamp>,
    target: Option<crate::time::Instant>,
    refresh_hz: Option<f64>,
) -> FrameRecord {
    let ms = |value: f64| Duration::from_nanos((value.max(0.0) * 1_000_000.0).round() as u64);
    let delta = |a: live_log::Stamp, b: live_log::Stamp| Duration::from_nanos(b.wall.saturating_sub(a.wall));
    let cpu = |a: live_log::Stamp, b: live_log::Stamp| a.cpu.zip(b.cpu).and_then(|(a, b)| a.delta_ns(b)).map(|ns| Duration::from_nanos(ns.max(0.0).round() as u64));
    let total_cpu = cpu(frame.entry, frame.presented);
    let phase = |index: usize| StageTiming {
        wall: ms(frame.phases[index]),
        cpu: total_cpu.map(|_| ms(frame.phases[crate::frame::profile::PHASES + index])),
    };
    let refresh_interval = refresh_hz
        .filter(|hz| hz.is_finite() && *hz > 0.0)
        .and_then(|hz| Duration::try_from_secs_f64(1.0 / hz).ok());
    let started = FrameTimestamp(frame.entry.wall);
    let completed = FrameTimestamp(frame.presented.wall);
    let cpu_over_budget = total_cpu.zip(refresh_interval).map(|(cpu, interval)| cpu > interval);
    FrameRecord {
        window_id: WindowId(0),
        frame_id,
        started,
        completed,
        timings: CpuFrameTimings {
            total_wall: Some(delta(frame.entry, frame.presented)),
            total_cpu,
            prebuild: Some(delta(frame.entry, frame.start)),
            acquire: Some(delta(frame.start, frame.acquired)),
            update: Some(delta(frame.acquired, frame.built)),
            render_prepare: Some(delta(frame.built, frame.uploaded)),
            encode: Some(delta(frame.uploaded, frame.encoded)),
            gpu_submit: Some(delta(frame.encoded, frame.submitted)),
            present_path: present_returned.map(|returned| delta(frame.submitted, returned)),
            frame_interval: None,
        },
        stages: PipelineTimings {
            view: Some(phase(0)), commit: Some(phase(1)), layout: Some(phase(2)), text: Some(phase(3)),
            paint: Some(phase(4)), apply: Some(phase(5)), animation_update: None,
        },
        counters: RenderingCounters {
            nodes: u32::try_from(frame.nodes).unwrap_or(u32::MAX),
            shaped: frame.shaped,
            instances: u32::try_from(frame.instances).unwrap_or(u32::MAX),
            animating: frame.animating,
        },
        refresh_interval,
        presentation: PresentationInfo {
            target: target.map(FrameTimestamp::from_instant),
            cpu_completed: present_returned.map(|returned| FrameTimestamp(returned.wall)),
            presented: None,
            missed_deadline: None,
        },
        cpu_over_budget,
    }
}

fn statistics_for(metric: Metric, frames: &[FrameRecord]) -> MetricStatistics {
    let mut values: Vec<f64> = frames.iter().filter_map(|frame| metric.value(frame)).collect();
    if values.is_empty() {
        return MetricStatistics {
            metric,
            sample_count: 0,
            mean_ms: None,
            median_ms: None,
            minimum_ms: None,
            maximum_ms: None,
            p95_ms: None,
            p99_ms: None,
        };
    }
    values.sort_by(f64::total_cmp);
    let n = values.len();
    let percentile = |q: f64| values[((q * n as f64).ceil() as usize).saturating_sub(1).min(n - 1)];
    let median = if n.is_multiple_of(2) { (values[n / 2 - 1] + values[n / 2]) / 2.0 } else { values[n / 2] };
    MetricStatistics {
        metric,
        sample_count: n,
        mean_ms: Some(values.iter().sum::<f64>() / n as f64),
        median_ms: Some(median),
        minimum_ms: Some(values[0]),
        maximum_ms: Some(values[n - 1]),
        p95_ms: Some(percentile(PERCENTILES[0])),
        p99_ms: Some(percentile(PERCENTILES[1])),
    }
}

fn capture_json(snapshot: &PerformanceSnapshot) -> serde_json::Value {
    let mut frames: Vec<_> = snapshot.windows.iter().flat_map(|window| window.frames.iter().map(|frame| {
        let ns = |duration: Option<Duration>| duration.map(|duration| duration.as_nanos().min(u128::from(u64::MAX)) as u64);
        serde_json::json!({
            "window_id": frame.window_id.value(), "frame_id": frame.frame_id.value(),
            "t": frame.started.as_nanos(), "total": ns(frame.timings.total_wall), "cpu": ns(frame.timings.total_cpu),
            "prebuild": ns(frame.timings.prebuild), "acquire": ns(frame.timings.acquire), "build": ns(frame.timings.update),
            "view": ns(frame.stages.view.map(|stage| stage.wall)), "commit": ns(frame.stages.commit.map(|stage| stage.wall)),
            "layout": ns(frame.stages.layout.map(|stage| stage.wall)), "text": ns(frame.stages.text.map(|stage| stage.wall)),
            "paint": ns(frame.stages.paint.map(|stage| stage.wall)), "apply": ns(frame.stages.apply.map(|stage| stage.wall)),
            "view_cpu": ns(frame.stages.view.and_then(|stage| stage.cpu)),
            "commit_cpu": ns(frame.stages.commit.and_then(|stage| stage.cpu)),
            "layout_cpu": ns(frame.stages.layout.and_then(|stage| stage.cpu)),
            "text_cpu": ns(frame.stages.text.and_then(|stage| stage.cpu)),
            "paint_cpu": ns(frame.stages.paint.and_then(|stage| stage.cpu)),
            "apply_cpu": ns(frame.stages.apply.and_then(|stage| stage.cpu)),
            "render_prepare": ns(frame.timings.render_prepare), "encode": ns(frame.timings.encode),
            "submit": ns(frame.timings.gpu_submit), "present": ns(frame.timings.present_path),
            "frame_interval": ns(frame.timings.frame_interval), "refresh_interval": ns(frame.refresh_interval),
            "target": frame.presentation.target.map(FrameTimestamp::as_nanos),
            "cpu_present_completed": frame.presentation.cpu_completed.map(FrameTimestamp::as_nanos),
            "presented": frame.presentation.presented.map(FrameTimestamp::as_nanos),
            "cpu_over_budget": frame.cpu_over_budget, "missed_deadline": frame.presentation.missed_deadline,
            "nodes": frame.counters.nodes, "shaped": frame.counters.shaped,
            "instances": frame.counters.instances, "animating": frame.counters.animating,
        })
    })).collect();
    frames.sort_by_key(|frame| (frame["window_id"].as_u64().unwrap_or_default(), frame["frame_id"].as_u64().unwrap_or_default()));
    let metrics = [
        Metric::TotalWall, Metric::TotalCpu, Metric::FrameInterval, Metric::Update, Metric::Acquire,
        Metric::View, Metric::ViewCpu, Metric::Commit, Metric::CommitCpu,
        Metric::Layout, Metric::LayoutCpu, Metric::Text, Metric::TextCpu,
        Metric::Paint, Metric::PaintCpu, Metric::Apply, Metric::ApplyCpu,
        Metric::RenderPrepare, Metric::Encode, Metric::GpuSubmit, Metric::PresentPath,
    ];
    let all_frames: Vec<_> = snapshot.windows.iter().flat_map(|window| window.frames.iter().copied()).collect();
    let aggregates: serde_json::Map<String, serde_json::Value> = metrics.into_iter()
        .map(|metric| (metric.name().to_owned(), statistics_json(statistics_for(metric, &all_frames))))
        .collect();
    let window_aggregates: serde_json::Map<String, serde_json::Value> = snapshot.windows.iter().map(|window| {
        let stats: serde_json::Map<String, serde_json::Value> = window.statistics.iter()
            .map(|stat| (stat.metric.name().to_owned(), statistics_json(*stat))).collect();
        (window.window_id.value().to_string(), serde_json::Value::Object(stats))
    }).collect();
    serde_json::json!({
        "schema_version": 1,
        "metadata": {
            "captured_at": capture_time(),
            "build_revision": null,
            "os": std::env::consts::OS,
            "rendering_backend": null,
            "retained_frame_bytes": snapshot.retained_frame_bytes,
        },
        "frames": frames,
        "aggregates": aggregates,
        "window_aggregates": window_aggregates,
        "limitations": [
            "GPU execution time is unavailable; submit is CPU queue-submission time.",
            "Actual display presentation timestamps are unavailable unless a platform feedback source is active.",
            "CPU budget overruns compare CPU frame time with the display refresh interval and are not missed presentation deadlines.",
            "Animation updates have no independent timing scope yet.",
        ],
    })
}

fn capture_time() -> String {
    let now = crate::time::system_now().duration_since(crate::time::UNIX_EPOCH).unwrap_or_default();
    let unix_seconds = now.as_secs() as i64;
    let days = unix_seconds.div_euclid(86_400);
    let day_seconds = unix_seconds.rem_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 }.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    let hour = day_seconds / 3_600;
    let minute = day_seconds % 3_600 / 60;
    let second = day_seconds % 60;
    let millis = now.subsec_millis();
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

fn statistics_json(stat: MetricStatistics) -> serde_json::Value {
    serde_json::json!({
        "sample_count": stat.sample_count, "mean": stat.mean_ms, "median": stat.median_ms,
        "min": stat.minimum_ms, "max": stat.maximum_ms, "p95": stat.p95_ms, "p99": stat.p99_ms,
    })
}

/// Exact bytes reserved for one window's ring-buffer slots (excluding map metadata).
pub const fn frame_record_size_bytes() -> usize { std::mem::size_of::<Option<FrameRecord>>() * FRAME_CAPACITY }

#[cfg(test)]
#[path = "diagnostics_tests.rs"]
mod tests;
