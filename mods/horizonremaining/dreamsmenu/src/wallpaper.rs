// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The monitor's wallpaper: a still picture, and what moves in front of it.
use crate::mth::{cos, lerp, sin};
use std::{
    sync::{Mutex, OnceLock},
    time::Instant,
};

mod city;
mod dusk;
pub mod own;
mod reef;
mod space;
mod winter;

pub const W: i32 = 240;
pub const H: i32 = 135;
const BAYER: [i32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

/// A picture 240 by 135 pixels, colours as 0xRRGGBB.
#[derive(Clone)]
pub struct Canvas(Vec<u32>);

impl Canvas {
    fn new() -> Self {
        Self(vec![0; (W * H) as usize])
    }
    fn index(x: i32, y: i32) -> Option<usize> {
        ((0..W).contains(&x) && (0..H).contains(&y)).then(|| (y * W + x) as usize)
    }
    fn set(&mut self, x: i32, y: i32, color: u32) {
        if let Some(i) = Self::index(x, y) {
            self.0[i] = color & 0xFF_FFFF;
        }
    }
    fn get(&self, x: i32, y: i32) -> u32 {
        Self::index(x, y).map_or(0, |i| self.0[i])
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        for (x, y) in (y..y + h).flat_map(|y| (x..x + w).map(move |x| (x, y))) {
            self.set(x, y, color);
        }
    }
    /// A line of squares, `thick` pixels wide.
    fn line(&mut self, [x0, y0]: [i32; 2], [x1, y1]: [i32; 2], thick: i32, color: u32) {
        let steps = (x1 - x0).abs().max((y1 - y0).abs());
        for i in 0..=steps {
            let t = if steps == 0 { 0.0 } else { i as f32 / steps as f32 };
            let [x, y] = [(x0, x1), (y0, y1)].map(|(a, b)| round(lerp(t, a as f32, b as f32)));
            self.rect(x - thick / 2, y - thick / 2, thick, thick, color);
        }
    }
    fn halo(&mut self, cx: i32, cy: i32, radius: i32, color: u32, strength: f32) {
        for (x, y) in (cy - radius..=cy + radius).flat_map(|y| (cx - radius..=cx + radius).map(move |x| (x, y))) {
            let d = (((x - cx) * (x - cx) + (y - cy) * (y - cy)) as f32).sqrt() / radius as f32;
            if d < 1.0 {
                let f = round((1.0 - d) * (1.0 - d) * strength * 8.0) as f32 / 8.0;
                self.set(x, y, mix(self.get(x, y), color, f));
            }
        }
    }
    /// `stops` are places from 0 to 100 and their colours.
    fn vertical_gradient(&mut self, stops: &[(f32, u32)], levels: i32) {
        let levels = levels as f32;
        for (x, y) in (0..H).flat_map(|y| (0..W).map(move |x| (x, y))) {
            let dither = (bayer(x, y) / 16.0 - 0.5) / levels;
            let q = (round((y as f32 / (H - 1) as f32 + dither) * levels) as f32 / levels).clamp(0.0, 1.0);
            self.set(x, y, gradient(stops, q * 100.0));
        }
    }
    /// Lays a rectangle over the picture, its colour as 0xAARRGGBB.
    fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, argb: u32) {
        let alpha = (argb >> 24) as f32 / 255.0;
        for (x, y) in (y0.max(0)..y1.min(H)).flat_map(|y| (x0.max(0)..x1.min(W)).map(move |x| (x, y))) {
            let i = (y * W + x) as usize;
            let part = |shift: u32| {
                let [under, over] = [self.0[i], argb].map(|c| (c >> shift & 0xFF) as f32);
                (lerp(alpha, under, over).round() as u32) << shift
            };
            self.0[i] = part(16) | part(8) | part(0);
        }
    }
    fn dot(&mut self, x: i32, y: i32, argb: u32) {
        self.fill(x, y, x + 1, y + 1, argb);
    }
    pub fn rgba(&self) -> Vec<u8> {
        self.0.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8, 255]).collect()
    }
}

