//! `CameraPresetManager`: saved free camera views, per world, in `config/tweakeroo/<world>.json`.

use std::sync::{Mutex, MutexGuard};

use mod_api::ClientHost;

use crate::malilib::json::Json;
use crate::{flags, freecam};

/// A camera's eyes above its feet (`CameraEntity` is a standing player).
const EYE: f64 = 1.62;

#[derive(Clone, PartialEq)]
pub struct Preset {
    pub id: i64,
    pub name: String,
    pub dim: String,
    /// The camera's feet.
    pub pos: [f64; 3],
    pub yaw: f64,
    pub pitch: f64,
}

impl Preset {
    fn block(&self) -> [i64; 3] {
        self.pos.map(|v| v.floor() as i64)
    }
    fn dim_path(&self) -> &str {
        self.dim.split_once(':').map_or(&self.dim, |d| d.1)
    }
    /// `toShortString`.
    pub fn short(&self) -> String {
        let [x, y, z] = self.block();
        format!("[#{:02}] {}: ({x}, {y}, {z})", self.id, self.dim_path())
    }
    /// `toShortStringStyled`.
    pub fn styled(&self) -> String {
        let [x, y, z] = self.block();
        format!(
            "[\u{a7}b#{:02}\u{a7}r, \u{a7}a{}\u{a7}r] \u{a7}e{}:\u{a7}r ({x}, {y}, {z})",
            self.id,
            self.name,
            self.dim_path()
        )
    }
}

#[derive(Default)]
struct Store {
    file: String,
    list: Vec<Preset>,
    /// `lastPreset` (0 for none) and `activePreset`.
    last: i64,
    active: i64,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

/// `StringUtils.getStorageFileName(true, ..)`: the connected world's or server's file.
fn file_of(host: &dyn ClientHost) -> Option<String> {
    let server = host.client_session().client_server()?;
    let name = if server.integrated_local {
        let level = server.name.or(server.save_folder)?;
        level.chars().filter(|c| !"\\/:*?\"<>|\0".contains(*c)).collect::<String>()
    } else {
        server.address.map_or_else(|| "tweakeroo_default".to_string(), |a| a.replace(':', "_"))
    };
    Some(format!("config/tweakeroo/{name}.json"))
}

fn number(v: Option<&Json>) -> Option<f64> {
    match v? {
        Json::Num(n) => n.parse().ok(),
        _ => None,
    }
}

fn text(v: Option<&Json>) -> Option<String> {
    match v? {
        Json::Str(s) => Some(s.clone()),
        _ => None,
    }
}

fn parse(entry: &Json) -> Option<Preset> {
    let pos = match entry.get("pos")? {
        Json::Arr(a) if a.len() == 3 => [number(a.first())?, number(a.get(1))?, number(a.get(2))?],
        _ => return None,
    };
    Some(Preset {
        id: number(entry.get("id"))? as i64,
        name: text(entry.get("name"))?,
        dim: text(entry.get("dim"))?,
        pos,
        yaw: number(entry.get("yaw"))?,
        pitch: number(entry.get("pitch"))?,
    })
}

fn load(file: String) -> Store {
    let list = std::fs::read_to_string(&file)
        .ok()
        .and_then(|s| Json::parse(&s))
        .and_then(|root| match root.get("camera_presets").and_then(|c| c.get("list")) {
            Some(Json::Arr(a)) => Some(a.iter().filter_map(parse).collect()),
            _ => None,
        })
        .unwrap_or_default();
    Store { file, list, last: 0, active: 0 }
}

impl Store {
    fn save(&self) {
        let mut root = std::fs::read_to_string(&self.file)
            .ok()
            .and_then(|s| Json::parse(&s))
            .unwrap_or_else(|| Json::Obj(Vec::new()));
        let list = self
            .list
            .iter()
            .map(|p| {
                let mut o = Json::Obj(Vec::new());
                o.set("id", Json::Num(p.id.to_string()));
                o.set("name", Json::Str(p.name.clone()));
                o.set("dim", Json::Str(p.dim.clone()));
                o.set("pos", Json::Arr(p.pos.iter().map(|v| Json::Num(v.to_string())).collect()));
                o.set("yaw", Json::Num(p.yaw.to_string()));
                o.set("pitch", Json::Num(p.pitch.to_string()));
                o
            })
            .collect();
        root.child("camera_presets").set("list", Json::Arr(list));
        if let Some(dir) = std::path::Path::new(&self.file).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&self.file, root.write());
    }

