// Client side of the bullets: tracers, bullet holes and the flyby sound, plus the network message with the flight
// segments and the segment/box test. Linked to: guns (the server flies the bullets and sends the segments).

use crate::locks::MutexExt;
use mod_api::*;
use std::sync::Mutex;

// Margin around the target's box, like the game's arrow has.
const HIT_MARGIN: f64 = 0.3;
// Trail length (blocks), half width and color (ARGB).
const TRAIL_LENGTH: f64 = 4.0;
const TRAIL_HALF: f64 = 0.025;
const TRAIL_COLOR: u32 = 0xD0FF_E29A;
// Bullet hole: side of each of its "pixels", colors (core and chips) and lifetime (ticks).
const HOLE_PIXEL: f64 = 0.026;
const HOLE_CORE: u32 = 0xF008_0605;
const HOLE_RIM: u32 = 0xC018_120E;
const HOLE_CHIP: u32 = 0x8030_2620;
const HOLE_TICKS: u32 = 200;
const MAX_HOLES: usize = 128;
// How far the flyby is heard, and the minimum distance the segment must start at (so it does not whizz at the shooter).
const FLYBY_RANGE: f64 = 2.5;
const FLYBY_FROM: f64 = 5.0;

// A segment of a bullet's flight, what it covered in one tick.
#[derive(Clone, Copy)]
pub struct Tracer {
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub first: bool,
    pub hit_block: bool,
}

impl PayloadCodec for Tracer {
    fn encode(&self, writer: &mut PayloadWriter) {
        for value in self.from.into_iter().chain(self.to) {
            writer.finite_f64(value);
        }
        writer.bool(self.first);
        writer.bool(self.hit_block);
    }

    fn decode(reader: &mut PayloadReader<'_>) -> Result<Self, PayloadDecodeError> {
        let mut values = [0.0; 6];
        for value in &mut values {
            *value = reader.finite_f64()?;
        }
        let [a, b, c, d, e, f] = values;
        Ok(Tracer {
            from: [a, b, c],
            to: [d, e, f],
            first: reader.bool()?,
            hit_block: reader.bool()?,
        })
    }

    fn schema(_: &mut Vec<std::any::TypeId>) -> u64 {
        payload_schema_leaf("scguns:tracer/1")
    }
}

// The segments of a batch, in one message.
pub struct Tracers(pub Vec<Tracer>);

const MAX_TRACERS: usize = 256;

impl PayloadCodec for Tracers {
    fn encode(&self, writer: &mut PayloadWriter) {
        let count = self.0.len().min(MAX_TRACERS);
        writer.var_int(count as i32);
        for tracer in &self.0[..count] {
            tracer.encode(writer);
        }
    }

    fn decode(reader: &mut PayloadReader<'_>) -> Result<Self, PayloadDecodeError> {
        let count = (reader.var_int()?.max(0) as usize).min(MAX_TRACERS);
        let mut all = Vec::with_capacity(count);
        for _ in 0..count {
            all.push(Tracer::decode(reader)?);
        }
        Ok(Tracers(all))
    }

    fn schema(_: &mut Vec<std::any::TypeId>) -> u64 {
        payload_schema_leaf("scguns:tracers/1")
    }
}

static MESSAGE: Mutex<Option<ToClient<Tracers>>> = Mutex::new(None);
// Client side: newly arrived segments (and whether they were heard) and holes (point, normal, age).
static TRACERS: Mutex<Vec<(Tracer, bool)>> = Mutex::new(Vec::new());
type Hole = ([f64; 3], [f64; 3], u32, Vec<(i32, i32, u32)>);
static HOLES: Mutex<Vec<Hole>> = Mutex::new(Vec::new());

pub fn keep(message: ToClient<Tracers>) {
    *MESSAGE.guard() = Some(message);
}

pub fn send(host: &mut dyn ServerHost, level: LevelRef, mut tracers: Vec<Tracer>) {
    let message = MESSAGE.guard();
    let Some(token) = message.as_ref() else {
        return;
    };
    while !tracers.is_empty() {
        let rest = tracers.split_off(tracers.len().min(MAX_TRACERS));
        let at = tracers[0].from;
        let _ = token.send_near(host, level, at, 96.0, None, &Tracers(tracers));
        tracers = rest;
    }
}

pub fn received_all(tracers: Tracers) -> Result<(), String> {
    tracers.0.into_iter().try_for_each(received)
}

fn received(tracer: Tracer) -> Result<(), String> {
    if tracer.hit_block {
        let mut holes = HOLES.guard();
        if holes.len() >= MAX_HOLES {
            holes.remove(0);
        }
        let normal = face_normal(tracer.to, sub(tracer.to, tracer.from));
        holes.push((tracer.to, normal, 0, hole_pixels(seed_of(tracer.to))));
    }
    TRACERS.guard().push((tracer, false));
    Ok(())
}

// A client tick: plays the flyby of new segments, drops those already shown and ages the holes.
pub fn client_tick(host: &mut dyn ClientHost) {
    let ear = host.camera().map(|camera| camera.position);
    let mut sound_at = None;
    TRACERS.guard().retain_mut(|(tracer, seen)| {
        if *seen {
            return false;
        }
        *seen = true;
        if let Some(ear) = ear {
            let near = closest_point(tracer.from, tracer.to, ear);
            if length(sub(near, ear)) < FLYBY_RANGE && length(sub(tracer.from, ear)) > FLYBY_FROM {
                sound_at = Some(near);
            }
        }
        true
    });
    if let Some(at) = sound_at {
        let play = SoundPlay::at("scguns:bullet.flyby", SoundSource::Players, at);
        let _ = host.play_local_sound(&play, 0);
    }
    HOLES.guard().retain_mut(|(_, _, age, _)| {
        *age += 1;
        *age < HOLE_TICKS
    });
}

