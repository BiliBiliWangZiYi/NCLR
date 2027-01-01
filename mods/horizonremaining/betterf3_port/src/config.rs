//! `GeneralOptions`, the two module lists and `ModConfigFile` (`config/betterf3.json`), written
//! the way night-config's `FancyJsonWriter` writes it: tabs, `", "` between array items, and the
//! keys in the order Java's `HashMap` hands them out.

use std::sync::Mutex;

use mod_api::serde_json::Value;

use crate::modules::{Kind, Module};

const PATH: &str = "config/betterf3.json";

#[derive(Clone, PartialEq)]
pub struct General {
    pub disable_mod: bool,
    pub auto_f3: bool,
    pub space_modules: bool,
    pub shadow_text: bool,
    pub animations: bool,
    pub animation_speed: f64,
    pub font_scale: f64,
    pub background_color: i32,
    pub hide_debug_crosshair: bool,
    pub hide_sidebar: bool,
    pub hide_bossbar: bool,
    pub always_profiler: bool,
    pub always_tps: bool,
    pub always_ping: bool,
    pub performance_optimizations: bool,
}

impl Default for General {
    fn default() -> Self {
        General {
            disable_mod: false,
            auto_f3: false,
            space_modules: false,
            shadow_text: true,
            animations: true,
            animation_speed: 1.0,
            font_scale: 1.0,
            background_color: 0x6F50_5050,
            hide_debug_crosshair: false,
            hide_sidebar: true,
            hide_bossbar: true,
            always_profiler: false,
            always_tps: false,
            always_ping: false,
            performance_optimizations: true,
        }
    }
}

#[derive(Clone, Default)]
pub struct Config {
    pub general: General,
    pub left: Vec<Module>,
    pub right: Vec<Module>,
}

/// `BetterF3Fabric.onInitializeClient`'s modules.
fn defaults() -> Config {
    use Kind::*;
    let left = [Minecraft, Fps, Graphics, Server, Coords, Chunks, Location, Entity, Sound, Help, Empty, MiscLeft];
    let right = [System, MiscRight, Empty, Target];
    Config {
        general: General::default(),
        left: left.into_iter().map(Module::new).collect(),
        right: right.into_iter().map(Module::new).collect(),
    }
}

static CONFIG: Mutex<Option<Config>> = Mutex::new(None);

pub fn with<R>(f: impl FnOnce(&mut Config) -> R) -> R {
    let mut guard = CONFIG.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    f(guard.get_or_insert_with(load))
}

pub fn general() -> General {
    with(|c| c.general.clone())
}

fn color(m: &Value, key: &str, default: u32) -> u32 {
    m.get(key).and_then(Value::as_i64).map_or(default, |n| (n as u32) & 0xFF_FFFF)
}

/// `BaseModule.loadConfig` and each module's `loadModuleConfig`.
fn load_module(m: &mut Module, v: &Value) {
    if let Some(lines) = v.get("lines").and_then(Value::as_object) {
        for (id, on) in lines {
            if let (Some(i), Some(on)) = (m.kind.line_ids().iter().position(|l| l == id), on.as_bool()) {
                m.lines[i] = on;
            }
        }
    }
    let (name, value) = m.kind.default_colors();
    m.name_color = color(v, "name_color", name);
    m.value_color = color(v, "value_color", value);
    for (i, (key, _, default)) in m.kind.extra_colors().iter().enumerate() {
        m.extra[i] = color(v, key, *default);
    }
    if m.kind == Kind::Empty {
        m.empty_lines = v.get("empty_lines").and_then(Value::as_i64).map_or(1, |n| n as i32);
    }
    if m.kind == Kind::System {
        m.memory_color_toggle = v.get("memory_color_toggle").and_then(Value::as_bool).unwrap_or(true);
        m.time_format = v.get("time_format").and_then(Value::as_str).unwrap_or("HH:mm:ss").to_owned();
    }
    m.enabled = v.get("enabled").and_then(Value::as_bool).unwrap_or(true);
}

