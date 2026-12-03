//! Bounded, opt-in runtime frame diagnostics for native windows.
//!
//! The recorder keeps value-only snapshots: 600 records per window, at most 16 windows. Each
//! history reserves `600 * size_of::<Option<FrameRecord>>()` bytes once; frame insertion does not
//! allocate. The exact reserved ring-buffer byte count is available through
//! [`frame_record_size_bytes`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use super::live_log::{self, Frame};
pub use super::invalidation::RedrawReason;

/// Number of most recent drawn frames retained for each window.
pub const FRAME_CAPACITY: usize = 600;
/// Maximum windows whose histories are retained by one app recorder.
pub const WINDOW_CAPACITY: usize = 16;
const PERCENTILES: [f64; 2] = [0.95, 0.99];

/// Per-frame redraw requests retained as fixed-size counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct InvalidationSummary {
    /// Number of redraw requests accumulated since the previous recorded frame.
    pub total_requests: u32,
    /// Requests made while the redraw state was already painting and deferred to its end.
    pub coalesced_requests: u32,
    /// Requests classified as layout invalidations.
    pub layout_requests: u32,
    /// Requests classified as paint invalidations.
    pub paint_requests: u32,
    /// Requests caused by external native/webview surfaces.
    pub external_surface_requests: u32,
    /// Number of requests per [`RedrawReason`], in the order returned by `RedrawReason::name`'s
    /// corresponding variants. Counts saturate at `u16::MAX` per frame.
    pub requests_by_reason: [u16; 14],
}

impl InvalidationSummary {
    pub(crate) fn record(&mut self, reason: RedrawReason, coalesced: bool) {
        self.total_requests = self.total_requests.saturating_add(1);
        let count = &mut self.requests_by_reason[reason.index()];
        *count = count.saturating_add(1);
        self.coalesced_requests = self.coalesced_requests.saturating_add(u32::from(coalesced));
        match reason {
            RedrawReason::InitialWindow | RedrawReason::WindowResize | RedrawReason::LayoutInvalidation => {
                self.layout_requests = self.layout_requests.saturating_add(1);
                self.paint_requests = self.paint_requests.saturating_add(1);
            }
            RedrawReason::PointerInput | RedrawReason::KeyboardInput | RedrawReason::ReactiveState
            | RedrawReason::Animation | RedrawReason::PaintInvalidation | RedrawReason::ThemeChange
            | RedrawReason::OverlayUpdate | RedrawReason::ExplicitRequest | RedrawReason::PlatformRequest => {
                self.paint_requests = self.paint_requests.saturating_add(1);
            }
            RedrawReason::ExternalSurfaceUpdate => self.external_surface_requests = self.external_surface_requests.saturating_add(1),
            RedrawReason::Unclassified => {}
        }
    }

    pub(crate) fn merge(&mut self, other: Self) {
        self.total_requests = self.total_requests.saturating_add(other.total_requests);
        self.coalesced_requests = self.coalesced_requests.saturating_add(other.coalesced_requests);
        self.layout_requests = self.layout_requests.saturating_add(other.layout_requests);
        self.paint_requests = self.paint_requests.saturating_add(other.paint_requests);
        self.external_surface_requests = self.external_surface_requests.saturating_add(other.external_surface_requests);
        for (left, right) in self.requests_by_reason.iter_mut().zip(other.requests_by_reason) {
            *left = left.saturating_add(right);
        }
    }

    /// Whether at least one request had this cause.
    pub fn contains(&self, reason: RedrawReason) -> bool { self.requests_by_reason[reason.index()] > 0 }

    /// Number of requests attributed to this cause in the frame.
    pub fn requests_for(&self, reason: RedrawReason) -> u16 { self.requests_by_reason[reason.index()] }

    /// Number of distinct causes represented by this frame.
    pub fn distinct_causes(&self) -> u32 { self.requests_by_reason.iter().filter(|count| **count > 0).count() as u32 }
}

/// Redraw causes moved from a window's pending requests into one frame attempt.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct InvalidationBatch {
    pub(crate) summary: InvalidationSummary,
    pub(crate) requested_at: Option<crate::time::Instant>,
}

