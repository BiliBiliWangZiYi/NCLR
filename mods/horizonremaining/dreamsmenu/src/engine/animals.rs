// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The wolf and the fox by the campfire: they doze, wander, chase, dive, howl and come to be petted.
use super::{
    fnr_dreams_alert::{self as alert, Alert, State},
    fnr_dreams_fx::Vertex,
    fnr_dreams_model::{self as model, Bend, Model, Pose as PartPose},
    fnr_dreams_mth::{self as mth, DEG, Dice, ease, lerp, wrap_degrees},
    fnr_dreams_particles::{Emitter, SHAKE_OFF, SNOW_PUFF},
    fnr_dreams_style as style,
    fnr_dreams_throw::{Ball, Ground, News},
};
use glam::{Mat4, Vec3};
use mod_dreamsmenu::audio::effects;
use std::{
    collections::HashSet,
    f32::consts::{FRAC_PI_2, FRAC_PI_4, PI},
};

const fn spot(x: f32, z: f32) -> Vec3 {
    Vec3::new(x, 0.0, z)
}

const WOLF: usize = 0;
const FOX: usize = 1;
/// Where the wolf sits and the fox sleeps.
const HOMES: [Vec3; 2] = [spot(0.3, -1.4), spot(-0.4, 1.25)];
const WANDER: [Vec3; 4] = [spot(0.3, -1.4), spot(0.9, 1.9), spot(-1.2, -1.6), spot(1.1, 0.9)];
const DIVES: [Vec3; 2] = [spot(1.2, 2.6), spot(-1.6, 2.8)];
const PERSONAL_SPACE: f32 = 0.65;
const NEAR_CAMERA: f32 = 0.85;
const POSE_BLEND: f32 = 0.6;

/// A run round the camp, with the wolf's and the fox's own ways back.
struct Chase {
    round: &'static [[f32; 2]],
    back: [&'static [[f32; 2]]; 2],
}

const CHASES: [Chase; 3] = [
    Chase {
        round: &[[-1.2, 2.8], [-4.6, 2.6], [-6.5, -2.0], [-3.5, -5.3], [0.5, -5.2], [3.5, -5.4]],
        back: [&[[2.8, -3.2], [1.9, -2.1]], &[[4.5, -1.5], [2.5, 2.0]]],
    },
    Chase {
        round: &[[2.2, 2.4], [5.5, 3.2], [10.0, 1.5], [12.5, -3.5], [8.5, -8.5], [4.0, -5.2], [2.8, -1.8]],
        back: [&[[1.9, -2.1]], &[[2.6, 1.6], [0.4, 1.9]]],
    },
    Chase {
        round: &[[-1.0, 2.6], [-5.0, 3.2], [-9.0, 0.5], [-9.6, -6.5], [-5.5, -10.0], [-3.0, -5.6], [0.8, -5.0], [3.4, -2.6]],
        back: [&[[2.5, -2.1], [1.5, -2.1]], &[[3.0, 1.6], [0.6, 1.8]]],
    },
];

#[derive(Clone, Copy, PartialEq)]
enum Pose {
    Stand,
    Sit,
    Sleep,
}

/// What the two are up to.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Scene {
    Idle,
    WakeApproach,
    WakeNudge,
    WakeUp,
    PounceWake,
    PounceSneak,
    PounceLeap,
    Chase,
    Home,
    DiveGo,
    DiveAim,
    DiveLeap,
    DiveStuck,
    Howl,
    PetApproach,
    Pet,
    PetHome,
}

struct Animal {
    fox: bool,
    pos: Vec3,
    yaw: f32,
    head_yaw: f32,
    head_pitch: f32,
    head_roll: f32,
    /// Holds the head at this pitch, whatever it looks at.
    head_held: Option<f32>,
    swing: f32,
    swing_amount: f32,
    hop: f32,
    pitch: f32,
    crouch: f32,
    wag: f32,
    pose: Pose,
    from_pose: Pose,
    pose_blend: f32,
    goal: Option<Vec3>,
    speed: f32,
    speed_now: f32,
    stuck: f32,
    last_distance: f32,
    route: Option<Route>,
    look_at: Option<Vec3>,
    face_toward: Option<Vec3>,
    /// The pose to settle in once turned the right way.
    settling: Option<Pose>,
    blink: Option<f32>,
    next_blink: f32,
    twitch: Option<f32>,
    next_twitch: f32,
    twitch_left: bool,
    /// Keeps the two from breathing in step.
    phase: f32,
    alert: Alert,
    way: Option<Way>,
    /// Which way round the other it goes when they meet.
    slide: f32,
    /// How long it may still push past the other.
    squeeze: f32,
    /// Until it shakes off more snow.
    shake_burst: f32,
    fx: Fright,
}

/// What a fright adds to a pose.
#[derive(Clone, Copy, Default)]
struct Fright {
    hop: f32,
    pitch: f32,
    roll: f32,
    yaw: f32,
    crouch: f32,
    ears: f32,
    tuck: f32,
}

/// A way round everything, from corner to corner.
struct Way {
    points: Vec<Vec3>,
    next: usize,
    speed: f32,
    best: f32,
    stuck: f32,
    squeezed: bool,
}

impl Way {
    fn new(points: Vec<Vec3>, speed: f32) -> Option<Self> {
        (!points.is_empty()).then_some(Self { points, next: 0, speed, best: f32::MAX, stuck: 0.0, squeezed: false })
    }
}

/// Where the two can walk.
struct Camp {
    /// Blocks in the way, and places with ground to stand on, by x and z.
    solid: HashSet<[i32; 2]>,
    floor: HashSet<[i32; 2]>,
    /// The camera is close to the player: nobody may stand between them.
    close_up: Option<[Vec3; 2]>,
}

impl Camp {
    fn walkable(&self, at: [i32; 2]) -> bool {
        self.floor.contains(&at) && !self.solid.contains(&at) && !self.in_view(spot(at[0] as f32 + 0.5, at[1] as f32 + 0.5))
    }
    fn in_view(&self, p: Vec3) -> bool {
        self.close_up.is_some_and(|[feet, eye]| {
            let way = flat(eye - feet).normalize_or(Vec3::Z);
            let off = flat(p - feet);
            (off - way * off.dot(way).clamp(0.0, 4.4)).length_squared() < 1.44
        })
    }
    fn way(&self, from: Vec3, to: Vec3) -> Option<Way> {
        Way::new(alert::find(&|c| self.walkable(c), from, to, 45.0)?, 2.6)
    }
}

impl Animal {
    fn new(fox: bool, pos: Vec3, yaw: f32, pose: Pose, phase: f32) -> Self {
        Self {
            fox,
            pos,
            yaw,
            head_yaw: 0.0,
            head_pitch: 0.0,
            head_roll: 0.0,
            head_held: None,
            swing: 0.0,
            swing_amount: 0.0,
            hop: 0.0,
            pitch: 0.0,
            crouch: 0.0,
            wag: 0.0,
            pose,
            from_pose: pose,
            pose_blend: 1.0,
            goal: None,
            speed: 1.4,
            speed_now: 0.0,
            stuck: 0.0,
            last_distance: f32::MAX,
            route: None,
            look_at: None,
            face_toward: None,
            settling: None,
            blink: None,
            next_blink: 2.0,
            twitch: None,
            next_twitch: 3.0,
            twitch_left: false,
            phase,
            alert: Alert::default(),
            way: None,
            slide: 0.0,
            squeeze: 0.0,
            shake_burst: 0.0,
            fx: Fright::default(),
        }
    }

    fn home(&self) -> Vec3 {
        HOMES[usize::from(self.fox)]
    }

