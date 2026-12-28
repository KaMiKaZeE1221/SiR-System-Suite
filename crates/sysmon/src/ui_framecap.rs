//! Settings → Monitor → Frame cap: SiR's own frame rate limiter.

use std::time::{Duration, Instant};

use eframe::egui::{Align, Color32, Layout, Ui, Vec2};

use crate::{
    NativeMonitorApp,
    framecap::{self, AppCap, MODES, ServiceStatus},
    kit::{self, ButtonKind, CardStyle},
    theme::Theme,
};

/// UI-only state kept in egui's memory: the limiter status (refreshed every
/// second), the "add a game" draft and the never-cap draft.
#[derive(Clone, Default)]
struct Ui_ {
    status: Option<(Instant, ServiceStatus)>,
    new_exe: String,
    new_fps: f64,
    exclude_draft: Option<String>,
    driver_draft: Option<String>,
}

fn names(draft: &str) -> Vec<String> {
    draft.split(',').map(|name| name.trim().to_lowercase()).filter(|name| !name.is_empty()).collect()
}

/// A line under "Running now" with its button. True when the button was clicked.
fn running_row(ui: &mut Ui, theme: &Theme, pid: u32, text: &str, color: Color32) -> bool {
    const BUTTON: f32 = 135.0;
    let mut clicked = false;
    // Buttons with the same label need their own ids, or a click counts for them all.
    ui.push_id(("frame-cap-running", pid), |ui| ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let width = (ui.available_width() - BUTTON - 8.0).max(120.0);
        ui.allocate_ui_with_layout(Vec2::new(width, 39.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_width(width);
            kit::note_colored(ui, theme, text, color);
        });
        clicked = kit::button_auto(ui, theme, "Add to blacklist", ButtonKind::Danger).on_hover_text("Never cap this program").clicked();
    }));
    ui.add_space(6.0);
    clicked
}

fn gap(ui: &mut Ui) {
    ui.add_space(8.0);
}

