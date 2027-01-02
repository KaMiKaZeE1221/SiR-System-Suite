//! Finding and hooking the present calls of each graphics API.
//!
//! The function addresses come from small throwaway devices created on a hidden
//! window (the usual way overlays find them); the functions themselves are then
//! detoured, so every swap chain and device in the process goes through us.

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use minhook::MinHook;
use framecap::{API_D3D9, API_DXGI, API_OPENGL, API_VULKAN, wide};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, WNDCLASSEXW, WS_OVERLAPPEDWINDOW};

use crate::limiter;

// Trampolines to the original functions.
static DXGI_PRESENT: AtomicUsize = AtomicUsize::new(0);
static DXGI_PRESENT1: AtomicUsize = AtomicUsize::new(0);
static D3D9_PRESENT: AtomicUsize = AtomicUsize::new(0);
static D3D9_PRESENT_B: AtomicUsize = AtomicUsize::new(0);
static D3D9_PRESENT_EX: AtomicUsize = AtomicUsize::new(0);
static D3D9_SC_PRESENT: AtomicUsize = AtomicUsize::new(0);
static D3D9_SC_PRESENT_B: AtomicUsize = AtomicUsize::new(0);
static WGL_SWAP: AtomicUsize = AtomicUsize::new(0);
static VK_PRESENT: AtomicUsize = AtomicUsize::new(0);
static VK_GET_DEVICE_PROC: AtomicUsize = AtomicUsize::new(0);
static VK_GET_INSTANCE_PROC: AtomicUsize = AtomicUsize::new(0);
/// The device-level vkQueuePresentKHR handed to the game by vkGet*ProcAddr.
static VK_DEVICE_PRESENT: AtomicUsize = AtomicUsize::new(0);
// Previous vtable entries, for the vtable layer (see ).
static DXGI_PRESENT_VT: AtomicUsize = AtomicUsize::new(0);
static DXGI_PRESENT1_VT: AtomicUsize = AtomicUsize::new(0);
static D3D9_PRESENT_VT: AtomicUsize = AtomicUsize::new(0);
static D3D9_PRESENT_EX_VT: AtomicUsize = AtomicUsize::new(0);

/// Attempts left per API (DXGI, D3D9, OpenGL, Vulkan); 0 = done or gave up.
static ATTEMPTS: [AtomicU32; 4] = [AtomicU32::new(5), AtomicU32::new(5), AtomicU32::new(3), AtomicU32::new(3)];
static HOOKED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// A code detour: the 5 bytes we wrote at the function start, and the bytes
/// another program wrote over them, if one did.
struct Patch {
    target: usize,
    ours: [u8; 5],
    theirs: Option<[u8; 5]>,
    /// Times we put our jump back over another program's; we do it once at most.
    reasserted: u8,
}

/// The DXGI swap chain vtables (they live in dxgi.dll), for `dxgi_table_layer`.
static DXGI_TABLE: AtomicUsize = AtomicUsize::new(0);
static DXGI_TABLE1: AtomicUsize = AtomicUsize::new(0);

/// Function starts never fought over. Overlays hook DXGI presents too (Steam,
/// Overwolf), and putting our jump back over theirs switches them off mid-frame.
static NO_GUARD: Mutex<Vec<usize>> = Mutex::new(Vec::new());

static PATCHES: Mutex<Vec<Patch>> = Mutex::new(Vec::new());

type HResult = i32;
type DxgiPresent = unsafe extern "system" fn(*mut c_void, u32, u32) -> HResult;
type DxgiPresent1 = unsafe extern "system" fn(*mut c_void, u32, u32, *const c_void) -> HResult;
type D3d9Present = unsafe extern "system" fn(*mut c_void, *const c_void, *const c_void, HWND, *const c_void) -> HResult;
type D3d9PresentEx = unsafe extern "system" fn(*mut c_void, *const c_void, *const c_void, HWND, *const c_void, u32) -> HResult;
type WglSwap = unsafe extern "system" fn(*mut c_void) -> i32;
type VkPresent = unsafe extern "system" fn(*mut c_void, *const c_void) -> i32;
type VkGetProc = unsafe extern "system" fn(*mut c_void, *const i8) -> usize;

