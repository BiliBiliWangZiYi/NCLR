//! Smoke, mist and fog that belong to places of Wynncraft, drawn as translucent boxes.
//! Places, sizes and the outline of the mist after WynnVista (MIT); the drawing is this mod's own.
use mod_api::{WorldDepth, WorldQuad};

pub type Point = [f64; 3];

const VENT: Point = [-183.0, 193.0, -1964.0];
const PLUME_HEIGHT: f64 = 520.0;
const PLUME_WIDTH: [f64; 2] = [14.0, 170.0];
const PLUME_DRIFT: [f64; 2] = [150.0, 70.0];
const PLUME_SPEED: f64 = 4.8;
const PLUME_SEEN: f64 = 9000.0;
const PUFFS: u32 = 260;

const ROOTS: [f64; 2] = [254.0, -1300.0];
const ROOTS_CORE: [f64; 2] = [140.0, 90.0];
const ROOTS_SPREAD: f64 = 160.0;
const ROOTS_FLOOR: f64 = 74.0;
const ROOTS_SEEN: f64 = 1200.0;

const WOODS: [f64; 2] = [-1728.0, -1040.0];
const WOODS_CELL: f64 = 48.0;
const WOODS_TOP: f64 = 150.0;
const WOODS_SEEN: f64 = 1400.0;
/// How thick the mist lies over the Mistwoods, 0 to 9, in cells of 48 blocks from the north-west.
const WOODS_MIST: [&str; 12] = crate::table_mist::DATA;

/// The empty space under the Sky Islands: its corners along the ground.
const VOID: [[f64; 2]; 2] = [[560.0, -5056.0], [1808.0, -4192.0]];
const VOID_FLOOR: f64 = -40.0;
const VOID_SEEN: f64 = 640.0;
const BANKS: u32 = 240;
const MOTES: u32 = 90;

#[derive(Clone, Copy)]
pub struct Shown {
    pub smoke: bool,
    pub roots: bool,
    pub mist: bool,
    pub void: bool,
}

/// The same number from 0 to 1 for the same `n` and `salt`, without a pattern.
fn chance(n: u32, salt: u32) -> f64 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x = (x ^ x >> 15).wrapping_mul(0x2C1B_3C6D);
    x = (x ^ x >> 12).wrapping_mul(0x297A_2D39);
    f64::from(x ^ x >> 15) / f64::from(u32::MAX)
}

fn smooth(from: f64, to: f64, x: f64) -> f64 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn far(a: Point, b: Point) -> f64 {
    a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f64>().sqrt()
}

/// 0 at night to 1 by day, for the time of day in ticks.
fn daylight(time: i64) -> f64 {
    let sun = (time.rem_euclid(24_000) as f64 / 24_000.0 * std::f64::consts::TAU).sin();
    0.25 + 0.75 * smooth(-0.3, 0.1, sun)
}

struct Slab {
    low: Point,
    high: Point,
    colour: [f64; 3],
    alpha: f64,
}

impl Slab {
    fn middle(&self) -> Point {
        [0, 1, 2].map(|i| (self.low[i] + self.high[i]) / 2.0)
    }

    /// The faces turned to `eye`, the top the brightest.
    fn faces(&self, eye: Point, out: &mut Vec<WorldQuad>) {
        let ([x0, y0, z0], [x1, y1, z1]) = (self.low, self.high);
        let faces = [
            (eye[1] > y1, 1.0, [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]]),
            (eye[1] < y0, 0.6, [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]]),
            (eye[0] < x0, 0.75, [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]]),
            (eye[0] > x1, 0.75, [[x1, y1, z1], [x1, y0, z1], [x1, y0, z0], [x1, y1, z0]]),
            (eye[2] < z0, 0.85, [[x1, y1, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0]]),
            (eye[2] > z1, 0.85, [[x0, y1, z1], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1]]),
        ];
        let alpha = (self.alpha.clamp(0.0, 1.0) * 255.0) as u32;
        for (_, light, corners) in faces.into_iter().filter(|(seen, ..)| *seen && alpha > 0) {
            let [r, g, b] = self.colour.map(|c| (c * light).clamp(0.0, 255.0) as u32);
            out.push(WorldQuad::new(corners, alpha << 24 | r << 16 | g << 8 | b, WorldDepth::Tested));
        }
    }
}

fn boxed(middle: Point, size: Point, colour: [f64; 3], alpha: f64) -> Slab {
    let low = [0, 1, 2].map(|i| middle[i] - size[i] / 2.0);
    Slab { low, high: [0, 1, 2].map(|i| low[i] + size[i]), colour, alpha }
}

