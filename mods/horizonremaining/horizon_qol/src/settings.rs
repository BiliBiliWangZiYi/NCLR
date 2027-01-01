//! Mod configuration registered with Horizon's Settings UI (`Options > Mods`).
//!
//! Because `setting_bool` / `setting_choice` / `setting_f64` are client-only on `Host`,
//! this server-side mod reads raw stored values via `Host::setting(MOD_ID, key)` and parses
//! them safely with fallback to defaults.

use mod_api::{Registrar, ServerHost, SettingSpec};

#[derive(Clone, Debug)]
pub struct BuiltSettingSpec { pub spec: SettingSpec, pub category: Option<String> }

/// Mod identifier matching `horizon-mod.toml`.
pub const MOD_ID: &str = "horizon_qol";

pub const KEY_TREE_FELLING_ENABLED: &str = "tree_felling.enabled";
pub const KEY_SNEAK_MODE: &str = "tree_felling.sneak_mode";
pub const KEY_REQUIRE_AXE: &str = "tree_felling.require_axe";
pub const KEY_REQUIRE_LEAVES: &str = "tree_felling.require_leaves";
pub const KEY_MAX_LOGS: &str = "tree_felling.max_logs";
pub const KEY_MERGE_DROPS: &str = "tree_felling.merge_drops";

pub const KEY_LEAF_DECAY_ENABLED: &str = "leaf_decay.enabled";
pub const KEY_DECAY_DELAY_TICKS: &str = "leaf_decay.delay_ticks";
pub const KEY_DECAY_BLOCKS_PER_TICK: &str = "leaf_decay.blocks_per_tick";
pub const KEY_DECAY_RADIUS: &str = "leaf_decay.radius";

pub const KEY_VEIN_MINING_ENABLED: &str = "vein_mining.enabled";
pub const KEY_VEIN_MINING_MERGE_DROPS: &str = "vein_mining.merge_drops";
pub const KEY_VEIN_MINING_MATCH_ORE_SUFFIX: &str = "vein_mining.match_ore_suffix";

pub const KEY_ORE_VEINS_ENABLED: &str = "ore_veins.enabled";
pub const KEY_ORE_VEINS_RICHNESS: &str = "ore_veins.richness";
pub const KEY_ORE_VEINS_THIN_BLOBS: &str = "ore_veins.thin_blobs";
pub const KEY_ORE_VEINS_INTERTWINE: &str = "ore_veins.intertwine_ores";
pub const KEY_ORE_VEINS_MAX_Y_DRIFT: &str = "ore_veins.max_y_drift";
pub const KEY_ORE_VEINS_AIR_EXPOSURE_DISCARD: &str = "ore_veins.air_exposure_discard";
pub const KEY_ORE_VEINS_MATCH_ORE_SUFFIX: &str = "ore_veins.match_ore_suffix";

pub const SNEAK_MODE_OPTIONS: [&str; 3] = [
    "horizon_qol.setting.tree_felling.sneak_mode.invert",
    "horizon_qol.setting.tree_felling.sneak_mode.require",
    "horizon_qol.setting.tree_felling.sneak_mode.always",
];

pub const DEFAULT_TREE_FELLING_ENABLED: bool = true;
pub const DEFAULT_SNEAK_MODE: SneakMode = SneakMode::Always;
pub const DEFAULT_REQUIRE_AXE: bool = true;
pub const DEFAULT_REQUIRE_LEAVES: bool = true;
pub const DEFAULT_MAX_LOGS: f64 = 128.0;
pub const DEFAULT_MERGE_DROPS: bool = true;

pub const DEFAULT_LEAF_DECAY_ENABLED: bool = true;
pub const DEFAULT_DECAY_DELAY_TICKS: f64 = 10.0;
pub const DEFAULT_DECAY_BLOCKS_PER_TICK: f64 = 6.0;
pub const DEFAULT_DECAY_RADIUS: f64 = 7.0;

pub const DEFAULT_VEIN_MINING_ENABLED: bool = true;
pub const DEFAULT_VEIN_MINING_MERGE_DROPS: bool = true;
pub const DEFAULT_VEIN_MINING_MATCH_ORE_SUFFIX: bool = true;