const DXGI_PRESENT_TEST: u32 = 0x1;
const D3DPRESENT_DONOTWAIT: u32 = 0x1;

// ---- hooks -----------------------------------------------------------------

unsafe extern "system" fn dxgi_present(this: *mut c_void, sync: u32, flags: u32) -> HResult {
    let real: DxgiPresent = unsafe { std::mem::transmute(DXGI_PRESENT.load(Ordering::Acquire)) };
    if flags & DXGI_PRESENT_TEST != 0 {
        return unsafe { real(this, sync, flags) };
    }
    limiter::frame(API_DXGI, || unsafe { real(this, sync, flags) })
}

/// What a table hook calls next. Normally the function the table held. But if this
/// thread is already inside a present, another overlay has chained the function's
/// code back to this hook: going through the code again would loop for ever, so
/// continue below our own detour instead.
fn below_table(table: &AtomicUsize, code: &AtomicUsize) -> usize {
    let trampoline = code.load(Ordering::Acquire);
    if trampoline != 0 && limiter::presenting_here() { trampoline } else { table.load(Ordering::Acquire) }
}

unsafe extern "system" fn dxgi_present_vt(this: *mut c_void, sync: u32, flags: u32) -> HResult {
    let real: DxgiPresent = unsafe { std::mem::transmute(below_table(&DXGI_PRESENT_VT, &DXGI_PRESENT)) };
    if flags & DXGI_PRESENT_TEST != 0 {
        return unsafe { real(this, sync, flags) };
    }
    limiter::frame(API_DXGI, || unsafe { real(this, sync, flags) })
}

unsafe extern "system" fn dxgi_present1_vt(this: *mut c_void, sync: u32, flags: u32, params: *const c_void) -> HResult {
    let real: DxgiPresent1 = unsafe { std::mem::transmute(below_table(&DXGI_PRESENT1_VT, &DXGI_PRESENT1)) };
    if flags & DXGI_PRESENT_TEST != 0 {
        return unsafe { real(this, sync, flags, params) };
    }
    limiter::frame(API_DXGI, || unsafe { real(this, sync, flags, params) })
}

unsafe extern "system" fn dxgi_present1(this: *mut c_void, sync: u32, flags: u32, params: *const c_void) -> HResult {
    let real: DxgiPresent1 = unsafe { std::mem::transmute(DXGI_PRESENT1.load(Ordering::Acquire)) };
    if flags & DXGI_PRESENT_TEST != 0 {
        return unsafe { real(this, sync, flags, params) };
    }
    limiter::frame(API_DXGI, || unsafe { real(this, sync, flags, params) })
}

macro_rules! d3d9_present_hook {
    ($name:ident, $slot:ident) => {
        unsafe extern "system" fn $name(this: *mut c_void, src: *const c_void, dst: *const c_void, window: HWND, dirty: *const c_void) -> HResult {
            let real: D3d9Present = unsafe { std::mem::transmute($slot.load(Ordering::Acquire)) };
            limiter::frame(API_D3D9, || unsafe { real(this, src, dst, window, dirty) })
        }
    };
}
d3d9_present_hook!(d3d9_present, D3D9_PRESENT);
d3d9_present_hook!(d3d9_present_b, D3D9_PRESENT_B);
d3d9_present_hook!(d3d9_present_vt, D3D9_PRESENT_VT);

macro_rules! d3d9_present_ex_hook {
    ($name:ident, $slot:ident) => {
        unsafe extern "system" fn $name(this: *mut c_void, src: *const c_void, dst: *const c_void, window: HWND, dirty: *const c_void, flags: u32) -> HResult {
            let real: D3d9PresentEx = unsafe { std::mem::transmute($slot.load(Ordering::Acquire)) };
            // A "don't wait" present that may be refused is a poll, not a frame.
            if flags & D3DPRESENT_DONOTWAIT != 0 {
                return unsafe { real(this, src, dst, window, dirty, flags) };
            }
            limiter::frame(API_D3D9, || unsafe { real(this, src, dst, window, dirty, flags) })
        }
    };
}
d3d9_present_ex_hook!(d3d9_present_ex, D3D9_PRESENT_EX);
d3d9_present_ex_hook!(d3d9_sc_present, D3D9_SC_PRESENT);
d3d9_present_ex_hook!(d3d9_sc_present_b, D3D9_SC_PRESENT_B);
d3d9_present_ex_hook!(d3d9_present_ex_vt, D3D9_PRESENT_EX_VT);

