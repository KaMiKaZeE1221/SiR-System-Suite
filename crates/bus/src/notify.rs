//! Windows notifications raised by any part. The suite shell reads them with
//! [`take`] and shows the ones the user's notification settings allow.

use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A new version, or a finished or failed update download.
    Update,
    /// A sensor alert rule fired.
    Sensor,
    /// A latency target is slow or not responding.
    Latency,
    /// The frame cap reached a game, or left one alone.
    FrameCap,
    /// Something in the suite stopped working.
    Problem,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub kind: Kind,
    pub title: String,
    pub body: String,
    /// Shown even while a full-screen app has notifications held back.
    pub critical: bool,
}

static QUEUE: Mutex<Vec<Notification>> = Mutex::new(Vec::new());

/// Queued at most: more than this between two frames is a flood nobody reads.
const LIMIT: usize = 32;

pub fn send(kind: Kind, title: impl Into<String>, body: impl Into<String>, critical: bool) {
    let mut queue = QUEUE.lock().unwrap_or_else(|poison| poison.into_inner());
    if queue.len() < LIMIT {
        queue.push(Notification { kind, title: title.into(), body: body.into(), critical });
    }
}

pub fn take() -> Vec<Notification> {
    std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|poison| poison.into_inner()))
}