pub const DEFAULT_ORE_VEINS_ENABLED: bool = true;
pub const DEFAULT_ORE_VEINS_RICHNESS: f64 = 1.75;
pub const DEFAULT_ORE_VEINS_THIN_BLOBS: bool = true;
pub const DEFAULT_ORE_VEINS_INTERTWINE: bool = true;
pub const DEFAULT_ORE_VEINS_MAX_Y_DRIFT: f64 = 4.0;
pub const DEFAULT_ORE_VEINS_AIR_EXPOSURE_DISCARD: f64 = 0.5;
pub const DEFAULT_ORE_VEINS_MATCH_ORE_SUFFIX: bool = true;

/// Controls how Sneak interacts with tree felling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SneakMode {
    /// Fell trees normally; hold Sneak to chop a single log.
    Invert = 0,
    /// Chop single logs normally; hold Sneak to fell the whole tree.
    Require = 1,
    /// Always fell trees regardless of Sneak state.
    Always = 2,
}

impl SneakMode {
    pub fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Invert),
            1 => Some(Self::Require),
            2 => Some(Self::Always),
            _ => None,
        }
    }

    pub fn parse_stored(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if let Ok(index) = trimmed.parse::<usize>() {
            return Self::from_index(index);
        }
        match trimmed {
            "invert" | "horizon_qol.setting.tree_felling.sneak_mode.invert" => Some(Self::Invert),
            "require" | "horizon_qol.setting.tree_felling.sneak_mode.require" => {
                Some(Self::Require)
            }
            "always" | "horizon_qol.setting.tree_felling.sneak_mode.always" => Some(Self::Always),
            _ => None,
        }
    }
}

/// Snapshot of runtime settings read from the host.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RuntimeSettings {
    pub tree_felling_enabled: bool,
    pub sneak_mode: SneakMode,
    pub require_axe: bool,
    pub require_leaves: bool,
    pub max_logs: usize,
    pub merge_drops: bool,
    pub fast_leaf_decay_enabled: bool,
    pub decay_delay_ticks: i64,
    pub decay_blocks_per_tick: usize,
    pub decay_radius: i32,
    pub vein_mining_enabled: bool,
    pub vein_mining_merge_drops: bool,
    pub vein_mining_match_ore_suffix: bool,
    pub ore_veins_enabled: bool,
    pub ore_veins_richness: f64,
    pub ore_veins_thin_blobs: bool,
    pub ore_veins_intertwine_ores: bool,
    pub ore_veins_max_y_drift: i32,
    pub ore_veins_air_exposure_discard: f64,
    pub ore_veins_match_ore_suffix: bool,
}

impl Default for RuntimeSettings {
    fn default() -> Self {
        Self {
            tree_felling_enabled: DEFAULT_TREE_FELLING_ENABLED,
            sneak_mode: DEFAULT_SNEAK_MODE,
            require_axe: DEFAULT_REQUIRE_AXE,
            require_leaves: DEFAULT_REQUIRE_LEAVES,
            max_logs: DEFAULT_MAX_LOGS as usize,
            merge_drops: DEFAULT_MERGE_DROPS,
            fast_leaf_decay_enabled: DEFAULT_LEAF_DECAY_ENABLED,
            decay_delay_ticks: DEFAULT_DECAY_DELAY_TICKS as i64,
            decay_blocks_per_tick: DEFAULT_DECAY_BLOCKS_PER_TICK as usize,
            decay_radius: DEFAULT_DECAY_RADIUS as i32,
            vein_mining_enabled: DEFAULT_VEIN_MINING_ENABLED,
            vein_mining_merge_drops: DEFAULT_VEIN_MINING_MERGE_DROPS,
            vein_mining_match_ore_suffix: DEFAULT_VEIN_MINING_MATCH_ORE_SUFFIX,
            ore_veins_enabled: DEFAULT_ORE_VEINS_ENABLED,
            ore_veins_richness: DEFAULT_ORE_VEINS_RICHNESS,
            ore_veins_thin_blobs: DEFAULT_ORE_VEINS_THIN_BLOBS,
            ore_veins_intertwine_ores: DEFAULT_ORE_VEINS_INTERTWINE,
            ore_veins_max_y_drift: DEFAULT_ORE_VEINS_MAX_Y_DRIFT as i32,
            ore_veins_air_exposure_discard: DEFAULT_ORE_VEINS_AIR_EXPOSURE_DISCARD,
            ore_veins_match_ore_suffix: DEFAULT_ORE_VEINS_MATCH_ORE_SUFFIX,
        }
    }
}

