//! Polytone `block_modifiers` extensions not built into Horizon:
//! - `sound_type` (preset names or custom `{ volume, pitch, break_sound, step_sound, place_sound, hit_sound, fall_sound }`)
//! - `map_color` (numeric ID `0..=61`, standard color-name aliases, or `#RRGGBB` matched at runtime
//!   against the game's own `MAP_COLORS` palette — no hardcoded Mojang RGB tables are shipped here).

use crate::json::Json;
use crate::target::{Targets, implicit_id, is_ignored, normalize_id};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

/// A block sound override compatible with `mod_api::BlockSoundType`.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundOverride {
    pub volume: f32,
    pub pitch: f32,
    pub break_sound: Arc<str>,
    pub step: Arc<str>,
    pub place: Arc<str>,
    pub hit: Arc<str>,
    pub fall: Arc<str>,
}

/// A parsed `map_color` override, resolved either directly to an ID or lazily against the
/// game's runtime `MAP_COLORS` palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapColorSpec {
    Id(u8),
    Rgb(u32),
}

impl MapColorSpec {
    fn resolve(self, palette_rgb: &[u32]) -> Option<u8> {
        match self {
            Self::Id(id) => (usize::from(id) < palette_rgb.len()).then_some(id),
            Self::Rgb(rgb) => nearest_palette_id(rgb, palette_rgb),
        }
    }
}

#[derive(Clone, Debug)]
struct SoundRule {
    priority: i32,
    targets: Targets,
    sound: SoundOverride,
}

#[derive(Clone, Debug)]
struct MapColorRule {
    priority: i32,
    targets: Targets,
    spec: MapColorSpec,
}

/// Active resource-pack block modifiers, swapped atomically on every pack reload.
#[derive(Clone, Debug, Default)]
pub struct BlockModifierTable {
    sound_rules: Vec<SoundRule>,
    map_color_rules: Vec<MapColorRule>,
    sound_cache: HashMap<String, Option<SoundOverride>>,
    map_color_cache: HashMap<String, Option<u8>>,
}

static ACTIVE: LazyLock<RwLock<BlockModifierTable>> =
    LazyLock::new(|| RwLock::new(BlockModifierTable::default()));

/// Replaces the globally active block modifier table (called on pack compose/reload).
pub fn set_active(table: BlockModifierTable) {
    if let Ok(mut guard) = ACTIVE.write() {
        *guard = table;
    }
}

/// Looks up a block's overridden sound type, if any active Polytone modifier sets it.
pub fn lookup_sound(block_id: &str) -> Option<SoundOverride> {
    if let Ok(guard) = ACTIVE.read() {
        if guard.sound_rules.is_empty() {
            return None;
        }
        if let Some(cached) = guard.sound_cache.get(block_id) {
            return cached.clone();
        }
    }
    let normalized = normalize_id(block_id);
    if let Ok(mut guard) = ACTIVE.write() {
        if let Some(cached) = guard.sound_cache.get(&normalized) {
            return cached.clone();
        }
        let resolved = guard
            .sound_rules
            .iter()
            .rev()
            .find(|rule| rule.targets.matches(&normalized))
            .map(|rule| rule.sound.clone());
        guard.sound_cache.insert(normalized, resolved.clone());
        return resolved;
    }
    None
}

/// Looks up a block's overridden `MapColor` ID using the game's runtime `palette_rgb`.
pub fn lookup_map_color(block_id: &str, palette_rgb: &[u32]) -> Option<u8> {
    if let Ok(guard) = ACTIVE.read() {
        if guard.map_color_rules.is_empty() {
            return None;
        }
        if let Some(&cached) = guard.map_color_cache.get(block_id) {
            return cached;
        }
    }
    let normalized = normalize_id(block_id);
    if let Ok(mut guard) = ACTIVE.write() {
        if let Some(&cached) = guard.map_color_cache.get(&normalized) {
            return cached;
        }
        let resolved = guard
            .map_color_rules
            .iter()
            .rev()
            .find(|rule| rule.targets.matches(&normalized))
            .and_then(|rule| rule.spec.resolve(palette_rgb));
        guard.map_color_cache.insert(normalized, resolved);
        return resolved;
    }
    None
}

impl BlockModifierTable {
    /// Parses all `assets/<ns>/polytone/block_modifiers/**.json` entries into a sorted table.
    pub fn from_entries<'a>(entries: impl IntoIterator<Item = (&'a str, &'a Json)>) -> Self {
        let mut sound_rules = Vec::new();
        let mut map_color_rules = Vec::new();

