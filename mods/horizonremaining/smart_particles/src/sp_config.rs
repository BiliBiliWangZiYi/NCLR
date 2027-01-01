//! `sp.SPConfig`: `config/smart_particles/config.json`, read and written with `std::fs` on the game
//! folder's `config/` (Fabric's config dir), in Gson's pretty layout.
use std::path::Path;
use std::sync::Mutex;

use mod_api::serde_json::{self, Value};

pub const DEFAULT_PARTICLE_LIMIT: i32 = 5000;
pub const MAX_PARTICLE_LIMIT: i32 = 1_000_000;

const CONFIG_PATH: &str = "config/smart_particles/config.json";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SPConfig {
    pub particle_limit: i32,
    pub smart_camera_culling: bool,
}

impl Default for SPConfig {
    fn default() -> Self {
        Self { particle_limit: DEFAULT_PARTICLE_LIMIT, smart_camera_culling: true }
    }
}

static INSTANCE: Mutex<SPConfig> =
    Mutex::new(SPConfig { particle_limit: DEFAULT_PARTICLE_LIMIT, smart_camera_culling: true });

/// `SPMod.LOGGER` (`LoggerFactory.getLogger(MOD_ID)`): lines on the game's standard error.
pub fn warn(message: &str) {
    eprintln!("[smart_particles/WARN]: {message}");
}

impl SPConfig {
    pub fn get() -> SPConfig {
        *INSTANCE.lock().unwrap()
    }

    pub fn set(config: SPConfig) {
        *INSTANCE.lock().unwrap() = config;
    }

    /// `SPConfig.load()`.
    pub fn load() {
        let path = Path::new(CONFIG_PATH);
        let mut loaded = SPConfig::default();
        let mut should_save = !path.exists();

        if path.exists() {
            let result = std::fs::read(path).map_err(|e| e.to_string()).and_then(|bytes| {
                // `JsonParser.parseString(...).getAsJsonObject()`, then the two `has`/`get` reads: each
                // is assigned as it is read, so an error part way keeps what came before it.
                let text = String::from_utf8_lossy(&bytes);
                let json: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
                let object = json.as_object().ok_or("not a JSON object")?;
                if let Some(value) = object.get("particleLimit") {
                    loaded.particle_limit = as_int(value)?;
                }
                if let Some(value) = object.get("smartCameraCulling") {
                    loaded.smart_camera_culling = as_bool(value)?;
                }
                Ok(())
            });
            if let Err(exception) = result {
                warn(&format!("Could not read Smart Particles config. Restoring defaults. {exception}"));
                should_save = true;
            }
        }

        Self::set(loaded);
        let normalized_limit = clamp_particle_limit(loaded.particle_limit);
        if normalized_limit != loaded.particle_limit {
            INSTANCE.lock().unwrap().particle_limit = normalized_limit;
            should_save = true;
        }

        if should_save {
            Self::save();
        }
    }

    /// `SPConfig.save()`.
    pub fn save() {
        let mut instance = INSTANCE.lock().unwrap();
        instance.particle_limit = clamp_particle_limit(instance.particle_limit);
        // GSON.toJson(instance), setPrettyPrinting.
        let json = format!(
            "{{\n  \"particleLimit\": {},\n  \"smartCameraCulling\": {}\n}}",
            instance.particle_limit, instance.smart_camera_culling
        );
        drop(instance);
        let path = Path::new(CONFIG_PATH);
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(path, json));
        if let Err(exception) = written {
            eprintln!("[smart_particles/ERROR]: Could not save Smart Particles config. {exception}");
        }
    }
}

pub fn clamp_particle_limit(value: i32) -> i32 {
    value.clamp(0, MAX_PARTICLE_LIMIT)
}

/// `JsonElement.getAsInt`: a number's `intValue()`, or a string parsed as an integer; anything else throws.
fn as_int(value: &Value) -> Result<i32, String> {
    match value {
        Value::Number(n) => Ok(n
            .as_i64()
            .map(|v| v as i32)
            .or_else(|| n.as_f64().map(|v| v as i32))
            .unwrap_or(0)),
        Value::String(s) => s.trim().parse::<i32>().map_err(|_| format!("NumberFormatException: {s}")),
        other => Err(format!("cannot read an int from {other}")),
    }
}

/// `JsonElement.getAsBoolean`: a boolean, or `Boolean.parseBoolean` of a string or number; null and
/// containers throw.
fn as_bool(value: &Value) -> Result<bool, String> {
    match value {
        Value::Bool(b) => Ok(*b),
        Value::String(s) => Ok(s.eq_ignore_ascii_case("true")),
        Value::Number(n) => Ok(n.to_string().eq_ignore_ascii_case("true")),
        other => Err(format!("cannot read a boolean from {other}")),
    }
}
