//! `config/ConfigData.java` and `config/Config.java`: the fields, their defaults and
//! `config/bactromod.json` as Gson reads and writes it.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::RwLock;

use serde_json::{Map, Value};

const PATH: &str = "config/bactromod.json";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub gamma_multiplier: i32,
    pub pumpkin_blur: bool,
    pub fire_offset: i32,
    pub shield_offset: i32,
    pub blindness_fog: bool,
    pub darkness_fog: bool,
    pub lava_fog: bool,
    pub powder_snow_fog: bool,
    pub water_fog: bool,
    pub atmospheric_fog: bool,
    pub show_map_while_in_boat: bool,
    pub fix_shield_riptide_trident: bool,
    pub night_vision: bool,
    pub ignore_op_gamemode_switcher: bool,
    pub item_scaling_factors: BTreeMap<String, i32>,
}

impl Config {
    /// The original's defaults, except the brightness boost (15) and the six fog switches (all
    /// off): those start as the game's own, because some servers do not allow them.
    pub const DEFAULT: Config = Config {
        gamma_multiplier: 1,
        pumpkin_blur: false,
        fire_offset: -30,
        shield_offset: -20,
        blindness_fog: true,
        darkness_fog: true,
        lava_fog: true,
        powder_snow_fog: true,
        water_fog: true,
        atmospheric_fog: true,
        show_map_while_in_boat: true,
        fix_shield_riptide_trident: true,
        night_vision: true,
        ignore_op_gamemode_switcher: true,
        item_scaling_factors: BTreeMap::new(),
    };

    /// `GSON.fromJson`: absent and null fields keep their defaults, unknown ones are
    /// dropped. `Ok(None)` for an empty document or `null`, `Err` where Gson throws.
    fn parse(text: &str) -> Result<Option<Config>, String> {
        if text.trim().is_empty() {
            return Ok(None);
        }
        let root: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let root = match root {
            Value::Null => return Ok(None),
            Value::Object(root) => root,
            other => return Err(format!("expected an object, got {other}")),
        };
        let mut c = Config::DEFAULT;
        int(&root, "gammaMultiplier", &mut c.gamma_multiplier)?;
        boolean(&root, "pumpkinBlur", &mut c.pumpkin_blur)?;
        int(&root, "fireOffset", &mut c.fire_offset)?;
        int(&root, "shieldOffset", &mut c.shield_offset)?;
        boolean(&root, "blindnessFog", &mut c.blindness_fog)?;
        boolean(&root, "darknessFog", &mut c.darkness_fog)?;
        boolean(&root, "lavaFog", &mut c.lava_fog)?;
        boolean(&root, "powderSnowFog", &mut c.powder_snow_fog)?;
        boolean(&root, "waterFog", &mut c.water_fog)?;
        boolean(&root, "atmosphericFog", &mut c.atmospheric_fog)?;
        boolean(&root, "showMapWhileInBoat", &mut c.show_map_while_in_boat)?;
        boolean(&root, "fixShieldRiptideTrident", &mut c.fix_shield_riptide_trident)?;
        boolean(&root, "nightVision", &mut c.night_vision)?;
        boolean(&root, "ignoreOpGamemodeSwitcher", &mut c.ignore_op_gamemode_switcher)?;
        match root.get("itemScalingFactors") {
            None | Some(Value::Null) => {}
            Some(Value::Object(factors)) => {
                for (key, value) in factors {
                    let value = as_int(value).ok_or_else(|| format!("itemScalingFactors.{key}: not an int"))?;
                    c.item_scaling_factors.insert(key.clone(), value);
                }
            }
            Some(other) => return Err(format!("itemScalingFactors: expected an object, got {other}")),
        }
        Ok(Some(c))
    }

    /// `GSON.toJson` with pretty printing: the fields in declaration order.
    fn to_json(&self) -> String {
        let mut root = Map::new();
        root.insert("gammaMultiplier".into(), self.gamma_multiplier.into());
        root.insert("pumpkinBlur".into(), self.pumpkin_blur.into());
        root.insert("fireOffset".into(), self.fire_offset.into());
        root.insert("shieldOffset".into(), self.shield_offset.into());
        root.insert("blindnessFog".into(), self.blindness_fog.into());
        root.insert("darknessFog".into(), self.darkness_fog.into());
        root.insert("lavaFog".into(), self.lava_fog.into());
        root.insert("powderSnowFog".into(), self.powder_snow_fog.into());
        root.insert("waterFog".into(), self.water_fog.into());
        root.insert("atmosphericFog".into(), self.atmospheric_fog.into());
        root.insert("showMapWhileInBoat".into(), self.show_map_while_in_boat.into());
        root.insert("fixShieldRiptideTrident".into(), self.fix_shield_riptide_trident.into());
        root.insert("nightVision".into(), self.night_vision.into());
        root.insert("ignoreOpGamemodeSwitcher".into(), self.ignore_op_gamemode_switcher.into());
        let factors: Map<String, Value> =
            self.item_scaling_factors.iter().map(|(k, v)| (k.clone(), (*v).into())).collect();
        root.insert("itemScalingFactors".into(), Value::Object(factors));
        serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_else(|_| "{}".into())
    }
}