    fn arrived(&self) -> bool {
        self.goal.is_none() && self.route.is_none() && self.way.is_none()
    }

    fn set_pose(&mut self, next: Pose) {
        if self.settling != Some(next) {
            self.settling = None;
        }
        if next == self.pose {
            return;
        }
        if next == self.from_pose && self.pose_blend < 1.0 {
            self.from_pose = self.pose;
            self.pose_blend = 1.0 - self.pose_blend;
        } else {
            if self.pose_blend >= 0.5 {
                self.from_pose = self.pose;
            }
            self.pose_blend = 0.0;
        }
        self.pose = next;
    }

    fn head(&self) -> Vec3 {
        let yaw = self.yaw * DEG;
        let ahead = if self.fox { 0.32 } else { 0.42 };
        let up = match (self.pose == Pose::Sit, self.fox) {
            (true, true) => 0.62,
            (true, false) => 0.78,
            (false, true) => 0.45,
            (false, false) => 0.7,
        };
        self.pos + Vec3::new(-mth::sin(yaw) * ahead, up, mth::cos(yaw) * ahead)
    }

    fn walk_to(&mut self, goal: Vec3, speed: f32) {
        self.goal = Some(goal);
        self.route = None;
        self.way = None;
        self.speed = speed;
        self.set_pose(Pose::Stand);
    }

    fn walk_home(&mut self, fire: Vec3) {
        self.walk_to(self.home(), 1.3);
        self.face_toward = (!self.fox).then_some(fire);
    }

    /// Stops all it does and gets to its feet.
    fn stop(&mut self) {
        (self.route, self.goal, self.face_toward, self.settling, self.head_held) = (None, None, None, None, None);
        self.speed_now = 0.0;
        self.set_pose(Pose::Stand);
    }

    fn follow(&mut self, way: Way) {
        (self.route, self.goal, self.way) = (None, None, Some(way));
    }

    /// Takes this frame's step along its way; `other` may stand in it.
    fn step_along(&mut self, dt: f32, other: Vec3) {
        let Some(way) = &mut self.way else { return };
        let last = way.points.len() - 1;
        while way.next < last
            && flat(way.points[way.next] - other).length() < PERSONAL_SPACE
            && flat(way.points[way.next] - self.pos).length() < PERSONAL_SPACE * 1.6
        {
            (way.next, way.best, way.stuck) = (way.next + 1, f32::MAX, 0.0);
        }
        let to = flat(way.points[way.next] - self.pos);
        let distance = to.length();
        if distance < way.best - 0.02 {
            (way.best, way.stuck) = (distance, 0.0);
        } else {
            way.stuck += dt;
            if way.stuck > 1.5 && !way.squeezed && flat(way.points[last] - self.pos).length() > PERSONAL_SPACE * 1.6 {
                (way.squeezed, way.best, way.stuck, self.squeeze) = (true, f32::MAX, 0.0, 1.0);
            } else if way.stuck > 1.5 {
                (self.way, self.speed_now) = (None, 0.0);
                return;
            }
        }
        let want = if way.next == last { way.speed.min((8.0 * distance).sqrt() + 0.3) } else { way.speed };
        self.speed_now += (want - self.speed_now).clamp(-9.0 * dt, 9.0 * dt);
        let step = self.speed_now.max(0.4) * dt;
        if distance > step {
            self.pos += to * (step / distance);
            return;
        }
        self.pos = way.points[way.next].with_y(self.pos.y);
        (way.next, way.best, way.stuck) = (way.next + 1, f32::MAX, 0.0);
        if way.next > last {
            (self.way, self.speed_now) = (None, 0.0);
        }
    }

    /// Flinches, shakes and hides, over whatever it does.
    fn fright(&mut self, dt: f32, player: Vec3, puffs: &mut Vec<Emitter>) {
        let (flinch, shake, peek, t) = (self.alert.flinch(), self.alert.shake(), self.alert.peek(), self.alert.time());
        let mut hop = 0.11 * flinch;
        let (mut ears, mut tuck, mut crouch) = (flinch, 0.0, 0.0);
        if shake > 0.0 {
            hop += 0.025 * mth::sin(t * 31.0).abs() * shake;
            ears = ears.max(0.5 * shake);
            self.head_roll = mth::sin(t * 44.0) * 0.3 * shake;
            self.shake_burst -= dt;
            if shake > 0.25 && self.shake_burst <= 0.0 {
                self.shake_burst = 0.09;
                let from = self.pos + Vec3::Y * (0.42 + self.hop);
                puffs.push(Emitter::new(&SHAKE_OFF, from).scale(if self.fox { 0.8 } else { 1.0 }));
            }
        }
        match self.alert.state() {
            State::Startled => self.head_held = Some(-10.0),
            State::Fleeing => (ears, tuck, crouch) = (ears.max(0.8), 1.0, 0.2),
            State::Hidden => {
                (ears, tuck, crouch) = (ears.max(0.6 * (1.0 - peek)), 1.0, 0.95 * (1.0 - 0.65 * peek));
                self.head_held = Some(lerp(peek, 26.0, -14.0));
                self.look_at = (peek > 0.05).then_some(player + Vec3::Y * 1.5);
                self.wag = 0.0;
            }
            State::Returning => tuck = 0.5,
            State::Idle | State::Shaking => {}
        }
        let fx = &mut self.fx;
        for (value, goal, rate) in [
            (&mut fx.hop, hop, 14.0),
            (&mut fx.pitch, -15.0 * flinch, 14.0),
            (&mut fx.ears, ears, 14.0),
            (&mut fx.tuck, tuck, 6.0),
            (&mut fx.crouch, crouch, 7.0),
        ] {
            *value += (goal - *value) * (dt * rate).min(1.0);
        }
        fx.yaw = mth::sin(t * 36.0) * 16.0 * shake;
        fx.roll = mth::sin(t * 27.0 + 1.0) * 5.0 * shake;
    }

    /// Sits or lies down where it is.
    fn settle(&mut self, fire: Vec3) {
        (self.wag, self.crouch, self.hop, self.pitch) = (0.0, 0.0, 0.0, 0.0);
        let rest = if self.fox { Pose::Sleep } else { Pose::Sit };
        self.look_at = (!self.fox).then_some(fire);
        if self.pose == rest || self.settling == Some(rest) {
            return;
        }
        let off = |toward: Vec3| wrap_degrees(yaw_toward(self.pos, toward) - self.yaw).abs();
        let turns = if self.fox {
            // It curls up facing west, unless that is a long way round.
            let west = self.pos - Vec3::X;
            self.face_toward = (off(west) < 70.0).then_some(west);
            self.face_toward.is_some()
        } else {
            self.face_toward.is_some_and(|toward| off(toward) > 15.0)
        };
        if turns {
            self.settling = Some(rest);
        } else {
            self.set_pose(rest);
        }
    }

    fn turn(&mut self, yaw: f32, dt: f32, rate: f32) {
        // A curled-up fox doesn't spin on the spot.
        if self.pose_blend < 1.0 && [self.from_pose, self.pose].contains(&Pose::Sleep) {
            return;
        }
        let most = 260.0 * dt;
        self.yaw += (wrap_degrees(yaw - self.yaw) * (dt * rate).min(1.0)).clamp(-most, most);
    }