fn smoke(seconds: f64, day: f64, out: &mut Vec<Slab>) {
    for n in 0..PUFFS {
        let up = (chance(n, 1) + seconds * PLUME_SPEED / PLUME_HEIGHT).fract();
        let wide = PLUME_WIDTH[0] + (PLUME_WIDTH[1] - PLUME_WIDTH[0]) * up.powf(1.2);
        let (turn, out_by) = (chance(n, 2) * std::f64::consts::TAU + up * 1.5, chance(n, 3).sqrt() * wide * 0.8);
        let bend = up.powf(1.6);
        let middle = [
            VENT[0] + PLUME_DRIFT[0] * bend + turn.cos() * out_by,
            VENT[1] + PLUME_HEIGHT * up,
            VENT[2] + PLUME_DRIFT[1] * bend + turn.sin() * out_by,
        ];
        let size = 8.0 + 44.0 * up * (0.6 + 0.8 * chance(n, 4));
        let grey = (70.0 + 95.0 * up + 30.0 * chance(n, 5)) * day;
        // Near the vent the crater still lights it from below.
        let glow = 120.0 * (1.0 - up * 8.0).max(0.0);
        let alpha = 0.5 * smooth(0.0, 0.03, up) * (1.0 - smooth(0.55, 1.0, up));
        out.push(boxed(middle, [size, size * 0.8, size], [grey + glow, grey + glow * 0.4, grey], alpha));
    }
}

fn roots(eye: Point, seconds: f64, day: f64, out: &mut Vec<Slab>) {
    const CELL: f64 = 24.0;
    let reach = ROOTS_CORE.map(|core| core + ROOTS_SPREAD);
    let count = reach.map(|r| (2.0 * r / CELL) as u32);
    for n in 0..count[0] * count[1] {
        let cell = [n % count[0], n / count[0]];
        let sway = (seconds * 0.15 + chance(n, 1) * std::f64::consts::TAU).sin();
        let off = [0, 1].map(|i| (f64::from(cell[i]) + 0.5) * CELL - reach[i] + 6.0 * sway);
        let past = [0, 1].map(|i| ((off[i].abs() - ROOTS_CORE[i]).max(0.0)) / ROOTS_SPREAD);
        let thick = 1.0 - smooth(0.0, 1.0, past[0].hypot(past[1]));
        if thick < 0.05 || chance(n, 2) > 0.35 + 0.5 * thick {
            continue;
        }
        let tall = 6.0 + 26.0 * thick * chance(n, 3);
        let middle = [ROOTS[0] + off[0], ROOTS_FLOOR + 22.0 * chance(n, 4) * thick + 2.0 * sway, ROOTS[1] + off[1]];
        let glow = 1.0 - 0.3 * day;
        let colour = [235.0 * glow, (70.0 + 50.0 * chance(n, 5)) * glow, 30.0 * glow];
        // Up close the flat sides would show.
        let near = smooth(20.0, 90.0, far(middle, eye));
        out.push(boxed(middle, [CELL, tall, CELL], colour, 0.17 * thick * near));
    }
}

fn mist_at(x: i32, z: i32) -> f64 {
    let row = usize::try_from(z).ok().and_then(|z| WOODS_MIST.get(z));
    let digit = row.and_then(|row| row.as_bytes().get(usize::try_from(x).ok()?));
    digit.map_or(0.0, |digit| f64::from(digit - b'0') / 9.0)
}

fn in_mist(eye: Point) -> bool {
    let [x, z] = [(eye[0] - WOODS[0]) / WOODS_CELL, (eye[2] - WOODS[1]) / WOODS_CELL].map(|v| v.floor() as i32);
    eye[1] < WOODS_TOP + 14.0 && mist_at(x, z) > 0.2
}

fn mist(eye: Point, seconds: f64, day: f64, out: &mut Vec<Slab>) {
    // In the woods Wynncraft makes the fog itself.
    if in_mist(eye) {
        return;
    }
    for (z, row) in (0..).zip(WOODS_MIST) {
        for x in 0..row.len() as i32 {
            let thick = mist_at(x, z);
            if thick < 0.1 {
                continue;
            }
            let n = (z * 64 + x) as u32;
            let wave = (seconds * 0.1 + chance(n, 1) * std::f64::consts::TAU).sin();
            let top = WOODS_TOP - 45.0 * (1.0 - thick) + 5.0 * wave + 12.0 * chance(n, 2);
            let middle = [WOODS[0] + (f64::from(x) + 0.5) * WOODS_CELL, top - 14.0, WOODS[1] + (f64::from(z) + 0.5) * WOODS_CELL];
            let colour = [205.0, 214.0, 222.0].map(|c| c * day);
            out.push(boxed(middle, [WOODS_CELL, 28.0, WOODS_CELL], colour, 0.55 * thick));
        }
    }
}

