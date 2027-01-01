// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! What glows without a shadow: the garland's bulbs and the dust in the moonbeam.
use super::{fnr_dreams_fx::Vertex, fnr_dreams_layout::Layout, fnr_dreams_mesh as mesh, fnr_dreams_mth as mth};
use glam::{Mat4, Vec3};

fn vertex(pos: [f32; 3], rgb: [f32; 3]) -> Vertex {
    let [r, g, b] = rgb.map(|c| (c * 255.0).clamp(0.0, 255.0) as u8);
    Vertex { pos, color: [r, g, b, 255], uv: [0.0; 2], light: [240; 2], normal: [0, 127, 0, 0] }
}

pub fn bulbs(room: &Layout, time: f32, out: &mut Vec<Vertex>) {
    const HALF: f32 = 0.045;
    for bulb in &room.bulbs {
        let wave = 0.5 + 0.5 * mth::sin(time * 2.3 + bulb.phase);
        let shine = 0.45 + 0.55 * wave * wave;
        let rgb = [bulb.r, bulb.g, bulb.b].map(|c| c * shine);
        let at = [bulb.x, bulb.y, bulb.z];
        for d in 0..6 {
            let corners = mesh::corners(d, at.map(|c| c - HALF), at.map(|c| c + HALF));
            out.extend(corners.map(|p| vertex(p, rgb)));
        }
    }
}

/// `java.util.Random`'s generator, which Minecraft's `RandomSource.create(seed)` is.
struct Random(u64);

impl Random {
    fn new(seed: u64) -> Self {
        Self((seed ^ 0x5DEECE66D) & ((1 << 48) - 1))
    }
    fn float(&mut self) -> f32 {
        self.0 = (self.0.wrapping_mul(0x5DEECE66D).wrapping_add(0xB)) & ((1 << 48) - 1);
        (self.0 >> 24) as f32 * 5.960_464_5e-8
    }
}

struct Mote {
    pos: [f32; 3],
    phase: f32,
    size: f32,
}

pub struct Dust {
    motes: Vec<Mote>,
    time: f32,
}

impl Dust {
    pub fn new(room: &Layout) -> Self {
        let mut random = Random::new(1234);
        let (min, max) = (room.room_min, room.room_max);
        let motes = (0..140)
            .map(|i| {
                let near_shaft = i < 98;
                let range = |near: [f32; 2], a: usize| {
                    if near_shaft { near } else { [min[a], max[a] - min[a]] }
                };
                let pos = [range([0.8, 3.4], 0), [0.1, 3.7], range([-3.9, 5.0], 2)]
                    .map(|[from, span]| from + random.float() * span);
                let phase = random.float() * std::f32::consts::TAU;
                Mote { pos, phase, size: 0.006 + random.float() * 0.01 }
            })
            .collect();
        Self { motes, time: 0.0 }
    }
    pub fn update(&mut self, dt: f32) {
        self.time += dt;
        let t = self.time;
        for Mote { pos: [x, y, z], phase: p, .. } in &mut self.motes {
            *x += mth::sin(t * 0.21 + *p) * 0.012 * dt;
            *z += mth::cos(t * 0.17 + *p * 1.3) * 0.012 * dt;
            *y += (mth::sin(t * 0.3 + *p * 2.1) * 0.015 - 0.006) * dt;
            if *y < 0.05 {
                *y = 3.8;
            }
        }
    }
    pub fn draw(&self, room: &Layout, view: Mat4, strength: f32, out: &mut Vec<Vertex>) {
        if strength <= 0.01 {
            return;
        }
        // The camera's own right and up, so every mote faces it.
        let (right, up) = (view.row(0).truncate(), view.row(1).truncate());
        for mote in &self.motes {
            let lit = if in_moonbeam(room, mote.pos) { 1.0 } else { 0.08 };
            let twinkle = 0.6 + 0.4 * mth::sin(self.time * 2.3 + mote.phase * 5.0);
            let b = lit * twinkle * strength;
            if b < 0.02 {
                continue;
            }
            let (at, s) = (Vec3::from(mote.pos), mote.size);
            out.extend([[-s, -s], [s, -s], [s, s], [-s, s]].map(|[x, y]| {
                vertex((at + right * x + up * y).into(), [0.55 * b, 0.62 * b, 0.78 * b])
            }));
        }
    }
}

/// Whether the light through the window reaches a point.
fn in_moonbeam(room: &Layout, [x, y, z]: [f32; 3]) -> bool {
    let (min, max, dir) = (room.window_min, room.window_max, room.moon_dir);
    if z <= min[2] {
        return false;
    }
    let s = (min[2] - z) / dir[2];
    let (hx, hy) = (x + dir[0] * s, y + dir[1] * s);
    hx > min[0] && hx < max[0] && hy > min[1] && hy < max[1]
}