fn load_general(g: &mut General, v: &Value) {
    let d = General::default();
    let b = |k: &str, d: bool| v.get(k).and_then(Value::as_bool).unwrap_or(d);
    let n = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d);
    *g = General {
        disable_mod: b("disable_mod", d.disable_mod),
        auto_f3: b("auto_start", d.auto_f3),
        space_modules: b("space_modules", d.space_modules),
        shadow_text: b("shadow_text", d.shadow_text),
        animations: b("animations", d.animations),
        animation_speed: n("animationSpeed", d.animation_speed),
        font_scale: n("fontScale", d.font_scale),
        background_color: v.get("background_color").and_then(Value::as_i64).map_or(d.background_color, |v| v as i32),
        hide_debug_crosshair: b("hide_debug_crosshair", d.hide_debug_crosshair),
        hide_sidebar: b("hide_sidebar", d.hide_sidebar),
        hide_bossbar: b("hide_bossbar", d.hide_bossbar),
        always_profiler: b("always_show_profiler", d.always_profiler),
        always_tps: b("always_show_tps", d.always_tps),
        always_ping: b("always_show_ping", d.always_ping),
        performance_optimizations: b("performance_optimizations", d.performance_optimizations),
    };
}

/// `ModConfigFile.load`. A missing file keeps the defaults.
fn load() -> Config {
    let mut config = defaults();
    let Ok(text) = std::fs::read_to_string(PATH) else { return config };
    let root: Value = match mod_api::serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[betterf3] Failed to load BetterF3 config from {PATH}: {e}");
            return config;
        }
    };
    let old = root.get("modules").filter(|m| m.is_object());
    if let Some(old) = old {
        for m in config.left.iter_mut().chain(config.right.iter_mut()) {
            if let Some(v) = old.get(m.kind.id()) {
                load_module(m, v);
            }
        }
    } else {
        let list = |key: &str| -> Vec<Module> {
            let entries = root.get(key).and_then(Value::as_array).into_iter().flatten();
            entries
                .filter_map(|v| {
                    let name = v.get("name")?.as_str()?;
                    let mut m = Module::new(Kind::by_id(name).unwrap_or(Kind::Empty));
                    load_module(&mut m, v);
                    Some(m)
                })
                .collect()
        };
        let (left, right) = (list("modules_left"), list("modules_right"));
        if !left.is_empty() || !right.is_empty() {
            config.left = left;
            config.right = right;
        }
    }
    if let Some(general) = root.get("general") {
        if old.is_some() {
            let templates: Vec<Module> = config.left.iter().chain(&config.right).cloned().collect();
            let order = |key: &str| -> Vec<Module> {
                let ids = general.get(key).and_then(Value::as_array).into_iter().flatten();
                ids.filter_map(|id| templates.iter().find(|m| Some(m.kind.id()) == id.as_str()).cloned()).collect()
            };
            let (left, right) = (order("modules_left_order"), order("modules_right_order"));
            if !left.is_empty() {
                config.left = left;
            }
            if !right.is_empty() {
                config.right = right;
            }
        }
        load_general(&mut config.general, general);
    }
    config
}

enum Json {
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    List(Vec<Json>),
    Map(Vec<(String, Json)>),
}

/// The iteration order of a `java.util.HashMap` holding these keys, put in this order.
fn hash_order(map: &[(String, Json)]) -> Vec<&(String, Json)> {
    let mut size = 16usize;
    while map.len() * 4 > size * 3 {
        size *= 2;
    }
    let bucket = |key: &str| {
        let h = key.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c))) as u32;
        (h ^ (h >> 16)) as usize & (size - 1)
    };
    let mut out: Vec<&(String, Json)> = map.iter().collect();
    out.sort_by_key(|(k, _)| bucket(k));
    out
}

