// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The planet a world is while it loads: it is built up from its core in four layers.
use super::{
    fnr_dreams_fx::Vertex,
    fnr_dreams_mth::{lerp, smooth},
    fnr_dreams_particles as particles,
};
use glam::{Quat, Vec3};
use std::f32::consts::TAU;

/// A side of the planet has this many pixels.
const PIXELS: usize = 16;
/// The surface, the crust, the mantle and the core.
const LAYERS: [f32; 4] = [1.0, 0.84, 0.64, 0.38];
const CORE: usize = 3;
const WHIRL_ARMS: usize = 3;
const WHIRL_CUBES: usize = 42;
const NORMALS: [Vec3; 6] = [Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z, Vec3::X, Vec3::NEG_X];
const ACROSS: [Vec3; 6] = [Vec3::Z, Vec3::X, Vec3::X, Vec3::Y, Vec3::Y, Vec3::Z];
const DOWN: [Vec3; 6] = [Vec3::X, Vec3::Z, Vec3::Y, Vec3::X, Vec3::Z, Vec3::Y];

struct Palette {
    ocean: u32,
    shore: u32,
    land: u32,
    high: u32,
    peak: u32,
    sea: f32,
}

const fn palette([ocean, shore, land, high, peak]: [u32; 5], sea: f32) -> Palette {
    Palette { ocean, shore, land, high, peak, sea }
}

static PALETTES: [Palette; 9] = [
    palette([3368662, 14931354, 5223491, 3115572, 15922938], 0.44),
    palette([3368662, 14207884, 3050287, 2059045, 9345699], 0.44),
    palette([3120544, 15260064, 14468222, 13082202, 11887162], 0.2),
    palette([9418992, 15134455, 16054524, 12572402, 10404592], 0.34),
    palette([2006987, 14733972, 3126570, 1870370, 6192970], 0.44),
    palette([3368662, 12938037, 11950638, 13666890, 15125937], 0.2),
    palette([3368662, 14931354, 7192146, 15967944, 16765926], 0.44),
    palette([3368662, 9337494, 8284806, 12794418, 15260100], 0.34),
    palette([2776016, 14931354, 14931354, 5223491, 5223491], 0.68),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    World,
    Sun,
    /// Makes a new one.
    Plus,
    /// To a server that isn't saved.
    Wormhole,
}

pub struct Planet {
    kind: Kind,
    pub at: Vec3,
    pub side: f32,
    /// From 0, nothing, to 1, all of it.
    pub formed: f32,
    /// Added to how bright its surface is.
    pub lift: f32,
    /// How far the mouse has lit it up.
    pub highlight: f32,
    tilt: f32,
    spin: f32,
    /// Turned this way in place of `tilt` and `spin`.
    turn: Option<Quat>,
    palette: &'static Palette,
    colors: Vec<[[u32; PIXELS * PIXELS]; 6]>,
}

impl Planet {
    pub fn new(at: Vec3, side: f32, seed: i64) -> Self {
        Self {
            kind: Kind::World,
            at,
            side,
            formed: 0.0,
            lift: 0.0,
            highlight: 0.0,
            tilt: 0.25 + ((seed >> 8) & 255) as f32 / 255.0 * 0.3,
            spin: (seed & 255) as f32 / 255.0 * TAU,
            turn: None,
            palette: palette_of(&seed.to_string()),
            colors: paint(seed, palette_of(&seed.to_string())),
        }
    }

    /// The planet a server always is, all of it there.
    pub fn server(address: &str, side: f32) -> Self {
        let seed = seed_of(address);
        let palette = palette_of(address);
        Self { formed: 1.0, palette, colors: paint(seed, palette), ..Self::new(Vec3::ZERO, side, seed) }
    }

    /// The same one, always turned this way.
    pub fn of_server(address: &str, side: f32, turn: Quat) -> Self {
        Self { turn: Some(turn), ..Self::server(address, side) }
    }

    /// A star of colour `rgb`; its spots come from its name.
    pub fn sun(name: &str, at: Vec3, side: f32, rgb: u32) -> Self {
        let seed = seed_of(name);
        let mut sun = Self::new(at, side, seed);
        sun.kind = Kind::Sun;
        sun.colors = vec![paint_sun(seed, rgb)];
        sun
    }