pub fn render(event: &mut RenderLevelStageEvent<'_>) {
    if !matches!(event.stage, RenderLevelStage::AfterTranslucentBlocks) {
        return;
    }
    let camera = event.view.camera;
    let partial = f64::from(event.view.partial_tick);
    let mut quads = Vec::new();
    for (tracer, _) in TRACERS.guard().iter() {
        let path = sub(tracer.to, tracer.from);
        let total = length(path);
        if total < 1e-6 {
            continue;
        }
        let direction = scale(path, 1.0 / total);
        let travelled = total * partial;
        let head = add(tracer.from, scale(direction, travelled));
        // On the first segment the trail does not reach behind the muzzle.
        let tail_length = if tracer.first {
            travelled.min(TRAIL_LENGTH)
        } else {
            TRAIL_LENGTH
        };
        let tail = sub(head, scale(direction, tail_length));
        let side = cross(direction, sub(camera, head));
        let width = length(side);
        if width < 1e-6 {
            continue;
        }
        let side = scale(side, TRAIL_HALF / width);
        quads.push(WorldQuad::new(
            [add(tail, side), sub(tail, side), sub(head, side), add(head, side)],
            TRAIL_COLOR,
            WorldDepth::Tested,
        ));
    }
    for &(at, normal, _, ref pixels) in HOLES.guard().iter() {
        // Too far to be seen.
        if length(sub(at, camera)) > 48.0 {
            continue;
        }
        let helper = if normal[1].abs() > 0.5 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let right = cross(helper, normal);
        let up = cross(normal, right);
        // Slightly out of the face, so they do not fight each other.
        let center = add(at, scale(normal, 0.005));
        for &(x, y, color) in pixels {
            let low = add(
                center,
                add(
                    scale(right, (f64::from(x) - 0.5) * HOLE_PIXEL),
                    scale(up, (f64::from(y) - 0.5) * HOLE_PIXEL),
                ),
            );
            let across = scale(right, HOLE_PIXEL);
            let rise = scale(up, HOLE_PIXEL);
            quads.push(WorldQuad::new(
                [
                    add(low, rise),
                    low,
                    add(low, across),
                    add(add(low, across), rise),
                ],
                color,
                WorldDepth::Tested,
            ));
        }
    }
    if !quads.is_empty() {
        let _ = event.draw.quads(&quads);
    }
}

// The number that decides a hole's drawing: the same point always gives the same hole.
fn seed_of(at: [f64; 3]) -> u64 {
    at.iter().fold(0x9E37_79B9_7F4A_7C15, |seed, value| {
        (seed ^ value.to_bits()).wrapping_mul(0x0100_0000_01B3)
    })
}

// An irregular hole in "pixels" on a grid from -2 to 2: dark core, most of the rim and a few chips around.
fn hole_pixels(seed: u64) -> Vec<(i32, i32, u32)> {
    let mut pixels = Vec::new();
    let mut bits = seed;
    for y in -2_i32..=2 {
        for x in -2_i32..=2 {
            bits ^= bits << 13;
            bits ^= bits >> 7;
            bits ^= bits << 17;
            let roll = bits % 8;
            let color = match x.abs() + y.abs() {
                0 | 1 => HOLE_CORE,
                2 if roll < 6 => HOLE_RIM,
                3 if roll < 3 => HOLE_CHIP,
                _ => continue,
            };
            pixels.push((x, y, color));
        }
    }
    pixels
}

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: [f64; 3], by: f64) -> [f64; 3] {
    [a[0] * by, a[1] * by, a[2] * by]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn closest_point(from: [f64; 3], to: [f64; 3], point: [f64; 3]) -> [f64; 3] {
    let path = sub(to, from);
    let square = path[0] * path[0] + path[1] * path[1] + path[2] * path[2];
    if square < 1e-12 {
        return from;
    }
    let ahead = sub(point, from);
    let t = (ahead[0] * path[0] + ahead[1] * path[1] + ahead[2] * path[2]) / square;
    add(from, scale(path, t.clamp(0.0, 1.0)))
}

// Normal of the face hit: the axis where the point is closest to a whole number (a block face), turned
// against the bullet's direction.
fn face_normal(at: [f64; 3], direction: [f64; 3]) -> [f64; 3] {
    let gap = |axis: usize| {
        if direction[axis].abs() < 1e-9 {
            f64::MAX
        } else {
            (at[axis] - at[axis].round()).abs()
        }
    };
    let mut best = 0;
    for axis in 1..3 {
        if gap(axis) < gap(best) {
            best = axis;
        }
    }
    let mut normal = [0.0; 3];
    normal[best] = -direction[best].signum();
    normal
}

// Where segment `from`-`to` enters the box (with the margin), from 0 to 1, or nothing.
pub fn hit_box(from: [f64; 3], to: [f64; 3], corners: [[f64; 3]; 2]) -> Option<f64> {
    let (mut enter, mut exit) = (0.0_f64, 1.0_f64);
    for axis in 0..3 {
        let low = corners[0][axis] - HIT_MARGIN;
        let high = corners[1][axis] + HIT_MARGIN;
        let step = to[axis] - from[axis];
        if step.abs() < 1e-12 {
            if from[axis] < low || from[axis] > high {
                return None;
            }
            continue;
        }
        let (a, b) = ((low - from[axis]) / step, (high - from[axis]) / step);
        enter = enter.max(a.min(b));
        exit = exit.min(a.max(b));
    }
    (enter <= exit).then_some(enter)
}
