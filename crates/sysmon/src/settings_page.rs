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
    /// One short line under the label in the vertical tab list.
    pub desc: &'static str,
    /// The System Monitor sections a General or Monitor tab shows, in order.
    pub sections: &'static [&'static str],
}

/// Settings for the whole suite. These used to live in the System Monitor's
/// settings, but they change every page (theme, units, motion) or the suite's
/// window and process (start-up, tray, logging, updates, backups).
const GENERAL_TABS: &[Tab] = &[
    Tab { key: "appearance", label: "Appearance", desc: "Theme, units, animations and graphs", glyph: icon::PALETTE2, sections: &["Color Theme", "Temperature Unit", "Animations", "Smooth Graphs"] },
    Tab { key: "startup", label: "Start-up & tray", desc: "Windows start-up, tray and Discord", glyph: icon::WINDOW_STACK, sections: &["Startup & Tray", "Discord Rich Presence"] },
    Tab { key: "notifications", label: "Notifications", desc: "Windows notifications and updates", glyph: icon::BELL_FILL, sections: &["Windows Notifications", "Notify Me About"] },
    Tab { key: "performance", label: "Performance & logs", desc: "Rendering, cache and logs", glyph: icon::SPEEDOMETER2, sections: &["Performance", "Recovery & Logging"] },
    Tab { key: "backup", label: "Backup", desc: "Export and restore settings", glyph: icon::SHIELD_CHECK, sections: &["Backup / Restore"] },
    Tab { key: "about", label: "Updates & about", desc: "Version and releases", glyph: icon::INFO_CIRCLE, sections: &["App Updates", "Versions"] },
];

/// Settings of the Monitor pages only: the dashboard, overlay, sensors and sharing.
const MONITOR_TABS: &[Tab] = &[
    Tab { key: "dashboard", label: "Dashboard", desc: "Card layout, fonts and colours", glyph: icon::SPEEDOMETER2, sections: &["Layout", "Font Settings", "Style", "Custom Colors"] },
    Tab { key: "sensors", label: "Sensors", desc: "Sources, refresh and selection", glyph: icon::ACTIVITY, sections: &["Refresh Rate", "Sensor Sources", "Ping Host", "Visible Sensors", "Sensor Selection"] },
    Tab { key: "alerts", label: "Alerts", desc: "Sensor threshold alerts", glyph: icon::BELL_FILL, sections: &["Sensor Alerts"] },
    Tab { key: "framecap", label: "Frame cap", desc: "SiR's own FPS limiter", glyph: icon::PC_DISPLAY_HORIZONTAL, sections: &["Frame Cap"] },
    Tab { key: "overlay", label: "Overlay", desc: "Readings shown over games", glyph: icon::DISPLAY, sections: &["On-Screen Overlay"] },
    Tab { key: "sharing", label: "Web & profiles", desc: "Browser view and saved setups", glyph: icon::GLOBE, sections: &["Web Monitor", "Profiles"] },
];

const SYSTEM_TABS: &[Tab] = &[
    Tab { key: "Appearance", label: "Appearance", desc: "Text sizes on the System pages", glyph: icon::SLIDERS, sections: &[] },
    Tab { key: "Behaviour", label: "Behaviour", desc: "Refresh speed and process lists", glyph: icon::SPEEDOMETER2, sections: &[] },
    Tab { key: "Windows Task Manager", label: "Windows Task Manager", desc: "Open the suite with Ctrl+Shift+Esc", glyph: icon::WINDOW_STACK, sections: &[] },
];

const NETWORK_TABS: &[Tab] = &[
    Tab { key: "monitoring", label: "Probing", desc: "How targets are checked", glyph: icon::ACTIVITY, sections: &[] },
    Tab { key: "alerts", label: "Alerts", desc: "Latency and packet-loss alerts", glyph: icon::BELL_FILL, sections: &[] },
    Tab { key: "appearance", label: "Latency display", desc: "Summary cards and flat look", glyph: icon::PALETTE2, sections: &[] },
    Tab { key: "web", label: "Web access", desc: "Latency page for other devices", glyph: icon::GLOBE, sections: &[] },
    // Drawn by the System part (it owns Network Control), not the latency part.
    Tab { key: NETWORK_CONTROL_TAB, label: "Network Control", desc: "Firewall, QoS and speed caps", glyph: icon::SHIELD_CHECK, sections: &[] },
];

