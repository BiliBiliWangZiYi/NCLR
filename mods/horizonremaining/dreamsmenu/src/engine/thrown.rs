// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The player thrown out of a server: its planet blows up under them or spits them out, and they
//! tumble away among the stars.
use super::{
    fnr_dreams_camera::{Camera, Pose},
    fnr_dreams_fx::{Vertex, View},
    fnr_dreams_mth::{self as mth, DEG, lerp, smooth},
    fnr_dreams_particles::cube,
    fnr_dreams_planet::Planet,
    fnr_dreams_player::Flight,
};
use glam::{EulerRot, Mat4, Quat, Vec3};
use mod_dreamsmenu::{
    audio::synth,
    cutscene::{
        cine::{clamp01, noise, smoother},
        thrown::beats::{ABOVE, AROUND, AWAY, Course, ROLL, WIDE, decay, kick, veil},
    },
    face::rig::{self, Rig},
    mth::Random,
};
use std::f32::consts::{PI, TAU};

/// The stars go round after so much, and the tube of them is as long.
const TUBE: f32 = 260.0;
const STARS: usize = 1100;
const DEBRIS: usize = 300;
const WIND: usize = 190;
/// Half a pixel of the skin, on the player.
const VOXEL: f32 = 0.029296875;

// The parts' matrices, as `Flight::parts` gives them.
const HEAD: usize = 0;

struct Star {
    at: Vec3,
    half: f32,
    tint: f32,
    light: f32,
}

struct Debris {
    speed: Vec3,
    half: f32,
    color: [f32; 3],
    burns: bool,
    spin: [f32; 2],
    from: [f32; 2],
}

struct Wind {
    angle: f32,
    away: f32,
    phase: f32,
    seconds: f32,
    half: f32,
    /// Comes once the wind is so strong.
    from: f32,
}

/// A pixel of the skin.
struct Voxel {
    part: usize,
    at: Vec3,
    color: [f32; 3],
    /// When it lets go, and when light shows through it.
    order: f32,
    crack: f32,
    way: [f32; 2],
    push: f32,
    spin: f32,
}

pub struct Thrown {
    pub ban: bool,
    course: Course,
    planet: Planet,
    side: f32,
    away: f32,
    turn: Quat,
    /// Where on the planet the player comes from.
    blast: Vec3,
    stars: Vec<Star>,
    debris: Vec<Debris>,
    wind: Vec<Wind>,
    voxels: Option<Vec<Voxel>>,
    time: f32,
    pub flight: Flight,
    parts: [Mat4; 6],
    camera: Camera,
}

impl Thrown {
    /// `server` always gets the same planet.
    pub fn new(ban: bool, server: &str) -> Self {
        let (side, away) = if ban { (26.0, 46.0) } else { (9.0, 17.0) };
        let [up, round] = if ban { [0.42, 0.62] } else { [0.24, 0.42] };
        let turn = Quat::from_rotation_x(up) * Quat::from_rotation_y(round);
        let planet = Planet::of_server(server, side, turn);
        let mouth = turn * Vec3::Z * (side * 0.5) - Vec3::Z * away;
        let toward = if ban { Vec3::new(0.04, 0.02, -1.0) } else { mouth };
        let blast = surface(toward.normalize(), side, away, turn);
        let mut random = Random::new(20);
        let stars = (0..STARS).map(|_| star(&mut random)).collect();
        let [land, high, shore] = planet.ground();
        let dirt = [land, high, shore, 7_631_988, 6_167_062, 9_079_434].map(color);
        let debris = (0..DEBRIS).map(|_| debris(&mut random, &dirt)).collect();
        let wind = (0..WIND).map(|_| wind(&mut random)).collect();
        let mut out = Self {
            ban,
            course: Course::new(ban, blast.z),
            planet,
            side,
            away,
            turn,
            blast,
            stars,
            debris,
            wind,
            voxels: None,
            time: 0.0,
            flight: Flight::default(),
            parts: [Mat4::IDENTITY; 6],
            camera: Camera::new(Pose { pos: Vec3::ZERO, yaw: 180.0, pitch: 0.0, fov: 60.0 }),
        };
        out.camera.far = 900.0;
        out.listen();
        out.update(0.0);
        out
    }

    pub fn update(&mut self, t: f32) {
        self.time = t;
        self.pose_body(t);
        self.place_camera(t);
    }

    /// Cuts the skin into its pixels once they are about to be seen.
    pub fn cut(&mut self, skin: Option<&[u8]>, slim: bool) {
        if self.ban && self.voxels.is_none() && self.time > self.course.beats.warp {
            self.voxels = Some(cut_up(skin, slim));
        }
    }

    /// How much darker the sky is, and whether the picture's colours are turned round.
    pub fn sky(&self) -> (f32, bool) {
        (self.course.sky_dark(self.time), veil(self.ban, self.time).inverted)
    }

    pub fn time(&self) -> f32 {
        self.time
    }