    fn get(&self, id: i64) -> Option<&Preset> {
        self.list.iter().find(|p| p.id == id)
    }

    fn put(&mut self, preset: Preset) {
        self.list.retain(|p| p.id != preset.id);
        self.list.push(preset);
        self.list.sort_by_key(|p| p.id);
        self.save();
    }

    fn next_id(&self) -> i64 {
        (1..).find(|i| self.get(*i).is_none()).unwrap_or(1)
    }

    /// `cycle`: the preset of `dim` after the last one, wrapping.
    fn cycle(&mut self, dim: &str) -> Option<Preset> {
        let here: Vec<&Preset> = self.list.iter().filter(|p| p.dim == dim).collect();
        let first = *here.first()?;
        let next = match here.iter().position(|p| p.id == self.last) {
            None if self.last == 0 => first,
            None => *here.last()?,
            Some(i) if i + 1 < here.len() => here[i + 1],
            // The only one is not recalled onto itself.
            Some(_) if here.len() == 1 => return None,
            Some(_) => first,
        };
        let next = next.clone();
        self.last = next.id;
        Some(next)
    }
}

fn store(host: &dyn ClientHost) -> Option<MutexGuard<'static, Option<Store>>> {
    let file = file_of(host)?;
    let mut guard = STORE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.as_ref().is_none_or(|s| s.file != file) {
        *guard = Some(load(file));
    }
    Some(guard)
}

/// The camera: the free one while it is up, else the player: feet, eyes, yaw, pitch.
fn camera(host: &dyn ClientHost) -> Option<([f64; 3], [f64; 3], f64, f64)> {
    if let Some((eye, yaw, pitch)) = freecam::pose(1.0) {
        return Some(([eye[0], eye[1] - EYE, eye[2]], eye, yaw, pitch));
    }
    let player = host.local_player()?.entity();
    let feet = player.position_at(host, 1.0)?;
    let eye = player.eye_position(host)?;
    let [yaw, pitch] = host.local_rotation()?;
    Some((feet, eye, f64::from(yaw), f64::from(pitch)))
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt() < 0.75 && (a[1] - b[1]).abs() < 0.75
}

/// `recallPreset`: false when the camera is already there.
fn recall(host: &dyn ClientHost, preset: &Preset) -> bool {
    if let Some((feet, _, yaw, pitch)) = camera(host)
        && feet == preset.pos
        && yaw == preset.yaw
        && pitch == preset.pitch
    {
        return false;
    }
    let eye = [preset.pos[0], preset.pos[1] + EYE, preset.pos[2]];
    if flags::tweak(crate::options::tw::FREE_CAMERA) && freecam::active() {
        freecam::jump(eye, preset.yaw, preset.pitch);
    } else {
        freecam::start_at(eye, preset.yaw, preset.pitch);
        flags::set_tweak(crate::options::tw::FREE_CAMERA, true);
    }
    true
}

/// The last preset recalled in `dimension` (for `freeCameraActivateLastPreset`): eyes, yaw, pitch.
pub fn last_view(host: &dyn ClientHost) -> Option<([f64; 3], f64, f64)> {
    let guard = store(host)?;
    let s = guard.as_ref()?;
    let p = s.get(s.last).filter(|p| p.dim == host.dimension())?;
    Some(([p.pos[0], p.pos[1] + EYE, p.pos[2]], p.yaw, p.pitch))
}