fn trim(fps: f64) -> String {
    let text = format!("{fps:.1}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl NativeMonitorApp {
    pub(crate) fn section_frame_cap(&mut self, ui: &mut Ui, theme: &Theme) {
        let key = ui.scope_id().with("frame-cap-ui");
        let mut state: Ui_ = ui.data_mut(|data| data.get_temp::<Ui_>(key)).unwrap_or_else(|| Ui_ { new_fps: 60.0, ..Default::default() });
        if state.status.as_ref().is_none_or(|(when, _)| when.elapsed() > Duration::from_secs(1)) {
            state.status = Some((Instant::now(), framecap::status()));
        }
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        let status = state.status.as_ref().map(|(_, status)| status.clone()).unwrap_or_default();
        let green = Color32::from_rgb(0x19, 0xdb, 0x63);
        let amber = Color32::from_rgb(0xf5, 0xa5, 0x24);

        kit::note(
            ui,
            theme,
            "SiR's own frame limiter. It loads into each capped game and holds every finished frame back until the next one is due, for DirectX 9, 10, 11 and 12, OpenGL and Vulkan games, 64 and 32-bit. Changes apply to running games within a second.",
        );
        gap(ui);

        let mut changed = false;
        let cap = &mut self.settings.frame_cap;
        if kit::switch_row_styled(ui, theme, "Enable frame cap", &mut cap.enabled, true, CardStyle::Highlight) {
            changed = true;
        }
        gap(ui);
        let width = ui.available_width();
        let half = ((width - 10.0) / 2.0).floor();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.vertical(|ui| {
                ui.set_width(half);
                kit::caption(ui, theme, "Frame rate limit for every game (FPS, 0 = none)");
                changed |= kit::number_input(ui, theme, ui.scope_id().with("frame-cap-fps"), &mut cap.fps, 0.0..=1000.0, 3, "e.g. 141", half);
            });
            ui.vertical(|ui| {
                ui.set_width(half);
                kit::caption(ui, theme, "Limiter mode");
                let options: Vec<(String, String)> = MODES.iter().map(|(key, label)| ((*key).to_owned(), (*label).to_owned())).collect();
                changed |= kit::select(ui, theme, "frame-cap-mode", half, &options, &mut cap.mode);
            });
        });
        gap(ui);
        kit::caption(ui, theme, "Scanline sync (line number, 0 = off; negative counts up from the bottom)");
        let mut scanline = cap.scanline as f64;
        if kit::number_input(ui, theme, ui.scope_id().with("frame-cap-scanline"), &mut scanline, -4320.0..=4320.0, 0, "0", width) {
            cap.scanline = scanline.round() as i32;
            changed = true;
        }
        gap(ui);
        kit::note(
            ui,
            theme,
            "Async waits after each frame with a plain sleep: the least CPU load. Front edge sync also waits after the frame but finishes the wait precisely, so the next frame starts on time (lower input lag). Back edge sync waits just before the frame is shown, so frames reach the screen at even intervals (the smoothest, about a frame more lag). Scanline sync replaces the frame rate limit: each frame is shown when the display reaches that line, which keeps the tear line in one place without V-Sync. Use it with V-Sync off.",
        );

        // Per-game caps.
        gap(ui);
        kit::separator(ui, theme);
        gap(ui);
        kit::caption(ui, theme, "Per-game caps (win over the limit above; these games are capped even with no global limit)");
        let exe_width = (width - 120.0 - 100.0 - 16.0).max(120.0);
        let mut remove = None;
        for (index, app) in cap.apps.iter_mut().enumerate() {
            ui.push_id(("frame-cap-app", index), |ui| ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                // Applied when the field loses focus, not on every key.
                if kit::text_input(ui, theme, &mut app.exe, "game.exe", exe_width).lost_focus() {
                    changed = true;
                }
                changed |= kit::number_input(ui, theme, ui.scope_id().with(("frame-cap-app-fps", index)), &mut app.fps, 0.0..=1000.0, 3, "FPS", 120.0);
                if kit::button_auto(ui, theme, "Remove", ButtonKind::Danger).clicked() {
                    remove = Some(index);
                }
            }));
            ui.add_space(6.0);
        }
        if let Some(index) = remove {
            cap.apps.remove(index);
            changed = true;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            kit::text_input(ui, theme, &mut state.new_exe, "Game executable, e.g. game.exe", exe_width);
            kit::number_input(ui, theme, ui.scope_id().with("frame-cap-new-fps"), &mut state.new_fps, 0.0..=1000.0, 3, "FPS", 120.0);
            let name = state.new_exe.trim().to_owned();
            let valid = name.to_lowercase().ends_with(".exe") && !cap.apps.iter().any(|app| app.exe.eq_ignore_ascii_case(&name));
            if kit::button_auto(ui, theme, "Add", ButtonKind::Primary).clicked() && valid {
                cap.apps.push(AppCap { exe: name, fps: state.new_fps });
                state.new_exe.clear();
                changed = true;
            }
        });

        // Never cap.
        gap(ui);
        kit::caption(ui, theme, "Blacklist: never cap these programs (comma separated)");
        let draft = state.exclude_draft.get_or_insert_with(|| cap.exclude.join(", "));
        if kit::text_input(ui, theme, draft, "e.g. launcher.exe, editor.exe", width).lost_focus() {
            cap.exclude = names(draft);
            state.exclude_draft = None;
            changed = true;
        }
        gap(ui);
        kit::note(
            ui,
            theme,
            "The global limit applies to programs with a game-sized window that draw with a graphics API. Windows' own programs, browsers, launchers, Discord, OBS and the suite are always left alone. SiR's limiter never loads into games with an anti-cheat, because that can get an account banned.",
        );

        // Games with an anti-cheat.
        gap(ui);
        kit::separator(ui, theme);
        gap(ui);
        if kit::switch_row_styled(ui, theme, "Cap games with an anti-cheat through the graphics driver", &mut cap.driver_caps, true, CardStyle::Highlight) {
            changed = true;
        }
        gap(ui);
        kit::caption(ui, theme, "Other anti-cheat games: never load the limiter, use only the driver (comma separated)");
        let draft = state.driver_draft.get_or_insert_with(|| cap.driver_apps.join(", "));
        if kit::text_input(ui, theme, draft, "e.g. onlinegame.exe", width).lost_focus() {
            cap.driver_apps = names(draft);
            state.driver_draft = None;
            changed = true;
        }
        gap(ui);
        kit::note(
            ui,
            theme,
            "Nothing is loaded into these games: SiR uses the driver's own frame limit, in whole FPS, and puts your own driver setting back afterwards. Easy Anti-Cheat, BattlEye, EA anti-cheat, Vanguard, Ricochet, VAC (Counter-Strike 2) and a few others are recognised; add any other game above. On AMD the driver has one limit (Frame Rate Target Control) for the whole card, so every game is held to it while a game like this runs. SiR keeps it switched on at 1000 FPS in between, because a game only follows it if it was on when the game started, and it only works in full screen or a borderless window that fills the screen. On NVIDIA the limit is per game and applies from the game's next start. The limiter mode and scanline sync do not apply here.",
        );

        // Live status.
        gap(ui);
        kit::separator(ui, theme);
        gap(ui);
        kit::caption(ui, theme, "Running now");
        if let Some(error) = &status.error {
            kit::note_colored(ui, theme, error, Color32::from_rgb(0xef, 0x44, 0x44));
        } else if !cap.enabled {
            kit::note(ui, theme, "The frame cap is off. Games that already have the limiter keep running uncapped.");
        } else if status.running.is_empty() && status.driver.is_empty() {
            kit::note(ui, theme, "No capped game is running. Start one and it shows up here within a few seconds.");
        }
        let mut blacklist = None;
        for proc in &status.running {
            let cap_text = if proc.cap > 0.0 { format!("capped at {}", trim(proc.cap)) } else if cap.enabled && cap.scanline != 0 { "scanline sync".to_owned() } else { "no cap".to_owned() };
            let text = format!("{}  ·  {}  ·  {} FPS  ·  {}", proc.name, framecap::api_names(proc.apis), trim(proc.fps), cap_text);
            if running_row(ui, theme, proc.pid, &text, green) {
                blacklist = Some(proc.name.clone());
            }
        }
        for game in &status.driver {
            let (text, color) = match &game.result {
                Ok(active) => (
                    format!("limited to {} FPS by {}{}", active.fps, active.via, if active.needs_restart { ", from the game's next start" } else { "" }),
                    if active.needs_restart { amber } else { green },
                ),
                Err(reason) => (format!("not capped: {reason}"), amber),
            };
            let system = game.system.map_or(String::new(), |system| format!("  ·  {system}"));
            if running_row(ui, theme, game.pid, &format!("{}{system}  ·  {text}", game.name), color) {
                blacklist = Some(game.name.clone());
            }
        }
        if let Some(name) = blacklist {
            cap.blacklist(&name);
            state.exclude_draft = None;
            changed = true;
        }
        for (name, why) in &status.skipped {
            kit::note_colored(ui, theme, &format!("{name}  ·  not capped: {why}"), amber);
        }

        if changed {
            self.settings.frame_cap.normalize();
            self.mark_dirty();
            framecap::apply(&self.settings.frame_cap);
            state.status = None;
            bus::log::info("Frame cap", if self.settings.frame_cap.enabled { format!("Frame cap on: {} FPS, {} per-game cap(s).", trim(self.settings.frame_cap.fps), self.settings.frame_cap.apps.len()) } else { "Frame cap off.".to_owned() });
        }
        ui.data_mut(|data| data.insert_temp(key, state));
    }
}
