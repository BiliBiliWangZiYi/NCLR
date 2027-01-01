//! `config/itemswapper.json` (`Config`) and `config/itemswapper-server-cache.json`
//! (`CacheServerAddresses`), read and written as TRansition's `ConfigManager` does with Gson.

use serde_json::{Map, Value};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

const GENERAL: &str = "config/itemswapper.json";
const SERVERS: &str = "config/itemswapper-server-cache.json";

/// `PickBlockMode`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PickBlockMode {
    Allow,
    PreventOnTool,
    VanillaOnTool,
}

impl PickBlockMode {
    pub const ALL: [Self; 3] = [Self::Allow, Self::PreventOnTool, Self::VanillaOnTool];

    pub fn name(self) -> &'static str {
        match self {
            Self::Allow => "ALLOW",
            Self::PreventOnTool => "PREVENT_ON_TOOL",
            Self::VanillaOnTool => "VANILLA_ON_TOOL",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.name() == name)
    }
}

/// `Config`, fields in declaration order.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub config_version: i64,
    pub show_tooltips: bool,
    pub toggle_mode: bool,
    pub show_cursor: bool,
    pub server_prevent_mod_usage: bool,
    pub edit_mode: bool,
    pub creative_cheat_mode: bool,
    pub ignore_hotbar: bool,
    pub unlock_list_mouse: bool,
    pub disable_shulkers: bool,
    pub controller_speed: f32,
    pub mouse_speed: f32,
    pub fallback_inventory: bool,
    pub vivecraft_compat: bool,
    pub allow_walking_with_ui: bool,
    pub start_on_item: bool,
    pub pickblock_on_tools_weapons: PickBlockMode,
    pub experimental_auto_palette: bool,
    pub always_inventory: bool,
    pub show_hotbar: bool,
    pub remember_palette: bool,
    pub show_open_inventory_button: bool,
    pub lists_as_palette: bool,
    pub sort_with_all_palettes: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            config_version: 1,
            show_tooltips: true,
            toggle_mode: false,
            show_cursor: true,
            server_prevent_mod_usage: false,
            edit_mode: false,
            creative_cheat_mode: true,
            ignore_hotbar: true,
            unlock_list_mouse: false,
            disable_shulkers: false,
            controller_speed: 8.0,
            mouse_speed: 1.0,
            fallback_inventory: true,
            vivecraft_compat: true,
            allow_walking_with_ui: true,
            start_on_item: false,
            pickblock_on_tools_weapons: PickBlockMode::VanillaOnTool,
            experimental_auto_palette: false,
            always_inventory: false,
            show_hotbar: false,
            remember_palette: false,
            show_open_inventory_button: true,
            lists_as_palette: false,
            sort_with_all_palettes: false,
        }
    }
}

/// `CacheServerAddresses`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Servers {
    pub enable_on_ip: Vec<String>,
    pub disable_on_ip: Vec<String>,
}

/// Gson writes a `float` as Java's `Float.toString`: always a decimal point.
fn float(v: f32) -> Value {
    let mut text = format!("{v}");
    if !text.contains('.') {
        text.push_str(".0");
    }
    serde_json::from_str(&text).unwrap_or(Value::Null)
}

fn parse(text: &str) -> Option<Config> {
    let object: Map<String, Value> = serde_json::from_str(text).ok()?;
    let mut c = Config::default();
    let b = |key: &str, value: &mut bool| {
        if let Some(v) = object.get(key).and_then(Value::as_bool) {
            *value = v;
        }
    };
    b("showTooltips", &mut c.show_tooltips);
    b("toggleMode", &mut c.toggle_mode);
    b("showCursor", &mut c.show_cursor);
    b("serverPreventModUsage", &mut c.server_prevent_mod_usage);
    b("editMode", &mut c.edit_mode);
    b("creativeCheatMode", &mut c.creative_cheat_mode);
    b("ignoreHotbar", &mut c.ignore_hotbar);
    b("unlockListMouse", &mut c.unlock_list_mouse);
    b("disableShulkers", &mut c.disable_shulkers);
    b("fallbackInventory", &mut c.fallback_inventory);
    b("vivecraftCompat", &mut c.vivecraft_compat);
    b("allowWalkingWithUI", &mut c.allow_walking_with_ui);
    b("startOnItem", &mut c.start_on_item);
    b("experimentalAutoPalette", &mut c.experimental_auto_palette);
    b("alwaysInventory", &mut c.always_inventory);
    b("showHotbar", &mut c.show_hotbar);
    b("rememberPalette", &mut c.remember_palette);
    b("showOpenInventoryButton", &mut c.show_open_inventory_button);
    b("listsAsPalette", &mut c.lists_as_palette);
    b("sortWithAllPalettes", &mut c.sort_with_all_palettes);
    if let Some(v) = object.get("configVersion").and_then(Value::as_i64) {
        c.config_version = v;
    }
    if let Some(v) = object.get("controllerSpeed").and_then(Value::as_f64) {
        c.controller_speed = v as f32;
    }
    if let Some(v) = object.get("mouseSpeed").and_then(Value::as_f64) {
        c.mouse_speed = v as f32;
    }
    // Gson leaves an enum it does not know as null, which the mod then reads as none of the three;
    // the default is kept instead.
    if let Some(v) = object.get("pickblockOnToolsWeapons").and_then(Value::as_str).and_then(PickBlockMode::from_name) {
        c.pickblock_on_tools_weapons = v;
    }
    Some(c)
}