    pub fn view(&self, aspect: f32) -> View {
        View {
            view: self.camera.view(),
            projection: self.camera.projection(aspect),
            eye: self.camera.pose().pos,
            time: self.time,
            monitor: 0.0,
            space: 1.0,
        }
    }

    /// Tells the sounds where the player and the planet will be.
    fn listen(&mut self) {
        let b = self.course.beats;
        let frames = (b.end * 50.0) as usize + 2;
        let mut places = [Vec::with_capacity(frames), Vec::with_capacity(frames)];
        for i in 0..frames {
            let t = i as f32 / 50.0;
            self.update(t);
            let behind = self.course.travel(t);
            let gone = (t - b.burst).max(0.0);
            let body = if t < b.hit {
                self.blast - Vec3::Z * behind
            } else {
                self.flight.center - Vec3::Z * if t >= b.pass { 5.0 * gone } else { 0.0 }
            };
            let ears = self.camera.pose();
            places[0].push(heard(ears, body));
            places[1].push(heard(ears, Vec3::NEG_Z * (self.away + behind)));
        }
        synth::place(self.ban, places);
    }

    fn pose_body(&mut self, t: f32) {
        let b = self.course.beats;
        let since = (t - b.hit).max(0.0);
        let tumble = (1.0 - clamp01(since / (b.boost - b.hit + 0.15))).powi(2);
        let rush = smooth((t - b.boost) / 0.3);
        let fast = smooth((t - b.warp) / 0.4);
        let free = smooth((t - b.scream + 0.12) / 0.45);
        let shiver = 0.05 + 0.07 * rush + 0.05 * fast;
        let lash = 13.0 + 9.0 * fast;
        let punch = kick(t - b.boost, 0.11) + 1.2 * kick(t - b.warp, 0.12);
        let flight = &mut self.flight;
        let [z, y, x] = if self.ban {
            [
                0.16 * noise(t * 2.1, 11) * (1.0 - 0.6 * free) + tumble * 2.6,
                0.22 * noise(t * 1.7, 12) * (1.0 - free),
                tumble * 15.5 + 0.12 + 0.1 * noise(t * 2.6, 13) - 0.35 * punch - 0.16 * free,
            ]
        } else {
            [0.5 * mth::sin(since * 3.1) + 0.3, 0.7 * mth::sin(since * 2.3), 13.5 * since]
        };
        flight.turn = Quat::from_rotation_z(z) * Quat::from_rotation_y(y) * Quat::from_rotation_x(x);
        let sway = 0.12 * (1.0 - 0.5 * free);
        let jitter = 0.012 * fast + 0.028 * free * self.course.cracks(t);
        flight.center = Vec3::new(noise(t * 2.3, 14), noise(t * 2.9, 15), 0.0) * sway
            + Vec3::new(noise(t * 47.0, 16), noise(t * 53.0, 17), 0.0) * jitter;
        flight.stretch = 1.0 + 0.55 * kick(t - b.warp, 0.1);
        let aside = Vec3::new(0.75, -0.35, 0.0);
        flight.center += if t < b.pass {
            self.blast.with_z(0.0).lerp(aside, clamp01((t - b.hit) / (b.pass - b.hit)))
        } else {
            aside * (1.0 - smooth((t - b.pass) / 0.5))
        };
        let flail = if self.ban { 1.0 - smooth((since - 0.5) / 0.6) } else { 0.8 };
        for side in 0..2u8 {
            let s = if side == 0 { 1.0 } else { -1.0 };
            let i = f32::from(side);
            let beat = noise(t * lash, 20 + side);
            let slow = noise(t * 3.1, 24 + side);
            let x = lerp(flail, -1.5 - 0.22 * i + 0.18 * slow + shiver * beat - 0.35 * punch, 2.6 * noise(t * 11.0, 28 + side));
            let z = s * lerp(flail, 0.2 + 0.14 * slow + shiver * 0.7 * noise(t * lash * 1.1, 32 + side), 1.3);
            flight.limbs[usize::from(side)] = Vec3::new(
                lerp(free, x, -0.42 + shiver * beat),
                0.0,
                lerp(free, z, s * (1.5 + 0.12 * slow + shiver * beat)),
            );
            let beat = noise(t * lash * 0.9, 36 + side);
            let slow = noise(t * 2.7, 40 + side);
            let x = lerp(flail, -1.05 + 0.3 * i + 0.2 * slow + shiver * beat - 0.4 * punch, 1.2 * noise(t * 9.0, 44 + side));
            flight.limbs[2 + usize::from(side)] = Vec3::new(
                lerp(free, x, -0.3 + 0.22 * i + shiver * 0.8 * beat),
                0.0,
                lerp(free, s * (0.1 + 0.07 * slow), s * 0.2),
            );
        }
        let shake = 0.06 * rush + 0.05 * free;
        flight.limbs[4] = Vec3::new(
            lerp(free, 0.12 * noise(t * 5.0, 50) - 0.25 * rush, -0.2) + shake * noise(t * 31.0, 51),
            shake * noise(t * 27.0, 52) + 0.25 * (1.0 - free) * noise(t * 2.2, 53),
            0.08 * noise(t * 19.0, 54),
        );
        let bent = 1.0 - free;
        flight.elbow = -(18.0 + 22.0 * noise(t * 3.7, 55).max(0.0)) * bent;
        flight.knee = (30.0 + 25.0 * noise(t * 3.3, 56)) * bent;
        flight.spine = (20.0 * rush + 26.0 * punch.min(1.0)) * bent;
        flight.emotion = if t >= b.scream { "scream" } else if t >= b.glow { "fear" } else { "shock" };
        flight.shown = t >= b.hit && t < b.burst && t < b.vanish;
        self.parts = flight.parts();
    }