    fn live(&mut self, dt: f32, dice: &mut Dice) {
        if let Some(t) = &mut self.blink {
            *t += dt;
            if *t > 0.14 {
                self.blink = None;
                self.next_blink = dice.between(2.5, 6.5);
            }
        } else if self.pose != Pose::Sleep {
            self.next_blink -= dt;
            if self.next_blink <= 0.0 {
                self.blink = Some(0.0);
            }
        }
        if let Some(t) = &mut self.twitch {
            *t += dt;
            if *t > 0.35 {
                self.twitch = None;
                self.next_twitch = dice.between(2.0, 7.0);
            }
        } else {
            self.next_twitch -= dt;
            if self.next_twitch <= 0.0 {
                self.twitch = Some(0.0);
                self.twitch_left = dice.coin();
            }
        }
    }

    fn twitch_amount(&self) -> f32 {
        let Some(t) = self.twitch.map(|t| t / 0.35) else { return 0.0 };
        if t < 0.3 { t / 0.3 } else { 1.0 - (t - 0.3) / 0.7 }
    }

    /// Takes this frame's step along the run or towards the goal; false when it gave up.
    fn step(&mut self, dt: f32, clock: f32, other: Vec3) -> bool {
        if self.way.is_some() && (self.alert.active() || self.pose_blend >= 1.0 || self.from_pose == Pose::Stand) {
            self.step_along(dt, other);
            return true;
        }
        if let Some(route) = &self.route {
            let t = clock - route.start;
            if t >= 0.0 {
                self.pos = route.at(route.distance_at(t));
                if t > route.duration() {
                    self.route = None;
                    self.speed_now = 0.0;
                }
            } else {
                let yaw = yaw_toward(self.pos, route.at(1.0));
                self.turn(yaw, dt, 8.0);
            }
            return true;
        }
        // It gets to its feet first.
        let Some(goal) = self.goal.filter(|_| self.pose_blend >= 1.0 || self.from_pose == Pose::Stand) else {
            self.speed_now = 0.0;
            return true;
        };
        let way = flat(goal - self.pos);
        let distance = way.length();
        self.stuck = if distance > self.last_distance - 0.002 { self.stuck + dt } else { 0.0 };
        self.last_distance = distance;
        if self.stuck > 0.8 {
            self.goal = None;
            self.stuck = 0.0;
            self.last_distance = f32::MAX;
            self.speed_now = 0.0;
            return false;
        }
        let want = self.speed.min((5.0 * distance).sqrt() + 0.15);
        self.speed_now += (want - self.speed_now).clamp(-6.0 * dt, 3.0 * dt);
        let step = self.speed_now * dt;
        if distance <= step.max(0.01) {
            self.pos = goal.with_y(self.pos.y);
            self.goal = None;
            self.speed_now = 0.0;
            self.last_distance = f32::MAX;
        } else {
            self.pos += way * (step / distance);
        }
        true
    }

    fn advance(&mut self, dt: f32, clock: f32, scene: Scene, other: Vec3, dice: &mut Dice) {
        self.live(dt, dice);
        let before = self.pos;
        self.pose_blend = (self.pose_blend + dt / POSE_BLEND).min(1.0);
        if !self.step(dt, clock, other) {
            return;
        }
        let moved = flat(self.pos - before);
        let distance = moved.length();
        let speed = if dt > 0.0 { distance / dt } else { 0.0 };
        if distance > 1.0e-4 {
            self.turn(yaw_toward(Vec3::ZERO, moved), dt, if speed > 3.0 { 16.0 } else { 10.0 });
        } else if let Some(toward) = self.face_toward.filter(|_| self.pose != Pose::Sleep || self.pose_blend < 1.0) {
            let want = yaw_toward(self.pos, toward);
            self.turn(want, dt, 5.0);
            let near = if self.settling == Some(Pose::Sleep) { 12.0 } else { 15.0 };
            if self.pose != Pose::Sleep
                && wrap_degrees(want - self.yaw).abs() < near
                && let Some(pose) = self.settling.take()
            {
                self.set_pose(pose);
            }
        }

        self.swing += distance * if speed > 3.0 { 3.0 } else { 4.0 };
        self.swing_amount = lerp((dt * 6.0).min(1.0), self.swing_amount, (speed / 3.5).clamp(0.0, 1.0));
        let rest = ease(dt, 8.0);
        let leaping = matches!(scene, Scene::PounceLeap | Scene::DiveLeap | Scene::DiveStuck);
        let fleeing = self.alert.state() == State::Fleeing;
        if scene == Scene::Chase || fleeing {
            let bound = ((speed - 2.0) / 3.0).clamp(0.0, 1.0);
            self.hop = mth::sin(self.swing * 0.6662).abs() * if self.fox { 0.12 } else { 0.09 } * bound;
        } else if !leaping {
            self.hop -= self.hop * rest;
        }
        if !matches!(scene, Scene::Chase | Scene::Pet | Scene::WakeNudge | Scene::DiveAim | Scene::DiveStuck) {
            self.wag = (self.wag - dt * 0.4).max(0.0);
        }
        if !leaping {
            self.pitch -= self.pitch * rest;
            if !matches!(scene, Scene::PounceSneak | Scene::DiveAim) {
                self.crouch -= self.crouch * rest;
            }
        }
        if !matches!(scene, Scene::DiveAim | Scene::Pet) && self.alert.shake() <= 0.0 {
            self.head_roll -= self.head_roll * rest;
        }

        let (mut yaw, mut pitch) = (0.0, 0.0);
        if let Some(target) = self.look_at.filter(|_| self.pose != Pose::Sleep) {
            let eye = self.head();
            yaw = wrap_degrees(yaw_toward(eye, target) - self.yaw).clamp(-65.0, 65.0);
            let away = flat(target - eye).length().max(0.05);
            pitch = (-(target.y - eye.y).atan2(away) / DEG).clamp(-40.0, 40.0);
        }
        let pitch = self.head_held.unwrap_or(pitch);
        let follow = (dt * 6.0).min(1.0);
        self.head_yaw += (yaw - self.head_yaw) * follow;
        self.head_pitch += (pitch - self.head_pitch) * follow;
    }

    fn place(&self) -> Mat4 {
        let fx = &self.fx;
        let mut place = model::stand(self.pos + Vec3::Y * (self.hop + fx.hop), 180.0 - self.yaw + fx.yaw);
        let about = |up: f32, turn: Mat4| Mat4::from_translation(Vec3::Y * up) * turn * Mat4::from_translation(Vec3::Y * -up);
        let pitch = self.pitch + fx.pitch;
        if pitch.abs() > 0.01 {
            place *= about(0.35, Mat4::from_rotation_x(pitch * DEG));
        }
        if fx.roll.abs() > 0.01 {
            place *= about(0.3, Mat4::from_rotation_z(fx.roll * DEG));
        }
        place * model::flip(1.0)
    }

    fn pose_model(&self, model: &mut Model, time: f32) {
        let w = mth::smooth(self.pose_blend);
        let put = |model: &mut Model, pose| {
            model.reset();
            if self.fox { self.pose_fox(model, pose, time) } else { self.pose_wolf(model, pose, time) }
        };
        if w < 1.0 && self.from_pose != self.pose {
            put(model, self.from_pose);
            let from = model.clone();
            put(model, self.pose);
            model.blend(&from, w);
        } else {
            put(model, self.pose);
        }
    }

    /// Swings the legs of a walking animal.
    fn walk(&self, model: &mut Model) {
        let s = self.swing * 0.6662;
        for (leg, off) in [("right_hind_leg", 0.0), ("left_hind_leg", PI), ("right_front_leg", PI), ("left_front_leg", 0.0)] {
            model.part(leg).rot.x = mth::cos(s + off) * 1.4 * self.swing_amount;
        }
    }

