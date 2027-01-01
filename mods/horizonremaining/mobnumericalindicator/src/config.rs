//! `config/ModConfig`: `mobnumericalindicator.json`, as Gson writes and reads it.

use std::sync::Mutex;

use mod_api::{ClientHost, ConfigPath};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub show_always: bool,
    pub show_when_aggressive: bool,
    pub show_when_damaged: bool,
    pub show_when_looked_at: bool,
    pub show_when_invisible: bool,
    pub show_armor_at_zero: bool,
    pub show_text_shadow: bool,
    pub scale: f32,
    pub max_distance: i32,
    pub y_offset: i32,
}

impl Config {
    pub const DEFAULT: Self = Self {
        show_always: false,
        show_when_aggressive: true,
        show_when_damaged: true,
        show_when_looked_at: true,
        show_when_invisible: false,
        show_armor_at_zero: false,
        show_text_shadow: true,
        scale: 1.0,
        max_distance: 16,
        y_offset: 0,
    };

    /// Missing keys keep their defaults; the numbers are clamped as `load()` does.
    pub fn parse(text: &str) -> Self {
        let mut c = Self::DEFAULT;
        let body = text.trim().trim_start_matches('{').trim_end_matches('}');
        for pair in body.split(',') {
            let Some((key, value)) = pair.split_once(':') else { continue };
            let (key, value) = (key.trim().trim_matches('"'), value.trim().trim_matches('"'));
            let flag = value.eq_ignore_ascii_case("true");
            let number = value.parse::<f64>().ok();
            match key {
                "showAlways" => c.show_always = flag,
                "showWhenAggressive" => c.show_when_aggressive = flag,
                "showWhenDamaged" => c.show_when_damaged = flag,
                "showWhenLookedAt" => c.show_when_looked_at = flag,
                "showWhenInvisible" => c.show_when_invisible = flag,
                "showArmorAtZero" => c.show_armor_at_zero = flag,
                "showTextShadow" => c.show_text_shadow = flag,
                "scale" => c.scale = number.map_or(c.scale, |n| n as f32),
                "maxDistance" => c.max_distance = number.map_or(c.max_distance, |n| n as i32),
                "yOffset" => c.y_offset = number.map_or(c.y_offset, |n| n as i32),
                _ => {}
            }
        }
        c.scale = c.scale.clamp(0.25, 2.0);
        c.max_distance = c.max_distance.clamp(4, 64);
        c.y_offset = c.y_offset.clamp(-10, 10);
        c
    }

    pub fn write(&self) -> String {
        format!(
            "{{\n  \"showAlways\": {},\n  \"showWhenAggressive\": {},\n  \"showWhenDamaged\": {},\n  \"showWhenLookedAt\": {},\n  \"showWhenInvisible\": {},\n  \"showArmorAtZero\": {},\n  \"showTextShadow\": {},\n  \"scale\": {:?},\n  \"maxDistance\": {},\n  \"yOffset\": {}\n}}",
            self.show_always,
            self.show_when_aggressive,
            self.show_when_damaged,
            self.show_when_looked_at,
            self.show_when_invisible,
            self.show_armor_at_zero,
            self.show_text_shadow,
            self.scale,
            self.max_distance,
            self.y_offset,
        )
    }
}

static CONFIG: Mutex<Option<Config>> = Mutex::new(None);

pub fn get() -> Config {
    CONFIG.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or(Config::DEFAULT)
}

pub fn update(f: impl FnOnce(&mut Config)) {
    let mut config = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
    f(config.get_or_insert(Config::DEFAULT));
}

fn path() -> Option<ConfigPath> {
    ConfigPath::new("mobnumericalindicator.json").ok()
}

/// `load()`, once: a missing file is written with the defaults.
pub fn load(host: &mut dyn ClientHost) {
    if CONFIG.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return;
    }
    let Some(path) = path() else { return };
    match host.config_files().read(&path) {
        Ok(bytes) => update(|c| *c = Config::parse(&String::from_utf8_lossy(&bytes))),
        Err(_) => {
            update(|_| {});
            save(host);
        }
    }
}

pub fn save(host: &mut dyn ClientHost) {
    let Some(path) = path() else { return };
    if let Err(e) = host.config_files().write(&path, get().write().as_bytes()) {
        eprintln!("[mobnumericalindicator] failed to write the config: {e:?}");
    }
}