/// `updateActiveFreeCamPreset`, after the camera moved.
pub fn live_update(host: &dyn ClientHost) {
    if !flags::bool("freeCameraLiveUpdatePreset") {
        return;
    }
    let Some((eye, yaw, pitch)) = freecam::pose(1.0) else { return };
    let Some(mut guard) = store(host) else { return };
    let Some(s) = guard.as_mut() else { return };
    let Some(active) = s.get(s.active).cloned() else { return };
    // The Java keeps the camera's eyes here, though a new preset keeps its feet.
    let moved = Preset { pos: eye, yaw, pitch, ..active.clone() };
    if moved != active {
        s.put(moved);
    }
}

/// The preset hotkeys.
pub fn hotkey(host: &dyn ClientHost, name: &str) {
    let dim = host.dimension().to_string();
    let Some((feet, eye, yaw, pitch)) = camera(host) else { return };
    let Some(mut guard) = store(host) else { return };
    let Some(s) = guard.as_mut() else { return };
    match name {
        "freeCameraPresetAdd" => {
            let id = s.next_id();
            let preset = Preset { id, name: format!("Preset {id}"), dim, pos: feet, yaw, pitch };
            let taken = s
                .list
                .iter()
                .any(|p| p.dim == preset.dim && p.pos == preset.pos && p.yaw == preset.yaw && p.pitch == preset.pitch);
            if taken {
                flags::message("\u{a7}cPreset is already saved; you cannot save it twice.\u{a7}r".into());
            } else {
                flags::message(format!("Preset added: \u{a7}a{}\u{a7}r", preset.short()));
                s.put(preset);
            }
        }
        "freeCameraPresetDelete" => {
            let at = s.list.iter().find(|p| {
                p.dim == dim
                    && (near(p.pos, eye) || near(p.pos, feet))
                    && (p.yaw - yaw).abs() < 35.0
                    && (p.pitch - pitch).abs() < 35.0
            });
            match at.cloned() {
                Some(preset) => {
                    s.list.retain(|p| p.id != preset.id);
                    s.save();
                    flags::message(format!("Preset deleted: \u{a7}c{}\u{a7}r", preset.short()));
                }
                None => flags::message("\u{a7}cPreset '\u{a7}a00\u{a7}c' not found.\u{a7}r".into()),
            }
        }
        "freeCameraPresetDeleteAll" => {
            s.list.retain(|p| p.dim != dim);
            s.last = 0;
            s.save();
            flags::message(format!("Deleted all presets from dimension: '\u{a7}a{dim}\u{a7}r'"));
        }
        "freeCameraPresetCycle" => {
            let Some(preset) = s.cycle(&dim) else {
                flags::message("\u{a7}cNo presets to cycle to.\u{a7}r".into());
                return;
            };
            drop(guard);
            if recall(host, &preset) {
                if let Some(s) = STORE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                    s.active = preset.id;
                }
                flags::message(format!("Free Camera Preset [\u{a7}b#{:02}, {}\u{a7}r] recalled", preset.id, preset.name));
            } else {
                flags::message(format!(
                    "\u{a7}6Preset '\u{a7}a{:02}\u{a7}6' already matches the current camera entities' view.\u{a7}r",
                    preset.id
                ));
            }
        }
        _ => {}
    }
}

// What `GuiCameraPresetEditor` and its rows do.

pub fn all(host: &dyn ClientHost) -> Vec<Preset> {
    store(host).and_then(|g| g.as_ref().map(|s| s.list.clone())).unwrap_or_default()
}

fn edit(host: &dyn ClientHost, f: impl FnOnce(&mut Store)) {
    if let Some(mut guard) = store(host)
        && let Some(s) = guard.as_mut()
    {
        f(s);
        s.save();
    }
}

