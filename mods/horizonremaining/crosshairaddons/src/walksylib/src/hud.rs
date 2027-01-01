//! `core/hud/HudSpace.java` and `HudSpaces.java`: where each HUD element sits (an anchor, an offset
//! and a scale), saved under `hud` in `config/WalksyLib/walksylib.json`; and the pixel grid element
//! of `api/hud/HudElements.java`.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use mod_api::serde_json::{self, Value};

use crate::json::Json;
use crate::pixel_grid::{PixelGrid, PixelGridAnimation};

const FILE: &str = "config/WalksyLib/walksylib.json";
const SNAP: f32 = 2.5;
pub const MIN_SCALE: f32 = 0.25;
pub const MAX_SCALE: f32 = 8.0;

/// What a space is told of its element: the pixel grid it draws.
#[derive(Clone, Copy, Debug)]
pub struct Element {
    /// Grid cells each way of the frame shown.
    pub cells_w: usize,
    pub cells_h: usize,
    /// The animation's cell size in GUI pixels.
    pub size: f32,
    /// The animation's offset from the centre, the element's default.
    pub default_offset: [f32; 2],
}

impl Element {
    pub fn of(animation: &PixelGridAnimation) -> Element {
        let (cells_w, cells_h) = animation.current_frame().map_or((0, 0), |f| (f.width, f.height));
        Element {
            cells_w,
            cells_h,
            size: animation.size,
            default_offset: [animation.position[0] as f32, animation.position[1] as f32],
        }
    }

    /// `HudElements.cellPixels`.
    pub fn cell_pixels(&self, scale: f32) -> f32 {
        (self.size * scale).round().max(1.0)
    }

    pub fn width(&self, scale: f32) -> f32 {
        (self.cells_w as f32 * self.cell_pixels(scale)).max(1.0)
    }

    pub fn height(&self, scale: f32) -> f32 {
        (self.cells_h as f32 * self.cell_pixels(scale)).max(1.0)
    }

