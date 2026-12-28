//! SiR frame limiter DLL.
//!
//! The suite loads this into a game. It hooks the calls that put a finished
//! frame on screen: DXGI `Present`/`Present1` (Direct3D 10, 11 and 12),
//! Direct3D 9 `Present`/`PresentEx`, OpenGL `wglSwapBuffers` and Vulkan
//! `vkQueuePresentKHR`. It holds each call back until the next frame is due.
//! The cap and the mode come from the suite through shared memory, so a change
//! in the suite takes effect within half a second without restarting the game.
//!
//! Nothing here may panic: a panic in a game's render thread would take the game
//! down with it. Every failure just leaves that API unhooked.

#![allow(clippy::missing_safety_doc)]

mod gfx;
mod limiter;

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{HINSTANCE, TRUE};
use windows_sys::Win32::System::LibraryLoader::{DisableThreadLibraryCalls, GetModuleFileNameW};
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;

/// `API_*` bits for the APIs this process presented with.
pub(crate) static APIS: AtomicU32 = AtomicU32::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);
/// The shared block, once the suite has created it.
pub(crate) static SHARED: AtomicUsize = AtomicUsize::new(0);

#[unsafe(no_mangle)]
pub extern "system" fn DllMain(module: HINSTANCE, reason: u32, _reserved: *mut core::ffi::c_void) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        unsafe { DisableThreadLibraryCalls(module) };
        if !STARTED.swap(true, Ordering::SeqCst) {
            // Real work happens on our own thread, outside the loader lock.
            let _ = std::thread::Builder::new().name("sir-framecap".into()).spawn(worker);
        }
    }
    TRUE
}

pub(crate) fn exe_name() -> [u16; framecap::NAME_LEN] {
    let mut buffer = [0u16; 1024];
    let len = unsafe { GetModuleFileNameW(std::ptr::null_mut(), buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    let path = String::from_utf16_lossy(&buffer[..len.min(buffer.len())]);
    let name = path.rsplit(['\\', '/']).next().unwrap_or_default();
    framecap::encode_name(name)
}

/// Hooks each graphics API once its DLL shows up in the process, and keeps the
/// cap and the status slot up to date.
fn worker() {
    let exe = exe_name();
    let pid = unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessId() };
    let mut slot = None;
    let mut ticks = 0u32;
    loop {
        gfx::hook_available();
        gfx::dxgi_table_layer();
        if SHARED.load(Ordering::Acquire) == 0 {
            if let Some(shared) = framecap::open_shared() {
                SHARED.store(shared as usize, Ordering::Release);
            }
        }
        let shared = SHARED.load(Ordering::Acquire) as *mut framecap::Shared;
        if !shared.is_null() {
            if let Some(config) = unsafe { framecap::read_config(shared, &exe) } {
                limiter::set_config(config);
            }
            gfx::guard(limiter::active());
            let now = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount() };
            let mut apis = APIS.load(Ordering::Relaxed);
            if gfx::any_hooked() {
                apis |= framecap::API_HOOKED;
            }
            if gfx::rtss_loaded() {
                apis |= framecap::API_RTSS;
            }
            // Only processes with a graphics API hooked take a status slot.
            if apis & !framecap::API_RTSS != 0 {
                if slot.is_none() {
                    slot = unsafe { framecap::claim_slot(shared, pid, now) };
                }
                if let Some(index) = slot {
                    let (fps, cap) = limiter::status();
                    unsafe { framecap::write_status(shared, index, apis, fps, cap, now, &exe) };
                }
            }
        }
        ticks = ticks.wrapping_add(1);
        std::thread::sleep(std::time::Duration::from_millis(if ticks < 120 { 250 } else { 500 }));
    }
}
