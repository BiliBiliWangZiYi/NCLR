// Tweakeroo Horizon. Rust adaptation of Tweakeroo and MaLiLib by masa and contributors.
// Reference repositories and exact revisions: data/tweakeroo/port/upstream.json. LGPL-3.0-or-later.
#![deny(unsafe_code)]
mod locales;
pub mod rules;
pub mod ui;
pub const GUI_WIDGETS: &[u8] = include_bytes!("../../../data/tweakeroo/port/malilib/gui_widgets.png");

use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

#[derive(Debug)]
pub struct Entry {
    pub name: String,
    pub group: String,
    pub kind: String,
    pub default: Value,
    pub hotkey: Option<String>,
    pub min: f64,
    pub max: f64,
    pub choices: Vec<String>,
    pub settings: String,
    pub key_defaults: Value,
}

pub fn catalog() -> &'static [Entry] {
    static CATALOG: OnceLock<Vec<Entry>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let rows: Value =
            serde_json::from_str(include_str!("../../../data/tweakeroo/port/catalog.json")).expect("generated catalog");
        rows.as_array()
            .unwrap()
            .iter()
            .map(|r| Entry {
                name: r["name"].as_str().unwrap().into(),
                group: r["group"].as_str().unwrap().into(),
                kind: r["kind"].as_str().unwrap().into(),
                default: r["default"].clone(),
                hotkey: r["hotkey"].as_str().map(str::to_owned),
                min: r["min"].as_f64().unwrap_or(f64::MIN),
                max: r["max"].as_f64().unwrap_or(f64::MAX),
                choices: r["choices"]
                    .as_array()
                    .map(|v| {
                        v.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default(),
                settings: r["settings"]
                    .as_str()
                    .unwrap_or("KeybindSettings.DEFAULT")
                    .into(),
                key_defaults: r["key_defaults"].clone(),
            })
            .collect()
    })
}

pub fn entry(name: &str) -> Option<&'static Entry> {
    catalog()
        .iter()
        .find(|e| e.name == name && e.kind != "Hotkey")
}

#[derive(Default)]
pub struct Config {
    pub values: BTreeMap<String, Value>,
    pub hotkeys: BTreeMap<String, String>,
    pub key_settings: BTreeMap<String, Value>,
    pub dirty: bool,
    original: Value,
}

fn section(e: &Entry) -> &str {
    match e.group.as_str() {
        "Tweaks" => "TweakToggles",
        "Disable" => "DisableToggles",
        "Hotkeys" => "GenericHotkeys",
        _ => &e.group,
    }
}
fn hotkey_section(e: &Entry) -> &str {
    match e.group.as_str() {
        "Tweaks" => "TweakHotkeys",
        "Disable" => "DisableHotkeys",
        "Hotkeys" => "GenericHotkeys",
        _ => &e.group,
    }
}

impl Config {
    pub fn from_json(root: Value) -> Self {
        let mut out = Self {
            original: root,
            ..Self::default()
        };
        for e in catalog() {
            let stored = &out.original[section(e)][&e.name];
            if e.kind != "Hotkey" {
                let raw = if e.hotkey.is_some() && stored.is_object() {
                    &stored["value"]
                } else {
                    stored
                };
                let v = out
                    .validate(e, raw.clone())
                    .unwrap_or_else(|| e.default.clone());
                out.values.insert(e.name.clone(), v);
            }
            if let Some(default) = &e.hotkey {
                let raw = &out.original[hotkey_section(e)][&e.name];
                let raw = if raw.get("hotkey").is_some() {
                    &raw["hotkey"]
                } else {
                    raw
                };
                let keys = raw["keys"]
                    .as_str()
                    .or_else(|| raw.as_str())
                    .unwrap_or(default);
                out.hotkeys.insert(e.name.clone(), keys.into());
                if let Some(settings) = raw.get("settings") {
                    out.key_settings.insert(e.name.clone(), settings.clone());
                }
            }
        }
        out
    }

