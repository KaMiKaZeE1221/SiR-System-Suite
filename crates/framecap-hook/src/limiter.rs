//! Frame pacing: decides how long each present waits.
//!
//! * Async: waits after the present, with a plain high-resolution sleep. The
//!   lightest on the CPU; frame times can wobble by a fraction of a millisecond.
//! * Front edge sync: waits after the present and finishes the wait with a short
//!   spin, so the next frame starts exactly on time. Lower input latency.
//! * Back edge sync: waits before the present, also precise, so frames reach the
//!   screen at even intervals. The smoothest frame times, a frame more latency.
//! * Scanline sync: instead of a frame rate, waits until the display is drawing a
//!   chosen line before presenting, which parks the tear line there.
//!
//! The schedule catches up after a short hitch (so the average stays on the cap)
//! but gives up and restarts after a frame that took longer than one cap period.

use std::sync::Mutex;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

use framecap::{Config, MODE_ASYNC, MODE_BACK};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::Threading::{CreateWaitableTimerExW, INFINITE, SetWaitableTimer, SwitchToThread, WaitForSingleObject};

static FPS_MILLI: AtomicU32 = AtomicU32::new(0);
static MODE: AtomicU32 = AtomicU32::new(0);
static SCANLINE: AtomicI32 = AtomicI32::new(0);
static MEASURED_MILLI: AtomicU32 = AtomicU32::new(0);

struct State {
    period: i64,
    next: i64,
    last_present: i64,
    avg_interval: f64,
}

static STATE: Mutex<State> = Mutex::new(State { period: 0, next: 0, last_present: 0, avg_interval: 0.0 });

/// Thread presenting right now (0 = none). Thread-local storage is avoided on
/// purpose: in a DLL loaded into a running process it is not reliable on every
/// target, and a present that calls another hooked present must pass through.
static PRESENTING: AtomicU32 = AtomicU32::new(0);
/// One high-resolution timer; the lock also keeps two presenting threads from
/// arming it at once.
static TIMER: Mutex<usize> = Mutex::new(0);

pub fn set_config(config: Config) {
    FPS_MILLI.store(config.fps_milli, Ordering::Relaxed);
    MODE.store(config.mode, Ordering::Relaxed);
    SCANLINE.store(config.scanline, Ordering::Relaxed);
}

/// Whether a cap (or scanline sync) is in force.
pub fn active() -> bool {
    FPS_MILLI.load(Ordering::Relaxed) > 0 || SCANLINE.load(Ordering::Relaxed) != 0
}

/// (measured fps, cap in force), both in thousandths.
pub fn status() -> (u32, u32) {
    let cap = if SCANLINE.load(Ordering::Relaxed) != 0 { 0 } else { FPS_MILLI.load(Ordering::Relaxed) };
    (MEASURED_MILLI.load(Ordering::Relaxed), cap)
}

pub fn qpc() -> i64 {
    let mut value = 0i64;
    unsafe { QueryPerformanceCounter(&mut value) };
    value
}

pub fn frequency() -> i64 {
    static FREQ: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *FREQ.get_or_init(|| {
        let mut value = 0i64;
        unsafe { QueryPerformanceFrequency(&mut value) };
        value.max(1)
    })
}

/// Whether this thread is already inside a hooked present.
pub fn presenting_here() -> bool {
    PRESENTING.load(Ordering::Acquire) == unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
}

