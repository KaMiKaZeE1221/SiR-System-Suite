//! NVIDIA: the driver's own "Max Frame Rate" setting in a game's profile (NVAPI
//! driver settings). It is stored per game; the driver reads it when the game
//! starts, so a new value applies from the game's next start.
//!
//! Function ids, struct layouts and the setting id come from NVIDIA's public
//! NVAPI headers (nvapi.h, nvapi_interface.h, NvApiDriverSettings.h).

use std::ffi::c_void;

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

type Handle = *mut c_void;
type Text = [u16; 2048];

const FRL_FPS_ID: u32 = 0x1083_5002;
pub const MAX_FPS: u32 = 0x3ff;

const INITIALIZE: u32 = 0x0150_e828;
const UNLOAD: u32 = 0xd22b_dd7e;
const CREATE_SESSION: u32 = 0x0694_d52e;
const DESTROY_SESSION: u32 = 0xdad9_cff8;
const LOAD_SETTINGS: u32 = 0x375d_bd6b;
const SAVE_SETTINGS: u32 = 0xfcbc_7e14;
const CREATE_PROFILE: u32 = 0xcc17_6068;
const DELETE_PROFILE: u32 = 0x1709_3206;
const GET_PROFILE_INFO: u32 = 0x61cd_6fd6;
const FIND_PROFILE: u32 = 0x7e4a_9a0b;
const CREATE_APPLICATION: u32 = 0x4347_a9de;
const FIND_APPLICATION: u32 = 0xeee5_66b2;
const SET_SETTING: u32 = 0x577d_d202;
const GET_SETTING: u32 = 0x73bf_8338;
const DELETE_SETTING: u32 = 0xe4a2_6362;
const RESTORE_SETTING: u32 = 0x53f0_381e;

/// Profiles SiR creates for games NVIDIA has none for. Only these are ever deleted.
const OWN_PREFIX: &str = "SiR frame cap: ";

#[repr(C)]
struct Setting {
    version: u32,
    name: Text,
    id: u32,
    kind: u32,
    location: u32,
    is_current_predefined: u32,
    is_predefined_valid: u32,
    predefined: [u32; 1025],
    current: [u32; 1025],
}

#[repr(C)]
struct Profile {
    version: u32,
    name: Text,
    gpu_support: u32,
    is_predefined: u32,
    apps: u32,
    settings: u32,
}

#[repr(C)]
struct Application {
    version: u32,
    is_predefined: u32,
    name: Text,
    friendly_name: Text,
    launcher: Text,
    file_in_folder: Text,
    flags: u32,
}

const fn version<T>(number: u32) -> u32 {
    size_of::<T>() as u32 | (number << 16)
}

/// A zeroed struct on the heap (they are 4 to 16 KB of plain numbers).
fn zeroed<T>() -> Box<T> {
    unsafe { Box::new(std::mem::zeroed()) }
}

fn text(value: &str) -> Box<Text> {
    let mut out: Box<Text> = Box::new([0; 2048]);
    for (slot, unit) in out.iter_mut().take(2047).zip(value.encode_utf16()) {
        *slot = unit;
    }
    out
}

fn read_text(value: &Text) -> String {
    let len = value.iter().position(|unit| *unit == 0).unwrap_or(value.len());
    String::from_utf16_lossy(&value[..len])
}

/// What was there before SiR set a game's limit.
#[derive(Clone, Debug, PartialEq)]
pub struct Before {
    pub profile: String,
    /// The user's own limit in that profile, if any.
    pub fps: Option<u32>,
}

pub struct Session {
    query: unsafe extern "C" fn(u32) -> *const c_void,
    session: Handle,
}

macro_rules! nv {
    ($self:expr, $id:expr, ($($ty:ty),*) $(, $arg:expr)*) => {{
        let function = ($self.query)($id);
        if function.is_null() {
            -3 // NVAPI_NO_IMPLEMENTATION
        } else {
            let function: unsafe extern "C" fn($($ty),*) -> i32 = std::mem::transmute(function);
            function($($arg),*)
        }
    }};
}

fn check(status: i32, what: &str) -> Result<(), String> {
    match status {
        0 => Ok(()),
        -137 => Err(format!("the NVIDIA driver only lets an administrator {what}")),
        _ => Err(format!("the NVIDIA driver refused to {what} (code {status})")),
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            if !self.session.is_null() {
                nv!(self, DESTROY_SESSION, (Handle), self.session);
            }
            nv!(self, UNLOAD, ());
        }
    }
}

impl Session {
    /// None when there is no NVIDIA driver (or graphics card).
    pub fn open() -> Option<Result<Self, String>> {
        unsafe {
            let name: Vec<u16> = if cfg!(target_pointer_width = "64") { "nvapi64.dll" } else { "nvapi.dll" }.encode_utf16().chain([0]).collect();
            let module = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if module.is_null() {
                return None;
            }
            let query = std::mem::transmute::<_, unsafe extern "C" fn(u32) -> *const c_void>(GetProcAddress(module, c"nvapi_QueryInterface".as_ptr().cast())?);
            let mut this = Self { query, session: std::ptr::null_mut() };
            if nv!(this, INITIALIZE, ()) != 0 {
                return None;
            }
            let mut session = std::ptr::null_mut();
            let opened = check(nv!(this, CREATE_SESSION, (*mut Handle), &mut session), "open its settings");
            this.session = session;
            Some(opened.and_then(|()| check(nv!(this, LOAD_SETTINGS, (Handle), session), "read its settings")).map(|()| this))
        }
    }

