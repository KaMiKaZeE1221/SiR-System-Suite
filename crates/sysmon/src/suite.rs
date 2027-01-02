//! SiR System Suite shell: one navigation for the System Monitor, Task Manager and
//! Latency Monitor parts, plus the suite's own state and first-launch migration.
//!
//! The System Monitor part owns the window (title bar, tray, single instance,
//! overlay, watchdog), as it did as its own app. The Task Manager and Latency
//! Monitor parts run embedded: they keep all their pages and background work,
//! and the shell decides which part's page is on screen.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Align2, Color32, CornerRadius, Id, Pos2, Rect, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};

use crate::{NativeMonitorApp, View};

/// One entry in the suite navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum SuitePage {
    Dashboard,
    FanControl,
    Processes,
    Performance,
    AppHistory,
    Users,
    Details,
    Services,
    Latency,
    Targets,
    Logging,
    NetworkControl,
    MonitorSettings,
    SystemSettings,
    NetworkSettings,
    /// Settings that apply to the whole suite: theme, start-up, tray, updates, backup.
    GeneralSettings,
}

/// Which part draws the content area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Monitor,
    Tasks,
    Latency,
}

impl SuitePage {
    pub fn part(self) -> Part {
        match self {
            Self::Dashboard | Self::FanControl | Self::MonitorSettings | Self::GeneralSettings => Part::Monitor,
            Self::Processes
            | Self::Performance
            | Self::AppHistory
            | Self::Users
            | Self::Details
            | Self::Services
            | Self::NetworkControl
            | Self::SystemSettings => Part::Tasks,
            Self::Latency | Self::Targets | Self::Logging | Self::NetworkSettings => Part::Latency,
        }
    }

    fn task_page(self) -> Option<taskmgr::Page> {
        Some(match self {
            Self::Processes => taskmgr::Page::Processes,
            Self::Performance => taskmgr::Page::Performance,
            Self::AppHistory => taskmgr::Page::History,
            Self::Users => taskmgr::Page::Users,
            Self::Details => taskmgr::Page::Details,
            Self::Services => taskmgr::Page::Services,
            Self::NetworkControl => taskmgr::Page::Network,
            Self::SystemSettings => taskmgr::Page::Settings,
            _ => return None,
        })
    }

    fn latency_view(self) -> Option<latency::View> {
        Some(match self {
            Self::Latency => latency::View::Overview,
            Self::Targets => latency::View::Targets,
            Self::Logging => latency::View::Logging,
            Self::NetworkSettings => latency::View::Settings,
            _ => return None,
        })
    }

    /// Bootstrap icon and label.
    fn nav(self) -> (&'static str, &'static str) {
        match self {
            Self::Dashboard => ("\u{F580}", "Dashboard"),
            Self::FanControl => ("\u{F670}", "Fan Control"),
            Self::Processes => ("\u{F6D2}", "Processes"),
            Self::Performance => ("\u{F673}", "Performance"),
            Self::AppHistory => ("\u{F292}", "App history"),
            Self::Users => ("\u{F4CF}", "Users"),
            Self::Details => ("\u{F477}", "Details"),
            Self::Services => ("\u{F3E3}", "Services"),
            Self::Latency => ("\u{F1D6}", "Latency"),
            Self::Targets => ("\u{F1DE}", "Targets"),
            Self::Logging => ("\u{F444}", "Logging"),
            Self::NetworkControl => ("\u{F53B}", "Network Control"),
            Self::MonitorSettings => ("\u{F56B}", "Monitor"),
            Self::SystemSettings => ("\u{F6A6}", "System"),
            Self::NetworkSettings => ("\u{F3EF}", "Network"),
            Self::GeneralSettings => ("\u{F3E5}", "General"),
        }
    }
}

