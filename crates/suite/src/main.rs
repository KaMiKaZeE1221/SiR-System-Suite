#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! SiR System Suite. Stage 1: the three apps build together as libraries.

fn main() -> eframe::Result {
    match std::env::args().nth(1).as_deref() {
        Some("--taskmgr") => taskmgr::standalone_main(),
        Some("--latency") => latency::standalone_main(),
        _ => sysmon::standalone_main(),
    }
}