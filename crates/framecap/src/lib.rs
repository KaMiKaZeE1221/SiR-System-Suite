//! SiR frame limiter, shared parts.
//!
//! The suite writes the caps into a named shared-memory block; the limiter DLL
//! (`framecap-hook`), loaded into each game, reads its cap from there every few
//! hundred milliseconds and reports back what it is doing in a status slot.
//! Every field is a fixed-size integer so the 32-bit and 64-bit DLLs see the
//! same layout.

pub mod driver;
pub mod service;

use std::sync::atomic::{AtomicU32, Ordering};

pub const MAP_NAME: &str = "Local\\SiR.FrameCap.v1";
pub const MAGIC: u32 = 0x5346_4331; // "SFC1"
pub const VERSION: u32 = 1;
pub const MAX_APPS: usize = 64;
pub const MAX_PROCS: usize = 64;
pub const NAME_LEN: usize = 64;
/// File name of the limiter DLL copies the suite injects.
pub const DLL64: &str = "sir_framecap64.dll";
pub const DLL32: &str = "sir_framecap32.dll";
pub const INJECT32: &str = "sir-framecap-inject32.exe";

/// Limiter modes.
pub const MODE_ASYNC: u32 = 0;
pub const MODE_FRONT: u32 = 1;
pub const MODE_BACK: u32 = 2;

/// Graphics APIs a process was seen presenting with (`ProcSlot::apis` bits).
pub const API_DXGI: u32 = 1;
pub const API_D3D9: u32 = 2;
pub const API_OPENGL: u32 = 4;
pub const API_VULKAN: u32 = 8;
/// RivaTuner Statistics Server is hooked into the same process (it can bypass us).
pub const API_RTSS: u32 = 0x100;
/// The limiter is loaded and hooked, but no frame has been presented yet.
pub const API_HOOKED: u32 = 0x200;

/// `AppEntry::fps_milli` of a program on the never-cap list that already has the
/// limiter loaded: no cap and no scanline sync. (Limiters from before this value
/// existed read it as a cap of millions of FPS, which is no cap either.)
pub const NEVER_CAP: u32 = u32::MAX;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AppEntry {
    /// Cap in thousandths of a frame per second; 0 = no cap for this game.
    pub fps_milli: u32,
    /// Lower-case executable file name, NUL padded.
    pub name: [u16; NAME_LEN],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ProcSlot {
    pub pid: u32,
    /// `API_*` bits seen presenting.
    pub apis: u32,
    /// Measured frame rate, thousandths.
    pub fps_milli: u32,
    /// The cap in force, thousandths (0 = none).
    pub cap_milli: u32,
    /// `GetTickCount()` of the last update; a slot older than a few seconds is free.
    pub heartbeat: u32,
    pub name: [u16; NAME_LEN],
}

#[repr(C)]
pub struct Shared {
    pub magic: u32,
    pub version: u32,
    /// Odd while the suite is writing the settings below.
    pub seq: u32,
    pub enabled: u32,
    pub mode: u32,
    pub global_milli: u32,
    /// Scanline sync target line; 0 = off, negative counts up from the bottom.
    pub scanline: i32,
    pub app_count: u32,
    pub apps: [AppEntry; MAX_APPS],
    pub procs: [ProcSlot; MAX_PROCS],
}

pub const SHARED_SIZE: usize = std::mem::size_of::<Shared>();

/// The settings one process needs, copied out of the block.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Config {
    pub fps_milli: u32,
    pub mode: u32,
    pub scanline: i32,
}

pub fn encode_name(name: &str) -> [u16; NAME_LEN] {
    let mut out = [0u16; NAME_LEN];
    for (slot, unit) in out.iter_mut().take(NAME_LEN - 1).zip(name.to_lowercase().encode_utf16()) {
        *slot = unit;
    }
    out
}

