//! Network page: the global bandwidth limit and the packet engine panel, with its
//! 60-second graphs and grouped readings.

use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, CursorIcon, Id, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};

use crate::app::{ENGINE_WINDOW, EnginePoint, PulseApp};
use crate::model::{GlobalLimit, format_bytes, locale_decimal, locale_number, network_rate_value, to_fixed};
use crate::theme::{self, Theme, alpha, font};
use crate::ui_tables::panel;
use crate::widgets::{self as w, Kind};

/// The graphs run this far behind the readings, which come once a second: the next
/// reading is then already there and its line slides in instead of popping up.
const GRAPH_LAG: Duration = Duration::from_millis(1500);
/// The graphs move a fraction of a pixel per frame at this pace; faster looks the same.
const GRAPH_FRAME: Duration = Duration::from_millis(33);

/// Body text in this panel: the chosen text size, but never tiny.
fn body(theme: &Theme) -> f32 {
    theme.overall.max(13.0)
}

fn small(theme: &Theme) -> f32 {
    (body(theme) - 1.0).max(12.0)
}

/// "↓ 100 Mbps · ↑ 20 Mbps", naming only the directions that are limited.
pub fn limit_text(limit: &GlobalLimit) -> String {
    let mut parts = Vec::new();
    if limit.download_bps > 0.0 {
        parts.push(format!("Download {}", network_rate_value(limit.download_bps)));
    }
    if limit.upload_bps > 0.0 {
        parts.push(format!("Upload {}", network_rate_value(limit.upload_bps)));
    }
    parts.push(if limit.include_lan { "internet and local network".into() } else { "internet only".into() });
    parts.join(" · ")
}

/// A live speed: three figures at most, in bits like the limits.
fn speed_text(bits: f64) -> String {
    let (value, unit) = if bits >= 1e9 { (bits / 1e9, "Gbps") } else if bits >= 1e6 { (bits / 1e6, "Mbps") } else { (bits / 1e3, "Kbps") };
    let decimals = if value >= 100.0 || value == 0.0 { 0 } else if value >= 10.0 { 1 } else { 2 };
    format!("{} {unit}", to_fixed(value, decimals))
}

fn per_second(value: f64) -> String {
    format!("{}/s", locale_number(value.round()))
}

fn delay_text(value: f64) -> String {
    format!("{} ms", to_fixed(value, if value > 0.0 && value < 10.0 { 1 } else { 0 }))
}

/// A round number at or above `value` for the top of a graph.
pub fn nice_ceiling(value: f64, minimum: f64) -> f64 {
    let value = value.max(minimum);
    let scale = 10f64.powf(value.log10().floor());
    [1.0, 2.0, 5.0, 10.0].iter().map(|step| step * scale).find(|top| *top >= value * 0.999).unwrap_or(value)
}

struct Line {
    label: &'static str,
    color: Color32,
    value: fn(&EnginePoint) -> f64,
}

struct Graph {
    title: &'static str,
    help: &'static str,
    lines: Vec<Line>,
    text: fn(f64) -> String,
    /// The smallest full scale, so a quiet graph does not magnify noise.
    minimum: f64,
    /// Limits to mark when the traffic comes near them.
    marks: Vec<(f64, Color32)>,
}