    fn place_camera(&mut self, t: f32) {
        let (c, b) = (&self.course, self.course.beats);
        let behind = c.travel(t);
        let center = self.flight.center;
        let standing = Vec3::Z * (-behind + 0.8 - 1.1 * smooth(t / b.pass));
        let watch = smooth((t - b.hit - 0.06) / (b.pass - b.hit));
        let seen = (self.blast - Vec3::Z * behind).lerp(center, watch);
        let target = Vec3::new(seen.x * 0.6, seen.y * 0.6, seen.z.min(standing.z - 9.0));
        let first = Pose::look_at(standing, target, 58.0 - 8.0 * kick(t - b.hit, 0.1));
        let (around, above) = (c.key(t, AROUND) * DEG, c.key(t, ABOVE) * DEG);
        let away = c.key(t, AWAY) + 1.5 * kick(t - b.boost, 0.13) + 2.6 * kick(t - b.warp, 0.14) + 1.2 * kick(t - b.burst, 0.1);
        let close = smooth((t - b.glow + 0.1) / 0.5) * (1.0 - smooth((t - b.burst) / 0.5));
        let head = self.parts[HEAD].transform_point3(Vec3::Y * -0.25);
        let focus = (center + Vec3::Y * 0.1).lerp(head, close);
        let round = Vec3::new(mth::sin(around) * mth::cos(above), mth::sin(above), -mth::cos(around) * mth::cos(above));
        let mut spot = standing.lerp(focus + round * away, smoother((t - b.pass) / 0.42));
        let wide = c.key(t, WIDE) + 7.0 * kick(t - b.boost, 0.12) + 9.0 * kick(t - b.warp, 0.12);
        let second = Pose::look_at(spot, focus, wide);
        let whip = smoother((t - b.pass + 0.07) / 0.3);
        let mut yaw = first.yaw + (second.yaw - first.yaw).rem_euclid(360.0) * whip;
        let mut pitch = lerp(whip, first.pitch, second.pitch);
        let mut roll = c.key(t, ROLL) * whip - 26.0 * mth::sin(whip * PI);
        let jolt = if self.ban { 1.0 } else { 0.55 } * decay(t - b.hit, 3.2)
            + 0.8 * decay((t - b.pass).abs(), 9.0)
            + 0.7 * decay(t - b.boost, 5.0)
            + 0.95 * decay(t - b.warp, 4.0)
            + decay(t - b.burst, 3.0);
        let strain = 0.16 * c.warp(t) + if t < b.burst { 0.34 * c.cracks(t) } else { 0.0 };
        let hard = (jolt * jolt + strain * (1.0 - c.afterwards(t))).min(1.0);
        let near = 0.3 + 0.7 * clamp01(away / 4.0);
        let (slow, quick) = (t * 1.3, t * 24.0);
        yaw += noise(slow, 1) * 0.8 + noise(quick, 4) * hard * 3.6 * near;
        pitch += noise(slow, 2) * 0.8 + noise(quick, 5) * hard * 3.6 * near;
        roll += noise(slow, 3) * 0.8 + noise(quick, 6) * hard * 3.4;
        spot += Vec3::new(noise(quick, 7), noise(quick, 8), noise(quick, 9)) * (hard * 0.13 * near);
        let fov = lerp(whip, first.fov, second.fov).clamp(20.0, 118.0);
        self.camera.snap_to(Pose { pos: spot, yaw, pitch, fov });
        self.camera.roll = roll;
    }

    /// What covers the picture, and what glows over that.
    pub fn draw(&mut self, rig: &Rig) -> [Vec<Vertex>; 2] {
        let (mut solid, mut glow) = (Vec::new(), Vec::new());
        let b = self.course.beats;
        let eye = self.camera.pose().pos;
        self.draw_planet(eye, &mut solid, &mut glow);
        self.draw_stars(eye, &mut glow);
        if self.ban && self.time < b.burst {
            self.draw_wind(eye, &mut glow);
        }
        if self.flight.shown && self.time >= b.glow {
            self.draw_face_light(rig, &mut glow);
        }
        if self.time >= b.scream {
            self.draw_body(eye, &mut solid, &mut glow);
        }
        if self.time > b.vanish {
            self.draw_glint(&mut glow);
        }
        [solid, glow]
    }

