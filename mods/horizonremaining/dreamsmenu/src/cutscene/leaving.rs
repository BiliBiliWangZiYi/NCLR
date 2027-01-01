// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Leaving a world: the camera swings round to the player's face, they come apart into light, and
//! white covers the world until the menu is there.
use super::{
    cine::{Pose, V3, angles, clamp01, forward, lerp_angle, noise, right, smooth, smoother},
    cubes::{self, Burst, Cubes, Sparks},
    play,
    terrain::{Terrain, World},
};
use crate::{lang::{self, tr}, loading, mth::lerp};
use mod_api::{ClientHost, DrawContext};
use std::f32::consts::PI;

/// When the player bursts, when the white starts to come, and when it is all there.
const BURST: f32 = 1.15;
const COVER: f32 = 1.3;
const END: f32 = 2.25;
/// The same end for someone who can't be shown leaving: only the white.
const PLAIN_END: f32 = 0.45;
const RUSH: f32 = 0.22;
const FADE: f32 = 0.9;
/// The game's own work on the save is told of after so long.
const SAVING_AFTER: f32 = 1.5;
const SAVING_SLOW: f32 = 10.0;
/// So many of the menu's frames are drawn before it is shown.
const READY: u32 = 2;
/// Something is wrong if it takes so long: lets go of everything.
const GIVE_UP: f32 = 120.0;
/// A click goes on from the button that started this.
const GRACE: f32 = 0.35;
const DISTANCE: f64 = 3.3;
const MARGIN: f64 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Scene,
    Rush,
    /// All white: the world can be closed.
    Quit,
    /// Until the menu is there.
    Hold,
    Fade,
    Done,
}

pub struct Leaving {
    phase: Phase,
    /// Since the phase began, and since it all did.
    time: f32,
    total: f32,
    plain: bool,
    /// How white it was as the rush began.
    rush_from: f32,
    start: Pose,
    facing: f32,
    /// Where the camera was as it began, seen from the player's eyes; 0 if it was in them.
    begins: Option<Begins>,
    eye: V3,
    side: f32,
    /// How much of the way out the walls leave.
    room: f32,
    pose: Option<Pose>,
    burst: Option<Burst>,
    sparks: Sparks,
    menu_frames: u32,
    health: f32,
}

/// A place round the player: how far off, how far round from their front, and how high.
#[derive(Clone, Copy, Default)]
struct Begins {
    distance: f64,
    theta: f64,
    height: f64,
}

/// The camera is in the player's head if it is so near.
const IN_HEAD: f64 = 0.75;

impl Begins {
    /// And the side it is on, 1 or -1, or 0 if walls can tell.
    fn new(from_eye: V3, facing: f32) -> (Self, f32) {
        if from_eye.length() < IN_HEAD {
            return (Self { theta: f64::from(PI), ..Self::default() }, 0.0);
        }
        let [ahead, across] = [forward(facing), right(facing)].map(|way| from_eye.dot(way));
        // Straight behind or before them it goes round where there is more room.
        let side = if across.abs() < 0.3 { 0.0 } else { across.signum() as f32 };
        let theta = if side == 0.0 { if ahead < 0.0 { f64::from(PI) } else { 0.0 } } else { across.abs().atan2(ahead) };
        (Self { distance: ahead.hypot(across), theta, height: from_eye.0[1] }, side)
    }

    fn is_outside(&self) -> bool {
        self.distance > 0.0 || self.height != 0.0
    }
}

impl Leaving {
    /// From where the camera is now; `plain` for only the white.
    pub fn new(start: Pose, plain: bool) -> Self {
        Self {
            phase: Phase::Scene,
            time: 0.0,
            total: 0.0,
            plain,
            rush_from: 0.0,
            start,
            facing: start.yaw,
            begins: None,
            eye: start.at,
            side: 0.0,
            room: 1.0,
            pose: None,
            burst: None,
            sparks: Sparks::new(5),
            menu_frames: 0,
            health: f32::MAX,
        }
    }

    pub fn done(&self) -> bool {
        self.phase == Phase::Done
    }

    pub fn in_world(&self) -> bool {
        matches!(self.phase, Phase::Scene | Phase::Rush | Phase::Quit)
    }

    pub fn pose(&self) -> Option<Pose> {
        self.pose.filter(|_| self.in_world())
    }

    pub fn hides_player(&self) -> bool {
        self.burst.is_some() || self.pose().is_some_and(|pose| (pose.at - self.eye).length() < IN_HEAD)
    }

    /// Whether it is all white, and the world is to be closed: told once.
    pub fn take_quit(&mut self) -> bool {
        let quits = self.phase == Phase::Quit;
        if quits {
            self.enter(Phase::Hold);
        }
        quits
    }

    fn enter(&mut self, phase: Phase) {
        (self.phase, self.time) = (phase, 0.0);
    }

    pub fn rush(&mut self) {
        if self.phase == Phase::Scene {
            self.rush_from = self.white();
            self.enter(Phase::Rush);
        }
    }

