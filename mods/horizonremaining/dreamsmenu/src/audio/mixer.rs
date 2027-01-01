// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Mixes the music, the hum, the wind and the made sounds, on a thread of its own.
use super::{
    pcm::{Loop, Looped, Pcm, Samples},
    synth::{self, Kind},
    tracks::{self, Track},
};
use mod_api::{AudioStreamRef, AudioStreamState};
use std::{
    f64::consts::{FRAC_PI_2, TAU},
    sync::{Mutex, atomic::{AtomicBool, Ordering}},
    time::Duration,
};

pub const RATE: u32 = 44100;
/// How much is mixed at a time: a fiftieth of a second.
const BLOCK: usize = 882;
/// Seconds one track goes over into the next.
const FADE: f64 = 3.0;
const PREVIEW: f64 = 10.0;

/// What should be heard.
#[derive(Clone, Debug, PartialEq)]
pub enum Mode {
    /// Nothing, after so many seconds.
    Off(f32),
    /// A scene's music, from so far away: 0 in it and 1 out in space.
    Scene { scene: &'static str, away: f32 },
    Space,
}

#[derive(Clone, Debug)]
pub struct Wanted {
    pub mode: Mode,
    /// The track picked for the scene.
    pub pinned: Option<String>,
    pub volume: f32,
    pub ambience: bool,
}

/// A made sound to play: its loudness for each ear and its pitch.
pub struct Effect {
    pub kind: Kind,
    pub variant: u32,
    pub ears: [f32; 2],
    pub pitch: f32,
}

pub struct Shared {
    /// The music's way out and the effects'.
    pub out: Option<[AudioStreamRef; 2]>,
    pub wanted: Wanted,
    pub effects: Vec<Effect>,
    pub effects_on: bool,
    /// The effects should end now.
    pub hush: bool,
    /// A track to try, or none to stop one, until the mixer takes it.
    ask: Option<Option<String>>,
    pub trying: Option<String>,
    pub bad: Vec<String>,
    /// Music was heard.
    pub played: bool,
}

pub static SHARED: Mutex<Shared> = Mutex::new(Shared {
    out: None,
    wanted: Wanted { mode: Mode::Off(1.5), pinned: None, volume: 0.0, ambience: false },
    effects: Vec::new(),
    effects_on: false,
    hush: false,
    ask: None,
    trying: None,
    bad: Vec::new(),
    played: false,
});

pub fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn available() -> bool {
    shared().out.as_ref().is_some_and(|out| out[0].state() != AudioStreamState::Stopped)
}

/// Plays some of a track, or ends that.
pub fn preview(track: Option<String>) {
    let mut shared = shared();
    shared.trying = track.clone();
    shared.ask = Some(track);
}

/// Starts the thread, once.
pub fn start() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if !STARTED.swap(true, Ordering::Relaxed) {
        let started = std::thread::Builder::new().name("dreamsmenu audio".to_owned()).spawn(run);
        if let Err(e) = started {
            eprintln!("dreamsmenu: no music: {e}");
        }
    }
}

