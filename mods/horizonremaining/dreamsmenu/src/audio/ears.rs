// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Puts a sound where something is round the listener's head, for headphones, with echoes.
use crate::mth::Random;
use std::f64::consts::TAU;

const RATE: f64 = 44100.0;
/// Later copies: after how long, how loud, and how far round they are turned.
const REPEATS: [[f64; 3]; 8] = [
    [0.27, 0.6, 28.0],
    [0.55, 0.52, -46.0],
    [0.88, 0.45, 66.0],
    [1.27, 0.38, -82.0],
    [1.72, 0.31, 98.0],
    [2.24, 0.25, -112.0],
    [2.83, 0.19, 128.0],
    [3.5, 0.14, -145.0],
];

/// Both ears' samples; `path` gives where the sound is, to the right, up and behind.
pub fn mix(mono: &[f64], path: impl Fn(f64) -> [f64; 3], near: f64, echo: f64, peak: f64) -> Vec<f32> {
    let n = mono.len() + if echo > 0.0 { 220_500 } else { 2205 };
    let mut ears = [vec![0.0; n], vec![0.0; n]];
    place(mono, &path, [0.0, near, 0.0, 1.0, 0.0], &mut ears);
    if echo > 0.0 {
        let mut dull = mono.to_vec();
        for [late, level, turn] in REPEATS {
            let k = 1.0 - (-TAU * (4200.0 - 700.0 * late) / RATE).exp();
            let mut y = 0.0;
            for v in &mut dull {
                y += (*v - y) * k;
                *v = y;
            }
            place(&dull, &path, [late, near, turn, level * echo, 0.35 + 0.16 * late], &mut ears);
        }
        tail(mono, 0.4 * echo, &mut ears);
        let fade = 52_920;
        for ear in &mut ears {
            for (i, v) in ear.iter_mut().rev().take(fade).enumerate() {
                let k = i as f64 / fade as f64;
                *v *= k * k;
            }
        }
    }
    let top = ears.iter().flatten().fold(1.0e-9_f64, |t, v| t.max(v.abs()));
    (0..n).flat_map(|i| [ears[0][i], ears[1][i]]).map(|v| (v * peak / top) as f32).collect()
}

/// What changes every 64 samples: how much later and brighter each ear hears it, how loud it is
/// and how much of it is behind.
#[derive(Clone, Copy)]
struct Ears {
    wait: [f64; 2],
    open: [f64; 2],
    gain: f64,
    behind: f64,
}

fn place(mono: &[f64], path: &impl Fn(f64) -> [f64; 3], [late, near, turn, level, veil]: [f64; 5], ears: &mut [Vec<f64>; 2]) {
    let shadow = 1.0 - (-8.0_f64 / 45.0).exp();
    let back_cut = 1.0 - (-TAU * 3800.0 / RATE).exp();
    let (sin, cos) = turn.to_radians().sin_cos();
    let length = |p: [f64; 3]| p.iter().map(|v| v * v).sum::<f64>().sqrt().max(0.05);
    let heard = |t: f64| {
        let then = length(path(t));
        let p = path(t + late);
        let (x, z) = (p[0] * cos + p[2] * sin, p[2] * cos - p[0] * sin);
        let d = length([x, p[1], z]);
        let side = x / d.max(0.6);
        let lateral = side.clamp(-1.0, 1.0).asin();
        let far = near / near.max(then);
        Ears {
            wait: [-1.0, 1.0].map(|s| {
                let toward = s * lateral;
                (4.0e-4 - 0.0875 / 343.0 * (toward + toward.sin()) * 0.5) * RATE
            }),
            open: [-1.0, 1.0].map(|s| {
                let angle = (s * side).clamp(-1.0, 1.0).acos().to_degrees();
                1.05 + 0.95 * ((angle / 150.0).min(1.2) * std::f64::consts::PI).cos()
            }),
            gain: level * far.powf(0.8),
            behind: (veil + 0.5 * (-z / d).max(0.0) + 0.4 * (1.0 - far.powf(0.3))).min(0.9),
        }
    };
    let sample = |i: i64| usize::try_from(i).ok().and_then(|i| mono.get(i)).copied().unwrap_or(0.0);
    let start = (late * RATE) as usize;
    let (mut from, mut to) = (heard(0.0), heard(0.0));
    let (mut low, mut back) = ([0.0; 2], [0.0; 2]);
    for i in 0..mono.len() + 40 {
        if i % 64 == 0 && i > 0 {
            (from, to) = (to, heard(i as f64 / RATE));
        }
        let u = (i % 64) as f64 / 64.0;
        let between = |a: f64, b: f64| a + (b - a) * u;
        for ear in 0..2 {
            let at = i as f64 - between(from.wait[ear], to.wait[ear]);
            let j = at.floor();
            let f = at - j;
            let x = sample(j as i64) * (1.0 - f) + sample(j as i64 + 1) * f;
            low[ear] += (x - low[ear]) * shadow;
            let shaded = low[ear] + between(from.open[ear], to.open[ear]) * (x - low[ear]);
            back[ear] += (shaded - back[ear]) * back_cut;
            if let Some(out) = ears[ear].get_mut(start + i) {
                *out += between(from.gain, to.gain) * (shaded + (back[ear] - shaded) * between(from.behind, to.behind));
            }
        }
    }
}

/// The long echo of a wide space.
fn tail(mono: &[f64], level: f64, ears: &mut [Vec<f64>; 2]) {
    const LENGTHS: [usize; 8] = [1933, 2309, 2741, 3187, 3571, 4021, 4513, 5087];
    let mut loops = LENGTHS.map(|n| vec![0.0; n]);
    let keep = LENGTHS.map(|n| 10.0_f64.powf(-3.0 * n as f64 / RATE / 4.6));
    let mut dull = [0.0; 8];
    let wait = 3087;
    let damp = 1.0 - (-TAU * 3400.0 / RATE).exp();
    let rumble = 1.0 - (-TAU * 180.0 / RATE).exp();
    let turn = Random::new(91).double();
    let mut thin = 0.0;
    for i in 0..ears[0].len() - wait {
        let mut sound = mono.get(i).copied().unwrap_or(0.0);
        thin += (sound - thin) * rumble;
        sound -= thin;
        let mut x = [0.0; 8];
        for k in 0..8 {
            dull[k] += (loops[k][i % LENGTHS[k]] - dull[k]) * damp;
            x[k] = dull[k] * keep[k];
        }
        let sum: f64 = x.iter().sum();
        for k in 0..8 {
            loops[k][i % LENGTHS[k]] = x[k] - sum * 0.25 + sound * 0.35;
        }
        let t = i as f64 / RATE;
        let apart = (t / 3.0).min(1.0) * 0.3 * (TAU * (0.31 * t + turn)).sin();
        ears[0][i + wait] += level * (x[0] - x[2] + x[4] - x[6]) * (1.0 + apart);
        ears[1][i + wait] += level * (x[1] - x[3] + x[5] - x[7]) * (1.0 - apart);
    }
}