impl InvalidationBatch {
    pub(crate) fn merge(&mut self, other: Self) {
        self.summary.merge(other.summary);
        self.requested_at = match (self.requested_at, other.requested_at) {
            (Some(left), Some(right)) => Some(left.min(right)),
            (left, right) => left.or(right),
        };
    }
}

/// Animation work associated with one recorded frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct AnimationMeasurements {
    /// Active animation tracks after the runtime update. Tracks, not visual interactions.
    pub active_tracks: u32,
    /// New tracks started during this frame.
    pub tracks_started: u32,
    /// Existing tracks retargeted during this frame.
    pub tracks_retargeted: u32,
    /// Tracks that settled during this frame.
    pub tracks_completed: u32,
    /// Active tracks ended by a direct set or node removal during this frame.
    pub tracks_cancelled: u32,
    /// Fixed-size source counters, indexed by [`elaris_ui_motion::MotionSource::id`].
    pub sources: [AnimationSourceMeasurements; elaris_ui_motion::MotionSource::COUNT],
    /// Time spent sampling animation tracks, excluding layout and paint.
    pub update: Option<StageTiming>,
}

/// Lifecycle and visibility counts for one static animation source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct AnimationSourceMeasurements {
    /// Tracks first scheduled during this frame.
    pub tracks_started: u16,
    /// Existing tracks retargeted during this frame.
    pub tracks_retargeted: u16,
    /// Tracks that settled during this frame.
    pub tracks_completed: u16,
    /// Tracks cancelled or removed during this frame.
    pub tracks_cancelled: u16,
    /// Active tracks after the animation update.
    pub active_tracks: u16,
    /// Active tracks whose owning node was not painted in this frame.
    pub hidden_active_tracks: u16,
}

/// How actual display feedback compares with the requested presentation target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PresentationClassification {
    /// Presented at or before the requested target.
    OnTime,
    /// Presented after the target but less than one refresh interval later.
    LateWithinRefresh,
    /// Presented at least one full refresh interval after the target.
    LateOneOrMoreRefreshes,
}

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
    /// Alias of `AnimationMeasurements::update`, excluded from other pipeline totals.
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
    /// Time from the earliest recorded redraw request to CPU processing start.
    pub request_to_processing: Option<Duration>,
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
    /// Signed actual presentation offset from the target, in nanoseconds.
    pub offset_from_target_ns: Option<i64>,
    /// Interval from the previous available presentation on this window.
    pub observed_interval: Option<Duration>,
    /// Classification is absent when target, refresh interval, or feedback is unavailable.
    pub classification: Option<PresentationClassification>,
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
    /// Internal capture epoch used to keep rates from bridging pause and resume gaps.
    recording_generation: u64,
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
    /// Redraw requests associated with this frame.
    pub invalidations: InvalidationSummary,
    /// Animation activity and independent track-sampling cost.
    pub animations: AnimationMeasurements,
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
    RequestToProcessing,
    PresentationInterval,
    AnimationUpdate,
    AnimationUpdateCpu,
    TotalCpuAnimating,
    TotalCpuIdle,
    FrameIntervalAnimating,
    FrameIntervalIdle,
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
            Self::RequestToProcessing => "request_to_processing_ms",
            Self::PresentationInterval => "presentation_interval_ms",
            Self::AnimationUpdate => "animation_update_ms",
            Self::AnimationUpdateCpu => "animation_update_cpu_ms",
            Self::TotalCpuAnimating => "cpu_animating_ms",
            Self::TotalCpuIdle => "cpu_idle_ms",
            Self::FrameIntervalAnimating => "frame_interval_animating_ms",
            Self::FrameIntervalIdle => "frame_interval_idle_ms",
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
            Self::RequestToProcessing => frame.timings.request_to_processing,
            Self::PresentationInterval => frame.presentation.observed_interval,
            Self::AnimationUpdate => frame.animations.update.map(|stage| stage.wall),
            Self::AnimationUpdateCpu => frame.animations.update.and_then(|stage| stage.cpu),
            Self::TotalCpuAnimating => if frame.animations.active_tracks > 0 { frame.timings.total_cpu } else { None },
            Self::TotalCpuIdle => if frame.animations.active_tracks == 0 { frame.timings.total_cpu } else { None },
            Self::FrameIntervalAnimating => if frame.animations.active_tracks > 0 { frame.timings.frame_interval } else { None },
            Self::FrameIntervalIdle => if frame.animations.active_tracks == 0 { frame.timings.frame_interval } else { None },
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
    /// Bounded aggregates over the retained invalidation and animation frames.
    pub invalidation_statistics: InvalidationStatistics,
    /// Reserved bytes for this window's fixed-capacity frame slots.
    pub retained_frame_bytes: usize,
}