    fn pose_wolf(&self, model: &mut Model, pose: Pose, time: f32) {
        if pose == Pose::Sit {
            const FRONT: f32 = 5.811947;
            for (part, x, y, z, rot) in [
                ("upper_body", -1.0, 16.0, -3.0, PI * 0.4),
                ("body", 0.0, 18.0, 0.0, FRAC_PI_4),
                ("right_hind_leg", -2.5, 22.7, 2.0, PI * 1.5),
                ("left_hind_leg", 0.5, 22.7, 2.0, PI * 1.5),
                ("right_front_leg", -2.49, 17.0, -4.0, FRONT),
                ("left_front_leg", 0.51, 17.0, -4.0, FRONT),
            ] {
                *model.part(part) = PartPose { pos: Vec3::new(x, y, z), rot: Vec3::new(rot, 0.0, 0.0) };
            }
            model.part("tail").pos = Vec3::new(-1.0, 21.0, 6.0);
        } else {
            self.walk(model);
        }
        let breath = mth::sin(time * 2.2 + self.phase);
        model.part("body").pos.y += breath * 0.12;
        model.part("upper_body").pos.y += breath * 0.08;
        let head = model.part("head");
        head.rot.x = self.head_pitch * DEG + mth::sin(time * 0.7 + self.phase) * 0.03;
        head.rot.y = self.head_yaw * DEG + mth::sin(time * 0.43 + self.phase * 2.0) * 0.05;
        let twitch = self.twitch_amount() * if self.twitch_left { 0.08 } else { -0.08 };
        model.part("real_head").rot.z = self.head_roll + twitch;
        let tail = model.part("tail");
        tail.rot.x = lerp(self.fx.tuck, 1.25 + 0.25 * self.wag - 0.5 * self.swing_amount, 0.35);
        tail.rot.y = mth::sin(time * 14.0) * 0.55 * self.wag * (1.0 - self.swing_amount * 0.7)
            + mth::sin(time * 1.1 + self.phase) * 0.1 * (1.0 - self.wag);
    }

    fn pose_fox(&self, model: &mut Model, pose: Pose, time: f32) {
        match pose {
            Pose::Sit => {
                for (part, x, y, z, rot) in [
                    ("body", 0.0, 9.0, -3.0, PI / 6.0),
                    ("tail", -4.0, 15.0, -2.0, FRAC_PI_4),
                    ("head", -1.0, 10.0, -0.25, 0.0),
                    ("right_hind_leg", -5.0, 21.5, 6.75, PI * -5.0 / 12.0),
                    ("left_hind_leg", -1.0, 21.5, 6.75, PI * -5.0 / 12.0),
                ] {
                    *model.part(part) = PartPose { pos: Vec3::new(x, y, z), rot: Vec3::new(rot, 0.0, 0.0) };
                }
                model.part("right_front_leg").rot.x = -PI / 12.0;
                model.part("left_front_leg").rot.x = -PI / 12.0;
            }
            Pose::Sleep => {
                let body = model.part("body");
                body.rot.z = -FRAC_PI_2;
                body.pos = Vec3::new(0.0, 21.0 + mth::sin(time * 1.4 + self.phase) * 0.15, -6.0);
                model.part("tail").rot.x = PI * -5.0 / 6.0;
                *model.part("head") = PartPose {
                    pos: Vec3::new(1.0, 19.49, -3.0),
                    rot: Vec3::new(0.0, PI * -2.0 / 3.0, mth::cos(time * 0.54) / 22.0),
                };
                for leg in LEGS {
                    let part = model.part(leg);
                    part.pos = Vec3::new(part.pos.x * 0.5, 20.0, -5.0);
                    part.rot.x = -FRAC_PI_2;
                    model.hide(leg);
                }
                return;
            }
            Pose::Stand => {
                self.walk(model);
                let c = self.crouch.max(self.fx.crouch);
                let body = model.part("body");
                body.pos.y += 2.5 * c;
                body.rot.x += 0.1 * c;
                model.part("head").pos.y += 2.5 * c;
                for (leg, by) in LEGS.into_iter().zip([0.5, 0.5, -0.4, -0.4]) {
                    model.part(leg).rot.x += by * c;
                }
                model.part("tail").rot.x = -0.05235988 + 0.35 * self.swing_amount;
            }
        }
        model.part("body").pos.y += mth::sin(time * 2.4 + self.phase) * 0.1;
        let head = model.part("head");
        head.rot = Vec3::new(
            self.head_pitch * DEG + mth::sin(time * 0.8 + self.phase) * 0.03,
            self.head_yaw * DEG + mth::sin(time * 0.5 + self.phase * 2.0) * 0.05,
            self.head_roll,
        );
        let flick = self.twitch_amount() * 0.45;
        let (ear, flick) = if self.twitch_left { ("left_ear", -flick) } else { ("right_ear", flick) };
        model.part(ear).rot.z += flick;
        for ear in ["left_ear", "right_ear"] {
            model.part(ear).rot.x += 0.7 * self.fx.ears;
        }
        let sway = mth::sin(time * 11.0) * 0.45 * self.wag + mth::sin(time * 1.2 + self.phase) * 0.12 * (1.0 - self.wag);
        let tail = model.part("tail");
        tail.rot.x += 0.9 * self.fx.tuck;
        tail.rot.z = sway;
        // Swings about the tail's middle, not its corner.
        tail.pos.x += 4.0 - 4.0 * mth::cos(sway);
        tail.pos.y -= 4.0 * mth::sin(sway) + 2.0 * mth::sin(sway).abs();
    }
}

const LEGS: [&str; 4] = ["right_hind_leg", "left_hind_leg", "right_front_leg", "left_front_leg"];

fn flat(v: Vec3) -> Vec3 {
    v.with_y(0.0)
}

fn yaw_toward(from: Vec3, to: Vec3) -> f32 {
    (from.x - to.x).atan2(to.z - from.z) / DEG
}

/// `distance` from `target`, on `from`'s side.
fn beside(target: Vec3, from: Vec3, distance: f32) -> Vec3 {
    let away = flat(from - target);
    let away = if away.length_squared() < 1.0e-4 { Vec3::X } else { away.normalize() };
    target + away * distance
}

/// A run along a smooth curve: off fast, slowing to a trot at the end.
struct Route {
    points: Vec<Vec3>,
    /// How far along each point is.
    lengths: Vec<f32>,
    start: f32,
    top: f32,
}

const ACCEL: f32 = 11.0;
const DECEL: f32 = 3.5;
const TROT: f32 = 1.2;

impl Route {
    fn new(from: Vec3, chase: &Chase, animal: usize, start: f32, top: f32) -> Self {
        let mut keys = vec![flat(from)];
        keys.extend(chase.round.iter().chain(chase.back[animal]).map(|&[x, z]| spot(x, z)));
        keys.push(HOMES[animal]);
        let key = |i: usize| keys[i.min(keys.len() - 1)];
        let mut points = Vec::new();
        for i in 0..keys.len() - 1 {
            let [p0, p1, p2, p3] = [key(i.saturating_sub(1)), key(i), key(i + 1), key(i + 2)];
            points.extend((0..12).map(|k| {
                let t = k as f32 / 12.0;
                spot(mth::catmull(p0.x, p1.x, p2.x, p3.x, t), mth::catmull(p0.z, p1.z, p2.z, p3.z, t))
            }));
        }
        points.push(HOMES[animal]);
        let mut total = 0.0;
        let mut lengths = vec![0.0];
        lengths.extend(points.windows(2).map(|p| {
            total += p[0].distance(p[1]);
            total
        }));
        Self { points, lengths, start, top }
    }

    fn length(&self) -> f32 {
        self.lengths[self.lengths.len() - 1]
    }