/// The Settings → Network tab that shows the System part's Network Control card.
pub(crate) const NETWORK_CONTROL_TAB: &str = "Network Control";

pub(crate) fn tabs(page: SuitePage) -> &'static [Tab] {
    match page {
        SuitePage::SystemSettings => SYSTEM_TABS,
        SuitePage::NetworkSettings => NETWORK_TABS,
        SuitePage::GeneralSettings => GENERAL_TABS,
        _ => MONITOR_TABS,
    }
}

fn heading(page: SuitePage) -> (&'static str, &'static str) {
    match page {
        SuitePage::SystemSettings => (
            "System",
            "Process lists, refresh speed and the Windows Task Manager shortcut.",
        ),
        SuitePage::NetworkSettings => (
            "Network",
            "How latency targets are probed, when alerts fire, remote access to the latency pages, and Network Control.",
        ),
        SuitePage::GeneralSettings => (
            "General",
            "Settings for the whole suite: theme and units, start-up and tray, logging, backups and updates.",
        ),
        _ => (
            "Monitor",
            "The dashboard, sensors and their alerts, the on-screen overlay, and sharing the dashboard.",
        ),
    }
}

/// The tab a settings page shows, by key; the first tab when none was chosen yet.
pub(crate) fn current_tab(saved: &str, page: SuitePage) -> &'static str {
    let tabs = tabs(page);
    tabs.iter().find(|tab| tab.key == saved).unwrap_or(&tabs[0]).key
}

/// Width of the vertical tab list on the left of every settings page.
pub(crate) const TAB_LIST_WIDTH: f32 = 250.0;
/// Gap between the tab list and the settings beside it.
const TAB_LIST_GAP: f32 = 20.0;

/// The vertical tab list: icon, label and a short description for each tab, the
/// chosen one on a card with an accent bar, like SiR RGB Commander's settings.
fn tab_list(ui: &mut Ui, theme: &Theme, page: SuitePage, current: &str) -> Option<&'static str> {
    let width = TAB_LIST_WIDTH;
    let mut chosen = None;
    for tab in tabs(page) {
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 54.0), Sense::click());
        ui.add_space(4.0);
        let painter = ui.painter();
        let active = tab.key == current;
        let hovered = response.hovered();
        if active {
            painter.rect(rect, 10.0, theme.card, Stroke::new(1.0, theme.outline), StrokeKind::Inside);
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(rect.left() + 5.0, rect.top() + 14.0), Vec2::new(3.0, rect.height() - 28.0)),
                2.0,
                theme.accent,
            );
        } else if hovered {
            painter.rect_filled(rect, 10.0, theme.text.gamma_multiply(0.05));
        }
        let icon_color = if active { theme.accent_light } else { theme.muted };
        painter.text(Pos2::new(rect.left() + 28.0, rect.center().y), Align2::CENTER_CENTER, tab.glyph, Theme::fixed_icon(16.0), icon_color);
        let x = rect.left() + 48.0;
        let label_color = if active || hovered { theme.text } else { theme.text.gamma_multiply(0.86) };
        painter.text(Pos2::new(x, rect.center().y - 8.0), Align2::LEFT_CENTER, tab.label, Theme::fixed_bold(13.5), label_color);
        painter.text(Pos2::new(x, rect.center().y + 9.0), Align2::LEFT_CENTER, tab.desc, Theme::fixed_semibold(11.5), theme.muted);
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !active {
            chosen = Some(tab.key);
        }
    }
    chosen
}

