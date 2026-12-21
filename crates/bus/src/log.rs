//! One activity log for the whole suite. The System and Network parts queue
//! entries here (from any thread); the suite writes them to its readable log
//! file, which honours Settings > General > "Enable readable file logging" and
//! "Advanced logging" (DEBUG entries).

use std::sync::Mutex;

pub struct Entry {
    pub level: &'static str,
    pub source: &'static str,
    pub message: String,
}

static QUEUE: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

/// Entries kept when nothing drains the queue (a part running on its own).
const LIMIT: usize = 500;

pub fn write(level: &'static str, source: &'static str, message: impl Into<String>) {
    if !crate::embedded() {
        return;
    }
    if let Ok(mut queue) = QUEUE.lock() {
        if queue.len() >= LIMIT {
            queue.remove(0);
        }
        queue.push(Entry { level, source, message: message.into() });
    }
}

pub fn info(source: &'static str, message: impl Into<String>) {
    write("INFO", source, message);
}

pub fn warn(source: &'static str, message: impl Into<String>) {
    write("WARN", source, message);
}

/// Written only with Advanced logging on.
pub fn debug(source: &'static str, message: impl Into<String>) {
    write("DEBUG", source, message);
}

pub fn take() -> Vec<Entry> {
    QUEUE.lock().map(|mut queue| std::mem::take(&mut *queue)).unwrap_or_default()
}