/// Runs one present call (`call`) with the limiter around it. Presents nested
/// inside another hooked present (one API calling another) pass straight through.
pub fn frame<R>(api: u32, call: impl FnOnce() -> R) -> R {
    crate::APIS.fetch_or(api, Ordering::Relaxed);
    let thread = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    let owner = PRESENTING.compare_exchange(0, thread, Ordering::AcqRel, Ordering::Acquire);
    let nested = owner == Err(thread);
    let result = if nested {
        call()
    } else {
        let fps_milli = FPS_MILLI.load(Ordering::Relaxed);
        let mode = MODE.load(Ordering::Relaxed);
        let scanline = SCANLINE.load(Ordering::Relaxed);
        let period = if fps_milli > 0 { (frequency() as f64 * 1000.0 / fps_milli as f64) as i64 } else { 0 };
        if scanline != 0 {
            crate::gfx::scanline_wait(scanline);
            let result = call();
            record_present();
            result
        } else if period <= 0 {
            reset();
            let result = call();
            record_present();
            result
        } else if mode == MODE_BACK {
            pace(period, true);
            let result = call();
            record_present();
            result
        } else {
            let result = call();
            record_present();
            pace(period, mode != MODE_ASYNC);
            result
        }
    };
    if owner.is_ok() {
        PRESENTING.store(0, Ordering::Release);
    }
    result
}

fn reset() {
    if let Ok(mut state) = STATE.lock() {
        state.next = 0;
        state.period = 0;
    }
}

fn pace(period: i64, precise: bool) {
    let target = {
        let Ok(mut state) = STATE.lock() else { return };
        let now = qpc();
        if state.period != period {
            state.period = period;
            state.next = 0;
        }
        if state.next == 0 || now > state.next + period {
            // First frame, or more than a frame behind: restart the schedule here.
            state.next = now + period;
            return;
        }
        let target = state.next;
        state.next += period;
        target
    };
    wait_until(target, precise);
}

fn record_present() {
    let now = qpc();
    let Ok(mut state) = STATE.lock() else { return };
    let interval = (now - state.last_present) as f64;
    state.last_present = now;
    let freq = frequency() as f64;
    if interval <= 0.0 || interval > freq {
        state.avg_interval = 0.0;
        return;
    }
    state.avg_interval = if state.avg_interval == 0.0 { interval } else { state.avg_interval * 0.92 + interval * 0.08 };
    MEASURED_MILLI.store((freq * 1000.0 / state.avg_interval) as u32, Ordering::Relaxed);
}

fn sleep_ticks(ticks: i64) {
    let hundred_ns = ticks * 10_000_000 / frequency();
    let Ok(mut slot) = TIMER.lock() else { return };
    if *slot == 0 {
        const HIGH_RESOLUTION: u32 = 0x2;
        const TIMER_ALL_ACCESS: u32 = 0x1F_0003;
        let mut handle = unsafe { CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), HIGH_RESOLUTION, TIMER_ALL_ACCESS) };
        if handle.is_null() {
            handle = unsafe { CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), 0, TIMER_ALL_ACCESS) };
        }
        *slot = handle as usize;
    }
    let timer = *slot as HANDLE;
    if timer.is_null() || hundred_ns <= 0 {
        std::thread::sleep(std::time::Duration::from_micros((hundred_ns.max(0) / 10) as u64));
        return;
    }
    let due = -hundred_ns;
    unsafe {
        if SetWaitableTimer(timer, &due, 0, None, std::ptr::null(), 0) != 0 {
            WaitForSingleObject(timer, INFINITE);
        }
    }
}

/// Waits until `target` (a QPC time). Precise waits sleep until about a
/// millisecond before and spin the rest.
pub fn wait_until(target: i64, precise: bool) {
    let freq = frequency();
    let spin_margin = freq / 1000; // 1 ms
    // Never hold a frame for more than a quarter second, whatever the clock says.
    let limit = qpc() + freq / 4;
    let target = target.min(limit);
    loop {
        let remaining = target - qpc();
        if remaining <= 0 {
            return;
        }
        if !precise {
            sleep_ticks(remaining);
            return;
        }
        if remaining > spin_margin + freq / 2000 {
            sleep_ticks(remaining - spin_margin);
            continue;
        }
        let mut spins = 0u32;
        while qpc() < target {
            spins = spins.wrapping_add(1);
            if spins % 64 == 0 {
                unsafe { SwitchToThread() };
            } else {
                std::hint::spin_loop();
            }
        }
        return;
    }
}
