//! The suite's settings pages. Monitor, System and Network settings share one look:
//! a page heading, a bar of category tabs, and the chosen category's settings in
//! cards with the same fill, border and corner radius as every other card.
//!
//! The heading and tabs are drawn here for all three pages. The cards of the
//! Monitor page are drawn here too (reusing the System Monitor's section
//! contents); the System and Network pages draw their own cards for the tab
//! chosen here.

use eframe::egui::{self, Align2, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::NativeMonitorApp;
use crate::suite::SuitePage;
use crate::theme::{self, Theme, icon};

/// Left and right padding of every settings page, matching the Task Manager pages.
pub(crate) const PAGE_SIDE: f32 = 34.0;
/// Widest a settings page's content grows to, so lines stay readable on wide screens.
pub(crate) const PAGE_MAX_WIDTH: f32 = 1240.0;

pub(crate) struct Tab {
    pub key: &'static str,
    pub label: &'static str,
    pub glyph: &'static str,
}

const MONITOR_TABS: &[Tab] = &[
    Tab { key: "Appearance", label: "Appearance", glyph: icon::PALETTE2 },
    Tab { key: "Monitoring", label: "Monitoring", glyph: icon::ACTIVITY },
    Tab { key: "Backup / Restore", label: "Backup & profiles", glyph: icon::SHIELD_CHECK },
    Tab { key: "Connectivity", label: "Connectivity", glyph: icon::BROADCAST },
    Tab { key: "App Behavior", label: "App behaviour", glyph: icon::WINDOW_STACK },
    Tab { key: "About", label: "About", glyph: icon::INFO_CIRCLE },
];

const SYSTEM_TABS: &[Tab] = &[
    Tab { key: "Appearance", label: "Appearance", glyph: icon::SLIDERS },
    Tab { key: "Behaviour", label: "Behaviour", glyph: icon::SPEEDOMETER2 },
    Tab { key: "Windows Task Manager", label: "Windows Task Manager", glyph: icon::WINDOW_STACK },
    Tab { key: "Network Control", label: "Network Control", glyph: icon::SHIELD_CHECK },
];

const NETWORK_TABS: &[Tab] = &[
    Tab { key: "monitoring", label: "Probing", glyph: icon::ACTIVITY },
    Tab { key: "alerts", label: "Alerts", glyph: icon::BELL_FILL },
    Tab { key: "appearance", label: "Latency display", glyph: icon::PALETTE2 },
    Tab { key: "web", label: "Web access", glyph: icon::GLOBE },
];

pub(crate) fn tabs(page: SuitePage) -> &'static [Tab] {
    match page {
        SuitePage::SystemSettings => SYSTEM_TABS,
        SuitePage::NetworkSettings => NETWORK_TABS,
        _ => MONITOR_TABS,
    }
}

fn heading(page: SuitePage) -> (&'static str, &'static str) {
    match page {
        SuitePage::SystemSettings => (
            "System",
            "Process lists, refresh speed, the Windows Task Manager shortcut and Network Control.",
        ),
        SuitePage::NetworkSettings => (
            "Network",
            "How latency targets are probed, when alerts fire, and remote access to the latency pages.",
        ),
        _ => (
            "Monitor",
            "Theme, dashboard and overlay, sensors and alerts, sharing, start-up and the whole suite's behaviour.",
        ),
    }
}

/// The tab a settings page shows, by key; the first tab when none was chosen yet.
pub(crate) fn current_tab(saved: &str, page: SuitePage) -> &'static str {
    let tabs = tabs(page);
    tabs.iter().find(|tab| tab.key == saved).unwrap_or(&tabs[0]).key
}