    fn draw_planet(&mut self, eye: Vec3, solid: &mut Vec<Vertex>, glow: &mut Vec<Vertex>) {
        let (t, b) = (self.time, self.course.beats);
        let since = t - b.hit;
        let behind = self.course.travel(t);
        if -self.away - behind - eye.z < -850.0 {
            return;
        }
        let tremble = match (self.ban, since < 0.0) {
            (false, _) => 0.0,
            (true, true) => 0.22 * clamp01(t / b.hit),
            (true, false) => 0.8 * decay(since, 4.0),
        };
        let recoil = if self.ban { 2.2 } else { 0.8 } * (1.0 - decay(since.max(0.0), 5.0));
        self.planet.at = Vec3::new(noise(t * 60.0, 60) * tremble, noise(t * 67.0, 61) * tremble, -self.away - behind - recoil);
        self.planet.lift = if self.ban && since >= 0.0 { 0.42 * decay(since, 3.0) } else { 0.0 };
        let start = solid.len();
        self.planet.draw(eye, Vec3::new(60.0, 70.0, 40.0 - behind), solid, glow);
        let blast = self.blast - Vec3::Z * behind;
        if !self.ban {
            self.draw_mouth(since, solid);
            let [deep, wide] = self.course.squash(t);
            let shape = Vec3::new(wide, wide, deep);
            for v in &mut solid[start..] {
                v.pos = (self.planet.at + (Vec3::from(v.pos) - self.planet.at) * shape).to_array();
            }
            return self.draw_spit(since, blast, eye, solid);
        }
        if since < 0.0 {
            let k = clamp01(1.0 + since / 0.3).powi(2);
            return spark(blast + Vec3::Z * 0.2, 0.4 + 1.6 * k, k, [1.0, 0.75, 0.4], glow);
        }
        if since <= 2.2 {
            self.draw_blast(since, blast, eye, solid, glow);
        }
        if t < b.boost + 0.2 {
            self.draw_burning(since, eye, glow);
        }
    }

    fn draw_blast(&self, since: f32, blast: Vec3, eye: Vec3, solid: &mut Vec<Vertex>, glow: &mut Vec<Vertex>) {
        let ball = 7.0 * (1.0 - decay(since, 9.0));
        for i in 0..4 {
            let i = i as f32;
            spark(blast + Vec3::Z * 0.5 * i, ball * (1.0 - 0.2 * i), decay(since, 3.6), [1.0, 0.55 + 0.12 * i, 0.2 + 0.18 * i], glow);
        }
        let wide = 34.0 * (1.0 - decay(since, 2.6));
        let light = decay(since, 2.4);
        for i in 0..96 {
            let a = i as f32 * TAU / 96.0;
            let w = wide * (1.0 + 0.03 * mth::sin(i as f32 * 12.9));
            let at = blast + Vec3::new(mth::cos(a) * w, mth::sin(a) * w, 1.0 + 2.0 * since);
            cube(at, 0.28 + 0.5 * light, Quat::from_rotation_z(a), [1.0, 0.85, 0.6], light, true, glow);
        }
        let run = since * (1.0 - 0.12 * since);
        let hot = decay(since, 2.2);
        for d in &self.debris {
            let at = blast + Vec3::new(d.from[0], d.from[1], 0.0) + d.speed * run;
            if at.distance_squared(eye) < 1.4 {
                continue;
            }
            let half = d.half * clamp01((2.2 - since) * 2.0);
            cube(at, half, d.turn(since), d.color, 1.0, false, solid);
            if d.burns {
                cube(at, half * 1.12, d.turn(since), [1.0, 0.35 + 0.4 * hot, 0.12 * hot], hot, true, glow);
                let long = (0.09 * d.speed.z + 2.0 * hot).min(5.0);
                let from = at - Vec3::Z * half;
                let to = from - Vec3::new(d.speed.x * 0.05, d.speed.y * 0.05, long);
                beam([from, to], [half * 0.6, 0.0], [1.0, 0.5, 0.15], [0.7 * hot, 0.0], glow);
            }
        }
    }

    /// The fire that trails the player.
    fn draw_burning(&self, since: f32, eye: Vec3, glow: &mut Vec<Vertex>) {
        let burn = decay(since, 1.9);
        for i in 0..70u8 {
            let i = f32::from(i);
            let (u, v) = ((i * 0.618034) % 1.0, (i * 0.754878) % 1.0);
            let back = u * u * (3.0 + 8.0 * burn);
            let a = v * TAU;
            let out = 0.12 + 0.28 * v + 0.16 * back * noise(self.time * 9.0 + i, 70);
            let center = self.flight.center;
            let at = Vec3::new(center.x + mth::cos(a) * out, center.y + mth::sin(a) * out, -back);
            if at.distance_squared(eye) >= 0.3 {
                let turn = xyz(i + self.time * 5.0, i * 2.0);
                cube(at, 0.07 * (1.0 - 0.7 * u), turn, [1.0, 0.75 - 0.45 * u, 0.35 * (1.0 - u)], burn * (1.0 - u), true, glow);
            }
        }
    }

