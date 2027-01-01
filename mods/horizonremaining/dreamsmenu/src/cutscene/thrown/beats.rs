// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! When what happens as the player is thrown out, and the curves of it.
use crate::{
    cutscene::cine::{clamp01, smooth, smoother},
    mth::{self, lerp},
};

const NEVER: f32 = 1000.0;
const STEP: f32 = 1.0 / 120.0;

/// Seconds into the scene.
pub struct Beats {
    pub hit: f32,
    pub pass: f32,
    pub boost: f32,
    pub warp: f32,
    pub glow: f32,
    pub scream: f32,
    pub burst: f32,
    pub vanish: f32,
    pub end: f32,
}

static BAN: Beats = Beats { hit: 0.45, pass: 1.0, boost: 1.85, warp: 2.9, glow: 4.0, scream: 4.35, burst: 5.5, vanish: NEVER, end: 7.0 };
static KICK: Beats = Beats { hit: 0.85, pass: 1.35, boost: NEVER, warp: NEVER, glow: NEVER, scream: NEVER, burst: NEVER, vanish: 2.95, end: 3.7 };

/// The camera's places round the player: when, how far round and up in degrees, how far away, how
/// wide it sees and its roll.
type Shot = [f32; 6];
static BAN_SHOTS: [Shot; 13] = [
    [1.0, 8.0, 7.0, 4.6, 62.0, 0.0],
    [1.5, 22.0, 4.0, 3.5, 66.0, -7.0],
    [2.0, 122.0, -9.0, 4.3, 70.0, 10.0],
    [2.35, 142.0, -7.0, 4.1, 74.0, 8.0],
    [2.9, 92.0, -5.0, 3.5, 64.0, -5.0],
    [3.25, 68.0, 2.0, 4.4, 96.0, -11.0],
    [3.8, 28.0, 8.0, 3.3, 96.0, 7.0],
    [4.3, 14.0, 4.0, 2.1, 80.0, 4.0],
    [4.75, 8.0, 1.0, 1.35, 62.0, -4.0],
    [5.4, 4.0, -2.0, 1.02, 52.0, -9.0],
    [5.65, 26.0, 5.0, 2.7, 86.0, 7.0],
    [6.25, 50.0, 10.0, 4.5, 80.0, 2.0],
    [7.0, 64.0, 14.0, 6.4, 64.0, 0.0],
];
static KICK_SHOTS: [Shot; 7] = [
    [1.35, 10.0, 6.0, 4.4, 62.0, 0.0],
    [1.55, 60.0, 4.0, 4.2, 64.0, -6.0],
    [1.88, 148.0, -6.0, 4.8, 64.0, 7.0],
    [2.16, 60.0, 4.0, 5.2, 62.0, 3.0],
    [2.4, 10.0, 7.0, 11.0, 58.0, -2.0],
    [2.95, 2.0, 3.0, 72.0, 50.0, 0.0],
    [3.7, 0.0, 2.0, 92.0, 46.0, 0.0],
];

/// What of a shot `key` asks for.
pub const AROUND: usize = 1;
pub const ABOVE: usize = 2;
pub const AWAY: usize = 3;
pub const WIDE: usize = 4;
pub const ROLL: usize = 5;

pub fn beats(ban: bool) -> &'static Beats {
    if ban { &BAN } else { &KICK }
}

/// Up at once and slowly down again: at its most, 1, after `seconds`.
pub fn kick(since: f32, seconds: f32) -> f32 {
    if since <= 0.0 { 0.0 } else { since / seconds * (1.0 - since / seconds).exp() }
}

/// From 1 at the moment itself down to 0.
pub fn decay(since: f32, rate: f32) -> f32 {
    if since < 0.0 { 0.0 } else { (-since * rate).exp() }
}

/// What lies over the picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Veil {
    pub flash: f32,
    /// The picture's colours are turned round.
    pub inverted: bool,
    pub dark: f32,
    pub bars: f32,
}