unsafe extern "system" fn wgl_swap_buffers(dc: *mut c_void) -> i32 {
    let real: WglSwap = unsafe { std::mem::transmute(WGL_SWAP.load(Ordering::Acquire)) };
    limiter::frame(API_OPENGL, || unsafe { real(dc) })
}

unsafe extern "system" fn vk_queue_present(queue: *mut c_void, info: *const c_void) -> i32 {
    let real: VkPresent = unsafe { std::mem::transmute(VK_PRESENT.load(Ordering::Acquire)) };
    limiter::frame(API_VULKAN, || unsafe { real(queue, info) })
}

/// What the game calls when it asked vkGet*ProcAddr for vkQueuePresentKHR.
unsafe extern "system" fn vk_device_present(queue: *mut c_void, info: *const c_void) -> i32 {
    let real = VK_DEVICE_PRESENT.load(Ordering::Acquire);
    if real == 0 {
        return -3; // VK_ERROR_INITIALIZATION_FAILED; cannot happen in practice
    }
    let real: VkPresent = unsafe { std::mem::transmute(real) };
    limiter::frame(API_VULKAN, || unsafe { real(queue, info) })
}

fn wrap_vk_proc(name: *const i8, real: usize) -> usize {
    if real == 0 || name.is_null() {
        return real;
    }
    let name = unsafe { std::ffi::CStr::from_ptr(name) };
    if name.to_bytes() == b"vkQueuePresentKHR" && real != vk_device_present as *const () as usize {
        VK_DEVICE_PRESENT.store(real, Ordering::Release);
        return vk_device_present as *const () as usize;
    }
    real
}

unsafe extern "system" fn vk_get_device_proc(device: *mut c_void, name: *const i8) -> usize {
    let real: VkGetProc = unsafe { std::mem::transmute(VK_GET_DEVICE_PROC.load(Ordering::Acquire)) };
    wrap_vk_proc(name, unsafe { real(device, name) })
}

unsafe extern "system" fn vk_get_instance_proc(instance: *mut c_void, name: *const i8) -> usize {
    let real: VkGetProc = unsafe { std::mem::transmute(VK_GET_INSTANCE_PROC.load(Ordering::Acquire)) };
    wrap_vk_proc(name, unsafe { real(instance, name) })
}

// ---- installing ------------------------------------------------------------

/// Detours `target` to `hook` and stores the trampoline in `slot`.
fn detour(target: usize, hook: usize, slot: &AtomicUsize) -> bool {
    if target == 0 || slot.load(Ordering::Acquire) != 0 {
        return false;
    }
    let Ok(mut hooked) = HOOKED.lock() else { return false };
    if hooked.contains(&target) {
        return false;
    }
    unsafe {
        // Hooks stay for the life of the process.
        let Ok(trampoline) = MinHook::create_hook(target as *mut c_void, hook as *mut c_void) else { return false };
        // The trampoline must be known before the first call reaches the hook.
        slot.store(trampoline as usize, Ordering::Release);
        if MinHook::enable_hook(target as *mut c_void).is_err() {
            slot.store(0, Ordering::Release);
            let _ = MinHook::remove_hook(target as *mut c_void);
            return false;
        }
        if let Ok(mut patches) = PATCHES.lock() {
            patches.push(Patch { target, ours: std::ptr::read_volatile(target as *const [u8; 5]), theirs: None, reasserted: 0 });
        }
    }
    hooked.push(target);
    true
}