    /// The hole the planet spits out of.
    fn draw_mouth(&self, since: f32, solid: &mut Vec<Vertex>) {
        let open = if since < 0.0 { 0.25 * smooth((since + 0.2) / 0.15) } else { (0.25 * decay(since, 12.0)).max(kick(since + 0.02, 0.09)) };
        if open <= 0.01 || since >= 0.6 {
            return;
        }
        let out = self.turn * Vec3::Z;
        let face = self.planet.at + out * (self.side * 0.5);
        let half = 1.35 * open;
        let lip = half * 1.28;
        let rim = color(self.planet.ground()[1]).map(|c| c * 255.0 / 400.0);
        cube(face - out * (lip - 0.14), lip, self.turn, rim, 1.0, false, solid);
        let start = solid.len();
        cube(face - out * (half - 0.17), half, self.turn, [1.0; 3], 1.0, true, solid);
        for v in &mut solid[start..] {
            v.color = [23, 13, 18, 255];
        }
    }

    fn draw_spit(&self, since: f32, blast: Vec3, eye: Vec3, solid: &mut Vec<Vertex>) {
        if !(0.0..=1.5).contains(&since) {
            return;
        }
        let run = 0.42 * (1.0 - (-since * 2.6).exp());
        for d in &self.debris[..130] {
            let at = blast + Vec3::new(d.from[0], d.from[1], 0.0) * 0.4 + d.speed * run * Vec3::new(0.6, 0.6, 0.7);
            if at.distance_squared(eye) >= 1.0 {
                cube(at, (d.half * 0.5).min(0.2) * clamp01((1.5 - since) * 1.6), d.turn(since), d.color, 1.0, false, solid);
            }
        }
    }

    fn draw_stars(&self, eye: Vec3, glow: &mut Vec<Vertex>) {
        let (t, c) = (self.time, &self.course);
        let come = smooth((t - c.beats.pass + 0.12) / 0.3);
        if come <= 0.0 {
            return;
        }
        let offset = c.flow(t);
        let streak = 0.15 * if self.ban { c.flow_speed(t) } else { 13.0 };
        let warp = c.warp(t);
        for star in &self.stars {
            let at = star.at.with_z((star.at.z - offset).rem_euclid(TUBE) - TUBE / 2.0);
            let lane = (at.x - eye.x).hypot(at.y - eye.y);
            if lane < 1.3 {
                continue;
            }
            let ends = clamp01((TUBE / 2.0 - at.z.abs()) / 25.0);
            let light = star.light * come * ends * ((lane - 1.3) * 0.6).min(1.0) * (0.8 - 0.25 * warp);
            let tint = star.tint;
            let color = match tint {
                _ if tint > 0.93 => [1.0, 0.78, 0.55],
                _ if tint > 0.82 => [0.8, 0.6, 1.0],
                _ => [0.55 + 0.45 * tint, 0.78 + 0.2 * tint, 1.0],
            };
            let half = star.half * (1.0 - 0.25 * warp);
            if streak < half * 3.0 {
                cube(at, half, Quat::IDENTITY, color, light, true, glow);
            } else {
                let to = at + Vec3::Z * (streak * (0.7 + 0.6 * tint));
                beam([at, to], [half, half * 0.35], color, [light, light * 0.06], glow);
            }
        }
    }

    fn draw_wind(&self, eye: Vec3, glow: &mut Vec<Vertex>) {
        let (t, c) = (self.time, &self.course);
        let power = 0.35 * smooth((t - c.beats.pass) / 0.5) + 0.35 * smooth((t - c.beats.boost) / 0.2) + 0.3 * c.warp(t);
        if power <= 0.01 {
            return;
        }
        let strain = c.eyes(t);
        for w in self.wind.iter().filter(|w| w.from <= power) {
            let u = (t / w.seconds + w.phase) % 1.0;
            let wrap = w.away * (0.35 + 0.65 * smooth(u * 4.0));
            let center = self.flight.center;
            let at = Vec3::new(
                center.x + mth::cos(w.angle) * wrap,
                center.y + 1.15 * mth::sin(w.angle) * wrap,
                0.1 - 7.5 * u * u - 0.8 * u,
            );
            let aside = (at.x - eye.x).hypot(at.y - eye.y);
            if aside * aside < 0.2 {
                continue;
            }
            let lane = smooth((aside - 0.4) / 1.1);
            let light = power * mth::sin(u * PI) * (0.55 - 0.3 * strain) * lane;
            let to = at + Vec3::Z * (0.15 + 1.5 * u * power);
            beam([at, to], [w.half * (0.4 + 0.6 * lane), w.half * 0.2], [0.65, 0.85, 1.0], [light, 0.0], glow);
        }
        let trail = power * 0.5 * (1.0 - 0.5 * strain);
        for (i, part) in self.parts.iter().enumerate().skip(2) {
            let tip = part.transform_point3(Vec3::Y * if i < 4 { 10.0 } else { 12.0 } / 16.0);
            beam([tip, tip - Vec3::Z * (1.0 + 3.2 * power)], [0.03 - 0.014 * strain, 0.0], [0.6, 0.8, 1.0], [trail, 0.0], glow);
        }
    }

