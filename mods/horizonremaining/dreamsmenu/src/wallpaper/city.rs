// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Night city: neon signs, rain and a flying car.
use super::{Canvas, H, Rng, W, Wallpaper, alpha, dither_mix, lerp, mix, round};
use crate::mth::sin;

const STREET: u32 = 0x0B0A1C;
const PINK: u32 = 0xFF3EA5;
const CYAN: u32 = 0x3EE6FF;
const WARM: [u32; 6] = [0xFFD27A, 0xFFD27A, 0xFFD27A, 0x8FE8FF, 0xFF8FC0, 0xE8E8FF];

/// Left, top, width, height and colour.
type Part = (i32, i32, i32, i32, u32);

/// A window that goes on or off now and then.
struct Flicker {
    at: [i32; 2],
    size: i32,
    /// What it shows meanwhile.
    color: u32,
    /// It is lit part of the time, or dark part of the time.
    lights: bool,
    period: f32,
    phase: f32,
    duty: f32,
}

struct Sign {
    glow: [i32; 3],
    color: u32,
    parts: Vec<Part>,
    seed: f32,
}

pub struct City {
    still: Canvas,
    flickers: Vec<Flicker>,
    signs: Vec<Sign>,
    towers: Vec<[i32; 2]>,
}

fn sign(color: u32, x: i32, y: i32, w: i32, h: i32, vertical: bool) -> Sign {
    let mut parts = vec![(x, y, w, 1, color), (x, y + h - 1, w, 1, color), (x, y, 1, h, color), (x + w - 1, y, 1, h, color)];
    if vertical {
        parts.extend((0..3).map(|i| (x + 2, y + 4 + i * (h - 8) / 3, w - 4, 2, if i == 1 { CYAN } else { color })));
    } else if w > h * 2 {
        const ARROW: u32 = 0xFFE9A8;
        let mid = y + h / 2;
        parts.extend([
            (x + 3, mid, w - 10, 1, ARROW),
            (x + w - 7, mid - 2, 1, 5, ARROW),
            (x + w - 6, mid - 1, 1, 3, ARROW),
            (x + w - 5, mid, 1, 1, ARROW),
            (x + 3, mid - 2, 2, 1, color),
            (x + 3, mid + 2, 2, 1, color),
        ]);
    } else {
        let (cx, cy, tall) = (x + w / 2, y + h / 2, f64::from(h));
        let round = |v: f64| (v + 0.5).floor() as i32;
        parts = (0..24)
            .map(|a| f64::from(a) / 24.0 * std::f64::consts::PI * 2.0)
            .map(|a| (cx + round(a.cos() * (tall / 2.0 + 1.0)), cy + round(a.sin() * (tall / 2.0)), 1, 1, color))
            .collect();
        parts.extend([(cx, cy - 2, 1, 5, 0xFFFFFF), (cx - 2, cy, 5, 1, 0xFFFFFF), (cx - 1, cy - 1, 3, 3, 0xFFFFFF)]);
    }
    Sign { glow: [x + w / 2, y + h / 2, w.max(h) / 2 + 8], color, parts, seed: x as f32 * 0.37 }
}

/// One row of houses.
struct Row {
    layer: i32,
    wall: u32,
    low: i32,
    vary: f32,
    window: i32,
    gap: i32,
    lit: f32,
}

