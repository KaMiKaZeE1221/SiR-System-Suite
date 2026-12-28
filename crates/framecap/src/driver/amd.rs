//! AMD: Frame Rate Target Control, through ADLX.
//!
//! The driver has one value per graphics card, not per game, so it is only
//! switched on while a game that needs it runs. ADLX is AMD's public API; its
//! DLL comes with the driver. Interfaces are C++ objects, called through their
//! tables by slot number (from the SDK's C headers).
//!
//! Tried on an RX 6800 XT: it holds DirectX 11 and 12 games exactly at the limit in
//! borderless and exclusive full screen, follows changes within about a second
//! if it was on when the game started, and does nothing in a smaller window. Radeon Chill with equal limits did not
//! hold the same test programs, so it is not used.

use std::ffi::{CStr, c_char, c_void};

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

use super::Frtc;

type Obj = *mut c_void;

/// Calls slot `$slot` of a C++ object: every argument after the object as given.
macro_rules! call {
    ($obj:expr, $slot:expr, ($($ty:ty),*) -> $ret:ty $(, $arg:expr)*) => {{
        let obj: Obj = $obj;
        let table = *(obj as *const *const *const c_void);
        let function: unsafe extern "system" fn(Obj $(, $ty)*) -> $ret = std::mem::transmute(*table.add($slot));
        function(obj $(, $arg)*)
    }};
}

const RELEASE: usize = 1;
/// The ADLX version these table layouts come from. Older drivers accept a lower
/// version, and the interfaces used here have been the same since 1.0.
const VERSIONS: [u64; 2] = [(1 << 48) | (4 << 32), 1 << 48];

struct Com(Obj);

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { call!(self.0, RELEASE, () -> i32) };
    }
}

fn check(result: i32, what: &str) -> Result<(), String> {
    // OK, already enabled, already initialised.
    if (0..=2).contains(&result) { Ok(()) } else { Err(format!("the AMD driver refused to {what} (code {result})")) }
}

pub struct Adlx {
    system: Obj,
    terminate: unsafe extern "C" fn() -> i32,
}

impl Drop for Adlx {
    fn drop(&mut self) {
        unsafe { (self.terminate)() };
    }
}

pub struct Card {
    pub name: String,
    pub id: i32,
    frtc: Option<Com>,
}

impl Adlx {
    /// None when there is no AMD driver.
    pub fn open() -> Option<Self> {
        unsafe {
            let name: Vec<u16> = if cfg!(target_pointer_width = "64") { "amdadlx64.dll" } else { "amdadlx32.dll" }.encode_utf16().chain([0]).collect();
            let module = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if module.is_null() {
                return None;
            }
            let init: unsafe extern "C" fn(u64, *mut Obj) -> i32 = std::mem::transmute(GetProcAddress(module, c"ADLXInitialize".as_ptr().cast())?);
            let terminate: unsafe extern "C" fn() -> i32 = std::mem::transmute(GetProcAddress(module, c"ADLXTerminate".as_ptr().cast())?);
            for version in VERSIONS {
                let mut system = std::ptr::null_mut();
                if check(init(version, &mut system), "start").is_ok() && !system.is_null() {
                    return Some(Self { system, terminate });
                }
            }
            None
        }
    }

    pub fn cards(&self) -> Vec<Card> {
        let mut out = Vec::new();
        unsafe {
            let get = |obj: Obj, slot: usize| {
                let mut item: Obj = std::ptr::null_mut();
                (call!(obj, slot, (*mut Obj) -> i32, &mut item) == 0 && !item.is_null()).then(|| Com(item))
            };
            let (Some(list), Some(services)) = (get(self.system, 1), get(self.system, 7)) else { return out };
            for index in 0..call!(list.0, 3, () -> u32) {
                let mut gpu: Obj = std::ptr::null_mut();
                if call!(list.0, 11, (u32, *mut Obj) -> i32, index, &mut gpu) != 0 || gpu.is_null() {
                    continue;
                }
                let gpu = Com(gpu);
                let mut name: *const c_char = std::ptr::null();
                call!(gpu.0, 7, (*mut *const c_char) -> i32, &mut name);
                let name = if name.is_null() { String::new() } else { CStr::from_ptr(name).to_string_lossy().into_owned() };
                let mut id = 0;
                call!(gpu.0, 18, (*mut i32) -> i32, &mut id);
                let frtc = {
                    let mut item: Obj = std::ptr::null_mut();
                    let found = call!(services.0, 9, (Obj, *mut Obj) -> i32, gpu.0, &mut item) == 0 && !item.is_null();
                    found.then(|| Com(item)).filter(|item| {
                        let mut supported = 0u8;
                        call!(item.0, 3, (*mut u8) -> i32, &mut supported) == 0 && supported != 0
                    })
                };
                out.push(Card { name, id, frtc });
            }
        }
        out
    }
}

impl Card {
    /// None when the card has no Frame Rate Target Control.
    pub fn read(&self) -> Option<Frtc> {
        let com = self.frtc.as_ref()?;
        let (mut on, mut fps) = (0u8, 0i32);
        let read = unsafe { call!(com.0, 4, (*mut u8) -> i32, &mut on) == 0 && call!(com.0, 6, (*mut i32) -> i32, &mut fps) == 0 };
        read.then_some(Frtc { on: on != 0, fps })
    }

    pub fn range(&self) -> Option<(i32, i32)> {
        let com = self.frtc.as_ref()?;
        let mut value = [0i32; 3];
        unsafe { (call!(com.0, 5, (*mut [i32; 3]) -> i32, &mut value) == 0).then_some((value[0], value[1])) }
    }

    pub fn set(&self, value: Frtc) -> Result<(), String> {
        let com = self.frtc.as_ref().ok_or("this card has no Frame Rate Target Control")?;
        unsafe {
            // The rate is only taken while the feature is on.
            check(call!(com.0, 7, (u8) -> i32, 1), "switch its frame limit on")?;
            check(call!(com.0, 8, (i32) -> i32, value.fps), "set its frame limit")?;
            if !value.on {
                check(call!(com.0, 7, (u8) -> i32, 0), "switch its frame limit off")?;
            }
        }
        Ok(())
    }
}