    /// Light out of the eyes and the mouth.
    fn draw_face_light(&self, rig: &Rig, glow: &mut Vec<Vertex>) {
        let (t, head) = (self.time, &self.parts[HEAD]);
        let eyes = self.course.eyes(t) * (0.92 + 0.08 * mth::sin(t * 47.0));
        let mouth = self.course.mouth(t);
        let place = |part: usize| {
            let zone = rig.zones[part];
            let [x, y, w, h] = [zone.x, zone.y, zone.w, zone.h].map(|v| v as f32);
            [x - 4.0, y - 8.0, x - 4.0 + w, y - 8.0 + h]
        };
        for eye in [rig::LEFT_EYE, rig::RIGHT_EYE] {
            opening(head, place(eye), eyes, 11.0 * eyes * eyes, glow);
        }
        if mouth > 0.01 {
            let [x0, y0, x1, y1] = place(rig::MOUTH);
            let middle = (x0 + x1) * 0.5;
            let w = ((x1 - x0) * 0.5 + 0.4).min(2.0) * (0.55 + 0.45 * mouth);
            let down = (y0 + (y1 - y0).max(1.9)).min(-0.15);
            opening(head, [middle - w, y0, middle + w, lerp(mouth, y0 + 0.1, down)], (mouth * 1.4).min(1.0), 16.0 * mouth, glow);
        }
    }

    /// The cracks of light over the body, and its pixels as they are blown away.
    fn draw_body(&self, eye: Vec3, solid: &mut Vec<Vertex>, glow: &mut Vec<Vertex>) {
        let crack = self.course.cracks(self.time);
        let since = self.time - self.course.beats.burst;
        let turns = self.parts.map(|part| part.to_scale_rotation_translation().1);
        for v in self.voxels.iter().flatten() {
            let at = self.parts[v.part].transform_point3(v.at / 16.0);
            let turn = turns[v.part];
            if since < 0.0 {
                let lit = clamp01((crack * 1.1 - v.crack) * 6.0);
                if lit > 0.0 {
                    cube(at, VOXEL * 1.2, turn, [0.9, 0.96, 1.0], lit * 0.75, true, glow);
                }
                continue;
            }
            let loose = since - v.order;
            if loose <= 0.0 {
                let hot = clamp01(1.0 + loose * 3.2);
                let white = 0.35 + 0.65 * hot;
                cube(at, VOXEL, turn, v.color.map(|c| lerp(white, c, 1.0)), 1.0, false, solid);
                cube(at, VOXEL * 1.1, turn, [0.9, 0.96, 1.0], 0.25 + 0.65 * hot, true, glow);
            } else {
                self.draw_dust(v, at, turn, loose, eye, glow);
            }
        }
    }

    fn draw_dust(&self, v: &Voxel, from: Vec3, turn: Quat, loose: f32, eye: Vec3, glow: &mut Vec<Vertex>) {
        let drag = loose.min(0.55) + 0.18 * (loose - 0.55).max(0.0);
        let fade = 1.0 - smooth((loose - 0.35) / 0.95);
        if fade <= 0.01 {
            return;
        }
        for k in 0..3u8 {
            let i = f32::from(k);
            let wild = 1.0 + 0.55 * i;
            let phase = v.spin + i * 2.1;
            let out = v.push * wild * (1.0 - (-loose * 3.5).exp());
            let at = from
                + Vec3::new(
                    v.way[0] * out + 0.22 * loose * noise(self.time * 3.5 + phase, 80),
                    v.way[1] * out + 0.22 * loose * noise(self.time * 3.1 + phase, 81),
                    -wild * (1.3 * drag + 9.0 * drag * drag) * (0.85 + 0.18 * mth::sin(phase * 3.0)),
                );
            if at.distance_squared(eye) < 0.12 {
                continue;
            }
            let half = VOXEL * if k == 0 { 0.95 } else { 0.5 } * (0.35 + 0.65 * fade);
            let spin = loose * (4.0 + phase);
            cube(at, half, turn * xyz(spin, spin * 0.7), [0.92, 0.97, 1.0], fade * if k == 0 { 0.95 } else { 0.7 }, true, glow);
            if k == 0 {
                beam([at, at + Vec3::Z * (0.5 * drag * fade)], [half * 0.5, 0.0], [0.75, 0.9, 1.0], [0.4 * fade, 0.0], glow);
            }
        }
    }