    fn at(&self, along: f32) -> Vec3 {
        let along = along.clamp(0.0, self.length());
        let i = self.lengths.partition_point(|&l| l < along).clamp(1, self.points.len() - 1);
        let (a, b) = (self.lengths[i - 1], self.lengths[i]);
        let f = if b > a { (along - a) / (b - a) } else { 0.0 };
        self.points[i - 1].lerp(self.points[i], f)
    }

    /// Seconds and blocks of the start, the full run and the slowing down.
    fn stages(&self) -> [[f32; 2]; 3] {
        let top = self.top;
        let ramp = top / ACCEL;
        let ramp_length = ACCEL / 2.0 * ramp * ramp;
        let slow = (top - TROT) / DECEL;
        let slow_length = (top + TROT) * 0.5 * slow;
        let run = (self.length() - ramp_length - slow_length - 1.6).max(0.0);
        [[ramp, ramp_length], [run / top, run], [slow, slow_length]]
    }

    fn distance_at(&self, t: f32) -> f32 {
        let [[ramp, ramp_length], [run, run_length], [slow, slow_length]] = self.stages();
        if t < ramp {
            return ACCEL / 2.0 * t * t;
        }
        if t < ramp + run {
            return ramp_length + self.top * (t - ramp);
        }
        let d = t - ramp - run;
        let before = ramp_length + run_length;
        if d < slow {
            before + self.top * d - DECEL / 2.0 * d * d
        } else {
            self.length().min(before + slow_length + TROT * (d - slow))
        }
    }

    fn duration(&self) -> f32 {
        let stages = self.stages();
        let rest = (self.length() - stages.iter().map(|s| s[1]).sum::<f32>()).max(0.0);
        stages.iter().map(|s| s[0]).sum::<f32>() + rest / TROT
    }
}

struct Leap {
    from: Vec3,
    to: Vec3,
    time: f32,
    height: f32,
}

/// The models they are drawn with, if this game has them.
#[derive(Clone)]
pub struct Bodies {
    pub wolf: Model,
    pub fox: Model,
}

/// What the wolf and the fox add to the picture. Each has its own light and texture.
#[derive(Default)]
pub struct Drawn {
    pub wolf: Vec<Vertex>,
    pub fox: Vec<Vertex>,
    pub fox_asleep: bool,
}

pub struct Animals {
    pets: [Animal; 2],
    scene: Scene,
    scene_time: f32,
    clock: f32,
    next_event: f32,
    next_pet: f32,
    pets_allowed: bool,
    next_wander: f32,
    next_glance: f32,
    petted: Option<usize>,
    leap: Leap,
    fire: Vec3,
    player: Vec3,
    camera: Vec3,
    camp: Camp,
    dice: Dice,
    /// Snow thrown up since `take_puffs`.
    puffs: Vec<Emitter>,
    /// The fox has pulled itself out of the snow.
    splashed: bool,
}

impl Animals {
    pub fn new(fire: Vec3, player: Vec3, camera: Vec3, [solid, floor]: [HashSet<[i32; 2]>; 2]) -> Self {
        let mut dice = Dice::new();
        let fire = flat(fire);
        let mut wolf = Animal::new(false, HOMES[WOLF], 210.0, Pose::Sit, dice.between(0.0, 10.0));
        wolf.look_at = Some(fire);
        let fox = Animal::new(true, HOMES[FOX], 90.0, Pose::Sleep, dice.between(0.0, 10.0));
        Self {
            pets: [wolf, fox],
            scene: Scene::Idle,
            scene_time: 0.0,
            clock: 0.0,
            next_event: dice.between(12.0, 20.0),
            next_pet: dice.between(30.0, 60.0),
            pets_allowed: true,
            next_wander: dice.between(8.0, 14.0),
            next_glance: 3.0,
            petted: None,
            leap: Leap { from: Vec3::ZERO, to: Vec3::ZERO, time: 1.0, height: 0.0 },
            fire,
            player,
            camera,
            camp: Camp { solid, floor, close_up: None },
            dice,
            puffs: Vec::new(),
            splashed: false,
        }
    }

    /// The head of the animal being petted.
    pub fn petted(&self) -> Option<Vec3> {
        self.petted.filter(|_| self.scene == Scene::Pet).map(|a| self.pets[a].head())
    }

    /// The head of the animal coming to be petted.
    pub fn approaching(&self) -> Option<Vec3> {
        self.petted.filter(|_| self.scene == Scene::PetApproach).map(|a| self.pets[a].head())
    }

    /// The snow the animals threw up since the last call.
    pub fn take_puffs(&mut self) -> Vec<Emitter> {
        std::mem::take(&mut self.puffs)
    }

    fn snow_puff(&mut self) {
        self.puffs.push(Emitter::new(&SNOW_PUFF, self.pets[FOX].pos + Vec3::Y * 0.1));
    }

    fn enter(&mut self, scene: Scene) {
        self.scene = scene;
        self.scene_time = 0.0;
    }

    pub fn update(&mut self, dt: f32, ground: Option<&Ground>) {
        self.clock += dt;
        self.scene_time += dt;
        for a in 0..2 {
            self.frighten(a, dt, ground);
        }
        if !matches!(self.scene, Scene::Idle | Scene::Home) && self.scene_time > 40.0 {
            // Something held them up: start over.
            for a in self.pets.iter_mut().filter(|a| !a.alert.active()) {
                (a.hop, a.pitch, a.crouch, a.head_held) = (0.0, 0.0, 0.0, None);
                a.walk_to(a.home(), 1.3);
            }
            self.petted = None;
            self.enter(Scene::Home);
        }
        self.play(dt);
        let mut others = [self.pets[FOX].pos, self.pets[WOLF].pos];
        for (i, a) in self.pets.iter_mut().enumerate() {
            a.advance(dt, self.clock, self.scene, others[i], &mut self.dice);
            others[1 - i] = a.pos;
        }
        self.keep_apart(dt);
        for a in &mut self.pets {
            if a.hop <= 0.3 {
                push_out(&self.camp.solid, a);
            }
        }
    }

    /// What a snowball can hit of them.
    pub fn balls(&self) -> [Ball; 2] {
        std::array::from_fn(|i| {
            let a = &self.pets[i];
            let up = match (a.pose == Pose::Sleep, a.fox) {
                (true, _) => 0.22,
                (_, true) => 0.36,
                _ => 0.45,
            };
            let at = a.pos + Vec3::Y * (a.hop + a.fx.hop + up - 0.12 * a.fx.crouch);
            Ball { animal: i, at, radius: if a.fox { 0.38 } else { 0.48 } }
        })
    }

    pub fn hear(&mut self, news: News) {
        match news {
            News::Near(a) => self.pets[a].alert.provoke(),
            News::Hit(a) => {
                self.pets[a].alert.hit();
                self.pets[a].stop();
                self.pets[a].way = None;
                if !matches!(self.scene, Scene::Idle | Scene::Home) {
                    let other = &mut self.pets[1 - a];
                    if !other.alert.active() {
                        other.stop();
                        other.walk_home(self.fire);
                    }
                    self.petted = None;
                    self.enter(Scene::Home);
                }
                self.next_event = self.next_event.max(12.0);
                self.next_pet = self.next_pet.max(15.0);
            }
        }
    }

    fn frighten(&mut self, i: usize, dt: f32, ground: Option<&Ground>) {
        self.pets[i].alert.update(dt);
        while let Some(state) = self.pets[i].alert.take_change() {
            self.enter_alert(i, state, ground);
        }
        if self.pets[i].way.is_none() {
            self.pets[i].alert.arrived();
            while let Some(state) = self.pets[i].alert.take_change() {
                self.enter_alert(i, state, ground);
            }
        }
        self.pets[i].fright(dt, self.player, &mut self.puffs);
    }

