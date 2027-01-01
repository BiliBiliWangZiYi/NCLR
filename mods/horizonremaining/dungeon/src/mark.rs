//! What is drawn in the world, gathered and handed over at once.

use crate::rooms::{Block, Point};
use crate::text::spans;
use crate::world::{World, look};
use mod_api::{SubmitCustomGeometryEvent, WorldDepth, WorldLine, WorldQuad, WorldText};

/// How a box is drawn: 0 its outline, 1 its faces, 2 both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub mode: usize,
    pub width: f32,
}
impl Style {
    pub const LINES: Self = Self { mode: 0, width: 2.0 };
    pub const FACES: Self = Self { mode: 1, width: 2.0 };
    pub const BOTH: Self = Self { mode: 2, width: 2.0 };
    pub const fn wide(self, width: f32) -> Self {
        Self { width, ..self }
    }
}
/// The game takes so many of each in a frame, of all mods together.
const MOST: usize = 3000;

#[derive(Default)]
pub struct Marks {
    pub lines: Vec<WorldLine>,
    pub quads: Vec<WorldQuad>,
    pub texts: Vec<WorldText>,
    /// Where the camera is, where it looks, and how far between two ticks it is.
    pub camera: Point,
    pub look: Point,
    pub partial: f32,
}
fn solid(argb: u32) -> u32 {
    argb | 0xFF00_0000
}
impl Marks {
    pub fn new(camera: Point, turn: [f32; 2], partial: f32) -> Self {
        Self { camera, look: look(turn), partial, ..Self::default() }
    }
    pub fn line(&mut self, from: Point, to: Point, argb: u32, width: f32) {
        self.lines.push(WorldLine::new(from, to, argb, width.max(0.1), WorldDepth::Tested));
    }
    pub fn line_over(&mut self, from: Point, to: Point, argb: u32, width: f32) {
        self.lines.push(WorldLine::new(from, to, argb, width.max(0.1), WorldDepth::Tested));
    }
    pub fn path(&mut self, points: &[Point], argb: u32, width: f32) {
        points.windows(2).for_each(|p| self.line(p[0], p[1], argb, width));
    }
    /// From the crosshair.
    pub fn tracer(&mut self, to: Point, argb: u32, width: f32) {
        self.line_over(std::array::from_fn(|n| self.camera[n] + self.look[n]), to, argb, width);
    }
    pub fn quad(&mut self, corners: [Point; 4], argb: u32) {
        self.quads.push(WorldQuad::new(corners, argb, WorldDepth::Tested));
    }
    /// A box between two corners; its edges are as strong as they can be, its faces as `argb` says.
    pub fn bounds(&mut self, a: Point, b: Point, argb: u32, style: Style) {
        // Just over the faces of blocks, which it would fight with.
        const OVER: f64 = 0.002;
        let low: Point = std::array::from_fn(|n| a[n].min(b[n]) - OVER);
        let high: Point = std::array::from_fn(|n| a[n].max(b[n]) + OVER);
        // Corners by their bits: 1 east, 2 up, 4 south.
        let corner = |bits: usize| -> Point { std::array::from_fn(|n| if bits >> n & 1 == 1 { high[n] } else { low[n] }) };
        const FACES: [[usize; 4]; 6] = [[2, 6, 7, 3], [0, 1, 5, 4], [0, 2, 3, 1], [4, 5, 7, 6], [0, 4, 6, 2], [1, 3, 7, 5]];
        if style.mode != 0 {
            self.quads.extend(FACES.map(|face| WorldQuad::new(face.map(corner), argb, WorldDepth::Tested)));
        }
        if style.mode != 1 {
            for from in 0..8 {
                for axis in (0..3).filter(|axis| from >> axis & 1 == 0) {
                    self.lines.push(WorldLine::new(corner(from), corner(from | 1 << axis), solid(argb), style.width.max(0.1), WorldDepth::Tested));
                }
            }
        }
    }
    pub fn block(&mut self, at: Block, argb: u32, style: Style) {
        let low = at.map(f64::from);
        self.bounds(low, low.map(|n| n + 1.0), argb, style);
    }
    /// A box standing on `at`.
    pub fn stand(&mut self, [x, y, z]: Point, wide: f64, tall: f64, argb: u32, style: Style) {
        self.bounds([x - wide / 2.0, y, z - wide / 2.0], [x + wide / 2.0, y + tall, z + wide / 2.0], argb, style);
    }
    /// A flat ring around `at`.
    pub fn ring(&mut self, [x, y, z]: Point, radius: f64, argb: u32, width: f32) {
        const PARTS: usize = 40;
        let at = |n: usize| {
            let turn = n as f64 / PARTS as f64 * std::f64::consts::TAU;
            [x + turn.cos() * radius, y, z + turn.sin() * radius]
        };
        (0..PARTS).for_each(|n| self.line(at(n), at(n + 1), argb, width));
    }
    /// A ring that faces whoever looks.
    pub fn disc(&mut self, at: Point, radius: f64, argb: u32, width: f32) {
        const PARTS: usize = 40;
        let [x, y, z] = self.look;
        let flat = x.hypot(z).max(1e-6);
        let right = [-z / flat, 0.0, x / flat];
        let up = [-x * y / flat, flat, -z * y / flat];
        let to = |n: usize| -> Point {
            let (sin, cos) = (n as f64 / PARTS as f64 * std::f64::consts::TAU).sin_cos();
            std::array::from_fn(|a| at[a] + (right[a] * cos + up[a] * sin) * radius)
        };
        (0..PARTS).for_each(|n| self.line_over(to(n), to(n + 1), argb, width));
    }
    /// Lines of text, of one colour each: the first their codes name.
    pub fn text(&mut self, text: &str, at: Point, scale: f32) {
        for (n, line) in text.split('\n').enumerate() {
            let parts = spans(&crate::text::amp(line));
            let rgb = parts.iter().find_map(|s| s.rgb).unwrap_or(0xFF_FFFF);
            let text: String = parts.into_iter().map(|s| s.text).collect();
            let y = at[1] - n as f64 * 0.27 * f64::from(scale);
            self.texts.push(WorldText::new([at[0], y, at[2]], text, solid(rgb), WorldDepth::Tested).scale(scale));
        }
    }
    pub fn text_in(&mut self, text: &str, at: Point, argb: u32, scale: f32) {
        self.texts.push(WorldText::new(at, text.to_owned(), solid(argb), WorldDepth::Tested).scale(scale));
    }
    pub fn give(mut self, event: &mut SubmitCustomGeometryEvent<'_>) {
        self.lines.truncate(MOST);
        self.quads.truncate(MOST);
        // Refused when other mods filled the frame: the next one may have room.
        if !self.quads.is_empty() {
            let _ = event.draw.quads(&self.quads);
        }
        if !self.lines.is_empty() {
            let _ = event.draw.lines(&self.lines);
        }
        for text in self.texts.iter().take(256) {
            let _ = event.draw.text(text);
        }
    }
}
pub type Mark = fn(&World, &dyn mod_api::ClientHost, &mut Marks);