    fn find_app(&self, path: &str) -> Option<Handle> {
        let mut app = zeroed::<Application>();
        app.version = version::<Application>(3);
        let mut profile = std::ptr::null_mut();
        // The driver wants full paths with forward slashes.
        let path = text(&path.replace('\\', "/"));
        let status = unsafe { nv!(self, FIND_APPLICATION, (Handle, *const u16, *mut Handle, *mut Application), self.session, path.as_ptr(), &mut profile, &mut *app) };
        (status == 0 && !profile.is_null()).then_some(profile)
    }

    fn find_profile(&self, name: &str) -> Option<Handle> {
        let mut profile = std::ptr::null_mut();
        let status = unsafe { nv!(self, FIND_PROFILE, (Handle, *const u16, *mut Handle), self.session, text(name).as_ptr(), &mut profile) };
        (status == 0 && !profile.is_null()).then_some(profile)
    }

    fn profile_name(&self, profile: Handle) -> Result<String, String> {
        let mut info = zeroed::<Profile>();
        info.version = version::<Profile>(1);
        check(unsafe { nv!(self, GET_PROFILE_INFO, (Handle, Handle, *mut Profile), self.session, profile, &mut *info) }, "read the game's profile")?;
        Ok(read_text(&info.name))
    }

    /// The limit set by a person in this very profile (not NVIDIA's default or the
    /// global setting).
    fn own_limit(&self, profile: Handle) -> Option<u32> {
        let mut setting = zeroed::<Setting>();
        setting.version = version::<Setting>(1);
        let status = unsafe { nv!(self, GET_SETTING, (Handle, Handle, u32, *mut Setting), self.session, profile, FRL_FPS_ID, &mut *setting) };
        (status == 0 && setting.location == 0 && setting.is_current_predefined == 0).then_some(setting.current[0])
    }

    fn set_limit(&self, profile: Handle, fps: u32) -> Result<(), String> {
        let mut setting = zeroed::<Setting>();
        setting.version = version::<Setting>(1);
        setting.id = FRL_FPS_ID;
        setting.current[0] = fps;
        check(unsafe { nv!(self, SET_SETTING, (Handle, Handle, *mut Setting), self.session, profile, &mut *setting) }, "set the frame limit")
    }

    fn save(&self) -> Result<(), String> {
        check(unsafe { nv!(self, SAVE_SETTINGS, (Handle), self.session) }, "save its settings")
    }

    /// The profile that covers the game and the limit in it now. Changes nothing.
    pub fn look(&self, path: &str, exe: &str) -> Result<Before, String> {
        match self.find_app(path).or_else(|| self.find_profile(&format!("{OWN_PREFIX}{exe}"))) {
            Some(profile) => Ok(Before { profile: self.profile_name(profile)?, fps: self.own_limit(profile) }),
            None => Ok(Before { profile: format!("{OWN_PREFIX}{exe}"), fps: None }),
        }
    }

    pub fn set(&self, path: &str, exe: &str, profile: &str, fps: u32) -> Result<(), String> {
        let handle = match self.find_profile(profile) {
            Some(handle) => handle,
            None if profile.starts_with(OWN_PREFIX) => {
                let mut info = zeroed::<Profile>();
                info.version = version::<Profile>(1);
                info.name = *text(profile);
                let mut handle = std::ptr::null_mut();
                check(unsafe { nv!(self, CREATE_PROFILE, (Handle, *mut Profile, *mut Handle), self.session, &mut *info, &mut handle) }, "add a profile for the game")?;
                handle
            }
            None => return Err("the game's NVIDIA profile is gone".into()),
        };
        if profile.starts_with(OWN_PREFIX) && self.find_app(path).is_none() {
            let mut app = zeroed::<Application>();
            app.version = version::<Application>(3);
            app.name = *text(&exe.to_lowercase());
            app.friendly_name = *text(exe);
            check(unsafe { nv!(self, CREATE_APPLICATION, (Handle, Handle, *mut Application), self.session, handle, &mut *app) }, "add the game to its profile")?;
        }
        self.set_limit(handle, fps)?;
        self.save()
    }

    /// Puts back what was there, unless someone has changed the limit since.
    pub fn restore(&self, before: &Before, ours: u32) -> Result<(), String> {
        let Some(profile) = self.find_profile(&before.profile) else { return Ok(()) };
        if self.own_limit(profile) != Some(ours) {
            return Ok(());
        }
        unsafe {
            match before.fps {
                Some(fps) => self.set_limit(profile, fps)?,
                None if before.profile.starts_with(OWN_PREFIX) => check(nv!(self, DELETE_PROFILE, (Handle, Handle), self.session, profile), "remove SiR's profile")?,
                None => {
                    // Back to NVIDIA's own value for this game, or to none.
                    if nv!(self, RESTORE_SETTING, (Handle, Handle, u32), self.session, profile, FRL_FPS_ID) != 0 {
                        check(nv!(self, DELETE_SETTING, (Handle, Handle, u32), self.session, profile, FRL_FPS_ID), "remove the frame limit")?;
                    }
                }
            }
        }
        self.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The version numbers the headers' own macros produce.
    #[test]
    fn struct_versions_match_the_nvapi_headers() {
        assert_eq!(version::<Setting>(1), 0x1_3020);
        assert_eq!(version::<Profile>(1), 0x1_1014);
        assert_eq!(version::<Application>(3), 0x3_400c);
    }
}