/// Points the vtable entry `index` of `object`'s class at `hook`, keeping the old
/// entry in `slot`. This is a second layer on top of the code detours: another
/// overlay (RivaTuner's hooks, for one) can rewrite a function's first bytes
/// after us and so skip our detour, but a call through the vtable still reaches
/// us first, and our hook then calls whatever the function start leads to.
unsafe fn patch_vtable(object: *mut c_void, index: usize, hook: usize, slot: &AtomicUsize) -> bool {
    use windows_sys::Win32::System::Memory::{PAGE_PROTECTION_FLAGS, PAGE_READWRITE, VirtualProtect};
    if object.is_null() || slot.load(Ordering::Acquire) != 0 {
        return false;
    }
    unsafe {
        let entry = (*(object as *const *mut usize)).add(index);
        let Ok(mut hooked) = HOOKED.lock() else { return false };
        if hooked.contains(&(entry as usize)) {
            return false;
        }
        let old = *entry;
        if old == 0 || old == hook {
            return false;
        }
        let mut protection: PAGE_PROTECTION_FLAGS = 0;
        if VirtualProtect(entry as *const c_void, std::mem::size_of::<usize>(), PAGE_READWRITE, &mut protection) == 0 {
            return false;
        }
        slot.store(old, Ordering::Release);
        std::ptr::write_volatile(entry, hook);
        VirtualProtect(entry as *const c_void, std::mem::size_of::<usize>(), protection, &mut protection);
        hooked.push(entry as usize);
    }
    true
}

fn module(name: &str) -> *mut c_void {
    unsafe { GetModuleHandleW(wide(name).as_ptr()) }
}

fn proc(module: *mut c_void, name: &std::ffi::CStr) -> usize {
    if module.is_null() {
        return 0;
    }
    unsafe { GetProcAddress(module, name.as_ptr() as *const u8) }.map_or(0, |function| function as usize)
}

unsafe fn write_code(target: usize, bytes: [u8; 5]) {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, PAGE_PROTECTION_FLAGS, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let mut protection: PAGE_PROTECTION_FLAGS = 0;
        if VirtualProtect(target as *const c_void, 5, PAGE_EXECUTE_READWRITE, &mut protection) == 0 {
            return;
        }
        std::ptr::write_volatile(target as *mut [u8; 5], bytes);
        VirtualProtect(target as *const c_void, 5, protection, &mut protection);
        FlushInstructionCache(GetCurrentProcess(), target as *const c_void, 5);
    }
}

/// Keeps our detours in front while a cap is active. Overlays such as
/// RivaTuner hook the same functions some seconds after a game starts and can
/// overwrite our jump, which would silently switch the cap off. While capping,
/// we put our jump back (keeping theirs aside); when the cap is turned off, we
/// hand the function back to them exactly as they left it.
pub fn guard(active: bool) {
    let Ok(mut patches) = PATCHES.lock() else { return };
    let no_guard = NO_GUARD.lock().map(|list| list.clone()).unwrap_or_default();
    for patch in patches.iter_mut() {
        if no_guard.contains(&patch.target) {
            continue;
        }
        let current = unsafe { std::ptr::read_volatile(patch.target as *const [u8; 5]) };
        // Only a plain 5-byte relative jump (E9) is safe to swap: a longer patch
        // would leave its tail in the bytes our trampoline returns to. And only
        // once, so we never trade writes with a program that keeps re-hooking.
        if active && current != patch.ours && current[0] == 0xE9 && patch.reasserted == 0 {
            patch.theirs = Some(current);
            patch.reasserted = 1;
            unsafe { write_code(patch.target, patch.ours) };
        } else if !active && current == patch.ours {
            if let Some(theirs) = patch.theirs.take() {
                unsafe { write_code(patch.target, theirs) };
            }
        }
    }
}

/// Whether any present call is hooked yet.
pub fn any_hooked() -> bool {
    HOOKED.lock().map(|hooked| !hooked.is_empty()).unwrap_or(false)
}