/// `Math.round`: halves go up.
fn round(v: f32) -> i32 {
    (f64::from(v) + 0.5).floor() as i32
}
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let part = |shift: u32| (lerp(t, (a >> shift & 0xFF) as f32, (b >> shift & 0xFF) as f32) as u32) << shift;
    part(16) | part(8) | part(0)
}
fn gradient(stops: &[(f32, u32)], t: f32) -> u32 {
    for pair in stops.windows(2) {
        let [(from, a), (to, b)] = [pair[0], pair[1]];
        if t <= to {
            return mix(a, b, (t - from) / (to - from));
        }
    }
    stops[stops.len() - 1].1
}
fn noise(x: i32, frequency: f32, seed: f32) -> f32 {
    let x = x as f32 * frequency;
    let n = sin(x + seed) * 0.55 + sin(x * 2.3 + seed * 1.7) * 0.3 + sin(x * 5.1 + seed * 2.9) * 0.15;
    n * 0.5 + 0.5
}
fn step(value: f32, size: i32) -> i32 {
    round(value / size as f32) * size
}
fn bayer(x: i32, y: i32) -> f32 {
    BAYER[((y & 3) * 4 + (x & 3)) as usize] as f32
}
fn dither_mix(x: i32, y: i32, a: u32, b: u32, t: f32) -> u32 {
    if t > (bayer(x, y) + 0.5) / 16.0 { b } else { a }
}
/// The whole number below or above `v`, more often the nearer one.
fn dither(x: i32, y: i32, v: f32) -> i32 {
    v as i32 + i32::from(v - (v as i32) as f32 > (bayer(x, y) + 0.5) / 16.0)
}
fn shade(color: u32, factor: f32) -> u32 {
    let part = |shift: u32| (round((color >> shift & 0xFF) as f32 * factor).clamp(0, 255) as u32) << shift;
    part(16) | part(8) | part(0)
}
fn luma(color: u32) -> f32 {
    let part = |shift: u32| (color >> shift & 0xFF) as f32;
    (part(16) * 0.3 + part(8) * 0.59 + part(0) * 0.11) / 255.0
}
fn noise2(x: f32, y: f32, seed: f32) -> f32 {
    let n = sin(x * 0.9 + seed) * cos(y * 1.1 - seed * 0.7) * 0.5
        + sin(x * 2.1 + y * 1.7 + seed * 1.9) * 0.3
        + cos(x * 3.7 - y * 4.3 + seed * 2.3) * 0.2;
    (n * 0.5 + 0.5).clamp(0.0, 1.0)
}
/// A colour that lets through what is under it.
fn alpha(alpha: f32, rgb: u32) -> u32 {
    (round(alpha * 255.0).clamp(0, 255) as u32) << 24 | rgb & 0xFF_FFFF
}

/// The wallpapers' own random numbers.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(19_088_743))
    }
    fn next(&mut self, bound: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 33) % bound as u64) as i32
    }
    fn float(&mut self) -> f32 {
        self.next(1 << 24) as f32 / (1 << 24) as f32
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.float()
    }
}

/// A picture that doesn't change and what moves in front of it.
trait Wallpaper: Sync {
    fn still(&self) -> &Canvas;
    fn animate(&self, canvas: &mut Canvas, time: f32);
}

/// Every wallpaper's name in the settings file.
pub const ALL: [&str; 5] = ["dusk", "space", "winter_forest", "night_city", "reef"];

/// Its name on the screen.
pub fn name(id: &str) -> String {
    crate::lang::tr(&format!("wallpaper.{id}"))
}

/// Seconds since the wallpapers started to move.
pub fn time() -> f32 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f32()
}

/// The chosen wallpaper's id.
pub fn current() -> &'static str {
    crate::config::read(|c| ALL.into_iter().chain([own::ID]).find(|id| c.wallpaper == *id)).unwrap_or(ALL[0])
}

/// The one on the monitor: the player's own picture only once it is there.
fn shown() -> &'static str {
    let id = current();
    if id != own::ID {
        return id;
    }
    own::look();
    if own::picture().is_some() { id } else { ALL[0] }
}

/// The chosen wallpaper as it looks now; a newly chosen one comes up through the one before it.
pub fn rgba() -> Vec<u8> {
    const FADE: f32 = 0.45;
    static SHOWN: Mutex<Option<(&str, &str, f32)>> = Mutex::new(None);
    let (id, now) = (shown(), time());
    let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    let (_, before, since) = match *shown {
        Some(same) if same.0 == id => same,
        old => *shown.insert((id, old.map_or(id, |o| o.0), if old.is_some() { now } else { -FADE })),
    };
    let mut canvas = draw(id, now);
    let left = 1.0 - (now - since) / FADE;
    if before != id && left > 0.0 {
        for (new, old) in canvas.0.iter_mut().zip(draw(before, now).0) {
            *new = mix(*new, old, left);
        }
    }
    canvas.rgba()
}

/// The wallpaper called `id`, else the first, `time` seconds after it started to move.
pub fn draw(id: &str, time: f32) -> Canvas {
    fn made<T: Wallpaper + Default + Send>(slot: &'static OnceLock<T>) -> &'static dyn Wallpaper {
        slot.get_or_init(T::default)
    }
    if let Some(picture) = own::picture().filter(|_| id == own::ID) {
        return picture.draw(time);
    }
    static DUSK: OnceLock<dusk::Dusk> = OnceLock::new();
    static SPACE: OnceLock<space::Space> = OnceLock::new();
    static WINTER: OnceLock<winter::Winter> = OnceLock::new();
    static CITY: OnceLock<city::City> = OnceLock::new();
    static REEF: OnceLock<reef::Reef> = OnceLock::new();
    let wallpaper = match id {
        "space" => made(&SPACE),
        "winter_forest" => made(&WINTER),
        "night_city" => made(&CITY),
        "reef" => made(&REEF),
        _ => made(&DUSK),
    };
    let mut canvas = wallpaper.still().clone();
    wallpaper.animate(&mut canvas, time);
    canvas
}
