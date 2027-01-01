// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! How the original draws buttons, sliders and cards, as plain boxes.
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

pub type Rect = [f32; 4];
/// A box and its colour, 0xAARRGGBB.
pub type Fill = (Rect, u32);

pub const TEXT: u32 = 0xFFF0_F0F0;
pub const TEXT_OFF: u32 = 0xFF7A_7A7A;
/// Under the words of a green button.
pub const GREEN_SHADOW: u32 = 0xFF1A_4024;
const BODY: u32 = 0x32_3232;
const BODY_OFF: u32 = 0x26_2626;
const EDGE: u32 = 0xC4_C4C4;

#[derive(Clone, Copy)]
pub struct Look {
    pub primary: bool,
    pub active: bool,
    /// How far it is lit, from 0 to 1.
    pub hover: f32,
}

/// Boxes on whole pixels of the window.
struct Pixels {
    scale: f32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    out: Vec<Fill>,
}

impl Pixels {
    fn new([x, y, w, h]: Rect, scale: f32) -> Self {
        let at = |v: f32| (v * scale).round();
        Self { scale, x0: at(x), y0: at(y), x1: at(x + w), y1: at(y + h), out: Vec::with_capacity(16) }
    }
    /// The original's sizes are for two pixels to one of the game's.
    fn size(&self, board: f32) -> f32 {
        (board * self.scale / 2.0).round().max(1.0)
    }
    fn fill(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, color: u32) {
        let s = self.scale;
        self.out.push(([x0 / s, y0 / s, (x1 - x0) / s, (y1 - y0) / s], color));
    }
    fn shadow(&mut self) {
        let (s, color) = (self.size(5.0), 0xFF19_1919);
        self.fill(self.x0 + s, self.y1, self.x1 + s, self.y1 + s, color);
        self.fill(self.x1, self.y0 + s, self.x1 + s, self.y1, color);
    }
    fn outline(&mut self, alpha: f32) {
        if alpha <= 0.01 {
            return;
        }
        let (o, color) = (self.size(3.0), ((alpha * 255.0) as u32) << 24 | EDGE);
        let (x0, y0, x1, y1) = (self.x0, self.y0, self.x1, self.y1);
        self.fill(x0 - o, y0 - o, x1 + o, y0, color);
        self.fill(x0 - o, y1, x1 + o, y1 + o, color);
        self.fill(x0 - o, y0, x0, y1, color);
        self.fill(x1, y0, x1 + o, y1, color);
    }
}

fn mixed(a: u32, b: u32, t: f32) -> u32 {
    [16, 8, 0].iter().fold(0xFF00_0000, |out, shift| {
        let part = |c: u32| (c >> shift & 0xFF) as f32;
        out | ((part(a) + (part(b) - part(a)) * t) as u32) << shift
    })
}

fn body(look: Look) -> u32 {
    0xFF00_0000 | if look.active { BODY } else { BODY_OFF }
}

/// A button's body; `scale` is how many of the window's pixels make one of the game's.
pub fn slab(rect: Rect, scale: f32, look: Look) -> Vec<Fill> {
    let mut px = Pixels::new(rect, scale);
    px.shadow();
    let (x0, y0, x1, y1) = (px.x0, px.y0, px.x1, px.y1);
    if look.primary && look.active {
        px.fill(x0, y0, x1, y1, mixed(0x40_8850, 0x4C_9A5C, look.hover));
        let bevel = px.size(4.0);
        px.fill(x0, y0, x1, y0 + bevel, mixed(0x60_C870, 0x78_E088, look.hover));
        px.fill(x0, y1 - bevel, x1, y1, 0xFF20_5828);
    } else {
        px.fill(x0, y0, x1, y1, body(look));
    }
    px.outline(look.hover);
    px.out
}