/// Count and frequency summaries over the retained window history.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct InvalidationStatistics {
    pub total_requests: u64,
    pub coalesced_requests: u64,
    pub layout_requests: u64,
    pub paint_requests: u64,
    pub external_surface_requests: u64,
    pub redraw_requests_per_second: Option<f64>,
    pub frames_with_active_tracks: u64,
    pub frames_without_active_tracks: u64,
    pub requests_on_frames_with_active_tracks: u64,
    pub requests_on_frames_without_active_tracks: u64,
    /// Drawn frames per second across samples marked as actively animating.
    pub rendered_frames_per_second_during_animation: Option<f64>,
    pub causes: Vec<RedrawCauseStatistics>,
}

/// Request frequency for one bounded redraw cause.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct RedrawCauseStatistics {
    pub reason: RedrawReason,
    pub requests: u64,
    pub frames: u64,
    pub requests_per_second: Option<f64>,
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
    last_recording_generation: Option<u64>,
    last_used: u64,
}

impl WindowHistory {
    fn new() -> Self {
        Self { slots: (0..FRAME_CAPACITY).map(|_| None).collect(), ..Self::default() }
    }

    fn push(&mut self, mut frame: FrameRecord) {
        frame.timings.frame_interval = if self.last_recording_generation == Some(frame.recording_generation) {
            self.last_started.map(|previous| Duration::from_nanos(frame.started.0.saturating_sub(previous.0)))
        } else {
            None
        };
        self.last_started = Some(frame.started);
        self.last_recording_generation = Some(frame.recording_generation);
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
        let previous = presented.and_then(|presented| self.slots.iter().flatten()
            .filter(|frame| frame.frame_id != id)
            .filter_map(|frame| frame.presentation.presented)
            .filter(|at| *at < presented)
            .max());
        if let Some(frame) = self.slots.iter_mut().flatten().find(|frame| frame.frame_id == id) {
            frame.presentation.presented = presented;
            frame.presentation.observed_interval = presented.zip(previous).map(|(at, before)| {
                Duration::from_nanos(at.0.saturating_sub(before.0))
            });
            let offset = presented.zip(frame.presentation.target).map(|(at, target)| signed_offset_ns(at, target));
            frame.presentation.offset_from_target_ns = offset;
            frame.presentation.classification = match (offset, frame.refresh_interval) {
                (Some(offset), Some(_interval)) if offset <= 0 => Some(PresentationClassification::OnTime),
                (Some(offset), Some(interval)) if (offset as u64) < interval.as_nanos().min(u128::from(u64::MAX)) as u64 => {
                    Some(PresentationClassification::LateWithinRefresh)
                }
                (Some(_), Some(_)) => Some(PresentationClassification::LateOneOrMoreRefreshes),
                _ => None,
            };
            frame.presentation.missed_deadline = frame.presentation.classification.map(|classification| {
                classification == PresentationClassification::LateOneOrMoreRefreshes
            });
        }
    }
}

fn signed_offset_ns(actual: FrameTimestamp, target: FrameTimestamp) -> i64 {
    if actual.0 >= target.0 {
        actual.0.saturating_sub(target.0).min(i64::MAX as u64) as i64
    } else {
        -(target.0.saturating_sub(actual.0).min(i64::MAX as u64) as i64)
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
    recording_generation: AtomicU64,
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
            recording_generation: AtomicU64::new(0),
            capture_written: AtomicBool::new(false),
            state: Mutex::default(),
            capture_path,
        }
    }
}

