//! Reads the packet engine once a second for its 60-second graphs.
//!
//! One thread of its own, so the graphs stay complete while another page is open
//! without redrawing that page: readings wait here until the next frame collects them.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::Value;

const PERIOD: Duration = Duration::from_secs(1);
/// A little more than the graphs show.
const KEPT: usize = 75;

#[derive(Default)]
struct State {
    active: bool,
    started: bool,
    closed: bool,
    readings: VecDeque<(Instant, Value)>,
}

#[derive(Default)]
pub struct EngineSampler {
    shared: Arc<(Mutex<State>, Condvar)>,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl EngineSampler {
    /// Starts or pauses the readings. While paused the thread sleeps.
    pub fn set_active(&self, active: bool) {
        let (state, changed) = &*self.shared;
        let mut guard = lock(state);
        if guard.active == active {
            return;
        }
        guard.active = active;
        if active && !guard.started {
            guard.started = true;
            let shared = Arc::clone(&self.shared);
            std::thread::spawn(move || run(&shared, crate::network::engine_sample));
        }
        changed.notify_all();
    }

    pub fn take(&self) -> VecDeque<(Instant, Value)> {
        std::mem::take(&mut lock(&self.shared.0).readings)
    }
}

impl Drop for EngineSampler {
    fn drop(&mut self) {
        lock(&self.shared.0).closed = true;
        self.shared.1.notify_all();
    }
}

fn run(shared: &(Mutex<State>, Condvar), read: impl Fn() -> Option<Value>) {
    let (state, changed) = shared;
    let mut guard = lock(state);
    while !guard.closed {
        if !guard.active {
            guard = changed.wait(guard).unwrap_or_else(|poisoned| poisoned.into_inner());
            continue;
        }
        drop(guard);
        let started = Instant::now();
        let reading = read();
        guard = lock(state);
        if let Some(reading) = reading {
            guard.readings.push_back((Instant::now(), reading));
            while guard.readings.len() > KEPT {
                guard.readings.pop_front();
            }
        }
        while guard.active && !guard.closed {
            let left = PERIOD.saturating_sub(started.elapsed());
            if left.is_zero() {
                break;
            }
            guard = changed.wait_timeout(guard, left).unwrap_or_else(|poisoned| poisoned.into_inner()).0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_while_active() {
        let shared = Arc::new((Mutex::new(State { active: true, ..State::default() }), Condvar::new()));
        let thread = {
            let shared = Arc::clone(&shared);
            std::thread::spawn(move || run(&shared, || Some(Value::Null)))
        };
        std::thread::sleep(Duration::from_millis(1500));
        {
            let mut guard = lock(&shared.0);
            assert_eq!(guard.readings.len(), 2);
            guard.active = false;
        }
        shared.1.notify_all();
        std::thread::sleep(Duration::from_millis(1500));
        {
            let mut guard = lock(&shared.0);
            assert_eq!(guard.readings.len(), 2);
            guard.closed = true;
        }
        shared.1.notify_all();
        thread.join().unwrap();
    }
}