    fn enter_alert(&mut self, i: usize, state: State, ground: Option<&Ground>) {
        let a = &mut self.pets[i];
        match state {
            State::Startled => {
                a.stop();
                (a.way, a.wag) = (None, 0.0);
                a.look_at = Some(self.player + Vec3::Y * 1.5);
            }
            State::Shaking => {
                a.shake_burst = 0.0;
                effects::play("animal.shake", if a.fox { "fox" } else { "wolf" }, (a.pos + Vec3::Y * 0.4).into());
            }
            State::Fleeing => {
                (a.look_at, a.face_toward, a.wag) = (None, None, 0.0);
                a.set_pose(Pose::Stand);
                let walkable = |c| self.camp.walkable(c);
                let way = ground.and_then(|ground| alert::hide(&walkable, ground, a.pos, self.player, self.fire));
                match way.and_then(|way| Way::new(way, if a.fox { 5.8 } else { 5.2 })) {
                    Some(way) => a.follow(way),
                    None => a.alert.arrived(),
                }
            }
            State::Hidden => {
                (a.way, a.goal, a.speed_now, a.wag, a.look_at) = (None, None, 0.0, 0.0, None);
                a.face_toward = Some(self.player);
                if !a.fox {
                    a.set_pose(Pose::Sit);
                }
            }
            State::Returning => {
                (a.look_at, a.face_toward) = (None, None);
                a.set_pose(Pose::Stand);
                if let Some(way) = self.camp.way(a.pos, a.home()) {
                    a.follow(way);
                } else {
                    a.walk_to(a.home(), 2.0);
                    a.alert.arrived();
                }
            }
            State::Idle => {
                (a.look_at, a.head_held) = (None, None);
                if a.way.is_none() {
                    a.walk_to(a.home(), 1.3);
                }
                a.face_toward = (!a.fox).then_some(self.fire);
                if self.scene == Scene::Idle {
                    self.enter(Scene::Home);
                }
            }
        }
    }

    /// The camera comes close to the player: the two leave its view and stay out of it.
    pub fn set_close_up(&mut self, on: bool) {
        if self.camp.close_up.is_some() == on {
            return;
        }
        self.camp.close_up = on.then_some([self.player, self.camera]);
        if !on {
            return;
        }
        let settled = matches!(self.scene, Scene::Idle | Scene::Howl);
        let mut moved = false;
        for a in self.pets.iter_mut().filter(|a| !a.alert.active()) {
            if settled && a.arrived() && !self.camp.in_view(a.pos) {
                continue;
            }
            moved = true;
            let at_home = a.pos.distance(a.home()) < 0.3;
            if at_home && a.arrived() && a.pose == (if a.fox { Pose::Sleep } else { Pose::Sit }) {
                continue;
            }
            a.stop();
            a.look_at = None;
            a.face_toward = (!a.fox).then_some(self.fire);
            if !at_home {
                match self.camp.way(a.pos, a.home()) {
                    Some(way) => a.follow(way),
                    None => a.walk_to(a.home(), 2.0),
                }
            }
        }
        if moved {
            self.petted = None;
            self.enter(Scene::Home);
        }
    }

    /// Puts both at rest while nobody sees them.
    pub fn park(&mut self) {
        for a in self.pets.iter_mut().filter(|a| !a.alert.active()) {
            a.stop();
            a.way = None;
            a.look_at = (!a.fox).then_some(self.fire);
            a.face_toward = a.look_at;
            a.pos = if a.fox { HOMES[FOX] } else { WANDER[2] };
            a.yaw = if a.fox { 90.0 } else { yaw_toward(a.pos, self.fire) };
            a.pose = if a.fox { Pose::Sleep } else { Pose::Sit };
            (a.from_pose, a.pose_blend) = (a.pose, 1.0);
            (a.wag, a.crouch, a.hop, a.pitch, a.head_roll, a.swing_amount) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        }
        self.petted = None;
        self.enter(Scene::Idle);
    }

    fn play(&mut self, dt: f32) {
        let t = self.scene_time;
        let [wolf, fox] = &mut self.pets;
        match self.scene {
            Scene::Idle => self.idle(dt),
            Scene::WakeApproach => {
                if wolf.goal.is_some() {
                    wolf.goal = Some(beside(fox.pos, wolf.pos, 0.85));
                }
                if wolf.arrived() {
                    wolf.face_toward = Some(fox.pos);
                    wolf.look_at = Some(fox.pos);
                    self.enter(Scene::WakeNudge);
                }
            }
            Scene::WakeNudge => {
                wolf.head_held = Some(40.0 + mth::sin(t * 9.0) * 6.0);
                wolf.wag = 1.0;
                if t > 1.2 {
                    wolf.head_held = None;
                    fox.set_pose(Pose::Sit);
                    fox.face_toward = Some(wolf.pos);
                    fox.look_at = Some(wolf.head());
                    self.enter(Scene::WakeUp);
                }
            }
            Scene::WakeUp => {
                if t > 0.6 {
                    fox.set_pose(Pose::Stand);
                }
                if t > 1.1 {
                    self.start_chase();
                }
            }
            Scene::PounceWake => {
                if t > 0.7 {
                    fox.walk_to(beside(wolf.pos, fox.pos, 1.7), 0.8);
                    fox.look_at = Some(wolf.pos);
                    self.enter(Scene::PounceSneak);
                }
            }
            Scene::PounceSneak => {
                fox.crouch = (fox.crouch + dt * 3.0).min(1.0);
                fox.wag = 0.6;
                if !fox.arrived() {
                    self.scene_time = 0.0;
                } else {
                    fox.face_toward = Some(wolf.pos);
                    if t > 0.4 {
                        let to = beside(wolf.pos, fox.pos, 0.55);
                        self.begin_leap(to, 0.55, 0.7);
                        self.enter(Scene::PounceLeap);
                    }
                }
            }
            Scene::PounceLeap => {
                fox.crouch = (fox.crouch - dt * 5.0).max(0.0);
                if self.leap() {
                    let [wolf, fox] = &mut self.pets;
                    wolf.set_pose(Pose::Stand);
                    wolf.look_at = Some(fox.pos);
                    self.start_chase();
                }
            }
            Scene::Chase => {
                let running = self.pets.iter().any(|a| a.route.is_some());
                for a in self.pets.iter_mut().filter(|a| a.route.is_none()) {
                    if !a.fox {
                        a.face_toward = Some(self.fire);
                    }
                    a.settle(self.fire);
                }
                if !running {
                    self.enter(Scene::Home);
                }
            }
            Scene::Home => {
                for a in self.pets.iter_mut().filter(|a| !a.alert.active() && a.arrived()) {
                    a.settle(self.fire);
                }
                if self.pets.iter().all(|a| a.alert.active() || a.arrived()) {
                    self.enter(Scene::Idle);
                }
            }
            Scene::DiveGo => {
                if fox.arrived() {
                    let side = if fox.pos.x < 0.0 { 1.0 } else { -1.0 };
                    fox.face_toward = Some(flat(fox.pos) + spot(side, -0.3));
                    self.enter(Scene::DiveAim);
                }
            }
            Scene::DiveAim => {
                fox.crouch = (fox.crouch + dt * 2.5).min(1.0);
                fox.head_held = Some(30.0);
                fox.head_roll = mth::sin(t * 3.0) * 0.25;
                fox.wag = 0.8;
                if t > 1.4 {
                    fox.head_roll = 0.0;
                    fox.head_held = Some(50.0);
                    let yaw = fox.yaw * DEG;
                    let to = fox.pos + spot(-mth::sin(yaw), mth::cos(yaw)) * 1.6;
                    self.begin_leap(to, 0.75, 1.2);
                    self.enter(Scene::DiveLeap);
                }
            }
            Scene::DiveLeap => {
                fox.crouch = (fox.crouch - dt * 5.0).max(0.0);
                let p = (t / self.leap.time).clamp(0.0, 1.0);
                fox.pitch = lerp(p * p, -20.0, 75.0);
                if self.leap() {
                    self.pets[FOX].hop = -0.32;
                    self.splashed = false;
                    self.snow_puff();
                    self.enter(Scene::DiveStuck);
                }
            }
            Scene::DiveStuck => {
                fox.wag = 1.0;
                if t > 1.4 {
                    fox.head_held = None;
                    fox.walk_to(HOMES[FOX], 1.3);
                    fox.face_toward = None;
                    self.enter(Scene::Home);
                } else if t > 1.1 {
                    let k = ease(dt, 10.0);
                    fox.hop -= fox.hop * k;
                    fox.pitch -= fox.pitch * k;
                    if !std::mem::replace(&mut self.splashed, true) {
                        self.snow_puff();
                    }
                } else {
                    fox.pitch = 75.0 + mth::sin(t * 14.0) * 4.0;
                }
            }
            Scene::Howl => {
                wolf.look_at = None;
                let up = (t / 0.5).clamp(0.0, 1.0) * ((3.4 - t) / 0.5).clamp(0.0, 1.0);
                wolf.head_held = Some(-62.0 * up + mth::sin(t * 20.0) * 2.0 * up);
                if t > 3.4 {
                    wolf.head_held = None;
                    wolf.look_at = Some(self.fire);
                    self.enter(Scene::Idle);
                }
            }
            Scene::PetApproach => {
                let Some(a) = self.petted.map(|a| &mut self.pets[a]) else { return };
                if a.arrived() {
                    a.face_toward = Some(self.player);
                    a.settling = Some(Pose::Sit);
                    self.enter(Scene::Pet);
                }
            }
            Scene::Pet => {
                let Some(a) = self.petted.map(|a| &mut self.pets[a]) else { return };
                a.look_at = Some(self.player + Vec3::Y * 1.5);
                a.wag = 1.0;
                a.head_roll = mth::sin(t * 1.3) * 0.18;
                if t > style::worn().petting.time {
                    a.head_roll = 0.0;
                    a.head_held = None;
                    a.look_at = None;
                    a.walk_home(self.fire);
                    self.enter(Scene::PetHome);
                }
            }
            Scene::PetHome => {
                if self.petted.is_none_or(|a| self.pets[a].arrived()) {
                    self.petted = None;
                    self.enter(Scene::Home);
                }
            }
        }
    }

