//! One font set for the whole window.
//!
//! `Context::set_fonts` replaces every font, so the parts can't each call it. Each
//! part hands its definitions to [`set_part`] instead; the parts' font data and
//! named families are merged, and the primary part (the System Monitor, whose font
//! settings the user picks) decides the plain Proportional and Monospace families.

use std::collections::BTreeMap;
use std::sync::Mutex;

use eframe::egui::{self, FontDefinitions, FontFamily};

/// The part whose Proportional and Monospace families win.
pub const PRIMARY: &str = "monitor";

static PARTS: Mutex<BTreeMap<String, FontDefinitions>> = Mutex::new(BTreeMap::new());

/// Stores one part's fonts and installs the merged set.
pub fn set_part(ctx: &egui::Context, part: &str, definitions: FontDefinitions) {
    let merged = {
        let mut parts = PARTS.lock().unwrap_or_else(|poison| poison.into_inner());
        parts.insert(part.to_owned(), definitions);
        merge(&parts)
    };
    ctx.set_fonts(merged);
}

fn merge(parts: &BTreeMap<String, FontDefinitions>) -> FontDefinitions {
    let mut merged = FontDefinitions::default();
    // Primary last, so its data and families win any shared name.
    let order = parts
        .iter()
        .filter(|(name, _)| name.as_str() != PRIMARY)
        .chain(parts.iter().filter(|(name, _)| name.as_str() == PRIMARY));
    for (name, part) in order {
        for (key, data) in &part.font_data {
            merged.font_data.insert(key.clone(), data.clone());
        }
        for (family, chain) in &part.families {
            let plain = matches!(family, FontFamily::Proportional | FontFamily::Monospace);
            if plain && name != PRIMARY && parts.contains_key(PRIMARY) {
                continue;
            }
            merged.families.insert(family.clone(), chain.clone());
        }
    }
    merged
}