fn write(out: &mut String, v: &Json, depth: usize) {
    let indent = |out: &mut String, depth: usize| out.extend(std::iter::repeat_n('\t', depth));
    match v {
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Int(n) => out.push_str(&n.to_string()),
        Json::Float(n) => out.push_str(&format!("{n:?}")),
        Json::Str(s) => out.push_str(&Value::String(s.clone()).to_string()),
        Json::List(items) if items.is_empty() => out.push_str("[]"),
        Json::Map(items) if items.is_empty() => out.push_str("{}"),
        Json::List(items) => {
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                indent(out, depth + 1);
                write(out, item, depth + 1);
                out.push_str(if i + 1 < items.len() { ", \n" } else { "\n" });
            }
            indent(out, depth);
            out.push(']');
        }
        Json::Map(items) => {
            out.push_str("{\n");
            for (i, (key, value)) in hash_order(items).into_iter().enumerate() {
                indent(out, depth + 1);
                write(out, &Json::Str(key.clone()), depth + 1);
                out.push_str(": ");
                write(out, value, depth + 1);
                out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
            }
            indent(out, depth);
            out.push('}');
        }
    }
}

/// `BaseModule.saveConfig`.
fn save_module(m: &Module) -> Json {
    let key = |s: &str| s.to_owned();
    let lines = m.kind.line_ids().iter().zip(&m.lines).map(|(id, on)| (key(id), Json::Bool(*on))).collect();
    let mut out = vec![
        (key("name"), Json::Str(key(m.kind.id()))),
        (key("name_color"), Json::Int(m.name_color.into())),
        (key("value_color"), Json::Int(m.value_color.into())),
    ];
    for (i, (k, _, _)) in m.kind.extra_colors().iter().enumerate() {
        out.push((key(k), Json::Int(m.extra[i].into())));
    }
    if m.kind == Kind::Empty {
        out.push((key("empty_lines"), Json::Int(m.empty_lines.into())));
    }
    if m.kind == Kind::System {
        out.push((key("memory_color_toggle"), Json::Bool(m.memory_color_toggle)));
        out.push((key("time_format"), Json::Str(m.time_format.clone())));
    }
    out.push((key("enabled"), Json::Bool(m.enabled)));
    out.push((key("lines"), Json::Map(lines)));
    Json::Map(out)
}

/// The file's text.
fn render(c: &Config) -> String {
    let g = &c.general;
    let general = [
        ("disable_mod", Json::Bool(g.disable_mod)),
        ("auto_start", Json::Bool(g.auto_f3)),
        ("space_modules", Json::Bool(g.space_modules)),
        ("shadow_text", Json::Bool(g.shadow_text)),
        ("animations", Json::Bool(g.animations)),
        ("animationSpeed", Json::Float(g.animation_speed)),
        ("fontScale", Json::Float(g.font_scale)),
        ("background_color", Json::Int(g.background_color.into())),
        ("hide_debug_crosshair", Json::Bool(g.hide_debug_crosshair)),
        ("hide_sidebar", Json::Bool(g.hide_sidebar)),
        ("hide_bossbar", Json::Bool(g.hide_bossbar)),
        ("always_show_profiler", Json::Bool(g.always_profiler)),
        ("always_show_tps", Json::Bool(g.always_tps)),
        ("always_show_ping", Json::Bool(g.always_ping)),
        ("performance_optimizations", Json::Bool(g.performance_optimizations)),
    ];
    let general = general.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
    let root = Json::Map(vec![
        ("modules_left".to_owned(), Json::List(c.left.iter().map(save_module).collect())),
        ("modules_right".to_owned(), Json::List(c.right.iter().map(save_module).collect())),
        ("general".to_owned(), Json::Map(general)),
    ]);
    let mut out = String::new();
    write(&mut out, &root, 0);
    out
}

/// `ModConfigFile.saveRunnable`.
pub fn save() {
    let text = with(|c| render(c));
    let written = std::fs::create_dir_all("config").and_then(|()| std::fs::write(PATH, text));
    if let Err(e) = written {
        eprintln!("[betterf3] Failed to save BetterF3 config to {PATH}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_text_loads_back_the_same() {
        let mut c = defaults();
        c.left.swap(0, 1);
        c.left[0].name_color = 0x123456;
        c.general.background_color = -1_000_000;
        let text = render(&c);
        let root: Value = mod_api::serde_json::from_str(&text).unwrap();
        let mut m = Module::new(Kind::Fps);
        load_module(&mut m, &root["modules_left"][0]);
        m.uid = c.left[0].uid;
        assert!(m == c.left[0]);
        assert!(text.starts_with("{\n\t\""));
        assert!(text.contains("\"background_color\": -1000000"));
    }
}