    fn validate(&self, e: &Entry, value: Value) -> Option<Value> {
        match e.kind.as_str() {
            "Boolean" if value.is_boolean() => Some(value),
            "Integer" => value
                .as_i64()
                .map(|v| json!((v as f64).clamp(e.min, e.max) as i64)),
            "Double" => value
                .as_f64()
                .filter(|v| v.is_finite())
                .map(|v| json!(v.clamp(e.min, e.max))),
            "StringList"
                if value
                    .as_array()
                    .is_some_and(|v| v.iter().all(Value::is_string)) =>
            {
                Some(value)
            }
            "String" | "Color" | "OptionList" if value.is_string() => Some(value),
            _ => None,
        }
    }

    pub fn enabled(&self, key: &str) -> bool {
        self.values
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }
    pub fn number(&self, key: &str) -> f64 {
        self.values.get(key).and_then(Value::as_f64).unwrap_or(0.)
    }
    pub fn string(&self, key: &str) -> &str {
        self.values.get(key).and_then(Value::as_str).unwrap_or("")
    }
    pub fn list(&self, key: &str) -> Vec<&str> {
        self.values
            .get(key)
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default()
    }
    pub fn set(&mut self, key: &str, value: Value) -> bool {
        let Some(e) = entry(key) else { return false };
        let Some(value) = self.validate(e, value) else {
            return false;
        };
        if self.values.get(key) != Some(&value) {
            self.values.insert(key.into(), value);
            self.dirty = true;
        }
        true
    }
    pub fn toggle(&mut self, key: &str) {
        self.set(key, json!(!self.enabled(key)));
    }
    pub fn json(&self) -> Value {
        let mut root = if self.original.is_object() {
            self.original.clone()
        } else {
            json!({})
        };
        for e in catalog() {
            let s = section(e);
            if !root[s].is_object() {
                root[s] = json!({});
            }
            if e.kind != "Hotkey" {
                let value = self.values.get(&e.name).unwrap_or(&e.default).clone();
                root[s][&e.name] = if e.hotkey.is_some() && e.group == "Generic" {
                    json!({"value":value,"hotkey":{"keys":self.hotkeys.get(&e.name).map(String::as_str).unwrap_or("")}})
                } else {
                    value
                };
            }
            if e.hotkey.is_some() {
                let s = hotkey_section(e);
                if !root[s].is_object() {
                    root[s] = json!({});
                }
                let mut key =
                    json!({"keys":self.hotkeys.get(&e.name).map(String::as_str).unwrap_or("")});
                if let Some(settings) = self.key_settings.get(&e.name) {
                    key["settings"] = settings.clone();
                }
                if e.group == "Generic" {
                    root[s][&e.name]["hotkey"] = key;
                } else {
                    root[s][&e.name] = key;
                }
            }
        }
        root
    }
}

#[derive(Default)]
pub struct Runtime {
    pub keys: BTreeSet<String>,
    pub key_order: Vec<String>,
    active: BTreeSet<String>,
    pub actions: Vec<String>,
    pub aim: Option<[f32; 2]>,
    pub tick: u64,
    pub attack: rules::Periodic,
    pub use_key: rules::Periodic,
    pub synthetic_attack: bool,
    pub synthetic_use: bool,
    pub death_reported: bool,
    pub gamma_applied: bool,
    pub fly_speed_saved: Option<f32>,
    pub fly_preset: usize,
    pub fly_adjustment: f64,
    pub camera: Option<Camera>,
    pub camera_presets: Vec<Camera>,
    pub camera_preset: usize,
    pub first_break: Option<([i32; 3], u8)>,
    pub first_place: Option<([i32; 3], u8)>,
    pub placements: u32,
    pub icons_ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub position: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
}
impl Camera {
    pub fn turn(&mut self, x: f64, y: f64) {
        self.yaw += (x * 0.15) as f32;
        self.pitch = (self.pitch + (y * 0.15) as f32).clamp(-90., 90.);
    }
    pub fn move_by(&mut self, forward: f64, strafe: f64, up: f64, speed: f64) {
        let yaw = (self.yaw as f64).to_radians();
        let norm = (forward * forward + strafe * strafe).sqrt().max(1.);
        self.position[0] += (-forward * yaw.sin() + strafe * yaw.cos()) * speed / norm;
        self.position[1] += up * speed;
        self.position[2] += (forward * yaw.cos() + strafe * yaw.sin()) * speed / norm;
    }
}

