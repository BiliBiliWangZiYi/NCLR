//! What the editor remembers, in `config/buildedit/` of the game's folder.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// The world runs in this game, not on somebody's server.
pub static OWN_WORLD: AtomicBool = AtomicBool::new(false);
/// This Horizon can draw water see-through (`native/water.rs`).
pub static WATER: AtomicBool = AtomicBool::new(false);
/// The least light, and how solid water is. On other people's servers both are as in the game:
/// there they would show more than the server's rules may allow.
pub fn light() -> f32 {
    if OWN_WORLD.load(Relaxed) { with(|c| c.min_brightness) } else { 0.0 }
}
pub fn water() -> f32 {
    if OWN_WORLD.load(Relaxed) { with(|c| c.fluid_opacity) } else { 1.0 }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Direction {
    /// Forward stays level, as in the game.
    Horizontal,
    /// Forward is where the camera looks.
    #[default]
    Camera,
}
/// The mouse button that uses tools; the other one looks around.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Hand {
    #[default]
    Left,
    Right,
}
/// A block category of the palette window.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Group {
    pub name: String,
    pub blocks: Vec<String>,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub dark: bool,
    pub panel: [u8; 4],
    pub text: [u8; 4],
    /// What is on or chosen.
    pub accent: [u8; 4],
    pub rounding: u8,
    /// How solid the panels are, from [`CLEAREST`] to 1; the bars and cards a little more so.
    pub solid: f32,
}
pub const CLEAREST: f32 = 0.6;
impl Look {
    pub fn dark() -> Self {
        Self { dark: true, panel: [31, 31, 31, 255], text: [237, 237, 237, 255], accent: [61, 127, 217, 255], rounding: 4, solid: 0.89 }
    }
    pub fn light() -> Self {
        Self { dark: false, panel: [236, 236, 236, 255], text: [28, 28, 28, 255], accent: [61, 127, 217, 255], rounding: 4, solid: 0.89 }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self::dark()
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Only bindings that differ from their defaults; "" is unbound.
    pub keys: BTreeMap<String, String>,
    #[serde(rename = "colours")]
    pub look: Look,
    pub ui_scale: f32,
    /// Percent of the game's flying speed. Named anew when the wheel stopped changing it.
    #[serde(rename = "flight_speed")]
    pub fly_speed: f64,
    /// Blocks stop the player in the editor.
    pub collide: bool,
    pub direction: Direction,
    /// 0 starts and stops at once, 1 is the slowest.
    pub momentum: f64,
    pub vanilla_movement: bool,
    /// Not the game's own flight, but by `direction` and `momentum`.
    #[serde(rename = "force_enhanced_flight")]
    pub enhanced_flight: bool,
    pub invert_rotation: bool,
    /// Kept by another name since the default became Axiom's order again, for everyone.
    #[serde(rename = "mouse_order")]
    pub tools_with: Hand,
    /// How fast the camera turns, over the game's own mouse sensitivity.
    pub turn_speed: f64,
    pub arcball_center: bool,
    /// Tool smoothing: 0 follows the mouse exactly.
    pub smoothing: f64,
    pub show_selection: bool,
    /// Ticks and lengths at the edges of a selection, and lines between its blocks.
    pub show_measures: bool,
    pub show_grid: bool,
    /// The ground in a colour for each biome.
    pub show_biomes: bool,
    /// What annotations and the ruler leave in the world, with the editor shut too.
    pub show_annotations: bool,
    pub show_ruler: bool,
    pub show_keys: bool,
    pub key_hints: bool,
    /// The tool rail at the left, and the names in it.
    pub rail: bool,
    pub rail_names: bool,
    pub min_brightness: f32,
    pub fluid_opacity: f32,
    /// A cut fills the clipboard too.
    pub cut_copies: bool,
    /// What the search started last, newest first.
    pub searched: Vec<String>,
    /// The tool that was in hand last: the editor opens with it.
    pub tool: String,
    /// The card for the first start has been closed. Named anew when the mouse changed, so it shows once more.
    #[serde(rename = "welcomed_3")]
    pub welcomed: bool,
    /// Blocks newer than this version are marked.
    pub block_version: Option<String>,
    pub recent: Vec<String>,
    /// The fonts used last.
    pub fonts: Vec<String>,
    /// Blocks by id as they were turned in the block library.
    pub properties: BTreeMap<String, String>,
    /// The end of the kind of file saved last.
    pub save_as: String,
    pub palette: Vec<Group>,
    #[serde(rename = "arrangement")]
    pub layout: Value,
    /// "Set as default" of the layout menu.
    #[serde(rename = "own_arrangement")]
    pub default_layout: Value,
    pub inventory_all: bool,
    /// Tools show their "How to".
    #[serde(rename = "how_to")]
    pub steps: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            keys: BTreeMap::new(),
            look: Look::dark(),
            ui_scale: 1.0,
            fly_speed: 100.0,
            direction: Direction::Camera,
            momentum: 0.0,
            vanilla_movement: true,
            enhanced_flight: false,
            invert_rotation: false,
            tools_with: Hand::Right,
            turn_speed: 1.0,
            arcball_center: false,
            collide: false,
            smoothing: 0.0,
            show_selection: true,
            show_measures: true,
            show_grid: false,
            show_biomes: false,
            show_annotations: true,
            show_ruler: true,
            show_keys: false,
            key_hints: true,
            rail: true,
            rail_names: true,
            min_brightness: 0.0,
            fluid_opacity: 1.0,
            cut_copies: false,
            searched: Vec::new(),
            tool: "box_select".into(),
            welcomed: false,
            block_version: None,
            recent: Vec::new(),
            fonts: Vec::new(),
            properties: BTreeMap::new(),
            save_as: "bp".into(),
            palette: Vec::new(),
            layout: Value::Null,
            default_layout: Value::Null,
            inventory_all: false,
            steps: false,
        }
    }
}

