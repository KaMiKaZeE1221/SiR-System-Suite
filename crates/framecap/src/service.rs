//! Suite side of the frame limiter: publishes the caps and loads the limiter
//! DLL into the games they apply to.
//!
//! Every 1.5 s it looks at the running programs. A program gets the limiter when
//! it is on the per-game list, or (with a global cap) when it has a large visible
//! window and has loaded a graphics API. It never touches Windows' own programs,
//! the "never cap" list, or games protected by an anti-cheat (loading anything
//! into those can get an account banned). Those are capped by the graphics driver
//! instead (`crate::driver`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant, SystemTime};

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM, RECT};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPMODULE,
    TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{GetProcessTimes, IsWow64Process, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible};

use crate::driver::{self, DriverCap, Target};
use crate::{DLL32, DLL64, INJECT32, ProcStatus, Shared};

/// Programs that are never capped unless they are on the per-game list.
pub const DEFAULT_EXCLUDE: &[&str] = &[
    "sir-system-suite.exe", "sir.sensorhost.exe", "sir.watchdog.exe", "sir-system-monitor-native.exe", "sir-task-manager.exe", "sir-latency-monitor.exe",
    "explorer.exe", "dwm.exe", "searchhost.exe", "startmenuexperiencehost.exe", "shellexperiencehost.exe", "textinputhost.exe", "applicationframehost.exe",
    "systemsettings.exe", "taskmgr.exe", "chrome.exe", "msedge.exe", "msedgewebview2.exe", "firefox.exe", "opera.exe", "opera_gx.exe", "brave.exe",
    "vivaldi.exe", "discord.exe", "steam.exe", "steamwebhelper.exe", "epicgameslauncher.exe", "epicwebhelper.exe", "battle.net.exe", "eadesktop.exe",
    "galaxyclient.exe", "ubisoftconnect.exe", "obs64.exe", "obs32.exe", "rtss.exe", "msiafterburner.exe", "nvidia app.exe", "nvcontainer.exe",
    "poe overlay ii standalone.exe", "poe overlay.exe", "overwolf.exe", "radeonsoftware.exe", "windowsterminal.exe", "openconsole.exe", "conhost.exe", "wezterm-gui.exe", "alacritty.exe", "code.exe", "devenv.exe", "claude.exe", "spotify.exe", "teams.exe", "ms-teams.exe", "slack.exe", "zoom.exe",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServiceConfig {
    pub enabled: bool,
    pub mode: u32,
    pub global_milli: u32,
    pub scanline: i32,
    /// (lower-case exe, cap in thousandths)
    pub apps: Vec<(String, u32)>,
    /// Lower-case exe names never to touch.
    pub exclude: Vec<String>,
    /// Cap games with an anti-cheat through the graphics driver.
    pub driver_caps: bool,
    /// Lower-case exe names the limiter is never loaded into (even with
    /// `driver_caps` off), only capped by the driver.
    pub driver_apps: Vec<String>,
    /// Folder holding sir_framecap64.dll, sir_framecap32.dll and the 32-bit injector.
    pub source_dir: PathBuf,
    pub version: String,
}

impl ServiceConfig {
    /// On the user's never-cap list, and not capped by a per-game cap.
    fn blacklisted(&self, name: &str) -> bool {
        self.exclude.iter().any(|app| app == name) && !self.apps.iter().any(|(app, milli)| app == name && *milli > 0)
    }

    /// The per-game caps as the limiters read them. Blacklisted programs are in it
    /// too, so one that already has the limiter loaded is let go at once.
    fn limiter_apps(&self) -> Vec<(String, u32)> {
        let blacklisted = self.exclude.iter().filter(|name| self.blacklisted(name));
        let caps = self.apps.iter().filter(|(name, _)| !self.blacklisted(name)).cloned();
        caps.chain(blacklisted.map(|name| (name.clone(), crate::NEVER_CAP))).collect()
    }

    /// The cap for a program, in whole frames per second as drivers take it.
    fn driver_fps(&self, name: &str) -> Option<u32> {
        if !self.enabled || !self.driver_caps {
            return None;
        }
        let milli = match self.apps.iter().find(|(app, _)| app == name) {
            Some((_, milli)) => *milli,
            None if self.exclude.iter().any(|app| app == name) || DEFAULT_EXCLUDE.contains(&name) => 0,
            None => self.global_milli,
        };
        (milli > 0).then(|| ((milli + 500) / 1000).max(1))
    }
}

/// A running program SiR's limiter stays out of.
#[derive(Clone, Debug)]
struct Protected {
    name: String,
    path: PathBuf,
    /// None for a program on the user's driver list.
    system: Option<&'static str>,
    /// It has shown a game-sized window (launchers and helpers never do).
    seen: bool,
    started: Option<SystemTime>,
}

#[derive(Clone, Debug, Default)]
pub struct ServiceStatus {
    pub running: Vec<ProcStatus>,
    /// (exe, why it was left alone), for programs that matched but were skipped.
    pub skipped: Vec<(String, String)>,
    /// Games capped through the graphics driver.
    pub driver: Vec<DriverCap>,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
enum Decision {
    Done,
    Skip,
    /// Not (yet) a game: checked again until the deadline.
    Pending(Instant),
}

static CONFIG: Mutex<Option<ServiceConfig>> = Mutex::new(None);
static STATUS: Mutex<Option<ServiceStatus>> = Mutex::new(None);
static SHARED: Mutex<usize> = Mutex::new(0);
static START: Once = Once::new();

fn shared() -> Option<*mut Shared> {
    let mut slot = SHARED.lock().ok()?;
    if *slot == 0 {
        *slot = crate::create_shared()? as usize;
    }
    Some(*slot as *mut Shared)
}

/// Publishes new settings and starts the service on first use.
pub fn update(config: ServiceConfig) {
    if let Some(shared) = shared() {
        unsafe {
            crate::write_config(shared, config.enabled, config.mode, config.global_milli, config.scanline, &config.limiter_apps());
        }
    }
    if let Ok(mut slot) = CONFIG.lock() {
        *slot = Some(config);
    }
    START.call_once(|| {
        let _ = std::thread::Builder::new().name("sir-framecap-service".into()).spawn(run);
    });
}

pub fn status() -> ServiceStatus {
    let mut status = STATUS.lock().ok().and_then(|slot| slot.clone()).unwrap_or_default();
    if let Some(shared) = shared() {
        let now = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount() };
        status.running = unsafe { crate::read_status(shared, now) };
        if let Ok(config) = CONFIG.lock()
            && let Some(config) = config.as_ref()
        {
            status.running.retain(|proc| !config.blacklisted(&proc.name.to_lowercase()));
        }
    }
    status
}

fn run() {
    let mut decisions: HashMap<u32, Decision> = HashMap::new();
    let mut last_config: Option<ServiceConfig> = None;
    let mut skipped: HashMap<u32, (String, String)> = HashMap::new();
    let mut deployed: Option<(PathBuf, String)> = None;
    let mut protected: HashMap<u32, Protected> = HashMap::new();
    loop {
        let config = CONFIG.lock().ok().and_then(|slot| slot.clone());
        if let Some(config) = config {
            if last_config.as_ref() != Some(&config) {
                // New settings: look at every program again (but keep the ones done).
                decisions.retain(|_, decision| matches!(decision, Decision::Done));
                skipped.clear();
                protected.clear();
                last_config = Some(config.clone());
            }
            let mut error = None;
            let mut targets = Vec::new();
            if config.enabled && (config.global_milli > 0 || config.scanline != 0 || config.apps.iter().any(|(_, fps)| *fps > 0)) {
                let dir = match &deployed {
                    Some((dir, version)) if *version == config.version && dir.join(DLL64).is_file() => Ok(dir.clone()),
                    _ => deploy(&config.source_dir, &config.version),
                };
                match dir {
                    Ok(dir) => {
                        deployed = Some((dir.clone(), config.version.clone()));
                        scan(&config, &dir, &mut decisions, &mut skipped, &mut protected);
                    }
                    Err(message) => error = Some(message),
                }
                targets = driver_targets(&config, &mut protected, &mut skipped);
            }
            let caps = config.global_milli > 0 || config.apps.iter().any(|(_, milli)| *milli > 0);
            let driver = driver::sync(&targets, config.enabled && config.driver_caps && caps, &|name| config.driver_fps(name));
            if let Ok(mut slot) = STATUS.lock() {
                let mut list: Vec<(String, String)> = skipped.values().cloned().collect();
                list.sort();
                list.dedup();
                *slot = Some(ServiceStatus { running: Vec::new(), skipped: list, driver, error });
            }
        }
        std::thread::sleep(Duration::from_millis(1500));
    }
}

/// The protected programs that are games, with their caps. Those that can't be
/// capped this way are listed as skipped.
fn driver_targets(config: &ServiceConfig, protected: &mut HashMap<u32, Protected>, skipped: &mut HashMap<u32, (String, String)>) -> Vec<Target> {
    if protected.values().any(|game| !game.seen) {
        let windowed = windowed_pids();
        for (pid, game) in protected.iter_mut() {
            game.seen |= windowed.contains(pid);
        }
    }
    let mut targets = Vec::new();
    for (pid, game) in protected.iter().filter(|(_, game)| game.seen) {
        match config.driver_fps(&game.name) {
            Some(fps) => targets.push(Target { pid: *pid, exe: game.name.clone(), path: game.path.to_string_lossy().into_owned(), fps, started: game.started, system: game.system }),
            None => {
                if let Some(system) = game.system {
                    skipped.insert(*pid, (game.name.clone(), format!("protected by {system}")));
                }
            }
        }
    }
    targets.sort_by_key(|target| target.pid);
    targets
}

/// Copies the limiter files to a per-version folder under ProgramData. Games
/// load them from there, so updating the suite never has to replace a DLL that a
/// running game still holds.
fn deploy(source: &Path, version: &str) -> Result<PathBuf, String> {
    let base = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    let root = base.join("SiR System Suite").join("framecap");
    // One folder per build, not per version: a running game keeps its limiter file
    // locked, so a rebuilt file of the same version could not replace it.
    let built = std::fs::metadata(source.join(DLL64))
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |age| age.as_secs());
    let folder = format!("{version}-{built:x}");
    let dir = root.join(&folder);
    std::fs::create_dir_all(&dir).map_err(|error| format!("Could not create {}: {error}", dir.display()))?;
    for file in [DLL64, DLL32, INJECT32] {
        let from = source.join(file);
        let to = dir.join(file);
        if !from.is_file() {
            if file == DLL64 {
                return Err(format!("The limiter files are missing from {}. Reinstall SiR System Suite.", source.display()));
            }
            continue;
        }
        let stamp = |path: &Path| std::fs::metadata(path).ok().map(|meta| (meta.len(), meta.modified().ok()));
        let same = stamp(&from).is_some_and(|from| stamp(&to).is_some_and(|to| to.0 == from.0 && to.1 >= from.1));
        if !same {
            std::fs::copy(&from, &to).map_err(|error| format!("Could not copy {file}: {error}"))?;
        }
    }
    // Older builds' folders: removed when no game holds them any more.
    if let Ok(entries) = std::fs::read_dir(&root) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy() != folder {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
    Ok(dir)
}

struct Proc {
    pid: u32,
    name: String,
}

fn processes() -> Vec<Proc> {
    let mut out = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot.is_null() || snapshot == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
            out.push(Proc { pid: entry.th32ProcessID, name: String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase() });
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    out
}

/// Lower-case file names of the modules loaded in `pid` (None if it can't be read).
fn modules(pid: u32) -> Option<Vec<String>> {
    let mut out = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
        if snapshot.is_null() || snapshot == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: MODULEENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<MODULEENTRY32W>() as u32;
        let mut more = Module32FirstW(snapshot, &mut entry) != 0;
        while more {
            let len = entry.szModule.iter().position(|c| *c == 0).unwrap_or(entry.szModule.len());
            out.push(String::from_utf16_lossy(&entry.szModule[..len]).to_lowercase());
            more = Module32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    Some(out)
}

/// (full image path, is 32-bit)
fn image(pid: u32) -> Option<(PathBuf, bool)> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut len) != 0;
        let mut wow = 0;
        IsWow64Process(process, &mut wow);
        CloseHandle(process);
        ok.then(|| (PathBuf::from(String::from_utf16_lossy(&buffer[..len as usize])), wow != 0))
    }
}

