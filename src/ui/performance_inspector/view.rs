// SPDX-License-Identifier: GPL-3.0-only

//! Compact native views over the recorder's bounded snapshots.

use elaris_core::settings::Settings;
use elaris_ui::performance::{FrameRecord, Metric};
use elaris_ui::tok::{space, type_};
use elaris_ui::{Align, Cx, El, ScrollSpec, col, el, row, text};
use elaris_ui_kit::{Button, ButtonVariant, Kit, Select, SelectAppearance};

use crate::ui::theme::{self, Theme};

use super::model::{self, GraphPoint};
use super::{GraphMetric, Section, State};

const GRAPH_HEIGHT: f32 = 112.0;
const FRAME_ROW_HEIGHT: f32 = 27.0;

pub(super) fn view(state: &State, cx: &mut Cx<State>) -> El {
    let theme = theme::for_settings(&Settings::default(), cx.system_dark());
    let kit = theme.kit(theme.page);
    let mut overlays = Vec::new();
    col()
        .key("performance-inspector")
        .w_full()
        .h_full()
        .fill(theme.page)
        .child(header(state, &theme, &kit, &mut overlays))
        .child(section_nav(state, &theme, &kit))
        .child(
            col()
                .key("performance-inspector-content-scroll")
                .w_full()
                .grow(1.0)
                .padding(space::S6)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(section_view(state, &theme, &kit)),
        )
        .children(overlays)
}

fn header(state: &State, theme: &Theme, kit: &Kit, overlays: &mut Vec<El>) -> El {
    let title = col()
        .gap(2.0)
        .child(
            text("Performance Inspector")
                .font(type_::TITLE)
                .color(theme.text),
        )
        .child(
            text(recorder_status(state))
                .font(type_::LABEL)
                .color(theme.text_muted),
        );
    let options = state
        .browsers
        .iter()
        .map(|browser| browser.label.as_str())
        .collect::<Vec<_>>();
    let current = state
        .selected_browser()
        .map(|browser| browser.label.as_str());
    let selector = Select::new("performance-window", &options)
        .label("Inspected browser window")
        .placeholder("No browser windows")
        .current(current)
        .appearance(SelectAppearance::Field)
        .width(190.0)
        .open(state.window_selector_open)
        .on_toggle(|state: &mut State| state.window_selector_open = !state.window_selector_open)
        .on_close(|state: &mut State| state.window_selector_open = false)
        .on_choose(|state: &mut State, value: &str, _| {
            state.select_browser(value);
            state.window_selector_open = false;
        })
        .build(kit, overlays);

    let capture = if state
        .selected_browser()
        .is_some_and(|browser| browser.enabled)
    {
        Button::new("Stop recording")
            .variant(ButtonVariant::Neutral)
            .on_press(|state: &mut State| super::stop_capture(state))
            .build(kit)
    } else {
        Button::new("Start recording")
            .variant(ButtonVariant::Submit)
            .disabled(state.selected_browser().is_none())
            .on_press(|state: &mut State| super::start_capture(state))
            .build(kit)
    };
    let pause = if state
        .selected_browser()
        .is_some_and(|browser| browser.enabled && browser.paused)
    {
        Button::new("Resume capture")
            .variant(ButtonVariant::GhostMuted)
            .on_press(|state: &mut State| super::resume_capture(state))
            .build(kit)
    } else {
        Button::new("Pause capture")
            .variant(ButtonVariant::GhostMuted)
            .disabled(
                !state
                    .selected_browser()
                    .is_some_and(|browser| browser.enabled),
            )
            .on_press(|state: &mut State| super::pause_capture(state))
            .build(kit)
    };
    let display = Button::new(if state.display_updates_paused {
        "Resume display"
    } else {
        "Pause display"
    })
    .variant(ButtonVariant::GhostMuted)
    .pressed(state.display_updates_paused)
    .on_press_tx(|state: &mut State, tx| {
        if state.display_updates_paused {
            super::resume_display_updates(state, tx);
        } else {
            state.display_updates_paused = true;
        }
    })
    .build(kit);
    let clear = Button::new("Clear")
        .variant(ButtonVariant::GhostMuted)
        .disabled(state.selected_browser().is_none())
        .on_press(|state: &mut State| super::clear_capture(state))
        .build(kit);
    let export = Button::new("Export…")
        .variant(ButtonVariant::GhostMuted)
        .disabled(state.selected_browser().is_none())
        .on_press_tx(|state: &mut State, tx| super::export(state, tx))
        .build(kit);

    let mut head = col()
        .key("performance-inspector-header")
        .w_full()
        .gap(space::S3)
        .padding(space::S6)
        .border_sides([0.0, 0.0, 0.5, 0.0], theme.separator)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(space::S3)
                .child(title)
                .child(selector),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .gap(space::S2)
                .children([capture, pause, display, clear, export]),
        );
    if let Some(status) = &state.status {
        head = head.child(
            text(status)
                .font(type_::LABEL)
                .color(theme.text_muted)
                .role("status"),
        );
    }
    head
}