    /// The star the player ends as, far away.
    fn draw_glint(&self, glow: &mut Vec<Vertex>) {
        let light = kick(self.time - self.course.beats.vanish - 0.05, 0.1);
        spark(Vec3::ZERO, 1.1 * light, light.min(1.0), [0.9, 0.97, 1.0], glow);
        for i in 0..4 {
            let a = i as f32 * PI / 2.0;
            let r = 17.0 * light * if i % 2 == 0 { 1.5 } else { 0.6 };
            beam([Vec3::ZERO, Vec3::new(mth::cos(a) * r, mth::sin(a) * r, 0.0)], [0.3 * light, 0.0], [0.8, 0.92, 1.0], [light, 0.0], glow);
        }
    }
}

impl Debris {
    fn turn(&self, since: f32) -> Quat {
        xyz(self.spin[0] * since, self.spin[1] * since)
    }
}

fn xyz(x: f32, y: f32) -> Quat {
    Quat::from_euler(EulerRot::XYZ, x, y, 0.0)
}

fn color(rgb: u32) -> [f32; 3] {
    [rgb >> 16, rgb >> 8, rgb].map(|c| (c & 255) as f32 / 255.0)
}

fn star(random: &mut Random) -> Star {
    let radius = 2.4 + 62.0 * random.float().powf(1.45);
    let angle = random.float() * TAU;
    let at = Vec3::new(mth::cos(angle) * radius, mth::sin(angle) * radius, random.float() * TUBE);
    let half = (0.011 + 0.0021 * radius) * (0.6 + random.float() * 0.8);
    Star { at, half, tint: random.float(), light: 0.35 + 0.65 * random.float() }
}

fn debris(random: &mut Random, dirt: &[[f32; 3]; 6]) -> Debris {
    let angle = random.float() * TAU;
    let open = random.float().sqrt() * 0.95;
    let speed = 9.0 + 44.0 * random.float() * (1.1 - open);
    Debris {
        speed: Vec3::new(mth::cos(angle) * open, mth::sin(angle) * open, 1.0) * speed,
        half: 0.07 + 0.55 * random.float().powi(3),
        color: dirt[random.int(dirt.len() as i32) as usize],
        burns: random.float() < 0.45,
        spin: [random.float() * 9.0 - 4.5, random.float() * 9.0 - 4.5],
        from: [(random.float() - 0.5) * 3.0, (random.float() - 0.5) * 3.0],
    }
}

fn wind(random: &mut Random) -> Wind {
    Wind {
        angle: random.float() * TAU,
        away: 0.3 + 0.75 * random.float() * random.float(),
        phase: random.float(),
        seconds: 0.22 + 0.2 * random.float(),
        half: 0.008 + 0.012 * random.float(),
        from: random.float(),
    }
}

/// Where the camera hears `spot`: to the right, up, and along its view.
fn heard(ears: Pose, spot: Vec3) -> [f32; 3] {
    let d = spot - ears.pos;
    let (sin, cos) = (ears.yaw * DEG).sin_cos();
    let (right, ahead) = (-d.x * cos - d.z * sin, d.z * cos - d.x * sin);
    let (sin, cos) = (ears.pitch * DEG).sin_cos();
    [right, d.y * cos + ahead * sin, ahead * cos - d.y * sin]
}

/// Where someone who looks along `way` from the middle sees the planet's surface.
fn surface(way: Vec3, side: f32, away: f32, turn: Quat) -> Vec3 {
    let back = turn.conjugate();
    let (o, d) = (back * Vec3::Z * away, back * way);
    let h = side * 0.5;
    let enter = (0..3)
        .filter(|&i| d[i].abs() > 1.0e-5)
        .map(|i| ((-h - o[i]) / d[i]).min((h - o[i]) / d[i]))
        .fold(0.0, f32::max);
    way * enter
}

fn vertex(at: Vec3, color: [f32; 3], light: f32) -> Vertex {
    let [r, g, b] = color.map(|c| (c * light * 255.0).round().clamp(0.0, 255.0) as u8);
    Vertex { pos: at.to_array(), color: [r, g, b, 255], uv: [0.5; 2], light: [240; 2], normal: [0, 127, 0, 0] }
}

fn spark(at: Vec3, half: f32, light: f32, color: [f32; 3], glow: &mut Vec<Vertex>) {
    for i in 0..2 {
        let i = i as f32;
        cube(at, half, Quat::from_euler(EulerRot::XYZ, 0.6 + i * 0.8, 0.5 + i, i * 0.4), color, light * 0.6, true, glow);
    }
}

/// A four-sided ray, so thick and so bright at each end.
fn beam([from, to]: [Vec3; 2], half: [f32; 2], color: [f32; 3], light: [f32; 2], glow: &mut Vec<Vertex>) {
    let Some(way) = (to - from).try_normalize().filter(|_| from.distance_squared(to) >= 1.0e-8) else { return };
    let across = if way.z.abs() > 0.9 { Vec3::new(way.z, 0.0, -way.x) } else { Vec3::new(-way.y, way.x, 0.0) }.normalize();
    let up = way.cross(across);
    let corners = [across + up, up - across, -across - up, across - up];
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        glow.extend([
            vertex(from + a * half[0], color, light[0]),
            vertex(from + b * half[0], color, light[0]),
            vertex(to + b * half[1], color, light[1]),
            vertex(to + a * half[1], color, light[1]),
        ]);
    }
}