pub fn remove(host: &dyn ClientHost, id: i64) {
    edit(host, |s| s.list.retain(|p| p.id != id));
}

/// "Clear": the shown presets (`None`: every dimension).
pub fn clear(host: &dyn ClientHost, dim: Option<&str>) {
    edit(host, |s| {
        s.list.retain(|p| dim.is_some_and(|d| p.dim != d));
        s.last = 0;
    });
}

pub fn rename(host: &dyn ClientHost, id: i64, name: &str) {
    // `fixPresetName`.
    let name: String = name.chars().filter(|c| !"[],".contains(*c)).collect();
    edit(host, |s| {
        if let Some(p) = s.list.iter_mut().find(|p| p.id == id) {
            p.name = if name.is_empty() { format!("Preset {id}") } else { name };
        }
    });
}

pub fn set_here(host: &dyn ClientHost, id: i64) {
    let Some((feet, _, yaw, pitch)) = camera(host) else { return };
    edit(host, |s| {
        if let Some(p) = s.list.iter_mut().find(|p| p.id == id) {
            (p.pos, p.yaw, p.pitch) = (feet, yaw, pitch);
        }
    });
}

/// A row's "Recall": the message to show.
pub fn recall_id(host: &dyn ClientHost, id: i64) -> String {
    let Some(preset) = all(host).into_iter().find(|p| p.id == id) else { return String::new() };
    if preset.dim != host.dimension() {
        return format!(
            "\u{a7}cPreset [\u{a7}b#{:02}, {}\u{a7}r\u{a7}c] is not in the same dimension.\u{a7}r",
            preset.id, preset.name
        );
    }
    if !recall(host, &preset) {
        return format!(
            "\u{a7}6Preset '\u{a7}a{:02}\u{a7}6' already matches the current camera entities' view.\u{a7}r",
            preset.id
        );
    }
    if let Some(s) = STORE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        (s.last, s.active) = (preset.id, preset.id);
    }
    format!("Free Camera Preset [\u{a7}b#{:02}, {}\u{a7}r] recalled", preset.id, preset.name)
}

/// Where a line of `#fc`'s answers goes.
enum Line {
    Chat(String),
    Action(String),
}

/// The names and aliases of `FcCommand.Sub`, with its help line and whether it needs arguments.
const SUBS: [(&str, &[&str], bool, &str); 9] = [
    ("add", &["a", "new"], false, "  add [Name] -- Adds a new preset at your location, in this dimension."),
    ("set", &["s", "update", "upd"], true, "  set [id] -- Set/Update an existing preset with your current location."),
    ("del", &["d", "delete"], true, "  del [id] -- Delete a preset."),
    ("del_all", &["da", "del-all"], false, "  del_all -- Delete all presets in this dimension."),
    ("list", &["l", "lst"], false, "  list -- List all saved presets in your dimension."),
    ("rename", &["n", "ren"], true, "  rename [id] [Name] -- Rename a preset with a new name."),
    ("recall", &["r", "rec", "goto", "go"], true, "  recall [id] -- Recall a preset, and activate Free Cam there."),
    ("cycle", &["c", "cyc"], false, "  cycle [id] -- Cycle through all of the saved presets, activating Free Cam at each."),
    ("help", &["h", "hlp"], false, "  help [sub] -- Displays help."),
];

const BAD_OPERATION: &str = "\u{a7}cInvalid preset operation given.  Try using '\u{a7}b#fc help\u{a7}r\u{a7}c'.\u{a7}r";
const TOO_FEW: &str = "\u{a7}cNot enough args have been given.  Try using '\u{a7}b#fc help\u{a7}r\u{a7}c'.\u{a7}r";

fn sub(name: &str) -> Option<usize> {
    SUBS.iter().position(|s| s.0.eq_ignore_ascii_case(name) || s.1.iter().any(|a| a.eq_ignore_ascii_case(name)))
}