/// Adds the vtable layer to DXGI, only when RivaTuner is in the game: it rewrites
/// the function start in a way that skips us. Everywhere else one hook is enough,
/// and a second one is harmful: an overlay that looks up Present in the table
/// would find our function there, hook both, and run twice or loop.
pub fn dxgi_table_layer() {
    if !rtss_loaded() {
        return;
    }
    let (table, table1) = (DXGI_TABLE.load(Ordering::Acquire), DXGI_TABLE1.load(Ordering::Acquire));
    unsafe {
        if table != 0 {
            patch_vtable(&table as *const usize as *mut c_void, 8, dxgi_present_vt as *const () as usize, &DXGI_PRESENT_VT);
        }
        if table1 != 0 {
            patch_vtable(&table1 as *const usize as *mut c_void, 22, dxgi_present1_vt as *const () as usize, &DXGI_PRESENT1_VT);
        }
    }
}

pub fn rtss_loaded() -> bool {
    !module("RTSSHooks64.dll").is_null() || !module("RTSSHooks.dll").is_null()
}

/// Hooks every API whose DLL is now loaded. Called every few hundred ms.
pub fn hook_available() {
    try_api(0, "dxgi.dll", hook_dxgi);
    try_api(1, "d3d9.dll", hook_d3d9);
    try_api(2, "opengl32.dll", hook_opengl);
    try_api(3, "vulkan-1.dll", hook_vulkan);
}

fn try_api(index: usize, dll: &str, hook: fn() -> bool) {
    if ATTEMPTS[index].load(Ordering::Relaxed) == 0 || module(dll).is_null() {
        return;
    }
    if hook() {
        ATTEMPTS[index].store(0, Ordering::Relaxed);
    } else {
        ATTEMPTS[index].fetch_sub(1, Ordering::Relaxed);
    }
}

unsafe extern "system" fn dummy_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

struct DummyWindow(HWND);

impl DummyWindow {
    fn new() -> Option<Self> {
        let class = wide("SiRFrameCapDummy");
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(dummy_proc),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassExW(&wc); // fails harmlessly when already registered
            let window = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), WS_OVERLAPPEDWINDOW, 0, 0, 64, 64, std::ptr::null_mut(), std::ptr::null_mut(), instance, std::ptr::null());
            if window.is_null() { None } else { Some(Self(window)) }
        }
    }
}

impl Drop for DummyWindow {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

unsafe fn vtable(object: *mut c_void, index: usize) -> usize {
    unsafe { *(*(object as *const *const usize)).add(index) }
}

unsafe fn release(object: *mut c_void) {
    if !object.is_null() {
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(vtable(object, 2));
            release(object);
        }
    }
}

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

#[repr(C)]
struct DxgiSwapChainDesc {
    width: u32,
    height: u32,
    refresh_num: u32,
    refresh_den: u32,
    format: u32,
    scanline_ordering: u32,
    scaling: u32,
    sample_count: u32,
    sample_quality: u32,
    buffer_usage: u32,
    buffer_count: u32,
    output_window: HWND,
    windowed: i32,
    swap_effect: u32,
    flags: u32,
}

type D3D11CreateDeviceAndSwapChain = unsafe extern "system" fn(
    *mut c_void,
    u32,
    *mut c_void,
    u32,
    *const u32,
    u32,
    u32,
    *const DxgiSwapChainDesc,
    *mut *mut c_void,
    *mut *mut c_void,
    *mut u32,
    *mut *mut c_void,
) -> HResult;

