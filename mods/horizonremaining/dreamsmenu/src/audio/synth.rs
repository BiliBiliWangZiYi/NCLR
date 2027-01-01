// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Sounds made from numbers: the hum of space, the air rushing past, fur, and being thrown out.
use super::{ears, pcm::Samples};
use crate::mth::Random;
use std::{
    collections::HashMap,
    f64::consts::{PI, TAU},
    sync::Mutex,
};

/// Scales it to `top` at its loudest.
fn even(out: &[f64], top: f64) -> Vec<f32> {
    let peak = out.iter().fold(1.0e-9_f64, |p, v| p.max(v.abs()));
    out.iter().map(|v| (v * top / peak) as f32).collect()
}

pub fn hum() -> Samples {
    const RATE: usize = 11025;
    const FRAMES: usize = RATE * 20;
    const PARTS: [(f64, f64); 6] = [(41.25, 0.55), (55.0, 1.0), (82.5, 0.7), (110.0, 0.5), (165.0, 0.25), (220.0, 0.12)];
    let mut random = Random::new(3351);
    // For each ear and part: how far it goes out of tune, how often and from where, and its wobble.
    let ways: Vec<[f64; 5]> = (0..2 * PARTS.len())
        .map(|_| {
            let depth = 0.6 + random.double() * 1.4;
            let cycles = f64::from(1 + random.int(3));
            let phase = random.double() * PI * 2.0;
            let wobbles = f64::from(1 + random.int(2));
            [depth, cycles, phase, wobbles, random.double() * PI * 2.0]
        })
        .collect();
    let mut out = Vec::with_capacity(FRAMES * 2);
    for i in 0..FRAMES {
        let (t, u) = (i as f64 / RATE as f64, i as f64 / FRAMES as f64);
        for ear in ways.chunks(PARTS.len()) {
            out.push(ear.iter().zip(PARTS).map(|([depth, cycles, phase, wobbles, wobble], (hertz, level))| {
                let detune = depth * (TAU * cycles * u + phase).sin();
                let wobble = 1.0 + 0.35 * (TAU * wobbles * u + wobble).sin();
                level * wobble * (TAU * hertz * t + detune).sin()
            }).sum());
        }
    }
    Samples::new(even(&out, 0.8), 2, RATE as u32)
}

pub fn wind() -> Samples {
    const RATE: usize = 22050;
    const FRAMES: usize = RATE * 6;
    const FADE: usize = RATE / 2;
    let mut random = Random::new(3376);
    let (mut low, mut mid, mut before) = (0.0, 0.0, 0.0);
    let noise: Vec<f64> = (0..FRAMES + FADE)
        .map(|_| {
            let white = random.double() * 2.0 - 1.0;
            low += 0.02 * (white - low);
            mid += 0.25 * (white - mid);
            let air = white - before;
            before = white;
            low * 5.0 + mid * 0.9 + air * 0.12
        })
        .collect();
    let out: Vec<f64> = (0..FRAMES)
        .map(|i| {
            let mut v = noise[i];
            if i < FADE {
                let t = i as f64 / FADE as f64 * PI / 2.0;
                v = v * t.sin() + noise[FRAMES + i] * t.cos();
            }
            let u = i as f64 / FRAMES as f64;
            v * (0.8 + 0.12 * (PI * 4.0 * u).sin() + 0.08 * (PI * 10.0 * u + 1.0).sin())
        })
        .collect();
    Samples::new(even(&out, 0.7), 1, RATE as u32)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Stroke,
    Ruffle,
    Hit,
    Flight,
    Scream,
    Dust,
    Spit,
    Twinkle,
}

impl Kind {
    pub fn variants(self) -> u32 {
        match self {
            Self::Stroke => 4,
            Self::Ruffle => 3,
            Self::Flight => 2,
            _ => 1,
        }
    }
}