/// Gson's int adapter: a whole number, or a string holding one.
fn as_int(value: &Value) -> Option<i32> {
    match value {
        Value::Number(n) => {
            let exact = n.as_i64().or_else(|| n.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64))?;
            i32::try_from(exact).ok()
        }
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

fn int(root: &Map<String, Value>, key: &str, into: &mut i32) -> Result<(), String> {
    match root.get(key) {
        None | Some(Value::Null) => Ok(()),
        Some(v) => {
            *into = as_int(v).ok_or_else(|| format!("{key}: not an int"))?;
            Ok(())
        }
    }
}

/// Gson's boolean adapter: a boolean, or a string read as `Boolean.parseBoolean` does.
fn boolean(root: &Map<String, Value>, key: &str, into: &mut bool) -> Result<(), String> {
    match root.get(key) {
        None | Some(Value::Null) => {}
        Some(Value::Bool(b)) => *into = *b,
        Some(Value::String(s)) => *into = s.eq_ignore_ascii_case("true"),
        Some(_) => return Err(format!("{key}: not a boolean")),
    }
    Ok(())
}

static DATA: RwLock<Config> = RwLock::new(Config::DEFAULT);

/// `Config.get()`.
pub fn read<R>(f: impl FnOnce(&Config) -> R) -> R {
    f(&DATA.read().unwrap_or_else(std::sync::PoisonError::into_inner))
}

/// A change from a screen, followed by `Config.save()`.
pub fn change(f: impl FnOnce(&mut Config)) {
    let mut data = DATA.write().unwrap_or_else(std::sync::PoisonError::into_inner);
    f(&mut data);
    write(&data);
}

/// `Config.load()`.
pub fn load() {
    let loaded = load_from(PathBuf::from(PATH));
    *DATA.write().unwrap_or_else(std::sync::PoisonError::into_inner) = loaded;
}

fn defaults(path: &std::path::Path) -> Config {
    write_to(path, &Config::DEFAULT);
    Config::DEFAULT
}

fn load_from(path: PathBuf) -> Config {
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return defaults(&path),
        Err(e) => {
            eprintln!("[BactroMod] ERROR Could not load or create config file. {e}");
            return Config::DEFAULT;
        }
    };
    match Config::parse(&text) {
        Ok(Some(data)) => data,
        Ok(None) => defaults(&path),
        Err(_) => {
            let millis = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis());
            let mut backup = path.with_file_name(format!("bactromod_old_{millis}.json"));
            while backup.exists() {
                let mut name = backup.file_name().unwrap_or_default().to_os_string();
                name.push("_old");
                backup = path.with_file_name(name);
            }
            if let Err(e) = std::fs::rename(&path, &backup) {
                eprintln!("[BactroMod] ERROR Could not load or create config file. {e}");
                return Config::DEFAULT;
            }
            eprintln!("[BactroMod] WARN Invalid config replaced with defaults. Backup: {}", backup.display());
            defaults(&path)
        }
    }
}

fn write(data: &Config) {
    write_to(std::path::Path::new(PATH), data);
}

/// A temporary file moved over the old one.
fn write_to(path: &std::path::Path, data: &Config) {
    let result = (|| {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let temporary = path.with_file_name(format!("bactromod{}.tmp", std::process::id()));
        std::fs::write(&temporary, data.to_json())?;
        std::fs::rename(&temporary, path)
    })();
    if let Err(e) = result {
        eprintln!("[BactroMod] ERROR Could not save config file. {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_keys_are_ignored_and_new_ones_default() {
        let c = Config::parse(r#"{"gammaMultiplier":7,"dimensionBossFog":false,"fireOffset":-5,"itemScalingFactors":null}"#)
            .unwrap()
            .unwrap();
        assert_eq!(c.gamma_multiplier, 7);
        assert_eq!(c.fire_offset, -5);
        assert!(c.night_vision && c.ignore_op_gamemode_switcher && c.show_map_while_in_boat);
        assert!(c.item_scaling_factors.is_empty());
    }

    #[test]
    fn writes_as_gson_does_and_reads_back() {
        let mut c = Config::DEFAULT;
        c.item_scaling_factors.insert("item.minecraft.shield".into(), 60);
        c.item_scaling_factors.insert("block.minecraft.stone".into(), 80);
        let text = c.to_json();
        assert!(text.starts_with("{\n  \"gammaMultiplier\": 1,\n  \"pumpkinBlur\": false,"), "{text}");
        assert!(text.find("block.minecraft.stone").unwrap() < text.find("item.minecraft.shield").unwrap());
        assert_eq!(Config::parse(&text).unwrap().unwrap(), c);
    }

    #[test]
    fn a_broken_file_is_an_error_and_null_is_the_defaults() {
        assert!(Config::parse("{").is_err());
        assert!(Config::parse(r#"{"gammaMultiplier":true}"#).is_err());
        assert!(Config::parse("null").unwrap().is_none());
        assert!(Config::parse("").unwrap().is_none());
    }
}
