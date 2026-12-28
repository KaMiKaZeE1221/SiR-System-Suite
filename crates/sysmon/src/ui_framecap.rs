//! Settings → Monitor → Frame cap: the RTSS-driven frame rate limiter.

use std::time::{Duration, Instant};

use eframe::egui::{Color32, Id, Ui};

use crate::{
    NativeMonitorApp,
    framecap::{self, AppCap, MODES, RtssStatus},
    kit::{self, ButtonKind, CardStyle},
    theme::{Theme, icon},
};

/// UI-only state kept in egui's memory: RTSS status (refreshed every few
/// seconds), the "add a game" draft and the last result message.
#[derive(Clone, Default)]
struct Ui_ {
    status: Option<(Instant, RtssStatus)>,
    new_exe: String,
    new_fps: f64,
    message: Option<(String, bool)>,
}

fn gap(ui: &mut Ui) {
    ui.add_space(8.0);
}

impl NativeMonitorApp {
    pub(crate) fn section_frame_cap(&mut self, ui: &mut Ui, theme: &Theme) {
        let key = Id::unique("frame-cap-ui");
        let mut state: Ui_ = ui.data_mut(|data| data.get_temp::<Ui_>(key)).unwrap_or_else(|| Ui_ { new_fps: 60.0, ..Default::default() });
        if state.status.as_ref().is_none_or(|(when, _)| when.elapsed() > Duration::from_secs(3)) {
            state.status = Some((Instant::now(), framecap::status()));
        }
        let status = state.status.as_ref().map(|(_, status)| status.clone()).unwrap_or_default();
        let green = Color32::from_rgb(0x19, 0xdb, 0x63);
        let amber = Color32::from_rgb(0xf5, 0xa5, 0x24);

        kit::note(
            ui,
            theme,
            "Caps the frame rate of games with RivaTuner Statistics Server's own limiter, the same way RTSS does it. SiR writes the limit into RTSS's profiles; RTSS does the capping, so it must be installed and running.",
        );
        gap(ui);
        if !status.installed {
            kit::note_colored(ui, theme, "RivaTuner Statistics Server is not installed. Install it (it comes with MSI Afterburner, or on its own from Guru3D), then come back here.", amber);
            gap(ui);
            if kit::button(ui, theme, icon::BOX_ARROW_UP_RIGHT, "Get RivaTuner Statistics Server", ButtonKind::Normal).clicked() {
                let _ = crate::bridge::open_external("https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/");
            }
            ui.data_mut(|data| data.insert_temp(key, state));
            return;
        }
        let line = format!(
            "RTSS {} · {}{}",
            if status.version.is_empty() { "installed".to_owned() } else { format!("v{}", status.version) },
            if status.running { "running" } else { "not running" },
            if status.writable { "" } else { " · run SiR System Suite as administrator to change its profiles" },
        );
        kit::note_colored(ui, theme, &line, if status.running && status.writable { green } else { amber });
        if !status.running {
            gap(ui);
            if kit::button(ui, theme, icon::PLAY_FILL, "Start RTSS", ButtonKind::Normal).clicked() {
                state.message = Some(match framecap::start_rtss() {
                    Ok(()) => ("Starting RTSS…".into(), false),
                    Err(error) => (error, true),
                });
                state.status = None;
            }
        }
        gap(ui);

        let mut changed = false;
        let cap = &mut self.settings.frame_cap;
        if kit::switch_row_styled(ui, theme, "Enable frame cap", &mut cap.enabled, status.writable, CardStyle::Highlight) {
            changed = true;
        }
        gap(ui);
        let width = ui.available_width();
        let half = ((width - 10.0) / 2.0).floor();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.vertical(|ui| {
                ui.set_width(half);
                kit::caption(ui, theme, "Frame rate limit (FPS, 0 = no limit)");
                changed |= kit::number_input(ui, theme, Id::unique("frame-cap-fps"), &mut cap.fps, 0.0..=1000.0, 3, "e.g. 141", half);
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
        if kit::number_input(ui, theme, Id::unique("frame-cap-scanline"), &mut scanline, -4320.0..=4320.0, 0, "0", width) {
            cap.scanline = scanline.round() as i32;
            changed = true;
        }
        gap(ui);
        kit::note(
            ui,
            theme,
            "Async adds the least load. Front and back edge sync pace frames more evenly (back edge gives the smoothest frame times, front edge the lower latency). NVIDIA Reflex uses Reflex's own limiter on GeForce cards in games that support it. Scanline sync locks the tear line to one place without V-Sync.",
        );

        // Per-game caps.
        gap(ui);
        kit::separator(ui, theme);
        gap(ui);
        kit::caption(ui, theme, "Per-game caps (win over the limit above)");
        let mut remove = None;
        for (index, app) in cap.apps.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let exe_width = (width - 120.0 - 90.0 - 16.0).max(120.0);
                // Applied when the field loses focus, not on every key.
                if kit::text_input(ui, theme, &mut app.exe, "game.exe", exe_width).lost_focus() {
                    changed = true;
                }
                changed |= kit::number_input(ui, theme, Id::unique(("frame-cap-app-fps", index)), &mut app.fps, 0.0..=1000.0, 3, "FPS", 120.0);
                if kit::button_auto(ui, theme, "Remove", ButtonKind::Danger).clicked() {
                    remove = Some(index);
                }
            });
            ui.add_space(6.0);
        }
        if let Some(index) = remove {
            cap.apps.remove(index);
            changed = true;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let exe_width = (width - 120.0 - 90.0 - 16.0).max(120.0);
            kit::text_input(ui, theme, &mut state.new_exe, "Game executable, e.g. game.exe", exe_width);
            kit::number_input(ui, theme, Id::unique("frame-cap-new-fps"), &mut state.new_fps, 0.0..=1000.0, 3, "FPS", 120.0);
            let name = state.new_exe.trim().to_owned();
            let valid = name.to_lowercase().ends_with(".exe") && !cap.apps.iter().any(|app| app.exe.eq_ignore_ascii_case(&name));
            if kit::button_auto(ui, theme, "Add", ButtonKind::Primary).clicked() && valid {
                cap.apps.push(AppCap { exe: name, fps: state.new_fps });
                state.new_exe.clear();
                changed = true;
            }
        });

        if changed {
            self.settings.frame_cap.normalize();
            self.mark_dirty();
            state.message = Some(self.apply_frame_cap(&status));
        }
        if let Some((message, error)) = &state.message {
            gap(ui);
            kit::note_colored(ui, theme, message, if *error { Color32::from_rgb(0xef, 0x44, 0x44) } else { green });
        }
        ui.data_mut(|data| data.insert_temp(key, state));
    }

    /// Writes the caps to RTSS; returns the message to show and whether it failed.
    fn apply_frame_cap(&mut self, status: &RtssStatus) -> (String, bool) {
        if !status.writable {
            return ("Not applied: RTSS's profiles can only be changed when SiR System Suite runs as administrator.".into(), true);
        }
        match framecap::apply(&self.settings.frame_cap) {
            Ok(managed) => {
                self.settings.frame_cap.managed_apps = managed;
                self.mark_dirty();
                let cap = &self.settings.frame_cap;
                let text = if !cap.enabled {
                    "Frame cap off: the limits SiR set in RTSS are cleared.".to_owned()
                } else if cap.fps > 0.0 {
                    format!("Applied: games are capped at {} FPS by RTSS{}.", trim(cap.fps), if cap.apps.is_empty() { String::new() } else { format!(", with {} per-game cap(s)", cap.apps.len()) })
                } else {
                    "Applied: no global cap; per-game caps only.".to_owned()
                };
                bus::log::info("Frame cap", text.clone());
                (if status.running { text } else { format!("{text} Start RTSS for it to take effect.") }, false)
            }
            Err(error) => (error, true),
        }
    }
}

fn trim(fps: f64) -> String {
    let text = format!("{fps:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