fn started(pid: u32) -> Option<SystemTime> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut times: [FILETIME; 4] = std::mem::zeroed();
        let [created, exited, kernel, user] = &mut times;
        let ok = GetProcessTimes(process, created, exited, kernel, user) != 0;
        CloseHandle(process);
        // 100 ns steps since 1601, which is 11,644,473,600 s before 1970.
        let ticks = (u64::from(times[0].dwHighDateTime) << 32) | u64::from(times[0].dwLowDateTime);
        ok.then(|| SystemTime::UNIX_EPOCH + Duration::from_micros((ticks / 10).saturating_sub(11_644_473_600_000_000)))
    }
}

/// Processes with a visible top-level window of at least 640x360.
fn windowed_pids() -> std::collections::HashSet<u32> {
    unsafe extern "system" fn each(window: HWND, data: LPARAM) -> i32 {
        unsafe {
            let set = &mut *(data as *mut std::collections::HashSet<u32>);
            if IsWindowVisible(window) != 0 {
                let mut rect: RECT = std::mem::zeroed();
                if GetWindowRect(window, &mut rect) != 0 && rect.right - rect.left >= 640 && rect.bottom - rect.top >= 360 {
                    let mut pid = 0;
                    GetWindowThreadProcessId(window, &mut pid);
                    set.insert(pid);
                }
            }
        }
        1
    }
    let mut set = std::collections::HashSet::new();
    unsafe { EnumWindows(Some(each), &mut set as *mut _ as LPARAM) };
    set
}

