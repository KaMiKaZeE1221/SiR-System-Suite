use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

use discord_rich_presence::{DiscordIpc, DiscordIpcClient, activity};
use serde_json::{Value, json};

const DISCORD_CLIENT_ID: &str = "1479994487215227094";

pub struct DiscordPresence {
    client: Mutex<Option<DiscordIpcClient>>,
    enabled: AtomicBool,
    connected: AtomicBool,
    last_error: Mutex<String>,
    /// When the app started, so the elapsed time survives reconnects.
    started: i64,
}

impl DiscordPresence {
    pub fn new() -> Self {
        Self {
            client: Mutex::new(None),
            enabled: AtomicBool::new(false),
            connected: AtomicBool::new(false),
            last_error: Mutex::new(String::new()),
            started: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_secs() as i64)
                .unwrap_or(0),
        }
    }

    /// Called every few seconds from a background thread. While presence is on, it
    /// connects when Discord starts after the app, and reconnects when Discord restarts.
    pub fn maintain(&self) {
        if !self.enabled.load(Ordering::Relaxed) {
            return;
        }
        let alive = self.connected.load(Ordering::Relaxed)
            && self
                .client
                .lock()
                .ok()
                .and_then(|mut stored| stored.as_mut().map(|client| self.send_activity(client).is_ok()))
                .unwrap_or(false);
        if !alive {
            self.disconnect();
            self.connect();
        }
    }

    pub fn set_enabled(&self, enabled: bool) -> Value {
        self.enabled.store(enabled, Ordering::Relaxed);
        if !enabled {
            self.disconnect();
            return self.status();
        }
        self.disconnect();
        self.connect();
        self.status()
    }

    fn connect(&self) {
        let mut client = DiscordIpcClient::new(DISCORD_CLIENT_ID);
        match client.connect().and_then(|_| self.send_activity(&mut client)) {
            Ok(()) => {
                self.connected.store(true, Ordering::Relaxed);
                if let Ok(mut error) = self.last_error.lock() {
                    error.clear();
                }
                if let Ok(mut stored) = self.client.lock() {
                    *stored = Some(client);
                }
            }
            Err(error) => {
                self.connected.store(false, Ordering::Relaxed);
                if let Ok(mut stored_error) = self.last_error.lock() {
                    *stored_error = error.to_string();
                }
            }
        }
    }

    fn send_activity(
        &self,
        client: &mut DiscordIpcClient,
    ) -> Result<(), discord_rich_presence::error::Error> {
        // Same presence as the Electron build: details, version line, elapsed time,
        // the app's artwork and a link to the project.
        let version = env!("CARGO_PKG_VERSION");
        let state = format!("SiR System Suite | v{version}");
        let small_text = format!("Version {version}");
        let started = self.started;
        client.set_activity(
                activity::Activity::new()
                    // Shown as "Playing SiR System Suite" instead of the Discord application's own name.
                    .name("SiR System Suite")
                    .details("Monitoring system performance")
                    .state(&state)
                    .timestamps(activity::Timestamps::new().start(started))
                    .assets(
                        activity::Assets::new()
                            .large_image("sir_sm_circle")
                            .large_text("SiR System Suite")
                            .small_image("sir_sm_circle")
                            .small_text(&small_text),
                    )
                    .buttons(vec![activity::Button::new(
                        "SiR System Suite",
                        "https://github.com/KaMiKaZeE1221/SiR-System-Suite",
                    )]),
            )
    }

    pub fn status(&self) -> Value {
        let error = self
            .last_error
            .lock()
            .map(|value| value.clone())
            .unwrap_or_default();
        json!({
            "enabled": self.enabled.load(Ordering::Relaxed),
            "connected": self.connected.load(Ordering::Relaxed),
            "connecting": false,
            "error": error
        })
    }

    pub fn disconnect(&self) {
        if let Ok(mut stored) = self.client.lock()
            && let Some(mut client) = stored.take()
        {
            let _ = client.clear_activity();
            let _ = client.close();
        }
        self.connected.store(false, Ordering::Relaxed);
    }
}

impl Drop for DiscordPresence {
    fn drop(&mut self) {
        self.disconnect();
    }
}