const GROUPS: [(&str, &[SuitePage]); 4] = [
    ("MONITOR", &[SuitePage::Dashboard, SuitePage::FanControl]),
    (
        "SYSTEM",
        &[
            SuitePage::Processes,
            SuitePage::Performance,
            SuitePage::AppHistory,
            SuitePage::Users,
            SuitePage::Details,
            SuitePage::Services,
        ],
    ),
    (
        "NETWORK",
        &[SuitePage::Latency, SuitePage::Targets, SuitePage::Logging, SuitePage::NetworkControl],
    ),
    (
        "SETTINGS",
        &[SuitePage::GeneralSettings, SuitePage::MonitorSettings, SuitePage::SystemSettings, SuitePage::NetworkSettings],
    ),
];

/// `%APPDATA%\SiR System Suite\suite.json`: the shell's own choices.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SuiteState {
    pub page: SuitePage,
    pub nav_collapsed: bool,
    /// The tab last open on each settings page.
    pub monitor_tab: String,
    pub system_tab: String,
    pub network_tab: String,
    pub general_tab: String,
    /// True while the Monitor part shows the General settings page, not Monitor settings.
    pub general_open: bool,
    /// Navigation groups the user folded away, by caption.
    pub closed_groups: Vec<String>,
    /// Sensor Selection groups left open in Monitor settings (all start closed).
    pub open_sensor_groups: Vec<String>,
}

impl Default for SuiteState {
    fn default() -> Self {
        Self { page: SuitePage::Dashboard, nav_collapsed: false, monitor_tab: String::new(), system_tab: String::new(), network_tab: String::new(), general_tab: String::new(), general_open: false, closed_groups: Vec::new(), open_sensor_groups: Vec::new() }
    }
}

impl SuiteState {
    fn path() -> PathBuf {
        crate::platform::suite_dir().join("suite.json")
    }

    pub fn load() -> Self {
        let mut state: Self = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        if let Some(page) = START_PAGE.get() {
            state.page = *page;
        }
        state
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }
}

static START_PAGE: std::sync::OnceLock<SuitePage> = std::sync::OnceLock::new();

/// Opens this page at start-up instead of the last one, and shows the window
/// even when the suite is set to start minimized.
pub(crate) fn set_start_page(page: SuitePage) {
    let _ = START_PAGE.set(page);
}

pub(crate) fn start_page_forced() -> bool {
    START_PAGE.get().is_some()
}

/// The parts' settings folders inside the suite folder.
pub(crate) fn tasks_dir() -> PathBuf {
    crate::platform::suite_dir().join("tasks")
}

pub(crate) fn latency_dir() -> PathBuf {
    crate::platform::suite_dir().join("latency")
}

fn read_json(path: &Path) -> serde_json::Value {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(text.trim_start_matches('\u{feff}')).ok())
        .unwrap_or(serde_json::Value::Null)
}