impl RuntimeSettings {
    /// Reads all mod settings from `host`, falling back to defaults for missing or invalid values.
    pub fn read(host: &dyn ServerHost) -> Self {
        Self {
            tree_felling_enabled: read_bool(
                host,
                KEY_TREE_FELLING_ENABLED,
                DEFAULT_TREE_FELLING_ENABLED,
            ),
            sneak_mode: host
                .setting(MOD_ID, KEY_SNEAK_MODE)
                .and_then(|raw| SneakMode::parse_stored(&raw))
                .unwrap_or(DEFAULT_SNEAK_MODE),
            require_axe: read_bool(host, KEY_REQUIRE_AXE, DEFAULT_REQUIRE_AXE),
            require_leaves: read_bool(host, KEY_REQUIRE_LEAVES, DEFAULT_REQUIRE_LEAVES),
            max_logs: read_f64_clamped(host, KEY_MAX_LOGS, 8.0, 256.0, DEFAULT_MAX_LOGS).round()
                as usize,
            merge_drops: read_bool(host, KEY_MERGE_DROPS, DEFAULT_MERGE_DROPS),
            fast_leaf_decay_enabled: read_bool(
                host,
                KEY_LEAF_DECAY_ENABLED,
                DEFAULT_LEAF_DECAY_ENABLED,
            ),
            decay_delay_ticks: read_f64_clamped(
                host,
                KEY_DECAY_DELAY_TICKS,
                2.0,
                40.0,
                DEFAULT_DECAY_DELAY_TICKS,
            )
            .round() as i64,
            decay_blocks_per_tick: read_f64_clamped(
                host,
                KEY_DECAY_BLOCKS_PER_TICK,
                1.0,
                32.0,
                DEFAULT_DECAY_BLOCKS_PER_TICK,
            )
            .round() as usize,
            decay_radius: read_f64_clamped(host, KEY_DECAY_RADIUS, 3.0, 12.0, DEFAULT_DECAY_RADIUS)
                .round() as i32,
            vein_mining_enabled: read_bool(
                host,
                KEY_VEIN_MINING_ENABLED,
                DEFAULT_VEIN_MINING_ENABLED,
            ),
            vein_mining_merge_drops: read_bool(
                host,
                KEY_VEIN_MINING_MERGE_DROPS,
                DEFAULT_VEIN_MINING_MERGE_DROPS,
            ),
            vein_mining_match_ore_suffix: read_bool(
                host,
                KEY_VEIN_MINING_MATCH_ORE_SUFFIX,
                DEFAULT_VEIN_MINING_MATCH_ORE_SUFFIX,
            ),
            ore_veins_enabled: read_bool(host, KEY_ORE_VEINS_ENABLED, DEFAULT_ORE_VEINS_ENABLED),
            ore_veins_richness: read_f64_clamped(
                host,
                KEY_ORE_VEINS_RICHNESS,
                1.0,
                3.0,
                DEFAULT_ORE_VEINS_RICHNESS,
            ),
            ore_veins_thin_blobs: read_bool(
                host,
                KEY_ORE_VEINS_THIN_BLOBS,
                DEFAULT_ORE_VEINS_THIN_BLOBS,
            ),
            ore_veins_intertwine_ores: read_bool(
                host,
                KEY_ORE_VEINS_INTERTWINE,
                DEFAULT_ORE_VEINS_INTERTWINE,
            ),
            ore_veins_max_y_drift: read_f64_clamped(
                host,
                KEY_ORE_VEINS_MAX_Y_DRIFT,
                1.0,
                12.0,
                DEFAULT_ORE_VEINS_MAX_Y_DRIFT,
            )
            .round() as i32,
            ore_veins_air_exposure_discard: read_f64_clamped(
                host,
                KEY_ORE_VEINS_AIR_EXPOSURE_DISCARD,
                0.0,
                1.0,
                DEFAULT_ORE_VEINS_AIR_EXPOSURE_DISCARD,
            ),
            ore_veins_match_ore_suffix: read_bool(
                host,
                KEY_ORE_VEINS_MATCH_ORE_SUFFIX,
                DEFAULT_ORE_VEINS_MATCH_ORE_SUFFIX,
            ),
        }
    }
}

fn read_bool(host: &dyn ServerHost, key: &str, default: bool) -> bool {
    host.setting(MOD_ID, key)
        .and_then(|raw| match raw.trim() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        })
        .unwrap_or(default)
}

fn read_f64_clamped(host: &dyn ServerHost, key: &str, min: f64, max: f64, default: f64) -> f64 {
    host.setting(MOD_ID, key)
        .and_then(|raw| raw.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value >= min && *value <= max)
        .unwrap_or(default)
}