fn write(c: &Config) -> String {
    let mut o = Map::new();
    let mut put = |k: &str, v: Value| {
        o.insert(k.to_owned(), v);
    };
    put("configVersion", c.config_version.into());
    put("showTooltips", c.show_tooltips.into());
    put("toggleMode", c.toggle_mode.into());
    put("showCursor", c.show_cursor.into());
    put("serverPreventModUsage", c.server_prevent_mod_usage.into());
    put("editMode", c.edit_mode.into());
    put("creativeCheatMode", c.creative_cheat_mode.into());
    put("ignoreHotbar", c.ignore_hotbar.into());
    put("unlockListMouse", c.unlock_list_mouse.into());
    put("disableShulkers", c.disable_shulkers.into());
    put("controllerSpeed", float(c.controller_speed));
    put("mouseSpeed", float(c.mouse_speed));
    put("fallbackInventory", c.fallback_inventory.into());
    put("vivecraftCompat", c.vivecraft_compat.into());
    put("allowWalkingWithUI", c.allow_walking_with_ui.into());
    put("startOnItem", c.start_on_item.into());
    put("pickblockOnToolsWeapons", c.pickblock_on_tools_weapons.name().into());
    put("experimentalAutoPalette", c.experimental_auto_palette.into());
    put("alwaysInventory", c.always_inventory.into());
    put("showHotbar", c.show_hotbar.into());
    put("rememberPalette", c.remember_palette.into());
    put("showOpenInventoryButton", c.show_open_inventory_button.into());
    put("listsAsPalette", c.lists_as_palette.into());
    put("sortWithAllPalettes", c.sort_with_all_palettes.into());
    serde_json::to_string_pretty(&Value::Object(o)).unwrap_or_default()
}

fn parse_servers(text: &str) -> Option<Servers> {
    let object: Map<String, Value> = serde_json::from_str(text).ok()?;
    let list = |key: &str| {
        object
            .get(key)
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default()
    };
    Some(Servers { enable_on_ip: list("enableOnIp"), disable_on_ip: list("disableOnIp") })
}

fn write_servers(s: &Servers) -> String {
    let mut o = Map::new();
    o.insert("enableOnIp".into(), s.enable_on_ip.clone().into());
    o.insert("disableOnIp".into(), s.disable_on_ip.clone().into());
    serde_json::to_string_pretty(&Value::Object(o)).unwrap_or_default()
}

fn store(path: &str, text: &str) {
    let _ = std::fs::create_dir_all("config");
    if let Err(e) = std::fs::write(path, text) {
        eprintln!("itemswapper: could not write {path}: {e}");
    }
}

struct Holder {
    general: Config,
    servers: Servers,
}

static HOLDER: OnceLock<Mutex<Holder>> = OnceLock::new();

/// `ConfigHolder`: a missing or unreadable file is replaced by the defaults.
fn holder() -> MutexGuard<'static, Holder> {
    HOLDER
        .get_or_init(|| {
            let general = std::fs::read_to_string(GENERAL).ok().and_then(|t| parse(&t)).unwrap_or_else(|| {
                let c = Config::default();
                store(GENERAL, &write(&c));
                c
            });
            let servers = std::fs::read_to_string(SERVERS).ok().and_then(|t| parse_servers(&t)).unwrap_or_else(|| {
                let s = Servers::default();
                store(SERVERS, &write_servers(&s));
                s
            });
            Mutex::new(Holder { general, servers })
        })
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

pub fn general() -> Config {
    holder().general.clone()
}

pub fn set_general(edit: impl FnOnce(&mut Config)) {
    edit(&mut holder().general);
}

pub fn servers() -> Servers {
    holder().servers.clone()
}

pub fn set_servers(edit: impl FnOnce(&mut Servers)) {
    edit(&mut holder().servers);
}

/// `ConfigHolder.save`.
pub fn save() {
    let h = holder();
    store(GENERAL, &write(&h.general));
    store(SERVERS, &write_servers(&h.servers));
}

pub fn save_servers() {
    store(SERVERS, &write_servers(&holder().servers));
}

/// `ConfigHolder.reset`: both back to the defaults, written at once.
pub fn reset() {
    {
        let mut h = holder();
        h.general = Config::default();
        h.servers = Servers::default();
    }
    save();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_config_loads_back_byte_for_byte() {
        let text = write(&Config::default());
        assert_eq!(parse(&text), Some(Config::default()));
        assert!(text.starts_with("{\n  \"configVersion\": 1,"));
        assert!(text.contains("\"controllerSpeed\": 8.0"));
        assert!(!text.ends_with('\n'));
    }
}
