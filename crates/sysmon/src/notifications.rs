//! Windows notifications: what may notify, when, and showing them.
//!
//! Every part queues notifications in `bus::notify`; the shell filters them here
//! against Settings → General → Notifications. Clicking one opens its page.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bus::notify::{Kind, Notification};
use eframe::egui::{self, Ui};
use serde::{Deserialize, Serialize};

use crate::NativeMonitorApp;
use crate::kit::{self, ButtonKind, CardStyle};
use crate::suite::SuitePage;
use crate::theme::Theme;

/// Show only while the suite is not the window in use.
pub const WHEN_AWAY: &str = "away";
pub const WHEN_ALWAYS: &str = "always";

/// The same notification is not repeated within this time.
const REPEAT_AFTER: Duration = Duration::from_secs(600);
/// How long sensor readings must keep failing before it is worth a notification.
const SENSORS_FAILING_AFTER: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationSettings {
    pub enabled: bool,
    pub updates: bool,
    pub sensors: bool,
    pub latency: bool,
    pub frame_cap: bool,
    pub problems: bool,
    pub when: String,
    pub quiet_full_screen: bool,
    pub sound: bool,
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            updates: true,
            sensors: true,
            latency: true,
            frame_cap: false,
            problems: true,
            when: WHEN_AWAY.into(),
            quiet_full_screen: true,
            sound: false,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Show,
    Drop,
    /// Shown once the full-screen app is gone.
    Hold,
}

impl NotificationSettings {
    pub fn normalize(&mut self) {
        if self.when != WHEN_ALWAYS {
            self.when = WHEN_AWAY.into();
        }
    }

    fn allows(&self, kind: Kind) -> bool {
        self.enabled
            && match kind {
                Kind::Update => self.updates,
                Kind::Sensor => self.sensors,
                Kind::Latency => self.latency,
                Kind::FrameCap => self.frame_cap,
                Kind::Problem => self.problems,
            }
    }

    pub fn verdict(&self, item: &Notification, focused: bool, full_screen: bool) -> Verdict {
        if !self.allows(item.kind) || (focused && self.when == WHEN_AWAY) {
            return Verdict::Drop;
        }
        if full_screen && self.quiet_full_screen && !item.critical {
            // An old alert is no use later; an update or a problem still is.
            return if matches!(item.kind, Kind::Update | Kind::Problem) { Verdict::Hold } else { Verdict::Drop };
        }
        Verdict::Show
    }
}

/// Run-time state, never saved.
#[derive(Default)]
pub(crate) struct NotificationState {
    /// Whether the suite is the window in use, set once a frame.
    pub focused: bool,
    held: Vec<Notification>,
    shown: HashMap<(String, String), Instant>,
    /// The version already announced in this run.
    pub announced_version: Option<String>,
    /// Sensor readings have failed since then; true once it was reported.
    sensors_failing: Option<(Instant, bool)>,
    capped: HashSet<u32>,
    skipped: HashSet<String>,
    cap_error: Option<String>,
    cap_checked: Option<Instant>,
}

/// Notifications clicked in Windows, waiting for the window to act on them.
static CLICKED: Mutex<Vec<Option<Kind>>> = Mutex::new(Vec::new());
/// Whether the last notification reached Windows.
static LAST_RESULT: Mutex<Option<Result<(), String>>> = Mutex::new(None);

/// "the NVIDIA driver" at the start of a sentence.
fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |first| first.to_uppercase().chain(chars).collect())
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// The id Windows lists the suite's notifications under. Test runs with their own
/// data folder use another one, so they never touch the installed suite's entry.
fn app_id() -> &'static str {
    if std::env::var_os("SIR_SUITE_USER_DATA").is_some_and(|value| !value.is_empty()) {
        "com.sir.systemsuite.test"
    } else {
        "com.sir.systemsuite"
    }
}

/// Tells Windows the name and icon to show on the suite's notifications.
pub(crate) fn register(data_dir: &std::path::Path) {
    let icon = data_dir.join("notification-icon.png");
    if !icon.is_file() {
        let _ = std::fs::write(&icon, include_bytes!("../assets/notification.png"));
    }
    let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .create_subkey(format!(r"Software\Classes\AppUserModelId\{}", app_id()));
    match key {
        Ok((key, _)) => {
            let _ = key.set_value("DisplayName", &crate::branding::APP_NAME);
            let _ = key.set_value("IconUri", &icon.to_string_lossy().to_string());
        }
        Err(error) => bus::log::warn("Notifications", format!("Could not register with Windows: {error}")),
    }
}

/// `kind` is None for the test notification.
fn show(ctx: &egui::Context, kind: Option<Kind>, title: String, body: String, sound: bool) {
    use tauri_winrt_notification::{Sound, Toast};
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let wake = ctx.clone();
        let result = Toast::new(app_id())
            .title(&title)
            .text1(&body)
            .sound(sound.then_some(Sound::Default))
            .on_activated(move |_| {
                lock(&CLICKED).push(kind);
                wake.request_repaint();
                Ok(())
            })
            .show()
            .map_err(|error| error.to_string());
        if let Err(error) = &result {
            bus::log::warn("Notifications", format!("Windows did not take a notification: {error}"));
        }
        *lock(&LAST_RESULT) = Some(result);
        ctx.request_repaint();
    });
}