/// A sound, made when it is first asked for.
pub fn get(kind: Kind, variant: u32) -> Samples {
    static MADE: Mutex<Option<HashMap<(Kind, u32), Samples>>> = Mutex::new(None);
    let key = (kind, variant % kind.variants());
    let made = |made: Option<&HashMap<_, Samples>>| made.and_then(|m| m.get(&key).cloned());
    if let Some(samples) = made(MADE.lock().unwrap_or_else(|e| e.into_inner()).as_ref()) {
        return samples;
    }
    let samples = match kind {
        Kind::Stroke | Kind::Ruffle => fur(kind == Kind::Stroke, key.1),
        _ => thrown(kind, key.1),
    };
    MADE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(key, samples.clone());
    samples
}

fn fur(stroke: bool, variant: u32) -> Samples {
    const RATE: f64 = 22050.0;
    let v = f64::from(variant);
    let mut random = Random::new(1_910_747 + if stroke { 0 } else { 1009 } + i64::from(variant) * 7919);
    let seconds = if stroke { 0.42 + 0.06 * v } else { 0.36 + 0.05 * v };
    let frames = (RATE * seconds) as usize;
    let low_cut = if stroke { 0.035 + 0.01 * v } else { 0.08 };
    let high_cut = if stroke { 0.16 + 0.02 * v } else { 0.34 };
    let ripples = if stroke { 5.0 + v } else { 15.0 + 2.0 * v };
    let phase = random.double() * PI * 2.0;
    let (mut high, mut low) = (0.0, 0.0);
    let out: Vec<f64> = (0..frames)
        .map(|i| {
            let u = i as f64 / frames as f64;
            let noise = random.double() * 2.0 - 1.0;
            high += (noise - high) * high_cut;
            low += (noise - low) * low_cut;
            let swell = if stroke {
                (PI * u.powf(0.8)).sin().powi(2)
            } else {
                (1.0 - u).powf(1.6) * (u * 40.0).min(1.0)
            };
            (high - low) * swell * (0.7 + 0.3 * (TAU * ripples * i as f64 / RATE + phase).sin())
        })
        .collect();
    Samples::new(even(&out, 0.7), 1, RATE as u32)
}

/// One sound of being thrown out: when it comes, how loud, whether it comes from the planet or
/// the player, how near it is at full strength, and how much echo it has.
#[derive(Clone, Copy, Debug)]
pub struct Cue {
    pub kind: Kind,
    pub variant: u32,
    pub at: f32,
    pub volume: f32,
    planet: bool,
    near: f64,
    echo: f64,
}

const fn cue(kind: Kind, variant: u32, at: f32, volume: f32, planet: bool, near: f64, echo: f64) -> Cue {
    Cue { kind, variant, at, volume, planet, near, echo }
}

const BAN: [Cue; 4] = [
    cue(Kind::Hit, 0, 0.45, 0.26, true, 60.0, 0.15),
    cue(Kind::Flight, 0, 1.0, 0.2, false, 4.0, 0.0),
    cue(Kind::Scream, 0, 4.33, 0.8, false, 2.0, 1.0),
    cue(Kind::Dust, 0, 5.5, 0.3, false, 4.0, 0.3),
];
const KICK: [Cue; 3] = [
    cue(Kind::Spit, 0, 0.25, 0.32, true, 30.0, 0.1),
    cue(Kind::Flight, 1, 1.2, 0.16, false, 12.0, 0.4),
    cue(Kind::Twinkle, 0, 2.98, 0.25, false, 90.0, 0.4),
];

pub fn cues(ban: bool) -> &'static [Cue] {
    if ban { &BAN } else { &KICK }
}

/// Where the player and the planet are as the camera hears them, for each fiftieth of a second.
type Places = [Vec<[f32; 3]>; 2];
static PLACES: Mutex<[Option<Places>; 2]> = Mutex::new([None, None]);

pub fn place(ban: bool, places: Places) {
    PLACES.lock().unwrap_or_else(|e| e.into_inner())[usize::from(ban)] = Some(places);
}

