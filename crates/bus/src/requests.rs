//! Requests one part makes of the suite, such as opening another part's page.
//! The suite reads them once a frame with [`take`].

use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Open the System Monitor dashboard.
    OpenDashboard,
    /// Open the Task Manager's Processes page.
    OpenProcesses,
    /// Add a Latency Monitor target and open the Targets page.
    MonitorLatency { label: String, address: String },
}

static QUEUE: Mutex<Vec<Request>> = Mutex::new(Vec::new());

pub fn send(request: Request) {
    QUEUE.lock().unwrap_or_else(|poison| poison.into_inner()).push(request);
}

pub fn take() -> Vec<Request> {
    std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|poison| poison.into_inner()))
}