/// The old horizontal tab strip: the same look as the Latency Monitor's settings tabs, which every
/// settings page now uses.
#[allow(dead_code)]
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
            SuitePage::GeneralSettings => &self.suite_state.general_tab,
            SuitePage::SystemSettings => &self.suite_state.system_tab,
            SuitePage::NetworkSettings => &self.suite_state.network_tab,
            _ => &self.suite_state.monitor_tab,
        }
    }

    pub(crate) fn set_saved_tab(&mut self, page: SuitePage, key: &str) {
        let slot = match page {
            SuitePage::GeneralSettings => &mut self.suite_state.general_tab,
            SuitePage::SystemSettings => &mut self.suite_state.system_tab,
            SuitePage::NetworkSettings => &mut self.suite_state.network_tab,
            _ => &mut self.suite_state.monitor_tab,
        };
        *slot = key.to_owned();
        self.suite_state.save();
    }

    /// Hands the chosen tab of the System and Network settings pages to their parts.
    /// True when Settings → Network shows its Network Control tab.
    pub(crate) fn network_control_tab_open(&self) -> bool {
        current_tab(&self.suite_state.network_tab, SuitePage::NetworkSettings) == NETWORK_CONTROL_TAB
    }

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
                let _ = width;
                page_heading(ui, &theme, page);
                ui.add_space(4.0);
            });
        egui::Panel::left(("suite-settings-tabs", page as u8))
            .exact_size(PAGE_SIDE + TAB_LIST_WIDTH)
            .resizable(false)
            .show_separator_line(false)
            // The part's own page starts 14 px down, with the same 34 px side padding
            // that then sits between the list and the cards.
            .frame(egui::Frame::new().fill(theme.bg).inner_margin(egui::Margin { left: PAGE_SIDE as i8, right: 0, top: 18, bottom: 0 }))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                chosen = tab_list(ui, &theme, page, current);
            });
        if let Some(key) = chosen {
            self.set_saved_tab(page, key);
            self.sync_settings_tabs();
        }
    }

    /// The whole General or Monitor settings page: heading, search, tabs and the
    /// chosen tab's sections as cards in two columns.
    pub(crate) fn monitor_settings_page(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let page = if self.suite_state.general_open { SuitePage::GeneralSettings } else { SuitePage::MonitorSettings };
        let current = current_tab(self.saved_tab(page), page);
        let query = self.settings_search.trim().to_lowercase();
        let mut chosen = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme.bg))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("suite-settings-page", page as u8))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .inner_margin(egui::Margin { left: PAGE_SIDE as i8, right: PAGE_SIDE as i8, top: 26, bottom: 40 })
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                // Fills the window: the cards beside the tab list grow and shrink with it.
                                let width = ui.available_width();
                                ui.set_width(width);
                                // Heading on the left, search on the right.
                                let top = ui.cursor().top();
                                page_heading(ui, &theme, page);
                                let search = Rect::from_min_size(Pos2::new(ui.min_rect().left() + width - 300.0, top + 22.0), Vec2::new(300.0, 38.0));
                                self.settings_search_box(ui, &theme, search);
                                ui.add_space(18.0);
                                if query.is_empty() {
                                    ui.add_space(4.0);
                                    let top = ui.cursor().min;
                                    let mut list = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(top, Vec2::new(TAB_LIST_WIDTH, f32::INFINITY))).layout(egui::Layout::top_down(egui::Align::Min)));
                                    list.spacing_mut().item_spacing.y = 0.0;
                                    chosen = tab_list(&mut list, &theme, page, current);
                                    let list_bottom = list.min_rect().bottom();
                                    let cards_left = top.x + TAB_LIST_WIDTH + TAB_LIST_GAP + PAGE_SIDE - TAB_LIST_GAP;
                                    let cards_width = width - (cards_left - top.x);
                                    let mut cards = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::new(cards_left, top.y), Vec2::new(cards_width, f32::INFINITY))).layout(egui::Layout::top_down(egui::Align::Min)));
                                    cards.spacing_mut().item_spacing.y = 0.0;
                                    let sections: Vec<(&'static str, &'static str)> = tabs(page)
                                        .iter()
                                        .filter(|tab| tab.key == current)
                                        .flat_map(|tab| tab.sections.iter())
                                        .map(|title| (*title, ""))
                                        .collect();
                                    self.section_cards(&mut cards, &theme, &sections, cards_width);
                                    let bottom = list_bottom.max(cards.min_rect().bottom());
                                    ui.allocate_rect(Rect::from_min_max(top, Pos2::new(top.x + width, bottom)), Sense::hover());
                                    return;
                                } else {
                                    ui.label(RichText::new(format!("Settings matching \u{201c}{}\u{201d}", self.settings_search.trim())).font(Theme::fixed_semibold(13.0)).color(theme.muted));
                                    ui.add_space(12.0);
                                }
                                let sections: Vec<(&'static str, &'static str)> = tabs(page)
                                    .iter()
                                    .filter(|tab| !query.is_empty() || tab.key == current)
                                    .flat_map(|tab| tab.sections.iter())
                                    .filter(|title| crate::ui_settings::section_matches(title, &query))
                                    .map(|title| (*title, ""))
                                    .collect();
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
    /// tall card never leaves a gap beside it. The cards and the controls inside them
    /// are drawn like the System and Network settings cards.
    fn section_cards(&mut self, ui: &mut Ui, theme: &Theme, sections: &[(&'static str, &'static str)], width: f32) {
        crate::kit::set_suite_style(true);
        let gap = 14.0;
        // As many columns of at least 440 px as fit (up to 3), so the cards resize with the window.
        let columns = (((width + gap) / (440.0 + gap)).floor() as usize).clamp(1, 3).min(sections.len().max(1));
        let column_width = (width - gap * (columns as f32 - 1.0)) / columns as f32;
        let origin = ui.cursor().min;
        let mut bottoms = vec![origin.y; columns];
        for (title, _glyph) in sections {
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
                .corner_radius(11)
                .inner_margin(egui::Margin { left: 20, right: 20, top: 18, bottom: 18 })
                .show(&mut child, |ui| {
                    let inner = column_width - 40.0;
                    ui.set_width(inner);
                    ui.spacing_mut().item_spacing.y = 10.0;
                    // Title and description, then a hairline: the System settings card head.
                    ui.label(RichText::new(*title).font(Theme::fixed_bold(14.0)).color(theme.text));
                    ui.add_space(-6.0);
                    ui.add(egui::Label::new(RichText::new(section_description(title)).font(egui::FontId::new(12.5, egui::FontFamily::Name("regular".into()))).color(theme.muted)).wrap());
                    // Hairline halfway between the description and the content, with the
                    // same gap above and below it (the item spacing is already 10).
                    let y = ui.cursor().top() + 3.0;
                    let left = ui.min_rect().left();
                    ui.painter().line_segment([Pos2::new(left, y), Pos2::new(left + inner, y)], Stroke::new(1.0, theme.outline));
                    ui.add_space(16.0);
                    self.section_content(ui, theme, title);
                });
            bottoms[column] = response.response.rect.bottom() + gap;
        }
        crate::kit::set_suite_style(false);
        let bottom = bottoms.iter().copied().fold(origin.y, f32::max);
        ui.allocate_rect(Rect::from_min_max(origin, Pos2::new(origin.x + width, bottom)), Sense::hover());
    }
}