        for (relative, json) in entries {
            if is_ignored(json) {
                continue;
            }
            let implicit = implicit_id(relative, "block_modifiers");
            let targets = Targets::parse(json.get("targets"), implicit.as_deref());
            if targets.is_empty() {
                continue;
            }
            let priority = json
                .get("priority")
                .and_then(Json::as_i64)
                .and_then(|v| i32::try_from(v).ok())
                .unwrap_or(0);

            if let Some(st) = json.get("sound_type").and_then(parse_sound_type) {
                sound_rules.push(SoundRule {
                    priority,
                    targets: targets.clone(),
                    sound: st,
                });
            }
            if let Some(mc) = json.get("map_color").and_then(parse_map_color) {
                map_color_rules.push(MapColorRule {
                    priority,
                    targets,
                    spec: mc,
                });
            }
        }

        // Stable sort ascending by priority so `.rev().find(...)` picks highest priority
        // (and later load order on ties).
        sound_rules.sort_by_key(|r| r.priority);
        map_color_rules.sort_by_key(|r| r.priority);

        Self {
            sound_rules,
            map_color_rules,
            sound_cache: HashMap::new(),
            map_color_cache: HashMap::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.sound_rules.is_empty() && self.map_color_rules.is_empty()
    }

    /// Resolves a block's sound override directly against this table (without touching global state).
    pub fn lookup_sound(&self, block_id: &str) -> Option<SoundOverride> {
        if self.sound_rules.is_empty() {
            return None;
        }
        let normalized = normalize_id(block_id);
        self.sound_rules
            .iter()
            .rev()
            .find(|rule| rule.targets.matches(&normalized))
            .map(|rule| rule.sound.clone())
    }

    /// Resolves a block's `MapColor` ID directly against this table and `palette_rgb`.
    pub fn lookup_map_color(&self, block_id: &str, palette_rgb: &[u32]) -> Option<u8> {
        if self.map_color_rules.is_empty() {
            return None;
        }
        let normalized = normalize_id(block_id);
        self.map_color_rules
            .iter()
            .rev()
            .find(|rule| rule.targets.matches(&normalized))
            .and_then(|rule| rule.spec.resolve(palette_rgb))
    }
}

fn parse_sound_type(val: &Json) -> Option<SoundOverride> {
    match val {
        Json::String(preset) => preset_sound_type(preset),
        Json::Object(_) => {
            let base = val
                .get("base")
                .and_then(Json::as_str)
                .and_then(preset_sound_type)
                .unwrap_or_else(|| group_sound("stone", 1.0, 1.0));
            let volume = val
                .get("volume")
                .and_then(Json::as_f64)
                .map_or(base.volume, |v| (v as f32).max(0.0));
            let pitch = val
                .get("pitch")
                .and_then(Json::as_f64)
                .map_or(base.pitch, |v| (v as f32).max(0.0));
            let event = |keys: &[&str], fallback: Arc<str>| -> Arc<str> {
                for key in keys {
                    if let Some(s) = val.get(key).and_then(Json::as_str) {
                        let norm = normalize_id(s);
                        if !norm.is_empty() {
                            return Arc::from(norm);
                        }
                    }
                }
                fallback
            };
            Some(SoundOverride {
                volume,
                pitch,
                break_sound: event(&["break_sound", "break"], base.break_sound),
                step: event(&["step_sound", "step"], base.step),
                place: event(&["place_sound", "place"], base.place),
                hit: event(&["hit_sound", "hit"], base.hit),
                fall: event(&["fall_sound", "fall"], base.fall),
            })
        }
        _ => None,
    }
}

fn group_sound(group: &str, volume: f32, pitch: f32) -> SoundOverride {
    SoundOverride {
        volume,
        pitch,
        break_sound: Arc::from(format!("minecraft:block.{group}.break")),
        step: Arc::from(format!("minecraft:block.{group}.step")),
        place: Arc::from(format!("minecraft:block.{group}.place")),
        hit: Arc::from(format!("minecraft:block.{group}.hit")),
        fall: Arc::from(format!("minecraft:block.{group}.fall")),
    }
}

fn preset_sound_type(name: &str) -> Option<SoundOverride> {
    let raw = name.trim();
    if raw.is_empty() {
        return None;
    }
    let key = raw
        .strip_prefix("minecraft:")
        .unwrap_or(raw)
        .to_ascii_lowercase();
    if key == "empty" {
        return Some(SoundOverride {
            volume: 0.0,
            pitch: 1.0,
            break_sound: Arc::from("minecraft:intentionally_empty"),
            step: Arc::from("minecraft:intentionally_empty"),
            place: Arc::from("minecraft:intentionally_empty"),
            hit: Arc::from("minecraft:intentionally_empty"),
            fall: Arc::from("minecraft:intentionally_empty"),
        });
    }
    // Validate identifier characters and normalize common short aliases.
    if !key
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return None;
    }
    let group = match key.as_str() {
        "slime" => "slime_block",
        "honey" => "honey_block",
        "coral" => "coral_block",
        "amethyst" => "amethyst_block",
        "netherite" => "netherite_block",
        "moss_block" => "moss",
        "hard_crop" => "crop",
        "glow_lichen" => "vine",
        other => other,
    };
    Some(group_sound(group, 1.0, 1.0))
}