struct Kept {
    dir: PathBuf,
    now: Config,
    saved: Config,
}
static CONFIG: Mutex<Option<Kept>> = Mutex::new(None);

/// Reads or changes the settings. Never call it inside itself.
pub fn with<T>(f: impl FnOnce(&mut Config) -> T) -> T {
    let mut c = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
    let k = c.get_or_insert_with(|| Kept { dir: PathBuf::new(), now: Config::default(), saved: Config::default() });
    f(&mut k.now)
}
/// `config/buildedit/`, empty before the first frame.
pub fn dir() -> PathBuf {
    CONFIG.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|k| k.dir.clone()).unwrap_or_default()
}
pub fn load(game: &Path) {
    let dir = game.join("config").join("buildedit");
    let now = std::fs::read(dir.join("settings.json")).ok().map(|b| {
        let (now, lost) = read(&b);
        if !lost.is_empty() {
            let kept = (1..).map(|n| dir.join(if n == 1 { "settings.json.bad".to_owned() } else { format!("settings.json.bad{n}") })).find(|p| !p.exists());
            let copy = kept.map(|to| std::fs::write(&to, &b).map(|()| to));
            log::warn!("settings.json: not readable are {}; the file as it was: {copy:?}", lost.join(", "));
        }
        now
    });
    let now = now.unwrap_or_default();
    *CONFIG.lock().unwrap_or_else(|e| e.into_inner()) = Some(Kept { dir, saved: now.clone(), now });
}
/// The settings in a file, and the names of those that cannot be read: they are as at first, all
/// others are kept.
fn read(b: &[u8]) -> (Config, Vec<String>) {
    let all = match serde_json::from_slice::<Value>(b) {
        Ok(v) => v,
        Err(e) => return (Config::default(), vec![format!("the whole file ({e})")]),
    };
    if let Ok(c) = serde_json::from_value(all.clone()) {
        return (c, Vec::new());
    }
    let (Value::Object(all), Ok(mut good)) = (all, serde_json::to_value(Config::default())) else { return (Config::default(), vec!["the whole file".into()]) };
    let fits = |v: &Value| serde_json::from_value::<Config>(v.clone()).is_ok();
    let mut lost = Vec::new();
    for (name, value) in all {
        // One entry at a time where the whole does not fit.
        let old = good[&name].take();
        good[&name] = value.clone();
        if fits(&good) {
            continue;
        }
        good[&name] = old;
        match value {
            Value::Object(parts) if good[&name].is_object() => for (part, v) in parts {
                let old = good[&name].get(&part).cloned();
                good[&name][&part] = v;
                if !fits(&good) {
                    lost.push(format!("{name}.{part}"));
                    match (old, good[&name].as_object_mut()) {
                        (Some(old), Some(o)) => _ = o.insert(part, old),
                        (None, Some(o)) => _ = o.remove(&part),
                        _ => {}
                    }
                }
            },
            Value::Array(parts) if good[&name].is_array() => for (i, v) in parts.into_iter().enumerate() {
                let Some(a) = good[&name].as_array_mut() else { break };
                a.push(v);
                if !fits(&good) {
                    lost.push(format!("{name}[{i}]"));
                    _ = good[&name].as_array_mut().and_then(Vec::pop);
                }
            },
            _ => lost.push(name),
        }
    }
    (serde_json::from_value(good).unwrap_or_default(), lost)
}
/// Writes the settings if they changed.
pub fn save() {
    let mut c = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
    let Some(k) = c.as_mut().filter(|k| !k.dir.as_os_str().is_empty() && k.now != k.saved) else { return };
    match serde_json::to_vec_pretty(&k.now).map_err(|e| e.to_string()).and_then(|b| write(&k.dir.join("settings.json"), &b)) {
        Ok(()) => k.saved = k.now.clone(),
        Err(e) => log::warn!("settings.json: {e}"),
    }
}
/// Whole or not at all.
pub fn write(to: &Path, bytes: &[u8]) -> Result<(), String> {
    let part = to.with_extension("part");
    to.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&part, bytes)).and_then(|()| std::fs::rename(&part, to)).map_err(|e| e.to_string())
}
/// A name as a file name: what a file system may refuse becomes `_`, and a few letters at the end
/// tell apart names that would then be the same ("a/b" and "a:b").
pub fn file_name(name: &str) -> String {
    let s = plain_name(name);
    if s == name.trim() {
        return s;
    }
    let sum = name.trim().bytes().fold(0x811C_9DC5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    format!("{s}-{:04x}", (sum >> 16) ^ (sum & 0xFFFF))
}
/// The same without those letters, as files were named before.
pub fn plain_name(name: &str) -> String {
    let s: String = name.trim().chars().map(|c| if c.is_alphanumeric() || " -_()".contains(c) { c } else { '_' }).collect();
    if s.is_empty() { "_".into() } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_bad_value_leaves_the_others() {
        let mut c = Config { ui_scale: 1.5, recent: vec!["stone".into()], ..Config::default() };
        c.keys.insert("undo".into(), "u".into());
        c.palette = vec![Group { name: "Castle".into(), blocks: vec!["stone".into()] }];
        let mut v = serde_json::to_value(&c).unwrap();
        assert!(read(&serde_json::to_vec(&v).unwrap()).0 == c);
        v["direction"] = "Sideways".into();
        v["keys"]["redo"] = 7.into();
        v["palette"].as_array_mut().unwrap().push("nonsense".into());
        v["colours"]["accent"] = "blue".into();
        v["from_a_later_version"] = 1.into();
        let (back, mut lost) = read(&serde_json::to_vec(&v).unwrap());
        assert!(back == c, "{lost:?}");
        // Workspace feature unification can make serde_json maps insertion-ordered.
        lost.sort();
        assert_eq!(lost, ["colours.accent", "direction", "keys.redo", "palette[1]"]);
        assert_eq!(read(b"{ not json").1.len(), 1);
        assert!(read(b"[1]").0 == Config::default());
    }
    #[test]
    fn names_that_differ_get_files_that_differ() {
        assert_eq!(file_name(" Castle wall_2 "), "Castle wall_2");
        assert!(file_name("a/b") != file_name("a:b") && file_name("a/b") != file_name("a_b"));
        assert_eq!(file_name(&file_name("a/b")), file_name("a/b"));
    }
}