fn thrown(kind: Kind, variant: u32) -> Samples {
    let mono = match kind {
        Kind::Hit => hit(),
        Kind::Flight if variant == 0 => flight(4.5),
        Kind::Flight => whistle(),
        Kind::Spit => spit(),
        Kind::Scream => scream(&voice(), 0.5),
        Kind::Dust => dust(),
        _ => twinkle(),
    };
    let find = |ban: bool| cues(ban).iter().find(|c| (c.kind, c.variant) == (kind, variant)).map(|c| (c, ban));
    let Some((cue, ban)) = find(true).or_else(|| find(false)) else { return Samples::new(Vec::new(), 1, 44100) };
    let places = PLACES.lock().unwrap_or_else(|e| e.into_inner())[usize::from(ban)].clone();
    let path = |t: f64| -> [f64; 3] {
        let Some(table) = places.as_ref().map(|p| &p[usize::from(cue.planet)]).filter(|t| t.len() > 1) else {
            return [0.0, 0.0, cue.near];
        };
        let k = ((t + f64::from(cue.at)) * 50.0).clamp(0.0, table.len() as f64 - 1.001);
        let i = k as usize;
        [0, 1, 2].map(|a| f64::from(table[i][a]) + f64::from(table[i + 1][a] - table[i][a]) * (k - i as f64))
    };
    Samples::new(ears::mix(&mono, path, cue.near, cue.echo, 0.89), 2, 44100)
}

const RATE: f64 = 44100.0;

