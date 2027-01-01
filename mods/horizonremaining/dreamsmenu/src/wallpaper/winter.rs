// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Winter forest: a cabin with a smoking chimney in falling snow.
use super::{Canvas, H, Rng, W, Wallpaper, alpha, dither, dither_mix, luma, mix, noise, noise2, round, shade, step};
use crate::mth::sin;

const SNOW: u32 = 0xEAF3FB;
const SNOW_SHADE: u32 = 0xC2D4EC;

pub struct Winter(Canvas);

fn ground(x: i32) -> i32 {
    112 + round(2.0 * noise(x, 0.06, 3.3))
}

impl Default for Winter {
    fn default() -> Self {
        const SKY: [(f32, u32); 6] =
            [(0.0, 0x070C24), (28.0, 0x14214A), (50.0, 0x2E4A7E), (64.0, 0x6C8FBF), (74.0, 0xB8D0EA), (100.0, 0xDCEBF7)];
        let mut random = Rng::new(7001);
        let mut c = Canvas::new();
        c.vertical_gradient(&SKY, 24);
        for _ in 0..70 {
            let (x, y) = (random.next(W), random.next(52));
            if random.float() > y as f32 / 52.0 {
                c.set(x, y, mix(c.get(x, y), 0xDDE8FF, 0.3 + random.float() * 0.4));
            }
        }
        sky_glow(&mut c);
        for x in 0..W {
            let top = step(80.0 - 18.0 * noise(x, 0.04, 2.1), 2);
            for y in top..H {
                let color = match y - top {
                    0 | 1 => 0xC4D6EE,
                    depth @ 2..5 => dither_mix(x, y, 0xC4D6EE, 0x7C97C4, (depth - 2) as f32 / 3.0),
                    _ => 0x7C97C4,
                };
                c.set(x, y, color);
            }
        }
        let hill = |c: &mut Canvas, top: &dyn Fn(i32) -> i32, edge: u32, color: u32| {
            for x in 0..W {
                c.rect(x, top(x), 1, H - top(x), color);
                c.set(x, top(x), edge);
            }
        };
        let far = |x| step(92.0 - 7.0 * noise(x, 0.06, 5.0), 2);
        hill(&mut c, &far, 0xD6E4F4, 0x9DB6D8);
        let mut x = 2;
        while x < W {
            spruce(&mut c, x, far(x) + 2, 9 + random.next(7), [0x4A6896, 0x6E8AB8, 0xC4D6EE], false);
            x += 5 + random.next(5);
        }
        let near = |x| step(103.0 - 6.0 * noise(x, 0.08, 8.2), 2);
        hill(&mut c, &near, 0xE2EDF8, 0xC4D6EE);
        let mut x = 0;
        while x < W {
            let edge = (((x - 120).abs() - 38) as f32 / 50.0).clamp(0.0, 1.0);
            let tall = 11 + round(edge * 16.0) + random.next(7);
            // The cabin's own clearing.
            if x <= 182 || x >= 222 {
                spruce(&mut c, x, near(x) + 3, tall, [0x2F4A78, 0x3E5E92, 0xDCE9F6], true);
            }
            x += 6 + random.next(6);
        }
        for x in 0..W {
            let g = ground(x);
            for y in g..H {
                let lumps = noise2(x as f32 * 0.09, y as f32 * 0.5, 1.0);
                let t = ((y - g) as f32 / 24.0).clamp(0.0, 1.0) * 0.42 + lumps * 0.2;
                c.set(x, y, if y == g { 0xF4F9FD } else { dither_mix(x, y, SNOW, SNOW_SHADE, t) });
            }
        }
        for (x, tall) in [(6, 40), (19, 30), (31, 42), (45, 26), (58, 34), (71, 22), (171, 30), (226, 40), (237, 28)] {
            spruce(&mut c, x, ground(x) + 4, tall, [0x15294A, 0x233F66, 0xDCE9F6], true);
        }
        cabin(&mut c);
        for (x, tall) in [(12, 50), (38, 46), (237, 54), (64, 28)] {
            spruce(&mut c, x, ground(x) + 6, tall, [0x112240, 0x1C3558, 0xDCE9F6], true);
        }
        for x in [96, 128, 112] {
            let g = ground(x);
            for dx in -5..=5 {
                let h = round(2.4 * (1.0 - (dx * dx) as f32 / 30.0));
                for i in 0..h {
                    c.set(x + dx, g - 1 - i, if i == h - 1 { 0xF8FBFE } else { SNOW });
                }
            }
        }
        warm_tint(&mut c);
        Self(c)
    }
}

fn spruce(c: &mut Canvas, cx: i32, base: i32, height: i32, [dark, mid, snow]: [u32; 3], lit: bool) {
    let top = base - height;
    for i in 0..height {
        let (tier, row) = (i / 4, i % 4);
        let half = round(1.0 + tier as f32 * 1.8 + row as f32 * 0.6);
        for dx in -half..=half {
            let bare = row != 0 || dx.abs() >= half || (dx + tier) % 3 == 0 || !lit && dx >= 0;
            let mut color = if lit && dx >= half - 1 && row > 0 { mid } else { dark };
            if !bare {
                color = snow;
            } else if row == 3 {
                color = shade(color, 0.82);
            }
            c.set(cx + dx, top + i, color);
        }
    }
    c.rect(cx, base, 1, 2, 0x2A1E1A);
    c.set(cx, top - 1, snow);
}