/// Four walls from one rectangle to another before the face, in the head's pixels.
fn walls(head: &Mat4, near: ([f32; 4], f32), far: ([f32; 4], f32), color: [f32; 3], light: [f32; 2], glow: &mut Vec<Vertex>) {
    let corners = |([x0, y0, x1, y1], z): ([f32; 4], f32)| {
        [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(|[x, y]| head.transform_point3(Vec3::new(x, y, z) / 16.0))
    };
    let (a, c) = (corners(near), corners(far));
    for i in 0..4 {
        let j = (i + 1) % 4;
        glow.extend([vertex(a[i], color, light[0]), vertex(c[i], color, light[1]), vertex(c[j], color, light[1]), vertex(a[j], color, light[0])]);
    }
    if light[1] > 0.0 {
        glow.extend(c.iter().rev().map(|&at| vertex(at, color, light[1])));
    }
}

fn opening(head: &Mat4, at: [f32; 4], light: f32, shaft: f32, glow: &mut Vec<Vertex>) {
    let wider = |by: f32| [at[0] - by, at[1] - by, at[2] + by, at[3] + by];
    walls(head, (at, -4.12), (at, -4.2), [1.0; 3], [light; 2], glow);
    walls(head, (wider(0.45), -4.1), (wider(0.45), -4.16), [0.75, 0.9, 1.0], [0.32 * light; 2], glow);
    if shaft > 0.5 {
        walls(head, (at, -4.2), (wider(shaft * 0.16), -4.2 - shaft), [0.8, 0.92, 1.0], [0.3 * light, 0.0], glow);
    }
}

/// Every pixel of the skin's outside as a cube on its part.
fn cut_up(skin: Option<&[u8]>, slim: bool) -> Vec<Voxel> {
    let mut random = Random::new(5);
    let (arm, right) = if slim { (3, -2) } else { (4, -3) };
    let boxes = [
        ([-4, -8, -4], [8, 8, 8], [0, 0], [32, 0]),
        ([-4, 0, -2], [8, 12, 4], [16, 16], [16, 32]),
        ([right, -2, -2], [arm, 12, 4], [40, 16], [40, 32]),
        ([-1, -2, -2], [arm, 12, 4], [32, 48], [48, 48]),
        ([-2, 0, -2], [4, 12, 4], [0, 16], [0, 32]),
        ([-2, 0, -2], [4, 12, 4], [16, 48], [0, 48]),
    ];
    let mut out = Vec::with_capacity(1300);
    for (part, (from, size @ [w, h, d], base, layer)) in boxes.into_iter().enumerate() {
        for i in 0..w {
            for j in 0..h {
                for k in 0..d {
                    let Some([u, v]) = pixel([i, j, k], size) else { continue };
                    let texel = |[x, y]: [i32; 2]| skin.and_then(|s| s.get(((y + v) * 64 + x + u) as usize * 4..)?.first_chunk::<4>().copied());
                    let [r, g, b, _] = texel(layer).filter(|c| c[3] > 127).or_else(|| texel(base)).unwrap_or([176, 184, 200, 255]);
                    let down = (j as f32 + 0.5) / h as f32;
                    let order = match part {
                        0 => 0.62 + 0.2 * down,
                        1 => 0.36 + 0.22 * (1.0 - down),
                        _ => 0.34 * (1.0 - down),
                    };
                    let angle = random.float() * TAU;
                    let order = (order + (random.float() - 0.5) * 0.16).max(0.0);
                    let crack = if part == 0 && k == 0 { 0.3 + 1.9 * random.float() } else { 0.06 + 1.1 * random.float() };
                    out.push(Voxel {
                        part,
                        at: Vec3::from([from[0] + i, from[1] + j, from[2] + k].map(|v| v as f32 + 0.5)),
                        color: [r, g, b].map(|c| f32::from(c) / 255.0),
                        order,
                        crack,
                        way: [mth::cos(angle), mth::sin(angle)],
                        push: 0.2 + random.float() * random.float(),
                        spin: random.float() * 6.0,
                    });
                }
            }
        }
    }
    out
}

/// Where a cube of a box is on the box's texture; nothing inside it.
fn pixel([i, j, k]: [i32; 3], [w, h, d]: [i32; 3]) -> Option<[i32; 2]> {
    Some(match () {
        _ if k == 0 => [d + i, d + j],
        _ if k == d - 1 => [2 * d + w + (w - 1 - i), d + j],
        _ if i == 0 => [d - 1 - k, d + j],
        _ if i == w - 1 => [d + w + k, d + j],
        _ if j == 0 => [d + i, d - 1 - k],
        _ if j == h - 1 => [d + w + i, d - 1 - k],
        _ => return None,
    })
}
