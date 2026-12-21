//! The suite's animation settings (Settings > General > Appearance > Animations),
//! shared so every part animates, or stays still, the same way.

use std::sync::RwLock;

#[derive(Clone, Copy, Debug)]
pub struct Motion {
    /// "Enable interface animations": off stops every animation in the suite.
    pub enabled: bool,
    /// "Page transitions": the fade and slide when a page or settings tab opens.
    pub views: bool,
    /// "Menus & dialogs": pop-ups, dialogs and notices.
    pub dialogs: bool,
    /// Duration multiplier from the animation speed (1.0 = Standard).
    pub scale: f32,
}

impl Default for Motion {
    fn default() -> Self {
        Self { enabled: true, views: true, dialogs: true, scale: 1.0 }
    }
}

static MOTION: RwLock<Motion> = RwLock::new(Motion { enabled: true, views: true, dialogs: true, scale: 1.0 });

pub fn set(motion: Motion) {
    if let Ok(mut current) = MOTION.write() {
        *current = motion;
    }
}

pub fn get() -> Motion {
    MOTION.read().map(|motion| *motion).unwrap_or_default()
}

/// A hover or switch animation's duration in seconds; 0 when animations are off.
pub fn dur(base: f32) -> f32 {
    let motion = get();
    if motion.enabled { base * motion.scale } else { 0.0 }
}

fn progress(on: bool, elapsed: f64, base: f32) -> f32 {
    let motion = get();
    if !motion.enabled || !on {
        return 1.0;
    }
    let length = (base * motion.scale).max(0.001) as f64;
    (elapsed / length).clamp(0.0, 1.0) as f32
}

/// How far (0..1) a page transition that started `elapsed` seconds ago has got.
pub fn view_progress(elapsed: f64, base: f32) -> f32 {
    progress(get().views, elapsed, base)
}

/// How far (0..1) a dialog or notice animation has got.
pub fn dialog_progress(elapsed: f64, base: f32) -> f32 {
    progress(get().dialogs, elapsed, base)
}