fn run() {
    let mut mixer = Mixer::default();
    loop {
        let out = shared().out.clone().filter(|out| out[0].state() != AudioStreamState::Stopped);
        let Some(out) = out else {
            mixer.voices.clear();
            std::thread::sleep(Duration::from_millis(150));
            continue;
        };
        if out[0].buffered_ms() > 100 {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        let [music, effects] = mixer.step();
        if mixer.voices.is_empty() && mixer.quiet > 1.0 {
            std::thread::sleep(Duration::from_millis(40));
            continue;
        }
        out[0].push(&music);
        out[1].push(&effects);
    }
}

/// A loudness on its way to another.
struct Ramp {
    from: f64,
    to: f64,
    start: f64,
    seconds: f64,
}

impl Ramp {
    fn new(value: f64) -> Self {
        Self { from: value, to: value, start: 0.0, seconds: 0.0 }
    }
    fn go(&mut self, to: f64, seconds: f64, now: f64) {
        *self = Self { from: self.at(now), to, start: now, seconds };
    }
    fn at(&self, now: f64) -> f64 {
        let t = if self.seconds <= 0.0 { 1.0 } else { ((now - self.start) / self.seconds).clamp(0.0, 1.0) };
        if t >= 1.0 {
            self.to
        } else if self.to >= self.from {
            self.from + (self.to - self.from) * (t * FRAC_PI_2).sin()
        } else {
            self.to + (self.from - self.to) * (t * FRAC_PI_2).cos()
        }
    }
    fn done(&self, now: f64) -> bool {
        now - self.start >= self.seconds
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Music,
    Hum,
    Preview,
    Effect,
    Wind,
}

struct Voice {
    part: Part,
    track: Option<Track>,
    source: Box<dyn Pcm>,
    ramp: Ramp,
    leaving: bool,
    level: [f32; 2],
    pitch: f32,
    /// Samples read and not all played, two for each moment, and the place between them.
    ready: Vec<[f32; 2]>,
    at: f64,
    ended: bool,
    played: u64,
    gain: Option<f32>,
    shelf: [[f32; 4]; 2],
}

impl Voice {
    fn new(part: Part, track: Option<Track>, source: Box<dyn Pcm>, fade: f64, now: f64) -> Self {
        let mut ramp = Ramp::new(0.0);
        ramp.go(1.0, fade, now);
        Self {
            part,
            track,
            source,
            ramp,
            leaving: false,
            level: [1.0; 2],
            pitch: 1.0,
            // The curve through the samples begins one before the first.
            ready: vec![[0.0; 2]],
            at: 1.0,
            ended: false,
            played: 0,
            gain: None,
            shelf: [[0.0; 4]; 2],
        }
    }
    fn leave(&mut self, seconds: f64, now: f64) {
        self.leaving = true;
        self.ramp.go(0.0, seconds, now);
    }
    fn seconds(&self) -> f64 {
        self.played as f64 / f64::from(self.source.rate())
    }
    fn fill(&mut self, need: usize) {
        while self.ready.len() < need && !self.ended {
            let channels = self.source.channels();
            let mut part = [0.0; 4096];
            let n = self.source.read(&mut part);
            self.ended = n == 0;
            self.ready.extend(part[..n * channels].chunks(channels).map(|m| [m[0], m[channels - 1]]));
        }
    }
    /// Adds the next block to `out`; false when it has ended. `bright` is how much of the high tones stays.
    fn mix(&mut self, gain: f32, bright: f32, out: &mut [[f32; 2]; BLOCK]) -> bool {
        let step = f64::from(self.source.rate()) / f64::from(RATE) * f64::from(self.pitch.clamp(0.5, 2.0));
        self.fill((self.at + step * BLOCK as f64) as usize + 3);
        let from = self.gain.replace(gain).unwrap_or(gain);
        let shelf = (bright < 0.999).then(|| high_shelf(bright.max(0.001)));
        for (i, out) in out.iter_mut().enumerate() {
            let k = self.at as usize;
            if k >= self.ready.len() {
                return false;
            }
            let t = (self.at - k as f64) as f32;
            let sample = |i: usize| self.ready.get(i).copied().unwrap_or_default();
            let [a, b, c, d] = [sample(k.saturating_sub(1)), sample(k), sample(k + 1), sample(k + 2)];
            let gain = from + (gain - from) * i as f32 / BLOCK as f32;
            for ear in 0..2 {
                let mut v = curve([a[ear], b[ear], c[ear], d[ear]], t);
                if let Some(shelf) = &shelf {
                    v = run_filter(shelf, &mut self.shelf[ear], v);
                }
                out[ear] += v * gain * self.level[ear];
            }
            self.at += step;
        }
        let gone = (self.at as usize).saturating_sub(1).min(self.ready.len());
        self.ready.drain(..gone);
        self.at -= gone as f64;
        self.played += gone as u64;
        true
    }
}

/// A smooth curve through four samples, `t` of the way from the second to the third.
fn curve([a, b, c, d]: [f32; 4], t: f32) -> f32 {
    if t == 0.0 {
        return b;
    }
    b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
}

/// A filter that leaves `gain` of what is above 5000 Hz.
fn high_shelf(gain: f32) -> [f32; 5] {
    let w = TAU as f32 * 5000.0 / RATE as f32;
    let (sin, cos) = w.sin_cos();
    let a = gain.sqrt();
    let alpha = sin / 2.0 * std::f32::consts::SQRT_2;
    let root = 2.0 * a.sqrt() * alpha;
    let b0 = a * (a + 1.0 + (a - 1.0) * cos + root);
    let b1 = -2.0 * a * (a - 1.0 + (a + 1.0) * cos);
    let b2 = a * (a + 1.0 + (a - 1.0) * cos - root);
    let a0 = a + 1.0 - (a - 1.0) * cos + root;
    let a1 = 2.0 * (a - 1.0 - (a + 1.0) * cos);
    let a2 = a + 1.0 - (a - 1.0) * cos - root;
    [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0]
}

fn run_filter([b0, b1, b2, a1, a2]: &[f32; 5], old: &mut [f32; 4], x: f32) -> f32 {
    let y = b0 * x + b1 * old[0] + b2 * old[1] - a1 * old[2] - a2 * old[3];
    *old = [x, old[0], y, old[2]];
    y
}

/// The way down into space, from how far it is, `away`, and how fast that grows, `rate`.
mod fall {
    pub fn loud(away: f32) -> f32 {
        let k = 1.0 - away.clamp(0.0, 1.0);
        k * k.sqrt()
    }
    pub fn bright(away: f32) -> f32 {
        let k = 1.0 - away.clamp(0.0, 1.0);
        (k * k).max(0.02)
    }
    pub fn pitch(rate: f32) -> f32 {
        (1.0 / (1.0 + 0.14 * rate)).clamp(0.85, 1.15)
    }
    pub fn speed(rate: f32) -> f32 {
        (rate.abs() / 0.5).min(1.0)
    }
    pub fn wind(rate: f32) -> f32 {
        let s = speed(rate);
        if s < 0.03 {
            return 0.0;
        }
        s.powf(1.3) * if rate < 0.0 { 0.7 } else { 1.0 }
    }
    pub fn wind_pitch(rate: f32) -> f32 {
        let s = speed(rate);
        if rate < 0.0 { 0.55 + 0.45 * s } else { 0.65 + 0.95 * s }
    }
    pub fn wind_bright(rate: f32) -> f32 {
        let s = speed(rate);
        0.1 + 0.9 * s * s
    }
    pub fn echo(away: f32) -> f32 {
        let t = away.clamp(0.0, 1.0);
        0.6 * t * (2.0 - t)
    }
}

/// `now` a little nearer to `goal`, most of the way there after `slow` seconds.
fn follow(now: f32, goal: f32, dt: f32, slow: f32) -> f32 {
    let next = now + (goal - now) * (1.0 - (-dt / slow).exp());
    if (goal - next).abs() < 0.001 { goal } else { next }
}

/// The echo of the empty space round the music as it goes away.
struct Echo {
    lines: [Vec<f32>; 8],
    dull: [f32; 8],
    keep: [f32; 8],
    at: usize,
    level: f32,
}

impl Default for Echo {
    fn default() -> Self {
        let lengths = [1433_usize, 1801, 2137, 2473, 2861, 3253, 3671, 4129];
        // 4.5 seconds until it is gone.
        let keep = lengths.map(|n| 10.0_f32.powf(-3.0 * n as f32 / RATE as f32 / 4.5));
        Self { lines: lengths.map(|n| vec![0.0; n]), dull: [0.0; 8], keep, at: 0, level: 0.0 }
    }
}

impl Echo {
    fn run(&mut self, input: &[f32; BLOCK], level: f32, out: &mut [[f32; 2]; BLOCK]) {
        let from = std::mem::replace(&mut self.level, level);
        if from == 0.0 && level == 0.0 {
            return;
        }
        for (i, (input, out)) in input.iter().zip(out).enumerate() {
            let mut x = [0.0; 8];
            for k in 0..8 {
                let line = &self.lines[k];
                self.dull[k] += (line[self.at % line.len()] - self.dull[k]) * 0.4;
                x[k] = self.dull[k] * self.keep[k];
            }
            let sum: f32 = x.iter().sum();
            for k in 0..8 {
                let line = &mut self.lines[k];
                let n = line.len();
                line[self.at % n] = x[k] - sum * 0.25 + input * 0.35;
            }
            self.at += 1;
            // The standard reverb's 0.6 with its late part's 1.26.
            let level = (from + (level - from) * i as f32 / BLOCK as f32) * 0.75;
            out[0] += level * (x[0] - x[2] + x[4] - x[6]);
            out[1] += level * (x[1] - x[3] + x[5] - x[7]);
        }
    }
}

/// What the music should be now.
enum Plan {
    /// One track over and over.
    One(Track),
    /// These after each other, in any order.
    Many(Vec<Track>),
}

struct Mixer {
    now: f64,
    voices: Vec<Voice>,
    /// What plays now, or an empty name.
    key: String,
    /// Tracks still to come in this round, and the last one.
    round: Vec<String>,
    last: String,
    random: crate::mth::Random,
    retry: f64,
    away: f32,
    rate: f32,
    duck: Ramp,
    ducked: bool,
    preview_ends: f64,
    echo: Echo,
    /// Seconds without a voice.
    quiet: f64,
    hum: Option<Samples>,
    wind: Option<Samples>,
}

impl Default for Mixer {
    fn default() -> Self {
        Self {
            now: 0.0,
            voices: Vec::new(),
            key: String::new(),
            round: Vec::new(),
            last: String::new(),
            random: super::seeded(),
            retry: 0.0,
            away: 0.0,
            rate: 0.0,
            duck: Ramp::new(1.0),
            ducked: false,
            preview_ends: 0.0,
            echo: Echo::default(),
            quiet: 0.0,
            hum: None,
            wind: None,
        }
    }
}

type Pushed = Vec<i16>;

impl Mixer {
    fn current(&mut self, part: Part) -> Option<&mut Voice> {
        self.voices.iter_mut().find(|v| v.part == part && !v.leaving)
    }

    fn end(&mut self, part: Part, seconds: f64) {
        let now = self.now;
        // Nobody hears music that far away go.
        let seconds = if part == Part::Music && self.away >= 0.97 { 0.05 } else { seconds };
        if let Some(voice) = self.current(part) {
            voice.leave(seconds, now);
        }
    }

    fn plan(wanted: &Wanted, bad: &[String]) -> Option<(String, Plan)> {
        let Mode::Scene { scene, .. } = &wanted.mode else { return None };
        let pinned = wanted.pinned.as_deref().filter(|id| !bad.iter().any(|b| b == id)).and_then(tracks::by_id);
        let mut pool = if pinned.is_some() { Vec::new() } else { tracks::for_scene(scene, bad) };
        let one = pinned.or_else(|| if pool.len() == 1 { pool.pop() } else { None });
        if let Some(track) = one {
            return Some((format!("loop:{}", track.id), Plan::One(track)));
        }
        if pool.is_empty() {
            return None;
        }
        let ids: Vec<_> = pool.iter().map(|t| t.id.as_str()).collect();
        Some((format!("list:{scene}:{}", ids.join(",")), Plan::Many(pool)))
    }

    /// The next one of a round of all tracks, never the same twice in a row.
    fn next(&mut self, pool: &[Track]) -> Option<Track> {
        self.round.retain(|id| pool.iter().any(|t| t.id == *id));
        if self.round.is_empty() {
            self.round = pool.iter().map(|t| t.id.clone()).collect();
            for i in (1..self.round.len()).rev() {
                let j = self.random.int(i as i32 + 1) as usize;
                self.round.swap(i, j);
            }
            // The last of the list comes first.
            let n = self.round.len();
            if n > 1 && self.round[n - 1] == self.last {
                let j = self.random.int(n as i32 - 1) as usize;
                self.round.swap(n - 1, j);
            }
        }
        self.last = self.round.pop()?;
        pool.iter().find(|t| t.id == self.last).cloned()
    }

    fn start_music(&mut self, plan: &Plan, fade: f64) {
        let (track, looped) = match plan {
            Plan::One(track) => (Some(track.clone()), true),
            Plan::Many(pool) => (self.next(pool), false),
        };
        let Some(track) = track else { return };
        match track.open(looped, FADE) {
            Some(source) => {
                self.voices.push(Voice::new(Part::Music, Some(track), source, fade, self.now));
                shared().played = true;
            }
            None => {
                eprintln!("dreamsmenu: the track {} can't be played", track.id);
                shared().bad.push(track.id);
                self.retry = self.now + 1.0;
            }
        }
    }

    /// Mixes one block: the music's and the effects'.
    fn step(&mut self) -> [Pushed; 2] {
        let dt = BLOCK as f32 / RATE as f32;
        self.now += f64::from(dt);
        let (wanted, bad, effects, effects_on, hush, ask) = {
            let mut s = shared();
            let effects = std::mem::take(&mut s.effects);
            let hush = std::mem::take(&mut s.hush);
            (s.wanted.clone(), s.bad.clone(), effects, s.effects_on, hush, s.ask.take())
        };
        self.try_out(ask);
        let was = self.away;
        let goal = match wanted.mode {
            Mode::Off(_) => 0.0,
            Mode::Scene { away, .. } => away,
            Mode::Space => 1.0,
        };
        self.away = follow(self.away, goal, dt, 0.12);
        self.rate = follow(self.rate, (self.away - was) / dt, dt, 0.2);
        let off = match wanted.mode {
            Mode::Off(seconds) => Some(f64::from(seconds)),
            _ => None,
        };
        let rate = if off.is_some() { 0.0 } else { self.rate };
        self.effects(effects, effects_on, hush);
        self.music(&wanted, &bad, off.unwrap_or(FADE));
        self.space(&wanted, off, rate);

        let trying = self.current(Part::Preview).is_some();
        if trying != self.ducked {
            self.ducked = trying;
            let (to, seconds) = if trying { (0.0, 0.8) } else { (1.0, 1.8) };
            self.duck.go(to, seconds, self.now);
        }
        let mut out = [[[0.0; 2]; BLOCK]; 2];
        let mut dry = [[0.0; 2]; BLOCK];
        let (now, away, duck) = (self.now, self.away, self.duck.at(self.now) as f32);
        self.voices.retain_mut(|v| {
            let own = v.track.as_ref().map_or(1.0, |t| t.gain);
            let ramp = v.ramp.at(now) as f32;
            let (gain, bright) = match v.part {
                Part::Music => (ramp * duck * own * wanted.volume * fall::loud(away), fall::bright(away)),
                Part::Wind => (ramp * fall::wind(rate) * 0.2 * wanted.volume, fall::wind_bright(rate)),
                Part::Effect => (ramp, 1.0),
                Part::Hum => (ramp * 0.031_622_78 * wanted.volume, 1.0),
                Part::Preview => (ramp * own * wanted.volume, 1.0),
            };
            match v.part {
                Part::Music => v.pitch = fall::pitch(rate),
                Part::Wind => v.pitch = fall::wind_pitch(rate),
                _ => {}
            }
            let to = match v.part {
                Part::Music => &mut dry,
                Part::Effect => &mut out[1],
                _ => &mut out[0],
            };
            v.mix(gain.clamp(0.0, 1.0), bright, to) && !(v.leaving && v.ramp.done(now))
        });
        let level = if off.is_none() && self.voices.iter().any(|v| v.part == Part::Music) { fall::echo(away) } else { 0.0 };
        self.echo.run(&dry.map(|[l, r]| (l + r) / 2.0), level, &mut out[0]);
        for (out, dry) in out[0].iter_mut().zip(dry) {
            *out = [out[0] + dry[0], out[1] + dry[1]];
        }
        if self.current(Part::Preview).is_none() {
            let mut shared = shared();
            if shared.ask.is_none() {
                shared.trying = None;
            }
        }
        self.quiet = if self.voices.is_empty() { self.quiet + f64::from(dt) } else { 0.0 };
        out.map(|out| out.iter().flatten().map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16).collect())
    }

    /// Starts or ends trying a track.
    fn try_out(&mut self, ask: Option<Option<String>>) {
        if let Some(id) = ask {
            self.end(Part::Preview, 0.4);
            if let Some(track) = id.and_then(|id| tracks::by_id(&id)) {
                match track.open(false, 0.0) {
                    Some(source) => {
                        self.voices.push(Voice::new(Part::Preview, Some(track), source, 0.5, self.now));
                        self.preview_ends = self.now + PREVIEW;
                    }
                    None => shared().bad.push(track.id),
                }
            }
        }
        if self.now >= self.preview_ends - 1.0 {
            self.end(Part::Preview, 1.0);
        }
    }

    fn music(&mut self, wanted: &Wanted, bad: &[String], fade: f64) {
        let (key, plan) = Self::plan(wanted, bad).map_or((String::new(), None), |(key, plan)| (key, Some(plan)));
        if key != self.key {
            self.end(Part::Music, fade);
            self.key = key;
            self.retry = 0.0;
        }
        let Some(plan) = plan.filter(|_| self.now >= self.retry) else { return };
        let Some(playing) = self.current(Part::Music) else {
            return self.start_music(&plan, FADE);
        };
        let length = playing.source.length().map(|n| n as f64 / f64::from(playing.source.rate()));
        if let Some(length) = length {
            let over = FADE.min(length / 3.0);
            if playing.seconds() >= length - over {
                self.end(Part::Music, over);
                self.start_music(&plan, over);
            }
        }
    }

    /// The hum out there and the air on the way.
    fn space(&mut self, wanted: &Wanted, off: Option<f64>, rate: f32) {
        let far = match wanted.mode {
            Mode::Space => true,
            Mode::Scene { away, .. } => away > 0.5,
            Mode::Off(_) => false,
        };
        let humming = self.current(Part::Hum).is_some();
        if wanted.ambience && far && !humming {
            let samples = self.hum.get_or_insert_with(synth::hum).clone();
            let end = samples.length().unwrap_or(0);
            let source = Looped::new(samples, Loop::Hard { end });
            self.voices.push(Voice::new(Part::Hum, None, Box::new(source), 3.0, self.now));
        } else if humming && !(wanted.ambience && far) {
            self.end(Part::Hum, off.unwrap_or(FADE));
        }
        let blowing = self.current(Part::Wind).is_some();
        let fast = wanted.ambience && off.is_none() && fall::speed(rate) >= if blowing { 0.03 } else { 0.08 };
        if fast && !blowing {
            let samples = self.wind.get_or_insert_with(synth::wind).clone();
            let end = samples.length().unwrap_or(0);
            let source = Looped::new(samples, Loop::Hard { end });
            self.voices.push(Voice::new(Part::Wind, None, Box::new(source), 0.4, self.now));
        } else if blowing && !fast {
            self.end(Part::Wind, 0.6);
        }
    }

    fn effects(&mut self, new: Vec<Effect>, on: bool, hush: bool) {
        let now = self.now;
        if hush || !on {
            let seconds = if on { 0.25 } else { 0.05 };
            for v in self.voices.iter_mut().filter(|v| v.part == Part::Effect && !v.leaving) {
                v.leave(seconds, now);
            }
        }
        if !on || hush {
            return;
        }
        for e in new {
            if self.voices.iter().filter(|v| v.part == Part::Effect).count() >= 6 {
                break;
            }
            let mut voice = Voice::new(Part::Effect, None, Box::new(synth::get(e.kind, e.variant)), 0.01, now);
            (voice.level, voice.pitch) = (e.ears, e.pitch);
            self.voices.push(voice);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_plays_through_and_ends() {
        let tone: Vec<f32> = (0..2000).map(|i| (i as f32 * 0.05).sin()).collect();
        let mut voice = Voice::new(Part::Effect, None, Box::new(Samples::new(tone.clone(), 1, RATE)), 0.0, 0.0);
        let mut heard = Vec::new();
        loop {
            let mut out = [[0.0; 2]; BLOCK];
            let more = voice.mix(1.0, 1.0, &mut out);
            heard.extend(out.map(|o| o[0]));
            if !more {
                break;
            }
        }
        assert_eq!(heard[..1999], tone[..1999]);
        assert!(heard.len() < 4000);
    }

    #[test]
    fn far_music_is_dull() {
        let shelf = high_shelf(0.02);
        let loud = |step: f32| {
            let mut old = [0.0; 4];
            (0..4000).map(|i| run_filter(&shelf, &mut old, (i as f32 * step).sin())).skip(1000).fold(0.0_f32, |l, v| l.max(v.abs()))
        };
        assert!(loud(0.02) > 0.95 && loud(2.5) < 0.05, "{} {}", loud(0.02), loud(2.5));
    }
}
