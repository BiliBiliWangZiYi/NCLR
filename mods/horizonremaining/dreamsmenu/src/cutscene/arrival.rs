// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Coming into a world: the camera flies in, and the player is built out of light.
use super::{
    cine::{self, Pose, V3, forward, lerp_angle, noise, progress, right, smooth},
    cubes::{self, Cubes, Silhouette, Sparks},
    play,
    terrain::World,
    track::{Kind, Track},
};
use crate::mth::{self, lerp};
use mod_api::{ClientHost, DrawContext};

const WHITE_FADE: f32 = 1.0;
/// Back into the player's eyes.
const SETTLE: f32 = 1.5;
const OUTRO: f32 = 0.8;
const SKIP_HOLD: f32 = 1.0;
const SKIP_FADE: f32 = 0.35;
/// How long the camera looks from each place it will be at, behind the white, so that the world
/// there is ready.
const LOOK: f32 = 0.12;
/// Someone who moved so far was moved by the server.
const MOVED: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// Waits for the loading screen to be gone.
    Prepare,
    Prewarm,
    Playing,
    Settle,
    Outro,
    Done,
}

pub struct Arrival {
    kind: Kind,
    state: State,
    /// Since the state began.
    time: f32,
    anchor: V3,
    track: Option<Track>,
    places: Vec<Pose>,
    pose: Pose,
    settle_from: Pose,
    /// The game's own field of view.
    pub fov: f32,
    silhouette: Option<Silhouette>,
    sparks: Sparks,
    open_sky: bool,
    impacted: bool,
    shows_player: bool,
    impact_frames: u32,
    impact_age: f32,
    last_chime: f32,
    trauma: f32,
    shake_clock: f32,
    skip: f32,
    skipping: bool,
    black: f32,
    health: f32,
}

impl Arrival {
    pub fn new(host: &dyn ClientHost, kind: Kind) -> Option<Self> {
        let anchor = super::feet(host)?;
        Some(Self {
            kind,
            state: State::Prepare,
            time: 0.0,
            anchor,
            track: None,
            places: Vec::new(),
            pose: Pose::default(),
            settle_from: Pose::default(),
            fov: 70.0,
            silhouette: None,
            sparks: Sparks::new(anchor.block()[0].into()),
            open_sky: true,
            impacted: false,
            shows_player: false,
            impact_frames: 0,
            impact_age: 0.0,
            last_chime: -10.0,
            trauma: 0.0,
            shake_clock: 0.0,
            skip: 0.0,
            skipping: false,
            black: 0.0,
            health: super::health(host),
        })
    }

    pub fn done(&self) -> bool {
        self.state == State::Done
    }

    /// Whether the player can't act.
    pub fn holds(&self) -> bool {
        !matches!(self.state, State::Outro | State::Done)
    }

    pub fn pose(&self) -> Option<Pose> {
        matches!(self.state, State::Prewarm | State::Playing | State::Settle).then_some(self.pose)
    }

    pub fn hides_player(&self) -> bool {
        self.pose().is_some() && !self.shows_player
    }

    /// Something else is on: gives everything back at once.
    pub fn abort(&mut self) {
        self.state = State::Done;
    }

    /// `covered` while the loading screen is still over the world, `held` while a key is down.
    pub fn update(&mut self, host: &mut dyn ClientHost, dt: f32, covered: bool, held: bool) {
        let Some(feet) = super::feet(host) else { return self.abort() };
        let health = super::health(host);
        if health <= 0.0 || health < self.health - 0.01 || (feet - self.anchor).length() > MOVED {
            return self.abort();
        }
        self.health = health;
        self.time += dt;
        self.update_skip(host, dt, held);
        match self.state {
            State::Prepare if !covered => self.prepare(host, feet),
            State::Prewarm => self.prewarm(),
            State::Playing => self.play(host, dt),
            State::Settle => self.settle(host),
            State::Outro => {
                self.black = (self.black - dt / 0.5).max(0.0);
                if self.time >= OUTRO {
                    self.state = State::Done;
                }
            }
            _ => {}
        }
        self.sparks.update(dt);
        if self.pose().is_some() {
            self.shake(dt);
        }
        if self.impacted {
            self.impact_frames += 1;
            self.impact_age += dt;
        }
    }