/// Builds every setting spec exposed in Horizon's mod settings screen.
pub fn build_setting_specs() -> Vec<BuiltSettingSpec> {
    let mut out = Vec::new();
    let mut add = |key: &str, spec: SettingSpec, category: &str| {
        out.push(BuiltSettingSpec { spec, category: Some(category.to_string()) });
        let _ = key;
    };
    add(KEY_TREE_FELLING_ENABLED, SettingSpec::toggle(KEY_TREE_FELLING_ENABLED, "Tree felling", DEFAULT_TREE_FELLING_ENABLED), "tree_felling");
    add(KEY_SNEAK_MODE, SettingSpec::choice(KEY_SNEAK_MODE, "Sneak mode", SNEAK_MODE_OPTIONS, DEFAULT_SNEAK_MODE as usize), "tree_felling");
    add(KEY_REQUIRE_AXE, SettingSpec::toggle(KEY_REQUIRE_AXE, "Require axe", DEFAULT_REQUIRE_AXE), "tree_felling");
    add(KEY_REQUIRE_LEAVES, SettingSpec::toggle(KEY_REQUIRE_LEAVES, "Require leaves", DEFAULT_REQUIRE_LEAVES), "tree_felling");
    add(KEY_MAX_LOGS, SettingSpec::range(KEY_MAX_LOGS, "Max logs", 8.0, 256.0, 8.0, DEFAULT_MAX_LOGS), "tree_felling");
    add(KEY_MERGE_DROPS, SettingSpec::toggle(KEY_MERGE_DROPS, "Merge drops", DEFAULT_MERGE_DROPS), "tree_felling");
    add(KEY_LEAF_DECAY_ENABLED, SettingSpec::toggle(KEY_LEAF_DECAY_ENABLED, "Fast leaf decay", DEFAULT_LEAF_DECAY_ENABLED), "leaf_decay");
    add(KEY_DECAY_DELAY_TICKS, SettingSpec::range(KEY_DECAY_DELAY_TICKS, "Delay ticks", 2.0, 40.0, 2.0, DEFAULT_DECAY_DELAY_TICKS), "leaf_decay");
    add(KEY_DECAY_BLOCKS_PER_TICK, SettingSpec::range(KEY_DECAY_BLOCKS_PER_TICK, "Blocks per tick", 1.0, 32.0, 1.0, DEFAULT_DECAY_BLOCKS_PER_TICK), "leaf_decay");
    add(KEY_DECAY_RADIUS, SettingSpec::range(KEY_DECAY_RADIUS, "Radius", 3.0, 12.0, 1.0, DEFAULT_DECAY_RADIUS), "leaf_decay");
    add(KEY_VEIN_MINING_ENABLED, SettingSpec::toggle(KEY_VEIN_MINING_ENABLED, "Vein mining", DEFAULT_VEIN_MINING_ENABLED), "vein_mining");
    add(KEY_VEIN_MINING_MERGE_DROPS, SettingSpec::toggle(KEY_VEIN_MINING_MERGE_DROPS, "Merge vein drops", DEFAULT_VEIN_MINING_MERGE_DROPS), "vein_mining");
    add(KEY_VEIN_MINING_MATCH_ORE_SUFFIX, SettingSpec::toggle(KEY_VEIN_MINING_MATCH_ORE_SUFFIX, "Match ore suffix", DEFAULT_VEIN_MINING_MATCH_ORE_SUFFIX), "vein_mining");
    add(KEY_ORE_VEINS_ENABLED, SettingSpec::toggle(KEY_ORE_VEINS_ENABLED, "Ore veins", DEFAULT_ORE_VEINS_ENABLED), "ore_veins");
    add(KEY_ORE_VEINS_RICHNESS, SettingSpec::range(KEY_ORE_VEINS_RICHNESS, "Richness", 1.0, 3.0, 0.25, DEFAULT_ORE_VEINS_RICHNESS), "ore_veins");
    add(KEY_ORE_VEINS_THIN_BLOBS, SettingSpec::toggle(KEY_ORE_VEINS_THIN_BLOBS, "Thin blobs", DEFAULT_ORE_VEINS_THIN_BLOBS), "ore_veins");
    add(KEY_ORE_VEINS_INTERTWINE, SettingSpec::toggle(KEY_ORE_VEINS_INTERTWINE, "Intertwine ores", DEFAULT_ORE_VEINS_INTERTWINE), "ore_veins");
    add(KEY_ORE_VEINS_MAX_Y_DRIFT, SettingSpec::range(KEY_ORE_VEINS_MAX_Y_DRIFT, "Max Y drift", 1.0, 12.0, 1.0, DEFAULT_ORE_VEINS_MAX_Y_DRIFT), "ore_veins");
    add(KEY_ORE_VEINS_AIR_EXPOSURE_DISCARD, SettingSpec::range(KEY_ORE_VEINS_AIR_EXPOSURE_DISCARD, "Air exposure discard", 0.0, 1.0, 0.1, DEFAULT_ORE_VEINS_AIR_EXPOSURE_DISCARD), "ore_veins");
    add(KEY_ORE_VEINS_MATCH_ORE_SUFFIX, SettingSpec::toggle(KEY_ORE_VEINS_MATCH_ORE_SUFFIX, "Match ore suffix", DEFAULT_ORE_VEINS_MATCH_ORE_SUFFIX), "ore_veins");
    out
}