fn hook_dxgi() -> bool {
    let d3d11 = unsafe { LoadLibraryW(wide("d3d11.dll").as_ptr()) };
    let create = proc(d3d11, c"D3D11CreateDeviceAndSwapChain");
    if create == 0 {
        return false;
    }
    let create: D3D11CreateDeviceAndSwapChain = unsafe { std::mem::transmute(create) };
    let Some(window) = DummyWindow::new() else { return false };
    let desc = DxgiSwapChainDesc {
        width: 64,
        height: 64,
        refresh_num: 60,
        refresh_den: 1,
        format: 28, // R8G8B8A8_UNORM
        scanline_ordering: 0,
        scaling: 0,
        sample_count: 1,
        sample_quality: 0,
        buffer_usage: 0x20, // RENDER_TARGET_OUTPUT
        buffer_count: 1,
        output_window: window.0,
        windowed: 1,
        swap_effect: 0, // DISCARD
        flags: 0,
    };
    let mut hooked = false;
    for driver in [1u32 /* hardware */, 5 /* WARP */] {
        let (mut swap, mut device, mut context) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
        let mut level = 0u32;
        let result = unsafe {
            create(std::ptr::null_mut(), driver, std::ptr::null_mut(), 0, std::ptr::null(), 0, 7, &desc, &mut swap, &mut device, &mut level, &mut context)
        };
        if result < 0 || swap.is_null() {
            unsafe {
                release(context);
                release(device);
                release(swap);
            }
            continue;
        }
        unsafe {
            if let Ok(mut list) = NO_GUARD.lock() {
                list.push(vtable(swap, 8));
            }
            hooked |= detour(vtable(swap, 8), dxgi_present as *const () as usize, &DXGI_PRESENT);
            DXGI_TABLE.store(*(swap as *const usize), Ordering::Release);
            let iid = Guid(0x790a_45f7, 0x0d42, 0x4876, [0x98, 0x3a, 0x0a, 0x55, 0xcf, 0xe6, 0xf4, 0xaa]);
            let query: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> HResult = std::mem::transmute(vtable(swap, 0));
            let mut swap1 = std::ptr::null_mut();
            if query(swap, &iid, &mut swap1) >= 0 && !swap1.is_null() {
                if let Ok(mut list) = NO_GUARD.lock() {
                    list.push(vtable(swap1, 22));
                }
                hooked |= detour(vtable(swap1, 22), dxgi_present1 as *const () as usize, &DXGI_PRESENT1);
                DXGI_TABLE1.store(*(swap1 as *const usize), Ordering::Release);
                release(swap1);
            }
            release(context);
            release(device);
            release(swap);
        }
        break;
    }
    hooked || DXGI_PRESENT.load(Ordering::Acquire) != 0
}

#[repr(C)]
struct D3dPresentParameters {
    width: u32,
    height: u32,
    format: u32,
    count: u32,
    multisample: u32,
    multisample_quality: u32,
    swap_effect: u32,
    window: HWND,
    windowed: i32,
    auto_depth: i32,
    depth_format: u32,
    flags: u32,
    refresh: u32,
    interval: u32,
}

fn hook_d3d9() -> bool {
    let d3d9 = module("d3d9.dll");
    let Some(window) = DummyWindow::new() else { return false };
    let mut params = D3dPresentParameters {
        width: 64,
        height: 64,
        format: 0,
        count: 1,
        multisample: 0,
        multisample_quality: 0,
        swap_effect: 1, // DISCARD
        window: window.0,
        windowed: 1,
        auto_depth: 0,
        depth_format: 0,
        flags: 0,
        refresh: 0,
        interval: 0x8000_0000, // IMMEDIATE
    };
    const BEHAVIOR: u32 = 0x20 | 0x800; // SOFTWARE_VERTEXPROCESSING | NOWINDOWCHANGES
    let mut any = false;
    unsafe {
        // Plain Direct3D 9 device.
        let create9 = proc(d3d9, c"Direct3DCreate9");
        if create9 != 0 {
            let create9: unsafe extern "system" fn(u32) -> *mut c_void = std::mem::transmute(create9);
            let d3d = create9(32);
            if !d3d.is_null() {
                let create_device: unsafe extern "system" fn(*mut c_void, u32, u32, HWND, u32, *mut D3dPresentParameters, *mut *mut c_void) -> HResult =
                    std::mem::transmute(vtable(d3d, 16));
                let mut device = std::ptr::null_mut();
                if create_device(d3d, 0, 1, window.0, BEHAVIOR, &mut params, &mut device) >= 0 && !device.is_null() {
                    any |= detour(vtable(device, 17), d3d9_present as *const () as usize, &D3D9_PRESENT);
                    patch_vtable(device, 17, d3d9_present_vt as *const () as usize, &D3D9_PRESENT_VT);
                    any |= hook_d3d9_swapchain(device, &D3D9_SC_PRESENT, d3d9_sc_present as *const () as usize);
                    release(device);
                }
                release(d3d);
            }
        }
        // Direct3D 9Ex device: PresentEx, and its Present if it differs.
        let create9ex = proc(d3d9, c"Direct3DCreate9Ex");
        if create9ex != 0 {
            let create9ex: unsafe extern "system" fn(u32, *mut *mut c_void) -> HResult = std::mem::transmute(create9ex);
            let mut d3d = std::ptr::null_mut();
            if create9ex(32, &mut d3d) >= 0 && !d3d.is_null() {
                let create_device_ex: unsafe extern "system" fn(*mut c_void, u32, u32, HWND, u32, *mut D3dPresentParameters, *mut c_void, *mut *mut c_void) -> HResult =
                    std::mem::transmute(vtable(d3d, 20));
                let mut device = std::ptr::null_mut();
                if create_device_ex(d3d, 0, 1, window.0, BEHAVIOR, &mut params, std::ptr::null_mut(), &mut device) >= 0 && !device.is_null() {
                    any |= detour(vtable(device, 17), d3d9_present_b as *const () as usize, &D3D9_PRESENT_B);
                    any |= detour(vtable(device, 121), d3d9_present_ex as *const () as usize, &D3D9_PRESENT_EX);
                    patch_vtable(device, 121, d3d9_present_ex_vt as *const () as usize, &D3D9_PRESENT_EX_VT);
                    any |= hook_d3d9_swapchain(device, &D3D9_SC_PRESENT_B, d3d9_sc_present_b as *const () as usize);
                    release(device);
                }
                release(d3d);
            }
        }
    }
    any || D3D9_PRESENT.load(Ordering::Acquire) != 0 || D3D9_PRESENT_EX.load(Ordering::Acquire) != 0
}

