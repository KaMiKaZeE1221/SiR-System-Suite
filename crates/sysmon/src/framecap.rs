//! Frame cap through RivaTuner Statistics Server (RTSS).
//!
//! The suite does not inject anything into games itself. It sets the limits in
//! RTSS's own profiles through the same `RTSSHooks64.dll` functions RTSS's tools
//! use (`LoadProfile`, `SetProfileProperty`, `SaveProfile`, `UpdateProfiles`), so
//! games are capped by RTSS's limiter with RTSS's methods: async, front edge sync,
//! back edge sync or NVIDIA Reflex, plus scanline sync. RTSS must be installed and
//! running for a cap to take effect.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// How RTSS paces frames (its "Framerate limiter" setting).
pub const MODES: &[(&str, &str)] = &[
    ("async", "Async"),
    ("front", "Front edge sync"),
    ("back", "Back edge sync"),
    ("reflex", "NVIDIA Reflex"),
];

/// Fractional limits are stored as `fps * DENOMINATOR` over `DENOMINATOR`, like RTSS does.
const DENOMINATOR: u32 = 1000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppCap {
    /// The game's executable name, such as `game.exe`.
    pub exe: String,
    pub fps: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FrameCapSettings {
    pub enabled: bool,
    /// The cap for every game (RTSS's Global profile). 0 = no global cap.
    pub fps: f64,
    pub mode: String,
    /// Scanline sync line (RTSS "Scanline sync"); 0 = off.
    pub scanline: i32,
    /// Per-game caps (RTSS application profiles), which win over the global cap.
    pub apps: Vec<AppCap>,
    /// App profiles the suite set a limit in, so removing one clears its limit.
    pub managed_apps: Vec<String>,
}

impl Default for FrameCapSettings {
    fn default() -> Self {
        Self { enabled: false, fps: 141.0, mode: "async".into(), scanline: 0, apps: Vec::new(), managed_apps: Vec::new() }
    }
}

impl FrameCapSettings {
    pub fn normalize(&mut self) {
        self.fps = clamp_fps(self.fps);
        if !MODES.iter().any(|(key, _)| *key == self.mode) {
            self.mode = "async".into();
        }
        self.scanline = self.scanline.clamp(-4320, 4320);
        for app in &mut self.apps {
            app.exe = app.exe.trim().to_owned();
            app.fps = clamp_fps(app.fps);
        }
        self.apps.retain(|app| !app.exe.is_empty());
    }
}

fn clamp_fps(fps: f64) -> f64 {
    if fps.is_finite() { (fps.clamp(0.0, 1000.0) * 1000.0).round() / 1000.0 } else { 0.0 }
}

/// What the settings card shows about RTSS.
#[derive(Clone, Debug, Default)]
pub struct RtssStatus {
    pub installed: bool,
    pub version: String,
    pub running: bool,
    /// The profiles folder can be written (RTSS lives in Program Files, so this
    /// normally needs the suite to run as administrator).
    pub writable: bool,
    #[allow(dead_code)]
    pub dir: Option<PathBuf>,
}

pub fn status() -> RtssStatus {
    let dir = install_dir();
    let installed = dir.as_ref().is_some_and(|dir| dir.join("RTSSHooks64.dll").is_file());
    let writable = dir.as_ref().is_some_and(|dir| {
        let probe = dir.join("Profiles").join(".sir-write-test");
        let ok = std::fs::write(&probe, b"").is_ok();
        let _ = std::fs::remove_file(&probe);
        ok
    });
    RtssStatus { installed, version: registry_value("ProductVersion").unwrap_or_default(), running: rtss_running(), writable, dir }
}

/// Starts RTSS (its own window opens minimised to the tray, as RTSS normally starts).
pub fn start_rtss() -> Result<(), String> {
    let exe = install_dir().map(|dir| dir.join("RTSS.exe")).filter(|path| path.is_file()).ok_or("RTSS is not installed.")?;
    std::process::Command::new(exe).spawn().map(|_| ()).map_err(|error| format!("Could not start RTSS: {error}"))
}

/// Writes the caps into RTSS's profiles and tells RTSS to reload them.
/// Returns the app profiles that now carry a limit (to store as `managed_apps`).
pub fn apply(settings: &FrameCapSettings) -> Result<Vec<String>, String> {
    let hooks = Hooks::load()?;
    let mode = match settings.mode.as_str() {
        "front" => 1,
        "back" => 2,
        "reflex" => 3,
        _ => 0,
    };
    let on = settings.enabled;
    // Global profile ("" in RTSS): every game without its own limit.
    hooks.write_profile("", if on { settings.fps } else { 0.0 }, mode, if on { settings.scanline } else { 0 })?;
    let mut managed = Vec::new();
    for app in &settings.apps {
        hooks.write_profile(&app.exe, if on { app.fps } else { 0.0 }, mode, 0)?;
        if on {
            managed.push(app.exe.to_lowercase());
        }
    }
    // Apps that were removed from the list: clear only the limit the suite set,
    // never the rest of that RTSS profile.
    for exe in &settings.managed_apps {
        if !settings.apps.iter().any(|app| app.exe.eq_ignore_ascii_case(exe)) {
            hooks.write_profile(exe, 0.0, mode, 0)?;
        }
    }
    hooks.update();
    Ok(managed)
}

fn rtss_running() -> bool {
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot.is_null() || snapshot == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = false;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case("RTSS.exe") {
                found = true;
                break;
            }
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        windows_sys::Win32::Foundation::CloseHandle(snapshot);
        found
    }
}

