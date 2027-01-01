// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Coral reef: kelp, fish and bubbles in the light from above.
use super::{Canvas, H, Rng, W, Wallpaper, alpha, dither, dither_mix, mix, noise, round, step};
use crate::mth::sin;

const DEEP: u32 = 0x0B3F7A;
const OPAQUE: u32 = 0xFF00_0000;

/// Place, ground, length, swing, speed in tenths, and whether it stands before the fish.
const KELP: [(i32, i32, i32, f32, f32, bool); 12] = [
    (5, 126, 40, 3.0, 9.0, false),
    (13, 128, 52, 4.0, 8.0, true),
    (23, 127, 34, 3.0, 11.0, true),
    (57, 126, 44, 4.0, 7.0, true),
    (67, 128, 30, 3.0, 10.0, false),
    (174, 127, 36, 3.0, 9.0, true),
    (186, 128, 50, 4.0, 7.0, true),
    (199, 127, 30, 3.0, 11.0, false),
    (222, 128, 46, 4.0, 8.0, true),
    (233, 126, 38, 3.0, 10.0, false),
    (92, 125, 14, 2.0, 9.0, false),
    (147, 125, 16, 2.0, 8.0, false),
];

struct Fish {
    len: i32,
    tall: i32,
    body: u32,
    belly: u32,
    tail: u32,
    stripe: u32,
    y: i32,
    speed: f32,
    right: bool,
    offset: f32,
    school: bool,
}

const fn fish(size: [i32; 2], colors: [u32; 4], y: i32, speed: f32, right: bool, offset: f32) -> Fish {
    let ([len, tall], [body, belly, tail, stripe]) = (size, colors);
    Fish { len, tall, body, belly, tail, stripe, y, speed, right, offset, school: len == 6 }
}

const CLOWN: [u32; 4] = [0xFF7A2E, 0xFFB070, 0xE85A1A, 0xFFF4E0];
const TANG: [u32; 4] = [0x2F6BFF, 0x7FB0FF, 0xFFD23D, 0x10204A];
const SILVER: [u32; 4] = [0x8FB8D8, 0xE8F4FF, 0x6E98BC, 0x8FB8D8];
const FISH: [Fish; 11] = [
    fish([9, 5], CLOWN, 52, 10.0, true, 20.0),
    fish([9, 5], CLOWN, 58, 10.0, true, 5.0),
    fish([11, 6], TANG, 84, 7.0, false, 60.0),
    fish([11, 6], TANG, 76, 7.0, false, 130.0),
    fish([10, 5], [0xFFD23D, 0xFFF08A, 0xFFB000, 0xFFD23D], 38, 13.0, true, 90.0),
    fish([6, 3], SILVER, 30, 17.0, false, 10.0),
    fish([6, 3], SILVER, 33, 17.0, false, 14.0),
    fish([6, 3], SILVER, 28, 17.0, false, 19.0),
    fish([6, 3], SILVER, 31, 17.0, false, 25.0),
    fish([6, 3], SILVER, 35, 17.0, false, 8.0),
    fish([24, 8], [0x0C3468; 4], 18, 4.0, true, 70.0),
];

pub struct Reef(Canvas);

fn floor(x: i32) -> i32 {
    121 + round(3.0 * noise(x, 0.07, 2.2))
}