/// One line under each Monitor settings card title, like the System settings cards.
fn section_description(title: &str) -> &'static str {
    match title {
        "Color Theme" => "Light or dark, and the accent colour used across the whole suite",
        "Layout" => "Card sizes for the dashboard, Summary mode and the browser view",
        "Font Settings" => "Text size and typeface of the dashboard cards",
        "Animations" => "Motion on every page: hovers, switches, page changes, menus and dialogs",
        "Smooth Graphs" => "Graphs that slide continuously instead of stepping once per reading",
        "On-Screen Overlay" => "Readings shown above games and desktop apps",
        "Temperature Unit" => "How temperatures are shown everywhere",
        "Custom Colors" => "Colours of the text, values and graphs on sensor cards",
        "Style" => "Visual style preset for the dashboard and Web Monitor",
        "Refresh Rate" => "How often sensors are read and how much history graphs keep",
        "Sensor Sources" => "Where hardware readings come from",
        "Ping Host" => "The host the dashboard's ping card measures",
        "Visible Sensors" => "Which sensor groups appear as dashboard cards",
        "Sensor Selection" => "Show, hide, rename and reorder single sensors",
        "Sensor Alerts" => "Notify when a reading crosses a limit",
        "Windows Notifications" => "Whether and when SiR shows a Windows notification",
        "Notify Me About" => "Choose which events may show a notification",
        "Frame Cap" => "Limit game frame rates with SiR's own limiter",
        "Backup / Restore" => "Save every suite setting to one file, or bring them back from one",
        "Profiles" => "Saved sets of settings you can switch between",
        "Web Monitor" => "View the dashboard from a phone or another PC on your network",
        "Discord Rich Presence" => "Show what your PC is doing on your Discord profile",
        "Startup & Tray" => "How SiR System Suite starts, closes and uses the system tray",
        "Performance" => "Rendering and caching options",
        "Recovery & Logging" => "Crash recovery and diagnostic logs",
        "App Updates" => "Version checks for SiR System Suite",
        "Versions" => "Versions of the suite and the components it uses",
        _ => "",
    }
}