    fn idle(&mut self, dt: f32) {
        for timer in [&mut self.next_event, &mut self.next_pet, &mut self.next_wander, &mut self.next_glance] {
            *timer -= dt;
        }
        let dice = &mut self.dice;
        let [wolf, fox] = &mut self.pets;
        if self.next_glance <= 0.0 {
            self.next_glance = dice.between(2.5, 6.5);
            if wolf.arrived() && !wolf.alert.active() {
                let pick = dice.float();
                wolf.look_at = Some(if pick < 0.4 {
                    self.fire
                } else if pick < 0.7 {
                    self.camera
                } else {
                    fox.pos
                });
            }
        }
        let calm = !wolf.alert.active() && !fox.alert.active();
        if self.next_pet <= 0.0 {
            let pick = dice.below(2);
            if self.pets_allowed && !self.pets[pick].alert.active() {
                self.start_pet(pick);
            } else {
                self.next_pet = 3.0;
            }
        } else if self.next_event <= 0.0 && calm && wolf.arrived() && fox.arrived() {
            self.next_event = dice.between(14.0, 28.0);
            match dice.below(5) {
                _ if self.camp.close_up.is_some() => {
                    wolf.set_pose(Pose::Sit);
                    self.enter(Scene::Howl);
                }
                0 | 1 => {
                    wolf.walk_to(beside(fox.pos, wolf.pos, 0.85), 1.6);
                    wolf.look_at = Some(fox.pos);
                    self.enter(Scene::WakeApproach);
                }
                2 => {
                    fox.set_pose(Pose::Sit);
                    fox.face_toward = Some(wolf.pos);
                    fox.look_at = Some(wolf.pos);
                    self.enter(Scene::PounceWake);
                }
                3 => {
                    fox.walk_to(DIVES[dice.below(DIVES.len())], 1.4);
                    self.enter(Scene::DiveGo);
                }
                _ => {
                    wolf.set_pose(Pose::Sit);
                    self.enter(Scene::Howl);
                }
            }
        } else if self.next_wander <= 0.0 && wolf.arrived() && !wolf.alert.active() {
            self.next_wander = dice.between(8.0, 16.0);
            let to = WANDER[dice.below(WANDER.len())];
            if to.distance(wolf.pos) > 0.3 && !self.camp.in_view(to) {
                wolf.walk_to(to, 1.1);
                wolf.face_toward = Some(self.fire);
            }
        }
        for a in self.pets.iter_mut().filter(|a| !a.alert.active()) {
            if a.arrived() && a.pose == Pose::Stand && a.settling != Some(Pose::Sleep) {
                a.settle(self.fire);
            }
        }
    }

    fn start_chase(&mut self) {
        let chase = &CHASES[self.dice.below(CHASES.len())];
        for (i, a) in self.pets.iter_mut().enumerate() {
            let (after, top) = if a.fox { (0.0, 6.5) } else { (0.5, 6.2) };
            a.route = Some(Route::new(a.pos, chase, i, self.clock + after, top));
            a.goal = None;
            a.set_pose(Pose::Stand);
            (a.look_at, a.face_toward, a.crouch, a.wag) = (None, None, 0.0, 1.0);
        }
        self.enter(Scene::Chase);
    }

    /// Nobody is petted while the player is busy elsewhere.
    pub fn allow_pets(&mut self, allowed: bool) {
        if self.pets_allowed == allowed {
            return;
        }
        self.pets_allowed = allowed;
        if allowed {
            self.next_pet = self.next_pet.max(8.0);
        } else if matches!(self.scene, Scene::PetApproach | Scene::Pet) && let Some(a) = self.petted.map(|a| &mut self.pets[a]) {
            (a.head_roll, a.head_held, a.look_at) = (0.0, None, None);
            a.walk_home(self.fire);
            self.enter(Scene::PetHome);
        }
    }

    fn start_pet(&mut self, which: usize) {
        if !self.pets_allowed {
            return;
        }
        self.next_pet = self.dice.between(30.0, 60.0);
        for a in self.pets.iter_mut().filter(|a| !a.alert.active()) {
            a.head_held = None;
        }
        let other = &mut self.pets[1 - which];
        let rest = if other.fox { Pose::Sleep } else { Pose::Sit };
        if !other.alert.active() && (other.pose != rest || other.route.is_some()) {
            other.walk_home(self.fire);
        }
        self.petted = Some(which);
        let a = &mut self.pets[which];
        a.walk_to(flat(self.player) + spot(-0.95, 0.4), if a.fox { 1.5 } else { 1.4 });
        a.look_at = Some(self.player + Vec3::Y * 1.5);
        a.face_toward = Some(self.player);
        self.enter(Scene::PetApproach);
    }

