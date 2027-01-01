// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The scene's own sounds: its fires and winds, and what happens to the animals and snowballs.
use super::{mixer::{self, Effect}, synth::{self, Kind}};
use crate::{config, mth::Random};
use mod_api::{ClientHost, SoundPlay, SoundRef, SoundSource};
use std::{collections::HashMap, sync::Mutex, time::Instant};

/// What makes a sound by itself, and where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Maker {
    Campfire,
    Furnace,
    Candle,
}

/// The camera's place and which way it looks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Listener {
    pub at: [f32; 3],
    /// In degrees.
    pub yaw: f32,
}

#[derive(Default)]
struct State {
    makers: Vec<(Maker, [f32; 3])>,
    listener: Option<Listener>,
    /// For which scene the times are, and when each maker is next heard.
    scene: String,
    due: Vec<(Source, [f64; 2], f64)>,
    asked: Vec<Ask>,
    /// When each kind of sound last came, and all of the last second.
    last: HashMap<&'static str, f64>,
    recent: Vec<f64>,
    playing: Vec<(SoundRef, f64)>,
}

#[derive(Clone, Copy, Debug)]
enum Source {
    Maker(usize),
    Wind,
}

struct Ask {
    name: &'static str,
    /// A game's sound, or a made one.
    sound: Result<String, Kind>,
    volume: f32,
    pitch: f32,
    at: [f32; 3],
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static RANDOM: Mutex<Option<Random>> = Mutex::new(None);

fn state<T>(with: impl FnOnce(&mut State) -> T) -> T {
    with(STATE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

fn between(low: f32, high: f32) -> f32 {
    let mut random = RANDOM.lock().unwrap_or_else(|e| e.into_inner());
    low + random.get_or_insert_with(super::seeded).float() * (high - low)
}

fn seconds() -> f64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// Tells what in the scene makes sounds.
pub fn set_makers(makers: Vec<(Maker, [f32; 3])>) {
    state(|s| {
        s.makers = makers;
        s.scene.clear();
    });
}

pub fn set_listener(listener: Option<Listener>) {
    state(|s| s.listener = listener);
}

fn ask(name: &'static str, sound: Result<String, Kind>, volume: f32, pitch: f32, at: [f32; 3]) {
    state(|s| s.asked.push(Ask { name, sound, volume, pitch, at }));
}

/// Something that happens in the scene; `animal` is `wolf`, `fox` or nothing.
pub fn play(name: &'static str, animal: &str, at: [f32; 3]) {
    let fox = animal == "fox";
    let game = |sound: &str| Ok(format!("minecraft:{sound}"));
    let (sound, volume, [low, high]) = match name {
        "snowball.throw" => (game("entity.snowball.throw"), 0.45, [0.95, 1.3]),
        "snowball.hit" => (game("block.snow.hit"), 0.55, [0.9, 1.2]),
        "snowball.shatter" => (game("block.snow.break"), 0.5, [1.15, 1.55]),
        "pet" if fox => (Err(Kind::Stroke), 0.5, [1.05, 1.25]),
        "pet" => (Err(Kind::Stroke), 0.55, [0.85, 1.0]),
        "animal.shake" if animal == "wolf" => (game("entity.wolf.shake"), 0.4, [0.95, 1.12]),
        "animal.shake" => (Err(Kind::Ruffle), 0.6, [1.1, 1.3]),
        "animal.yelp" if fox => (game("entity.fox.ambient"), 0.3, [1.25, 1.45]),
        "animal.yelp" => (game("entity.wolf.whine"), 0.3, [1.2, 1.4]),
        "animal.happy" if fox => (game("entity.fox.sniff"), 0.3, [1.0, 1.25]),
        "animal.happy" => (game("entity.wolf.pant"), 0.3, [1.0, 1.2]),
        _ => return,
    };
    ask(name, sound, volume, between(low, high), at);
}

/// A block breaks: `sounds` is the name of its sounds, such as `wood`.
pub fn block_break(sounds: &str, at: [f32; 3]) {
    let own = if sounds == "metal" { 1.5 } else { 1.0 };
    ask("break", Ok(format!("minecraft:block.{sounds}.break")), 0.5, own * between(0.8, 1.0), at);
}

/// Makes the sounds of being thrown out while there is time.
pub fn prepare_thrown(ban: bool) {
    std::thread::spawn(move || {
        for cue in synth::cues(ban) {
            synth::get(cue.kind, cue.variant);
        }
    });
}

pub fn thrown(kind: Kind, variant: u32, volume: f32) {
    let volume = (volume * config::read(|c| c.music_volume)).min(1.0);
    let mut shared = mixer::shared();
    if shared.effects_on && volume >= 0.004 {
        shared.effects.push(Effect { kind, variant, ears: [volume; 2], pitch: 1.0 });
    }
}

pub fn stop_thrown() {
    mixer::shared().hush = true;
}

/// How loud something is so far away.
fn reach(distance: f64) -> f32 {
    let k = 1.0 - ((distance - 4.0) / 44.0).clamp(0.0, 1.0);
    (k * k) as f32
}

/// From -1, on the left, to 1, and how loud it is from there.
fn place(listener: Option<Listener>, at: [f32; 3]) -> [f32; 2] {
    let Some(l) = listener else { return [0.0, 1.0] };
    let d: [f64; 3] = std::array::from_fn(|i| f64::from(at[i] - l.at[i]));
    let distance = d.iter().map(|v| v * v).sum::<f64>().sqrt();
    let (sin, cos) = f64::from(l.yaw).to_radians().sin_cos();
    let right = -d[0] * cos - d[2] * sin;
    let pan = if distance > 0.001 { (right / distance.max(2.0)).clamp(-1.0, 1.0) } else { 0.0 };
    [pan as f32, reach(distance)]
}

/// The loudness for each ear.
fn ears(pan: f32) -> [f32; 2] {
    let side = (pan * 0.9).asin() * 1.5;
    let (sin, cos) = side.clamp(-std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2).sin_cos();
    [-1.0, 1.0].map(|s| (0.5 + 0.5 * s * sin + 0.1 * cos).min(1.0))
}

/// When a maker is heard next: after so many seconds, from and to.
fn times(scene: &str, makers: &[(Maker, [f32; 3])]) -> Vec<(Source, [f64; 2])> {
    let own = |(i, (maker, _)): (usize, &(Maker, _))| {
        let gap = match maker {
            Maker::Campfire => [0.7, 3.0],
            Maker::Furnace => [4.0, 11.0],
            Maker::Candle => [6.0, 15.0],
        };
        (Source::Maker(i), gap)
    };
    let wind = match scene {
        "snowy_glade" => Some((Source::Wind, [9.0, 22.0])),
        "northern_lights" => Some((Source::Wind, [12.0, 26.0])),
        _ => None,
    };
    makers.iter().enumerate().map(own).chain(wind).collect()
}

/// Plays what is due. `scene` is the one that is heard, if one is.
pub fn tick(host: &dyn ClientHost, scene: &str, active: bool) {
    let volume = config::read(|c| if c.ambience { c.music_volume } else { 0.0 });
    let on = active && volume > 0.0;
    mixer::shared().effects_on = on;
    let now = seconds();
    let gap = |[low, high]: [f64; 2]| low + f64::from(between(0.0, 1.0)) * (high - low);
    state(|s| {
        s.playing.retain(|p| now < p.1);
        if !on {
            for (sound, _) in s.playing.drain(..) {
                sound.stop(host);
            }
            (s.scene, s.asked, s.recent) = Default::default();
            s.last.clear();
            return;
        }
        if s.scene != scene {
            s.scene = scene.to_owned();
            s.due = times(scene, &s.makers).into_iter().map(|(source, times)| (source, times, now + gap(times))).collect();
        }
        let mut asked = std::mem::take(&mut s.asked);
        let mut winds = Vec::new();
        if !scene.is_empty() {
            for (source, times, due) in &mut s.due {
                if now < *due {
                    continue;
                }
                *due = now + gap(*times);
                let Source::Maker(i) = *source else {
                    winds.push([between(-0.8, 0.8), 0.05, between(0.5, 0.7)]);
                    continue;
                };
                let Some(&(maker, at)) = s.makers.get(i) else { continue };
                let (name, sound, volume, pitch) = match maker {
                    Maker::Campfire => ("campfire", "block.campfire.crackle", between(0.22, 0.4), between(0.7, 1.3)),
                    Maker::Furnace => ("furnace", "block.furnace.fire_crackle", 0.16, between(0.9, 1.1)),
                    Maker::Candle => ("candle", "block.candle.ambient", 0.1, between(0.9, 1.15)),
                };
                asked.push(Ask { name, sound: Ok(format!("minecraft:{sound}")), volume, pitch, at });
            }
        }
        for [pan, loud, pitch] in winds {
            s.start(host, "wind", "minecraft:item.elytra.flying", [pan, loud * volume, pitch], now);
        }
        for a in asked {
            let [pan, gain] = place(s.listener, a.at);
            let loud = a.volume * gain * volume;
            match a.sound {
                Ok(sound) => s.start(host, a.name, &sound, [pan, loud, a.pitch], now),
                Err(kind) if s.allow(a.name, loud, now) => {
                    let variant = between(0.0, kind.variants() as f32) as u32;
                    let ears = ears(pan).map(|v| v * loud.min(1.0));
                    mixer::shared().effects.push(Effect { kind, variant, ears, pitch: a.pitch });
                }
                Err(_) => {}
            }
        }
    });
}

impl State {
    /// Not the same twice within 60 ms, nor more than 16 a second, nor ones nobody hears.
    fn allow(&mut self, name: &'static str, volume: f32, now: f64) -> bool {
        self.recent.retain(|t| now - t < 1.0);
        let again = self.last.get(name).is_some_and(|t| now - t < 0.06);
        if volume < 0.004 || again || self.recent.len() >= 16 {
            return false;
        }
        self.last.insert(name, now);
        self.recent.push(now);
        true
    }
    fn start(&mut self, host: &dyn ClientHost, name: &'static str, sound: &str, [pan, volume, pitch]: [f32; 3], now: f64) {
        if !self.allow(name, volume, now) {
            return;
        }
        let x = pan * 0.9;
        let mut play = SoundPlay::ui(sound).with_volume(volume).with_pitch(pitch);
        play.source = SoundSource::Ambient;
        play.position = [f64::from(x), 0.0, -f64::from((1.0 - x * x).sqrt())];
        self.playing.extend(host.play_local_sound(&play, 0).map(|sound| (sound, now + 4.0)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_come_from_their_side() {
        // Looking to the south, what is in the west is on the right.
        let south = Some(Listener { at: [0.0; 3], yaw: 0.0 });
        let [pan, loud] = place(south, [-3.0, 0.0, 0.0]);
        assert_eq!((pan, loud), (1.0, 1.0));
        let [left, right] = ears(pan);
        assert!(right > 0.95 && left < 0.1);
        assert_eq!(ears(0.0), [0.6, 0.6]);
        assert_eq!(place(south, [0.0, 0.0, 60.0])[1], 0.0);
    }
}
