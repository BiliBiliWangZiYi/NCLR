//! `config/CrosshairAddonsConfig.java`: the options, their defaults and `config/crosshairaddons.json`
//! in WalksyLib's saved format (`PathUtils.ofConfigDir("crosshairaddons")`; the option names are the
//! `saveKey`s). The option screen (`define()`) is in `menu.rs`.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock};

use mod_api::serde_json::{self, Value};

use super::default_icons as icons;
use walksylib::json::Json;
use walksylib::pixel_grid::{PixelGrid, PixelGridAnimation};

pub struct CrosshairAddonsConfig {
    pub mod_enabled: bool,
    pub center_crosshair: bool,
    pub attack_indicator_gap: i32,

    pub environment_blend: bool,
    pub show_in_third_person: bool,

    pub entity_indicator_addon_enabled: bool,
    pub entity_indicator_show_all: bool,
    pub entity_indicator_entity_list: Vec<String>,
    pub entity_indicator_addon: PixelGridAnimation,

    pub elytra_addon_enabled: bool,
    pub elytra_addon: PixelGridAnimation,

    pub rocket_addon_enabled: bool,
    pub rocket_hide_without_elytra: bool,
    pub rocket_addon: PixelGridAnimation,

    pub hitmarker_addon_enabled: bool,
    pub hitmarker_toggle_on_attack: bool,
    pub hitmarker_stop_on_animation_end: bool,
    pub hitmarker_duration: i32,
    pub hitmarker_addon: PixelGridAnimation,

    pub shield_break_addon_enabled: bool,
    pub shield_indicator_enabled: bool,
    pub shield_break_stop_on_animation_end: bool,
    pub shield_break_duration: i32,
    pub shield_break_addon: PixelGridAnimation,
    pub shield_indicator_addon: PixelGridAnimation,

    /// The `expanded` flag of each group, kept so the file saves back as it was read.
    expanded: [bool; 7],
}

const FILE: &str = "config/crosshairaddons.json";

fn icon(d: (&[&[(usize, usize)]], f64, f64, i32)) -> PixelGridAnimation {
    PixelGridAnimation::new(d.0.iter().map(|cells| PixelGrid::from_cells(cells)).collect(), [d.1, d.2], d.3)
}

impl Default for CrosshairAddonsConfig {
    fn default() -> Self {
        CrosshairAddonsConfig {
            mod_enabled: true,
            center_crosshair: false,
            attack_indicator_gap: -2,
            environment_blend: true,
            show_in_third_person: false,
            entity_indicator_addon_enabled: true,
            entity_indicator_show_all: false,
            entity_indicator_entity_list: vec!["player".to_string()],
            entity_indicator_addon: icon(icons::ENTITY_INDICATOR_ADDON),
            elytra_addon_enabled: true,
            elytra_addon: icon(icons::ELYTRA_ADDON),
            rocket_addon_enabled: true,
            rocket_hide_without_elytra: true,
            rocket_addon: icon(icons::ROCKET_ADDON),
            hitmarker_addon_enabled: true,
            hitmarker_toggle_on_attack: false,
            hitmarker_stop_on_animation_end: true,
            hitmarker_duration: 15,
            hitmarker_addon: icon(icons::HITMARKER_ADDON),
            shield_break_addon_enabled: false,
            shield_indicator_enabled: false,
            shield_break_stop_on_animation_end: true,
            shield_break_duration: 15,
            shield_break_addon: icon(icons::SHIELD_BREAK_ADDON),
            shield_indicator_addon: icon(icons::SHIELD_INDICATOR_ADDON),
            expanded: [true; 7],
        }
    }
}

static CONFIG: OnceLock<Mutex<CrosshairAddonsConfig>> = OnceLock::new();

/// The static fields of `CrosshairAddonsConfig`: loaded from the file the first time they are
/// read (written with the defaults when the file is missing).
pub fn get() -> MutexGuard<'static, CrosshairAddonsConfig> {
    CONFIG
        .get_or_init(|| {
            let mut config = CrosshairAddonsConfig::default();
            let path = Path::new(FILE);
            if path.exists() {
                config.load(path);
            } else {
                config.save(path);
            }
            Mutex::new(config)
        })
        .lock()
        .unwrap()
}