fn recorder_status(state: &State) -> String {
    match state.selected_browser() {
        Some(browser) if browser.enabled && browser.paused => "Recording paused".to_owned(),
        Some(browser) if browser.enabled => "Recording".to_owned(),
        Some(_) => "Recording stopped".to_owned(),
        None => "No browser window available".to_owned(),
    }
}

fn section_nav(state: &State, theme: &Theme, kit: &Kit) -> El {
    let sections = [
        (Section::Overview, "Overview"),
        (Section::Frames, "Frames"),
        (Section::Invalidation, "Invalidation"),
        (Section::Animations, "Animations"),
        (Section::Resources, "Resources"),
    ];
    row()
        .key("performance-inspector-sections")
        .w_full()
        .gap(space::S1)
        .py(space::S2)
        .px(space::S6)
        .border_sides([0.0, 0.0, 0.5, 0.0], theme.separator)
        .children(sections.into_iter().map(|(section, label)| {
            Button::new(label)
                .variant(if state.section == section {
                    ButtonVariant::GhostMuted
                } else {
                    ButtonVariant::GhostFaint
                })
                .pressed(state.section == section)
                .on_press(move |state: &mut State| state.section = section)
                .build(kit)
        }))
}

fn section_view(state: &State, theme: &Theme, kit: &Kit) -> El {
    match state.section {
        Section::Overview => overview(state, theme),
        Section::Frames => frames(state, theme, kit),
        Section::Invalidation => invalidation(state, theme),
        Section::Animations => animations(state, theme),
        Section::Resources => resources(state, theme),
    }
}

fn overview(state: &State, theme: &Theme) -> El {
    let frames = state.frames();
    let animation_activity = frames.last().map(|frame| {
        if frame.counters.animating {
            "Active in latest frame".to_owned()
        } else {
            "Idle in latest frame".to_owned()
        }
    });
    let presentation = model::presentation_stats(state);
    let capture_status = state.selected_browser().map_or_else(
        || "Unavailable".to_owned(),
        |browser| {
            if browser.enabled {
                format!("{} frames", frames.len())
            } else {
                format!("{} frames · recording stopped", frames.len())
            }
        },
    );
    let stats = col()
        .key("performance-overview-metrics")
        .w_full()
        .gap(space::S1)
        .children([
            metric_row(
                "Display target rate",
                model::refresh_rate_hz(state).map(|hz| format!("{hz:.2} Hz")),
                theme,
            ),
            metric_row(
                "Target frame budget",
                model::frame_budget_ms(state).map(|ms| model::format_ms(Some(ms))),
                theme,
            ),
            metric_row("CPU frame", stat_label(state, Metric::TotalCpu), theme),
            metric_row("Wall frame", stat_label(state, Metric::TotalWall), theme),
            metric_row("GPU execution", None, theme),
            metric_row(
                "Observed active frame rate",
                model::active_render_rate_fps(state).map(|fps| format!("{fps:.1} fps")),
                theme,
            ),
            metric_row(
                "Latest frame-start interval",
                frames
                    .last()
                    .and_then(|frame| model::duration_ms(frame.timings.frame_interval))
                    .map(|ms| model::format_ms(Some(ms))),
                theme,
            ),
            metric_row("Frame scheduling delay", None, theme),
            metric_row(
                "Presentation target lateness",
                presentation.map(|stats| {
                    format!(
                        "mean {} · p95 {} · n={}",
                        model::format_signed_ms(Some(stats.mean_ms)),
                        model::format_signed_ms(Some(stats.p95_ms)),
                        stats.samples
                    )
                }),
                theme,
            ),
            metric_row("Animation activity", animation_activity, theme),
            metric_row("Recent redraw causes", None, theme),
            metric_row("Captured frames", Some(capture_status), theme),
        ]);
    col().w_full().gap(space::S3).child(stats).child(
        note(theme, "Timing values are measured at the CPU frame boundary. GPU execution, redraw causes and animation counts are unavailable in the current snapshot API."),
    )
}

