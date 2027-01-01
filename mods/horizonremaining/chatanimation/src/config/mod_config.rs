//! `config.ModConfig` (an EmLib `EmConfig`): `config/chatanimation.json`. EmLib writes it when it is
//! missing, when it is invalid (keeping a `.bak`) and when the screen closes, never on a plain load.
use std::sync::Mutex;

use crate::chat_animation::MOD_NAME;

const CONFIG_PATH: &str = "config/chatanimation.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModConfig {
    // _messages
    pub enable_message_animation: bool,
    /// `@Option(min=10, max=800, isSlider=true, suffix="ms")`.
    pub fade_time_message: i32,
    pub enable_opacity: bool,
    pub remove_message_indicator: bool,
    // _input
    pub enable_text_field_animation: bool,
    /// `@Option(min=10, max=800, isSlider=true, suffix="ms")`.
    pub fade_time_text_field: i32,
}

pub const DEFAULT: ModConfig = ModConfig {
    enable_message_animation: true,
    fade_time_message: 150,
    enable_opacity: true,
    remove_message_indicator: true,
    enable_text_field_animation: true,
    fade_time_text_field: 170,
};
pub const MIN: i32 = 10;
pub const MAX: i32 = 800;

static INSTANCE: Mutex<ModConfig> = Mutex::new(DEFAULT);


impl ModConfig {
    pub fn get() -> ModConfig {
        *INSTANCE.lock().unwrap()
    }

    /// `EmConfig.init` → `load()`.
    pub fn init() {
        let mut config = DEFAULT;
        let bytes = match std::fs::read(CONFIG_PATH) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return save(),
            Err(e) => {
                eprintln!("[{MOD_NAME}/ERROR]: Failed to read config for mod chatanimation: {e}");
                return;
            }
        };
        let text = String::from_utf8_lossy(&bytes);
        // Gson gives null for an empty file, and the fields keep their values.
        if text.trim().is_empty() {
            return;
        }
        // Gson sets the static fields as it reads, so what was read before a bad member stays.
        let result = parse(&text, &mut config);
        *INSTANCE.lock().unwrap() = config;
        if let Err(e) = result {
            eprintln!("[{MOD_NAME}/ERROR]: Config for mod chatanimation is invalid: {e}");
            if let Err(e) = std::fs::rename(CONFIG_PATH, format!("{CONFIG_PATH}.bak")) {
                eprintln!("[{MOD_NAME}/ERROR]: Failed to back up invalid config: {e}");
            }
            save();
        }
    }

    pub fn update(f: impl FnOnce(&mut ModConfig)) {
        f(&mut INSTANCE.lock().unwrap());
    }
}

/// `save()`: Gson pretty print, the fields in declared order.
pub fn save() {
    let c = ModConfig::get();
    let json = format!(
        "{{\n  \"enableMessageAnimation\": {},\n  \"fadeTimeMessage\": {},\n  \"enableOpacity\": {},\n  \"removeMessageIndicator\": {},\n  \"enableTextFieldAnimation\": {},\n  \"fadeTimeTextField\": {}\n}}",
        c.enable_message_animation,
        c.fade_time_message,
        c.enable_opacity,
        c.remove_message_indicator,
        c.enable_text_field_animation,
        c.fade_time_text_field
    );
    if let Some(dir) = std::path::Path::new(CONFIG_PATH).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(CONFIG_PATH, json.as_bytes()) {
        eprintln!("[{MOD_NAME}/ERROR]: Failed to save config for mod chatanimation: {e:?}");
    }
}

/// Gson's read of the flat object: each known key optional, a wrong type an error.
fn parse(text: &str, c: &mut ModConfig) -> Result<(), String> {
    let body = text.trim();
    let body = body.strip_prefix('{').and_then(|b| b.strip_suffix('}')).ok_or("not a JSON object")?;
    for member in body.split(',').map(str::trim).filter(|m| !m.is_empty()) {
        let (key, value) = member.split_once(':').ok_or("malformed member")?;
        let (key, value) = (key.trim().trim_matches('"'), value.trim());
        // Gson leaves a primitive alone for null.
        if value == "null" {
            continue;
        }
        let bool_of = || match value {
            "true" => Ok(true),
            "false" => Ok(false),
            s if s.starts_with('"') => Ok(s.trim_matches('"').eq_ignore_ascii_case("true")),
            _ => Err(format!("{key}: {value}")),
        };
        let int_of = || match value.trim_matches('"').parse::<f64>() {
            Ok(n) if n.fract() == 0.0 && n >= f64::from(i32::MIN) && n <= f64::from(i32::MAX) => Ok(n as i32),
            _ => Err(format!("{key}: {value}")),
        };
        match key {
            "enableMessageAnimation" => c.enable_message_animation = bool_of()?,
            "fadeTimeMessage" => c.fade_time_message = int_of()?,
            "enableOpacity" => c.enable_opacity = bool_of()?,
            "removeMessageIndicator" => c.remove_message_indicator = bool_of()?,
            "enableTextFieldAnimation" => c.enable_text_field_animation = bool_of()?,
            "fadeTimeTextField" => c.fade_time_text_field = int_of()?,
            _ => {}
        }
    }
    Ok(())
}