/// Games whose anti-cheat leaves nothing to find beside the game.
const ANTI_CHEAT_GAMES: &[(&str, &str)] = &[
    ("valorant-win64-shipping.exe", "Vanguard"),
    ("league of legends.exe", "Vanguard"),
    ("cod.exe", "Ricochet"),
    ("cs2.exe", "VAC"),
];

/// The anti-cheat whose files sit next to the game (or a folder up).
fn anti_cheat_file(file: &str) -> Option<&'static str> {
    match file {
        "easyanticheat" | "eac" => Some("Easy Anti-Cheat"),
        "battleye" => Some("BattlEye"),
        "anticheatexpert" => Some("Anti-Cheat Expert"),
        "gameguard" | "gameguard.des" => Some("nProtect GameGuard"),
        "xigncode" => Some("XIGNCODE3"),
        _ if file.starts_with("easyanticheat") && file.ends_with(".sys") => Some("Easy Anti-Cheat"),
        _ if file.starts_with("beclient") => Some("BattlEye"),
        _ if file.starts_with("eaanticheat.") => Some("EA anti-cheat"),
        _ => None,
    }
}

/// The anti-cheat protecting a game, by its name or the files around it.
fn anti_cheat(path: &Path, name: &str) -> Option<&'static str> {
    if let Some((_, system)) = ANTI_CHEAT_GAMES.iter().find(|(game, _)| *game == name) {
        return Some(system);
    }
    if name.ends_with("_be.exe") || name.contains("battleye") {
        return Some("BattlEye");
    }
    if name.ends_with("_eac.exe") || name.contains("easyanticheat") {
        return Some("Easy Anti-Cheat");
    }
    // Look in the game's own folder and a couple above it, but stop at folders
    // that hold many programs (Program Files, steamapps\common, a drive root):
    // an anti-cheat folder there belongs to some other game.
    let mut dir = path.parent();
    for _ in 0..3 {
        let Some(current) = dir else { break };
        if shared_folder(current) {
            break;
        }
        if let Ok(entries) = std::fs::read_dir(current) {
            for entry in entries.flatten() {
                let file = entry.file_name().to_string_lossy().to_lowercase();
                if let Some(system) = anti_cheat_file(&file) {
                    return Some(system);
                }
            }
        }
        dir = current.parent();
    }
    None
}