    /// `scaleStep`: one more GUI pixel to a cell.
    pub fn scale_step(&self) -> f32 {
        if self.size <= 0.0 { 1.0 } else { 1.0 / self.size }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Space {
    pub anchor_x: f32,
    pub anchor_y: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub scale: f32,
}

impl Space {
    pub fn default_of(element: &Element) -> Space {
        Space {
            anchor_x: 0.5,
            anchor_y: 0.5,
            offset_x: element.default_offset[0],
            offset_y: element.default_offset[1],
            scale: 1.0,
        }
    }

    pub fn is_default(&self, element: &Element) -> bool {
        *self == Space::default_of(element)
    }

    pub fn set_scale(&mut self, element: &Element, scale: f32) {
        let step = element.scale_step();
        let mut value = scale.clamp(MIN_SCALE, MAX_SCALE);
        if step > 0.0 {
            value = ((value / step).round() * step).max(step).min(MAX_SCALE);
        }
        self.scale = value;
    }

    /// `screenX()`, `screenY()`.
    pub fn position(&self, element: &Element, screen: [f32; 2]) -> [f32; 2] {
        let (w, h) = (element.width(self.scale), element.height(self.scale));
        [
            on_screen((self.anchor_x * (screen[0] - w)).floor() + self.offset_x, w, screen[0]),
            on_screen((self.anchor_y * (screen[1] - h)).floor() + self.offset_y, h, screen[1]),
        ]
    }

    /// `setScreenPosition`.
    pub fn set_screen_position(&mut self, element: &Element, screen: [f32; 2], at: [f32; 2]) {
        let (w, h) = (element.width(self.scale), element.height(self.scale));
        let x = on_screen(at[0], w, screen[0]);
        let y = on_screen(at[1], h, screen[1]);
        self.anchor_x = pick_anchor(x, w, screen[0]);
        self.anchor_y = pick_anchor(y, h, screen[1]);
        let snap = |v: f32| if v.abs() <= SNAP { 0.0 } else { v };
        self.offset_x = snap(half_pixel(x - (self.anchor_x * (screen[0] - w)).floor()));
        self.offset_y = snap(half_pixel(y - (self.anchor_y * (screen[1] - h)).floor()));
    }

    /// `nudge`.
    pub fn nudge(&mut self, element: &Element, screen: [f32; 2], dx: f32, dy: f32) {
        let (w, h) = (element.width(self.scale), element.height(self.scale));
        let ax = (self.anchor_x * (screen[0] - w)).floor();
        let ay = (self.anchor_y * (screen[1] - h)).floor();
        let x = on_screen(ax + self.offset_x + dx, w, screen[0]);
        let y = on_screen(ay + self.offset_y + dy, h, screen[1]);
        self.offset_x = half_pixel(x - ax);
        self.offset_y = half_pixel(y - ay);
    }
}

fn half_pixel(v: f32) -> f32 {
    (v * 2.0).round() / 2.0
}

fn pick_anchor(position: f32, size: f32, screen: f32) -> f32 {
    let from_start = position.abs();
    let from_end = (screen - size - position).abs();
    let from_centre = (position + size / 2.0 - screen / 2.0).abs();
    if from_centre <= from_start && from_centre <= from_end {
        0.5
    } else if from_start <= from_end {
        0.0
    } else {
        1.0
    }
}

fn on_screen(position: f32, size: f32, screen: f32) -> f32 {
    let slack = screen - size;
    position.min(slack.max(0.0)).max(slack.min(0.0))
}

fn snap_anchor(anchor: f32) -> f32 {
    if anchor <= 0.25 {
        0.0
    } else if anchor >= 0.75 {
        1.0
    } else {
        0.5
    }
}

#[derive(Default)]
struct Store {
    loaded: bool,
    /// Spaces that were saved or moved, by id.
    spaces: BTreeMap<String, Space>,
    dirty: bool,
    /// `FavoriteColors`: the picker's saved colours, newest first.
    favorites: Vec<i32>,
}

static STORE: Mutex<Store> = Mutex::new(Store { loaded: false, spaces: BTreeMap::new(), dirty: false, favorites: Vec::new() });

fn store() -> MutexGuard<'static, Store> {
    let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
    if !store.loaded {
        store.loaded = true;
        if let Some(list) = read_root().and_then(|r| r.get("favoriteColors").and_then(Value::as_array).cloned()) {
            store.favorites = list.iter().filter_map(Value::as_i64).map(|v| v as i32).collect();
        }
        if let Some(root) = read_root()
            && let Some(hud) = root.get("hud").and_then(Value::as_object)
        {
            for (id, entry) in hud {
                let number = |k: &str, d: f32| entry.get(k).and_then(Value::as_f64).map_or(d, |v| v as f32);
                if entry.get("anchorX").is_none() && entry.get("offsetX").is_none() {
                    continue;
                }
                store.spaces.insert(
                    id.clone(),
                    Space {
                        anchor_x: snap_anchor(number("anchorX", 0.5)),
                        anchor_y: snap_anchor(number("anchorY", 0.5)),
                        offset_x: number("offsetX", 0.0),
                        offset_y: number("offsetY", 0.0),
                        scale: number("scale", 1.0).clamp(MIN_SCALE, MAX_SCALE),
                    },
                );
            }
        }
    }
    store
}

fn read_root() -> Option<Value> {
    serde_json::from_slice(&std::fs::read(FILE).ok()?).ok()
}

/// The space of the element `id`.
pub fn get(id: &str, element: &Element) -> Space {
    store().spaces.get(id).copied().unwrap_or_else(|| Space::default_of(element))
}

pub fn set(id: &str, space: Space) {
    let mut store = store();
    if store.spaces.get(id) != Some(&space) {
        store.spaces.insert(id.to_string(), space);
        store.dirty = true;
    }
}

/// `HudSpace.reset`.
pub fn reset(id: &str, element: &Element) {
    let space = Space::default_of(element);
    let mut store = store();
    if store.spaces.get(id).is_some_and(|s| *s != space) {
        store.spaces.insert(id.to_string(), space);
        store.dirty = true;
    }
}

fn to_json(value: &Value) -> Json {
    match value {
        Value::Object(o) => Json::Obj(o.iter().map(|(k, v)| (k.clone(), to_json(v))).collect()),
        Value::Array(a) => Json::Arr(a.iter().map(to_json).collect()),
        Value::Bool(b) => Json::Bool(*b),
        Value::String(s) => Json::Str(s.clone()),
        Value::Number(n) => match n.as_i64() {
            Some(i) => Json::Int(i),
            None => Json::Float(n.as_f64().unwrap_or(0.0)),
        },
        Value::Null => Json::Str(String::new()),
    }
}

pub fn favorites() -> Vec<i32> {
    store().favorites.clone()
}

pub fn add_favorite(argb: i32) {
    let mut list = favorites();
    list.retain(|c| *c != argb);
    list.insert(0, argb);
    list.truncate(11);
    write_favorites(list);
}

pub fn remove_favorite(index: usize) {
    let mut list = favorites();
    if index < list.len() {
        list.remove(index);
        write_favorites(list);
    }
}

fn root_entries(without: &str) -> Vec<(String, Json)> {
    let mut root: Vec<(String, Json)> = match read_root() {
        Some(Value::Object(o)) => o.iter().filter(|(k, _)| *k != without).map(|(k, v)| (k.clone(), to_json(v))).collect(),
        _ => vec![("format".into(), Json::Int(2)), ("categories".into(), Json::Obj(Vec::new()))],
    };
    root.sort_by_key(|(k, _)| if k == "format" { 0 } else { 1 });
    root
}

fn write_root(root: Vec<(String, Json)>) {
    if let Some(dir) = std::path::Path::new(FILE).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(FILE, Json::Obj(root).write()) {
        eprintln!("[walksylib] could not write {FILE}: {e}");
    }
}

fn write_favorites(list: Vec<i32>) {
    let mut root = root_entries("favoriteColors");
    root.push(("favoriteColors".into(), Json::Arr(list.iter().map(|&c| Json::Int(c as i64)).collect())));
    store().favorites = list;
    write_root(root);
}

/// `HudSpaces.save`: writes only when a space has changed. `all` are the registered elements.
pub fn save(all: &[(String, Element)]) {
    let mut store = store();
    if !store.dirty {
        return;
    }
    store.dirty = false;
    let mut root = root_entries("hud");
    let hud = all
        .iter()
        .map(|(id, element)| {
            let s = store.spaces.get(id).copied().unwrap_or_else(|| Space::default_of(element));
            let entry = Json::Obj(vec![
                ("anchorX".into(), Json::Float(s.anchor_x as f64)),
                ("anchorY".into(), Json::Float(s.anchor_y as f64)),
                ("offsetX".into(), Json::Float(s.offset_x as f64)),
                ("offsetY".into(), Json::Float(s.offset_y as f64)),
                ("scale".into(), Json::Float(s.scale as f64)),
            ]);
            (id.clone(), entry)
        })
        .collect();
    root.push(("hud".into(), Json::Obj(hud)));
    write_root(root);
}

/// `ProgressPixelGridHud.crop`: the first `progress` of the columns that hold cells.
pub fn crop(frame: &PixelGrid, progress: f32) -> Option<PixelGrid> {
    let mut min_x = usize::MAX;
    let mut max_x: Option<usize> = None;
    for gy in 0..frame.height {
        for gx in 0..frame.width {
            if frame.get_color(gx, gy) != 0 {
                min_x = min_x.min(gx);
                max_x = Some(max_x.map_or(gx, |m| m.max(gx)));
            }
        }
    }
    let max_x = max_x?;
    let span = max_x - min_x + 1;
    let columns = ((progress.clamp(0.0, 1.0) * span as f32).ceil() as usize).max(1);
    if columns >= span {
        return Some(frame.clone());
    }
    let cutoff = min_x + columns;
    let mut out = frame.clone();
    for row in out.pixels.iter_mut() {
        for cell in row.iter_mut().skip(cutoff) {
            *cell = 0;
        }
    }
    Some(out)
}

/// The lit cells of a grid as runs `(column, row, length, colour)`, row by row.
pub fn runs(grid: &PixelGrid) -> Vec<(usize, usize, usize, i32)> {
    let mut out = Vec::new();
    for gy in 0..grid.height {
        let mut gx = 0;
        while gx < grid.width {
            let color = grid.get_color(gx, gy);
            if color == 0 {
                gx += 1;
                continue;
            }
            let start = gx;
            while gx < grid.width && grid.get_color(gx, gy) == color {
                gx += 1;
            }
            out.push((start, gy, gx - start, color));
        }
    }
    out
}