/// The part files a suite backup carries: (key in the backup, file).
fn part_files() -> [(&'static str, PathBuf); 3] {
    [
        ("system", tasks_dir().join("ui-settings.json")),
        ("systemBehavior", tasks_dir().join("behavior.json")),
        ("network", latency_dir().join("settings.json")),
    ]
}

/// Adds the System and Network settings to an exported Monitor settings file, so
/// one file backs up the whole suite.
pub(crate) fn add_parts_to_export(path: &Path) -> std::io::Result<()> {
    let mut document = read_json(path);
    let Some(object) = document.as_object_mut() else {
        return Ok(());
    };
    let mut parts = serde_json::Map::new();
    for (key, file) in part_files() {
        parts.insert(key.to_owned(), read_json(&file));
    }
    parts.insert("suiteVersion".to_owned(), env!("CARGO_PKG_VERSION").into());
    object.insert("suite".to_owned(), serde_json::Value::Object(parts));
    let text = serde_json::to_vec_pretty(&document).map_err(std::io::Error::other)?;
    std::fs::write(path, text)
}

fn staged_import() -> PathBuf {
    crate::platform::suite_dir().join("pending-import.json")
}

/// Keeps the System and Network settings of an imported backup until the next
/// start, when they are written before those parts load (so nothing running can
/// write over them). Returns false when the backup holds none.
pub(crate) fn stage_parts_import(parts: &serde_json::Value) -> bool {
    let has_any = part_files().iter().any(|(key, _)| parts.get(*key).is_some_and(|value| value.is_object()));
    has_any
        && serde_json::to_vec_pretty(parts)
            .ok()
            .is_some_and(|text| std::fs::write(staged_import(), text).is_ok())
}

fn apply_staged_import() {
    let path = staged_import();
    let parts = read_json(&path);
    let _ = std::fs::remove_file(&path);
    for (key, file) in part_files() {
        if let Some(value) = parts.get(key).filter(|value| value.is_object()) {
            if let Some(parent) = file.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(text) = serde_json::to_vec_pretty(value) {
                let _ = std::fs::write(&file, text);
            }
        }
    }
}

/// Called once at start-up, before any part reads its settings: the parts run
/// embedded, each with its own folder inside the suite folder, and on the first
/// launch those folders are filled from the separately installed apps.
pub(crate) fn prepare() {
    bus::set_embedded(true);
    taskmgr::set_config_dir(tasks_dir());
    migrate_first_launch();
    apply_staged_import();
}

/// Copies settings from the three separate apps the first time each part starts.
/// The originals are never changed, and a part that already has settings in the
/// suite folder is left alone.
fn migrate_first_launch() {
    let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) else {
        return;
    };
    if std::env::var_os("SIR_SUITE_USER_DATA").is_some_and(|value| !value.is_empty()) {
        // Test runs use a scratch folder and never import the user's settings.
        return;
    }
    // System Monitor 2.x (native), its settings, behaviour and sensor catalog.
    copy_part(
        &[appdata.join("com.sir.systemmonitor.native")],
        &crate::platform::config_dir(),
        "native-settings.json",
        &["Logs", "Recovery", "cache"],
    );
    // Task Manager 1.x (and Pulse before it).
    copy_part(
        &[appdata.join("SiR Task Manager"), appdata.join("Pulse")],
        &tasks_dir(),
        "ui-settings.json",
        &[],
    );
    // Latency Monitor 1.4+ (and NetPulse before it). Log files stay where they are.
    copy_part(
        &[appdata.join("SiR Latency Monitor"), appdata.join("NetPulse")],
        &latency_dir(),
        "settings.json",
        &[&["logs"][..], crate::cache::electron_leftover_names()].concat(),
    );
}

fn copy_part(sources: &[PathBuf], target: &Path, marker: &str, skip: &[&str]) {
    if target.join(marker).exists() {
        return;
    }
    let Some(source) = sources.iter().find(|folder| folder.join(marker).is_file()) else {
        return;
    };
    let _ = copy_tree(source, target, skip);
}