pub fn veil(ban: bool, t: f32) -> Veil {
    let b = beats(ban);
    let flash = if ban { 0.95 * decay(t - b.hit, 8.0) } else { 0.0 } + 0.9 * decay(t - b.burst, 7.0) + 0.22 * decay(t - b.vanish - 0.1, 8.0);
    let shock = |at: f32| (at..at + 0.045).contains(&t);
    Veil {
        flash: clamp01(flash),
        inverted: ban && shock(b.hit) || shock(b.burst),
        dark: smooth((t - b.end + 0.45) / 0.43),
        bars: smoother(t / 0.45),
    }
}

/// How things move: how far the planet is behind, and how far the stars went by.
pub struct Course {
    pub ban: bool,
    pub beats: &'static Beats,
    shots: &'static [Shot],
    /// How far in front of the camera the player is thrown from; below 0.
    start: f32,
    travel: Vec<f32>,
    flow: Vec<f32>,
}

impl Course {
    pub fn new(ban: bool, start: f32) -> Self {
        let beats = beats(ban);
        let shots: &[Shot] = if ban { &BAN_SHOTS } else { &KICK_SHOTS };
        let mut course = Self { ban, beats, shots, start, travel: Vec::new(), flow: Vec::new() };
        let (mut travel, mut flow) = (start, 0.0);
        for i in 0..(beats.end / STEP) as usize + 2 {
            course.travel.push(travel);
            course.flow.push(flow);
            travel += course.speed(i as f32 * STEP) * STEP;
            flow += course.flow_speed(i as f32 * STEP) * STEP;
        }
        course
    }

    fn speed(&self, t: f32) -> f32 {
        let b = self.beats;
        if t < b.hit {
            return 0.0;
        }
        let cruise = -self.start / (b.pass - b.hit);
        let v = cruise * (1.35 - 0.7 * clamp01((t - b.hit) / (b.pass - b.hit)));
        if !self.ban {
            return v + self.falling(t);
        }
        v + 130.0 * smooth((t - b.boost) / 0.35) + 1500.0 * smooth((t - b.warp) / 0.5)
    }

    pub fn flow_speed(&self, t: f32) -> f32 {
        let b = self.beats;
        if t < b.pass {
            return 0.0;
        }
        if !self.ban {
            return 13.0 + self.falling(t);
        }
        let v = 14.0 + 46.0 * smooth((t - b.boost) / 0.25) + 190.0 * smooth((t - b.warp) / 0.4) + 70.0 * smooth((t - b.glow) / 1.3);
        lerp(self.afterwards(t), v, 5.0)
    }

    fn falling(&self, t: f32) -> f32 {
        if t < self.beats.pass { 0.0 } else { ((self.key(t + 0.01, AWAY) - self.key(t - 0.01, AWAY)) / 0.02).max(0.0) }
    }

    pub fn travel(&self, t: f32) -> f32 {
        at(&self.travel, t)
    }

    pub fn flow(&self, t: f32) -> f32 {
        at(&self.flow, t)
    }

    pub fn warp(&self, t: f32) -> f32 {
        smooth((t - self.beats.warp) / 0.4) * (1.0 - self.afterwards(t))
    }

    pub fn afterwards(&self, t: f32) -> f32 {
        smooth((t - (self.beats.burst + 0.75).min(self.beats.vanish + 0.06)) / 0.5)
    }

    pub fn eyes(&self, t: f32) -> f32 {
        smooth((t - self.beats.glow) / 0.75)
    }

    pub fn mouth(&self, t: f32) -> f32 {
        smooth((t - self.beats.scream) / 0.22) * (0.93 + 0.07 * mth::sin(t * 61.0))
    }

    pub fn cracks(&self, t: f32) -> f32 {
        let b = self.beats;
        clamp01((t - b.scream - 0.1) / (b.burst - b.scream - 0.1)).powi(2)
    }