impl PerformanceRecorder {
    /// Enable capture. Existing retained records remain available.
    pub fn enable(&self) {
        if !self.enabled.load(Ordering::Acquire) {
            self.recording_generation.fetch_add(1, Ordering::AcqRel);
            self.enabled.store(true, Ordering::Release);
        }
    }

    /// Whether capture is enabled, including while capture is paused.
    pub fn is_enabled(&self) -> bool { self.enabled.load(Ordering::Acquire) }

    /// Disable capture. Existing retained records remain available.
    pub fn disable(&self) {
        if self.enabled.load(Ordering::Acquire) {
            self.recording_generation.fetch_add(1, Ordering::AcqRel);
            self.enabled.store(false, Ordering::Release);
        }
    }

    /// Pause capture without clearing existing records.
    pub fn pause(&self) {
        if !self.paused.load(Ordering::Acquire) {
            self.recording_generation.fetch_add(1, Ordering::AcqRel);
            self.paused.store(true, Ordering::Release);
        }
    }

    /// Whether capture is paused. A paused recorder remains enabled.
    pub fn is_paused(&self) -> bool { self.paused.load(Ordering::Acquire) }

    /// Resume capture if it is enabled.
    pub fn resume(&self) {
        if self.paused.load(Ordering::Acquire) {
            self.recording_generation.fetch_add(1, Ordering::AcqRel);
            self.paused.store(false, Ordering::Release);
        }
    }

    /// Identifies a continuous recording interval for per-window diagnostic baselines.
    pub(crate) fn recording_generation(&self) -> u64 {
        self.recording_generation.load(Ordering::Acquire)
    }

    /// Whether new frames are currently recorded.
    pub fn is_recording(&self) -> bool {
        self.enabled.load(Ordering::Acquire) && !self.paused.load(Ordering::Acquire)
    }