fn shared_folder(dir: &Path) -> bool {
    let Some(name) = dir.file_name() else { return true }; // a drive root
    let name = name.to_string_lossy().to_lowercase();
    matches!(
        name.as_str(),
        "program files" | "program files (x86)" | "common" | "steamapps" | "steamlibrary" | "steam" | "games" | "epic games"
            | "appdata" | "local" | "roaming" | "programs" | "users" | "windowsapps" | "xboxgames"
    ) || dir.parent().is_some_and(|parent| parent.file_name().is_some_and(|p| p.to_string_lossy().eq_ignore_ascii_case("users")))
}

const GRAPHICS: &[&str] = &["dxgi.dll", "d3d9.dll", "opengl32.dll", "vulkan-1.dll", "d3d11.dll", "d3d12.dll"];

fn scan(config: &ServiceConfig, dir: &Path, decisions: &mut HashMap<u32, Decision>, skipped: &mut HashMap<u32, (String, String)>, protected: &mut HashMap<u32, Protected>) {
    let own = std::process::id();
    let list = processes();
    let alive: std::collections::HashSet<u32> = list.iter().map(|proc| proc.pid).collect();
    decisions.retain(|pid, _| alive.contains(pid));
    skipped.retain(|pid, _| alive.contains(pid));
    protected.retain(|pid, _| alive.contains(pid));
    let windows_dir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase();
    let global = config.global_milli > 0 || config.scanline != 0;
    let mut windowed = None;
    for proc in list {
        if proc.pid <= 4 || proc.pid == own {
            continue;
        }
        match decisions.get(&proc.pid) {
            Some(Decision::Done | Decision::Skip) => continue,
            Some(Decision::Pending(until)) if Instant::now() > *until => {
                decisions.insert(proc.pid, Decision::Skip);
                continue;
            }
            _ => {}
        }
        let listed = config.apps.iter().any(|(name, fps)| *name == proc.name && *fps > 0);
        if !listed && (!global || config.exclude.contains(&proc.name) || DEFAULT_EXCLUDE.contains(&proc.name.as_str())) {
            decisions.insert(proc.pid, Decision::Skip);
            continue;
        }
        let Some((path, wow)) = image(proc.pid) else {
            // Protected or another user's process.
            decisions.insert(proc.pid, Decision::Skip);
            continue;
        };
        let lower_path = path.to_string_lossy().to_lowercase();
        // Windows' own programs and Store apps (which are sandboxed anyway).
        if !listed && (lower_path.starts_with(&windows_dir) || lower_path.contains("\\windowsapps\\")) {
            decisions.insert(proc.pid, Decision::Skip);
            continue;
        }
        let system = anti_cheat(&path, &proc.name);
        if system.is_some() || config.driver_apps.contains(&proc.name) {
            decisions.insert(proc.pid, Decision::Skip);
            protected.insert(proc.pid, Protected { name: proc.name.clone(), path, system, seen: false, started: started(proc.pid) });
            continue;
        }
        let Some(loaded) = modules(proc.pid) else {
            decisions.insert(proc.pid, Decision::Pending(Instant::now() + Duration::from_secs(120)));
            continue;
        };
        if loaded.iter().any(|module| module.starts_with("sir_framecap")) {
            decisions.insert(proc.pid, Decision::Done);
            continue;
        }
        if !listed {
            let is_game = loaded.iter().any(|module| GRAPHICS.contains(&module.as_str())) && windowed.get_or_insert_with(windowed_pids).contains(&proc.pid);
            if !is_game {
                if !matches!(decisions.get(&proc.pid), Some(Decision::Pending(_))) {
                    decisions.insert(proc.pid, Decision::Pending(Instant::now() + Duration::from_secs(120)));
                }
                continue;
            }
        }
        let result = if wow {
            inject32(dir, proc.pid)
        } else if cfg!(target_pointer_width = "64") {
            crate::inject(proc.pid, &dir.join(DLL64).to_string_lossy())
        } else {
            Err("a 64-bit game needs the 64-bit suite".into())
        };
        match result {
            Ok(()) => {
                decisions.insert(proc.pid, Decision::Done);
            }
            Err(error) => {
                decisions.insert(proc.pid, Decision::Skip);
                skipped.insert(proc.pid, (proc.name.clone(), error));
            }
        }
    }
}