    fn enter(&mut self, state: State) {
        (self.state, self.time) = (state, 0.0);
    }

    fn prepare(&mut self, host: &mut dyn ClientHost, feet: V3) {
        let (Some(level), Some([yaw, _])) = (host.client_session().client_level(), super::rotation(host)) else { return self.abort() };
        self.anchor = feet;
        self.open_sky = level.can_see_sky(host, feet.up(2.0).block()).unwrap_or(false);
        let track = Track::plan(&World { host, level, fallback: feet.0[1] }, feet, yaw, self.open_sky, self.kind);
        super::face(host, track.facing, 0.0);
        self.places = track.places();
        self.pose = self.places[0];
        self.track = Some(track);
        self.enter(State::Prewarm);
    }

    fn prewarm(&mut self) {
        match self.places.get((self.time / LOOK) as usize) {
            Some(place) => self.pose = *place,
            None => self.enter(State::Playing),
        }
    }

    fn play(&mut self, host: &mut dyn ClientHost, dt: f32) {
        let Some(track) = &self.track else { return self.abort() };
        let (forming, impact, length, facing) = (track.forming, track.impact, track.length(), track.facing);
        let now = self.time;
        let passed = |at: f32| now - dt < at && now >= at;
        self.pose = track.camera(now);
        let [turn, pitch] = track.head(now);
        if now >= forming {
            super::face(host, facing + turn, pitch);
        }
        if self.silhouette.is_none() && !self.impacted && now >= forming {
            self.silhouette = Some(Silhouette::new(self.anchor, facing, impact - forming, self.anchor.block()[2].into(), self.open_sky));
            if self.open_sky {
                self.sparks.play(&cubes::SKY_MOTES, self.anchor.up(16.0), [1.0; 3]);
            }
            play(host, "block.beacon.power_select", 0.45, 0.5);
        }
        self.landings(host, now - forming, dt);
        if self.open_sky && passed(impact - 1.2) {
            self.sparks.play(&cubes::SKY_RUSH, self.anchor.up(14.0), [1.0; 3]);
        }
        if passed(impact - 0.55) {
            play(host, "block.beacon.power_select", 0.7, 1.7);
        }
        if !self.impacted && now >= impact {
            self.impact(host);
        }
        if passed(impact + 0.25) {
            play(host, "entity.experience_orb.pickup", 0.45, 1.5);
        }
        if now >= length {
            self.settle_from = self.pose;
            self.enter(State::Settle);
        }
    }

    fn landings(&mut self, host: &dyn ClientHost, now: f32, dt: f32) {
        let Some(silhouette) = &self.silhouette else { return };
        for (at, built) in silhouette.landings(now - dt, now) {
            if now - self.last_chime > lerp(built, 0.3, 0.065) {
                self.last_chime = now;
                play(host, "block.amethyst_block.chime", lerp(built, 0.35, 0.6), lerp(built, 0.7, 1.9));
                self.sparks.play(&cubes::LANDING, at, [1.0; 3]);
            }
        }
    }

    fn impact(&mut self, host: &dyn ClientHost) {
        self.impacted = true;
        self.shows_player = true;
        self.silhouette = None;
        self.trauma = 1.0;
        self.sparks.stop();
        self.sparks.play(&cubes::IMPACT, self.anchor.up(1.0), [1.0; 3]);
        self.sparks.play(&cubes::RING, self.anchor.up(0.1), [1.0; 3]);
        self.sparks.play(&cubes::AFTERGLOW, self.anchor.up(1.0), [1.0; 3]);
        if let Some(level) = host.client_session().client_level() {
            let ground = World { host, level, fallback: 0.0 }.block(self.anchor.up(-0.1).block());
            if let Some(tint) = tint(&ground) {
                self.sparks.play(&cubes::CRUMBS, self.anchor.up(0.05), tint);
            }
        }
        play(host, "entity.player.levelup", 0.75, 1.0);
        play(host, "entity.experience_orb.pickup", 0.6, 1.15);
    }