fn copy_tree(from: &Path, to: &Path, skip: &[&str]) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if skip.iter().any(|skipped| name.to_string_lossy().eq_ignore_ascii_case(skipped)) {
            continue;
        }
        let target = to.join(&name);
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_tree(&entry.path(), &target, &[])?;
        } else if kind.is_file() && !target.exists() {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

impl NativeMonitorApp {
    /// The page currently on screen, as the navigation shows it.
    pub(crate) fn current_page(&self) -> SuitePage {
        match self.part {
            Part::Monitor => {
                if self.settings.settings_open && self.suite_state.general_open {
                    SuitePage::GeneralSettings
                } else if self.settings.settings_open {
                    SuitePage::MonitorSettings
                } else if self.view == View::FanControl {
                    SuitePage::FanControl
                } else {
                    SuitePage::Dashboard
                }
            }
            Part::Tasks => match self.tasks.page {
                taskmgr::Page::Processes => SuitePage::Processes,
                taskmgr::Page::Performance => SuitePage::Performance,
                taskmgr::Page::History => SuitePage::AppHistory,
                taskmgr::Page::Users => SuitePage::Users,
                taskmgr::Page::Details => SuitePage::Details,
                taskmgr::Page::Services => SuitePage::Services,
                taskmgr::Page::Network => SuitePage::NetworkControl,
                taskmgr::Page::Settings => SuitePage::SystemSettings,
            },
            Part::Latency => match self.latency.app.view() {
                latency::View::Overview => SuitePage::Latency,
                latency::View::Targets => SuitePage::Targets,
                latency::View::Logging => SuitePage::Logging,
                latency::View::Settings => SuitePage::NetworkSettings,
            },
        }
    }

    pub(crate) fn open_page(&mut self, ctx: &egui::Context, page: SuitePage) {
        let part = page.part();
        if part == Part::Monitor && self.part != Part::Monitor {
            // The other parts set their own egui visuals while they were on screen.
            self.appearance_key.clear();
        }
        self.part = part;
        match page {
            SuitePage::Dashboard => {
                self.view = View::Dashboard;
                if self.settings.settings_open {
                    self.settings.settings_open = false;
                    self.mark_dirty();
                }
            }
            SuitePage::FanControl => {
                self.view = View::FanControl;
                if self.settings.settings_open {
                    self.settings.settings_open = false;
                    self.mark_dirty();
                }
            }
            SuitePage::MonitorSettings | SuitePage::GeneralSettings => {
                self.suite_state.general_open = page == SuitePage::GeneralSettings;
                if !self.settings.settings_open {
                    self.settings.settings_open = true;
                    self.mark_dirty();
                }
            }
            _ => {}
        }
        if let Some(task_page) = page.task_page() {
            self.tasks.navigate(task_page);
        }
        if let Some(view) = page.latency_view() {
            self.latency.app.open_view(view, ctx);
        }
        self.tasks.set_visible(self.part == Part::Tasks && !self.window_hidden, self.window_hidden);
        if self.suite_state.page != page {
            bus::log::debug("Suite", format!("Opened {}", page.nav().1));
        }
        self.suite_state.page = page;
        self.suite_state.save();
        ctx.request_repaint();
    }

    /// The navigation column on the left of every page.
    pub(crate) fn suite_nav(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let theme = self.theme.clone();
        let rect = ui.max_rect();
        let painter = ui.painter().clone();
        // Labels show while the column is wider than its collapsed size; they fade
        // out as it slides shut and in as it opens.
        let collapse_t = self.nav_collapse_t(&ctx);
        let collapsed = collapse_t > 0.5;
        let label_alpha = (1.0 - collapse_t * 2.0).clamp(0.0, 1.0);
        let label_painter = {
            let mut painter = ui.painter().clone();
            painter.multiply_opacity(label_alpha);
            painter
        };
        painter.rect_filled(rect, 0.0, theme.header_bg);
        painter.vline(
            rect.right() - 0.5,
            rect.top()..=rect.bottom(),
            Stroke::new(1.0, theme.title_sep),
        );

        // Brand
        let brand_h = 78.0;
        let mark_size = 34.0;
        let mark = Rect::from_center_size(
            Pos2::new(
                if collapsed { rect.center().x } else { rect.left() + 16.0 + mark_size / 2.0 },
                rect.top() + brand_h / 2.0,
            ),
            Vec2::splat(mark_size),
        );
        if let Some(logo) = &self.logo {
            painter.image(
                logo.id(),
                mark,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        if !collapsed {
            let x = mark.right() + 10.0;
            let painter = &label_painter;
            painter.text(
                Pos2::new(x, mark.center().y - 8.0),
                Align2::LEFT_CENTER,
                "SiR",
                crate::theme::Theme::fixed_bold(16.0),
                theme.title,
            );
            painter.text(
                Pos2::new(x, mark.center().y + 9.0),
                Align2::LEFT_CENTER,
                "SYSTEM SUITE",
                crate::theme::Theme::fixed_semibold(10.5),
                theme.muted,
            );
        }

        let current = self.current_page();
        let pad = if collapsed { 8.0 } else { 12.0 };
        let (x0, x1) = (rect.left() + pad, rect.right() - pad);
        let mut y = rect.top() + brand_h + 4.0;
        let footer_h = 44.0;
        let items_bottom = rect.bottom() - footer_h;
        let mut clicked = None;
        let item_h = 34.0;
        let mut toggle_group = None;
        for (caption, pages) in GROUPS {
            let folded = !collapsed && self.suite_state.closed_groups.iter().any(|closed| closed == caption);
            // 1 = open, 0 = folded; the group's other pages slide away and back.
            let open_t = crate::motion::ease_out(ctx.animate_bool_with_time(Id::new(("suite-nav-fold", caption)), !folded, bus::motion::dur(0.18)));
            if collapsed {
                painter.hline(x0 + 6.0..=x1 - 6.0, y + 6.0, Stroke::new(1.0, theme.row_sep));
                y += 12.0;
            } else {
                // The caption folds its group away; a folded group still shows the
                // page that is open, so you never lose your place.
                let head = Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, y + 22.0));
                let response = ui.interact(head, Id::new(("suite-nav-group", caption)), Sense::click());
                let hover = response.hovered();
                if hover {
                    painter.rect_filled(head, CornerRadius::same(6), theme.muted.gamma_multiply(0.10));
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let color = if hover { theme.text } else { theme.muted };
                let painter = &label_painter;
                painter.text(
                    Pos2::new(x0 + 8.0, head.center().y),
                    Align2::LEFT_CENTER,
                    caption,
                    crate::theme::Theme::fixed_bold(10.0),
                    color,
                );
                // The chevron turns as the group folds and unfolds.
                let galley = painter.layout_no_wrap("\u{F286}".to_owned(), crate::theme::Theme::fixed_icon(10.0), color);
                let size = galley.size();
                let angle = std::f32::consts::PI * (1.0 - open_t);
                let centre = Pos2::new(x1 - 10.0, head.center().y);
                let pos = centre - egui::emath::Rot2::from_angle(angle) * (size / 2.0);
                painter.add(egui::epaint::TextShape::new(pos, galley, color).with_angle(angle));
                if response.on_hover_text(if folded { "Show this group" } else { "Fold this group" }).clicked() {
                    toggle_group = Some(caption);
                }
                y += 26.0;
            }
            for &page in pages.iter() {
                // While a group folds, its other pages shrink to nothing; the open page stays.
                let scale = if page == current || collapsed { 1.0 } else { open_t };
                if scale <= 0.001 {
                    continue;
                }
                if y + item_h > items_bottom {
                    break;
                }
                let item = Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, y + item_h));
                let clip = Rect::from_min_max(Pos2::new(rect.left(), y), Pos2::new(rect.right(), y + (item_h + 2.0) * scale));
                let mut item_painter = painter.with_clip_rect(clip);
                item_painter.multiply_opacity(scale);
                let painter = &item_painter;
                let id = Id::new(("suite-nav", page as u8));
                let response = ui.interact(item, id, Sense::click());
                let active = page == current;
                let hover = ctx.animate_bool_with_time(id.with("hover"), response.hovered(), bus::motion::dur(0.12));
                if active {
                    painter.rect_filled(item, CornerRadius::same(8), theme.accent.gamma_multiply(0.18));
                    painter.rect_filled(
                        Rect::from_min_max(
                            Pos2::new(rect.left() + 2.0, item.top() + 8.0),
                            Pos2::new(rect.left() + 5.0, item.bottom() - 8.0),
                        ),
                        CornerRadius::same(2),
                        theme.accent,
                    );
                } else if hover > 0.0 {
                    painter.rect_filled(
                        item,
                        CornerRadius::same(8),
                        theme.muted.gamma_multiply(0.12 * hover),
                    );
                }
                let (glyph, label) = page.nav();
                let fg = if active { theme.title } else { crate::kit::mix(theme.muted, theme.text, hover) };
                let icon_color = if active { theme.accent_light } else { fg };
                let icon_x = if collapsed { item.center().x } else { item.left() + 18.0 };
                painter.text(
                    Pos2::new(icon_x, item.center().y),
                    Align2::CENTER_CENTER,
                    glyph,
                    crate::theme::Theme::fixed_icon(16.0),
                    icon_color,
                );
                if !collapsed {
                    let mut painter = painter.clone();
                    painter.multiply_opacity(label_alpha);
                    painter.text(
                        Pos2::new(item.left() + 38.0, item.center().y),
                        Align2::LEFT_CENTER,
                        label,
                        crate::theme::Theme::fixed_semibold(13.0),
                        fg,
                    );
                }
                if response.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let response = if collapsed { response.on_hover_text(label) } else { response };
                if response.clicked() && scale > 0.5 {
                    clicked = Some(page);
                }
                y += (item_h + 2.0) * scale;
            }
            y += 4.0;
        }

        if let Some(caption) = toggle_group {
            let closed = &mut self.suite_state.closed_groups;
            if let Some(index) = closed.iter().position(|name| name == caption) {
                closed.remove(index);
            } else {
                closed.push(caption.to_owned());
            }
            self.suite_state.save();
        }

        // Footer: collapse / expand.
        let toggle = Rect::from_center_size(
            Pos2::new(if collapsed { rect.center().x } else { x0 + 16.0 }, rect.bottom() - footer_h / 2.0),
            Vec2::splat(30.0),
        );
        let response = ui.interact(toggle, Id::new("suite-nav-toggle"), Sense::click());
        if response.hovered() {
            painter.rect_filled(toggle, CornerRadius::same(8), theme.muted.gamma_multiply(0.14));
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        painter.text(
            toggle.center(),
            Align2::CENTER_CENTER,
            if collapsed { "\u{F280}" } else { "\u{F27F}" },
            crate::theme::Theme::fixed_icon(14.0),
            theme.muted,
        );
        if !collapsed {
            let painter = &label_painter;
            painter.text(
                Pos2::new(x1 - 4.0, toggle.center().y),
                Align2::RIGHT_CENTER,
                format!("v{}", env!("CARGO_PKG_VERSION")),
                crate::theme::Theme::fixed_semibold(10.5),
                theme.muted,
            );
        }
        if response
            .on_hover_text(if collapsed { "Expand navigation" } else { "Collapse navigation" })
            .clicked()
        {
            self.suite_state.nav_collapsed = !collapsed;
            self.suite_state.save();
        }
        if let Some(page) = clicked {
            self.open_page(&ctx, page);
        }
    }

    /// The navigation column's width, sliding between 212 and 60 px when it is
    /// collapsed or expanded.
    pub(crate) fn nav_width(&self, ctx: &egui::Context) -> f32 {
        let t = self.nav_collapse_t(ctx);
        212.0 + (60.0 - 212.0) * crate::motion::ease_out(t)
    }

    /// 0 = expanded, 1 = collapsed, animated.
    fn nav_collapse_t(&self, ctx: &egui::Context) -> f32 {
        ctx.animate_bool_with_time(Id::new("suite-nav-collapse"), self.suite_state.nav_collapsed, bus::motion::dur(0.2))
    }

    /// Fades a page in when it (or a settings tab) opens, on every page of the
    /// suite. The Latency pages keep their own transition.
    pub(crate) fn page_transition(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let page = self.current_page();
        let state = &self.suite_state;
        let key = format!("{}|{}|{}|{}|{}", page as u8, state.monitor_tab, state.system_tab, state.network_tab, state.general_tab);
        let id = Id::new("suite-page-transition");
        let now = ctx.input(|input| input.time);
        let born = ctx.data_mut(|data| {
            let entry = data.get_temp_mut_or_insert_with(id, || (key.clone(), f64::NEG_INFINITY));
            if entry.0 != key {
                *entry = (key.clone(), now);
            }
            entry.1
        });
        let own_transition = self.part == Part::Latency && !self.network_control_tab_open();
        if own_transition || !born.is_finite() {
            return;
        }
        let t = bus::motion::view_progress(now - born, 0.22);
        if t < 1.0 {
            // The window itself is see-through (for its rounded corners), so lay an
            // opaque backdrop under the fading page or the desktop would show.
            let rect = ui.available_rect_before_wrap();
            ui.painter().rect_filled(rect, 0.0, self.theme.bg);
            ui.multiply_opacity(crate::motion::ease_out(t));
            ctx.request_repaint();
        }
    }
}

impl NativeMonitorApp {
    /// Acts on what the Task Manager and Latency parts asked of the suite this frame.
    pub(crate) fn handle_part_requests(&mut self, ctx: &egui::Context) {
        for request in bus::requests::take() {
            match request {
                bus::requests::Request::OpenDashboard => self.open_page(ctx, SuitePage::Dashboard),
                bus::requests::Request::OpenProcesses => self.open_page(ctx, SuitePage::Processes),
                bus::requests::Request::MonitorLatency { label, address } => match self.latency.add_target(&label, &address) {
                    Ok(()) => {
                        self.open_page(ctx, SuitePage::Targets);
                        self.notify(format!("Now measuring latency to {label} ({address})."));
                    }
                    Err(error) => self.notify_error(error),
                },
            }
        }
    }
}

/// Hands the sensor host's GPU readings (`builtin_lhm_gpu_<vendor>_<n>_*`) to the
/// Task Manager part. `sensors` are `(id, name, units, value)`.
pub(crate) fn publish_gpu_readings(sensors: &[(&str, &str, &str, Option<f64>)]) {
    let mut gpus: std::collections::BTreeMap<String, bus::gpu::GpuReading> = std::collections::BTreeMap::new();
    for &(id, name, units, value) in sensors {
        let Some(rest) = id.strip_prefix("builtin_lhm_gpu_") else { continue };
        let mut parts = rest.splitn(3, '_');
        let (Some(vendor), Some(index), Some(_)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let Some(value) = value else { continue };
        let gpu = gpus.entry(format!("{vendor}_{index}")).or_default();
        // Names read "<adapter> GPU Core Clock" or "<adapter> D3D 3D".
        let split = name.find(" GPU ").or_else(|| name.find(" D3D "));
        let (adapter, sensor) = match split {
            Some(at) => (&name[..at], name[at + 1..].trim()),
            None => ("", name),
        };
        if gpu.name.is_empty() && !adapter.is_empty() {
            gpu.name = adapter.to_owned();
        }
        let mb = 1024.0 * 1024.0;
        match (units, sensor) {
            ("W", "GPU Package Power" | "GPU Power") => gpu.power = value,
            ("MHz", "GPU Core" | "GPU Core Clock") => gpu.core_clock = value,
            ("MHz", "GPU Memory" | "GPU Memory Clock") => gpu.memory_clock = value,
            ("MB", "GPU Memory Total" | "D3D Dedicated Memory Total") if gpu.total == 0.0 => gpu.total = value * mb,
            ("MB", "D3D Dedicated Memory Used" | "GPU Memory Used") if gpu.used == 0.0 => gpu.used = value * mb,
            ("%", _) => {
                if matches!(sensor, "GPU Core Load" | "GPU Core" | "D3D 3D") {
                    gpu.utilization = gpu.utilization.max(value);
                }
                match gpu.engines.iter_mut().find(|(engine, _)| engine == sensor) {
                    Some(engine) => engine.1 = engine.1.max(value),
                    None => gpu.engines.push((sensor.to_owned(), value)),
                }
            }
            _ => {}
        }
    }
    let mut readings: Vec<_> = gpus.into_values().filter(|gpu| !gpu.name.is_empty()).collect();
    for gpu in &mut readings {
        gpu.engines.sort_by(|a, b| a.0.cmp(&b.0));
    }
    bus::gpu::publish(readings);
}