pub struct State {
    pub config: Config,
    pub ui: ui::Ui,
    pub runtime: Runtime,
    path: Option<PathBuf>,
    pub error: Option<String>,
    read_only: bool,
}
impl Default for State {
    fn default() -> Self {
        Self {
            config: Config::from_json(json!({})),
            ui: ui::Ui::default(),
            runtime: Runtime::default(),
            path: None,
            error: None,
            read_only: false,
        }
    }
}
impl State {
    pub fn initialize(&mut self, dir: &Path) {
        if self.path.is_some() {
            return;
        }
        let path = dir.join("tweakeroo.json");
        match std::fs::read(&path) {
            Ok(b) => match serde_json::from_slice::<Value>(&b) {
                Ok(v) if v.is_object() => self.config = Config::from_json(v),
                Ok(_) => {
                    self.error = Some(format!("{}: expected a JSON object", path.display()));
                    self.read_only = true;
                }
                Err(e) => {
                    self.error = Some(format!("{}: {e}", path.display()));
                    self.read_only = true;
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => {
                self.error = Some(e.to_string());
                self.read_only = true;
            }
        }
        self.config.set("tweakFreeCamera", json!(false));
        self.config.dirty = false;
        self.path = Some(path);
    }
    pub fn save(&mut self) -> Result<(), String> {
        if !self.config.dirty {
            return Ok(());
        }
        if self.read_only {
            return Err(self
                .error
                .clone()
                .unwrap_or_else(|| "read-only configuration".into()));
        }
        let Some(path) = &self.path else {
            return Ok(());
        };
        let result = (|| -> std::io::Result<()> {
            std::fs::create_dir_all(path.parent().unwrap())?;
            let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)?;
            use std::io::Write;
            let bytes = serde_json::to_vec_pretty(&self.config.json())?;
            let write = file.write_all(&bytes).and_then(|_| file.sync_all());
            if let Err(e) = write {
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
            if let Err(e) = std::fs::rename(&tmp, path) {
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.config.dirty = false;
                Ok(())
            }
            Err(e) => {
                let e = e.to_string();
                self.error = Some(e.clone());
                Err(e)
            }
        }
    }

    pub fn key(&mut self, key: &str, down: bool, playing: bool) {
        let key = key_name(key);
        if down {
            if self.runtime.keys.insert(key.clone()) {
                self.runtime.key_order.push(key);
            }
        } else {
            self.runtime.keys.remove(&key);
            self.runtime.key_order.retain(|k| k != &key);
        }
        let mut triggered = 0;
        for e in catalog().iter().filter(|e| e.hotkey.is_some()) {
            let Some(binding) = self.config.hotkeys.get(&e.name) else {
                continue;
            };
            let keys: Vec<_> = binding.split(',').filter(|k| !k.is_empty()).collect();
            let settings = self
                .config
                .key_settings
                .get(&e.name)
                .unwrap_or(&e.key_defaults);
            let allow_extra = settings["allow_extra_keys"].as_bool().unwrap_or(false);
            let order_sensitive = settings["order_sensitive"].as_bool().unwrap_or(true);
            let context = settings["context"].as_str().unwrap_or("INGAME");
            let context_matches = context == "ANY" || (context == "INGAME") == playing;
            let mut matches = context_matches
                && !keys.is_empty()
                && keys.iter().all(|k| self.runtime.keys.contains(*k))
                && (allow_extra || keys.len() == self.runtime.keys.len());
            if matches && order_sensitive {
                let mut index = 0;
                for pressed in &self.runtime.key_order {
                    if keys[index] == pressed {
                        index += 1;
                        if index == keys.len() {
                            break;
                        }
                    } else if index > 0 || self.runtime.keys.len() == keys.len() {
                        matches = false;
                        break;
                    }
                }
            }
            let was = self.runtime.active.contains(&e.name);
            if matches {
                self.runtime.active.insert(e.name.clone());
            } else {
                self.runtime.active.remove(&e.name);
            }
            let action = settings["activate_on"].as_str().unwrap_or("PRESS");
            let fire = matches != was
                && (action == "BOTH"
                    || (matches && action == "PRESS")
                    || (!matches && action == "RELEASE"));
            let exclusive = settings["exclusive"].as_bool().unwrap_or(false);
            let cancel = settings["cancel"].as_bool().unwrap_or(true);
            if fire && (triggered == 0 || !exclusive) {
                if e.kind == "Boolean" {
                    self.config.toggle(&e.name);
                } else {
                    self.runtime.actions.push(e.name.clone());
                }
                if cancel {
                    triggered += 1;
                }
            }
        }
    }
    pub fn held(&self, action: &str) -> bool {
        self.runtime.active.contains(action)
    }
}

pub fn key_name(key: &str) -> String {
    let key = key.strip_prefix("key.keyboard.").unwrap_or(key);
    match key {
        "left.shift" => "LEFT_SHIFT".into(),
        "right.shift" => "RIGHT_SHIFT".into(),
        "left.control" => "LEFT_CONTROL".into(),
        "right.control" => "RIGHT_CONTROL".into(),
        "left.alt" => "LEFT_ALT".into(),
        "right.alt" => "RIGHT_ALT".into(),
        "left.win" => "LEFT_SUPER".into(),
        "right.win" => "RIGHT_SUPER".into(),
        _ => key.to_uppercase().replace('.', "_"),
    }
}

pub fn state() -> MutexGuard<'static, State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE
        .get_or_init(|| Mutex::new(State::default()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}
pub fn enabled(key: &str) -> bool {
    state().config.enabled(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_fabric_json_and_preserves_foreign_settings() {
        let mut cfg = Config::from_json(
            json!({"TweakToggles":{"tweakZoom":true},"TweakHotkeys":{"tweakZoom":{"keys":"Z","settings":{"activate_on":"both"}}},"Internal":{"foo":4},"Generic":{"zoomFov":25}}),
        );
        assert!(cfg.enabled("tweakZoom"));
        assert_eq!(cfg.number("zoomFov"), 25.);
        cfg.set("zoomFov", json!(15.));
        let out = cfg.json();
        assert_eq!(out["Internal"]["foo"], 4);
        assert_eq!(
            out["TweakHotkeys"]["tweakZoom"]["settings"]["activate_on"],
            "both"
        );
        assert_eq!(Config::from_json(out).number("zoomFov"), 15.);
    }
    #[test]
    fn limits_invalid_input_without_losing_defaults() {
        let mut cfg =
            Config::from_json(json!({"Generic":{"zoomFov":"bad","placementGridSize":-2}}));
        assert_eq!(cfg.number("zoomFov"), 30.);
        assert_eq!(cfg.number("placementGridSize"), 1.);
        assert!(!cfg.set("tweakZoom", json!("true")));
    }
    #[test]
    fn chord_fires_once_and_handles_release() {
        let mut s = State::default();
        s.key("key.keyboard.x", true, true);
        assert!(s.runtime.actions.is_empty());
        s.key("key.keyboard.c", true, true);
        s.key("key.keyboard.c", true, true);
        assert_eq!(s.runtime.actions, ["openConfigGui"]);
        s.key("key.keyboard.c", false, true);
        s.key("key.keyboard.c", true, true);
        assert_eq!(s.runtime.actions.len(), 2);
    }
    #[test]
    fn default_chords_require_original_order() {
        let mut s = State::default();
        s.key("c", true, true);
        s.key("x", true, true);
        assert!(s.runtime.actions.is_empty());
        s.key("c", false, true);
        s.key("c", true, true);
        assert_eq!(s.runtime.actions, ["openConfigGui"]);
    }
    #[test]
    fn camera_moves_without_changing_body_coordinates() {
        let mut c = Camera {
            position: [10., 20., 30.],
            yaw: 90.,
            pitch: 0.,
        };
        c.move_by(1., 0., 1., 2.);
        assert!((c.position[0] - 8.).abs() < 1e-8);
        assert_eq!(c.position[1], 22.);
        assert!((c.position[2] - 30.).abs() < 1e-8);
        c.turn(100., 1000.);
        assert_eq!(c.pitch, 90.);
    }
    #[test]
    fn corrupt_configuration_is_never_overwritten() {
        let dir = std::env::temp_dir().join(format!(
            "tweakeroo-config-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tweakeroo.json");
        std::fs::write(&path, b"{corrupt").unwrap();
        let mut s = State::default();
        s.initialize(&dir);
        s.config.toggle("tweakZoom");
        assert!(s.save().is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"{corrupt");
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