    pub fn plus() -> Self {
        Self { kind: Kind::Plus, tilt: 0.0, side: 0.55, formed: 1.0, ..Self::new(Vec3::ZERO, 0.55, 0) }
    }

    pub fn wormhole() -> Self {
        Self { kind: Kind::Wormhole, tilt: 0.0, side: 1.5, formed: 1.0, ..Self::new(Vec3::ZERO, 1.5, 0) }
    }

    /// Turns for `dt` seconds, and lights up or down.
    pub fn turn(&mut self, dt: f32, lit: bool) {
        self.spin += dt * match self.kind {
            Kind::World => 0.18,
            Kind::Sun => 0.12,
            Kind::Plus => 0.9,
            Kind::Wormhole => 1.0,
        };
        self.highlight += (if lit { 1.0 } else { 0.0 } - self.highlight) * (1.0 - (-dt * 8.0).exp());
    }

    /// The colours of its land, its hills and its shores.
    pub fn ground(&self) -> [u32; 3] {
        [self.palette.land, self.palette.high, self.palette.shore]
    }

    pub fn radius(&self) -> f32 {
        self.side * 0.87
    }

    /// `progress` is how much of the world is loaded; the rest comes fast once it all is.
    pub fn update(&mut self, dt: f32, progress: f32) {
        let step = (progress.max(0.04) - self.formed) * (1.0 - (-dt * 2.5).exp());
        self.formed += step.min(if progress >= 1.0 { 0.9 } else { 0.45 } * dt);
        self.spin += dt * 0.18;
    }

    /// Adds what is seen from `eye`, lit from `sun`; the core glows.
    pub fn draw(&self, eye: Vec3, sun: Vec3, solid: &mut Vec<Vertex>, glow: &mut Vec<Vertex>) {
        match self.kind {
            Kind::Sun => return self.layer(0, self.side, eye, Err(0.9 + self.highlight * 0.1), glow),
            Kind::Plus => return self.cross(glow),
            Kind::Wormhole => return self.whirl(glow),
            Kind::World => {}
        }
        let sun = (sun - self.at).normalize_or(Vec3::Y);
        if self.formed >= 1.0 {
            return self.layer(0, self.side, eye, Ok(sun), solid);
        }
        let grown = self.formed.max(0.0) * 4.0;
        let top = (grown as usize).min(CORE);
        for k in top.saturating_sub(1)..=top {
            let layer = CORE - k;
            let grow = (grown - k as f32).clamp(0.0, 1.0);
            if grow <= 0.0 {
                continue;
            }
            let from = if k == 0 { 0.0 } else { LAYERS[layer + 1] };
            let size = self.side * lerp(smooth(grow), from, LAYERS[layer]);
            if layer == CORE {
                self.layer(layer, size, eye, Err(1.0), glow);
            } else {
                self.layer(layer, size, eye, Ok(sun), solid);
            }
        }
    }