impl Default for Reef {
    fn default() -> Self {
        let mut random = Rng::new(2468);
        let mut c = Canvas::new();
        c.vertical_gradient(&[(0.0, 0x1B7FC0), (18.0, 0x125FA0), (45.0, DEEP), (75.0, 0x072A5A), (100.0, 0x041638)], 26);
        for x in 0..W {
            let y = 1 + round(sin(x as f32 * 0.21) + sin(x as f32 * 0.07 + 2.0));
            for (y, color, much) in [(y, 0xBFEFFF, 0.6), (y + 1, 0x6FD0F0, 0.4), (0, 0xE8FAFF, 0.5)] {
                c.set(x, y, mix(c.get(x, y), color, much));
            }
        }
        rays(&mut c);
        for x in 0..W {
            let edge = (((x - 120).abs() - 34) as f32 / 50.0).clamp(0.0, 1.0);
            let top = step(112.0 - edge * 30.0 * noise(x, 0.06, 1.1) - 4.0 * noise(x, 0.2, 3.0), 2);
            for y in top..H {
                let far = mix(c.get(x, y), 0x063064, 0.62);
                c.set(x, y, if y == top { mix(far, 0x3A8AC8, 0.18) } else { far });
            }
        }
        for i in 0..9 {
            let x = 6 + i * 27 + random.next(10);
            let base = 112 + random.next(6);
            let h = 8 + random.next(8);
            c.rect(x, base - h, 1, h, 0x0A3C78);
            for i in (0..h).step_by(2) {
                let w = ((h - i) / 3).max(1);
                c.rect(x - w, base - h + i, w * 2 + 1, 1, 0x0A3C78);
            }
        }
        for x in 0..W {
            let f = floor(x);
            for y in f..H {
                let depth = ((y - f) as f32 / 16.0).clamp(0.0, 1.0);
                let sand = dither_mix(x, y, 0xD2BC86, 0xA8955E, depth * 0.7);
                c.set(x, y, if y == f { 0xE2D096 } else { mix(sand, DEEP, 0.12 + depth * 0.2) });
            }
        }
        for _ in 0..26 {
            let x = random.next(W);
            let y = floor(x) + 2 + random.next(9);
            c.rect(x, y, 2 + random.next(3), 1, 0xD8C48C);
        }
        // Each coral's colour, its shadow and its light.
        const RED: [u32; 3] = [0xFF5FA2, 0xC23A7A, 0xFF9CCB];
        const PURPLE: [u32; 3] = [0x9B5DE5, 0x6A3AB0, 0xC9A0FF];
        branching(&mut c, 14, floor(14) + 2, 46, [0xFF7A3D, 0xD9531E, 0xFFA566], &mut random);
        brain(&mut c, 42, floor(42) + 2, 16, RED);
        tubes(&mut c, 62, floor(62) + 2, PURPLE, &mut random);
        fan(&mut c, 28, floor(28) + 2, 15, [0xE8403A, 0xA82A28, 0xFF8070]);
        starfish(&mut c, 50, floor(50) + 6);
        brain(&mut c, 172, floor(172) + 2, 13, [0x3DD6C0, 0x1E9C8C, 0x8CF2E4]);
        tubes(&mut c, 192, floor(192) + 2, [0xFFD23D, 0xD9A010, 0xFFEE90], &mut random);
        branching(&mut c, 218, floor(218) + 2, 54, RED, &mut random);
        fan(&mut c, 236, floor(236) + 2, 14, PURPLE);
        brain(&mut c, 204, floor(204) + 3, 9, [0xFFA040, 0xD06A18, 0xFFD090]);
        starfish(&mut c, 180, floor(180) + 7);
        Self(c)
    }
}

fn rays(c: &mut Canvas) {
    for [from, wide, bright] in [[18.0f32, 12.0f32, 1.0f32], [64.0, 9.0, 0.8], [112.0, 14.0, 0.5], [170.0, 11.0, 0.9], [216.0, 13.0, 1.0]] {
        for y in 0..118 {
            let down = y as f32;
            let centre = from + down * 0.38;
            let half = wide / 2.0 + down * 0.11;
            let fade = 1.0 - down / 118.0;
            let mut x = (centre - half) as i32 - 1;
            while x as f32 <= centre + half + 1.0 {
                let e = 1.0 - (x as f32 - centre).abs() / half;
                let q = if e > 0.0 { dither(x, y, e * fade * bright * 0.85 * 5.0) } else { 0 };
                if q > 0 {
                    c.set(x, y, mix(c.get(x, y), 0xA8E8FF, q as f32 * 0.07));
                }
                x += 1;
            }
        }
    }
}

fn branching(c: &mut Canvas, x: i32, base: i32, h: i32, [main, dark, light]: [u32; 3], random: &mut Rng) {
    let trunk = [x, base - h * 2 / 5];
    c.line([x, base], trunk, 5, dark);
    for (dx, dy, thick) in [(0, -h, 3), (-9, -h * 2 / 3, 3), (10, -h * 3 / 4, 3), (-15, -h / 2, 2), (17, -h * 3 / 5, 2)] {
        let [ex, ey] = [x + dx, base + dy];
        let from = [x + dx / 3, base - h / 5 - random.next(5)];
        c.line(from, [ex, ey], thick + 1, dark);
        c.line(from, [ex, ey], thick, main);
        c.line([from[0] + 1, from[1]], [ex + 1, ey], 1, light);
        c.line([ex, ey], [ex - 3, ey - 5], 2, main);
        c.line([ex, ey], [ex + 3, ey - 6], 2, main);
        c.set(ex - 3, ey - 6, light);
        c.set(ex + 3, ey - 7, light);
    }
    c.line([x, base], trunk, 3, main);
    c.line([x + 1, base], [x + 1, trunk[1]], 1, light);
}