    /// Round the player's head and into their eyes.
    fn settle(&mut self, host: &mut dyn ClientHost) {
        const SWOOP: f32 = 0.72;
        const BESIDE: f32 = 0.55;
        let (Some(facing), Some(eye)) = (self.track.as_ref().map(|t| t.facing), super::eye(host)) else { return self.abort() };
        let s = cine::clamp01(self.time / SETTLE);
        let (ahead, right) = (forward(facing), right(facing));
        let from = self.settle_from;
        let off = from.at - eye;
        let begins = off.dot(right).atan2(off.dot(ahead)) as f32;
        let swoop = smooth(s / SWOOP);
        let last = smooth(progress(s, SWOOP, 1.0));
        let angle = lerp(swoop, begins, std::f32::consts::FRAC_PI_2.copysign(begins));
        let radius = f64::from(lerp(swoop, off.0[0].hypot(off.0[2]) as f32, BESIDE) * (1.0 - last));
        let [ahead_by, right_by] = [mth::cos(angle), mth::sin(angle)].map(|c| f64::from(c) * radius);
        let at = (eye + ahead * ahead_by + right * right_by).up(off.0[1] * f64::from(1.0 - swoop));
        let to_face = (eye.up(-0.05) - at).unit_or(ahead);
        let look = to_face.toward(ahead, smooth(progress(s, 0.1, SWOOP)));
        let [yaw, pitch] = cine::angles(look);
        let e = smooth(s);
        self.pose = Pose {
            at,
            yaw: lerp_angle(last, yaw, facing),
            pitch: lerp(last, pitch, 0.0),
            roll: from.roll * (1.0 - e),
            fov: lerp(e, from.fov, self.fov),
        };
        let near = (at.0[0] - eye.0[0]).hypot(at.0[2] - eye.0[2]) < 0.8;
        self.shows_player = !(s > 0.62 && near);
        if s >= 1.0 {
            super::face(host, facing, 0.0);
            self.enter(State::Outro);
        }
    }

    fn update_skip(&mut self, host: &mut dyn ClientHost, dt: f32, held: bool) {
        if self.skipping {
            if self.holds() {
                self.black = (self.black + dt / SKIP_FADE).min(1.0);
                if self.black >= 1.0 {
                    self.jump_to_end(host);
                }
            }
        } else if held && self.holds() {
            self.skip = (self.skip + dt / SKIP_HOLD).min(1.0);
            self.skipping = self.skip >= 1.0;
        } else {
            self.skip = (self.skip - dt * 2.5).max(0.0);
        }
    }

    fn jump_to_end(&mut self, host: &mut dyn ClientHost) {
        self.sparks = Sparks::new(0);
        self.silhouette = None;
        if let Some(track) = &self.track {
            super::face(host, track.facing, 0.0);
        }
        self.enter(State::Outro);
    }

    fn shake(&mut self, dt: f32) {
        self.trauma = (self.trauma - dt * 1.4).max(0.0);
        self.shake_clock += dt;
        let steady = match (&self.track, self.state) {
            (Some(track), State::Playing) => track.shake(self.time),
            _ => 0.05,
        };
        let calm = if self.state == State::Settle { 1.0 - smooth(self.time / SETTLE) } else { 1.0 };
        let hit = self.trauma * self.trauma;
        let (slow, fast) = (self.shake_clock * 1.3, self.shake_clock * 22.0);
        let turn = (0.12 + steady * 0.9) * calm;
        self.pose.yaw += noise(slow, 1) * turn + noise(fast, 4) * hit * 3.5;
        self.pose.pitch += noise(slow, 2) * turn + noise(fast, 5) * hit * 3.5;
        self.pose.roll += noise(slow, 3) * turn * 0.6 + noise(fast, 6) * hit * 2.0;
        let jolt = (0.004 + steady * 0.025) * calm + hit * 0.12;
        let moved = [7, 8, 9].map(|seed| f64::from(noise(slow * 1.7 + fast * hit, seed) * jolt));
        self.pose.at = self.pose.at + V3(moved);
    }

