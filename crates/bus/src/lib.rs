//! What the parts of SiR System Suite share.
//!
//! The System Monitor, Task Manager and Latency Monitor parts were separate apps.
//! Inside the suite they share one window, so anything that used to be owned by
//! "the app" (fonts, the tray, the window) is owned here or by the suite shell.

pub mod fonts;
pub mod gpu;
pub mod log;
pub mod look;
pub mod motion;
pub mod notify;
pub mod requests;

use std::sync::atomic::{AtomicBool, Ordering};

static EMBEDDED: AtomicBool = AtomicBool::new(false);

/// Set once at start-up: the parts run inside the suite window, not as their own apps.
pub fn set_embedded(embedded: bool) {
    EMBEDDED.store(embedded, Ordering::Relaxed);
}

/// Whether the parts run inside the suite (no own tray, window chrome or instance lock).
pub fn embedded() -> bool {
    EMBEDDED.load(Ordering::Relaxed)
}