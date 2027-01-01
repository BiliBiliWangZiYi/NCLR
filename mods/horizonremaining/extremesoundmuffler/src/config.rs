//! `FabricConfig` / `CommonConfig`: `config/extremesoundmuffler.json5`, the Fiber + Jankson file of the Fabric mod
//! (sections "General settings", "Inventory button settings", "Anchor settings", `/* ... */` comments, tabs).
//! Read at start, then written back (`init` = `writeDefaultConfig` + `readConfig` + `updateConfig`).
//! Ported from `FabricConfig.java` (LeoBeliik, LGPL-3.0).

use std::sync::Mutex;

use mod_api::serde_json::{Map, Value};

const PATH: &str = "config/extremesoundmuffler.json5";

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub forbidden_sounds: Vec<String>,
    pub forbidden_mods: Vec<String>,
    pub use_global_muffled_sounds: bool,
    pub lawful_all_list: bool,
    pub default_mute_volume: f64,
    pub left_buttons: bool,
    pub show_tip: bool,
    pub use_dark_theme: bool,
    pub disable_inventory_button: bool,
    pub inv_button_horizontal: i32,
    pub inv_button_vertical: i32,
    pub disable_creative_inventory_button: bool,
    pub creative_inv_button_horizontal: i32,
    pub creative_inv_button_vertical: i32,
    pub disable_anchors: bool,
    pub max_anchor_range: i32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            forbidden_sounds: vec!["ui.".into(), "music.".into(), "ambient.".into()],
            forbidden_mods: ["fabricloader", "neoforge", "java", "mixinextras", "fiber", "extremesoundmuffler"]
                .map(String::from)
                .to_vec(),
            use_global_muffled_sounds: false,
            lawful_all_list: false,
            default_mute_volume: 0.0,
            left_buttons: false,
            show_tip: true,
            use_dark_theme: false,
            disable_inventory_button: false,
            inv_button_horizontal: 75,
            inv_button_vertical: 7,
            disable_creative_inventory_button: false,
            creative_inv_button_horizontal: 2,
            creative_inv_button_vertical: 2,
            disable_anchors: false,
            max_anchor_range: 32,
        }
    }
}

static CONFIG: Mutex<Option<Config>> = Mutex::new(None);

/// A copy of the config (never hold the guard across another `get`).
pub fn get() -> Config {
    CONFIG.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Config::default).clone()
}

pub fn update(f: impl FnOnce(&mut Config)) {
    let mut g = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Config::default));
}

/// `FabricConfig.init`: read the file (a missing one = the defaults) and write it back in the Fiber layout.
pub fn init() {
    let text = std::fs::read_to_string(PATH).ok();
    let cfg = match &text {
        Some(t) => match parse(t) {
            Some(c) => c,
            None => {
                eprintln!("[extremesoundmuffler] Error loading ESM config: {PATH} is not valid JSON5, using the defaults");
                Config::default()
            }
        },
        None => Config::default(),
    };
    *CONFIG.lock().unwrap_or_else(|e| e.into_inner()) = Some(cfg.clone());
    // A file that could not be read is left alone, as the Java mod's failed read leaves its values at the defaults
    // and then overwrites; here an unreadable file is kept so nothing the player wrote is lost.
    if text.is_none() || parse(text.as_deref().unwrap_or("")).is_some() {
        save(&cfg);
    }
}

/// `FabricConfig.updateConfig`.
pub fn save(cfg: &Config) {
    let out = render(cfg);
    if std::fs::read_to_string(PATH).ok().as_deref() == Some(out.as_str()) {
        return;
    }
    let _ = std::fs::create_dir_all("config");
    if let Err(e) = std::fs::write(PATH, out) {
        eprintln!("[extremesoundmuffler] could not save {PATH}: {e}");
    }
}

// ------------------------------------------------------------------ JSON5 reading (Jankson)