impl Default for City {
    fn default() -> Self {
        const SKY: [(f32, u32); 6] =
            [(0.0, 0x05061A), (38.0, 0x15103A), (56.0, 0x3A1C5E), (68.0, 0x8A3478), (80.0, 0xD0608A), (100.0, 0xF08A9C)];
        let signs = vec![
            sign(PINK, 14, 52, 8, 26, true),
            sign(CYAN, 52, 70, 16, 10, false),
            sign(0xFFB02E, 188, 58, 24, 8, false),
            sign(0x5CFF8A, 226, 44, 8, 24, true),
        ];
        let mut city = Self { still: Canvas::new(), flickers: Vec::new(), signs, towers: Vec::new() };
        let mut random = Rng::new(8128);
        let c = &mut city.still;
        c.vertical_gradient(&SKY, 24);
        for _ in 0..46 {
            let (x, y) = (random.next(W), random.next(48));
            if random.float() > y as f32 / 48.0 {
                c.set(x, y, mix(c.get(x, y), 0xE8E4FF, 0.3 + random.float() * 0.4));
            }
        }
        city.skyline(&mut random, &Row { layer: 0, wall: 0x32285E, low: 28, vary: 36.0, window: 1, gap: 4, lit: 0.2 });
        city.skyline(&mut random, &Row { layer: 1, wall: 0x1A1544, low: 14, vary: 40.0, window: 2, gap: 5, lit: 0.3 });
        city.skyline(&mut random, &Row { layer: 2, wall: 0x0B0A20, low: 6, vary: 56.0, window: 3, gap: 7, lit: 0.24 });
        let c = &mut city.still;
        for Sign { glow: [x, y, r], color, .. } in &city.signs {
            c.halo(*x, *y, *r, *color, 0.34);
        }
        for &(x, y, w, h, color) in city.signs.iter().flat_map(|s| &s.parts) {
            c.rect(x, y, w, h, color);
        }
        for x in [6, 233] {
            c.halo(x, 94, 11, 0xFFC878, 0.4);
            c.rect(x, 96, 1, 20, 0x05040F);
            c.rect(x - 2, 94, 5, 2, 0x05040F);
            c.rect(x - 1, 96, 3, 1, 0xFFE3A0);
        }
        reflection(c);
        city
    }
}

impl City {
    fn skyline(&mut self, random: &mut Rng, row: &Row) {
        let &Row { layer, wall, low, vary, .. } = row;
        let c = &mut self.still;
        let mut x = -3;
        while x < W {
            let w = 9 + random.next(10) + layer * 2;
            let edge = (((x as f32 + w as f32 / 2.0 - 120.0).abs() - 38.0) / 50.0).clamp(0.0, 1.0);
            let h = low + round(edge * vary) + random.next(7 + layer * 3) + if layer == 0 { 6 } else { 0 };
            let top = 116 - h;
            let rim = if random.next(2) == 0 { PINK } else { CYAN };
            for (dx, y) in (top..116).flat_map(|y| (0..w).map(move |dx| (dx, y))) {
                let color = if dx == w - 1 && layer == 2 {
                    mix(wall, rim, 0.28)
                } else if y == top {
                    mix(wall, 0x6A5A9A, if layer == 0 { 0.18 } else { 0.3 })
                } else {
                    wall
                };
                c.set(x + dx, y, color);
            }
            if layer >= 1 && h > 44 && random.next(3) == 0 {
                c.rect(x + w / 2, top - 7, 1, 7, wall);
                self.towers.push([x + w / 2, top - 8]);
            }
            windows(c, random, &mut self.flickers, row, [x, top, w]);
            x += w + if layer == 0 { 0 } else { random.next(2) };
        }
    }
}

fn windows(c: &mut Canvas, random: &mut Rng, flickers: &mut Vec<Flicker>, row: &Row, [x, top, w]: [i32; 3]) {
    let &Row { layer, wall, window, gap, lit, .. } = row;
    let dark = mix(wall, 0x3A3470, 0.35);
    for wy in (top + 3..114 - window).step_by(gap as usize) {
        for wx in (x + 2..x + w - 1 - window).step_by(gap as usize) {
            if wx < 0 || wx + window > W {
                continue;
            }
            let on = random.float() < lit;
            let color = WARM[random.next(6) as usize];
            if layer == 0 {
                c.set(wx, wy, if on { mix(wall, color, 0.4) } else { wall });
                continue;
            }
            c.rect(wx, wy, window, window, if on { color } else { dark });
            if (78..=162).contains(&wx) {
                continue;
            }
            let pick = random.next(100);
            if pick < if on { 6 } else { 9 } {
                let slow = if on { [8.0, 16.0, 16.0] } else { [5.0, 13.0, 13.0] };
                flickers.push(Flicker {
                    at: [wx, wy],
                    size: window,
                    color: if on { dark } else { color },
                    lights: !on,
                    period: random.range(slow[0], slow[1]),
                    phase: random.range(0.0, slow[2]),
                    duty: if on { 0.2 } else { 0.3 },
                });
            }
        }
    }
}