/// Whether a full-screen app, a game or a presentation is in front.
fn full_screen() -> bool {
    use windows_sys::Win32::UI::Shell::{
        QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
    };
    let mut state = 0;
    let known = unsafe { SHQueryUserNotificationState(&mut state) } == 0;
    known && (state == QUNS_BUSY || state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE)
}

impl NativeMonitorApp {
    /// Collects what happened since the last pass and shows what the settings allow.
    pub(crate) fn pump_notifications(&mut self, ctx: &egui::Context) {
        self.watch_for_problems();
        let mut items = bus::notify::take();
        if items.is_empty() && self.notifications.held.is_empty() {
            return;
        }
        let full_screen = full_screen();
        items.splice(0..0, std::mem::take(&mut self.notifications.held));
        let settings = &self.settings.notifications;
        let state = &mut self.notifications;
        state.shown.retain(|_, at| at.elapsed() < REPEAT_AFTER);
        for item in items {
            match settings.verdict(&item, state.focused, full_screen) {
                Verdict::Drop => {}
                Verdict::Hold => {
                    if !state.held.contains(&item) {
                        state.held.push(item);
                    }
                }
                Verdict::Show => {
                    let key = (item.title.clone(), item.body.clone());
                    // Alert rules have their own repeat times; the rest must not nag.
                    let alert = matches!(item.kind, Kind::Sensor | Kind::Latency);
                    if alert || !state.shown.contains_key(&key) {
                        state.shown.insert(key, Instant::now());
                        show(ctx, Some(item.kind), item.title, item.body, settings.sound);
                    }
                }
            }
        }
    }

    /// Notices problems and frame cap changes that have no event of their own.
    fn watch_for_problems(&mut self) {
        let state = &mut self.notifications;
        match (&self.last_error, state.sensors_failing) {
            (None, _) => state.sensors_failing = None,
            (Some(_), None) => state.sensors_failing = Some((Instant::now(), false)),
            (Some(error), Some((since, false))) if since.elapsed() > SENSORS_FAILING_AFTER => {
                state.sensors_failing = Some((since, true));
                bus::notify::send(Kind::Problem, "Sensor readings have stopped", error.clone(), false);
            }
            _ => {}
        }
        if !self.settings.frame_cap.enabled || state.cap_checked.is_some_and(|at| at.elapsed() < Duration::from_secs(2)) {
            return;
        }
        state.cap_checked = Some(Instant::now());
        let status = crate::framecap::status();
        if status.error != state.cap_error {
            if let Some(error) = &status.error {
                bus::notify::send(Kind::Problem, "The frame cap is not working", error.clone(), false);
            }
            state.cap_error = status.error;
        }
        let running: HashSet<u32> = status.running.iter().map(|proc| proc.pid).chain(status.driver.iter().map(|game| game.pid)).collect();
        for proc in &status.running {
            if !state.capped.contains(&proc.pid) {
                bus::notify::send(Kind::FrameCap, "Frame cap active", format!("SiR is limiting the frame rate of {}.", proc.name), false);
            }
        }
        for game in &status.driver {
            if state.capped.contains(&game.pid) {
                continue;
            }
            match &game.result {
                Ok(active) if active.needs_restart => {
                    bus::notify::send(Kind::FrameCap, "Restart the game for its frame cap", format!("SiR set {} to limit {} to {} FPS. It applies the next time the game starts.", active.via, game.name, active.fps), false);
                }
                Ok(active) => {
                    bus::notify::send(Kind::FrameCap, "Frame cap active", format!("{} is limiting {} to {} FPS.", capital(active.via), game.name, active.fps), false);
                }
                Err(reason) => {
                    bus::notify::send(Kind::FrameCap, "Frame cap not used", format!("{} is not capped: {reason}.", game.name), false);
                }
            }
        }
        state.capped = running;
        for (name, reason) in &status.skipped {
            if reason.starts_with("protected") && state.skipped.insert(name.clone()) {
                bus::notify::send(Kind::FrameCap, "Frame cap not used", format!("{name} is {reason}, so SiR leaves it alone."), false);
            }
        }
    }

    /// Opens the page a clicked notification is about.
    pub(crate) fn handle_notification_clicks(&mut self, ctx: &egui::Context) {
        for kind in std::mem::take(&mut *lock(&CLICKED)) {
            let page = match kind {
                Some(Kind::Update) => {
                    self.set_saved_tab(SuitePage::GeneralSettings, "about");
                    Some(SuitePage::GeneralSettings)
                }
                Some(Kind::FrameCap) => {
                    self.set_saved_tab(SuitePage::MonitorSettings, "framecap");
                    Some(SuitePage::MonitorSettings)
                }
                Some(Kind::Sensor) => Some(SuitePage::Dashboard),
                Some(Kind::Latency) => Some(SuitePage::Latency),
                Some(Kind::Problem) => None,
                None => {
                    self.set_saved_tab(SuitePage::GeneralSettings, "notifications");
                    Some(SuitePage::GeneralSettings)
                }
            };
            if let Some(page) = page {
                self.sync_settings_tabs();
                self.open_page(ctx, page);
            }
            self.show_window(ctx);
        }
    }