/// The tab strip: the same look as the Latency Monitor's settings tabs, which every
/// settings page now uses.
fn tab_bar(ui: &mut Ui, theme: &Theme, page: SuitePage, current: &str, width: f32) -> Option<&'static str> {
    let font = Theme::fixed_semibold(13.0);
    let (bar, _) = ui.allocate_exact_size(Vec2::new(width, 46.0), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect(bar, 12.0, theme.card, Stroke::new(1.0, theme.outline), StrokeKind::Inside);
    let mut chosen = None;
    let mut x = bar.left() + 6.0;
    for tab in tabs(page) {
        let label_width = painter.layout_no_wrap(tab.label.to_owned(), font.clone(), theme.text).size().x;
        let rect = Rect::from_min_size(Pos2::new(x, bar.top() + 6.0), Vec2::new(14.0 + 16.0 + 8.0 + label_width + 14.0, 34.0));
        if rect.right() > bar.right() - 6.0 {
            break;
        }
        let response = ui.interact(rect, ui.id().with(("settings-tab", tab.key)), Sense::click());
        let active = tab.key == current;
        let color = if active {
            painter.rect(rect, 8.0, theme.accent.gamma_multiply(0.14), Stroke::new(1.0, theme.accent.gamma_multiply(0.35)), StrokeKind::Inside);
            theme.accent_light
        } else if response.hovered() {
            painter.rect_filled(rect, 8.0, theme.text.gamma_multiply(0.06));
            theme.text
        } else {
            theme.muted
        };
        painter.text(Pos2::new(rect.left() + 14.0 + 8.0, rect.center().y), Align2::CENTER_CENTER, tab.glyph, Theme::fixed_icon(14.0), color);
        painter.text(Pos2::new(rect.left() + 14.0 + 16.0 + 8.0, rect.center().y), Align2::LEFT_CENTER, tab.label, font.clone(), color);
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !active {
            chosen = Some(tab.key);
        }
        x = rect.right() + 4.0;
    }
    chosen
}

/// Heading text shared by the three settings pages.
fn page_heading(ui: &mut Ui, theme: &Theme, page: SuitePage) {
    let (title, subtitle) = heading(page);
    ui.label(theme::spaced("SETTINGS", 1.8, Theme::fixed_bold(10.5), theme.accent_light));
    ui.add_space(2.0);
    ui.label(RichText::new(title).font(Theme::fixed_bold(28.0)).color(theme.text));
    ui.add_space(2.0);
    ui.label(RichText::new(subtitle).font(Theme::fixed_semibold(13.0)).color(theme.muted));
}

impl NativeMonitorApp {
    fn saved_tab(&self, page: SuitePage) -> &str {
        match page {
            SuitePage::SystemSettings => &self.suite_state.system_tab,
            SuitePage::NetworkSettings => &self.suite_state.network_tab,
            _ => &self.suite_state.monitor_tab,
        }
    }

    fn set_saved_tab(&mut self, page: SuitePage, key: &str) {
        let slot = match page {
            SuitePage::SystemSettings => &mut self.suite_state.system_tab,
            SuitePage::NetworkSettings => &mut self.suite_state.network_tab,
            _ => &mut self.suite_state.monitor_tab,
        };
        *slot = key.to_owned();
        self.suite_state.save();
    }

    /// Hands the chosen tab of the System and Network settings pages to their parts.
    pub(crate) fn sync_settings_tabs(&mut self) {
        let system = current_tab(&self.suite_state.system_tab, SuitePage::SystemSettings);
        self.tasks.settings_tab = Some(system.to_owned());
        let network = current_tab(&self.suite_state.network_tab, SuitePage::NetworkSettings);
        self.latency.app.set_settings_pane(network);
    }