pub fn decode_name(name: &[u16; NAME_LEN]) -> String {
    let len = name.iter().position(|unit| *unit == 0).unwrap_or(NAME_LEN);
    String::from_utf16_lossy(&name[..len])
}

/// # Safety
/// `shared` must point to a mapped block of at least `SHARED_SIZE` bytes.
unsafe fn seq(shared: *mut Shared) -> &'static AtomicU32 {
    unsafe { AtomicU32::from_ptr(std::ptr::addr_of_mut!((*shared).seq)) }
}

/// Reads the cap for the executable `exe` (lower case). `None` while the
/// suite is in the middle of writing, or if the block is not ours.
///
/// # Safety
/// `shared` must point to a mapped block of at least `SHARED_SIZE` bytes.
pub unsafe fn read_config(shared: *mut Shared, exe: &[u16; NAME_LEN]) -> Option<Config> {
    unsafe {
        let seq = seq(shared);
        let before = seq.load(Ordering::Acquire);
        if before & 1 == 1 || std::ptr::read_volatile(std::ptr::addr_of!((*shared).magic)) != MAGIC {
            return None;
        }
        let enabled = std::ptr::read_volatile(std::ptr::addr_of!((*shared).enabled));
        let mode = std::ptr::read_volatile(std::ptr::addr_of!((*shared).mode));
        let global = std::ptr::read_volatile(std::ptr::addr_of!((*shared).global_milli));
        let scanline = std::ptr::read_volatile(std::ptr::addr_of!((*shared).scanline));
        let count = (std::ptr::read_volatile(std::ptr::addr_of!((*shared).app_count)) as usize).min(MAX_APPS);
        let mut fps = global;
        for index in 0..count {
            let entry = std::ptr::read_volatile(std::ptr::addr_of!((*shared).apps[index]));
            if entry.name == *exe {
                fps = entry.fps_milli;
                break;
            }
        }
        if seq.load(Ordering::Acquire) != before {
            return None;
        }
        Some(if enabled == 0 || fps == NEVER_CAP { Config::default() } else { Config { fps_milli: fps, mode, scanline } })
    }
}

/// Writes the settings (suite side).
///
/// # Safety
/// `shared` must point to a mapped block of at least `SHARED_SIZE` bytes.
pub unsafe fn write_config(shared: *mut Shared, enabled: bool, mode: u32, global_milli: u32, scanline: i32, apps: &[(String, u32)]) {
    unsafe {
        let seq = seq(shared);
        let start = seq.load(Ordering::Relaxed) | 1;
        seq.store(start, Ordering::Release);
        std::sync::atomic::fence(Ordering::SeqCst);
        std::ptr::write_volatile(std::ptr::addr_of_mut!((*shared).magic), MAGIC);
        std::ptr::write_volatile(std::ptr::addr_of_mut!((*shared).version), VERSION);
        std::ptr::write_volatile(std::ptr::addr_of_mut!((*shared).enabled), enabled as u32);
        std::ptr::write_volatile(std::ptr::addr_of_mut!((*shared).mode), mode);
        std::ptr::write_volatile(std::ptr::addr_of_mut!((*shared).global_milli), global_milli);
        std::ptr::write_volatile(std::ptr::addr_of_mut!((*shared).scanline), scanline);
        let count = apps.len().min(MAX_APPS);
        for (index, (name, fps)) in apps.iter().take(count).enumerate() {
            std::ptr::write_volatile(std::ptr::addr_of_mut!((*shared).apps[index]), AppEntry { fps_milli: *fps, name: encode_name(name) });
        }
        std::ptr::write_volatile(std::ptr::addr_of_mut!((*shared).app_count), count as u32);
        std::sync::atomic::fence(Ordering::SeqCst);
        seq.store(start.wrapping_add(1), Ordering::Release);
    }
}