/// Ordered vanilla `MapColor` slot names (`0..=61`), used only for name -> index resolution;
/// actual RGB values are read from Horizon's runtime `MAP_COLORS` slice.
const MAP_COLOR_NAMES: &[&str] = &[
    "none",
    "grass",
    "sand",
    "wool",
    "fire",
    "ice",
    "metal",
    "plant",
    "snow",
    "clay",
    "dirt",
    "stone",
    "water",
    "wood",
    "quartz",
    "color_orange",
    "color_magenta",
    "color_light_blue",
    "color_yellow",
    "color_light_green",
    "color_pink",
    "color_gray",
    "color_light_gray",
    "color_cyan",
    "color_purple",
    "color_blue",
    "color_brown",
    "color_green",
    "color_red",
    "color_black",
    "gold",
    "diamond",
    "lapis",
    "emerald",
    "podzol",
    "nether",
    "terracotta_white",
    "terracotta_orange",
    "terracotta_magenta",
    "terracotta_light_blue",
    "terracotta_yellow",
    "terracotta_light_green",
    "terracotta_pink",
    "terracotta_gray",
    "terracotta_light_gray",
    "terracotta_cyan",
    "terracotta_purple",
    "terracotta_blue",
    "terracotta_brown",
    "terracotta_green",
    "terracotta_red",
    "terracotta_black",
    "crimson_nylium",
    "crimson_stem",
    "crimson_hyphae",
    "warped_nylium",
    "warped_stem",
    "warped_hyphae",
    "warped_wart_block",
    "deepslate",
    "raw_iron",
    "glow_lichen",
];

fn parse_map_color(val: &Json) -> Option<MapColorSpec> {
    match val {
        Json::Number(n) => {
            let id = *n as i64;
            (0..=61).contains(&id).then_some(MapColorSpec::Id(id as u8))
        }
        Json::String(s) => {
            let trimmed = s.trim();
            if let Some(hex) = trimmed
                .strip_prefix('#')
                .or_else(|| trimmed.strip_prefix("0x"))
                .or_else(|| trimmed.strip_prefix("0X"))
                && let Ok(rgb) = u32::from_str_radix(hex, 16)
            {
                return Some(MapColorSpec::Rgb(rgb & 0xFF_FFFF));
            }
            if let Ok(num) = trimmed.parse::<u8>()
                && num <= 61
            {
                return Some(MapColorSpec::Id(num));
            }
            let lower = trimmed
                .strip_prefix("minecraft:")
                .unwrap_or(trimmed)
                .to_ascii_lowercase();
            MAP_COLOR_NAMES
                .iter()
                .position(|&name| {
                    name == lower || name.strip_prefix("color_") == Some(lower.as_str())
                })
                .map(|idx| MapColorSpec::Id(idx as u8))
        }
        _ => None,
    }
}

fn nearest_palette_id(rgb: u32, palette_rgb: &[u32]) -> Option<u8> {
    if palette_rgb.len() <= 1 {
        return None;
    }
    let r = ((rgb >> 16) & 0xFF) as i32;
    let g = ((rgb >> 8) & 0xFF) as i32;
    let b = (rgb & 0xFF) as i32;
    // Skip slot 0 ("none" / transparent) when matching an opaque hex color.
    palette_rgb
        .iter()
        .enumerate()
        .skip(1)
        .min_by_key(|&(_, &c)| {
            let dr = r - ((c >> 16) & 0xFF) as i32;
            let dg = g - ((c >> 8) & 0xFF) as i32;
            let db = b - (c & 0xFF) as i32;
            dr * dr + dg * dg + db * db
        })
        .and_then(|(idx, _)| u8::try_from(idx).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_sound_type_and_map_color_by_priority() {
        let low = Json::parse(
            r#"{"targets":["minecraft:stone"],"priority":1,"sound_type":"wood","map_color":"color_red"}"#,
        )
        .unwrap();
        let high = Json::parse(
            r##"{"targets":["minecraft:stone"],"priority":10,"sound_type":{"base":"amethyst","pitch":1.2},"map_color":"#11CCAA"}"##,
        )
        .unwrap();
        let table = BlockModifierTable::from_entries([
            ("assets/p/polytone/block_modifiers/a.json", &low),
            ("assets/p/polytone/block_modifiers/b.json", &high),
        ]);
        let snd = table.lookup_sound("minecraft:stone").unwrap();
        assert_eq!(snd.break_sound.as_ref(), "minecraft:block.amethyst_block.break");
        assert!((snd.pitch - 1.2).abs() < 1e-6);

        // Synthetic test palette: slot 0 = none, slot 1 = red, slot 2 = teal.
        let test_palette = [0x000000, 0xCC2222, 0x10C8A8];
        assert_eq!(table.lookup_map_color("minecraft:stone", &test_palette), Some(2));
        assert_eq!(table.lookup_map_color("minecraft:dirt", &test_palette), None);
    }
}