fn inject32(dir: &Path, pid: u32) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let helper = dir.join(INJECT32);
    let dll = dir.join(DLL32);
    if !helper.is_file() || !dll.is_file() {
        return Err("the 32-bit limiter is missing".into());
    }
    let output = std::process::Command::new(helper)
        .arg(pid.to_string())
        .arg(&dll)
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&output.stderr).trim().to_owned()) }
}

#[cfg(test)]
mod deploy_tests {
    use super::*;

    #[test]
    fn a_rebuilt_file_deploys_beside_a_locked_one() {
        let base = std::env::temp_dir().join(format!("sir-framecap-test-{}", std::process::id()));
        let source = base.join("source");
        std::fs::create_dir_all(&source).unwrap();
        // SAFETY: the only test in this crate that reads or writes the environment.
        unsafe { std::env::set_var("ProgramData", &base) };
        let write = |text: &str, time: u64| {
            let path = source.join(DLL64);
            std::fs::write(&path, text).unwrap();
            let file = std::fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(time)).unwrap();
        };
        write("old", 1_800_000_000);
        let old = deploy(&source, "1.0.0").unwrap();
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::File::options().read(true).share_mode(1).open(old.join(DLL64)).unwrap();
        write("new", 1_800_000_100);
        let new = deploy(&source, "1.0.0").unwrap();
        assert_ne!(old, new);
        assert_eq!(std::fs::read_to_string(new.join(DLL64)).unwrap(), "new");
        drop(held);
        deploy(&source, "1.0.0").unwrap();
        assert!(!old.exists());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn driver_cap_follows_the_settings() {
        let mut config = ServiceConfig {
            enabled: true,
            driver_caps: true,
            global_milli: 141_500,
            apps: vec![("a.exe".into(), 60_000), ("free.exe".into(), 0)],
            exclude: vec!["never.exe".into()],
            ..Default::default()
        };
        assert_eq!(config.driver_fps("a.exe"), Some(60));
        assert_eq!(config.driver_fps("free.exe"), None);
        assert_eq!(config.driver_fps("never.exe"), None);
        assert_eq!(config.driver_fps("other.exe"), Some(142));
        config.driver_caps = false;
        assert_eq!(config.driver_fps("a.exe"), None);
    }

