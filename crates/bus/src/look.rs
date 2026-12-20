//! The suite's colours, set by the System Monitor part (Settings > Monitor >
//! Appearance) and followed by the Task Manager and Latency Monitor parts, so the
//! whole window has one theme.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub dark: bool,
    pub accent: [u8; 3],
    pub bg: [u8; 3],
    pub surface: [u8; 3],
    pub text: [u8; 3],
    pub muted: [u8; 3],
    /// Card fill and card border, shared by every page so cards look the same everywhere.
    pub card: [u8; 3],
    pub border: [u8; 3],
    /// Raised fill inside cards (inputs, segmented controls, hovered rows).
    pub raised: [u8; 3],
}

impl Look {
    pub fn hex(color: [u8; 3]) -> String {
        format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2])
    }
}

static LOOK: Mutex<Option<Look>> = Mutex::new(None);
static REVISION: AtomicU64 = AtomicU64::new(0);

/// Publishes the suite's colours; parts notice through [`revision`].
pub fn set(look: Look) {
    let mut current = LOOK.lock().unwrap_or_else(|poison| poison.into_inner());
    if *current != Some(look) {
        *current = Some(look);
        REVISION.fetch_add(1, Ordering::SeqCst);
    }
}

/// The suite's colours, when the parts run inside the suite and they are known.
pub fn get() -> Option<Look> {
    if !crate::embedded() {
        return None;
    }
    *LOOK.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// Changes every time the colours change.
pub fn revision() -> u64 {
    REVISION.load(Ordering::SeqCst)
}