    pub fn draw_world(&self, out: &mut Cubes) {
        if let (Some(silhouette), Some(track)) = (&self.silhouette, &self.track) {
            let t = self.time - track.forming;
            silhouette.draw(t, smooth(progress(t, silhouette.length - 0.6, silhouette.length)), out);
        }
        self.sparks.draw(out);
    }

    pub fn draw_over(&self, out: &mut dyn DrawContext) {
        let [w, h] = out.size();
        // The picture jumps to dark and then to white as the player is there.
        if self.impacted && self.impact_frames <= 2 {
            out.fill([0.0, 0.0, w, h], 0xD805_0A18);
        }
        let boxed = match self.state {
            State::Outro => 1.0 - smooth(self.time / OUTRO),
            State::Done => 0.0,
            _ => 1.0,
        };
        let bar = ((h - w / 2.2) / 2.0).clamp(h * 0.05, h * 0.2) * boxed;
        if bar > 0.0 {
            out.fill([0.0, 0.0, w, bar.ceil()], 0xFF00_0000);
            out.fill([0.0, h - bar.ceil(), w, bar.ceil()], 0xFF00_0000);
        }
        super::cover(out, self.white(), 0xFF_FFFF);
        super::cover(out, self.black, 0);
        if self.skip > 0.0 && self.holds() {
            draw_skip(out, bar, self.skip);
        }
    }

    fn white(&self) -> f32 {
        match self.state {
            State::Prepare | State::Prewarm => 1.0,
            State::Playing if self.impact_frames > 2 => (-self.impact_age * 7.0).exp() * 0.85,
            State::Playing => 1.0 - smooth(self.time / WHITE_FADE),
            _ => 0.0,
        }
    }
}

/// A ring that fills while a key is held.
fn draw_skip(out: &mut dyn DrawContext, bar: f32, done: f32) {
    const DOTS: u32 = 16;
    let [w, h] = out.size();
    let alpha = ((smooth(done * 4.0) * 255.0) as u32) << 24;
    let (cx, cy) = (w - 16.0, (h - bar.max(14.0) / 2.0).floor());
    for i in 0..DOTS {
        let angle = i as f32 / DOTS as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let (x, y) = ((mth::cos(angle) * 6.0).round(), (mth::sin(angle) * 6.0).round());
        let color = if (i as f32) < done * DOTS as f32 { 0xFF_FFFF } else { 0x60_6060 };
        out.fill([cx + x - 1.0, cy + y - 1.0, 2.0, 2.0], alpha | color);
    }
    let text = crate::lang::tr("cutscene.skip");
    let x = cx - 12.0 - out.text_width(&text);
    out.text(&text, [x, cy - 4.0], alpha | 0xDD_DDDD, false);
}

/// About what colour bits of the ground have; none for no ground.
fn tint(block: &str) -> Option<[f32; 3]> {
    let name = block.strip_prefix("minecraft:").unwrap_or(block);
    let has = |any: &[&str]| any.iter().any(|part| name.contains(part));
    Some(match name {
        "air" | "cave_air" | "void_air" | "water" | "lava" => return None,
        _ if has(&["snow", "ice", "quartz", "calcite"]) => [0.93, 0.96, 1.0],
        _ if has(&["red_sand", "terracotta"]) => [0.72, 0.4, 0.2],
        _ if has(&["sand", "end_stone", "birch"]) => [0.86, 0.81, 0.62],
        _ if has(&["deepslate", "blackstone", "basalt", "obsidian"]) => [0.25, 0.25, 0.28],
        _ if has(&["nether", "crimson"]) => [0.42, 0.14, 0.14],
        _ if has(&["grass", "dirt", "mud", "podzol", "farmland", "mycelium"]) => [0.52, 0.38, 0.26],
        _ if has(&["leaves", "moss"]) => [0.32, 0.5, 0.2],
        _ if has(&["planks", "log", "wood", "slab"]) => [0.62, 0.49, 0.3],
        _ => [0.5, 0.5, 0.5],
    })
}
