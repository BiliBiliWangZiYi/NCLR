// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The player's worlds as planets round a sun, or their servers as planets of many stars, far under
//! the scene: the fall through the broken floor, the flights among them, the dive into one and the
//! way back up.
use super::{
    fnr_dreams_camera::{Camera, Pose},
    fnr_dreams_debris::{Debris, Tile},
    fnr_dreams_fx::{Vertex, View},
    fnr_dreams_layout::Layout,
    fnr_dreams_mth::{self as mth, lerp, smooth},
    fnr_dreams_particles::{DISSOLVE, Emitter, FLARES, HARDCORE, Particles, SPARKLE, STREAM, WIND},
    fnr_dreams_planet::{Planet, java_hash},
    fnr_dreams_player::Player,
    fnr_dreams_space::{Star, beside, stars},
};
use glam::Vec3;
use mod_dreamsmenu::worlds::paging;
use std::{collections::HashMap, f32::consts::PI};

const CRACK: f32 = 0.5;
const FALL: f32 = 3.6;
const RISE: f32 = 3.2;
const LAUNCH: f32 = 1.6;
/// How far into the dive the player comes apart.
const DISSOLVE_AT: f32 = 0.62;
/// How long the planets of another page take to come.
const FLIGHT: f32 = 0.6;
/// A flight to another page asked for before the last one ended goes this much faster.
const HURRY: f32 = 2.4;
/// How near and how far the wheel brings the servers' stars.
const ZOOMS: [f32; 2] = [0.3, 1.6];
/// How far from a star the mouse is still on it.
const NEAR_STAR: f32 = 1.4;

/// Names of what glows; the planets' own come after them.
const WIND_NAME: u32 = 1;
const STREAM_NAME: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Falling,
    Overview,
    Focus,
    /// Diving into a world.
    Launch,
    /// In it while it loads.
    Loading,
    Rising,
    /// Back in the scene.
    Done,
}

/// What a world's planet is made from.
pub struct Look {
    pub seed: i64,
    pub days: i64,
    pub hardcore: bool,
}

/// What a server's star is made from.
#[derive(Clone, PartialEq, Eq)]
pub struct Far {
    /// Tells it from the others.
    pub key: String,
    pub address: String,
    pub lan: bool,
}