type Section = (&'static str, Vec<(&'static str, String, &'static str)>);

fn sections(app: &PulseApp) -> [Section; 3] {
    let engine = &app.network_driver;
    let n = locale_number;
    let lookups = engine.route_cache_hits + engine.route_cache_misses;
    let shaping = &app.settings.network_shaping;
    let time = |value: f64| if value != 0.0 { format!("{} ms", n(value)) } else { "—".into() };
    [
        (
            "How it is set up",
            vec![
                ("Limiting type", if !engine.running { "Off".into() } else if engine.queue_mode.is_empty() { shaping.kind().title.into() } else { engine.queue_mode.clone() }, shaping.kind().summary),
                ("Profile", shaping.profile_title().into(), "Set under Settings, Network, Network Control."),
                (
                    "Traffic it handles",
                    match engine.capture_mode.as_str() {
                        "whole-pc" => "All traffic".into(),
                        "policy-flows" => "Limited apps only".into(),
                        "fallback-all" => "All traffic (fallback)".into(),
                        _ => "None right now".into(),
                    },
                    "Which traffic passes through the packet engine.",
                ),
                (
                    "Apps without a limit",
                    match (engine.capture_mode.as_str(), engine.unmanaged_bypass) {
                        ("whole-pc", _) => "Share the global limit".into(),
                        (_, true) => "Untouched".into(),
                        _ => "Passed through".into(),
                    },
                    "Untouched traffic stays inside Windows and never reaches the engine.",
                ),
                ("Delay target", time(engine.target_ms), "When packets keep waiting longer than this, some are dropped so the sender slows down. Only FQ-CoDel and FQ-PIE have one."),
                ("Burst / queue size", format!("{} / {}", time(engine.burst_ms), time(engine.buffer_ms)), "How much may leave at once, and how much may wait, as time at the limit's speed."),
                ("Receive / send workers", format!("{} / {}", n(engine.receive_workers), n(engine.scheduler_workers)), "Threads that take packets in, and threads that send held packets on."),
            ],
        ),
        (
            "Right now",
            vec![
                ("Connections waiting", n(engine.active_flows), "Connections with packets held back at this moment."),
                ("Data waiting", format_bytes(engine.queued_bytes), "How much is held back at this moment."),
                ("Ports of limited apps", n(engine.capture_ports), "Network ports that belong to apps with their own limit."),
                ("Packets per read", locale_decimal(engine.average_batch_size), "Average number of packets taken in at once."),
                ("Packets per send", locale_decimal(engine.average_scheduler_batch_size), "Average number of held packets sent on at once."),
                ("App lookup hits", if lookups > 0.0 { format!("{}%", (engine.route_cache_hits / lookups * 100.0).round()) } else { "—".into() }, "How often a packet's app was already known (route cache)."),
            ],
        ),
        (
            "Since the engine started",
            vec![
                ("Connections seen", n(engine.observed_flows), "Every connection opened on this PC since then."),
                ("Packets under a limit", n(engine.policy_matched_packets), "Packets that had a global or per-app limit to follow."),
                ("Matched to an app", n(engine.mapped_packets), "Packets the engine could tell belonged to a particular app."),
                ("Sent straight on", n(engine.fast_path_packets), "Packets that did not have to wait."),
                ("Held back first", n(engine.queued_policy_packets), "Packets that waited their turn to stay within a limit."),
                ("Dropped to cut delay", n(engine.aqm_dropped_packets), "Removed on purpose so a sender slows down."),
                ("Marked instead (ECN)", n(engine.marked_packets), "Packets that asked their sender to slow down without being dropped."),
                ("Dropped, queue full", n((engine.dropped_packets - engine.aqm_dropped_packets).max(0.0)), "Overflow drops: more arrived than the limit could hold."),
                ("Send / filter errors", format!("{} / {}", n(engine.send_failures), n(engine.capture_rebuild_failures)), "Packets Windows refused, and filter updates that failed. Both should stay at 0."),
            ],
        ),
    ]
}

fn engine_summary(app: &PulseApp) -> String {
    let engine = &app.network_driver;
    if !engine.running {
        return "Off. Connections can still be watched, but speed limits are not enforced.".into();
    }
    match engine.capture_mode.as_str() {
        "idle" | "" => "Running, with nothing to limit. All traffic stays in Windows.".into(),
        mode => {
            let scope = if mode == "whole-pc" { "Limiting all traffic" } else { "Limiting selected apps" };
            match app.engine_points.back() {
                Some(point) => format!("{scope} · ↓ {} · ↑ {}", speed_text(point.download), speed_text(point.upload)),
                None => scope.into(),
            }
        }
    }
}

impl PulseApp {
    /// The global bandwidth limit: what it is, its state, and a switch.
    pub fn global_limit_card(&mut self, ui: &mut Ui, theme: &Theme) {
        let size = body(theme);
        let width = ui.available_width();
        let height = (size + 2.0) * 1.25 + 4.0 + size * 1.25 + 28.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let painter = ui.painter().clone();
        panel(&painter, theme, rect);
        let limit = self.global_limit.clone();
        let enabled = !self.global_limit_busy;
        let right = rect.right() - 16.0;
        let switch_rect = Rect::from_center_size(Pos2::new(right - 17.0, rect.center().y), Vec2::new(34.0, 18.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(switch_rect));
        if w::switch(&mut child, theme, Id::unique("pulse-global-limit"), limit.active(), enabled).clicked() {
            if limit.active() {
                self.apply_global_limit(GlobalLimit { enabled: false, ..limit.clone() });
            } else if limit.has_amount() {
                self.apply_global_limit(GlobalLimit { enabled: true, ..limit.clone() });
            } else {
                self.open_global_limit();
            }
        }
        let label = if limit.has_amount() { "Change limit" } else { "Set limit" };
        let button_width = w::button_width(&painter, label, size);
        let button_height = w::button_height(size);
        let button = Rect::from_min_size(Pos2::new(switch_rect.left() - 14.0 - button_width, rect.center().y - button_height / 2.0), Vec2::new(button_width, button_height));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(button));
        if w::button_sized(&mut child, theme, label, Kind::Secondary, enabled, size, Some(button_width)).clicked() {
            self.open_global_limit();
        }
        let left = rect.left() + 16.0;
        let text_width = button.left() - 14.0 - left;
        let (detail, color) = if self.global_limit_busy {
            ("Applying…".to_owned(), theme.muted)
        } else if !limit.active() {
            let saved = if limit.has_amount() { format!("Off · {}", limit_text(&limit)) } else { "Off. Caps everything this PC downloads and uploads; per-app limits keep working inside it.".into() };
            (saved, theme.muted)
        } else if !self.network_driver.running {
            (format!("{} · not enforced while the packet engine is off", limit_text(&limit)), theme::ALERT)
        } else {
            (limit_text(&limit), theme.text)
        };
        w::text(&painter, Pos2::new(left, rect.top() + 14.0), Align2::LEFT_TOP, "Global bandwidth limit", font(size + 2.0, 700), theme.text, text_width);
        w::text(&painter, Pos2::new(left, rect.top() + 14.0 + (size + 2.0) * 1.25 + 4.0), Align2::LEFT_TOP, &detail, font(size, 400), color, text_width);
    }

    pub fn engine_telemetry(&mut self, ui: &mut Ui, theme: &Theme) {
        let size = body(theme);
        let width = ui.available_width();
        let open = self.network_engine_open;
        let pad = 16.0;
        let gap = 12.0;
        let inner = width - pad * 2.0;
        // Four graphs in a row on a wide window, otherwise two by two.
        let columns = if inner >= 1500.0 { 4 } else if inner >= 620.0 { 2 } else { 1 };
        let graph_rows = 4usize.div_ceil(columns);
        let graph_height = 190.0;
        let sections = sections(self);
        let section_columns = if inner >= 900.0 { 3 } else { 1 };
        let row_height = (size * 1.25 + 9.0).round();
        let heading = (size + 1.0) * 1.25 + 10.0;
        let section_height = |section: &Section| 14.0 * 2.0 + heading + section.1.len() as f32 * row_height;
        let sections_height = if section_columns == 1 {
            sections.iter().map(section_height).sum::<f32>() + gap * 2.0
        } else {
            sections.iter().map(section_height).fold(0.0, f32::max)
        };
        let graphs_height = graph_rows as f32 * graph_height + (graph_rows as f32 - 1.0) * gap;
        let summary_height = 14.0 + (size + 2.0) * 1.25 + 4.0 + size * 1.25 + 14.0;
        let body_height = if open { 1.0 + pad + graphs_height + gap + sections_height + pad } else { 0.0 };
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, summary_height + body_height), Sense::hover());
        let painter = ui.painter().clone();
        panel(&painter, theme, rect);
        let summary = Rect::from_min_size(rect.min, Vec2::new(width, summary_height));
        let response = ui.interact(summary, Id::unique("pulse-engine-telemetry"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if response.clicked() {
            self.network_engine_open = !open;
        }
        w::text(&painter, Pos2::new(rect.left() + pad, rect.top() + 14.0), Align2::LEFT_TOP, "Packet engine", font(size + 2.0, 700), theme.text, width - 70.0);
        w::text(&painter, Pos2::new(rect.left() + pad, rect.top() + 14.0 + (size + 2.0) * 1.25 + 4.0), Align2::LEFT_TOP, &engine_summary(self), font(size, 400), theme.muted, width - 70.0);
        let chevron = Pos2::new(rect.right() - pad - 6.0, summary.center().y);
        w::chevron(&painter, chevron, 12.0, if open { -std::f32::consts::FRAC_PI_2 } else { std::f32::consts::FRAC_PI_2 }, if open { theme.accent } else { theme.muted });
        if !open {
            return;
        }
        w::hline(&painter, rect.left(), rect.right(), summary.bottom(), theme.border);
        let top = summary.bottom() + 1.0 + pad;
        let left = rect.left() + pad;

        // The limits that apply to everything in the graph; per-app ones would not fit one line.
        let limit = &self.global_limit;
        let marks = if limit.active() && self.network_driver.running {
            [(limit.download_bps, theme::DOWNLOAD), (limit.upload_bps, theme::UPLOAD)].into_iter().filter(|(bps, _)| *bps > 0.0).collect()
        } else {
            Vec::new()
        };
        let graphs = [
            Graph {
                title: "Speed",
                help: "Traffic that passed through the packet engine. Traffic without any limit does not.",
                lines: vec![
                    Line { label: "Download", color: theme::DOWNLOAD, value: |p| p.download },
                    Line { label: "Upload", color: theme::UPLOAD, value: |p| p.upload },
                ],
                text: speed_text,
                minimum: 1e6,
                marks,
            },
            Graph {
                title: "Packets",
                help: "How many packets could go straight on, and how many had to wait to stay within a limit.",
                lines: vec![
                    Line { label: "Sent straight on", color: theme.accent, value: |p| p.direct },
                    Line { label: "Held back first", color: theme::PURPLE, value: |p| p.held },
                ],
                text: per_second,
                minimum: 10.0,
                marks: Vec::new(),
            },
            Graph {
                title: "Waiting time",
                help: "How long the packet at the front of the slowest queue has been waiting.",
                lines: vec![Line { label: "Longest wait", color: theme::ORANGE, value: |p| p.delay_ms }],
                text: delay_text,
                minimum: 10.0,
                marks: Vec::new(),
            },
            Graph {
                title: "Dropped packets",
                help: "Packets dropped so senders slow down to the limit. Some drops are normal while a limit is reached.",
                lines: vec![Line { label: "Dropped", color: theme::DANGER, value: |p| p.dropped }],
                text: per_second,
                minimum: 10.0,
                marks: Vec::new(),
            },
        ];
        let smooth = bus::motion::get().enabled;
        let now = Instant::now();
        let now = if smooth { now.checked_sub(GRAPH_LAG).unwrap_or(now) } else { now };
        let graph_width = (inner - gap * (columns as f32 - 1.0)) / columns as f32;
        for (index, graph) in graphs.iter().enumerate() {
            let min = Pos2::new(left + (index % columns) as f32 * (graph_width + gap), top + (index / columns) as f32 * (graph_height + gap));
            self.engine_graph(ui, theme, Rect::from_min_size(min, Vec2::new(graph_width, graph_height)), graph, index, now);
        }

        let mut y = top + graphs_height + gap;
        let section_width = (inner - gap * (section_columns as f32 - 1.0)) / section_columns as f32;
        for (index, section) in sections.iter().enumerate() {
            let height = if section_columns == 1 { section_height(section) } else { sections_height };
            let x = left + (index % section_columns) as f32 * (section_width + gap);
            let card = Rect::from_min_size(Pos2::new(x, y), Vec2::new(section_width, height));
            w::boxed(&painter, card, 8.0, theme.surface2, theme.border);
            w::text(&painter, Pos2::new(card.left() + 14.0, card.top() + 14.0), Align2::LEFT_TOP, section.0, font(size + 1.0, 700), theme.text, section_width - 28.0);
            let mut row_top = card.top() + 14.0 + heading;
            for (row, (label, value, help)) in section.1.iter().enumerate() {
                let line = Rect::from_min_size(Pos2::new(card.left() + 14.0, row_top), Vec2::new(section_width - 28.0, row_height));
                w::hline(&painter, line.left(), line.right(), line.top(), theme.border);
                let painted = w::text(&painter, Pos2::new(line.right(), line.center().y), Align2::RIGHT_CENTER, value, font(size, 700), theme.text, line.width() * 0.6);
                w::text(&painter, Pos2::new(line.left(), line.center().y), Align2::LEFT_CENTER, label, font(size, 400), theme.muted, painted.left() - 10.0 - line.left());
                ui.interact(line, Id::unique(("pulse-engine-row", index, row)), Sense::hover()).on_hover_text(*help);
                row_top += row_height;
            }
            if section_columns == 1 {
                y += height + gap;
            }
        }
        // Keep the graphs sliding between readings, but only while they can be seen.
        let graphs_rect = Rect::from_min_size(Pos2::new(left, top), Vec2::new(inner, graphs_height));
        if self.network_driver.running && self.engine_points.len() > 1 && ui.is_rect_visible(graphs_rect) {
            ui.ctx().request_repaint_after(if smooth { GRAPH_FRAME } else { Duration::from_millis(500) });
        }
    }

    fn engine_graph(&self, ui: &mut Ui, theme: &Theme, card: Rect, graph: &Graph, index: usize, now: Instant) {
        let size = body(theme);
        let sub = small(theme);
        let painter = ui.painter().clone();
        w::boxed(&painter, card, 8.0, theme.surface2, theme.border);
        let left = card.left() + 14.0;
        let right = card.right() - 14.0;
        let title = w::text(&painter, Pos2::new(left, card.top() + 12.0), Align2::LEFT_TOP, graph.title, font(size + 1.0, 700), theme.text, card.width() / 2.0);
        ui.interact(title.expand(3.0), Id::unique(("pulse-engine-graph-title", index)), Sense::hover()).on_hover_text(graph.help);

        // Legend with the latest values; the coloured mark carries the line's identity.
        let latest = self.engine_points.back();
        let mut x = left;
        let legend_y = title.bottom() + 5.0 + size * 0.625;
        for line in &graph.lines {
            painter.rect_filled(Rect::from_center_size(Pos2::new(x + 6.0, legend_y), Vec2::new(12.0, 3.0)), 1.5, line.color);
            let label = w::text(&painter, Pos2::new(x + 18.0, legend_y), Align2::LEFT_CENTER, line.label, font(sub, 400), theme.muted, (right - x - 18.0).max(0.0));
            let value = latest.map_or_else(|| "—".to_owned(), |point| (graph.text)((line.value)(point)));
            let value = w::text(&painter, Pos2::new(label.right() + 6.0, legend_y), Align2::LEFT_CENTER, &value, font(size, 700), theme.text, (right - label.right() - 6.0).max(0.0));
            x = value.right() + 18.0;
        }

        let plot = Rect::from_min_max(Pos2::new(left, legend_y + size * 0.625 + 20.0), Pos2::new(right, card.bottom() - 12.0 - sub * 1.25 - 3.0));
        let window = ENGINE_WINDOW.as_secs_f32();
        // Seconds before the right edge; negative for a reading that has yet to slide in.
        let age = |point: &EnginePoint| now.saturating_duration_since(point.at).as_secs_f32() - point.at.saturating_duration_since(now).as_secs_f32();
        let place = |point: &EnginePoint| plot.right() - age(point) / window * plot.width();
        let peak = self.engine_points.iter().flat_map(|point| graph.lines.iter().map(move |line| (line.value)(point))).fold(0.0, f64::max);
        // A limit joins the scale once traffic comes near it; far below, it would flatten the lines.
        let marks: Vec<&(f64, Color32)> = graph.marks.iter().filter(|(limit, _)| peak >= limit * 0.4 || *limit <= peak).collect();
        let top = nice_ceiling(marks.iter().map(|(limit, _)| *limit).fold(peak, f64::max), graph.minimum);
        // A new scale eases in, so the lines do not jump when a peak comes or goes.
        let scale = ui.ctx().animate_value_with_time(Id::unique(("pulse-engine-scale", index)), top as f32, bus::motion::dur(0.35)).max(f32::MIN_POSITIVE) as f64;
        let height = |value: f64| plot.bottom() - (value / scale).clamp(0.0, 1.0) as f32 * plot.height();
        for step in 0..=2 {
            w::hline(&painter, plot.left(), plot.right(), plot.top() + plot.height() * step as f32 / 2.0, theme.border);
        }
        w::text(&painter, Pos2::new(plot.right(), plot.top() - 2.0), Align2::RIGHT_BOTTOM, &(graph.text)(top), font(sub, 400), theme.muted, 120.0);
        w::text(&painter, Pos2::new(plot.left(), plot.bottom() + 3.0), Align2::LEFT_TOP, "60 seconds ago", font(sub, 400), theme.muted, 120.0);
        w::text(&painter, Pos2::new(plot.right(), plot.bottom() + 3.0), Align2::RIGHT_TOP, "now", font(sub, 400), theme.muted, 60.0);
        if self.engine_points.len() < 2 {
            let message = if self.network_driver.running { "Collecting…" } else { "The packet engine is off" };
            w::text(&painter, plot.center(), Align2::CENTER_CENTER, message, font(size, 400), theme.muted, plot.width());
            return;
        }
        let clip = painter.with_clip_rect(plot.expand2(Vec2::new(0.0, 2.0)).intersect(painter.clip_rect()));
        for (limit, color) in marks {
            let y = height(*limit);
            clip.hline(plot.x_range(), y, Stroke::new(1.0, alpha(*color, 0.75)));
            let galley = painter.layout_no_wrap(format!("Limit {}", network_rate_value(*limit)), font(sub, 600), theme.muted);
            // Below the line, where it cannot run into the scale label.
            clip.galley(Pos2::new(plot.left() + 4.0, y + 2.0), galley, theme.muted);
        }
        for line in &graph.lines {
            let mut run: Vec<Pos2> = Vec::new();
            let mut previous: Option<Instant> = None;
            let flush = |run: &mut Vec<Pos2>| {
                if run.len() > 1 {
                    if graph.lines.len() == 1 {
                        let mut mesh = egui::Mesh::default();
                        for pair in run.windows(2) {
                            let base = mesh.vertices.len() as u32;
                            for corner in [pair[0], pair[1], Pos2::new(pair[1].x, plot.bottom()), Pos2::new(pair[0].x, plot.bottom())] {
                                mesh.colored_vertex(corner, alpha(line.color, 0.1));
                            }
                            mesh.add_triangle(base, base + 1, base + 2);
                            mesh.add_triangle(base, base + 2, base + 3);
                        }
                        clip.add(Shape::mesh(mesh));
                    }
                    clip.add(Shape::line(std::mem::take(run), Stroke::new(2.0, line.color)));
                }
                run.clear();
            };
            for point in &self.engine_points {
                // Time without readings (the window was minimized) stays empty.
                if previous.is_some_and(|at| point.at.duration_since(at).as_secs_f32() > 4.0) {
                    flush(&mut run);
                }
                previous = Some(point.at);
                run.push(Pos2::new(place(point), height((line.value)(point))));
            }
            flush(&mut run);
        }

        // Crosshair and values of the nearest second.
        let response = ui.interact(plot, Id::unique(("pulse-engine-graph", index)), Sense::hover());
        let Some(pointer) = response.hover_pos() else { return };
        let Some(point) = self.engine_points.iter().filter(|point| age(point) >= 0.0).min_by(|a, b| (place(a) - pointer.x).abs().total_cmp(&(place(b) - pointer.x).abs())) else { return };
        let x = place(point);
        if (x - pointer.x).abs() > 30.0 || x < plot.left() {
            return;
        }
        clip.vline(x, plot.y_range(), Stroke::new(1.0, theme.border_strong));
        for line in &graph.lines {
            painter.circle(Pos2::new(x, height((line.value)(point))), 4.0, line.color, Stroke::new(2.0, theme.surface2));
        }
        let seconds = age(point) as u64;
        let mut text = if seconds == 0 { "Now".to_owned() } else { format!("{seconds} s ago") };
        for line in &graph.lines {
            text.push_str(&format!("\n{}: {}", line.label, (graph.text)((line.value)(point))));
        }
        response.on_hover_text_at_pointer(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_and_labels() {
        assert_eq!(nice_ceiling(0.0, 10.0), 10.0);
        assert_eq!(nice_ceiling(130.0, 10.0), 200.0);
        assert_eq!(nice_ceiling(100e6, 1e6), 100e6);
        assert_eq!(nice_ceiling(510e6, 1e6), 1e9);
        assert_eq!(speed_text(0.0), "0 Kbps");
        assert_eq!(speed_text(94_500_000.0), "94.5 Mbps");
        assert_eq!(speed_text(1.25e9), "1.25 Gbps");
        let limit = GlobalLimit { enabled: true, upload_bps: 0.0, download_bps: 5e7, include_lan: false };
        assert_eq!(limit_text(&limit), "Download 50 Mbps · internet only");
    }

    #[test]
    fn readings_become_rates() {
        use crate::model::DriverStatus;
        let before = DriverStatus { download_bytes: 1000.0, fast_path_packets: 10.0, ..Default::default() };
        let after = DriverStatus { download_bytes: 251_000.0, fast_path_packets: 30.0, ..Default::default() };
        let point = crate::app::engine_point(&before, &after, Instant::now(), 2.0).unwrap();
        assert_eq!(point.download, 1_000_000.0);
        assert_eq!(point.direct, 10.0);
        // A restarted engine counts from zero again.
        assert!(crate::app::engine_point(&after, &before, Instant::now(), 1.0).is_none());
    }
}