fn brain(c: &mut Canvas, cx: i32, base: i32, r: i32, [main, dark, light]: [u32; 3]) {
    for y in 0..r {
        let span = ((r * r - y * y) as f32).max(0.0).sqrt() * 1.25;
        let up = y as f32;
        let mut dx = -span as i32;
        while dx as f32 <= span {
            let across = dx as f32;
            let groove = sin((across + up * 0.6) * 1.1) + sin(up * 1.3 + across * 0.3);
            let mut color = if groove > 0.9 { dark } else { main };
            if y >= r - 3 || across - up * 0.3 > span * 0.45 && groove <= 0.9 {
                color = light;
            }
            if across + span < 1.0 || span - across < 1.0 {
                color = dark;
            }
            c.set(cx + dx, base - y, color);
            dx += 1;
        }
    }
}

fn tubes(c: &mut Canvas, x: i32, base: i32, [main, dark, light]: [u32; 3], random: &mut Rng) {
    let mut x = x - 8;
    for (i, tall) in [20, 13, 24, 16, 10].into_iter().enumerate() {
        let odd = i as i32 % 2;
        let w = 4 + odd;
        let h = tall + random.next(3);
        c.rect(x, base - h, w, h, main);
        c.rect(x, base - h, 1, h, dark);
        c.rect(x + w - 1, base - h, 1, h, light);
        c.rect(x + 1, base - h, w - 2, 2, dark);
        c.rect(x + 1, base - h + 1, w - 2, 1, 0x1A0F3A);
        x += w + odd;
    }
}

fn fan(c: &mut Canvas, x: i32, base: i32, r: i32, [main, dark, light]: [u32; 3]) {
    c.rect(x, base - 4, 2, 4, dark);
    for (dx, dy) in (0..=r).flat_map(|dy| (-r..=r).map(move |dx| (dx, dy))) {
        let d = ((dx * dx + dy * dy) as f32).sqrt();
        if d > r as f32 || d < 2.0 {
            continue;
        }
        let vein = round(f64::from(dy).atan2(f64::from(dx)) as f32 * 7.0);
        let color = match vein.rem_euclid(2) {
            _ if d > r as f32 - 2.5 => light,
            0 => main,
            _ => dark,
        };
        c.set(x + dx, base - 4 - dy, color);
    }
}

fn starfish(c: &mut Canvas, x: i32, y: i32) {
    c.rect(x, y, 3, 3, 0xFF8A3D);
    for (dx, dy) in [(1, -1), (1, 3), (-1, 1), (3, 1)] {
        c.set(x + dx, y + dy, 0xFF8A3D);
    }
    c.set(x + 1, y + 1, 0xFFD0A0);
}

impl Wallpaper for Reef {
    fn still(&self) -> &Canvas {
        &self.0
    }
    fn animate(&self, c: &mut Canvas, time: f32) {
        for (r, [from, wide]) in [[18.0f32, 12.0f32], [64.0, 9.0], [170.0, 11.0], [216.0, 13.0]].into_iter().enumerate() {
            let r = r as f32;
            for y in (2..100).step_by(3) {
                let down = y as f32;
                let centre = from + down * 0.38;
                let half = wide / 2.0 * 0.55 + down * 0.06;
                let wave = 0.5 + 0.5 * sin(time * (0.45 + r * 0.11) + r * 1.7 + down * 0.05);
                let shown = 0.075 * wave * (1.0 - down / 100.0);
                c.fill(round(centre - half), y, round(centre + half), y + 3, alpha(shown, 0xC8F4FF));
            }
        }
        let mut random = Rng::new(77);
        for i in 0..26 {
            let n = i as f32;
            let x = (random.range(0.0, 240.0) + time * random.range(1.0, 3.0)) % 240.0;
            let y = random.range(8.0, 112.0) + sin(time * 0.5 + n) * 3.0;
            let twinkle = 0.5 + 0.5 * sin(time * 1.3 + n * 2.1);
            c.dot(round(x), round(y), alpha(0.18 + 0.3 * twinkle, 0xCFF3FF));
        }
        for front in [false, true] {
            if front {
                FISH.iter().for_each(|f| swim(c, time, f));
            }
            let colors = if front { [0x2A9D5C, 0x56D083] } else { [0x1E7A55, 0x2E9B66] };
            for &(x, base, len, swing, speed, _) in KELP.iter().filter(|k| k.5 == front) {
                kelp(c, time, [x, base, len], [swing, speed / 10.0], colors);
            }
        }
        bubbles(c, time);
    }
}