/// Claims (or finds) this process's status slot. Returns its index.
///
/// # Safety
/// `shared` must point to a mapped block of at least `SHARED_SIZE` bytes.
pub unsafe fn claim_slot(shared: *mut Shared, pid: u32, now_ms: u32) -> Option<usize> {
    unsafe {
        let pid_of = |index: usize| AtomicU32::from_ptr(std::ptr::addr_of_mut!((*shared).procs[index].pid));
        for index in 0..MAX_PROCS {
            if pid_of(index).load(Ordering::Acquire) == pid {
                return Some(index);
            }
        }
        for index in 0..MAX_PROCS {
            let current = pid_of(index).load(Ordering::Acquire);
            let beat = std::ptr::read_volatile(std::ptr::addr_of!((*shared).procs[index].heartbeat));
            let stale = current == 0 || now_ms.wrapping_sub(beat) > 15_000;
            if stale && pid_of(index).compare_exchange(current, pid, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                std::ptr::write_volatile(std::ptr::addr_of_mut!((*shared).procs[index].heartbeat), now_ms);
                return Some(index);
            }
        }
        None
    }
}

/// Updates a claimed status slot (DLL side).
///
/// # Safety
/// `shared` must point to a mapped block; `index` must come from `claim_slot`.
pub unsafe fn write_status(shared: *mut Shared, index: usize, apis: u32, fps_milli: u32, cap_milli: u32, now_ms: u32, name: &[u16; NAME_LEN]) {
    unsafe {
        let slot = std::ptr::addr_of_mut!((*shared).procs[index]);
        std::ptr::write_volatile(std::ptr::addr_of_mut!((*slot).apis), apis);
        std::ptr::write_volatile(std::ptr::addr_of_mut!((*slot).fps_milli), fps_milli);
        std::ptr::write_volatile(std::ptr::addr_of_mut!((*slot).cap_milli), cap_milli);
        std::ptr::write_volatile(std::ptr::addr_of_mut!((*slot).name), *name);
        std::ptr::write_volatile(std::ptr::addr_of_mut!((*slot).heartbeat), now_ms);
    }
}

/// One process the limiter is running in, as the suite shows it.
#[derive(Clone, Debug)]
pub struct ProcStatus {
    pub pid: u32,
    pub name: String,
    pub apis: u32,
    pub fps: f64,
    pub cap: f64,
}

/// Lists the processes that updated their status in the last few seconds.
///
/// # Safety
/// `shared` must point to a mapped block of at least `SHARED_SIZE` bytes.
pub unsafe fn read_status(shared: *mut Shared, now_ms: u32) -> Vec<ProcStatus> {
    let mut out = Vec::new();
    for index in 0..MAX_PROCS {
        let slot = unsafe { std::ptr::read_volatile(std::ptr::addr_of!((*shared).procs[index])) };
        if slot.pid != 0 && now_ms.wrapping_sub(slot.heartbeat) < 3_000 {
            out.push(ProcStatus {
                pid: slot.pid,
                name: decode_name(&slot.name),
                apis: slot.apis,
                fps: slot.fps_milli as f64 / 1000.0,
                cap: slot.cap_milli as f64 / 1000.0,
            });
        }
    }
    out
}

pub fn api_names(apis: u32) -> String {
    let mut names = Vec::new();
    if apis & API_DXGI != 0 {
        names.push("DirectX 10-12");
    }
    if apis & API_D3D9 != 0 {
        names.push("DirectX 9");
    }
    if apis & API_OPENGL != 0 {
        names.push("OpenGL");
    }
    if apis & API_VULKAN != 0 {
        names.push("Vulkan");
    }
    if names.is_empty() { "waiting for the first frame".into() } else { names.join(", ") }
}