    pub(crate) fn section_notifications(&mut self, ui: &mut Ui, theme: &Theme) {
        let settings = &mut self.settings.notifications;
        let mut changed = kit::switch_row_styled(ui, theme, "Show Windows notifications", &mut settings.enabled, true, CardStyle::Highlight);
        ui.add_space(8.0);
        let on = settings.enabled;
        kit::caption(ui, theme, "When");
        ui.add_space(4.0);
        let options = [
            (WHEN_AWAY.to_owned(), "Only while I'm not using SiR".to_owned()),
            (WHEN_ALWAYS.to_owned(), "Always".to_owned()),
        ];
        let width = ui.available_width();
        changed |= kit::select(ui, theme, "notifications-when", width, &options, &mut settings.when);
        ui.add_space(8.0);
        changed |= kit::switch_row_styled(ui, theme, "Hold back while a game or app is full screen", &mut settings.quiet_full_screen, on, CardStyle::Plain);
        changed |= kit::switch_row_styled(ui, theme, "Play a sound", &mut settings.sound, on, CardStyle::Plain);
        ui.add_space(8.0);
        kit::note(ui, theme, "Critical sensor alerts still come through during a full-screen game. Updates and problems wait until it closes. Windows' own Do not disturb can also hide notifications.");
        ui.add_space(10.0);
        let sound = settings.sound;
        let (test, windows) = kit::button_pair(
            ui,
            theme,
            ("", "Send a test notification", ButtonKind::Primary, on),
            ("", "Windows notification settings", ButtonKind::Normal, true),
        );
        if test.clicked() {
            show(ui.ctx(), None, "Notifications are working".into(), "This is how SiR System Suite will let you know.".into(), sound);
        }
        if windows.clicked()
            && let Err(error) = std::process::Command::new("explorer.exe").arg("ms-settings:notifications").spawn()
        {
            self.notify_error(format!("Could not open Windows settings: {error}"));
        }
        if let Some(Err(error)) = &*lock(&LAST_RESULT) {
            ui.add_space(8.0);
            kit::note(ui, theme, &format!("Windows did not take the last notification: {error}"));
        }
        if changed {
            self.mark_dirty();
        }
    }

    pub(crate) fn section_notification_kinds(&mut self, ui: &mut Ui, theme: &Theme) {
        let settings = &mut self.settings.notifications;
        let on = settings.enabled;
        let mut changed = false;
        for (label, value) in [
            ("App updates", &mut settings.updates),
            ("Sensor alerts", &mut settings.sensors),
            ("Latency and packet-loss alerts", &mut settings.latency),
            ("Frame cap: games capped or left alone", &mut settings.frame_cap),
            ("Problems with SiR itself", &mut settings.problems),
        ] {
            changed |= kit::switch_row_styled(ui, theme, label, value, on, CardStyle::Plain);
        }
        ui.add_space(8.0);
        kit::note(ui, theme, "Set the limits themselves in Settings → Monitor → Alerts (sensors) and Settings → Network → Alerts (latency). Click a notification to open its page.");
        if changed {
            self.mark_dirty();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: Kind, critical: bool) -> Notification {
        Notification { kind, title: "t".into(), body: "b".into(), critical }
    }

    #[test]
    fn follows_the_settings() {
        let mut settings = NotificationSettings::default();
        assert_eq!(settings.verdict(&item(Kind::Update, false), false, false), Verdict::Show);
        assert_eq!(settings.verdict(&item(Kind::Update, false), true, false), Verdict::Drop);
        assert_eq!(settings.verdict(&item(Kind::FrameCap, false), false, false), Verdict::Drop);
        settings.when = WHEN_ALWAYS.into();
        assert_eq!(settings.verdict(&item(Kind::Update, false), true, false), Verdict::Show);
        settings.enabled = false;
        assert_eq!(settings.verdict(&item(Kind::Sensor, true), false, false), Verdict::Drop);
    }

    #[test]
    fn full_screen_holds_updates_and_lets_critical_alerts_through() {
        let settings = NotificationSettings::default();
        assert_eq!(settings.verdict(&item(Kind::Update, false), false, true), Verdict::Hold);
        assert_eq!(settings.verdict(&item(Kind::Sensor, false), false, true), Verdict::Drop);
        assert_eq!(settings.verdict(&item(Kind::Sensor, true), false, true), Verdict::Show);
    }

    #[test]
    fn unknown_when_falls_back() {
        let mut settings: NotificationSettings = serde_json::from_str(r#"{"when":"x"}"#).unwrap();
        settings.normalize();
        assert_eq!(settings.when, WHEN_AWAY);
        assert!(settings.updates);
    }
}
