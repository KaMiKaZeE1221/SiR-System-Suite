//! Frame cap settings and the link to SiR's own frame limiter (crates/framecap).
//!
//! The limiter is a small DLL the suite loads into games; it paces their
//! present calls itself. No other program (RTSS or anything else) is needed.

use serde::{Deserialize, Serialize};

pub use framecap::api_names;
pub use framecap::driver::{leftover, restore_all, shutdown};
pub use framecap::service::{DEFAULT_EXCLUDE, ServiceStatus};

/// Limiter modes.
pub const MODES: &[(&str, &str)] = &[("async", "Async"), ("front", "Front edge sync"), ("back", "Back edge sync")];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppCap {
    /// The game's executable name, such as `game.exe`.
    pub exe: String,
    pub fps: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FrameCapSettings {
    pub enabled: bool,
    /// The cap for every game. 0 = no global cap (per-game caps only).
    pub fps: f64,
    pub mode: String,
    /// Scanline sync line; 0 = off, negative counts up from the bottom.
    pub scanline: i32,
    /// Per-game caps, which win over the global cap.
    pub apps: Vec<AppCap>,
    /// Programs never to cap, besides the built-in list.
    pub exclude: Vec<String>,
    /// Cap games with an anti-cheat through the graphics driver.
    pub driver_caps: bool,
    /// Programs always capped by the graphics driver.
    pub driver_apps: Vec<String>,
}

impl Default for FrameCapSettings {
    fn default() -> Self {
        Self { enabled: false, fps: 141.0, mode: "async".into(), scanline: 0, apps: Vec::new(), exclude: Vec::new(), driver_caps: true, driver_apps: Vec::new() }
    }
}

impl FrameCapSettings {
    /// Puts a program on the never-cap list. Its per-game cap goes, as that would win.
    pub fn blacklist(&mut self, exe: &str) {
        let name = exe.trim().to_lowercase();
        self.apps.retain(|app| !app.exe.trim().eq_ignore_ascii_case(&name));
        if !name.is_empty() && !self.exclude.contains(&name) {
            self.exclude.push(name);
        }
    }

    pub fn normalize(&mut self) {
        self.fps = clamp_fps(self.fps);
        if !MODES.iter().any(|(key, _)| *key == self.mode) {
            self.mode = "async".into();
        }
        self.scanline = self.scanline.clamp(-4320, 4320);
        for app in &mut self.apps {
            app.exe = app.exe.trim().to_owned();
            app.fps = clamp_fps(app.fps);
        }
        self.apps.retain(|app| !app.exe.is_empty());
        for list in [&mut self.exclude, &mut self.driver_apps] {
            *list = list.iter().map(|name| name.trim().to_lowercase()).filter(|name| !name.is_empty()).collect();
            list.dedup();
        }
    }
}

fn clamp_fps(fps: f64) -> f64 {
    if fps.is_finite() { (fps.clamp(0.0, 1000.0) * 1000.0).round() / 1000.0 } else { 0.0 }
}

fn milli(fps: f64) -> u32 {
    (clamp_fps(fps) * 1000.0).round() as u32
}

/// Sends the settings to the limiter (starting its service on first use).
pub fn apply(settings: &FrameCapSettings) {
    let source_dir = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join("framecap"))).unwrap_or_default();
    framecap::service::update(framecap::service::ServiceConfig {
        enabled: settings.enabled,
        mode: match settings.mode.as_str() {
            "front" => framecap::MODE_FRONT,
            "back" => framecap::MODE_BACK,
            _ => framecap::MODE_ASYNC,
        },
        global_milli: milli(settings.fps),
        scanline: settings.scanline,
        apps: settings.apps.iter().map(|app| (app.exe.to_lowercase(), milli(app.fps))).collect(),
        exclude: settings.exclude.clone(),
        driver_caps: settings.driver_caps,
        driver_apps: settings.driver_apps.clone(),
        source_dir,
        version: env!("CARGO_PKG_VERSION").to_owned(),
    });
}

pub fn status() -> ServiceStatus {
    framecap::service::status()
}