    /// Someone pressed something.
    pub fn press(&mut self) {
        if self.total > GRACE {
            self.rush();
        }
    }

    /// The menu was drawn under the white.
    pub fn menu_frame(&mut self) {
        if self.phase == Phase::Hold {
            self.menu_frames += 1;
            if self.menu_frames >= READY {
                self.enter(Phase::Fade);
            }
        }
    }

    pub fn update(&mut self, host: &dyn ClientHost, dt: f32) {
        self.time += dt;
        self.total += dt;
        self.sparks.update(dt);
        match self.phase {
            Phase::Scene | Phase::Rush => self.scene(host, dt),
            Phase::Fade if self.time >= FADE => self.phase = Phase::Done,
            _ => {}
        }
        if self.total > GIVE_UP {
            self.phase = Phase::Done;
        }
    }

    fn scene(&mut self, host: &dyn ClientHost, dt: f32) {
        // Without a world there is nothing left to show or to close.
        let Some(eye) = super::eye(host) else { return self.enter(Phase::Hold) };
        let health = super::health(host);
        if health < self.health - 0.01 && self.health < f32::MAX {
            self.rush();
        }
        self.health = health;
        let ends = if self.phase == Phase::Rush { RUSH } else if self.plain { PLAIN_END } else { END };
        if self.time >= ends {
            return self.enter(Phase::Quit);
        }
        if self.plain {
            return;
        }
        if self.phase == Phase::Scene && self.burst.is_none() && self.time >= BURST {
            self.burst(host);
        }
        self.fly(host, eye, dt);
    }

    fn burst(&mut self, host: &dyn ClientHost) {
        let Some(feet) = super::feet(host) else { return };
        let yaw = self.facing;
        self.burst = Some(Burst::new(feet, yaw, feet.block()[0].into()));
        self.sparks.play(&cubes::IMPACT, feet.up(1.0), [1.0; 3]);
        self.sparks.play(&cubes::RING, feet.up(0.1), [1.0; 3]);
        play(host, "block.amethyst_cluster.break", 0.8, 1.2);
        play(host, "block.beacon.deactivate", 0.5, 1.8);
    }

    /// From behind the eyes round to in front of the face, as far as the walls let it.
    fn fly(&mut self, host: &dyn ClientHost, eye: V3, dt: f32) {
        let Some(level) = host.client_session().client_level() else { return };
        let world = World { host, level, fallback: 0.0 };
        self.eye = eye;
        if self.begins.is_none() {
            // The camera may look at the player's face, and not where they do.
            self.facing = super::rotation(host).map_or(self.facing, |[yaw, _]| yaw);
            let (begins, side) = Begins::new(self.start.at - eye, self.facing);
            (self.begins, self.side) = (Some(begins), side);
        }
        let outside = self.begins.is_some_and(|b| b.is_outside());
        let reach = |way: V3, most: f64| world.reach(eye, eye + way * most, false).unwrap_or(most);
        let across = right(self.facing);
        if self.side == 0.0 {
            self.side = if reach(across, 2.5) >= reach(across * -1.0, 2.5) { 1.0 } else { -1.0 };
        }
        // The scene's clock stops as it rushes.
        let clock = if self.phase == Phase::Rush { self.total - self.time } else { self.time };
        let s = clamp01(clock / BURST);
        let after = (clock - BURST).max(0.0);
        let out = self.way_out(s, after);
        let length = out.length();
        let free = if length > 0.001 { clamp01(((reach(out * (1.0 / length), length + MARGIN) - MARGIN) / length) as f32) } else { 1.0 };
        self.room = if free < self.room { free } else { self.room + (free - self.room) * (dt * 5.0).min(1.0) };
        let at = eye + out * f64::from(self.room);
        let [yaw, pitch] = angles(eye.up(-0.4) - at);
        let blend = smooth(s / 0.3);
        // From outside it looks at the player all the way.
        let look = if outside { 1.0 } else { smooth((s - 0.12) / 0.6) * smooth((self.room - 0.1) / 0.5) };
        let from = self.start;
        let shaken = if self.burst.is_some() { 0.12 + (-after * 5.0).exp() * 1.6 } else { 0.12 };
        self.pose = Some(Pose {
            at: from.at.toward(at, blend),
            yaw: lerp_angle(blend * look, from.yaw, yaw) + noise(self.total * 1.3, 1) * shaken,
            pitch: lerp(blend * look, from.pitch, pitch) + noise(self.total * 1.3, 2) * shaken,
            roll: self.side * 3.2 * (PI * s).sin() * self.room,
            fov: from.fov + 7.0 * (PI * s).sin() - 6.0 * smooth(s),
        });
    }