    #[test]
    fn blacklisted_programs_are_let_go() {
        let config = ServiceConfig {
            apps: vec![("a.exe".into(), 60_000), ("off.exe".into(), 0)],
            exclude: vec!["a.exe".into(), "off.exe".into(), "notepad++.exe".into()],
            ..Default::default()
        };
        // A per-game cap wins over the list.
        assert_eq!(config.limiter_apps(), [("a.exe".into(), 60_000), ("off.exe".into(), crate::NEVER_CAP), ("notepad++.exe".into(), crate::NEVER_CAP)]);
        assert!(!config.blacklisted("game.exe"));
    }

    #[test]
    fn anti_cheats_are_recognised() {
        assert_eq!(anti_cheat_file("eaanticheat.gameservicelauncher.exe"), Some("EA anti-cheat"));
        assert_eq!(anti_cheat_file("beclient_x64.dll"), Some("BattlEye"));
        assert_eq!(anti_cheat_file("readme.txt"), None);
        assert_eq!(anti_cheat(Path::new(r"Z:
onecs2.exe"), "cs2.exe"), Some("VAC"));
    }

    #[test]
    fn shared_folders_do_not_count_for_anti_cheat() {
        assert!(shared_folder(Path::new(r"C:\Users\me\AppData\Local\Programs")));
        assert!(!shared_folder(Path::new(r"C:\Users\me\AppData\Local\Programs\PoE Overlay II Standalone")));
    }
}