/// Registers all mod settings with Horizon's `Registrar`.
///
/// Errors are skipped and never panic so the rest of the mod still loads.
pub fn register_settings(registrar: &mut dyn Registrar) {
    for built in build_setting_specs() {
        let key = built.spec.key.clone();
        if let Err(error) = registrar.register_setting(built.spec) {
            eprintln!("{MOD_ID}: setting `{key}` not registered: {error}");
            continue;
        }
        if let Some(category) = built.category
            && let Err(error) = registrar.categorize_setting(&key, &category)
        {
            eprintln!("{MOD_ID}: setting `{key}` not categorized: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_setting_specs_are_valid() {
        let specs = build_setting_specs();
        assert_eq!(specs.len(), 20);
        for built in specs {
            built
                .spec
                .check()
                .unwrap_or_else(|e| panic!("invalid setting `{}`: {e:?}", built.spec.key));
        }
    }

    #[test]
    fn parses_sneak_mode_variants() {
        assert_eq!(SneakMode::parse_stored("0"), Some(SneakMode::Invert));
        assert_eq!(SneakMode::parse_stored("1"), Some(SneakMode::Require));
        assert_eq!(SneakMode::parse_stored("2"), Some(SneakMode::Always));
        assert_eq!(SneakMode::parse_stored("invert"), Some(SneakMode::Invert));
        assert_eq!(SneakMode::parse_stored("require"), Some(SneakMode::Require));
        assert_eq!(SneakMode::parse_stored("always"), Some(SneakMode::Always));
        assert_eq!(
            SneakMode::parse_stored("horizon_qol.setting.tree_felling.sneak_mode.require"),
            Some(SneakMode::Require)
        );
        assert_eq!(SneakMode::parse_stored("invalid"), None);
    }

    #[test]
    fn default_runtime_settings_match_specs() {
        let defaults = RuntimeSettings::default();
        assert!(defaults.tree_felling_enabled);
        assert_eq!(defaults.sneak_mode, SneakMode::Always);
        assert!(defaults.require_axe);
        assert!(defaults.require_leaves);
        assert_eq!(defaults.max_logs, 128);
        assert!(defaults.merge_drops);
        assert!(defaults.fast_leaf_decay_enabled);
        assert_eq!(defaults.decay_delay_ticks, 10);
        assert_eq!(defaults.decay_blocks_per_tick, 6);
        assert_eq!(defaults.decay_radius, 7);
        assert!(defaults.vein_mining_enabled);
        assert!(defaults.vein_mining_merge_drops);
        assert!(defaults.vein_mining_match_ore_suffix);
        assert!(defaults.ore_veins_enabled);
        assert!((defaults.ore_veins_richness - 1.75).abs() < f64::EPSILON);
        assert!(defaults.ore_veins_thin_blobs);
        assert!(defaults.ore_veins_intertwine_ores);
        assert_eq!(defaults.ore_veins_max_y_drift, 4);
        assert!((defaults.ore_veins_air_exposure_discard - 0.5).abs() < f64::EPSILON);
        assert!(defaults.ore_veins_match_ore_suffix);

        let specs = build_setting_specs();
        let sneak_spec = specs
            .iter()
            .find(|built| built.spec.key == KEY_SNEAK_MODE)
            .expect("sneak_mode setting spec should exist");
        match &sneak_spec.spec.kind {
            mod_api::SettingKind::Choice { options, default } => {
                assert_eq!(*default, SneakMode::Always as usize);
                assert_eq!(
                    options[*default],
                    "horizon_qol.setting.tree_felling.sneak_mode.always"
                );
            }
            other => panic!("expected Choice spec for `{KEY_SNEAK_MODE}`, got {other:?}"),
        }
    }
}
