//! `config/Config.java`: `config/chatshot.json`, written as Gson writes it.

use serde_json::Value;

pub const FILE: &str = "config/chatshot.json";

/// `Config.CopyType`, saved as `"0"` and `"1"`.
pub const TEXT: &str = "TEXT";
pub const IMAGE: &str = "IMAGE";

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub shadow: bool,
    pub scale: i32,
    pub tooltip: bool,
    pub click_action: &'static str,
    pub shift_click_action: &'static str,
    pub save_image: bool,
    pub show_copy_message: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            shadow: false,
            scale: 2,
            tooltip: true,
            click_action: TEXT,
            shift_click_action: IMAGE,
            save_image: true,
            show_copy_message: true,
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Self {
        let mut c = Self::default();
        let Ok(v) = serde_json::from_str::<Value>(text) else { return c };
        let flag = |name: &str, out: &mut bool| {
            if let Some(x) = v[name].as_bool() {
                *out = x;
            }
        };
        flag("shadow", &mut c.shadow);
        flag("tooltip", &mut c.tooltip);
        flag("saveImage", &mut c.save_image);
        flag("showCopyMessage", &mut c.show_copy_message);
        if let Some(x) = v["scale"].as_i64() {
            c.scale = x.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        }
        let action = |name: &str, out: &mut &'static str| match v[name].as_str() {
            Some("0") => *out = TEXT,
            Some("1") => *out = IMAGE,
            _ => {}
        };
        action("clickAction", &mut c.click_action);
        action("shiftClickAction", &mut c.shift_click_action);
        c
    }

    pub fn to_json(&self) -> String {
        let number = |a: &str| if a == IMAGE { "1" } else { "0" };
        format!(
            "{{\n  \"shadow\": {},\n  \"scale\": {},\n  \"tooltip\": {},\n  \"clickAction\": \"{}\",\n  \"shiftClickAction\": \"{}\",\n  \"saveImage\": {},\n  \"showCopyMessage\": {}\n}}",
            self.shadow,
            self.scale,
            self.tooltip,
            number(self.click_action),
            number(self.shift_click_action),
            self.save_image,
            self.show_copy_message,
        )
    }
}

pub fn load() -> Config {
    std::fs::read_to_string(FILE).map_or_else(|_| Config::default(), |t| Config::parse(&t))
}

pub fn save(config: &Config) {
    let done = std::fs::create_dir_all("config").and_then(|()| std::fs::write(FILE, config.to_json()));
    if let Err(e) = done {
        eprintln!("[ChatShot] WARN Failed to save {FILE}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_file_round_trips() {
        let text = "{\n  \"shadow\": false,\n  \"scale\": 2,\n  \"tooltip\": true,\n  \"clickAction\": \"0\",\n  \"shiftClickAction\": \"1\",\n  \"saveImage\": true,\n  \"showCopyMessage\": true\n}";
        assert_eq!(Config::parse(text), Config::default());
        assert_eq!(Config::parse(text).to_json(), text);
    }
}