    /// A green cross of cubes.
    fn cross(&self, glow: &mut Vec<Vertex>) {
        let cube = self.side / 5.0;
        let turn = Quat::from_rotation_y(self.spin) * Quat::from_rotation_x(0.5);
        let rgb = [0.55, 1.0, 0.48].map(|c| c * (0.75 + self.highlight * 0.25));
        for (axis, way) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
            for k in (-2..=2).filter(|k| *k != 0 || axis == 0) {
                particles::cube(self.at + turn * way * (k as f32 * cube), cube * 0.5, turn, rgb, 1.0, true, glow);
            }
        }
    }

    /// Three arms of cubes that wind into the middle.
    fn whirl(&self, glow: &mut Vec<Vertex>) {
        let lift = 0.8 + self.highlight * 0.2;
        let lean = Quat::from_rotation_x(1.15);
        for arm in 0..WHIRL_ARMS {
            for k in 0..WHIRL_CUBES {
                let t = k as f32 / (WHIRL_CUBES - 1) as f32;
                let reach = t * self.side * 0.78;
                let angle = t * 5.0 + arm as f32 * TAU / WHIRL_ARMS as f32 - self.spin * 1.6;
                let at = Vec3::new(angle.cos() * reach, (t * 9.0 + self.spin * 3.0).sin() * 0.04, angle.sin() * reach);
                let edge = t * t;
                let rgb = [[0.85, 0.55], [0.95, 0.25], [1.0, 0.95]].map(|[near, far]| lerp(edge, near, far) * lift);
                let turn = Quat::from_rotation_y(angle) * Quat::from_rotation_x(self.spin + k as f32);
                particles::cube(self.at + lean * at, (0.075 - 0.045 * t) * self.side, turn, rgb, 1.0 - 0.5 * edge, true, glow);
            }
        }
        let turn = Quat::from_rotation_y(self.spin * 2.0) * Quat::from_rotation_x(0.6);
        particles::cube(self.at, self.side * 0.09, turn, [lift; 3], 1.0, true, glow);
    }

    /// Lit from `sun`, or by itself so much.
    fn layer(&self, layer: usize, size: f32, eye: Vec3, sun: Result<Vec3, f32>, out: &mut Vec<Vertex>) {
        let turn = self.turn.unwrap_or_else(|| Quat::from_rotation_z(self.tilt) * Quat::from_rotation_y(self.spin));
        let half = size * 0.5;
        let step = size / PIXELS as f32;
        for face in 0..6 {
            let n = turn * NORMALS[face];
            if n.dot(self.at - eye + n * half) > 0.0 {
                continue;
            }
            let (u, v) = (turn * ACROSS[face], turn * DOWN[face]);
            let lift = self.lift + self.highlight * 0.3;
            let bright = sun.map_or_else(|own| own, |sun| (0.28 + 0.85 * n.dot(sun).max(0.0) + 0.08 * n.y + lift).clamp(0.0, 1.2));
            let corner = self.at + (n - u - v) * half;
            for (pixel, &color) in self.colors[layer][face].iter().enumerate() {
                let (i, j) = ((pixel % PIXELS) as f32 * step, (pixel / PIXELS) as f32 * step);
                let [r, g, b] = parts(color).map(|c| (c * bright * 255.0).round().clamp(0.0, 255.0) as u8);
                out.extend([[i, j], [i + step, j], [i + step, j + step], [i, j + step]].map(|[a, b_]| Vertex {
                    pos: (corner + u * a + v * b_).to_array(),
                    color: [r, g, b, 255],
                    uv: [0.5; 2],
                    light: [240; 2],
                    normal: [0, 127, 0, 0],
                }));
            }
        }
    }
}

fn paint_sun(seed: i64, rgb: u32) -> [[u32; PIXELS * PIXELS]; 6] {
    let [ox, oy, oz] = [0, 16, 32].map(|by| ((seed >> by) & 65535) as f32 / 977.0);
    let (hot, cool) = (mix(rgb, 0xFF_FFFF, 0.6), mix(rgb, 12_599_322, 0.45));
    std::array::from_fn(|face| {
        std::array::from_fn(|p| {
            let (i, j) = (p % PIXELS, p / PIXELS);
            let at = |i: usize| (i as f32 + 0.5) / PIXELS as f32 - 0.5;
            let way = (NORMALS[face] * 0.5 + ACROSS[face] * at(i) + DOWN[face] * at(j)).normalize();
            let height = (fbm(way * 1.7 + Vec3::new(ox, oy, oz)) * 0.85 + 0.5).clamp(0.0, 1.0);
            let heat = height + fbm(way * 6.0 + Vec3::new(oz, ox, oy)) * 0.15;
            let jitter = 0.9 + 0.18 * (hash((face * 97 + i) as i32, (j * 31 + face) as i32, seed as i32) * 0.5 + 0.5);
            shade(if heat > 0.6 { hot } else if heat > 0.4 { rgb } else { cool }, jitter)
        })
    })
}

fn palette_of(name: &str) -> &'static Palette {
    &PALETTES[java_hash(name).wrapping_mul(31).wrapping_add(7).rem_euclid(PALETTES.len() as i32) as usize]
}

