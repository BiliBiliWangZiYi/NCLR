// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Space: voxel planets, a ring, a satellite and comets.
use super::{Canvas, H, Rng, W, Wallpaper, alpha, dither, lerp, mix, noise2, round, shade};
use crate::mth::{cos, sin};

/// Middle and radius.
const PLANETS: [[i32; 3]; 5] = [[36, 98, 34], [204, 36, 20], [176, 108, 11], [18, 22, 7], [224, 92, 6]];

pub struct Space {
    still: Canvas,
    twinklers: Vec<[i32; 3]>,
}

impl Default for Space {
    fn default() -> Self {
        let mut c = Canvas::new();
        c.vertical_gradient(&[(0.0, 0x04050E), (55.0, 0x0A0B24), (100.0, 0x140F30)], 20);
        nebula(&mut c);
        let mut random = Rng::new(4242);
        for _ in 0..190 {
            let (x, y) = (random.next(W), random.next(H));
            let color = [0xFFFFFF, 0xBFD0FF, 0xFFE3B0][random.next(3) as usize];
            c.set(x, y, mix(c.get(x, y), color, 0.25 + random.float() * 0.75));
        }
        let [earth, giant, red, moon, ice] = PLANETS;
        ring(&mut c, giant, true);
        planet(&mut c, earth, 4, 0x6FB6FF, 1.0, |n, y, cloud| match n {
            _ if (y as f32 + 0.5).abs() > 7.5 && n > 0.25 || cloud > 0.8 => 0xEAF2FA,
            _ if n < 0.34 => 0x1F4F9A,
            _ if n < 0.5 => 0x2F7FC4,
            _ if n < 0.56 => 0xD9C27A,
            _ if n < 0.8 => 0x4E9A3A,
            _ => 0x2F6B2A,
        });
        planet(&mut c, giant, 3, 0xFFC890, 2.2, |n, y, _| {
            [0xC8763A, 0xE0A060, 0xA4552B, 0xF0C890, 0xB86A34][(y + i32::from(n > 0.62)).rem_euclid(5) as usize]
        });
        ring(&mut c, giant, false);
        planet(&mut c, red, 2, 0xFF8A5A, 3.1, |n, y, _| match n {
            _ if y <= -4 && n > 0.3 => 0xF2E8E0,
            _ if n < 0.3 => 0x6E2A1D,
            _ if n < 0.55 => 0x8F3320,
            _ if n < 0.8 => 0xB5472B,
            _ => 0xD9754A,
        });
        let three = |low: f32, colors: [u32; 3]| move |n: f32, _: i32, _: f32| colors[usize::from(n >= low) + usize::from(n >= 0.7)];
        planet(&mut c, moon, 2, 0xB0B8C8, 4.4, three(0.3, [0x6C727E, 0x9AA0AA, 0xB8BDC6]));
        planet(&mut c, ice, 2, 0xA0F0FF, 5.7, three(0.35, [0x4FA8C4, 0x7FD6E8, 0xB8F0F8]));

        let mut twinklers = Vec::new();
        let mut random = Rng::new(99);
        while twinklers.len() < 34 {
            let (x, y) = (random.next(W), random.next(H));
            let hidden = PLANETS.iter().any(|&[px, py, r]| (x - px).pow(2) + (y - py).pow(2) <= (r + 3).pow(2));
            if !hidden {
                twinklers.push([x, y, random.next(1000)]);
            }
        }
        Self { still: c, twinklers }
    }
}

fn nebula(c: &mut Canvas) {
    let (dx, dy) = (240.0f32, -98.0f32);
    let len = (dx * dx + dy * dy).sqrt();
    let (ux, uy) = (dx / len, dy / len);
    for (x, y) in (0..H).flat_map(|y| (0..W).map(move |x| (x, y))) {
        let (rx, ry) = (x as f32, y as f32 - 118.0);
        let across = rx * -uy + ry * ux;
        let along = ((rx * ux + ry * uy) / len).clamp(0.0, 1.0);
        let band = f64::from(-(across * across) / 800.0).exp() as f32;
        let density = band * (0.45 + 0.55 * noise2(x as f32 * 0.07, y as f32 * 0.09, 1.3));
        let q = dither(x, y, (density * 5.0).clamp(0.0, 4.0));
        if q > 0 {
            let mut tint = mix(0x6A2C8F, 0x1E6E9C, ((along - 0.25) * 1.6).clamp(0.0, 1.0));
            if density > 0.62 {
                tint = mix(tint, 0xC0508E, 0.45);
            }
            c.set(x, y, mix(c.get(x, y), tint, q as f32 * 0.13));
        }
    }
}

