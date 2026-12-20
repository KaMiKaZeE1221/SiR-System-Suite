//! GPU readings from the suite's sensor host (LibreHardwareMonitor), published by
//! the System Monitor part so the Task Manager's Performance page can show power
//! and clocks for every vendor without starting its own sensor reader.

use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GpuReading {
    pub name: String,
    /// Watts.
    pub power: f64,
    /// MHz.
    pub core_clock: f64,
    pub memory_clock: f64,
    /// Bytes.
    pub used: f64,
    pub total: f64,
    /// Percent.
    pub utilization: f64,
    /// `(engine name, load %)`, such as `("D3D 3D", 41.0)`.
    pub engines: Vec<(String, f64)>,
}

static READINGS: Mutex<Option<(Instant, Vec<GpuReading>)>> = Mutex::new(None);

pub fn publish(readings: Vec<GpuReading>) {
    *READINGS.lock().unwrap_or_else(|poison| poison.into_inner()) = Some((Instant::now(), readings));
}

/// The latest readings, when the sensor host delivered some in the last 15 seconds.
pub fn latest() -> Option<Vec<GpuReading>> {
    let guard = READINGS.lock().unwrap_or_else(|poison| poison.into_inner());
    guard
        .as_ref()
        .filter(|(at, readings)| at.elapsed() < Duration::from_secs(15) && !readings.is_empty())
        .map(|(_, readings)| readings.clone())
}