unsafe fn hook_d3d9_swapchain(device: *mut c_void, slot: &AtomicUsize, hook: usize) -> bool {
    unsafe {
        let get_swap_chain: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HResult = std::mem::transmute(vtable(device, 14));
        let mut swap = std::ptr::null_mut();
        if get_swap_chain(device, 0, &mut swap) < 0 || swap.is_null() {
            return false;
        }
        let done = detour(vtable(swap, 3), hook, slot);
        release(swap);
        done
    }
}

fn hook_opengl() -> bool {
    detour(proc(module("opengl32.dll"), c"wglSwapBuffers"), wgl_swap_buffers as *const () as usize, &WGL_SWAP) || WGL_SWAP.load(Ordering::Acquire) != 0
}

fn hook_vulkan() -> bool {
    let vulkan = module("vulkan-1.dll");
    let present = detour(proc(vulkan, c"vkQueuePresentKHR"), vk_queue_present as *const () as usize, &VK_PRESENT);
    detour(proc(vulkan, c"vkGetDeviceProcAddr"), vk_get_device_proc as *const () as usize, &VK_GET_DEVICE_PROC);
    detour(proc(vulkan, c"vkGetInstanceProcAddr"), vk_get_instance_proc as *const () as usize, &VK_GET_INSTANCE_PROC);
    present || VK_PRESENT.load(Ordering::Acquire) != 0
}

// ---- scanline sync ---------------------------------------------------------

#[repr(C)]
struct OpenAdapterFromHdc {
    dc: *mut c_void,
    adapter: u32,
    luid_low: u32,
    luid_high: i32,
    source: u32,
}

#[repr(C)]
struct GetScanLine {
    adapter: u32,
    source: u32,
    in_vblank: u8,
    line: u32,
}

struct ScanSource {
    adapter: u32,
    source: u32,
    height: i32,
    device: [u16; 32],
    checked_ms: u32,
}

static SCAN: Mutex<Option<ScanSource>> = Mutex::new(None);

type D3dkmtGetScanLine = unsafe extern "system" fn(*mut GetScanLine) -> i32;

fn gdi(name: &std::ffi::CStr) -> usize {
    let gdi32 = unsafe { LoadLibraryW(wide("gdi32.dll").as_ptr()) };
    proc(gdi32, name)
}