/// A ball of cells; `surface` colours one by its noise, its row and its clouds.
fn planet(c: &mut Canvas, [cx, cy, radius]: [i32; 3], cell: i32, air: u32, seed: f32, surface: impl Fn(f32, i32, f32) -> u32) {
    c.halo(cx, cy, radius + 7, air, 0.34);
    let cells = radius / cell + 1;
    let r = radius as f32;
    for (gx, gy) in (-cells..cells).flat_map(|gy| (-cells..cells).map(move |gx| (gx, gy))) {
        let [ox, oy] = [gx, gy].map(|g| (g as f32 + 0.5) * cell as f32);
        if ox * ox + oy * oy > r * r {
            continue;
        }
        let (nx, ny) = (ox / r, oy / r);
        let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
        let light = nx * -0.55 + ny * -0.6 + nz * 0.58;
        let level = match light {
            _ if light > 0.78 => 1.2,
            _ if light > 0.5 => 1.0,
            _ if light > 0.25 => 0.8,
            _ if light > 0.0 => 0.58,
            _ => 0.38,
        };
        let (fx, fy) = (gx as f32, gy as f32);
        let n = noise2(fx * 0.55, fy * 0.55, seed);
        let cloud = noise2(fx * 0.8 + 9.0, fy * 0.8, seed + 3.0);
        let mut base = shade(surface(n, gy, cloud), level);
        if light <= 0.0 {
            base = mix(base, 0x0A0C24, 0.35);
        }
        let (x, y) = (cx + round(ox - cell as f32 / 2.0), cy + round(oy - cell as f32 / 2.0));
        c.rect(x, y, cell, cell, base);
        if cell >= 3 {
            for i in 0..cell {
                c.set(x + i, y, shade(base, 1.14));
                c.set(x, y + i, shade(base, 1.08));
                c.set(x + i, y + cell - 1, shade(base, 0.86));
                c.set(x + cell - 1, y + i, shade(base, 0.9));
            }
        }
    }
}

/// The half of the ring behind the planet, or the one before it.
fn ring(c: &mut Canvas, [cx, cy, _]: [i32; 3], back: bool) {
    for dx in -35..=35 {
        let t = dx as f32 / 35.0;
        let arc = (1.0 - t * t).sqrt() * 9.0;
        let side = if back { -1.0 } else { 1.0 };
        for (w, color) in [0xE8D8B0, 0xC9B28A, 0x9C8760].into_iter().enumerate() {
            let y = cy + round(dx as f32 * 0.2 + side * (arc - w as f32 * 0.8));
            c.set(cx + dx, y, shade(color, if dx < 8 { 1.0 } else { 0.78 }));
        }
    }
}

impl Wallpaper for Space {
    fn still(&self) -> &Canvas {
        &self.still
    }
    fn animate(&self, c: &mut Canvas, time: f32) {
        for (i, &[x, y, seed]) in self.twinklers.iter().enumerate() {
            let glow = 0.5 + 0.5 * sin(time * (0.7 + (seed % 7) as f32 * 0.3) + seed as f32);
            c.dot(x, y, alpha(glow * glow, 0xF2F5FF));
            if i % 5 == 0 {
                for (x, y) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                    c.dot(x, y, alpha(glow * 0.45, 0xC8D2FF));
                }
            }
        }
        satellite(c, time);
        comet(c, time);
    }
}

fn satellite(c: &mut Canvas, time: f32) {
    let angle = time * 0.22;
    let s = sin(angle);
    let (x, y) = (36 + round(cos(angle) * 46.0), 94 + round(s * 12.0));
    let behind = s < 0.0 && (x - 36).pow(2) + (y - 98).pow(2) < 1156;
    if !behind {
        c.fill(x, y, x + 2, y + 1, 0xFFD8_DCE6);
        c.dot(x, y + 1, 0xFF8E_96A8);
        c.dot(x - 2, y, 0x80FF_FFFF);
    }
}

fn comet(c: &mut Canvas, time: f32) {
    const PATHS: [[f32; 4]; 3] = [[150.0, -8.0, 70.0, 52.0], [245.0, 128.0, 130.0, 70.0], [-8.0, 8.0, 62.0, 44.0]];
    let index = (time / 18.0) as i32;
    let p = (time - index as f32 * 18.0) / 4.5;
    if p > 1.0 {
        return;
    }
    let [x0, y0, x1, y1] = PATHS[index as usize % PATHS.len()];
    let at = |q: f32| (round(lerp(q, x0, x1)), round(lerp(q, y0, y1)));
    let shown = (p * 8.0).min((1.0 - p) * 8.0).min(1.0);
    for k in (0..=17).rev() {
        let q = p - k as f32 * 0.012;
        if q < 0.0 {
            continue;
        }
        let (x, y) = at(q);
        let fade = 1.0 - k as f32 / 18.0;
        let size = if k < 4 { 2 } else { 1 };
        c.fill(x, y, x + size, y + size, alpha(fade * fade * shown * 0.9, if k < 8 { 0xD8F2FF } else { 0x8FC8FF }));
    }
    let (x, y) = at(p);
    c.fill(x - 1, y - 1, x + 2, y + 2, alpha(0.35 * shown, 0xBFE6FF));
    c.fill(x, y, x + 2, y + 2, alpha(shown, 0xFFFFFF));
}
