//! Settings > General > Performance & logs > Cache: every file the suite keeps
//! only to be faster, or that the older separate apps left behind, with its size
//! and a way to clear it. Nothing listed here holds settings or user choices.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::suite::{latency_dir, tasks_dir};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CacheKind {
    ProcessIcons,
    SensorCatalog,
    Leftovers,
}

#[derive(Clone)]
pub(crate) struct CacheItem {
    pub kind: CacheKind,
    pub title: &'static str,
    pub detail: &'static str,
    pub size: u64,
}

/// Chromium folders and files the Electron builds of the Latency Monitor kept
/// in their data folder. The first launch of the suite copied them along; the
/// Rust parts never read them.
const ELECTRON_LEFTOVERS: &[&str] = &[
    "Cache",
    "Code Cache",
    "DIPS",
    "DIPS-journal",
    "DawnCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    "Extension State",
    "GPUCache",
    "GPUPersistentCache",
    "GrShaderCache",
    "Local State",
    "Local Storage",
    "Network",
    "Preferences",
    "Session Storage",
    "ShaderCache",
    "Shared Dictionary",
    "SharedStorage",
    "blob_storage",
    "Trust Tokens",
    "Trust Tokens-journal",
    "declarative_performance_observer.db",
    "declarative_performance_observer.db-journal",
];

/// Names never copied from the old apps on first launch (see `suite::prepare`).
pub(crate) fn electron_leftover_names() -> &'static [&'static str] {
    ELECTRON_LEFTOVERS
}

fn paths(kind: CacheKind) -> Vec<PathBuf> {
    match kind {
        CacheKind::ProcessIcons => vec![tasks_dir().join("process-icon-cache"), tasks_dir().join("process-icon-cache.json")],
        CacheKind::SensorCatalog => vec![crate::platform::config_dir().join("sensor-catalog.json")],
        CacheKind::Leftovers => {
            let mut list: Vec<PathBuf> = ELECTRON_LEFTOVERS.iter().map(|name| latency_dir().join(name)).collect();
            // The Electron System Monitor's cache folder.
            list.push(crate::platform::config_dir().join("cache"));
            // Administrator scripts the System part writes and runs; old ones can stay
            // behind when Windows is shut down while one runs.
            if let Ok(entries) = std::fs::read_dir(tasks_dir()) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    let old = entry
                        .metadata()
                        .and_then(|meta| meta.modified())
                        .ok()
                        .and_then(|time| time.elapsed().ok())
                        .is_some_and(|age| age > Duration::from_secs(600));
                    if name.starts_with("elevated-") && name.ends_with(".ps1") && old {
                        list.push(entry.path());
                    }
                }
            }
            list
        }
    }
}

fn size_of(path: &PathBuf) -> u64 {
    match std::fs::metadata(path) {
        Ok(meta) if meta.is_dir() => crate::directory_size(path),
        Ok(meta) => meta.len(),
        Err(_) => 0,
    }
}

fn measure() -> Vec<CacheItem> {
    [
        (
            CacheKind::ProcessIcons,
            "Process icons",
            "Program icons shown on the System pages. They are extracted again as programs run.",
        ),
        (
            CacheKind::SensorCatalog,
            "Sensor list",
            "The sensors found last time, so the dashboard fills in at once when the suite starts. Rebuilt from the next sensor reading.",
        ),
        (
            CacheKind::Leftovers,
            "Leftovers from the older apps",
            "Browser cache the earlier Electron versions kept, and stale administrator scripts. Nothing in the suite uses them.",
        ),
    ]
    .into_iter()
    .map(|(kind, title, detail)| CacheItem { kind, title, detail, size: paths(kind).iter().map(size_of).sum() })
    .collect()
}

static MEASURED: Mutex<Option<(Instant, Vec<CacheItem>)>> = Mutex::new(None);

/// The cache items with their sizes, measured at most every few seconds.
pub(crate) fn items() -> Vec<CacheItem> {
    let mut guard = MEASURED.lock().unwrap_or_else(|poison| poison.into_inner());
    let stale = guard.as_ref().is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(5));
    if stale {
        *guard = Some((Instant::now(), measure()));
    }
    guard.as_ref().map(|(_, items)| items.clone()).unwrap_or_default()
}

/// Deletes one kind of cache files. Returns the bytes freed.
pub(crate) fn clear(kind: CacheKind) -> u64 {
    let mut freed = 0;
    for path in paths(kind) {
        let size = size_of(&path);
        let removed = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        if removed.is_ok() {
            freed += size;
        }
    }
    *MEASURED.lock().unwrap_or_else(|poison| poison.into_inner()) = None;
    freed
}
