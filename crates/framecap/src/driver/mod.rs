//! Frame caps through the graphics driver, for games SiR's own limiter must not
//! touch (anti-cheat). Nothing is loaded into the game: SiR changes the driver's
//! own frame limit, and puts back what was there before.
//!
//! - AMD has one value per graphics card, so it is lowered while such a game runs.
//!   A game only follows it when the feature was already on as the game started,
//!   so while the cap is enabled SiR keeps it on at its highest rate (1000 FPS),
//!   unless the user has a rate of their own there.
//! - NVIDIA has one per game, read when the game starts, so it stays set for as
//!   long as the cap applies to that game.
//!
//! What was there before is written to disk before anything is changed, so a
//! crash or power cut can't lose it: the next start puts it back.

pub mod amd;
pub mod nvidia;

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};

/// Frame Rate Target Control on one card.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frtc {
    pub on: bool,
    pub fps: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct AmdCard {
    id: i32,
    before: Frtc,
    /// What SiR set, to notice a change made by someone else.
    ours: Frtc,
    /// What was set before that, in case SiR ended between noting and setting it.
    previous: Frtc,
}

impl AmdCard {
    /// The next value for the card, given what it holds now: the cap, or without
    /// one the value to idle at.
    fn next(&mut self, now: Frtc, cap: Option<i32>, highest: i32) -> Frtc {
        if now != self.ours && now != self.previous {
            self.before = now; // changed in the AMD software: the user's value now
        }
        self.previous = now;
        self.ours = match cap {
            Some(fps) => Frtc { on: true, fps },
            None if self.before.on => self.before,
            None => Frtc { on: true, fps: highest },
        };
        self.ours
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct NvidiaGame {
    exe: String,
    path: String,
    profile: String,
    before: Option<u32>,
    ours: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    amd: Vec<AmdCard>,
    nvidia: Vec<NvidiaGame>,
}

/// A running game to cap.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub pid: u32,
    /// Lower-case executable name.
    pub exe: String,
    pub path: String,
    pub fps: u32,
    pub started: Option<SystemTime>,
    /// The anti-cheat found, or None for a game the user listed.
    pub system: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DriverCap {
    pub pid: u32,
    pub name: String,
    pub system: Option<&'static str>,
    /// What does the capping and at which rate, or why it can't be done.
    pub result: Result<Active, String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Active {
    pub via: &'static str,
    pub fps: u32,
    /// The driver takes the new limit when the game starts next.
    pub needs_restart: bool,
}

#[derive(Default)]
struct State {
    saved: Option<Saved>,
    last: Vec<Target>,
    reports: Vec<DriverCap>,
    /// Games that were already running when their NVIDIA limit changed.
    stale: Vec<u32>,
    /// What the AMD card was last asked for: unknown, nothing (put back), idling or a cap.
    amd: Option<Option<Option<u32>>>,
    amd_result: Option<Result<Active, String>>,
    /// When SiR switched AMD's limit on. Games from before that don't follow it.
    amd_since: Option<SystemTime>,
    retry_at: Option<Instant>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static STOPPED: AtomicBool = AtomicBool::new(false);

fn file() -> PathBuf {
    let base = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join("SiR System Suite").join("driver-caps.json")
}

fn load() -> Saved {
    std::fs::read(file()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn store(saved: &Saved) -> Result<(), String> {
    let path = file();
    if *saved == Saved::default() {
        let _ = std::fs::remove_file(path);
        return Ok(());
    }
    let fail = |error: std::io::Error| format!("could not note the driver's own setting: {error}");
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    let part = path.with_extension("part");
    std::fs::write(&part, serde_json::to_vec_pretty(saved).unwrap_or_default()).map_err(fail)?;
    std::fs::rename(&part, &path).map_err(fail)
}

/// A driver limit set by an earlier run still has to be looked after.
pub fn leftover() -> bool {
    file().is_file()
}

/// Sets the cap, or with None the idle value. The bool: it had been off.
fn amd_apply(saved: &mut Saved, fps: Option<u32>) -> Option<Result<(Active, bool), String>> {
    let adlx = amd::Adlx::open()?;
    let mut result = None;
    for card in adlx.cards() {
        let (Some((low, high)), Some(now)) = (card.range(), card.read()) else { continue };
        let index = match saved.amd.iter().position(|entry| entry.id == card.id) {
            Some(index) => index,
            None => {
                saved.amd.push(AmdCard { id: card.id, before: now, ours: now, previous: now });
                saved.amd.len() - 1
            }
        };
        let next = saved.amd[index].next(now, fps.map(|fps| (fps as i32).clamp(low, high)), high);
        let set = store(saved).and_then(|()| if next == now { Ok(()) } else { card.set(next) });
        if let Err(error) = set {
            if card.set(saved.amd[index].before).is_ok() {
                saved.amd.remove(index);
                let _ = store(saved);
            }
            result.get_or_insert(Err(error));
            continue;
        }
        result = Some(Ok((Active { via: "the AMD driver", fps: next.fps as u32, needs_restart: false }, !now.on)));
    }
    result
}

fn amd_restore(saved: &mut Saved) -> Result<(), String> {
    if saved.amd.is_empty() {
        return Ok(());
    }
    let adlx = amd::Adlx::open().ok_or("the AMD driver did not answer")?;
    let cards = adlx.cards();
    let mut error = None;
    saved.amd.retain(|entry| {
        // Card ids can change with a driver update; with one card it is clear.
        let card = cards.iter().find(|card| card.id == entry.id).or(match cards.as_slice() {
            [only] => Some(only),
            _ => None,
        });
        // Changed in the AMD software since: that is the user's choice now.
        let Some(card) = card.filter(|card| card.read().is_some_and(|now| now == entry.ours || now == entry.previous)) else { return false };
        card.set(entry.before).map_err(|text| error = Some(text)).is_err()
    });
    store(saved)?;
    error.map_or(Ok(()), Err)
}

fn nvidia_apply(saved: &mut Saved, target: &Target) -> Option<Result<(Active, bool), String>> {
    let session = match nvidia::Session::open()? {
        Ok(session) => session,
        Err(error) => return Some(Err(error)),
    };
    let fps = target.fps.clamp(1, nvidia::MAX_FPS);
    let mut run = || -> Result<bool, String> {
        let now = session.look(&target.path, &target.exe)?;
        let index = match saved.nvidia.iter().position(|game| game.exe == target.exe) {
            Some(index) if saved.nvidia[index].profile == now.profile => index,
            other => {
                // The game moved to another profile (a driver update can add one).
                if let Some(index) = other {
                    let old = saved.nvidia.remove(index);
                    let _ = session.restore(&nvidia::Before { profile: old.profile, fps: old.before }, old.ours);
                }
                saved.nvidia.push(NvidiaGame { exe: target.exe.clone(), path: target.path.clone(), profile: now.profile.clone(), before: now.fps, ours: 0 });
                saved.nvidia.len() - 1
            }
        };
        if now.fps == Some(fps) {
            saved.nvidia[index].ours = fps;
            store(saved)?;
            return Ok(false);
        }
        saved.nvidia[index].ours = fps;
        store(saved)?;
        session.set(&target.path, &target.exe, &now.profile, fps)?;
        Ok(true)
    };
    Some(run().map(|changed| (Active { via: "the NVIDIA driver", fps, needs_restart: changed }, changed)))
}

/// Updates or removes the limits of games that are not running, by what the
/// settings say now.
fn nvidia_reconcile(saved: &mut Saved, running: &[Target], wanted: &dyn Fn(&str) -> Option<u32>) -> Result<(), String> {
    let changed: Vec<usize> = saved
        .nvidia
        .iter()
        .enumerate()
        .filter(|(_, game)| !running.iter().any(|target| target.exe == game.exe))
        .filter(|(_, game)| wanted(&game.exe).map(|fps| fps.clamp(1, nvidia::MAX_FPS)) != Some(game.ours))
        .map(|(index, _)| index)
        .collect();
    if changed.is_empty() {
        return Ok(());
    }
    let session = match nvidia::Session::open() {
        Some(session) => session?,
        // The NVIDIA card is gone, and its settings with it.
        None => {
            saved.nvidia.clear();
            return store(saved);
        }
    };
    let mut error = None;
    for index in changed.into_iter().rev() {
        let game = saved.nvidia[index].clone();
        let done = match wanted(&game.exe) {
            Some(fps) => {
                let fps = fps.clamp(1, nvidia::MAX_FPS);
                session.set(&game.path, &game.exe, &game.profile, fps).map(|()| saved.nvidia[index].ours = fps)
            }
            None => session.restore(&nvidia::Before { profile: game.profile, fps: game.before }, game.ours).map(|()| {
                saved.nvidia.remove(index);
            }),
        };
        if let Err(text) = done {
            error = Some(text);
        }
    }
    store(saved)?;
    error.map_or(Ok(()), Err)
}

/// Brings the driver in line with the running games. `wanted` gives the cap the
/// settings hold for an executable name; `armed` is false when the settings cap
/// nothing at all, and everything is put back. Called every scan; it only talks to the
/// driver when something changed.
pub fn sync(targets: &[Target], armed: bool, wanted: &dyn Fn(&str) -> Option<u32>) -> Vec<DriverCap> {
    let Ok(mut slot) = STATE.lock() else { return Vec::new() };
    if STOPPED.load(Ordering::SeqCst) {
        return Vec::new();
    }
    let state = slot.get_or_insert_with(State::default);
    let mut saved = state.saved.take().unwrap_or_else(load);
    let waiting = state.retry_at.is_some_and(|at| Instant::now() < at);
    let mut failed = false;

    if !waiting {
        failed |= nvidia_reconcile(&mut saved, targets, wanted).is_err();
    }
    // One value for the whole card: with several games, the lowest cap.
    let lowest = targets.iter().map(|target| target.fps).min();
    let ask = (armed || lowest.is_some()).then_some(lowest);
    let amd_changed = state.amd != Some(ask);
    if amd_changed && !waiting {
        state.amd = Some(ask);
        state.amd_result = match ask {
            Some(fps) => amd_apply(&mut saved, fps).map(|result| {
                result.map(|(active, was_off)| {
                    if was_off {
                        state.amd_since = Some(SystemTime::now());
                    }
                    active
                })
            }),
            None => {
                state.amd_since = None;
                if amd_restore(&mut saved).is_err() {
                    state.amd = None; // try again
                    failed = true;
                }
                None
            }
        };
    }
    if targets.is_empty() {
        state.reports.clear();
        state.stale.clear();
    } else if state.last != targets || amd_changed {
        state.stale.retain(|pid| targets.iter().any(|target| target.pid == *pid));
        let mut nvidia = Vec::new();
        for target in targets {
            nvidia.push(nvidia_apply(&mut saved, target).map(|result| {
                result.map(|(mut active, changed)| {
                    if changed && !state.stale.contains(&target.pid) {
                        state.stale.push(target.pid);
                    }
                    active.needs_restart = state.stale.contains(&target.pid);
                    active
                })
            }));
        }
        let since = state.amd_since;
        let amd = |target: &Target| {
            let result = state.amd_result.clone()?;
            Some(result.map(|active| Active { needs_restart: since.zip(target.started).is_some_and(|(since, started)| started < since), ..active }))
        };
        state.reports = targets
            .iter()
            .zip(nvidia)
            .map(|(target, nvidia)| {
                let result = match (nvidia, amd(target)) {
                    (Some(Ok(active)), _) => Ok(active),
                    (_, Some(result)) => result,
                    (Some(result), None) => result,
                    (None, None) => Err("this graphics driver has no frame limit SiR can set".to_owned()),
                };
                DriverCap { pid: target.pid, name: target.exe.clone(), system: target.system, result }
            })
            .collect();
    }
    state.last = targets.to_vec();
    if failed {
        state.retry_at = Some(Instant::now() + Duration::from_secs(30));
    } else if !waiting {
        state.retry_at = None;
    }
    state.saved = Some(saved);
    state.reports.clone()
}

/// The suite is closing: AMD's card-wide limit goes back to what it was. NVIDIA's
/// per-game limits stay, as the driver only reads them when a game starts.
pub fn shutdown() {
    STOPPED.store(true, Ordering::SeqCst);
    if let Ok(mut slot) = STATE.lock() {
        let mut saved = slot.take().and_then(|state| state.saved).unwrap_or_else(load);
        let _ = amd_restore(&mut saved);
    }
}

/// Puts every driver setting back, for the uninstaller.
pub fn restore_all() -> Result<(), String> {
    let mut saved = load();
    let amd = amd_restore(&mut saved);
    nvidia_reconcile(&mut saved, &[], &|_| None)?;
    amd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_amd_value_is_kept() {
        let value = |on, fps| Frtc { on, fps };
        let card = |before| AmdCard { id: 1, before, ours: before, previous: before };
        // Off: idles at the highest rate, and off is what comes back.
        let mut off = card(value(false, 60));
        assert_eq!(off.next(value(false, 60), None, 1000), value(true, 1000));
        assert_eq!(off.next(value(true, 1000), Some(90), 1000), value(true, 90));
        assert_eq!(off.next(value(true, 90), None, 1000), value(true, 1000));
        assert_eq!(off.before, value(false, 60));
        // Ended before the noted value was set: still not taken for the user's.
        off.next(value(true, 1000), Some(75), 1000);
        off.next(value(true, 1000), Some(80), 1000);
        assert_eq!(off.before, value(false, 60));
        // On: idles at the user's own rate.
        let mut on = card(value(true, 200));
        assert_eq!(on.next(value(true, 200), Some(90), 1000), value(true, 90));
        assert_eq!(on.next(value(true, 90), None, 1000), value(true, 200));
        // Changed by the user meanwhile.
        on.next(value(true, 200), Some(90), 1000);
        assert_eq!(on.next(value(true, 144), None, 1000), value(true, 144));
        assert_eq!(on.before, value(true, 144));
    }

    #[test]
    fn saved_values_survive_the_file_format() {
        let saved = Saved {
            amd: vec![AmdCard { id: 1, before: Frtc { on: false, fps: 60 }, ours: Frtc { on: true, fps: 90 }, previous: Frtc { on: true, fps: 1000 } }],
            nvidia: vec![NvidiaGame { exe: "game.exe".into(), path: r"C:\g\game.exe".into(), profile: "Game".into(), before: None, ours: 90 }],
        };
        let text = serde_json::to_vec(&saved).unwrap();
        assert_eq!(serde_json::from_slice::<Saved>(&text).unwrap(), saved);
    }
}
