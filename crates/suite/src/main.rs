#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! SiR System Suite: SiR System Monitor, SiR Task Manager and SiR Latency Monitor
//! in one app. The System Monitor part owns the process and the window; see
//! `crates/sysmon/src/suite.rs` for the shell.

fn main() -> eframe::Result {
    // The network engine's elevated scheduled task runs the suite with a request flag.
    if taskmgr::handle_engine_request() {
        return Ok(());
    }
    sysmon::standalone_main()
}