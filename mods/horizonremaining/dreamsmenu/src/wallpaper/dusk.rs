// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Dusk: hills, a house with a lit window and fireflies.
use super::{Canvas, H, W, Wallpaper, mix, noise, step};
use crate::mth::{Random, sin};

/// The original's default: a valley at dusk.
pub struct Dusk(Canvas);

impl Default for Dusk {
    fn default() -> Self {
        const SKY: [(f32, u32); 6] =
            [(0.0, 0x0B1030), (35.0, 0x1D2457), (60.0, 0x3D2F6E), (78.0, 0x8A4A78), (90.0, 0xD9735F), (100.0, 0xF2A65A)];
        let mut random = Random::new(20261023);
        let mut c = Canvas::new();
        c.vertical_gradient(&SKY, 22);
        for _ in 0..90 {
            let (x, y) = (random.int(W), random.int(70));
            if random.float() > y as f32 / 70.0 {
                c.set(x, y, mix(c.get(x, y), 0xDDE4FF, 0.35 + random.float() * 0.4));
            }
        }
        c.rect(12, 9, 12, 12, 0xEDEBD2);
        for (x, y, color) in [(15, 12, 0xCFCBB0), (16, 12, 0xCFCBB0), (20, 16, 0xCFCBB0), (14, 17, 0xD8D4BA)] {
            c.set(x, y, color);
        }
        c.halo(18, 15, 14, 0xFFFFFF, 0.1);
        c.halo(206, 84, 26, 0xFFD27A, 0.22);
        c.rect(198, 76, 16, 16, 0xFFD98A);
        c.rect(201, 79, 10, 10, 0xFFF0C2);
        // Three rows of hills, far to near.
        let hills = |c: &mut Canvas, top: &dyn Fn(i32) -> i32, edge: u32, ground: u32| {
            for x in 0..W {
                c.rect(x, top(x), 1, H - top(x), ground);
                c.set(x, top(x), edge);
            }
        };
        let far = |x| step(84.0 - 16.0 * noise(x, 0.045, 1.3), 3);
        let middle = |x| step(100.0 - 8.0 * noise(x, 0.07, 4.2), 2);
        let near = |x| step(116.0 - 4.0 * noise(x, 0.11, 7.9), 1);
        hills(&mut c, &far, 0x5C4685, 0x3B2F66);
        hills(&mut c, &middle, 0x342A5C, 0x261F4A);
        let mut x = 6;
        while x < W - 6 {
            oak(&mut c, x, middle(x), 0x261F4A);
            x += 17 + random.int(14);
        }
        hills(&mut c, &near, 0x161230, 0x161230);
        for x in [12, 24, 88, 104, 196, 214, 229] {
            spruce(&mut c, x, near(x), 9 + random.int(7), 0x161230);
        }
        house(&mut c, 46, near(54));
        let ground = near(68);
        c.rect(68, ground - 2, 1, 2, 0x5A4632);
        c.set(68, ground - 3, 0xFFC45A);
        c.halo(68, ground - 3, 4, 0xFFB347, 0.25);
        Self(c)
    }
}

impl Wallpaper for Dusk {
    fn still(&self) -> &Canvas {
        &self.0
    }
    fn animate(&self, c: &mut Canvas, time: f32) {
        let mut random = Random::new(77);
        for i in 0..26 {
            let (x, y) = (random.int(W), random.int(60));
            let speed = 0.8 + random.float() * 2.0;
            let glow = 0.5 + 0.5 * sin(time * speed + i as f32 * 2.4);
            c.fill(x, y, x + 1, y + 1, ((glow * glow * 230.0) as u32) << 24 | 0xF2F5FF);
            if i % 6 == 0 {
                let arm = ((glow * 120.0) as u32) << 24 | 0xC8D2FF;
                for (x, y) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                    c.fill(x, y, x + 1, y + 1, arm);
                }
            }
        }
        for (i, (from, wide, tall, y)) in [(30, 22, 3, 32), (110, 30, 4, 46), (190, 18, 3, 24)].into_iter().enumerate() {
            let span = (W + wide + 20) as f32;
            let x = ((from as f32 + time * (1.2 + i as f32 * 0.4)) % span) as i32 - wide - 10;
            c.fill(x, y, x + wide, y + tall, 0x30FF_E6EE);
            c.fill(x + 4, y - 2, x + wide - 6, y, 0x22FF_FFFF);
            c.fill(x + 2, y + tall, x + wide - 3, y + tall + 1, 0x38FF_9AA8);
        }
        for i in 0..7 {
            let n = i as f32;
            let x = 40.0 + 40.0 * (0.5 + 0.5 * sin(time * 0.31 + n * 1.9)) + n * 3.0;
            let y = 104.0 + 7.0 * sin(time * 0.45 + n * 2.7);
            let blink = (sin(time * 1.7 + n * 4.1) * 2.0).clamp(0.0, 1.0);
            if blink > 0.05 {
                let (x, y) = (x as i32, y as i32);
                c.fill(x, y, x + 1, y + 1, ((blink * 255.0) as u32) << 24 | 0xE8FF7A);
            }
        }
    }
}

fn oak(c: &mut Canvas, x: i32, ground: i32, color: u32) {
    c.rect(x, ground - 4, 1, 4, color);
    for (dy, half) in [2, 3, 3, 2].into_iter().enumerate() {
        c.rect(x - half, ground - 8 + dy as i32, half * 2 + 1, 1, color);
    }
}

fn spruce(c: &mut Canvas, x: i32, ground: i32, height: i32, color: u32) {
    for i in 0..height {
        let half = ((height - i) / 3 - i32::from(i % 3 == 0)).max(0);
        c.rect(x - half, ground - 1 - i, half * 2 + 1, 1, color);
    }
    c.set(x, ground - height - 1, color);
}

fn house(c: &mut Canvas, x: i32, ground: i32) {
    const WALL: u32 = 0x1C1838;
    c.rect(x, ground - 9, 16, 12, WALL);
    for i in 0..5 {
        c.rect(x - 1 + i * 2, ground - 10 - i, 18 - i * 4, 1, 0x120F26);
    }
    c.rect(x + 3, ground - 7, 3, 3, 0xFFD36B);
    c.set(x + 4, ground - 6, 0xE9A94A);
    c.rect(x + 2, ground - 3, 5, 1, mix(WALL, 0xFFB35C, 0.35));
    c.rect(x + 11, ground - 5, 2, 5, 0x0C0A1A);
}