    /// Calls the animal under the pointer to the player; false when there is none.
    pub fn click(&mut self, origin: Vec3, way: Vec3) -> bool {
        let near = |a: &Animal| {
            let up = a.hop + if a.pose == Pose::Sleep { 0.25 } else { 0.45 };
            let to = a.pos + Vec3::Y * up - origin;
            let along = to.dot(way);
            let radius: f32 = if a.fox { 0.45 } else { 0.55 };
            let off = (to.length_squared() - along * along) / (radius * radius);
            (along > 0.0 && off < 1.0).then_some(off)
        };
        let hit = (0..2).filter_map(|i| Some((i, near(&self.pets[i])?))).min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((hit, _)) = hit else { return false };
        if !self.pets[hit].alert.active() && !matches!(self.scene, Scene::PetApproach | Scene::Pet) {
            self.start_pet(hit);
        }
        true
    }

    fn begin_leap(&mut self, to: Vec3, time: f32, height: f32) {
        let fox = &mut self.pets[FOX];
        self.leap = Leap { from: fox.pos, to: flat(to), time, height };
        fox.goal = None;
        fox.route = None;
        fox.set_pose(Pose::Stand);
    }

    /// Carries the fox through its leap; true when it lands.
    fn leap(&mut self) -> bool {
        let Leap { from, to, time, height } = self.leap;
        let fox = &mut self.pets[FOX];
        let p = (self.scene_time / time).clamp(0.0, 1.0);
        fox.pos = flat(from.lerp(to, p));
        fox.hop = 4.0 * height * p * (1.0 - p);
        fox.yaw = yaw_toward(from, to);
        fox.swing_amount = 0.0;
        p >= 1.0
    }

    fn keep_apart(&mut self, dt: f32) {
        let squeezes = self.pets.iter().any(|a| a.squeeze > 0.0);
        let [wolf, fox] = &mut self.pets;
        for a in [&mut *wolf, &mut *fox] {
            a.squeeze = (a.squeeze - dt).max(0.0);
        }
        if squeezes || matches!(self.scene, Scene::WakeNudge | Scene::PounceLeap) {
            (wolf.slide, fox.slide) = (0.0, 0.0);
            return;
        }
        let apart = flat(fox.pos - wolf.pos);
        let distance = apart.length();
        if distance >= PERSONAL_SPACE {
            if distance >= PERSONAL_SPACE + 0.1 {
                (wolf.slide, fox.slide) = (0.0, 0.0);
            }
            return;
        }
        let (way, push) = if distance < 1.0e-4 {
            (Vec3::X, PERSONAL_SPACE - 1.0)
        } else {
            (apart / distance, PERSONAL_SPACE - distance)
        };
        let rests = |a: &Animal| a.arrived() && (a.pose != Pose::Stand || a.settling.is_some());
        let share = if rests(fox) {
            0.0
        } else if rests(wolf) {
            1.0
        } else {
            0.5
        };
        fox.pos += way * push * share;
        wolf.pos -= way * push * (1.0 - share);
        go_round(&self.camp, fox, wolf.pos, way, dt);
        go_round(&self.camp, wolf, fox.pos, -way, dt);
    }

    pub fn wolf_at(&self) -> Vec3 {
        self.pets[WOLF].pos
    }

    pub fn fox_at(&self) -> Vec3 {
        self.pets[FOX].pos
    }

    pub fn draw(&self, bodies: &mut Bodies, time: f32, camera: Vec3) -> Drawn {
        let mut out = Drawn::default();
        // One that runs through the camera would fill the screen with its inside.
        let clear = |a: &Animal| {
            let off = a.pos - camera;
            flat(off).length() >= NEAR_CAMERA || (off.y + a.hop + 0.4).abs() >= NEAR_CAMERA
        };
        let [wolf, fox] = &self.pets;
        if clear(wolf) {
            wolf.pose_model(&mut bodies.wolf, time);
            bodies.wolf.draw(wolf.place(), &mut out.wolf);
            if wolf.blink.is_some() {
                let head = wolf.place() * bodies.wolf.place("real_head");
                eyelids(head, &mut out.wolf);
            }
        }
        if clear(fox) {
            fox.pose_model(&mut bodies.fox, time);
            bodies.fox.draw(fox.place(), &mut out.fox);
            let w = mth::smooth(fox.pose_blend);
            let asleep = [(fox.pose, w), (fox.from_pose, 1.0 - w)];
            let asleep: f32 = asleep.iter().filter(|(p, _)| *p == Pose::Sleep).map(|(_, w)| w).sum();
            out.fox_asleep = asleep > 0.85 || fox.blink.is_some();
        }
        out
    }
}

/// The wolf's texture has no closed eyes: its fur covers them.
fn eyelids(head: Mat4, out: &mut Vec<Vertex>) {
    for x in [-2.0, -1.0, 2.0, 3.0] {
        let from = out.len();
        let lid = model::Limb { min: [x, -1.0, -2.02], size: [1.0, 1.0, 0.0], uv: [6.0, 7.0], grow: 0.0 };
        lid.draw(head, Bend::default(), out);
        // The wolf's sheet is half as high as the player's.
        for vertex in &mut out[from..] {
            vertex.uv[1] *= 2.0;
        }
    }
}

/// Slides round the other, which is the opposite way of `off`, when it stands in the way.
fn go_round(camp: &Camp, a: &mut Animal, other: Vec3, off: Vec3, dt: f32) {
    let Some(to) = a.way.as_ref().map(|way| way.points[way.next]) else { return a.slide = 0.0 };
    let against = -flat(to - a.pos).normalize_or_zero().dot(off);
    if against <= 0.0 || flat(to - other).length() < PERSONAL_SPACE {
        return;
    }
    let beside = |side: f32| spot(-off.z, off.x) * side;
    if a.slide == 0.0 {
        let room = |side: f32| {
            let p = (a.pos + beside(side) * 0.6).floor();
            camp.walkable([p.x as i32, p.z as i32])
        };
        let to = to - a.pos;
        let side = if to.z * off.x - to.x * off.z >= 0.0 { 1.0 } else { -1.0 };
        a.slide = if !room(side) && room(-side) { -side } else { side };
    }
    a.pos += beside(a.slide) * (a.speed_now.max(0.4) * dt * against);
}

/// Moves an animal out of any block it stands in.
fn push_out(solid: &HashSet<[i32; 2]>, a: &mut Animal) {
    let r = if a.fox { 0.3 } else { 0.36 };
    for _ in 0..2 {
        let [x0, x1, z0, z1] = [a.pos.x - r, a.pos.x + r, a.pos.z - r, a.pos.z + r].map(|v| v.floor() as i32);
        for (x, z) in (x0..=x1).flat_map(|x| (z0..=z1).map(move |z| (x, z))) {
            if !solid.contains(&[x, z]) {
                continue;
            }
            let (bx, bz) = (x as f32, z as f32);
            let off = flat(a.pos) - spot(a.pos.x.clamp(bx, bx + 1.0), a.pos.z.clamp(bz, bz + 1.0));
            let distance = off.length();
            if distance >= r {
                continue;
            }
            if distance >= 1.0e-4 {
                a.pos += off * ((r - distance) / distance);
                continue;
            }
            // Its middle is inside: out by the nearest side.
            let sides = [a.pos.x - bx, bx + 1.0 - a.pos.x, a.pos.z - bz, bz + 1.0 - a.pos.z];
            let nearest = (0..4).min_by(|&i, &j| sides[i].total_cmp(&sides[j]));
            match nearest {
                Some(0) => a.pos.x = bx - r,
                Some(1) => a.pos.x = bx + 1.0 + r,
                Some(2) => a.pos.z = bz - r,
                _ => a.pos.z = bz + 1.0 + r,
            }
        }
    }
}