pub fn slider(rect: Rect, scale: f32, look: Look, value: f32) -> Vec<Fill> {
    let mut px = Pixels::new(rect, scale);
    px.shadow();
    let (x0, y0, x1, y1) = (px.x0, px.y0, px.x1, px.y1);
    px.fill(x0, y0, x1, y1, body(look));
    let [pad, border, track, wide, tall, shade] = [10.0, 2.0, 4.0, 10.0, 12.0, 3.0].map(|v| px.size(v));
    let top = y1 - px.size(11.0);
    let (left, right) = (x0 + pad, x1 - pad);
    let knob = left + (value.clamp(0.0, 1.0) * (right - left)).round();
    px.fill(left - border, top - border, right + border, top + track + border, 0xFF00_0000);
    px.fill(left, top, right, top + track, 0xFF1E_1E1E);
    if look.active {
        px.fill(left, top, knob, top + track, 0xFF00_0000 | EDGE);
    }
    let (kx, ky) = (knob - (wide / 2.0).floor(), top + (track / 2.0).floor() - (tall / 2.0).floor());
    let (face, dark) = if look.active { (0xFFE0_E0E0, 0xFF9A_9A9A) } else { (0xFF6A_6A6A, 0xFF4A_4A4A) };
    px.fill(kx, ky, kx + wide, ky + tall, 0xFF00_0000);
    px.fill(kx + border, ky + border, kx + wide - border, ky + tall - border, face);
    px.fill(kx + border, ky + tall - border - shade, kx + wide - border, ky + tall - border, dark);
    px.outline(look.hover);
    px.out
}

/// A dark panel with a thin ornate frame.
pub fn card(rect: Rect) -> Vec<Fill> {
    let mut out = vec![(rect, 0x9C00_0000)];
    out.extend(frame(rect, 0x1AFF_FFFF));
    out
}

/// The ornate frame of a card.
pub fn frame([x, y, w, h]: Rect, color: u32) -> Vec<Fill> {
    let mut out = Vec::with_capacity(52);
    let (x0, y0, x1, y1) = (x + 4.0, y + 4.0, x + w - 4.0, y + h - 4.0);
    let mut fill = |x: f32, y: f32, w: f32, h: f32| out.push(([x, y, w, h], color));
    fill(x0 + 5.0, y0, x1 - x0 - 10.0, 1.0);
    fill(x0 + 5.0, y1 - 1.0, x1 - x0 - 10.0, 1.0);
    fill(x0, y0 + 5.0, 1.0, y1 - y0 - 10.0);
    fill(x1 - 1.0, y0 + 5.0, 1.0, y1 - y0 - 10.0);
    for (x, dx) in [(x0, 1.0), (x1 - 1.0, -1.0)] {
        for (y, dy) in [(y0, 1.0), (y1 - 1.0, -1.0)] {
            let along = (0..4).map(|i| [i, 0]).chain((1..4).map(|i| [0, i]));
            for [i, j] in along.chain([[2, 2], [4, 2], [2, 4], [4, 1], [1, 4]]) {
                fill(x + dx * i as f32, y + dy * j as f32, 1.0, 1.0);
            }
        }
    }
    out
}

/// How far each button is lit, by its place.
static LIT: Mutex<Option<HashMap<[i32; 4], (f32, Instant)>>> = Mutex::new(None);

/// How far the button there is lit now: it comes up in a tenth of a second and goes a little slower.
pub fn hover(rect: Rect, on: bool) -> f32 {
    let now = Instant::now();
    let mut lit = LIT.lock().unwrap_or_else(|e| e.into_inner());
    let lit = lit.get_or_insert_default();
    if lit.len() > 200 {
        lit.retain(|_, (_, last)| now - *last < Duration::from_secs(1));
    }
    let (amount, last) = lit.entry(rect.map(|v| (v * 4.0) as i32)).or_insert((0.0, now));
    let dt = (now - *last).as_secs_f32();
    // One that wasn't there a moment ago starts dark.
    *amount = if dt > 0.5 { 0.0 } else { (*amount + if on { dt * 10.0 } else { -dt * 6.0 }).clamp(0.0, 1.0) };
    *last = now;
    *amount
}