fn kelp(c: &mut Canvas, time: f32, [x, base, len]: [i32; 3], [swing, speed]: [f32; 2], [main, light]: [u32; 2]) {
    // The part drawn next: where it began and its column.
    let mut run: Option<(i32, i32)> = None;
    let at = x as f32;
    for s in 0..=len {
        let mut sx = x;
        if s < len {
            let f = s as f32 / len as f32;
            sx = x + round(sin(time * speed + s as f32 * 0.11 + at) * swing * f * f + sin(time * speed * 0.6 + at) * swing * 0.4 * f);
        }
        if run.is_none_or(|r| r.1 != sx) || s == len {
            if let Some((start, column)) = run {
                let width = if (s - start) as f32 > len as f32 * 0.6 { 1 } else { 2 };
                c.fill(column, base - s + 1, column + width + 1, base - start + 1, OPAQUE | main);
                c.fill(column, base - s + 1, column + 1, base - start + 1, OPAQUE | light);
            }
            run = Some((s, sx));
        }
        if s > 4 && s % 7 == 0 && s < len {
            let side = if s / 7 % 2 == 0 { 2 } else { -2 };
            let (a, b) = (sx + 1, sx + 1 + side);
            c.fill(a.min(b), base - s, a.max(b) + 1, base - s + 1, OPAQUE | light);
            c.dot(b + side.signum(), base - s - 1, OPAQUE | main);
        }
    }
}

fn swim(c: &mut Canvas, time: f32, f: &Fish) {
    let span = (W + f.len * 2 + 24) as f32;
    let travel = (time * f.speed + f.offset * 3.0) % span;
    let x = round(if f.right { travel } else { span - travel }) - f.len - 12;
    let mut y = f.y + round(sin(time * 0.6 + f.offset) * 3.0);
    let wag = round(sin(time * 7.0 + f.offset));
    if f.school {
        y += round(sin(time * 1.4 + f.offset * 2.0) * 1.5);
    }
    for i in 0..f.len {
        let t = (i as f32 + 0.5) / f.len as f32;
        let curve = f64::from((t - 0.55) / 0.55).powi(2) as f32;
        let tall = round(f.tall as f32 / 2.0 * 2.0 * (1.0 - curve).max(0.0).sqrt()).max(1);
        let column = if f.right { x + i } else { x + f.len - 1 - i };
        let striped = f.stripe != f.body && (i == f.len / 2 || i == f.len / 2 + 1) && f.len > 8 && f.tall >= 5;
        for k in 0..tall {
            let color = match k {
                _ if striped => f.stripe,
                _ if k as f32 > tall as f32 * 0.62 => f.belly,
                _ => f.body,
            };
            c.dot(column, y - tall / 2 + k, OPAQUE | color);
        }
    }
    let (tail, away) = if f.right { (x - 1, -1) } else { (x + f.len, 1) };
    for i in 0..(f.len / 4).max(1) {
        let column = tail + away * i;
        c.fill(column, y - 1 - i + wag / 2, column + 1, y + 2 + i + wag / 2, OPAQUE | f.tail);
    }
    if (8..20).contains(&f.len) {
        c.dot(if f.right { x + f.len - 3 } else { x + 2 }, y - 1, 0xFF0A_1428);
    }
    if f.len >= 20 {
        let fin = x + f.len / 2 - if f.right { 0 } else { 3 };
        c.fill(fin, y - f.tall / 2 - 3, fin + 3, y - f.tall / 2, OPAQUE | f.body);
    }
}

fn bubbles(c: &mut Canvas, time: f32) {
    const SOURCES: [[f32; 2]; 6] = [[24.0, 112.0], [50.0, 118.0], [66.0, 120.0], [192.0, 116.0], [212.0, 112.0], [230.0, 118.0]];
    for (s, [sx, sy]) in SOURCES.into_iter().enumerate() {
        for k in 0..4 {
            let (sf, kf) = (s as f32, k as f32);
            let rise = 60.0 + ((s * 7 + k * 11) % 30) as f32;
            let age = (time / (rise / (9.0 + ((s + k) % 4) as f32 * 2.5)) + kf * 0.25 + sf * 0.17) % 1.0;
            let (x, y) = (round(sx + sin(age * 9.0 + sf + kf * 2.0) * 2.4), round(sy - age * rise));
            let shown = (age * 8.0).min(1.0) * (1.0 - age * age);
            if (s + k) % 3 == 0 {
                let edge = alpha(0.6 * shown, 0xCFF3FF);
                c.fill(x, y - 1, x + 2, y, edge);
                c.fill(x, y + 2, x + 2, y + 3, edge);
                c.fill(x - 1, y, x, y + 2, edge);
                c.fill(x + 2, y, x + 3, y + 2, edge);
                c.dot(x, y, alpha(0.9 * shown, 0xFFFFFF));
            } else {
                c.dot(x, y, alpha(0.85 * shown, 0xE4F8FF));
                c.dot(x + 1, y + 1, alpha(0.3 * shown, 0xA8E8FF));
            }
        }
    }
}