/// The display the game is on (its foreground window's, else the primary one).
fn refresh_scan_source(slot: &mut Option<ScanSource>) {
    use windows_sys::Win32::Graphics::Gdi::{
        CreateDCW, DeleteDC, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MONITORINFOEXW, MonitorFromPoint, MonitorFromWindow,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let now = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount() };
    if slot.as_ref().is_some_and(|source| now.wrapping_sub(source.checked_ms) < 2_000) {
        return;
    }
    unsafe {
        let foreground = GetForegroundWindow();
        let mut owner = 0u32;
        GetWindowThreadProcessId(foreground, &mut owner);
        let monitor = if !foreground.is_null() && owner == windows_sys::Win32::System::Threading::GetCurrentProcessId() {
            MonitorFromWindow(foreground, MONITOR_DEFAULTTONEAREST)
        } else {
            MonitorFromPoint(windows_sys::Win32::Foundation::POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
        };
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO) == 0 {
            return;
        }
        if let Some(source) = slot.as_mut() {
            if source.device == info.szDevice {
                source.checked_ms = now;
                return;
            }
        }
        let open = gdi(c"D3DKMTOpenAdapterFromHdc");
        if open == 0 {
            return;
        }
        let open: unsafe extern "system" fn(*mut OpenAdapterFromHdc) -> i32 = std::mem::transmute(open);
        let dc = CreateDCW(std::ptr::null(), info.szDevice.as_ptr(), std::ptr::null(), std::ptr::null());
        if dc.is_null() {
            return;
        }
        let mut request = OpenAdapterFromHdc { dc: dc as *mut c_void, adapter: 0, luid_low: 0, luid_high: 0, source: 0 };
        let ok = open(&mut request) == 0;
        DeleteDC(dc);
        if !ok {
            return;
        }
        if let Some(old) = slot.take() {
            close_adapter(old.adapter);
        }
        let rect = info.monitorInfo.rcMonitor;
        *slot = Some(ScanSource { adapter: request.adapter, source: request.source, height: rect.bottom - rect.top, device: info.szDevice, checked_ms: now });
    }
}

fn close_adapter(adapter: u32) {
    let close = gdi(c"D3DKMTCloseAdapter");
    if close != 0 {
        let close: unsafe extern "system" fn(*mut u32) -> i32 = unsafe { std::mem::transmute(close) };
        let mut handle = adapter;
        unsafe { close(&mut handle) };
    }
}

/// Waits until the display reaches `line` (negative: counted up from the
/// bottom), at most about one refresh.
pub fn scanline_wait(line: i32) {
    static GET: AtomicUsize = AtomicUsize::new(0);
    if GET.load(Ordering::Relaxed) == 0 {
        GET.store(gdi(c"D3DKMTGetScanLine"), Ordering::Relaxed);
    }
    let get = GET.load(Ordering::Relaxed);
    if get == 0 {
        return;
    }
    let get: D3dkmtGetScanLine = unsafe { std::mem::transmute(get) };
    let (adapter, source, height) = {
        let Ok(mut slot) = SCAN.lock() else { return };
        refresh_scan_source(&mut slot);
        let Some(scan) = slot.as_ref() else { return };
        (scan.adapter, scan.source, scan.height)
    };
    let target = if line < 0 { (height + line).max(0) } else { line.min(height.max(1) - 1) } as u32;
    let read = || {
        let mut request = GetScanLine { adapter, source, in_vblank: 0, line: 0 };
        let ok = unsafe { get(&mut request) } == 0;
        ok.then_some(if request.in_vblank != 0 { u32::MAX } else { request.line })
    };
    let Some(mut previous) = read() else { return };
    let freq = limiter::frequency();
    let deadline = limiter::qpc() + freq / 20; // 50 ms: one refresh at 20 Hz or faster
    let mut spins = 0u32;
    while limiter::qpc() < deadline {
        let Some(current) = read() else { return };
        // Crossed the target line: moving down past it, or wrapping past it via
        // the blanking interval (reported as u32::MAX).
        let crossed = (previous < target && current >= target && current != u32::MAX) || (previous == u32::MAX && current != u32::MAX && current >= target && target < 8);
        if crossed {
            return;
        }
        previous = current;
        spins = spins.wrapping_add(1);
        if spins % 16 == 0 {
            unsafe { windows_sys::Win32::System::Threading::SwitchToThread() };
        } else {
            std::hint::spin_loop();
        }
    }
}