    /// Heading and tabs above the System and Network settings, drawn by the suite
    /// so all three settings pages start the same way.
    pub(crate) fn settings_heading_panel(&mut self, ui: &mut Ui, page: SuitePage) {
        let theme = self.theme.clone();
        let current = current_tab(self.saved_tab(page), page);
        let mut chosen = None;
        egui::Panel::top(("suite-settings-heading", page as u8))
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(theme.bg).inner_margin(egui::Margin {
                left: PAGE_SIDE as i8,
                right: PAGE_SIDE as i8,
                top: 26,
                bottom: 4,
            }))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let width = ui.available_width().min(PAGE_MAX_WIDTH);
                page_heading(ui, &theme, page);
                ui.add_space(18.0);
                chosen = tab_bar(ui, &theme, page, current, width);
                ui.add_space(4.0);
            });
        if let Some(key) = chosen {
            self.set_saved_tab(page, key);
            self.sync_settings_tabs();
        }
    }

    /// The whole Monitor settings page: heading, search, tabs and the chosen
    /// category's sections as cards in two columns.
    pub(crate) fn monitor_settings_page(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let page = SuitePage::MonitorSettings;
        let current = current_tab(self.saved_tab(page), page);
        let query = self.settings_search.trim().to_lowercase();
        let mut chosen = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme.bg))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("suite-monitor-settings")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .inner_margin(egui::Margin { left: PAGE_SIDE as i8, right: PAGE_SIDE as i8, top: 26, bottom: 40 })
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                let width = ui.available_width().min(PAGE_MAX_WIDTH);
                                ui.set_width(width);
                                // Heading on the left, search on the right.
                                let top = ui.cursor().top();
                                page_heading(ui, &theme, page);
                                let search = Rect::from_min_size(Pos2::new(ui.min_rect().left() + width - 300.0, top + 22.0), Vec2::new(300.0, 38.0));
                                self.settings_search_box(ui, &theme, search);
                                ui.add_space(18.0);
                                if query.is_empty() {
                                    chosen = tab_bar(ui, &theme, page, current, width);
                                    ui.add_space(16.0);
                                } else {
                                    ui.label(RichText::new(format!("Settings matching \u{201c}{}\u{201d}", self.settings_search.trim())).font(Theme::fixed_semibold(13.0)).color(theme.muted));
                                    ui.add_space(12.0);
                                }
                                let sections = crate::ui_settings::sections_for(if query.is_empty() { Some(current) } else { None }, &query);
                                if sections.is_empty() {
                                    ui.label(RichText::new("No settings match your search.").font(Theme::fixed_semibold(13.0)).color(theme.muted));
                                    return;
                                }
                                self.section_cards(ui, &theme, &sections, width);
                            });
                    });
            });
        if let Some(key) = chosen {
            self.set_saved_tab(page, key);
        }
    }

    fn settings_search_box(&mut self, ui: &mut Ui, theme: &Theme, rect: Rect) {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        let response = child.add(
            egui::TextEdit::singleline(&mut self.settings_search)
                .hint_text(RichText::new("Find a setting...").font(Theme::fixed_semibold(13.0)).color(theme.muted))
                .font(Theme::fixed_semibold(13.0))
                .desired_width(rect.width())
                .margin(egui::Margin { left: 34, right: 10, top: 10, bottom: 10 }),
        );
        child.painter().text(
            Pos2::new(response.rect.left() + 14.0, response.rect.center().y),
            Align2::LEFT_CENTER,
            icon::SEARCH,
            Theme::fixed_icon(14.0),
            theme.accent_light,
        );
    }

    /// Lays sections out as cards in two columns, each column filled top-down so a
    /// tall card never leaves a gap beside it.
    fn section_cards(&mut self, ui: &mut Ui, theme: &Theme, sections: &[(&'static str, &'static str)], width: f32) {
        let gap = 14.0;
        let columns = if width >= 900.0 && sections.len() > 1 { 2 } else { 1 };
        let column_width = (width - gap * (columns as f32 - 1.0)) / columns as f32;
        let origin = ui.cursor().min;
        let mut bottoms = vec![origin.y; columns];
        for (title, glyph) in sections {
            // Next card goes in the shortest column.
            let column = (0..columns).min_by(|a, b| bottoms[*a].total_cmp(&bottoms[*b])).unwrap_or(0);
            let top_left = Pos2::new(origin.x + column as f32 * (column_width + gap), bottoms[column]);
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_min_size(top_left, Vec2::new(column_width, f32::INFINITY)))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            let response = egui::Frame::new()
                .fill(theme.card)
                .stroke(Stroke::new(1.0, theme.outline))
                .corner_radius(12)
                .inner_margin(egui::Margin { left: 20, right: 20, top: 18, bottom: 20 })
                .show(&mut child, |ui| {
                    ui.set_width(column_width - 40.0);
                    ui.spacing_mut().item_spacing.y = 9.0;
                    ui.horizontal(|ui| {
                        let (box_rect, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                        ui.painter().rect_filled(box_rect, 8.0, theme.accent.gamma_multiply(0.14));
                        ui.painter().text(box_rect.center(), Align2::CENTER_CENTER, *glyph, Theme::fixed_icon(14.0), theme.accent_light);
                        ui.add_space(10.0);
                        ui.label(RichText::new(*title).font(Theme::fixed_bold(15.0)).color(theme.text));
                    });
                    let separator = ui.cursor().top() + 4.0;
                    ui.painter().line_segment(
                        [Pos2::new(ui.min_rect().left(), separator), Pos2::new(ui.min_rect().left() + column_width - 40.0, separator)],
                        Stroke::new(1.0, theme.outline),
                    );
                    ui.add_space(10.0);
                    self.section_content(ui, theme, title);
                });
            bottoms[column] = response.response.rect.bottom() + gap;
        }
        let bottom = bottoms.iter().copied().fold(origin.y, f32::max);
        ui.allocate_rect(Rect::from_min_max(origin, Pos2::new(origin.x + width, bottom)), Sense::hover());
    }
}