fn paint(seed: i64, palette: &Palette) -> Vec<[[u32; PIXELS * PIXELS]; 6]> {
    let [ox, oy, oz] = [0, 16, 32].map(|by| ((seed >> by) & 65535) as f32 / 977.0);
    let mut colors = vec![[[0; PIXELS * PIXELS]; 6]; LAYERS.len()];
    for face in 0..6 {
        for p in 0..PIXELS * PIXELS {
            let (i, j) = (p % PIXELS, p / PIXELS);
            let at = |i: usize| (i as f32 + 0.5) / PIXELS as f32 - 0.5;
            let way = (NORMALS[face] * 0.5 + ACROSS[face] * at(i) + DOWN[face] * at(j)).normalize();
            let height = (fbm(way * 1.7 + Vec3::new(ox, oy, oz)) * 0.85 + 0.5).clamp(0.0, 1.0);
            let detail = fbm(way * 6.0 + Vec3::new(oz, ox, oy));
            let jitter = 0.9 + 0.18 * (hash((face * 97 + i) as i32, (j * 31 + face) as i32, seed as i32) * 0.5 + 0.5);
            let sea = palette.sea;
            let surface = if way.y.abs() > 0.9 {
                palette.peak
            } else if height < sea {
                let deep = mix(palette.ocean, 928368, ((sea - height) * 2.2).clamp(0.0, 0.45));
                mix(deep, 8369919, ((height - sea + 0.05) * 6.0).clamp(0.0, 0.35))
            } else if height < sea + 0.04 {
                palette.shore
            } else if height < sea + 0.2 {
                palette.land
            } else if height < sea + 0.3 {
                palette.high
            } else {
                palette.peak
            };
            colors[0][face][p] = shade(surface, jitter);
            colors[1][face][p] = shade(if detail > 0.1 { 9079434 } else { 7631988 }, jitter);
            colors[2][face][p] = shade(if detail > 0.0 { 8005152 } else { 6167062 }, jitter);
            colors[CORE][face][p] = shade(if detail > 0.05 { 16761418 } else { 16742950 }, jitter);
        }
    }
    colors
}

fn seed_of(name: &str) -> i64 {
    i64::from(java_hash(name)).wrapping_mul(2_654_435_761)
}

/// `String.hashCode`.
pub fn java_hash(text: &str) -> i32 {
    text.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c)))
}

fn parts(rgb: u32) -> [f32; 3] {
    [rgb >> 16, rgb >> 8, rgb].map(|c| (c & 255) as f32 / 255.0)
}

fn whole([r, g, b]: [f32; 3]) -> u32 {
    let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0) as u32;
    byte(r) << 16 | byte(g) << 8 | byte(b)
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let (a, b) = (parts(a), parts(b));
    whole(std::array::from_fn(|i| lerp(t, a[i], b[i])))
}

fn shade(rgb: u32, by: f32) -> u32 {
    whole(parts(rgb).map(|c| c * by))
}

fn fbm(at: Vec3) -> f32 {
    let (mut sum, mut amp, mut freq) = (0.0, 0.6, 1.0);
    for _ in 0..4 {
        sum += amp * noise(at * freq);
        amp *= 0.5;
        freq *= 2.1;
    }
    sum
}

fn noise(at: Vec3) -> f32 {
    let from = at.floor();
    let [fx, fy, fz] = (at - from).to_array().map(smooth);
    let [x, y, z] = from.as_ivec3().to_array();
    let row = |dy: i32, dz: i32| lerp(fx, hash(x, y + dy, z + dz), hash(x + 1, y + dy, z + dz));
    lerp(fz, lerp(fy, row(0, 0), row(1, 0)), lerp(fy, row(0, 1), row(1, 1)))
}

fn hash(x: i32, y: i32, z: i32) -> f32 {
    let h = x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263)).wrapping_add(z.wrapping_mul(1274126177));
    let h = (h ^ (h as u32 >> 13) as i32).wrapping_mul(1274126177);
    let h = h ^ (h as u32 >> 16) as i32;
    (h & 65535) as f32 / 32767.5 - 1.0
}