const GROUPS: [&str; 7] =
    ["General", "Entity Indicator", "Elytra", "Rocket Duration", "Hitmarker", "Shield Indicator", "Shield Break"];

impl CrosshairAddonsConfig {
    /// WalksyLib's load: every option found under its group takes the saved value; one that is
    /// missing or of another type keeps its default. A file that is not JSON leaves the defaults
    /// and is not overwritten.
    pub fn load(&mut self, path: &Path) {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("[crosshairaddons] could not read {}: {e}", path.display());
                return;
            }
        };
        let root: Value = match serde_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("[crosshairaddons] {} is not valid JSON ({e}); using the defaults", path.display());
                return;
            }
        };
        let groups = root.get("categories").and_then(|c| c.get("General")).and_then(|c| c.get("groups"));
        let Some(groups) = groups else {
            return;
        };
        for (i, name) in GROUPS.iter().enumerate() {
            if let Some(v) = groups.get(*name).and_then(|g| g.get("expanded")).and_then(Value::as_bool) {
                self.expanded[i] = v;
            }
        }
        let opts = |group: &str| groups.get(group).and_then(|g| g.get("options")).cloned().unwrap_or(Value::Null);
        let general = opts("General");
        let b = |o: &Value, k: &str, d: &mut bool| {
            if let Some(v) = o.get(k).and_then(Value::as_bool) {
                *d = v;
            }
        };
        let n = |o: &Value, k: &str, d: &mut i32| {
            if let Some(v) = o.get(k).and_then(Value::as_i64) {
                *d = v as i32;
            }
        };
        let a = |o: &Value, k: &str, d: &mut PixelGridAnimation| {
            if let Some(v) = o.get(k) {
                *d = PixelGridAnimation::from_json(v, d);
            }
        };
        b(&general, "Mod Enabled", &mut self.mod_enabled);
        b(&general, "Center Crosshair", &mut self.center_crosshair);
        n(&general, "Vanilla Attack Indicator Gap", &mut self.attack_indicator_gap);
        b(&general, "Environment Blend", &mut self.environment_blend);
        b(&general, "Show In Third Person", &mut self.show_in_third_person);

        let o = opts("Entity Indicator");
        b(&o, "Entity Indicator Addon Enabled", &mut self.entity_indicator_addon_enabled);
        b(&o, "Entity Indicator Show All Entities", &mut self.entity_indicator_show_all);
        if let Some(list) = o.get("Entity Indicator Entity List").and_then(Value::as_array) {
            self.entity_indicator_entity_list =
                list.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
        }
        a(&o, "Entity Indicator Addon Icon", &mut self.entity_indicator_addon);

        let o = opts("Elytra");
        b(&o, "Elytra Addon Enabled", &mut self.elytra_addon_enabled);
        a(&o, "Elytra Addon Icon", &mut self.elytra_addon);

        let o = opts("Rocket Duration");
        b(&o, "Rocket Addon Enabled", &mut self.rocket_addon_enabled);
        b(&o, "Rocket Hide Without Elytra", &mut self.rocket_hide_without_elytra);
        a(&o, "Rocket Addon Icon", &mut self.rocket_addon);

        let o = opts("Hitmarker");
        b(&o, "Hitmarker Addon Enabled", &mut self.hitmarker_addon_enabled);
        b(&o, "Toggle Hitmarker On Attack", &mut self.hitmarker_toggle_on_attack);
        b(&o, "Hitmarker Stop On Animation End", &mut self.hitmarker_stop_on_animation_end);
        n(&o, "Hitmarker Duration", &mut self.hitmarker_duration);
        a(&o, "Hitmarker Addon Icon", &mut self.hitmarker_addon);

        let o = opts("Shield Indicator");
        b(&o, "Shield Indicator Addon Enabled", &mut self.shield_indicator_enabled);
        a(&o, "Shield Indicator Addon Icon", &mut self.shield_indicator_addon);

        let o = opts("Shield Break");
        b(&o, "Shield Break Addon Enabled", &mut self.shield_break_addon_enabled);
        b(&o, "Shield Break Stop On Animation End", &mut self.shield_break_stop_on_animation_end);
        n(&o, "Shield Break Duration", &mut self.shield_break_duration);
        a(&o, "Shield Break Addon Icon", &mut self.shield_break_addon);
    }

    /// The file's text, in the order and layout WalksyLib writes it.
    pub fn to_text(&self) -> String {
        let group = |i: usize, options: Vec<(&str, Json)>| {
            (
                GROUPS[i].to_string(),
                Json::Obj(vec![
                    ("expanded".into(), Json::Bool(self.expanded[i])),
                    ("options".into(), Json::Obj(options.into_iter().map(|(k, v)| (k.to_string(), v)).collect())),
                ]),
            )
        };
        let flag = |v: bool| Json::Bool(v);
        let int = |v: i32| Json::Int(v as i64);
        let groups = vec![
            group(
                0,
                vec![
                    ("Mod Enabled", flag(self.mod_enabled)),
                    ("Center Crosshair", flag(self.center_crosshair)),
                    ("Vanilla Attack Indicator Gap", int(self.attack_indicator_gap)),
                    ("Environment Blend", flag(self.environment_blend)),
                    ("Show In Third Person", flag(self.show_in_third_person)),
                ],
            ),
            group(
                1,
                vec![
                    ("Entity Indicator Addon Enabled", flag(self.entity_indicator_addon_enabled)),
                    ("Entity Indicator Show All Entities", flag(self.entity_indicator_show_all)),
                    (
                        "Entity Indicator Entity List",
                        Json::Arr(self.entity_indicator_entity_list.iter().map(|s| Json::Str(s.clone())).collect()),
                    ),
                    ("Entity Indicator Addon Icon", self.entity_indicator_addon.to_json()),
                ],
            ),
            group(
                2,
                vec![
                    ("Elytra Addon Enabled", flag(self.elytra_addon_enabled)),
                    ("Elytra Addon Icon", self.elytra_addon.to_json()),
                ],
            ),
            group(
                3,
                vec![
                    ("Rocket Addon Enabled", flag(self.rocket_addon_enabled)),
                    ("Rocket Hide Without Elytra", flag(self.rocket_hide_without_elytra)),
                    ("Rocket Addon Icon", self.rocket_addon.to_json()),
                ],
            ),
            group(
                4,
                vec![
                    ("Hitmarker Addon Enabled", flag(self.hitmarker_addon_enabled)),
                    ("Toggle Hitmarker On Attack", flag(self.hitmarker_toggle_on_attack)),
                    ("Hitmarker Stop On Animation End", flag(self.hitmarker_stop_on_animation_end)),
                    ("Hitmarker Duration", int(self.hitmarker_duration)),
                    ("Hitmarker Addon Icon", self.hitmarker_addon.to_json()),
                ],
            ),
            group(
                5,
                vec![
                    ("Shield Indicator Addon Enabled", flag(self.shield_indicator_enabled)),
                    ("Shield Indicator Addon Icon", self.shield_indicator_addon.to_json()),
                ],
            ),
            group(
                6,
                vec![
                    ("Shield Break Addon Enabled", flag(self.shield_break_addon_enabled)),
                    ("Shield Break Stop On Animation End", flag(self.shield_break_stop_on_animation_end)),
                    ("Shield Break Duration", int(self.shield_break_duration)),
                    ("Shield Break Addon Icon", self.shield_break_addon.to_json()),
                ],
            ),
        ];
        Json::Obj(vec![
            ("format".into(), Json::Int(2)),
            (
                "categories".into(),
                Json::Obj(vec![(
                    "General".into(),
                    Json::Obj(vec![("groups".into(), Json::Obj(groups))]),
                )]),
            ),
        ])
        .write()
    }

    pub fn save(&self, path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(path, self.to_text()) {
            eprintln!("[crosshairaddons] could not write {}: {e}", path.display());
        }
    }
}

/// `CrosshairAddonsConfig.save`, as WalksyLib's `onSave` runs after it.
pub fn save() {
    get().save(Path::new(FILE));
}