fn stat_label(state: &State, metric: Metric) -> Option<String> {
    model::statistics(state, metric).map(|statistics| {
        format!(
            "mean {} · p95 {}",
            model::format_ms(statistics.mean_ms),
            model::format_ms(statistics.p95_ms)
        )
    })
}

fn animations(state: &State, theme: &Theme) -> El {
    let active = state.frames().last().map(|frame| frame.counters.animating);
    let rows = col().w_full().gap(space::S1).children([
        metric_row(
            "Active in latest frame",
            active.map(|active| if active { "Yes" } else { "No" }.to_owned()),
            theme,
        ),
        metric_row("Animations started", None, theme),
        metric_row("Animations completed", None, theme),
        metric_row("Cancellations", None, theme),
        metric_row("Retargets", None, theme),
        metric_row("Animation update duration", None, theme),
        metric_row("Animation redraw requests", None, theme),
        metric_row("Source identifiers", None, theme),
    ]);
    col().w_full().gap(space::S3).child(rows).child(note(
        theme,
        "The current snapshot only reports whether each frame was animating. Static animation source identifiers and lifecycle counters are not exposed.",
    ))
}

fn invalidation(state: &State, theme: &Theme) -> El {
    let frames = state.frames();
    let rows = col().w_full().gap(space::S1).children([
        metric_row(
            "Observed active render rate",
            model::active_render_rate_fps(state).map(|fps| format!("{fps:.1} fps")),
            theme,
        ),
        metric_row("Captured frames", Some(frames.len().to_string()), theme),
        metric_row("Invalidation frequency", None, theme),
        metric_row("Coalesced requests", None, theme),
        metric_row("Cause counts and recent history", None, theme),
    ]);
    col().w_full().gap(space::S3).child(rows).child(note(
        theme,
        "Rendered frame frequency comes from active frame intervals. Redraw request counts and causes are not part of the current snapshot.",
    ))
}

fn resources(state: &State, theme: &Theme) -> El {
    let retained = state
        .selected_browser()
        .map(|browser| format_bytes(browser.snapshot.retained_frame_bytes));
    let rows = col().w_full().gap(space::S1).children([
        metric_row("Recorder frame-history storage", retained, theme),
        metric_row("Tracked textures", None, theme),
        metric_row("Tracked buffers", None, theme),
        metric_row("Render targets", None, theme),
        metric_row("Glyph atlas allocations", None, theme),
        metric_row("Resource allocations / releases", None, theme),
        metric_row("Tracked resource bytes", None, theme),
        metric_row("Peak resource usage", None, theme),
    ]);
    col().w_full().gap(space::S3).child(rows).child(note(
        theme,
        "Recorder frame-history storage is reserved diagnostics memory, not graphics resource usage. Resource accounting is unavailable in the current snapshot API.",
    ))
}

fn format_bytes(bytes: usize) -> String {
    const KIB: f64 = 1024.0;
    if bytes < 1024 {
        format!("{bytes} B")
    } else {
        format!("{:.1} KiB", bytes as f64 / KIB)
    }
}