    /// How deep and how wide the planet is as it spits the player out.
    pub fn squash(&self, t: f32) -> [f32; 2] {
        if self.ban {
            return [1.0; 2];
        }
        let since = t - self.beats.hit;
        if since < 0.0 {
            let puff = smooth((t - 0.15) / 0.45);
            let squeeze = smooth((since + 0.17) / 0.15);
            let full = 1.0 + 0.24 * puff + 0.02 * puff * mth::sin(t * 70.0);
            return [lerp(squeeze, full, 1.1), lerp(squeeze, full, 0.74)];
        }
        let spring = (-3.4 * since).exp() * (since * 17.0).cos();
        let go = smooth(since / 0.06);
        [lerp(go, 1.1, 1.0 - 0.3 * spring), lerp(go, 0.74, 1.0 + 0.3 * spring)]
    }

    /// How much darker the sky is.
    pub fn sky_dark(&self, t: f32) -> f32 {
        let most = if self.ban { 0.5 } else { 0.15 };
        let gone = most * smooth((t - self.beats.pass) / 0.5) + 0.46 * smooth((t - self.beats.warp) / 0.3);
        gone * (1.0 - 0.75 * self.afterwards(t))
    }

    /// One part of the shot at a moment, on a curve that never goes past the shots.
    pub fn key(&self, t: f32, part: usize) -> f32 {
        let shots = self.shots;
        let last = shots.len() - 1;
        if t <= shots[0][0] {
            return shots[0][part];
        }
        if t >= shots[last][0] {
            return shots[last][part];
        }
        let i = (0..last).find(|&i| t <= shots[i + 1][0]).unwrap_or(last - 1);
        let span = shots[i + 1][0] - shots[i][0];
        let u = (t - shots[i][0]) / span;
        let (u2, u3) = (u * u, u * u * u);
        (2.0 * u3 - 3.0 * u2 + 1.0) * shots[i][part]
            + (u3 - 2.0 * u2 + u) * self.slope(i, part) * span
            + (3.0 * u2 - 2.0 * u3) * shots[i + 1][part]
            + (u3 - u2) * self.slope(i + 1, part) * span
    }

    fn slope(&self, i: usize, part: usize) -> f32 {
        let shots = self.shots;
        if i == 0 || i == shots.len() - 1 {
            return 0.0;
        }
        let between = |a: usize| (shots[a + 1][part] - shots[a][part]) / (shots[a + 1][0] - shots[a][0]);
        let (before, after) = (between(i - 1), between(i));
        if before * after <= 0.0 { 0.0 } else { 2.0 * before * after / (before + after) }
    }
}

fn at(table: &[f32], t: f32) -> f32 {
    let k = (t / STEP).clamp(0.0, table.len() as f32 - 1.001);
    let i = k as usize;
    lerp(k - i as f32, table[i], table[i + 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shots_are_met_and_never_passed() {
        for ban in [true, false] {
            let course = Course::new(ban, -20.0);
            for pair in course.shots.windows(2) {
                for part in AROUND..=ROLL {
                    assert!((course.key(pair[0][0], part) - pair[0][part]).abs() < 0.001);
                    let [low, high] = [pair[0][part].min(pair[1][part]), pair[0][part].max(pair[1][part])];
                    for i in 0..=20 {
                        let v = course.key(lerp(i as f32 / 20.0, pair[0][0], pair[1][0]), part);
                        assert!(v > low - 0.01 && v < high + 0.01, "{ban} {part} {v}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_player_flies_by_as_the_camera_turns() {
        for ban in [true, false] {
            let course = Course::new(ban, -20.0);
            assert_eq!(course.travel(0.0), -20.0);
            assert!(course.travel(course.beats.pass).abs() < 0.3, "{}", course.travel(course.beats.pass));
            assert_eq!(course.flow(course.beats.pass - 0.1), 0.0);
            assert!(course.flow(course.beats.end) > 20.0);
        }
    }

    #[test]
    fn it_starts_clear_and_ends_dark() {
        for ban in [true, false] {
            assert_eq!(veil(ban, 0.0), Veil::default());
            let end = veil(ban, beats(ban).end);
            assert!(end.dark == 1.0 && end.bars == 1.0 && !end.inverted);
        }
        assert!(veil(true, 0.46).inverted && veil(true, 5.52).inverted && !veil(true, 0.6).inverted);
        assert!(!veil(false, 0.86).inverted);
    }
}