fn smooth(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn drive(x: f64, amount: f64) -> f64 {
    (x * amount).tanh() / amount.tanh()
}

/// Lets only what is near one pitch through.
struct Band {
    b0: f64,
    a1: f64,
    a2: f64,
    x: [f64; 2],
    y: [f64; 2],
}

impl Band {
    fn new(hertz: f64, q: f64) -> Self {
        let mut band = Self { b0: 0.0, a1: 0.0, a2: 0.0, x: [0.0; 2], y: [0.0; 2] };
        band.tune(hertz, q);
        band
    }
    fn tune(&mut self, hertz: f64, q: f64) {
        let w = TAU * hertz.min(19845.0) / RATE;
        let alpha = w.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        (self.b0, self.a1, self.a2) = (alpha / a0, -2.0 * w.cos() / a0, (1.0 - alpha) / a0);
    }
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b0 * (x - self.x[1]) - self.a1 * self.y[0] - self.a2 * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// The recording the scream is made from, handed in by `super::set_files`.
fn voice() -> Vec<f64> {
    use super::pcm::{Ogg, Pcm};
    let mut out = Vec::new();
    if let Some(mut ogg) = super::file("assets/dreamsmenu/sounds/thrown_scream.ogg").and_then(Ogg::new) {
        let channels = ogg.channels();
        let mut part = vec![0.0; 8192 * channels];
        loop {
            let n = ogg.read(&mut part);
            if n == 0 {
                break;
            }
            out.extend(part[..n * channels].iter().step_by(channels).map(|&v| f64::from(v)));
        }
    }
    if out.is_empty() { vec![0.0; 4410] } else { out }
}

fn scream(voice: &[f64], machine: f64) -> Vec<f64> {
    let n = voice.len().min(61298);
    let (mut out, mut metal) = (vec![0.0; n], vec![0.0; n]);
    let (mut level, mut held) = (0.0_f64, 0.0);
    for i in 0..n {
        let t = i as f64 / RATE;
        let over = machine * (0.35 + 0.65 * smooth(t / 1.17));
        level = voice[i].abs().max(level * 0.9996);
        let x = voice[i] * (0.7 / level.max(0.05)).min(4.0);
        let ring = x * (TAU * (74.0 * t + 45.0 * t * t)).sin();
        let echo = |d: usize| if i >= d { metal[i - d] } else { 0.0 };
        metal[i] = x + 0.5 * echo(207) - 0.35 * echo(366);
        if i % (2 + (6.0 * over) as usize) == 0 {
            held = ((x + ring) * 14.0).round() / 14.0;
        }
        let mut y = drive(x, 1.5) * (1.0 - 0.45 * over) + 0.75 * over * ring + 0.22 * over * metal[i] + 0.4 * over * held;
        let scraps = t - 1.17;
        if scraps > 0.0 {
            let on = (TAU * (38.0 + 90.0 * scraps) * scraps).sin() > 0.0;
            y *= if on { 1.0 } else { 0.15 } * (1.0 - smooth(scraps / 0.22));
        }
        out[i] = y * smooth(t / 0.012);
    }
    out
}

fn hit() -> Vec<f64> {
    let mut random = Random::new(81);
    let (mut low, mut lower, mut phase) = (0.0, 0.0, 0.0);
    (0..97020)
        .map(|i| {
            let t = f64::from(i) / RATE;
            let noise = random.double() * 2.0 - 1.0;
            low += (noise - low) * (0.02 + 0.5 * (-t * 14.0).exp());
            lower += (low - lower) * 0.06;
            phase += (34.0 + 95.0 * (-t * 9.0).exp()) / RATE;
            let boom = (TAU * phase).sin() * (-t * 2.3).exp();
            let crackle = noise * (-t * 42.0).exp();
            let rumble = lower * 5.5 * (-t * 2.0).exp() * (0.75 + 0.25 * (TAU * 11.0 * t).sin());
            drive(1.25 * boom + 0.7 * crackle + 1.3 * low * (-t * 6.0).exp() + rumble, 1.8) * (1.0 - smooth((t - 1.7) / 0.5))
        })
        .collect()
}

fn flight(seconds: f64) -> Vec<f64> {
    let (boost, warp) = (0.85, 1.9);
    let mut random = Random::new(82);
    let (mut air, mut hiss) = (Band::new(500.0, 1.1), Band::new(3400.0, 1.4));
    let (mut p1, mut p2, mut swell) = (0.0, 0.0, 0.0);
    (0..(RATE * seconds) as usize)
        .map(|i| {
            let t = i as f64 / RATE;
            let noise = random.double() * 2.0 - 1.0;
            let mut go = 0.2 + 0.3 * smooth((t - boost + 0.3) / 0.9) + 0.5 * smooth((t - warp + 0.35) / 1.1);
            go += 0.35 * smooth((t - warp - 0.9) / (seconds - warp - 0.9).max(0.5));
            if i % 64 == 0 {
                air.tune(300.0 + 1300.0 * go, 1.1);
                hiss.tune(1800.0 + 3600.0 * go, 1.4);
            }
            swell += (random.double() * 2.0 - 1.0 - swell) * 8.0e-4;
            p1 += (58.0 + 150.0 * go * go) / RATE;
            p2 += (58.9 + 152.4 * go * go) / RATE;
            let engine = (TAU * p1).sin() + 0.6 * (TAU * p2 * 2.0).sin() + 0.35 * (TAU * p1 * 3.0).sin();
            let rush = air.run(noise) * (0.2 + 0.7 * go) * (1.0 + 9.0 * swell) + hiss.run(noise) * 0.4 * go * go;
            drive(rush + engine * 0.42 * go, 1.3)
                * (0.25 + 0.75 * go.min(1.2))
                * (t / 0.08).min(1.0)
                * (1.0 - smooth((t - seconds + 0.12) / 0.12))
        })
        .collect()
}

fn dust() -> Vec<f64> {
    let mut random = Random::new(83);
    let mut sand = Band::new(5200.0, 0.9);
    let mut phase = 0.0;
    let mut out: Vec<f64> = (0..83790)
        .map(|i| {
            let t = f64::from(i) / RATE;
            let noise = random.double() * 2.0 - 1.0;
            phase += (40.0 + 120.0 * (-t * 11.0).exp()) / RATE;
            0.8 * (TAU * phase).sin() * (-t * 4.5).exp() + sand.run(noise) * 0.75 * (-t * 2.2).exp() * (t / 0.02).min(1.0)
        })
        .collect();
    for _ in 0..260 {
        let start = 1.5 * random.double().powf(1.5);
        let hertz = 1900.0 + 5200.0 * random.double();
        let level = 0.11 * (1.0 - start / 1.7) * random.double();
        for (i, v) in out[(start * RATE) as usize..].iter_mut().take(7056).enumerate() {
            let t = i as f64 / RATE;
            *v += (TAU * hertz * t).sin() * (-t * 34.0).exp() * level;
        }
    }
    for (i, v) in out.iter_mut().enumerate() {
        *v *= 1.0 - smooth((i as f64 / RATE - 1.4) / 0.5);
    }
    out
}

fn spit() -> Vec<f64> {
    let mut random = Random::new(85);
    let (mut creak, mut pop, mut wobble) = (0.0, 0.0, 0.0);
    (0..83790)
        .map(|i| {
            let t = f64::from(i) / RATE;
            let s = t - 0.6;
            let noise = random.double() * 2.0 - 1.0;
            if s < 0.0 {
                let u = t / 0.6;
                creak += (85.0 + 190.0 * u * u + 14.0 * (TAU * 11.0 * t).sin()) / RATE;
                let y = drive((TAU * creak).sin() + 0.4 * (TAU * creak * 2.0).sin(), 2.2);
                return y * 0.32 * smooth(t / 0.15) * (1.0 - smooth((s + 0.05) / 0.05));
            }
            pop += (130.0 + 620.0 * (-((s - 0.035) / 0.03_f64).powi(2)).exp() + 90.0 * (-s * 20.0).exp()) / RATE;
            wobble += (118.0 + 46.0 * (TAU * 2.7 * s).cos() * (-s * 2.2).exp()) / RATE;
            let jelly = drive((TAU * wobble).sin() + 0.3 * (TAU * wobble * 3.0).sin(), 1.4);
            let y = (TAU * pop).sin() * (-s * 17.0).exp() * 1.1
                + noise * (-s * 55.0).exp() * 0.5
                + jelly * 0.4 * (-s * 3.6).exp() * smooth(s / 0.03);
            y * (1.0 - smooth((t - 1.6) / 0.3))
        })
        .collect()
}

fn whistle() -> Vec<f64> {
    let mut phase = 0.0;
    (0..72765)
        .map(|i| {
            let t = f64::from(i) / RATE;
            let u = t / 1.65;
            let tremble = (TAU * 4.3 * t).sin();
            phase += (1650.0 - 1050.0 * smooth(u) + 45.0 * tremble) / RATE;
            let y = (TAU * phase).sin() + 0.12 * (TAU * phase * 2.0).sin();
            y * smooth(t / 0.06) * (1.0 - u).powf(1.6) * (0.8 + 0.2 * tremble)
        })
        .collect()
}

fn twinkle() -> Vec<f64> {
    let mut out = vec![0.0; 48510];
    for [hertz, from, level] in [[2093.0, 0.0, 1.0], [3136.0, 0.05, 0.8], [4186.0, 0.1, 0.6], [6272.0, 0.1, 0.25]] {
        for (i, v) in out.iter_mut().enumerate().skip((from * RATE) as usize) {
            let t = i as f64 / RATE - from;
            *v += (TAU * hertz * t).sin() * (-t * 6.5).exp() * (t / 0.002).min(1.0) * level;
        }
    }
    for (i, v) in out.iter_mut().enumerate() {
        *v *= 1.0 - smooth((i as f64 / RATE - 0.85) / 0.25);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_heard() {
        assert!(hum().samples.iter().any(|v| *v > 0.7) && wind().samples.iter().any(|v| v.abs() > 0.69));
        for kind in [Kind::Stroke, Kind::Ruffle, Kind::Hit, Kind::Flight, Kind::Dust, Kind::Spit, Kind::Twinkle] {
            let made = get(kind, 0);
            assert!(made.samples.iter().all(|v| v.is_finite()) && made.samples.iter().any(|v| v.abs() > 0.6), "{kind:?}");
        }
    }
}