fn matches_camera(id: i64) -> Line {
    Line::Chat(format!("\u{a7}6Preset '\u{a7}a{id:02}\u{a7}6' already matches the current camera entities' view.\u{a7}r"))
}

/// `recallPreset` and the answer either way.
fn recall_line(host: &dyn ClientHost, preset: &Preset) -> Line {
    if !recall(host, preset) {
        return matches_camera(preset.id);
    }
    if let Some(s) = STORE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        (s.last, s.active) = (preset.id, preset.id);
    }
    let camera = flags::opt("tweakFreeCamera").pretty;
    Line::Action(format!("{camera} Preset [\u{a7}b#{:02}, {}\u{a7}r] recalled", preset.id, preset.name))
}

fn run(host: &dyn ClientHost, args: &[&str]) -> Vec<Line> {
    let Some(first) = args.first() else {
        // A bare `#fc` flips the free camera.
        let on = !flags::tweak(crate::options::tw::FREE_CAMERA);
        flags::set_tweak(crate::options::tw::FREE_CAMERA, on);
        let status = if on { "\u{a7}aON\u{a7}r" } else { "\u{a7}cOFF\u{a7}r" };
        return vec![Line::Action(format!("Toggled {} {status}", flags::opt("tweakFreeCamera").pretty))];
    };
    let Some(which) = sub(first) else { return vec![Line::Chat(BAD_OPERATION.into())] };
    let (name, _, needs_args, _) = SUBS[which];
    let args = &args[1..];
    if needs_args && args.is_empty() {
        return vec![Line::Chat(TOO_FEW.into())];
    }
    let dim = host.dimension().to_string();
    // The id the first argument names, or the complaint about it.
    let id = |arg: &str| {
        arg.parse::<i64>()
            .map_err(|_| Line::Chat(format!("\u{a7}cPreset '\u{a7}a{arg}\u{a7}c' is not a valid number.\u{a7}r")))
    };
    let missing = |id: i64| Line::Chat(format!("\u{a7}cPreset '\u{a7}a{id:02}\u{a7}c' not found.\u{a7}r"));
    if name == "help" {
        let header = Line::Chat("#fc (FreeCam Presets) Help --".into());
        let which: Vec<usize> = match args.first() {
            Some(a) => match sub(a) {
                Some(i) => vec![i],
                None => return vec![Line::Chat(BAD_OPERATION.into())],
            },
            None => (0..SUBS.len()).collect(),
        };
        let mut lines = vec![header];
        for i in which {
            lines.push(Line::Chat(SUBS[i].3.into()));
            lines.push(Line::Chat(format!("    (Alias(s): [{}])", SUBS[i].1.join(", "))));
        }
        return lines;
    }
    let view = camera(host);
    let Some(mut guard) = store(host) else { return Vec::new() };
    let Some(s) = guard.as_mut() else { return Vec::new() };
    match name {
        "add" => {
            let Some((feet, _, yaw, pitch)) = view else { return Vec::new() };
            let new = s.next_id();
            // `fixPresetName`.
            let given: String = args.join(" ").chars().filter(|c| !"[],".contains(*c)).collect();
            let preset = Preset {
                id: new,
                name: if args.is_empty() { format!("Preset {new}") } else { given },
                dim,
                pos: feet,
                yaw,
                pitch,
            };
            if s.list.iter().any(|p| p.dim == preset.dim && p.pos == preset.pos && p.yaw == preset.yaw && p.pitch == preset.pitch) {
                return vec![Line::Chat("\u{a7}cPreset is already saved; you cannot save it twice.\u{a7}r".into())];
            }
            let line = Line::Action(format!("Preset added: \u{a7}a{}\u{a7}r", preset.short()));
            s.put(preset);
            vec![line]
        }
        "set" => match id(args[0]) {
            Err(line) => vec![line],
            Ok(n) => {
                let Some(old) = s.get(n).cloned() else { return vec![missing(n)] };
                // The Java updates with the camera's eyes, though `add` keeps its feet.
                let Some((_, eye, yaw, pitch)) = view else { return Vec::new() };
                let preset = Preset { dim, pos: eye, yaw, pitch, ..old };
                let line = Line::Action(format!("Preset updated: \u{a7}a{}\u{a7}r", preset.short()));
                s.put(preset);
                vec![line]
            }
        },
        "del" => match id(args[0]) {
            Err(line) => vec![line],
            Ok(n) => {
                let Some(old) = s.get(n).cloned() else { return vec![missing(n)] };
                s.list.retain(|p| p.id != n);
                s.save();
                vec![Line::Action(format!("Preset deleted: \u{a7}c{}\u{a7}r", old.short()))]
            }
        },
        "del_all" => {
            let before = s.list.len();
            s.list.retain(|p| p.dim != dim);
            if s.list.len() == before {
                return Vec::new();
            }
            s.last = 0;
            s.save();
            vec![Line::Action(format!("Deleted all presets from dimension: '\u{a7}a{dim}\u{a7}r'"))]
        }
        "list" => {
            let here: Vec<Line> = s.list.iter().filter(|p| p.dim == dim).map(|p| Line::Chat(format!("\u{a7}b{}\u{a7}r", p.short()))).collect();
            if here.is_empty() { vec![Line::Chat("\u{a7}cPreset list is empty.\u{a7}r".into())] } else { here }
        }
        "rename" => match id(args[0]) {
            Err(line) => vec![line],
            Ok(n) => {
                let Some(old) = s.get(n).cloned() else { return vec![missing(n)] };
                if args.len() < 2 {
                    return vec![Line::Chat(TOO_FEW.into())];
                }
                let mut new: String = args[1..].join(" ").chars().filter(|c| !"[],".contains(*c)).collect();
                if new.is_empty() {
                    new = format!("Preset {n}");
                }
                let line = Line::Action(format!("Preset renamed: \u{a7}a{n:02}\u{a7}r ('\u{a7}c{}\u{a7}r' -> '\u{a7}a{new}\u{a7}r')", old.name));
                s.put(Preset { name: new, ..old });
                vec![line]
            }
        },
        "recall" => match id(args[0]) {
            Err(line) => vec![line],
            Ok(n) => {
                let Some(preset) = s.get(n).cloned() else { return vec![missing(n)] };
                if preset.dim != dim {
                    return vec![Line::Chat(format!(
                        "\u{a7}cPreset [\u{a7}b#{:02}, {}\u{a7}r\u{a7}c] is not in the same dimension.\u{a7}r",
                        preset.id, preset.name
                    ))];
                }
                drop(guard);
                vec![recall_line(host, &preset)]
            }
        },
        "cycle" => {
            let preset = match args.first() {
                None => s.cycle(&dim),
                Some(a) => match id(a) {
                    Err(line) => return vec![line],
                    Ok(n) => {
                        let found = s.get(n).cloned();
                        if found.is_some() {
                            s.last = n;
                        }
                        found
                    }
                },
            };
            drop(guard);
            match preset {
                Some(preset) => vec![recall_line(host, &preset)],
                None => vec![Line::Chat("\u{a7}cNo presets to cycle to.\u{a7}r".into())],
            }
        }
        _ => Vec::new(),
    }
}

/// `FcCommand`: a chat line beginning `#fc` is the mod's, not the server's. False for any other.
pub fn command(host: &mut dyn ClientHost, message: &str) -> bool {
    let mut words = message.split_whitespace();
    if words.next() != Some("#fc") {
        return false;
    }
    let args: Vec<&str> = words.collect();
    for line in run(host, &args) {
        match line {
            Line::Chat(text) => {
                let _ = host.chat_line(mod_api::Text::literal(text));
            }
            Line::Action(text) => flags::message(text),
        }
    }
    true
}
