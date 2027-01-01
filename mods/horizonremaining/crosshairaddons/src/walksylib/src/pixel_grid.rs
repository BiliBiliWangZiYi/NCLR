//! `api/config/value/PixelGrid.java` and `PixelGridAnimation.java`.

use mod_api::serde_json::Value;

use crate::json::Json;

/// The resolutions of a grid: 15 by 15 or 31 by 31.
pub const RESOLUTIONS: [usize; 2] = [15, 31];

/// A square grid of ARGB ints, `0` for an empty cell.
#[derive(Clone, Debug, PartialEq)]
pub struct PixelGrid {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Vec<i32>>,
}

impl PixelGrid {
    pub fn empty(cells: usize) -> PixelGrid {
        PixelGrid { width: cells, height: cells, pixels: vec![vec![0i32; cells]; cells] }
    }

    /// `PixelGrid.create().set(x, y)....build()`: a 15 by 15 grid with each listed cell white.
    pub fn from_cells(cells: &[(usize, usize)]) -> PixelGrid {
        let mut grid = PixelGrid::empty(15);
        for &(x, y) in cells {
            grid.set_color(x, y, -1);
        }
        grid
    }

    pub fn get_color(&self, x: usize, y: usize) -> i32 {
        self.pixels.get(y).and_then(|row| row.get(x)).copied().unwrap_or(0)
    }

    pub fn set_color(&mut self, x: usize, y: usize, argb: i32) {
        if let Some(cell) = self.pixels.get_mut(y).and_then(|row| row.get_mut(x)) {
            *cell = argb;
        }
    }

    /// `resizedTo` / `migrate`: the cells centred in a grid of the given size.
    pub fn resized(&self, cells: usize) -> PixelGrid {
        let mut out = PixelGrid::empty(cells);
        let ox = (cells as i64 - self.width as i64) / 2;
        let oy = (cells as i64 - self.height as i64) / 2;
        for y in 0..self.height {
            for x in 0..self.width {
                let (nx, ny) = (x as i64 + ox, y as i64 + oy);
                if nx >= 0 && ny >= 0 {
                    out.set_color(nx as usize, ny as usize, self.get_color(x, y));
                }
            }
        }
        out
    }

    fn from_json(value: &Value) -> Option<PixelGrid> {
        let width = value.get("width")?.as_u64()? as usize;
        let height = value.get("height")?.as_u64()? as usize;
        let rows = value.get("pixels")?.as_array()?;
        let mut pixels = Vec::with_capacity(rows.len());
        for row in rows {
            let row = row.as_array()?;
            pixels.push(row.iter().map(|v| v.as_i64().unwrap_or(0) as i32).collect());
        }
        let grid = PixelGrid { width, height, pixels };
        if width == height && RESOLUTIONS.contains(&width) {
            return Some(grid);
        }
        // `Resolution.nearest`
        let side = width.max(height);
        let nearest = if side.abs_diff(31) < side.abs_diff(15) { 31 } else { 15 };
        Some(grid.resized(nearest))
    }

    fn to_json(&self) -> Json {
        Json::Obj(vec![
            ("width".into(), Json::Int(self.width as i64)),
            ("height".into(), Json::Int(self.height as i64)),
            (
                "pixels".into(),
                Json::Arr(
                    self.pixels
                        .iter()
                        .map(|row| Json::Arr(row.iter().map(|&c| Json::Int(c as i64)).collect()))
                        .collect(),
                ),
            ),
        ])
    }
}

/// Frames, `animationSpeed`, `size`, the default offset from the screen's centre, and the playing
/// state (which `equals` leaves out).
#[derive(Clone, Debug)]
pub struct PixelGridAnimation {
    pub frames: Vec<PixelGrid>,
    pub animation_speed: i32,
    pub size: f32,
    pub position: [f64; 2],
    current_frame: usize,
    tick_counter: i32,
    has_played_once: bool,
}

impl PartialEq for PixelGridAnimation {
    fn eq(&self, other: &Self) -> bool {
        self.animation_speed == other.animation_speed
            && self.position == other.position
            && self.size == other.size
            && self.frames == other.frames
    }
}