    /// Clear all retained window histories.
    pub fn clear(&self) {
        self.recording_generation.fetch_add(1, Ordering::AcqRel);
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
                Metric::TotalWall, Metric::TotalCpu, Metric::FrameInterval, Metric::RequestToProcessing,
                Metric::PresentationInterval, Metric::AnimationUpdate, Metric::AnimationUpdateCpu,
                Metric::TotalCpuAnimating, Metric::TotalCpuIdle, Metric::FrameIntervalAnimating,
                Metric::FrameIntervalIdle, Metric::Update,
                Metric::Acquire, Metric::View, Metric::ViewCpu, Metric::Commit, Metric::CommitCpu,
                Metric::Layout, Metric::LayoutCpu, Metric::Text, Metric::TextCpu,
                Metric::Paint, Metric::PaintCpu, Metric::Apply, Metric::ApplyCpu, Metric::RenderPrepare,
                Metric::Encode, Metric::GpuSubmit, Metric::PresentPath,
            ].into_iter().map(|metric| statistics_for(metric, &frames)).collect();
            WindowSnapshot {
                window_id,
                invalidation_statistics: invalidation_statistics_for(&frames),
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

    /// Write one privacy-filtered schema version 2 capture to disk.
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
        let mut record = frame_record(frame_id, frame, present_returned, target, refresh_hz);
        let mut state = self.state.lock().expect("performance recorder lock poisoned");
        if !self.is_recording() { return; }
        record.recording_generation = self.recording_generation();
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
        recording_generation: 0,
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
            request_to_processing: frame.request_to_processing,
        },
        stages: PipelineTimings {
            view: Some(phase(0)), commit: Some(phase(1)), layout: Some(phase(2)), text: Some(phase(3)),
            paint: Some(phase(4)), apply: Some(phase(5)), animation_update: frame.animations.update,
        },
        counters: RenderingCounters {
            nodes: u32::try_from(frame.nodes).unwrap_or(u32::MAX),
            shaped: frame.shaped,
            instances: u32::try_from(frame.instances).unwrap_or(u32::MAX),
            animating: frame.animating,
        },
        invalidations: frame.invalidations,
        animations: frame.animations,
        refresh_interval,
        presentation: PresentationInfo {
            target: target.map(FrameTimestamp::from_instant),
            cpu_completed: present_returned.map(|returned| FrameTimestamp(returned.wall)),
            presented: None,
            offset_from_target_ns: None,
            observed_interval: None,
            classification: None,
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

fn invalidation_statistics_for(frames: &[FrameRecord]) -> InvalidationStatistics {
    let mut total_requests = 0_u64;
    let mut coalesced_requests = 0_u64;
    let mut layout_requests = 0_u64;
    let mut paint_requests = 0_u64;
    let mut external_surface_requests = 0_u64;
    let mut frames_with_active_tracks = 0_u64;
    let mut frames_without_active_tracks = 0_u64;
    let mut requests_on_frames_with_active_tracks = 0_u64;
    let mut requests_on_frames_without_active_tracks = 0_u64;
    let mut cause_frames = [0_u64; 14];
    for frame in frames {
        let invalidations = frame.invalidations;
        total_requests = total_requests.saturating_add(u64::from(invalidations.total_requests));
        coalesced_requests = coalesced_requests.saturating_add(u64::from(invalidations.coalesced_requests));
        layout_requests = layout_requests.saturating_add(u64::from(invalidations.layout_requests));
        paint_requests = paint_requests.saturating_add(u64::from(invalidations.paint_requests));
        external_surface_requests = external_surface_requests.saturating_add(u64::from(invalidations.external_surface_requests));
        if frame.animations.active_tracks > 0 {
            frames_with_active_tracks = frames_with_active_tracks.saturating_add(1);
            requests_on_frames_with_active_tracks = requests_on_frames_with_active_tracks
                .saturating_add(u64::from(invalidations.total_requests));
        } else {
            frames_without_active_tracks = frames_without_active_tracks.saturating_add(1);
            requests_on_frames_without_active_tracks = requests_on_frames_without_active_tracks
                .saturating_add(u64::from(invalidations.total_requests));
        }
        for (index, count) in frame.invalidations.requests_by_reason.iter().enumerate() {
            if *count > 0 { cause_frames[index] = cause_frames[index].saturating_add(1); }
        }
    }
    let recorded_elapsed_ns = frames.windows(2).fold(0_u64, |elapsed, pair| {
        if pair[0].recording_generation == pair[1].recording_generation {
            elapsed.saturating_add(pair[1].started.0.saturating_sub(pair[0].started.0))
        } else {
            elapsed
        }
    });
    let elapsed_seconds = (recorded_elapsed_ns > 0).then(|| recorded_elapsed_ns as f64 / 1_000_000_000.0);
    let (active_intervals, active_ns) = frames.windows(2).fold((0_u64, 0_u64), |(count, elapsed), pair| {
        if pair[0].recording_generation == pair[1].recording_generation
            && pair[0].animations.active_tracks > 0
            && pair[1].animations.active_tracks > 0
        {
            (
                count.saturating_add(1),
                elapsed.saturating_add(pair[1].started.0.saturating_sub(pair[0].started.0)),
            )
        } else {
            (count, elapsed)
        }
    });
    let rendered_frames_per_second_during_animation = if active_intervals > 0 && active_ns > 0 {
        Some(active_intervals as f64 / (active_ns as f64 / 1_000_000_000.0))
    } else {
        None
    };
    let causes = RedrawReason::ALL.into_iter().enumerate().map(|(index, reason)| {
        let requests = frames.iter().fold(0_u64, |total, frame| {
            total.saturating_add(u64::from(frame.invalidations.requests_by_reason[index]))
        });
        RedrawCauseStatistics {
            reason,
            requests,
            frames: cause_frames[index],
            requests_per_second: elapsed_seconds.map(|seconds| requests as f64 / seconds),
        }
    }).collect();
    InvalidationStatistics {
        total_requests,
        coalesced_requests,
        layout_requests,
        paint_requests,
        external_surface_requests,
        redraw_requests_per_second: elapsed_seconds.map(|seconds| total_requests as f64 / seconds),
        frames_with_active_tracks,
        frames_without_active_tracks,
        requests_on_frames_with_active_tracks,
        requests_on_frames_without_active_tracks,
        rendered_frames_per_second_during_animation,
        causes,
    }
}

fn capture_json(snapshot: &PerformanceSnapshot) -> serde_json::Value {
    let mut frames: Vec<_> = snapshot.windows.iter().flat_map(|window| window.frames.iter().map(|frame| {
        let ns = |duration: Option<Duration>| duration.map(|duration| duration.as_nanos().min(u128::from(u64::MAX)) as u64);
        let mut row = serde_json::json!({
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
            "frame_interval": ns(frame.timings.frame_interval),
            "refresh_interval": ns(frame.refresh_interval),
            "target": frame.presentation.target.map(FrameTimestamp::as_nanos),
            "cpu_present_completed": frame.presentation.cpu_completed.map(FrameTimestamp::as_nanos),
            "presented": frame.presentation.presented.map(FrameTimestamp::as_nanos),
            "cpu_over_budget": frame.cpu_over_budget, "missed_deadline": frame.presentation.missed_deadline,
            "nodes": frame.counters.nodes, "shaped": frame.counters.shaped,
            "instances": frame.counters.instances, "animating": frame.counters.animating,
        });
            row["request_to_processing"] = serde_json::json!(ns(frame.timings.request_to_processing));
            row["presentation_offset_ns"] = serde_json::json!(frame.presentation.offset_from_target_ns);
            row["observed_present_interval"] = serde_json::json!(ns(frame.presentation.observed_interval));
            row["presentation_classification"] = serde_json::json!(frame.presentation.classification.map(|classification| match classification {
                PresentationClassification::OnTime => "on_time",
                PresentationClassification::LateWithinRefresh => "late_within_refresh",
                PresentationClassification::LateOneOrMoreRefreshes => "late_by_refresh",
            }));
            row["invalidation_requests"] = serde_json::json!(frame.invalidations.total_requests);
            row["coalesced_requests"] = serde_json::json!(frame.invalidations.coalesced_requests);
            row["invalidation_distinct_causes"] = serde_json::json!(frame.invalidations.distinct_causes());
            row["layout_requests"] = serde_json::json!(frame.invalidations.layout_requests);
            row["paint_requests"] = serde_json::json!(frame.invalidations.paint_requests);
            row["external_surface_requests"] = serde_json::json!(frame.invalidations.external_surface_requests);
            row["invalidation_causes"] = serde_json::json!(RedrawReason::ALL.into_iter().filter_map(|reason| {
                let count = frame.invalidations.requests_for(reason);
                (count > 0).then(|| serde_json::json!({"reason": reason.name(), "requests": count}))
            }).collect::<Vec<_>>());
            row["active_animation_tracks"] = serde_json::json!(frame.animations.active_tracks);
            row["animation_tracks_started"] = serde_json::json!(frame.animations.tracks_started);
            row["animation_tracks_retargeted"] = serde_json::json!(frame.animations.tracks_retargeted);
            row["animation_tracks_completed"] = serde_json::json!(frame.animations.tracks_completed);
            row["animation_tracks_cancelled"] = serde_json::json!(frame.animations.tracks_cancelled);
            let active_sources: Vec<_> = elaris_ui_motion::MotionSource::ALL.into_iter().enumerate()
                .filter(|(index, _)| {
                    let source = frame.animations.sources[*index];
                    source.active_tracks > 0 || source.tracks_started > 0 || source.tracks_retargeted > 0
                        || source.tracks_completed > 0 || source.tracks_cancelled > 0 || source.hidden_active_tracks > 0
                }).collect();
            let animation_requests = frame.invalidations.requests_for(RedrawReason::Animation);
            let unique_source = if active_sources.len() == 1 { active_sources.first().map(|(index, _)| *index) } else { None };
            row["animation_source_association"] = serde_json::json!(match active_sources.len() {
                0 => "no_active_source",
                1 => "single_active_source",
                _ => "multiple_active_sources",
            });
            row["animation_sources"] = serde_json::json!(active_sources.into_iter().map(|(index, source)| {
                let measured = frame.animations.sources[index];
                serde_json::json!({
                    "id": source.id(),
                    "name": source.name(),
                    "tracks_started": measured.tracks_started,
                    "tracks_retargeted": measured.tracks_retargeted,
                    "tracks_completed": measured.tracks_completed,
                    "tracks_cancelled": measured.tracks_cancelled,
                    "active_tracks": measured.active_tracks,
                    "hidden_active_tracks": measured.hidden_active_tracks,
                    "animation_redraw_requests_associated": if unique_source == Some(index) { animation_requests } else { 0 },
                })
            }).collect::<Vec<_>>());
            row["animation_update"] = serde_json::json!(ns(frame.animations.update.map(|stage| stage.wall)));
            row["animation_update_cpu"] = serde_json::json!(ns(frame.animations.update.and_then(|stage| stage.cpu)));
            row
    })).collect();
    frames.sort_by_key(|frame| (frame["window_id"].as_u64().unwrap_or_default(), frame["frame_id"].as_u64().unwrap_or_default()));
    let metrics = [
        Metric::TotalWall, Metric::TotalCpu, Metric::FrameInterval, Metric::RequestToProcessing,
        Metric::PresentationInterval, Metric::AnimationUpdate, Metric::AnimationUpdateCpu,
        Metric::TotalCpuAnimating, Metric::TotalCpuIdle, Metric::FrameIntervalAnimating,
        Metric::FrameIntervalIdle, Metric::Update, Metric::Acquire,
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
    let window_invalidation_statistics: serde_json::Map<String, serde_json::Value> = snapshot.windows.iter().map(|window| {
        let stats = &window.invalidation_statistics;
        let causes: Vec<_> = stats.causes.iter().map(|cause| serde_json::json!({
            "reason": cause.reason.name(), "requests": cause.requests, "frames": cause.frames,
            "requests_per_second": cause.requests_per_second,
        })).collect();
        (window.window_id.value().to_string(), serde_json::json!({
            "total_requests": stats.total_requests, "coalesced_requests": stats.coalesced_requests,
            "layout_requests": stats.layout_requests, "paint_requests": stats.paint_requests,
            "external_surface_requests": stats.external_surface_requests,
            "redraw_requests_per_second": stats.redraw_requests_per_second,
            "frames_with_active_tracks": stats.frames_with_active_tracks,
            "frames_without_active_tracks": stats.frames_without_active_tracks,
            "requests_on_frames_with_active_tracks": stats.requests_on_frames_with_active_tracks,
            "requests_on_frames_without_active_tracks": stats.requests_on_frames_without_active_tracks,
            "rendered_frames_per_second_during_animation": stats.rendered_frames_per_second_during_animation,
            "causes": causes,
        }))
    }).collect();
    serde_json::json!({
        "schema_version": 2,
        "metadata": {
            "captured_at": capture_time(),
            "build_revision": null,
            "os": std::env::consts::OS,
            "rendering_backend": null,
            "retained_frame_bytes": snapshot.retained_frame_bytes,
            "frame_record_slot_bytes": std::mem::size_of::<Option<FrameRecord>>(),
        },
        "frames": frames,
        "aggregates": aggregates,
        "window_aggregates": window_aggregates,
        "window_invalidation_statistics": window_invalidation_statistics,
        "limitations": [
            "GPU execution time is unavailable; submit is CPU queue-submission time.",
            "Actual display presentation timestamps are unavailable unless a platform feedback source is active.",
            "CPU budget overruns compare CPU frame time with the display refresh interval and are not missed presentation deadlines.",
            "A presentation target is a requested display time; late feedback does not prove a visibly dropped frame.",
            "Animation update time measures animation track sampling and excludes subsequent layout and paint work.",
            "Animation redraw requests are associated with a source only when that frame has exactly one active or changing source; this association is temporal, not proof of causation.",
            "Redraw request causes are classified at host request boundaries; unclassified internal callers remain explicit as unclassified.",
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