/// What there is to see.
#[derive(Clone, Copy)]
pub enum Sky<'a> {
    /// And the planet that makes a new one after them.
    Worlds(&'a [Look]),
    /// And the one that adds one, and the wormhole to any other.
    Servers(&'a [Far]),
}

struct Body {
    planet: Planet,
    place: Place,
    angle: f32,
    glow: Option<u32>,
}

enum Place {
    /// So far from the sun.
    Round(f32),
    /// In an upper corner of the picture, so far to the right.
    Corner(f32),
    /// Round a star of its own.
    System(System),
}

struct System {
    key: String,
    star: Planet,
    flare: u32,
    /// Where the star is, seen from the middle of them all.
    angle: f32,
    reach: f32,
}

impl System {
    fn at(&self, center: Vec3) -> Vec3 {
        let (sin, cos) = (mth::sin(self.angle), mth::cos(self.angle));
        center + Vec3::new(cos * self.reach, mth::sin(self.angle * 1.7) * 0.6, sin * self.reach * 0.8)
    }
    /// How far from the star its planet goes round.
    fn round(planet: &Planet) -> f32 {
        1.6 + planet.radius()
    }
}

impl Body {
    /// What the camera looks at, and how big that is.
    fn subject(&self) -> (Vec3, f32) {
        match &self.place {
            Place::System(system) => (system.star.at, System::round(&self.planet) + self.planet.radius()),
            _ => (self.planet.at, self.planet.radius()),
        }
    }
}

struct Flight {
    time: f32,
    /// 1 to the pages after, -1 to those before.
    side: f32,
    gone: Vec<(Planet, Vec3)>,
}

pub struct Orbit {
    pub player: Player,
    phase: Phase,
    phase_time: f32,
    time: f32,
    camera: Camera,
    pose: Pose,
    /// Where the camera was as the way down or up began.
    start: Pose,
    home: Vec3,
    center: Vec3,
    feet: Vec3,
    rise_from: Vec3,
    /// How long the way up takes, and how much of the way down it goes back.
    rise_time: f32,
    depth: f32,
    overview: Pose,
    /// How much of the way to `overview` the camera is off, and is to be.
    zoom: [f32; 2],
    shake: f32,
    stars: Vec<Star>,
    sun: Option<Planet>,
    bodies: Vec<Body>,
    flight: Option<Flight>,
    hurry: f32,
    next_name: u32,
    pub hovered: Option<usize>,
    pub focused: Option<usize>,
    pub over_focused: bool,
    /// How far beside the middle the planet it is close to goes, in its own sizes.
    pub aside: f32,
    dive: f32,
    dissolved: bool,
    particles: Particles,
    debris: Debris,
    tiles: Vec<Tile>,
    broken: bool,
}

impl Orbit {
    /// `falls`: through the floor from `pose`, or else it is there at once.
    pub fn new(room: &Layout, pose: Pose, sky: Sky<'_>, tiles: Vec<Tile>, falls: bool) -> Self {
        let home = Vec3::from(room.player_pos);
        let center = home + Vec3::new(-3.0, -46.0, -12.0);
        let mut camera = Camera::new(pose);
        camera.far = 400.0;
        let mut particles = Particles::new();
        let (sun, flare) = &FLARES[0];
        let sun = matches!(sky, Sky::Worlds(_)).then(|| {
            particles.spawn(Emitter::new(flare, center));
            Planet::sun("sun0WORLDS", center, 2.2, *sun)
        });
        let mut orbit = Self {
            player: Player::new(home, pose.pos, false),
            phase: Phase::Falling,
            phase_time: 0.0,
            time: 0.0,
            camera,
            pose,
            start: pose,
            home,
            center,
            feet: home,
            rise_from: home,
            rise_time: RISE,
            depth: 1.0,
            overview: pose,
            zoom: [1.0; 2],
            shake: 0.0,
            stars: stars(center),
            sun,
            bodies: Vec::new(),
            flight: None,
            hurry: 1.0,
            next_name: STREAM_NAME + 1,
            hovered: None,
            focused: None,
            over_focused: false,
            aside: 1.1,
            dive: 0.0,
            dissolved: false,
            particles,
            debris: Debris::new(),
            tiles,
            broken: false,
        };
        orbit.set(sky, None);
        if !falls {
            orbit.break_floor(false);
            (0..40).for_each(|_| orbit.debris.update(0.05));
            orbit.feet = orbit.overview_feet();
            orbit.pose = orbit.over();
            orbit.enter(Phase::Overview);
        }
        orbit
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn pose(&self) -> Pose {
        self.camera.pose()
    }

    pub fn feet(&self) -> Vec3 {
        self.feet
    }

    /// Whether the scene above can be seen.
    pub fn sees_room(&self) -> bool {
        matches!(self.phase, Phase::Falling | Phase::Rising | Phase::Done)
    }

    /// Whether the floor is in pieces.
    pub fn is_broken(&self) -> bool {
        self.broken
    }

    /// How far into a world the player is, from 0 to 1.
    pub fn dive(&self) -> f32 {
        self.dive
    }

    pub fn is_launched(&self) -> bool {
        self.phase == Phase::Launch && self.phase_time >= LAUNCH
    }

    /// Whether the planets are on their way to their places.
    pub fn is_flying(&self) -> bool {
        self.flight.is_some()
    }

    pub fn phase_time(&self) -> f32 {
        self.phase_time
    }

    /// How dark space is round the camera.
    pub fn away(&self) -> f32 {
        ((-self.camera.pose().pos.y - 1.5) / 10.0).clamp(0.0, 1.0)
    }

    /// How far off the scene sounds.
    pub fn sound_distance(&self) -> f32 {
        match self.phase {
            Phase::Falling => smooth((self.phase_time - CRACK) / (FALL - CRACK)),
            Phase::Rising => (1.0 - smooth((self.phase_time / self.rise_time - 0.1) / 0.8)) * self.depth,
            Phase::Done => 0.0,
            _ => 1.0,
        }
    }

    fn enter(&mut self, phase: Phase) {
        if matches!(phase, Phase::Overview | Phase::Focus | Phase::Rising) {
            self.dissolved = false;
            self.particles.stop(STREAM_NAME);
        }
        (self.phase, self.phase_time) = (phase, 0.0);
    }

    /// Takes these in place of those there. `side`: they fly in as another page does.
    pub fn set(&mut self, sky: Sky<'_>, side: Option<f32>) {
        for name in self.bodies.iter().filter_map(|b| b.glow) {
            self.particles.stop(name);
        }
        self.hurry = if self.flight.is_some() { HURRY } else { 1.0 };
        let mut old = std::mem::take(&mut self.bodies);
        self.flight = side.map(|side| Flight {
            time: 0.0,
            side,
            gone: old.extract_if(.., |b| matches!(b.place, Place::Round(_))).map(|b| (b.planet.at, b.planet)).map(|(at, p)| (p, at)).collect(),
        });
        let most = match sky {
            Sky::Worlds(looks) => self.set_worlds(looks, side.is_some()),
            Sky::Servers(servers) => self.set_servers(servers, old),
        };
        let eye = self.center + Vec3::new(0.25, 0.8, 1.0).normalize() * (most * 1.3 + 4.5);
        self.overview = Pose::look_at(eye, self.target(), 50.0);
        (self.hovered, self.focused, self.over_focused) = (None, None, false);
        if matches!(self.phase, Phase::Focus | Phase::Launch | Phase::Loading) {
            self.enter(Phase::Overview);
        }
        self.place(0.0);
    }

    /// How far from the middle they go.
    fn set_worlds(&mut self, looks: &[Look], flies: bool) -> f32 {
        let mut reach = 3.4;
        let mut most: f32 = 6.0;
        for (i, look) in looks.iter().enumerate() {
            let mut planet = Planet::new(self.center, 0.9 + paging::size(look.days) * 1.5, look.seed);
            planet.formed = if flies { 0.0 } else { 1.0 };
            reach += 1.3 + planet.radius() * 0.6;
            most = reach + planet.radius();
            let glow = look.hardcore.then(|| self.glow(Emitter::new(&HARDCORE, self.center)));
            self.bodies.push(Body { planet, place: Place::Round(reach), angle: i as f32 * 2.39996 + 0.7, glow });
        }
        self.add_plus();
        most
    }

    /// Those that were there before go on from where they are.
    fn set_servers(&mut self, servers: &[Far], old: Vec<Body>) -> f32 {
        let old: Vec<_> = old.into_iter().filter_map(|b| if let Place::System(s) = b.place { Some((s, b.planet, b.angle)) } else { None }).collect();
        let count = old.len();
        old.iter().for_each(|(system, ..)| self.particles.stop(system.flare));
        let turned = old.first().map_or(0.0, |(system, ..)| system.angle - star_place(0).0);
        let mut old: HashMap<_, _> = old.into_iter().map(|(system, planet, angle)| (system.key, (planet, angle))).collect();
        let mut most: f32 = 6.0;
        for (i, server) in servers.iter().enumerate() {
            let side = 0.9 + if server.lan { 0.35 } else { 0.45 } * 1.5;
            let (planet, angle) = old.remove(&server.key).unwrap_or_else(|| (Planet::server(&server.address, side), i as f32 * 1.3));
            let (rgb, effect) = &FLARES[java_hash(&server.key).rem_euclid(FLARES.len() as i32) as usize];
            let star = Planet::sun(&format!("sun{i}SERVERS"), self.center, 0.9, *rgb);
            let (place, reach) = star_place(i);
            let mut system = System { key: server.key.clone(), star, flare: 0, angle: place + turned, reach };
            system.star.at = system.at(self.center);
            system.flare = self.glow(Emitter::new(effect, system.star.at));
            most = most.max(reach + 2.5);
            self.bodies.push(Body { planet, place: Place::System(system), angle, glow: None });
        }
        self.add_plus();
        self.bodies.push(Body { planet: Planet::wormhole(), place: Place::Corner(4.2), angle: 0.0, glow: None });
        if count != servers.len() || count == 0 {
            self.zoom = [if 26.0 / (most * 1.3 + 4.5) < 0.6 { 0.6 } else { 1.0 }; 2];
        }
        most
    }

    fn add_plus(&mut self) {
        let glow = Some(self.glow(Emitter::new(&SPARKLE, self.center)));
        self.bodies.push(Body { planet: Planet::plus(), place: Place::Corner(-4.4), angle: 0.0, glow });
    }

    /// Nearer to the servers' stars, or further from them.
    pub fn zoom(&mut self, steps: f32) {
        self.zoom[1] = (self.zoom[1] * 0.88f32.powf(steps)).clamp(ZOOMS[0], ZOOMS[1]);
    }

    /// From where they are all seen.
    fn over(&self) -> Pose {
        if self.zoom[0] == 1.0 {
            return self.overview;
        }
        Pose::look_at(self.center + (self.overview.pos - self.center) * self.zoom[0], self.target(), 50.0)
    }

    fn glow(&mut self, emitter: Emitter) -> u32 {
        let name = self.next_name;
        self.next_name += 1;
        self.particles.spawn(emitter.named(name));
        name
    }

    pub fn focus(&mut self, index: usize) {
        if index < self.bodies.len() && matches!(self.phase, Phase::Overview | Phase::Focus | Phase::Launch) {
            self.focused = Some(index);
            self.enter(Phase::Focus);
        }
    }

    pub fn launch(&mut self) {
        if self.phase == Phase::Focus {
            self.enter(Phase::Launch);
        }
    }

    /// Into this one, from wherever the camera is.
    pub fn launch_into(&mut self, index: usize) {
        if index < self.bodies.len() && matches!(self.phase, Phase::Overview | Phase::Focus) {
            self.focused = Some(index);
            self.enter(Phase::Launch);
        }
    }

    /// The world loads.
    pub fn load(&mut self) {
        if self.phase != Phase::Loading {
            self.enter(Phase::Loading);
        }
    }

    pub fn see_all(&mut self) {
        if !matches!(self.phase, Phase::Overview | Phase::Falling) {
            self.focused = None;
            self.enter(Phase::Overview);
        }
    }

    pub fn rise(&mut self) {
        if !matches!(self.phase, Phase::Rising | Phase::Done) {
            (self.start, self.rise_from, self.focused) = (self.pose, self.feet, None);
            // Someone who has only begun to fall is soon back.
            self.depth = if self.phase == Phase::Falling { (self.phase_time / FALL).min(1.0) } else { 1.0 };
            self.rise_time = RISE * self.depth.max(0.2);
            self.particles.stop(WIND_NAME);
            self.enter(Phase::Rising);
        }
    }

    fn target(&self) -> Vec3 {
        self.center - Vec3::Y * 0.6
    }

    fn overview_feet(&self) -> Vec3 {
        beside(&self.over(), 4.6, 2.1, 1.45)
    }

    /// `mouse` is -1 to 1 right and up, `title` where the scene's own camera is.
    pub fn update(&mut self, dt: f32, mouse: [f32; 2], aspect: f32, title: Pose) {
        self.time += dt;
        self.phase_time += dt;
        self.zoom[0] += (self.zoom[1] - self.zoom[0]) * (1.0 - (-dt * 6.0).exp());
        self.place(dt);
        self.sun.iter_mut().for_each(|sun| sun.turn(dt, false));
        self.dive = match self.phase {
            Phase::Launch => (self.phase_time / LAUNCH).min(1.0),
            Phase::Loading => 1.0,
            _ => 0.0,
        };
        self.debris.update(dt);
        self.particles.update(dt);
        let before = self.feet;
        match self.phase {
            Phase::Falling => self.pose = self.fall(),
            Phase::Rising | Phase::Done => self.pose = self.climb(title),
            _ => {
                let goal = if self.phase == Phase::Overview { self.look_over(dt, mouse) } else { self.look_close(dt) };
                let rate = if self.phase == Phase::Launch { 3.5 } else { 2.4 };
                self.pose = blend(self.pose, goal, 1.0 - (-dt * rate).exp());
            }
        }
        let mut pose = self.pose;
        if self.shake > 0.0 {
            pose.pos += Vec3::new((self.time * 61.0).sin(), (self.time * 47.0 + 1.0).sin(), 0.0) * self.shake;
        }
        self.camera.snap_to(pose);
        self.move_player(dt, (self.feet - before) / dt.max(1.0e-4));
        let settled = self.flight.is_none();
        self.hovered = if settled && self.phase == Phase::Overview { self.pick(mouse, aspect) } else { None };
        self.over_focused = settled && self.phase == Phase::Focus && self.focused.is_some_and(|i| self.hit(i, mouse, aspect).is_some());
    }

    fn move_player(&mut self, dt: f32, speed: Vec3) {
        let away = match self.phase {
            Phase::Falling => self.phase_time >= CRACK,
            Phase::Rising => self.broken && self.phase_time <= self.rise_time * 0.9,
            Phase::Done => false,
            _ => true,
        };
        let seen = self.hovered.or(self.focused).and_then(|i| self.bodies.get(i)).map(|b| b.planet.at);
        let look = if self.sees_room() { self.camera.pose().pos } else { seen.unwrap_or(self.center) };
        if away {
            let lean = (speed.length() * 2.5).clamp(0.0, 55.0) * if speed.y < -2.0 { 1.0 } else { 0.6 };
            self.player.float(self.feet, look, lean);
        } else {
            self.player.stand(self.feet, look);
        }
        self.player.size = lerp(smooth(self.dive / DISSOLVE_AT), 1.0, 0.3);
        self.player.update(dt, look, None, &[], None, &mut Vec::new());
    }

    /// Whether the player can be seen: not once they are in a world.
    pub fn shows_player(&self) -> bool {
        !self.dissolved
    }

    /// Moves the planets on.
    fn place(&mut self, dt: f32) {
        let flat = (self.overview_way() * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::NEG_Z);
        let right = flat.cross(Vec3::Y);
        if let Some(flight) = &mut self.flight {
            flight.time += dt / FLIGHT * self.hurry;
            if flight.time >= 1.0 {
                self.flight = None;
                self.bodies.iter_mut().for_each(|b| b.planet.formed = 1.0);
            }
        }
        let over = self.over();
        // They stay while the camera is close to one.
        let drifts = if self.phase == Phase::Overview { 0.02 * dt } else { 0.0 };
        for (i, body) in self.bodies.iter_mut().enumerate() {
            let is_focused = self.focused == Some(i);
            if !is_focused {
                body.angle += dt * if matches!(body.place, Place::System(_)) { 0.35 } else { 0.05 };
            }
            let (sin, cos) = (mth::sin(body.angle), mth::cos(body.angle));
            let round = |center: Vec3, r: f32| center + Vec3::new(cos * r, sin * r * 0.22, sin * r);
            body.planet.at = match &mut body.place {
                Place::Round(reach) => round(self.center, *reach),
                Place::Corner(right) => beside(&over, 11.0, *right, -2.4),
                Place::System(system) => {
                    system.angle += drifts;
                    system.star.at = system.at(self.center);
                    system.star.turn(dt, false);
                    self.particles.move_to(system.flare, system.star.at, 1.0);
                    round(system.star.at, System::round(&body.planet))
                }
            };
            if let (Some(flight), Place::Round(_)) = (&self.flight, &body.place) {
                let left = 1.0 - smooth((flight.time - 0.15) / 0.85);
                body.planet.at += (flat * 16.0 + right * 7.0 * flight.side) * left;
                body.planet.formed = smooth((flight.time - 0.1) / 0.6);
            }
            body.planet.turn(dt, is_focused || self.hovered == Some(i));
            if let Some(name) = body.glow {
                self.particles.move_to(name, body.planet.at, body.planet.radius() / 0.6);
            }
        }
        if let Some(flight) = &mut self.flight {
            let e = smooth(flight.time);
            for (planet, from) in &mut flight.gone {
                planet.at = *from + flat * 14.0 * e - right * 8.0 * flight.side * e;
                planet.formed = 1.0 - smooth(flight.time / 0.8);
                planet.turn(dt, false);
            }
        }
    }

    /// Which way the camera that sees them all looks.
    fn overview_way(&self) -> Vec3 {
        self.target() - self.over().pos
    }

    fn fall(&mut self) -> Pose {
        let t = self.phase_time;
        self.shake = if t < CRACK { 0.03 * t / CRACK } else { 0.0 };
        if t >= CRACK && !self.broken {
            self.break_floor(true);
            self.particles.spawn(Emitter::new(&WIND, self.home).named(WIND_NAME));
        }
        let u = ((t - CRACK) / (FALL - CRACK)).clamp(0.0, 1.0);
        let end = self.overview_feet();
        self.feet = bezier(self.home, self.home.with_y(end.y + 12.0), end, ease(u));
        if u > 0.85 {
            self.particles.stop(WIND_NAME);
        } else {
            self.particles.move_to(WIND_NAME, self.feet - Vec3::Y * 4.0, 1.0);
        }
        let pose = blend(self.start, self.follow(), smooth((t - 0.15) / 1.1));
        if u >= 1.0 {
            self.enter(Phase::Overview);
        }
        blend(pose, self.over(), smooth((u - 0.55) / 0.45))
    }

    fn climb(&mut self, title: Pose) -> Pose {
        self.shake = 0.0;
        let u = (self.phase_time / self.rise_time).min(1.0);
        if self.phase == Phase::Done {
            self.feet = self.home;
            return title;
        }
        let top = self.home.with_y((self.rise_from.y + 12.0).min(self.home.y.max(self.rise_from.y)));
        self.feet = bezier(self.rise_from, top, self.home, ease(u));
        if self.broken && u > 0.55 && !self.debris.is_gathering() {
            self.debris.gather(self.home - Vec3::Y * 7.0, self.rise_time * 0.45);
        }
        // The camera only turns to the player on a long way.
        let pose = blend(self.start, self.follow(), smooth(u / 0.35) * smooth((self.depth - 0.2) / 0.4));
        if u >= 1.0 && (!self.broken || self.debris.is_whole()) {
            self.broken = false;
            self.enter(Phase::Done);
        }
        let from = 0.7 * smooth(self.depth / 0.6);
        blend(pose, title, smooth((u - from) / (1.0 - from)))
    }

    /// Over the player on their way.
    fn follow(&self) -> Pose {
        Pose::look_at(self.feet + Vec3::new(0.0, 3.2, 0.9), self.feet + Vec3::Y * 0.6, 60.0)
    }

    fn look_over(&mut self, dt: f32, [x, y]: [f32; 2]) -> Pose {
        let [x, y] = [x, y].map(|v| v.clamp(-1.0, 1.0));
        self.feet.y += mth::sin(self.time * 1.2) * 0.002 * dt * 60.0;
        self.feet = self.feet.lerp(self.overview_feet(), share(0.05, dt));
        let right = beside(&self.over(), 0.0, x * 0.9, 0.0);
        let eye = right + Vec3::Y * (y * 0.5 + mth::sin(self.time * 0.3) * 0.2);
        Pose::look_at(eye, self.target(), 50.0)
    }

    fn look_close(&mut self, dt: f32) -> Pose {
        let Some(body) = self.focused.and_then(|i| self.bodies.get(i)) else { return self.look_over(dt, [0.0; 2]) };
        let (at, size) = body.subject();
        let (planet, radius) = (body.planet.at, body.planet.radius());
        let mut way = (self.over().pos - at).normalize();
        let out = ((at - self.center) * Vec3::new(1.0, 0.0, 1.0)).normalize_or_zero();
        if out != Vec3::ZERO && self.sun.is_some() {
            way = (way + out * 1.2 + Vec3::Y * 0.35).normalize();
        }
        let dives = self.phase != Phase::Focus;
        let deep = smooth(self.dive);
        let eye = at + way * lerp(deep, size * 3.4 + 1.3, size * 2.3 + 0.7);
        let straight = Pose::look_at(eye, at, 50.0);
        let right = beside(&straight, 0.0, 1.0, 0.0) - eye;
        let mut feet = beside(&straight, 3.4, 1.3, 1.5);
        if dives {
            let near = planet + way * (radius + 0.9) - Vec3::Y * 0.3;
            feet = feet.lerp(near, smooth(self.dive / DISSOLVE_AT));
            if !self.dissolved && self.dive >= DISSOLVE_AT {
                self.dissolve(planet, radius);
            }
        }
        self.feet = self.feet.lerp(feet, share(if dives { 0.14 } else { 0.06 }, dt));
        // The planet is beside the card and the list.
        let target = if dives { at } else { at - right * size * self.aside };
        Pose::look_at(eye, target, lerp(deep, 50.0, 58.0))
    }

    fn dissolve(&mut self, to: Vec3, size: f32) {
        self.dissolved = true;
        let chest = self.feet + Vec3::Y * 0.55;
        let way = to - chest;
        let travel = (way.length() - size * 0.55).max(0.3);
        self.particles.spawn(Emitter::new(&DISSOLVE, chest).toward(way).life(travel / 2.4));
        self.particles.spawn(Emitter::new(&STREAM, chest).toward(way).life(travel / 2.0).named(STREAM_NAME));
    }

    fn break_floor(&mut self, is_heard: bool) {
        self.broken = true;
        let middle = Vec3::new(self.home.x.floor() + 0.5, self.home.y.floor(), self.home.z.floor() + 0.5);
        self.debris.shatter(&self.tiles, middle);
        if is_heard {
            self.debris.sound(&self.tiles);
        }
    }

    fn pick(&self, mouse: [f32; 2], aspect: f32) -> Option<usize> {
        let hits = (0..self.bodies.len()).filter_map(|i| Some((i, self.hit(i, mouse, aspect)?)));
        hits.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    }

    /// How far off the planet, or its star, is under the mouse.
    fn hit(&self, index: usize, mouse: [f32; 2], aspect: f32) -> Option<f32> {
        let [from, way] = self.camera.ray(mouse.map(|v| v.clamp(-1.0, 1.0)), aspect);
        let ball = |at: Vec3, radius: f32| {
            let to = from - at;
            let b = to.dot(way);
            let inside = b * b - (to.length_squared() - radius * radius);
            (inside >= 0.0).then(|| -b - inside.sqrt()).filter(|t| *t > 0.0)
        };
        let body = self.bodies.get(index)?;
        let star = if let Place::System(system) = &body.place { ball(system.star.at, NEAR_STAR) } else { None };
        ball(body.planet.at, body.planet.radius() + 0.25).into_iter().chain(star).min_by(f32::total_cmp)
    }

    /// Where a planet's name goes on a screen so big.
    pub fn label(&self, index: usize, aspect: f32, [w, h]: [f32; 2]) -> Option<[f32; 2]> {
        let body = self.bodies.get(index)?;
        let top = match &body.place {
            Place::System(system) => system.star.at + Vec3::Y * 1.9,
            _ => body.planet.at + Vec3::Y * (body.planet.radius() + 0.25),
        };
        let clip = self.camera.projection(aspect) * self.camera.view() * top.extend(1.0);
        (clip.w > 0.0).then(|| [(clip.x / clip.w + 1.0) * 0.5 * w, (1.0 - clip.y / clip.w) * 0.5 * h])
    }

    /// What covers the picture, and what glows over that.
    pub fn draw(&self) -> [Vec<Vertex>; 2] {
        let (mut solid, mut glow) = (Vec::new(), Vec::new());
        let eye = self.camera.pose().pos;
        if self.phase != Phase::Done {
            for star in &self.stars {
                star.twinkle(eye, self.time, &mut glow);
            }
            let gone = self.flight.iter().flat_map(|f| f.gone.iter().map(|(planet, _)| planet));
            for planet in gone.chain(&self.sun) {
                planet.draw(eye, self.center, &mut solid, &mut glow);
            }
            for body in &self.bodies {
                let mut light = self.center;
                if let Place::System(system) = &body.place {
                    light = system.star.at;
                    system.star.draw(eye, light, &mut solid, &mut glow);
                }
                body.planet.draw(eye, light, &mut solid, &mut glow);
            }
        }
        self.particles.draw(eye, &mut solid, &mut glow);
        [solid, glow]
    }

    /// The pieces of the floor, in its own textures.
    pub fn pieces(&self, light: &HashMap<[i32; 3], u8>) -> Vec<Vertex> {
        if self.broken { self.debris.draw(self.camera.pose().pos, light) } else { Vec::new() }
    }

    pub fn view(&self, aspect: f32) -> View {
        View {
            view: self.camera.view(),
            projection: self.camera.projection(aspect),
            eye: self.camera.pose().pos,
            time: self.time,
            monitor: 0.0,
            space: self.away(),
        }
    }
}

/// Where the servers' stars are, in two arms from the middle: the angle, and how far.
fn star_place(i: usize) -> (f32, f32) {
    let (arm, step) = ((i % 2) as f32, (i / 2) as f32);
    (step * 0.95 + arm * PI + 0.4, 4.0 + step * 2.6 + arm)
}

/// `part` of the way each sixtieth of a second, as much of it as `dt` is.
fn share(part: f32, dt: f32) -> f32 {
    1.0 - (1.0 - part).powf(dt * 60.0)
}

fn ease(u: f32) -> f32 {
    if u < 0.5 { 2.0 * u * u } else { 1.0 - (-2.0 * u + 2.0).powi(2) / 2.0 }
}

fn bezier(a: Vec3, b: Vec3, c: Vec3, t: f32) -> Vec3 {
    let u = 1.0 - t;
    a * (u * u) + b * (2.0 * u * t) + c * (t * t)
}

fn blend(a: Pose, b: Pose, t: f32) -> Pose {
    Pose {
        pos: a.pos.lerp(b.pos, t),
        yaw: a.yaw + mth::wrap_degrees(b.yaw - a.yaw) * t,
        pitch: lerp(t, a.pitch, b.pitch),
        fov: lerp(t, a.fov, b.fov),
    }
}