    /// Where the camera would be from the eyes without walls.
    fn way_out(&self, s: f32, after: f32) -> V3 {
        let begins = self.begins.unwrap_or(Begins { theta: f64::from(PI), ..Begins::default() });
        let theta = begins.theta * f64::from(1.0 - smoother((s - 0.08) / 0.92));
        let (end, there) = (DISTANCE - 0.25 * f64::from(after.min(2.0)) / 2.0, f64::from(smooth(s / 0.8)));
        let distance = begins.distance + (end - begins.distance) * there;
        let way = forward(self.facing) * theta.cos() + right(self.facing) * (f64::from(self.side) * theta.sin());
        let height = 0.45 * (PI * clamp01(s / 0.95)).sin() + 0.12 * smooth(s);
        (way * distance).up(f64::from(height) + begins.height * (1.0 - there))
    }

    fn white(&self) -> f32 {
        match self.phase {
            Phase::Scene if self.plain => smooth(self.time / PLAIN_END),
            Phase::Scene => smooth((self.time - COVER) / (END - COVER)),
            Phase::Rush => lerp(smooth(self.time / RUSH), self.rush_from, 1.0),
            Phase::Quit | Phase::Hold => 1.0,
            Phase::Fade => 1.0 - smooth(self.time / FADE),
            Phase::Done => 0.0,
        }
    }

    pub fn draw_world(&self, out: &mut Cubes) {
        if let Some(burst) = &self.burst {
            burst.draw(self.total - BURST, out);
        }
        self.sparks.draw(out);
    }

    pub fn draw_over(&self, out: &mut dyn DrawContext) {
        let since = self.time - BURST;
        if self.phase == Phase::Scene && self.burst.is_some() && since < 0.4 {
            super::cover(out, (-since * 14.0).exp() * 0.3, 0xFF_FFFF);
        }
        super::cover(out, self.white(), 0xFF_FFFF);
        if self.phase == Phase::Hold && self.time > SAVING_AFTER {
            self.draw_saving(out);
        }
    }

    fn draw_saving(&self, out: &mut dyn DrawContext) {
        const SHADE: u32 = 14;
        let [w, h] = out.size();
        for i in 0..SHADE {
            let alpha = 0x99 * (i + 1) / SHADE;
            out.fill([0.0, h - 70.0 + i as f32 * 5.0, w, 5.0], alpha << 24 | 0x10_1820);
        }
        let progress = 0.92 * (1.0 - 1.0 / (1.0 + (self.time - SAVING_AFTER) / 3.0));
        let words = if self.time > SAVING_SLOW { tr("exit.saving_slow") } else { lang::game("menu.savingLevel") };
        loading::draw_bar(out, progress, &words);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(phase: Phase, time: f32) -> Leaving {
        Leaving { phase, time, ..Leaving::new(Pose { fov: 70.0, ..Pose::default() }, false) }
    }

    #[test]
    fn the_world_is_closed_once_and_only_when_it_is_white() {
        let mut leaving = at(Phase::Scene, 2.0);
        assert!(!leaving.take_quit());
        leaving.enter(Phase::Quit);
        assert_eq!(leaving.white(), 1.0);
        assert!(leaving.take_quit() && !leaving.take_quit());
        leaving.menu_frame();
        assert_eq!(leaving.phase, Phase::Hold);
        leaving.menu_frame();
        assert_eq!(leaving.phase, Phase::Fade);
    }

    #[test]
    fn a_press_hurries_it_but_not_the_one_that_started_it() {
        let mut leaving = at(Phase::Scene, 0.1);
        leaving.press();
        assert_eq!(leaving.phase, Phase::Scene);
        leaving.total = 1.6;
        leaving.time = 1.6;
        let before = leaving.white();
        leaving.press();
        assert_eq!(leaving.phase, Phase::Rush);
        assert!((leaving.white() - before).abs() < 0.001);
    }

    #[test]
    fn from_outside_it_starts_where_the_camera_is() {
        let from = |ahead: f64, across: f64| forward(0.0) * ahead + right(0.0) * across;
        for (at, height) in [(from(-4.0, 0.0), 0.5), (from(4.0, 0.0), -0.5), (from(-3.0, 2.0), 1.0), (from(1.0, -3.0), 0.0)] {
            let at = at.up(height);
            let (begins, side) = Begins::new(at, 0.0);
            let leaving = Leaving { begins: Some(begins), side: if side == 0.0 { 1.0 } else { side }, ..self::at(Phase::Scene, 0.0) };
            assert!((leaving.way_out(0.0, 0.0) - at).length() < 0.35, "{at:?}");
            assert!((leaving.way_out(1.0, 0.0).dot(forward(0.0)) - DISTANCE).abs() < 0.01);
        }
        assert_eq!(Begins::new(from(-0.1, 0.0), 0.0).1, 0.0);
    }

    #[test]
    fn the_camera_ends_before_the_face() {
        let leaving = Leaving { side: 1.0, ..at(Phase::Scene, 0.0) };
        assert!(leaving.way_out(0.0, 0.0).length() < 0.001);
        let end = leaving.way_out(1.0, 0.0);
        assert!((end.dot(forward(0.0)) - DISTANCE).abs() < 0.01, "{end:?}");
    }
}