/// The wet street mirrors the houses.
fn reflection(c: &mut Canvas) {
    for x in 0..W {
        c.set(x, 116, mix(c.get(x, 115), 0x2A2448, 0.5));
    }
    for y in 117..H {
        let d = (y - 116) as f32;
        let strength = 0.95 * (1.0 - d / 24.0);
        let wobble = round(sin(d * 1.9) * (0.8 + d / 7.0));
        for x in 0..W {
            let source = c.get(x + wobble, (116 - round(d * 2.4)).max(0));
            c.set(x, y, dither_mix(x, y, STREET, mix(STREET, source, 0.85), strength));
        }
    }
}

impl Wallpaper for City {
    fn still(&self) -> &Canvas {
        &self.still
    }
    fn animate(&self, c: &mut Canvas, time: f32) {
        for f in &self.flickers {
            let on = (time + f.phase) % f.period / f.period < f.duty;
            if f.lights == on {
                let [x, y] = f.at;
                c.fill(x, y, x + f.size, y + f.size, 0xFF00_0000 | f.color);
            }
        }
        for sign in &self.signs {
            let pulse = 0.5 + 0.5 * sin(time * 1.6 + sign.seed);
            let broken = (time * 0.35 + sign.seed) % 7.0 > 6.4 && (time * 14.0) as i32 % 3 != 0;
            for &(x, y, w, h, _) in &sign.parts {
                if broken {
                    c.fill(x, y, x + w, y + h, 0xB012_0F2E);
                } else {
                    c.fill(x - 1, y - 1, x + w + 1, y + h + 1, alpha(0.05 + 0.09 * pulse, sign.color));
                    c.fill(x, y, x + w, y + h, alpha(0.18 * pulse, 0xFFFFFF));
                }
            }
        }
        for (i, &[x, y]) in self.towers.iter().enumerate() {
            if (time + i as f32 * 0.7) % 2.4 < 0.5 {
                c.fill(x - 1, y - 1, x + 2, y + 2, alpha(0.3, 0xFF3030));
                c.dot(x, y, 0xFFFF_5050);
            }
        }
        flying_car(c, time);
        rain(c, time);
    }
}

fn flying_car(c: &mut Canvas, time: f32) {
    let p = time % 30.0 / 16.0;
    if p > 1.0 {
        return;
    }
    let right = (time / 30.0) as i32 % 2 == 0;
    let x = round(lerp(if right { p } else { 1.0 - p }, -8.0, 248.0));
    let y = 30 + round(sin(p * 9.0) * 1.5);
    c.fill(x, y, x + 6, y + 2, 0xFF0A_0818);
    c.fill(x + 1, y - 1, x + 4, y, 0xFF0A_0818);
    c.dot(if right { x + 6 } else { x - 1 }, y, 0xFFFF_E9A0);
    c.dot(if right { x - 1 } else { x + 6 }, y + 1, if (time * 3.0) as i32 % 2 == 0 { 0xFFFF_4060 } else { 0x80FF_4060 });
    let beam = if right { x + 7 } else { x - 5 };
    c.fill(beam, y, beam + 4, y + 1, 0x20FF_E9A0);
}

fn rain(c: &mut Canvas, time: f32) {
    let mut random = Rng::new(555);
    for _ in 0..110 {
        let speed = random.range(110.0, 170.0);
        let x = random.next(290);
        let land = 119 + random.next(16);
        let offset = random.range(0.0, 10.0);
        let length = 3 + random.next(2);
        let fall = (land + 10) as f32 / speed;
        let local = (time + offset) % (fall + 0.22);
        if local < fall {
            let y = -10.0 + local * speed;
            for k in 0..length {
                let px = x - round((y - k as f32) / 3.0) + k / 3;
                c.dot(px, round(y) - k, alpha(0.45 - k as f32 * 0.08, 0xB8C8F0));
            }
        } else {
            let f = (local - fall) / 0.22;
            let px = x - round(land as f32 / 3.0);
            let splash = (round((1.0 - f) * 150.0) as u32) << 24 | 0xCFD8FF;
            let out = 1 + (f * 2.0) as i32;
            c.dot(px - out, land, splash);
            c.dot(px + out, land, splash);
        }
    }
}