/// Opens or creates the shared block (suite side: creates it readable and
/// writable by every program in the session, including sandboxed ones).
pub fn create_shared() -> Option<*mut Shared> {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::System::Memory::{CreateFileMappingW, FILE_MAP_ALL_ACCESS, MapViewOfFile, PAGE_READWRITE};
    let name = wide(MAP_NAME);
    // Everyone and app containers get full access; the low mandatory label lets
    // low-integrity (sandboxed) games write their status too.
    let sddl = wide("D:(A;;GA;;;WD)(A;;GA;;;AC)S:(ML;;NW;;;LW)");
    unsafe {
        let mut descriptor = std::ptr::null_mut();
        let have_sd = ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut descriptor, std::ptr::null_mut()) != 0;
        let attributes = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: descriptor, bInheritHandle: 0 };
        let mapping = CreateFileMappingW(
            INVALID_HANDLE_VALUE,
            if have_sd { &attributes } else { std::ptr::null() },
            PAGE_READWRITE,
            0,
            SHARED_SIZE as u32,
            name.as_ptr(),
        );
        if mapping.is_null() {
            return None;
        }
        // The handle stays open for the life of the suite on purpose.
        let view = MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, SHARED_SIZE);
        if view.Value.is_null() { None } else { Some(view.Value as *mut Shared) }
    }
}

/// Opens the block if the suite created it (DLL side).
pub fn open_shared() -> Option<*mut Shared> {
    use windows_sys::Win32::System::Memory::{FILE_MAP_READ, FILE_MAP_WRITE, MapViewOfFile, OpenFileMappingW};
    let name = wide(MAP_NAME);
    unsafe {
        let mapping = OpenFileMappingW(FILE_MAP_READ | FILE_MAP_WRITE, 0, name.as_ptr());
        if mapping.is_null() {
            return None;
        }
        let view = MapViewOfFile(mapping, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, SHARED_SIZE);
        if view.Value.is_null() { None } else { Some(view.Value as *mut Shared) }
    }
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// Loads `dll` into process `pid` with `LoadLibraryW` on a remote thread.
/// The injector and the target must have the same bitness.
pub fn inject(pid: u32, dll: &str) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAllocEx, VirtualFreeEx};
    use windows_sys::Win32::System::Threading::{
        CreateRemoteThread, OpenProcess, PROCESS_CREATE_THREAD, PROCESS_QUERY_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ,
        PROCESS_VM_WRITE, WaitForSingleObject,
    };
    let path = wide(dll);
    let bytes = path.len() * 2;
    unsafe {
        let process = OpenProcess(PROCESS_CREATE_THREAD | PROCESS_QUERY_INFORMATION | PROCESS_VM_OPERATION | PROCESS_VM_WRITE | PROCESS_VM_READ, 0, pid);
        if process.is_null() {
            return Err("cannot open the process".into());
        }
        let result = (|| {
            let remote = VirtualAllocEx(process, std::ptr::null(), bytes, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
            if remote.is_null() {
                return Err("cannot allocate memory in the process".to_owned());
            }
            let done = (|| {
                if WriteProcessMemory(process, remote, path.as_ptr() as *const _, bytes, std::ptr::null_mut()) == 0 {
                    return Err("cannot write to the process".to_owned());
                }
                let kernel = GetModuleHandleW(wide("kernel32.dll").as_ptr());
                let load = GetProcAddress(kernel, c"LoadLibraryW".as_ptr() as *const u8).ok_or("LoadLibraryW not found")?;
                let thread = CreateRemoteThread(
                    process,
                    std::ptr::null(),
                    0,
                    Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(*mut core::ffi::c_void) -> u32>(load)),
                    remote,
                    0,
                    std::ptr::null_mut(),
                );
                if thread.is_null() {
                    return Err("cannot start a thread in the process".to_owned());
                }
                let waited = WaitForSingleObject(thread, 10_000);
                // The exit code is the low 32 bits of the module handle, which can be 0 for
                // a valid 64-bit handle, so the caller checks the module list instead.
                CloseHandle(thread);
                if waited != WAIT_OBJECT_0 {
                    return Err("the process did not load the limiter in time".to_owned());
                }
                Ok(())
            })();
            VirtualFreeEx(process, remote, 0, MEM_RELEASE);
            done
        })();
        CloseHandle(process);
        result
    }
}
