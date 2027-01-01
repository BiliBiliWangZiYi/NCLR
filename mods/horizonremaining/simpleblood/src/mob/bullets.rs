//! `BulletWounds` and `PumpingWound`: a shot mob's wound pumps for a while.

use std::time::Duration;

use super::anchors::Anchors;
use crate::body::Body;
use crate::config;
use crate::emit::{Emitter, Kind, State};
use crate::hit::{HitContext, Weapon};
use crate::kinds::{BloodKind, java_round};
use crate::vec::{Rng, V3, v3};

const DROPS: f32 = 0.4;
const JET: f64 = 1.3f32 as f64;
const DROP_SIZE: f32 = 0.6;
const PUMP_TICKS: i64 = 60;
const MAX_WOUNDS: usize = 32;

const FIRST_GUSH: i64 = 30;
const BEAT_TICKS: i64 = 4;
const DRY: f32 = 0.02;

#[derive(Debug)]
struct Wound {
    mob: i32,
    pin: u64,
    since: i64,
    next_beat: i64,
}

#[derive(Debug, Default)]
pub struct Bullets(Vec<Wound>);

fn enabled() -> bool {
    let config = config::get();
    config.general.mod_enabled && config.particles.hit_burst
}

fn scaled(base: i32, percent: i32, rng: &mut dyn Rng) -> i32 {
    let f = base as f32 * percent.max(0) as f32 / 100.0;
    let n = f as i32;
    n + i32::from(rng.float() < f - n as f32)
}

impl Bullets {
    pub fn hit(&mut self, anchors: &mut Anchors, body: &Body, ctx: &HitContext, now: i64) {
        let Some(wound) = ctx.wound.filter(|_| ctx.weapon == Weapon::Arrow && enabled()) else { return };
        if self.0.len() >= MAX_WOUNDS || body.kind() != BloodKind::Liquid || !body.flesh() {
            return;
        }
        let lasts = Duration::from_millis(PUMP_TICKS as u64 * 50 + 1_000);
        if let Some(pin) = anchors.pin(body.id, wound, lasts) {
            self.0.push(Wound { mob: body.id, pin, since: now, next_beat: now + FIRST_GUSH });
        }
    }
    pub fn mobs(&self) -> Vec<i32> {
        self.0.iter().map(|w| w.mob).collect()
    }
    /// `body` tells of a mob that lives.
    pub fn tick(&mut self, anchors: &mut Anchors, now: i64, e: &mut Emitter<'_>, body: &dyn Fn(i32) -> Option<Body>) {
        if self.0.is_empty() {
            return;
        }
        if !enabled() {
            self.clear(anchors);
            return;
        }
        let percent = java_round(100.0 * DROPS * config::get().burst_intensity_multiplier());
        self.0.retain_mut(|w| {
            let age = now - w.since;
            let Some(body) = body(w.mob).filter(|_| age <= PUMP_TICKS) else {
                anchors.unpin(w.mob, w.pin);
                return false;
            };
            let Some((at, facing)) = anchors.pinned(w.mob, w.pin) else { return true };
            let colour = body.colour(e.rng);
            e.state = State {
                streaks: true,
                fog: body.stains(),
                melts: false,
                size: DROP_SIZE,
                exact: true,
                carry: None,
                ..State::of(&body, colour)
            };
            w.pump(e, at, facing, 1.0 - age as f32 / PUMP_TICKS as f32, now, percent);
            true
        });
    }
    pub fn clear(&mut self, anchors: &mut Anchors) {
        for w in self.0.drain(..) {
            anchors.unpin(w.mob, w.pin);
        }
    }
}

impl Wound {
    fn pump(&mut self, e: &mut Emitter<'_>, at: V3, dir: V3, pressure: f32, now: i64, percent: i32) {
        if pressure <= DRY || percent <= 0 {
            return;
        }
        let age = now - self.since;
        let life = pressure.min(1.0).sqrt();
        let mut into = now - self.next_beat;
        if into >= BEAT_TICKS {
            self.next_beat = now + 8 + i64::from(java_round((1.0 - life) * 10.0));
            into = now - self.next_beat;
        }
        let (count, speed) = if age < FIRST_GUSH {
            let gush = 1.0 - age as f32 / FIRST_GUSH as f32;
            let base = if e.rng.float() < 0.4 + 0.6 * gush { 3 } else { 2 };
            let speed = (0.10 + 0.14 * f64::from(gush)) * (0.35 + 0.65 * f64::from(life));
            (scaled(base, percent, e.rng), speed)
        } else if into >= 0 {
            let share = java_round(percent as f32 * life);
            (scaled(if life > 0.5 { 3 } else { 2 }, share, e.rng), 0.07 + 0.15 * f64::from(life))
        } else {
            let some = e.rng.float() < 0.55 * life;
            (if some { scaled(1, percent, e.rng) } else { 0 }, 0.025 + 0.02 * f64::from(life))
        };
        let speed = speed * JET;
        let side = dir.cross(if dir.y().abs() < 0.9 { v3(0.0, 1.0, 0.0) } else { v3(1.0, 0.0, 0.0) }).normalize();
        let over = dir.cross(side);
        for _ in 0..count {
            let tilt = 50f64.to_radians() * e.rng.double();
            let round = e.rng.double() * std::f64::consts::TAU;
            let v = speed * (0.85 + 0.3 * e.rng.double());
            let way = dir * tilt.cos() + side * (round.cos() * tilt.sin()) + over * (round.sin() * tilt.sin());
            e.emit(Kind::Spray, at, way * v);
        }
    }
}