fn registry_value(name: &str) -> Option<String> {
    let output = std::process::Command::new("reg")
        .args(["query", r"HKLM\SOFTWARE\WOW6432Node\Unwinder\RTSS", "/v", name])
        .creation_flags_hidden()
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .find(|line| line.trim_start().starts_with(name))
        .and_then(|line| line.split("REG_SZ").nth(1))
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn install_dir() -> Option<PathBuf> {
    registry_value("InstallDir").map(PathBuf::from).filter(|dir| dir.is_dir()).or_else(|| {
        [r"C:\Program Files (x86)\RivaTuner Statistics Server", r"C:\Program Files\RivaTuner Statistics Server"]
            .iter()
            .map(PathBuf::from)
            .find(|dir| dir.is_dir())
    })
}

trait HiddenWindow {
    fn creation_flags_hidden(&mut self) -> &mut Self;
}

impl HiddenWindow for std::process::Command {
    fn creation_flags_hidden(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
    }
}

type LoadProfile = unsafe extern "C" fn(*const u8);
type SaveProfile = unsafe extern "C" fn(*const u8);
type SetProfileProperty = unsafe extern "C" fn(*const u8, *const core::ffi::c_void, u32) -> i32;
type UpdateProfiles = unsafe extern "C" fn();

/// The profile functions of RTSSHooks64.dll. The library stays loaded for the
/// life of the process (RTSS's tools never unload it either).
struct Hooks {
    load: LoadProfile,
    save: SaveProfile,
    set: SetProfileProperty,
    update: UpdateProfiles,
}

impl Hooks {
    fn load() -> Result<Self, String> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
        let path = install_dir().map(|dir| dir.join("RTSSHooks64.dll")).filter(|path| path.is_file()).ok_or("RivaTuner Statistics Server is not installed.")?;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            let module = LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH);
            if module.is_null() {
                return Err("Could not load RTSSHooks64.dll.".into());
            }
            let get = |name: &[u8]| GetProcAddress(module, name.as_ptr()).ok_or_else(|| format!("RTSSHooks64.dll has no {}.", String::from_utf8_lossy(&name[..name.len() - 1])));
            Ok(Self {
                load: std::mem::transmute::<_, LoadProfile>(get(b"LoadProfile\0")?),
                save: std::mem::transmute::<_, SaveProfile>(get(b"SaveProfile\0")?),
                set: std::mem::transmute::<_, SetProfileProperty>(get(b"SetProfileProperty\0")?),
                update: std::mem::transmute::<_, UpdateProfiles>(get(b"UpdateProfiles\0")?),
            })
        }
    }

    fn write_profile(&self, profile: &str, fps: f64, mode: u32, scanline: i32) -> Result<(), String> {
        let name = std::ffi::CString::new(profile).map_err(|_| "Invalid profile name.".to_owned())?;
        let limit = (clamp_fps(fps) * DENOMINATOR as f64).round() as u32;
        unsafe {
            (self.load)(name.as_ptr() as *const u8);
            self.set_u32("FramerateLimit", limit)?;
            self.set_u32("FramerateLimitDenominator", DENOMINATOR)?;
            self.set_u32("SyncLimiter", mode)?;
            self.set_u32("ScanlineSync", scanline as u32)?;
            (self.save)(name.as_ptr() as *const u8);
        }
        Ok(())
    }

    unsafe fn set_u32(&self, property: &str, value: u32) -> Result<(), String> {
        let name = std::ffi::CString::new(property).unwrap_or_default();
        let ok = unsafe { (self.set)(name.as_ptr() as *const u8, &value as *const u32 as *const core::ffi::c_void, 4) };
        if ok == 0 { Err(format!("RTSS refused the {property} setting.")) } else { Ok(()) }
    }

    fn update(&self) {
        unsafe { (self.update)() }
    }
}

#[cfg(test)]
mod tests {
    /// Reads (never writes) the Global profile's limit through RTSSHooks64.dll, to
    /// check the bindings against a real RTSS install:
    /// `cargo test -p sysmon rtss_read -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn rtss_read() {
        use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
        let hooks = super::Hooks::load().expect("load RTSSHooks64.dll");
        unsafe {
            (hooks.load)(b"\0".as_ptr());
            let path = super::install_dir().unwrap().join("RTSSHooks64.dll");
            use std::os::windows::ffi::OsStrExt;
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            let module = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(wide.as_ptr());
            let get: unsafe extern "C" fn(*const u8, *mut core::ffi::c_void, u32) -> i32 =
                std::mem::transmute(GetProcAddress(module, b"GetProfileProperty\0".as_ptr()).unwrap());
            for name in ["FramerateLimit\0", "FramerateLimitDenominator\0", "SyncLimiter\0", "ScanlineSync\0"] {
                let mut value: u32 = 0xDEAD;
                let ok = get(name.as_ptr(), &mut value as *mut u32 as *mut _, 4);
                println!("{} ok={ok} value={value}", name.trim_end_matches('\0'));
            }
        }
        println!("{:?}", super::status());
    }
}