/// Takes out `/* */` and `//` comments and trailing commas, then reads it as JSON.
fn parse(text: &str) -> Option<Config> {
    let v: Value = mod_api::serde_json::from_str(&strip_json5(text)).ok()?;
    let root = v.as_object()?;
    let mut c = Config::default();
    let sec = |name: &str| root.get(name).and_then(Value::as_object);
    let list = |m: &Map<String, Value>, k: &str, out: &mut Vec<String>| {
        if let Some(a) = m.get(k).and_then(Value::as_array) {
            *out = a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect();
        }
    };
    let b = |m: &Map<String, Value>, k: &str, out: &mut bool| {
        if let Some(x) = m.get(k).and_then(Value::as_bool) {
            *out = x;
        }
    };
    let i = |m: &Map<String, Value>, k: &str, out: &mut i32| {
        if let Some(x) = m.get(k).and_then(Value::as_i64) {
            *out = x as i32;
        }
    };
    if let Some(g) = sec("General settings") {
        list(g, "forbiddenSounds", &mut c.forbidden_sounds);
        list(g, "forbiddenMods", &mut c.forbidden_mods);
        b(g, "useGlobalMuffledSounds", &mut c.use_global_muffled_sounds);
        b(g, "lawfulAllList", &mut c.lawful_all_list);
        if let Some(x) = g.get("defaultMuteVolume").and_then(Value::as_f64) {
            c.default_mute_volume = x;
        }
        b(g, "leftButtons", &mut c.left_buttons);
        b(g, "showTip", &mut c.show_tip);
        b(g, "useDarkTheme", &mut c.use_dark_theme);
    }
    if let Some(g) = sec("Inventory button settings") {
        b(g, "disableInventoryButton", &mut c.disable_inventory_button);
        i(g, "invButtonHorizontal", &mut c.inv_button_horizontal);
        i(g, "invButtonVertical", &mut c.inv_button_vertical);
        b(g, "disableCreativeInventoryButton", &mut c.disable_creative_inventory_button);
        i(g, "creativeInvButtonHorizontal", &mut c.creative_inv_button_horizontal);
        i(g, "creativeInvButtonVertical", &mut c.creative_inv_button_vertical);
    }
    if let Some(g) = sec("Anchor settings") {
        b(g, "disableAnchors", &mut c.disable_anchors);
        i(g, "maxAnchorRange", &mut c.max_anchor_range);
    }
    Some(c)
}

fn strip_json5(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let (mut i, mut in_str) = (0, false);
    while i < chars.len() {
        let c = chars[i];
        if in_str {
            out.push(c);
            if c == '\\' && i + 1 < chars.len() {
                out.push(chars[i + 1]);
                i += 1;
            } else if c == '"' {
                in_str = false;
            }
        } else if c == '"' {
            in_str = true;
            out.push(c);
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i += 1;
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        } else {
            out.push(c);
        }
        i += 1;
    }
    // trailing commas before } or ]
    let b: Vec<char> = out.chars().collect();
    let mut res = String::with_capacity(b.len());
    for (k, &c) in b.iter().enumerate() {
        if c == ',' {
            let next = b[k + 1..].iter().find(|x| !x.is_whitespace());
            if matches!(next, Some('}') | Some(']')) {
                continue;
            }
        }
        res.push(c);
    }
    res
}

// ------------------------------------------------------------------ writing (Jankson, as Fiber lays it out)

fn comment(out: &mut String, indent: usize, text: &str) {
    let tabs = "\t".repeat(indent);
    out.push_str(&format!("{tabs}/* {}\n{tabs}*/\n", text.replace('\n', &format!("\n{tabs}   "))));
}

fn string_list(out: &mut String, indent: usize, key: &str, list: &[String]) {
    let tabs = "\t".repeat(indent);
    if list.is_empty() {
        out.push_str(&format!("{tabs}\"{key}\": [ ]"));
        return;
    }
    out.push_str(&format!("{tabs}\"{key}\": [\n"));
    for (n, s) in list.iter().enumerate() {
        let quoted = mod_api::serde_json::to_string(s).unwrap_or_default();
        out.push_str(&format!("{tabs}\t{quoted}{}\n", if n + 1 < list.len() { "," } else { "" }));
    }
    out.push_str(&format!("{tabs}]"));
}

fn num(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 { format!("{}", x as i64) } else { format!("{x}") }
}