impl PixelGridAnimation {
    /// `new PixelGridAnimation(grids...).offset(x, y).animationSpeed(speed)`.
    pub fn new(mut frames: Vec<PixelGrid>, offset: [f64; 2], animation_speed: i32) -> PixelGridAnimation {
        if frames.is_empty() {
            frames.push(PixelGrid::empty(15));
        }
        PixelGridAnimation {
            frames,
            animation_speed,
            size: 1.0,
            position: offset,
            current_frame: 0,
            tick_counter: 0,
            has_played_once: false,
        }
    }

    pub fn current_index(&self) -> usize {
        self.current_frame.min(self.frames.len().saturating_sub(1))
    }

    pub fn current_frame(&self) -> Option<&PixelGrid> {
        self.frames.get(self.current_index())
    }

    pub fn set_current_frame(&mut self, index: usize) {
        self.current_frame = index.min(self.frames.len().saturating_sub(1));
    }

    pub fn has_played_once(&self) -> bool {
        self.has_played_once
    }

    pub fn reset_animation(&mut self) {
        self.current_frame = 0;
        self.tick_counter = 0;
        self.has_played_once = false;
    }

    pub fn set_animation_speed(&mut self, speed: i32) {
        self.animation_speed = speed.clamp(1, 100);
    }

    pub fn set_size(&mut self, size: f32) {
        self.size = size.clamp(0.1, 10.0);
    }

    /// One client tick.
    pub fn tick(&mut self) {
        if self.frames.is_empty() || self.animation_speed <= 0 {
            return;
        }
        self.tick_counter += 1;
        if self.tick_counter >= (21 - self.animation_speed).max(1) {
            self.tick_counter = 0;
            let previous = self.current_frame;
            self.current_frame = (self.current_frame + 1) % self.frames.len();
            if self.current_frame == 0 && previous == self.frames.len() - 1 {
                self.has_played_once = true;
            }
        }
    }

    pub fn add_frame(&mut self, grid: PixelGrid) {
        self.frames.push(grid);
    }

    pub fn remove_frame(&mut self, index: usize) {
        if index >= self.frames.len() {
            return;
        }
        self.frames.remove(index);
        if self.frames.is_empty() {
            self.current_frame = 0;
            return;
        }
        if index <= self.current_frame {
            self.current_frame = self.current_frame.saturating_sub(1);
        }
        self.current_frame = self.current_frame.min(self.frames.len() - 1);
    }

    /// The saved value (`frames`, `animationSpeed`, `size`, `position`) over `fallback`.
    pub fn from_json(value: &Value, fallback: &PixelGridAnimation) -> PixelGridAnimation {
        let mut out = fallback.clone();
        if let Some(frames) = value.get("frames").and_then(Value::as_array) {
            let parsed: Vec<PixelGrid> = frames.iter().filter_map(PixelGrid::from_json).collect();
            if !parsed.is_empty() {
                out.frames = parsed;
                out.current_frame = 0;
            }
        }
        if let Some(v) = value.get("animationSpeed").and_then(Value::as_i64) {
            out.animation_speed = v as i32;
        }
        if let Some(v) = value.get("size").and_then(Value::as_f64) {
            out.size = v as f32;
        }
        if let Some(pos) = value.get("position") {
            if let Some(x) = pos.get("x").and_then(Value::as_f64) {
                out.position[0] = x;
            }
            if let Some(y) = pos.get("y").and_then(Value::as_f64) {
                out.position[1] = y;
            }
        }
        out
    }

    pub fn to_json(&self) -> Json {
        Json::Obj(vec![
            ("frames".into(), Json::Arr(self.frames.iter().map(PixelGrid::to_json).collect())),
            ("animationSpeed".into(), Json::Int(self.animation_speed as i64)),
            ("size".into(), Json::Float(self.size as f64)),
            (
                "position".into(),
                Json::Obj(vec![
                    ("x".into(), Json::Float(self.position[0])),
                    ("y".into(), Json::Float(self.position[1])),
                ]),
            ),
        ])
    }
}