fn void(eye: Point, seconds: f64, out: &mut Vec<Slab>) {
    let [[x0, z0], [x1, z1]] = VOID;
    let edge = |x: f64, z: f64| [x - x0, x1 - x, z - z0, z1 - z].into_iter().map(|d| smooth(0.0, 96.0, d)).product::<f64>();
    let middle = [(x0 + x1) / 2.0, VOID_FLOOR, (z0 + z1) / 2.0];
    out.push(boxed(middle, [x1 - x0, 1.0, z1 - z0], [22.0, 12.0, 44.0], 0.9));
    for n in 0..BANKS {
        let x = x0 + (chance(n, 1) * (x1 - x0) + seconds * (0.6 + chance(n, 2))).rem_euclid(x1 - x0);
        let z = z0 + chance(n, 3) * (z1 - z0);
        let size = 24.0 + 64.0 * chance(n, 4);
        let pink = chance(n, 5);
        let colour = [95.0 + 90.0 * pink, 60.0 + 30.0 * pink, 150.0 + 40.0 * pink];
        out.push(boxed([x, -34.0 + 26.0 * chance(n, 6), z], [size, 5.0, size * 0.7], colour, 0.3 * edge(x, z)));
    }
    // Motes keep their place in the world: each lives in a cube of 64 blocks that repeats around the eye.
    for n in 0..MOTES {
        let at = [chance(n, 7) * 64.0, chance(n, 8) * 64.0 + seconds * 2.0, chance(n, 9) * 64.0];
        let at = [0, 1, 2].map(|i| eye[i] + (at[i] - eye[i] + 32.0).rem_euclid(64.0) - 32.0);
        let near = 1.0 - smooth(20.0, 32.0, far(at, eye));
        if at[1] < 60.0 {
            out.push(boxed(at, [0.15; 3], [200.0, 150.0, 255.0], 0.8 * near * edge(at[0], at[2])));
        }
    }
}

/// Everything near enough to be seen from `eye`, the farthest first, as translucent things must be drawn.
pub fn quads(eye: Point, time: i64, seconds: f64, shown: Shown) -> Vec<WorldQuad> {
    let day = daylight(time);
    let mut slabs = Vec::new();
    let beyond = |low: [f64; 2], high: [f64; 2]| {
        let off = |v: f64, low: f64, high: f64| (low - v).max(v - high).max(0.0);
        off(eye[0], low[0], high[0]).hypot(off(eye[2], low[1], high[1]))
    };
    if shown.smoke && far(eye, VENT) < PLUME_SEEN {
        smoke(seconds, day, &mut slabs);
    }
    if shown.roots && beyond(ROOTS, ROOTS) < ROOTS_SEEN {
        roots(eye, seconds, day, &mut slabs);
    }
    let woods_end = [WOODS[0] + 17.0 * WOODS_CELL, WOODS[1] + 12.0 * WOODS_CELL];
    if shown.mist && beyond(WOODS, woods_end) < WOODS_SEEN {
        mist(eye, seconds, day, &mut slabs);
    }
    if shown.void && beyond(VOID[0], VOID[1]) < VOID_SEEN {
        void(eye, seconds, &mut slabs);
    }
    slabs.sort_by(|a, b| far(b.middle(), eye).total_cmp(&far(a.middle(), eye)));
    let mut out = Vec::with_capacity(slabs.len() * 3);
    slabs.iter().for_each(|slab| slab.faces(eye, &mut out));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Shown = Shown { smoke: true, roots: true, mist: true, void: true };

    #[test]
    fn only_what_is_near_is_drawn() {
        let only = |shown| quads([-183.0, 150.0, -1700.0], 6000, 100.0, shown).len();
        assert!((PUFFS as usize..PUFFS as usize * 3).contains(&only(Shown { roots: false, mist: false, void: false, ..ALL })));
        assert_eq!(only(Shown { smoke: false, ..ALL }), quads([-183.0, 150.0, -1700.0], 6000, 100.0, Shown { smoke: false, void: false, ..ALL }).len());
        assert!(quads([20_000.0, 100.0, 20_000.0], 6000, 100.0, ALL).is_empty());
        for eye in [[-1000.0, 200.0, -300.0], [1300.0, 90.0, -4700.0], [254.0, 90.0, -1300.0]] {
            let quads = quads(eye, 18_000, 5000.0, ALL);
            assert!((100..4000).contains(&quads.len()), "{}", quads.len());
            assert!(quads.iter().flat_map(|q| q.corners).flatten().all(f64::is_finite));
        }
    }

    #[test]
    fn the_woods_are_left_to_the_servers_fog() {
        let mist_only = Shown { smoke: false, roots: false, void: false, ..ALL };
        assert!(quads([-1305.0, 60.0, -686.0], 6000, 0.0, mist_only).is_empty());
        assert!(!quads([-1305.0, 260.0, -686.0], 6000, 0.0, mist_only).is_empty());
    }
}