pub fn render(c: &Config) -> String {
    let mut o = String::from("{\n");
    // (key, comment, rendered value) per section, in the Java order.
    let section = |o: &mut String, name: &str, last: bool, rows: Vec<(&str, &str, Row)>| {
        o.push_str(&format!("\t\"{name}\": {{\n"));
        let n = rows.len();
        for (k, (key, text, row)) in rows.into_iter().enumerate() {
            comment(o, 2, text);
            match row {
                Row::List(l) => string_list(o, 2, key, l),
                Row::Raw(v) => o.push_str(&format!("\t\t\"{key}\": {v}")),
            }
            o.push_str(if k + 1 < n { ",\n" } else { "\n" });
        }
        o.push_str(if last { "\t}\n" } else { "\t},\n" });
    };
    enum Row<'a> {
        List(&'a [String]),
        Raw(String),
    }
    let t = |v: bool| Row::Raw(v.to_string());
    let n = |v: i32| Row::Raw(v.to_string());
    section(&mut o, "General settings", false, vec![
        ("forbiddenSounds", "Blacklisted Sounds - add the name of the sounds to blacklist, separated with comma. \nDefault: \"ui.\", \"music.\", \"ambient.\"", Row::List(&c.forbidden_sounds)),
        ("forbiddenMods", "Mods that shouldn't appear in the Mods section, sepparated by comma.\nDefault: fabricloader, neoforge, java, mixinextras, fiber, extremesoundmuffler", Row::List(&c.forbidden_mods)),
        ("useGlobalMuffledSounds", "Use global muffled sounds?\nGlobal muffled sounds are stored in the .minecraft folder while local muffled sounds are stored in the modpack folder\nDefault: false", t(c.use_global_muffled_sounds)),
        ("lawfulAllList", "Allow the \"ALL\" sounds list to include the blacklisted sounds?\nDefault: false", t(c.lawful_all_list)),
        ("defaultMuteVolume", "Range: 0.0 ~ 0.9\nVolume set when pressed the mute button by default\nDefault: 0.0", Row::Raw(num(c.default_mute_volume))),
        ("leftButtons", "Set to true to move the muffle and play buttons to the left side of the GUI\nDefault: false", t(c.left_buttons)),
        ("showTip", "Allow Ko-Fi tip in the Muffler screen?\nDefault: true", t(c.show_tip)),
        ("useDarkTheme", "Whether or not use the dark theme\nDefault: false", t(c.use_dark_theme)),
    ]);
    section(&mut o, "Inventory button settings", false, vec![
        ("disableInventoryButton", "Disable the Muffle button in the player inventory?\nDefault: false", t(c.disable_inventory_button)),
        ("invButtonHorizontal", "Coordinates for the Muffler button in the player inventory. \nYou can change this in game by holding the RMB over the button and draging it around\nDefault: 75", n(c.inv_button_horizontal)),
        ("invButtonVertical", "Coordinates for the Muffler button in the player inventory. \nYou can change this in game by holding the RMB over the button and draging it around\nDefault: 7", n(c.inv_button_vertical)),
        ("disableCreativeInventoryButton", "Disable the Muffle button in the creative player inventory?\nDefault: false", t(c.disable_creative_inventory_button)),
        ("creativeInvButtonHorizontal", "Coordinates for the Muffler button in the creative player inventory. \nYou can change this in game by holding the RMB over the button and draging it around\nDefault: 2", n(c.creative_inv_button_horizontal)),
        ("creativeInvButtonVertical", "Coordinates for the Muffler button in the creative player inventory. \nYou can change this in game by holding the RMB over the button and draging it around\nDefault: 2", n(c.creative_inv_button_vertical)),
    ]);
    section(&mut o, "Anchor settings", true, vec![
        ("disableAnchors", "Disable the Anchors?\nDefault: false", t(c.disable_anchors)),
        ("maxAnchorRange", "Set max size for anchors (Warning: high values may cause LAG!).\nDefault: 32", n(c.max_anchor_range)),
    ]);
    o.push('}');
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_round_trips() {
        let c = Config::default();
        assert_eq!(parse(&render(&c)), Some(c));
    }
}