fn cabin(c: &mut Canvas) {
    const X: i32 = 188;
    const BASE: i32 = 113;
    c.halo(X + 8, BASE + 1, 15, 0xFFB347, 0.42);
    for y in BASE - 11..=BASE {
        let seam = (BASE - y) % 3 == 2;
        for dx in 0..28 {
            let color = match dx {
                0 | 27 => 0x2C1A12,
                _ if seam => 0x3A2218,
                _ if (dx + y) % 7 == 0 => 0x6A4632,
                _ => 0x5A3A28,
            };
            c.set(X + dx, y, color);
        }
    }
    for (dx, y) in (88..BASE - 12).flat_map(|y| (0..5).map(move |dx| (dx, y))) {
        c.set(205 + dx, y, if (dx + y) % 3 == 0 { 0x6C6674 } else { 0x56505E });
    }
    c.rect(204, 87, 7, 1, SNOW);
    for r in 0..10 {
        let half = round(r as f32 * 1.5);
        for dx in -half - 2..=half + 2 {
            let mut color = if r >= 8 && dx.abs() > half - 1 { 0x3A2F4A } else { SNOW };
            if r >= 7 && (dx + r) % 4 == 0 {
                color = SNOW_SHADE;
            }
            c.set(X + 14 + dx, BASE - 20 + r, color);
        }
    }
    for dx in [-14, -9, -3, 4, 9, 13] {
        c.set(X + 14 + dx, BASE - 9, 0xBFE0F4);
    }
    for (x, y, w, h, color) in [
        (5, 8, 6, 5, 0xFFD36B),
        (5, 6, 6, 1, 0xE9A94A),
        (7, 8, 1, 5, 0x5A3A28),
        (4, 9, 8, 1, 0x2C1A12),
        (4, 3, 8, 1, 0x2C1A12),
        (17, 8, 5, 9, 0x2B1A12),
        (18, 7, 3, 3, 0x3C2619),
        (15, 7, 1, 1, 0xFFC45A),
    ] {
        c.rect(X + x, BASE - y, w, h, color);
    }
    c.halo(X + 15, BASE - 7, 5, 0xFFB347, 0.3);
    for dx in -2..30 {
        c.set(X + dx, BASE + 1, SNOW);
        if dx % 5 != 0 {
            c.set(X + dx, BASE, 0xF4F9FD);
        }
    }
}

fn sky_glow(c: &mut Canvas) {
    for (x, y) in (0..108).flat_map(|y| (0..W).map(move |x| (x, y))) {
        let (dx, dy) = ((x - 200) as f32, (y - 88) as f32);
        let f = f64::from(-(dx * dx / 4232.0 + dy * dy / 800.0)).exp() as f32 * 0.5;
        let q = dither(x, y, f * 10.0);
        if q > 0 {
            c.set(x, y, mix(c.get(x, y), 0xF6D8B0, q as f32 / 10.0));
        }
    }
}

fn warm_tint(c: &mut Canvas) {
    for (x, y) in (70..H).flat_map(|y| (120..W).map(move |x| (x, y))) {
        let color = c.get(x, y);
        if luma(color) < 0.72 {
            continue;
        }
        let f = f64::from(-((x - 200) * (x - 200)) as f32 / 2888.0).exp() as f32 * 0.34;
        let q = dither(x, y, f * 8.0);
        if q > 0 {
            c.set(x, y, mix(color, 0xFFD9A8, q as f32 / 8.0));
        }
    }
}

impl Wallpaper for Winter {
    fn still(&self) -> &Canvas {
        &self.0
    }
    fn animate(&self, c: &mut Canvas, time: f32) {
        let flame = 0.5 + 0.5 * sin(time * 5.3) * sin(time * 2.1 + 1.0);
        c.fill(193, 105, 199, 110, alpha(0.16 * flame, 0xFFF4C0));
        c.fill(194, 109, 198, 110, alpha(0.3 * (1.0 - flame), 0xE98A2A));
        for i in (0..9).rev() {
            let n = i as f32;
            let age = (time + n * 6.0 / 9.0) % 6.0 / 6.0;
            let x = 207.0 + sin(age * 5.0 + n) * 1.6 + age * age * 14.0;
            let size = 1 + (age * 4.2) as i32;
            let shown = (1.0 - age) * 0.85 * (age * 10.0).min(1.0);
            let (x, y) = (round(x) - size / 2, round(86.0 - age * 36.0) - size / 2);
            c.fill(x, y, x + size, y + size, alpha(shown, 0xDDE5F2));
            if size >= 3 {
                c.fill(x + 1, y - 1, x + size - 1, y, alpha(shown * 0.7, 0xDDE5F2));
                c.fill(x + 1, y + size, x + size - 1, y + size + 1, alpha(shown * 0.4, 0xB8C6DC));
            }
        }
        // Three layers of snow, far to near.
        let mut random = Rng::new(31);
        for i in 0..96 {
            let (layer, slow, fast, sway) = match i {
                0..46 => (0.0, 6.0, 9.0, 2.0),
                46..78 => (1.0, 12.0, 16.0, 2.0),
                _ => (2.0, 22.0, 28.0, 3.0),
            };
            let speed = random.range(slow, fast);
            let (x0, y0) = (random.range(0.0, 240.0), random.range(0.0, 141.0));
            let phase = random.range(0.0, 6.28);
            let x = round((x0 + sin(time * 0.7 + phase) * sway + time * (1.2 + layer)) % 240.0);
            let y = round((y0 + time * speed) % 141.0 - 3.0);
            match i {
                0..46 => c.dot(x, y, alpha(0.5, 0xF4F9FF)),
                46..78 => c.dot(x, y, alpha(0.78, 0xF4F9FF)),
                _ => c.fill(x, y, x + 2, y + 2, alpha(0.92, 0xFFFFFF)),
            }
        }
    }
}