fn frames(state: &State, theme: &Theme, kit: &Kit) -> El {
    let controls = row().w_full().center_y().gap(space::S1).children([
        graph_metric_button(state, kit, GraphMetric::Cpu, "CPU"),
        graph_metric_button(state, kit, GraphMetric::Wall, "Wall"),
        graph_metric_button(state, kit, GraphMetric::Gpu, "GPU"),
    ]);
    let graph = model::frame_graph(state, state.graph_metric);
    let chart = graph_view(state, &graph.points, graph.scale_ms, theme);
    let list = frame_list(state, theme);
    col()
        .w_full()
        .gap(space::S3)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(section_title("Frame history", theme))
                .child(controls),
        )
        .child(chart)
        .child(frame_detail(state, theme))
        .child(section_title("Captured frames", theme))
        .child(list)
}

fn graph_metric_button(state: &State, kit: &Kit, metric: GraphMetric, label: &'static str) -> El {
    Button::new(label)
        .variant(if state.graph_metric == metric {
            ButtonVariant::GhostMuted
        } else {
            ButtonVariant::GhostFaint
        })
        .pressed(state.graph_metric == metric)
        .on_press(move |state: &mut State| state.graph_metric = metric)
        .build(kit)
}

fn graph_view(state: &State, points: &[GraphPoint], scale_ms: Option<f64>, theme: &Theme) -> El {
    let Some(scale_ms) = scale_ms.filter(|_| points.iter().any(|point| point.value_ms.is_some()))
    else {
        let message = if state.frames().is_empty() {
            "No frame measurements captured"
        } else {
            match state.graph_metric {
                GraphMetric::Gpu => "GPU execution timing is unavailable in this snapshot",
                GraphMetric::Cpu | GraphMetric::Wall => {
                    "Selected frame timing is unavailable in this capture"
                }
            }
        };
        return col()
            .w_full()
            .h(GRAPH_HEIGHT)
            .center_y()
            .child(text(message).font(type_::LABEL).color(theme.text_muted));
    };
    let scale = scale_ms as f32;
    let bars = row()
        .key("performance-frame-graph")
        .w_full()
        .h(GRAPH_HEIGHT)
        .gap(1.0)
        .border_sides([0.0, 0.0, 0.5, 0.0], theme.separator)
        .children(points.iter().map(|point| graph_column(point, scale, theme)));
    col().w_full().gap(space::S2).child(bars).child(
        row().w_full().justify_between().children([
            text(format!("0–{scale_ms:.2} ms"))
                .font(type_::MONO_CAPTION.mono())
                .color(theme.text_muted),
            text(format!(
                "{} samples · target per frame",
                state.frames().len()
            ))
            .font(type_::LABEL)
            .color(theme.text_muted),
        ]),
    )
}

fn graph_column(point: &GraphPoint, scale_ms: f32, theme: &Theme) -> El {
    let selected = point.selected;
    let value = point
        .value_ms
        .map(|ms| ((ms as f32 / scale_ms) * GRAPH_HEIGHT).clamp(1.0, GRAPH_HEIGHT));
    let target_y = point
        .target_ms
        .map(|ms| GRAPH_HEIGHT - ((ms as f32 / scale_ms) * GRAPH_HEIGHT).clamp(0.0, GRAPH_HEIGHT));
    let selected_id = point.frame_id;
    let color = if point.expensive {
        theme.danger
    } else {
        theme.accent
    };
    let content = el().w_full().h_full().children(
        [
            target_y.map(|y| {
                el().absolute(0.0, y)
                    .w_full()
                    .h(1.0)
                    .fill(theme.text_muted.alpha(0.65))
            }),
            value.map(|height| {
                el().absolute(0.0, GRAPH_HEIGHT - height)
                    .w_full()
                    .h(height)
                    .fill(color)
            }),
        ]
        .into_iter()
        .flatten(),
    );
    col()
        .key(format!("frame-graph-{}", point.frame_id.value()))
        .grow(1.0)
        .h(GRAPH_HEIGHT)
        .fill(if selected {
            theme.selection.alpha(0.45)
        } else {
            theme.window
        })
        .child(content)
        .help(format!(
            "Frame {} · {} · target {}",
            point.frame_id.value(),
            model::format_ms(point.value_ms),
            model::format_ms(point.target_ms)
        ))
        .on_press(move |state: &mut State| state.select_frame(selected_id))
}

fn frame_list(state: &State, theme: &Theme) -> El {
    let frames = state.frames();
    let row_theme = FrameRowTheme {
        text: theme.text,
        muted: theme.text_muted,
        selection: theme.selection,
        window: theme.window,
    };
    let rows = col()
        .key("performance-frame-rows")
        .w_full()
        .growth(elaris_ui::GrowthSpec::default())
        .virtual_rows(
            frames.len(),
            FRAME_ROW_HEIGHT,
            |state: &State, index| state.frames()[index].frame_id.value().to_string().into(),
            move |state: &State, index| {
                let frame = state.frames()[index];
                frame_row(
                    &frame,
                    state.selected_frame == Some(frame.frame_id),
                    row_theme,
                )
            },
        );
    let columns = row()
        .w_full()
        .h(FRAME_ROW_HEIGHT)
        .center_y()
        .gap(space::S3)
        .children([
            text("Frame")
                .w(70.0)
                .font(type_::LABEL)
                .color(theme.text_muted),
            text("CPU")
                .w(92.0)
                .font(type_::LABEL)
                .color(theme.text_muted),
            text("Wall")
                .w(92.0)
                .font(type_::LABEL)
                .color(theme.text_muted),
            text("Target")
                .grow(1.0)
                .font(type_::LABEL)
                .color(theme.text_muted),
        ]);
    col().w_full().gap(space::S1).child(columns).child(
        col()
            .key("performance-frame-list-scroll")
            .w_full()
            .h(220.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(if frames.is_empty() {
                col().w_full().padding(space::S3).child(
                    text("No frames in this capture")
                        .font(type_::LABEL)
                        .color(theme.text_muted),
                )
            } else {
                rows
            }),
    )
}

#[derive(Clone, Copy)]
struct FrameRowTheme {
    text: elaris_ui::Color,
    muted: elaris_ui::Color,
    selection: elaris_ui::Color,
    window: elaris_ui::Color,
}

fn frame_row(frame: &FrameRecord, selected: bool, theme: FrameRowTheme) -> El {
    let id = frame.frame_id;
    let values = row()
        .w_full()
        .h(FRAME_ROW_HEIGHT)
        .center_y()
        .gap(space::S3)
        .py(space::S1)
        .px(space::S2)
        .fill(if selected {
            theme.selection.alpha(0.35)
        } else {
            theme.window
        })
        .children([
            text(model::frame_id_label(frame))
                .w(70.0)
                .font(type_::MONO_CAPTION.mono())
                .color(theme.text),
            text(model::format_ms(model::duration_ms(
                frame.timings.total_cpu,
            )))
            .w(92.0)
            .font(type_::MONO_CAPTION.mono())
            .color(theme.text),
            text(model::format_ms(model::duration_ms(
                frame.timings.total_wall,
            )))
            .w(92.0)
            .font(type_::MONO_CAPTION.mono())
            .color(theme.text),
            text(model::format_ms(
                frame
                    .refresh_interval
                    .map(|interval| interval.as_secs_f64() * 1000.0),
            ))
            .grow(1.0)
            .font(type_::MONO_CAPTION.mono())
            .color(theme.muted),
        ]);
    el().w_full()
        .h(FRAME_ROW_HEIGHT)
        .on_press(move |state: &mut State| state.select_frame(id))
        .child(values)
}

fn frame_detail(state: &State, theme: &Theme) -> El {
    let Some(frame) = model::selected_frame(state) else {
        if let Some(selected) = state.selected_frame {
            return note(
                theme,
                &format!(
                    "Frame {} was evicted from the bounded 600-frame history.",
                    selected.value()
                ),
            );
        }
        return note(
            theme,
            "Select a graph sample or frame row to inspect its timing details.",
        );
    };
    let stages = frame.stages;
    let metrics = col().w_full().gap(space::S1).children([
        metric_row("Frame", Some(model::frame_id_label(frame)), theme),
        metric_row(
            "CPU frame",
            model::duration_ms(frame.timings.total_cpu).map(|ms| model::format_ms(Some(ms))),
            theme,
        ),
        metric_row(
            "Wall frame",
            model::duration_ms(frame.timings.total_wall).map(|ms| model::format_ms(Some(ms))),
            theme,
        ),
        metric_row(
            "Target budget",
            frame
                .refresh_interval
                .map(|interval| model::format_ms(Some(interval.as_secs_f64() * 1000.0))),
            theme,
        ),
        metric_row("Request-to-processing delay", None, theme),
        metric_row(
            "Drawable acquisition",
            model::duration_ms(frame.timings.acquire).map(|ms| model::format_ms(Some(ms))),
            theme,
        ),
        metric_row(
            "Submission (CPU)",
            model::duration_ms(frame.timings.gpu_submit).map(|ms| model::format_ms(Some(ms))),
            theme,
        ),
        metric_row("GPU execution", None, theme),
        metric_row(
            "Presentation target",
            model::timestamp_offset_ms(frame.presentation.target, frame.started.as_nanos())
                .map(|ms| model::format_signed_ms(Some(ms))),
            theme,
        ),
        metric_row(
            "Presentation feedback",
            model::timestamp_offset_ms(frame.presentation.presented, frame.started.as_nanos())
                .map(|ms| model::format_signed_ms(Some(ms))),
            theme,
        ),
        metric_row("Redraw causes / coalesced requests", None, theme),
        metric_row(
            "Animation active",
            Some(
                if frame.counters.animating {
                    "Yes"
                } else {
                    "No"
                }
                .to_owned(),
            ),
            theme,
        ),
        metric_row(
            "Rendering counters",
            Some(format!(
                "{} nodes · {} shaped · {} instances",
                frame.counters.nodes, frame.counters.shaped, frame.counters.instances
            )),
            theme,
        ),
    ]);
    let stage_rows = [
        ("Update", frame.timings.update),
        ("View", stages.view.map(|stage| stage.wall)),
        ("Commit", stages.commit.map(|stage| stage.wall)),
        ("Layout", stages.layout.map(|stage| stage.wall)),
        ("Text", stages.text.map(|stage| stage.wall)),
        ("Paint", stages.paint.map(|stage| stage.wall)),
        ("Apply", stages.apply.map(|stage| stage.wall)),
        ("Render prepare", frame.timings.render_prepare),
        ("Encode", frame.timings.encode),
        ("Present path", frame.timings.present_path),
    ];
    let stage_table = col()
        .w_full()
        .gap(space::S1)
        .children(stage_rows.into_iter().map(|(label, value)| {
            metric_row(
                label,
                model::duration_ms(value).map(|ms| model::format_ms(Some(ms))),
                theme,
            )
        }));
    col()
        .key("performance-frame-detail")
        .w_full()
        .gap(space::S2)
        .child(section_title("Selected frame", theme))
        .child(metrics)
        .child(section_title("Pipeline stages · wall time", theme))
        .child(stage_table)
        .child(note(theme, "Pipeline stages can overlap or include nested work (for example, commit includes view and layout). Do not add stage durations to estimate the frame total."))
}

fn metric_row(label: &str, value: Option<String>, theme: &Theme) -> El {
    row()
        .w_full()
        .min_h(25.0)
        .center_y()
        .gap(space::S3)
        .border_sides([0.0, 0.0, 0.5, 0.0], theme.separator)
        .child(
            text(label)
                .grow(1.0)
                .font(type_::LABEL)
                .color(theme.text_muted),
        )
        .child(
            text(value.unwrap_or_else(|| "Unavailable".to_owned()))
                .min_w(190.0)
                .align(Align::End)
                .font(type_::MONO_CAPTION.mono())
                .color(theme.text),
        )
}

fn section_title(label: &str, theme: &Theme) -> El {
    text(label).font(type_::TITLE).color(theme.text)
}

fn note(theme: &Theme, message: &str) -> El {
    el().w_full()
        .padding(space::S3)
        .fill(theme.window)
        .border(0.5, theme.separator)
        .radius(space::S2)
        .child(
            text(message)
                .font(type_::LABEL)
                .color(theme.text_muted)
                .wrap()
                .w_full(),
        )
}
