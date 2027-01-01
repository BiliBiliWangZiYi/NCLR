// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The signed-in player in the scene: looks about, strikes poses, waves and pets the animals.
use super::{
    fnr_dreams_camera::Pose as Look,
    fnr_dreams_clips::{self as clips, Animator, Frame},
    fnr_dreams_face::{self as face, Layers},
    fnr_dreams_fx::Vertex,
    fnr_dreams_model::{self as model, Bend, Limb, Paint, Pose},
    fnr_dreams_mth::{self as mth, DEG, Dice, ease, lerp, wrap_degrees},
    fnr_dreams_particles::{BREAK, Emitter, PACK},
    fnr_dreams_style::{self as style, Petting, SNOW, Stance, Style},
    fnr_dreams_throw::{self as throw, Aim, Ball, Ground, Hand, Phase, Plan, Session},
};
use glam::{EulerRot, Mat4, Quat, Vec3};
use mod_dreamsmenu::face::{Face, Mood, Shown};

pub const SCALE: f32 = 0.9375;
const EYE_HEIGHT: f32 = 1.62;
/// Blocks the spine curves for each degree the body leans.
const SPINE_PER_LEAN: f32 = 1.5;

// Parts of the body, right before left; the four limbs also number their bends.
const RIGHT_ARM: usize = 0;
const LEFT_ARM: usize = 1;
const RIGHT_LEG: usize = 2;
const LEFT_LEG: usize = 3;
const HEAD: usize = 4;
const BODY: usize = 5;
const SPINE: usize = 4;

/// What the player wears.
#[derive(Clone, Copy, PartialEq)]
pub struct Worn {
    pub slim: bool,
    pub cape: bool,
    pub hat: bool,
    pub jacket: bool,
    /// Right arm, left arm, right leg, left leg.
    pub outer: [bool; 4],
}

pub struct Posed {
    parts: [Pose; 6],
    bends: [Bend; 5],
}

/// The player tumbling through space.
#[derive(Default)]
pub struct Flight {
    pub center: Vec3,
    pub turn: Quat,
    /// How much longer they are along their way.
    pub stretch: f32,
    /// The turns of the right arm, the left arm, the right leg, the left leg and the head.
    pub limbs: [Vec3; 5],
    /// In degrees.
    pub elbow: f32,
    pub knee: f32,
    pub spine: f32,
    pub emotion: &'static str,
    pub shown: bool,
}

impl Flight {
    fn place(&self) -> Mat4 {
        Mat4::from_translation(self.center)
            * Mat4::from_scale(Vec3::new(1.0, 1.0, self.stretch))
            * Mat4::from_quat(self.turn)
            * Mat4::from_translation(Vec3::Y * -0.95)
            * model::flip(SCALE)
    }

    fn posed(&self) -> Posed {
        let bend = |angle| Bend { angle, way: 0.0 };
        let bends = [bend(self.elbow), bend(self.elbow), bend(self.knee), bend(self.knee), Bend::default()];
        let mut posed = Posed { parts: standing(), bends };
        for (part, turn) in posed.parts.iter_mut().zip(self.limbs) {
            part.rot = turn;
        }
        posed.add_spine(self.spine, 0.0);
        posed.bend_spine(posed.bends[SPINE]);
        posed
    }

    /// Where the head, the body, the right arm, the left arm, the right leg and the left leg are.
    pub fn parts(&self) -> [Mat4; 6] {
        let (place, posed) = (self.place(), self.posed());
        [HEAD, BODY, RIGHT_ARM, LEFT_ARM, RIGHT_LEG, LEFT_LEG].map(|part| place * posed.parts[part].matrix())
    }

    pub fn draw(&self, worn: &Worn, face: Option<&Shown>) -> Layers {
        self.posed().draw(self.place(), worn, face)
    }
}

pub struct Player {
    feet: Vec3,
    rest_yaw: f32,
    body_yaw: f32,
    head_yaw: f32,
    head_pitch: f32,
    /// Turned by this much more, as the mouse drags it, and by how much it is to be.
    spin: f32,
    pub spin_goal: f32,
    time: f32,
    animator: Animator,
    idle_pose: &'static str,
    pose_age: f32,
    pose_timer: f32,
    next_gesture: f32,
    queued: Option<&'static str>,
    waving: Option<f32>,
    react_cooldown: f32,
    look_weight: f32,
    glance: Option<Vec3>,
    glance_timer: f32,
    /// The head of the animal being petted.
    petted: Option<Vec3>,
    bend: f32,
    style: &'static Style,
    stance: Stance,
    /// Down to pet an animal, not to pick up snow.
    pets: bool,
    /// The snowball in the making.
    plan: Option<Plan>,
    /// What flies; only where snow lies.
    snow: Option<Session>,
    hand: Hand,
    snow_wait: f32,
    land: Vec3,
    /// Where the hands were last drawn, right before left.
    hands: Option<[Vec3; 2]>,
    packed: bool,
    tag: Option<Vec3>,
    /// Whether they float in space, and how far they lean into their flight.
    floats: Option<f32>,
    lean: f32,
    /// 1 is as big as usual.
    pub size: f32,
    mood: Mood,
    tag_speed: Vec3,
    dice: Dice,
}

impl Player {
    pub fn new(feet: Vec3, toward: Vec3, snow: bool) -> Self {
        let style = style::worn();
        let yaw = Look::look_at(feet, toward, 0.0).yaw;
        Self {
            feet,
            rest_yaw: yaw,
            body_yaw: yaw,
            head_yaw: yaw,
            head_pitch: 0.0,
            spin: 0.0,
            spin_goal: 0.0,
            time: 0.0,
            animator: Animator::new(),
            idle_pose: "idle",
            pose_age: 10.0,
            pose_timer: style.timing.pose_first,
            next_gesture: style.timing.gesture_first,
            queued: None,
            waving: None,
            react_cooldown: 0.0,
            look_weight: 1.0,
            glance: None,
            glance_timer: 0.0,
            petted: None,
            bend: 0.0,
            style,
            stance: style::get("classic").petting.stance,
            pets: true,
            plan: None,
            snow: snow.then(Session::new),
            hand: Hand::Off,
            snow_wait: 0.0,
            land: Vec3::ZERO,
            hands: None,
            packed: false,
            tag: None,
            floats: None,
            lean: 0.0,
            size: 1.0,
            mood: Mood::default(),
            tag_speed: Vec3::ZERO,
            dice: Dice::new(),
        }
    }

    /// Stands there.
    pub fn stand(&mut self, feet: Vec3, toward: Vec3) {
        self.float(feet, toward, 0.0);
        self.floats = None;
    }

    /// Floats there, turned to `toward`, and leans to `lean` degrees.
    pub fn float(&mut self, feet: Vec3, toward: Vec3, lean: f32) {
        self.feet = feet;
        self.rest_yaw = Look::look_at(feet, toward, 0.0).yaw;
        self.floats = Some(lean);
    }

    pub fn feet(&self) -> Vec3 {
        self.feet
    }

    pub fn is_waving(&self) -> bool {
        self.waving.is_some()
    }

    pub fn wave(&mut self) {
        if let Some(hello) = &self.style.hello {
            self.waving = Some(0.0);
            self.perform(&hello.clip);
        }
    }

    /// Answers the pointer resting on a button.
    pub fn react(&mut self) {
        if let Some(gesture) = &self.style.reply
            && self.react_cooldown <= 0.0 && self.at_ease() && self.animator.gesture(self.time).is_none() && self.queued.is_none() {
            self.perform(gesture);
            self.react_cooldown = 4.0;
            self.next_gesture = self.next_gesture.max(6.0);
        }
    }

    /// Shows a style, or one of its clips, as its page asks.
    pub fn show(&mut self, shown: &mod_dreamsmenu::styles::Show) {
        use mod_dreamsmenu::styles::Show;
        self.animator.stop(self.time);
        self.queued = None;
        match shown {
            Show::Style(id) => {
                let style = style::get(id);
                if let Some(gesture) = style.pick_gesture(&mut self.dice) {
                    self.stand_easy();
                    self.pose_age = 0.0;
                    self.perform(&gesture.clip);
                } else {
                    self.idle_pose = style.pick_pose(&mut self.dice).map_or("idle", |p| &p.clip);
                    self.pose_age = 0.0;
                    self.pose_timer = 6.0;
                }
            }
            Show::Clip(name) => {
                self.idle_pose = "idle";
                self.pose_age = 0.0;
                self.perform(clips::name(name));
            }
        }
    }

    fn perform(&mut self, gesture: &'static str) {
        if self.idle_pose == "idle" && self.pose_age > 0.6 {
            self.animator.play(gesture, self.time);
            self.queued = None;
        } else {
            self.queued = Some(gesture);
            self.stand_easy();
        }
    }

    fn stand_easy(&mut self) {
        if self.idle_pose != "idle" {
            self.idle_pose = "idle";
            self.pose_age = 0.0;
        }
    }

    fn at_ease(&self) -> bool {
        self.floats.is_none() && self.waving.is_none() && self.bend < 1.0 && self.petted.is_none() && self.plan.is_none()
    }

    pub fn pet(&mut self, head: Option<Vec3>) {
        self.petted = head;
        if head.is_some() {
            self.cancel_snowball();
            (self.pets, self.stance) = (true, self.style.petting.stance);
            self.queued = None;
            if self.waving.take().is_some() {
                self.animator.stop(self.time);
            }
        }
    }

    /// `cursor_idle` is how long the pointer has lain still while the player follows it.
    /// `balls` are the animals a snowball can hit, `puffs` takes the snow it throws up.
    pub fn update(&mut self, dt: f32, look_at: Vec3, cursor_idle: Option<f32>, balls: &[Ball], ground: Option<&Ground>, puffs: &mut Vec<Emitter>) {
        self.time += dt;
        self.wear();
        self.make_snowball(dt, balls, ground, puffs);
        let faces_pet = self.petted.is_some_and(|pet| {
            wrap_degrees(Look::look_at(self.feet, pet, 0.0).yaw - self.body_yaw).abs() < 25.0
        });
        let bend = match &self.plan {
            Some(plan) => SNOW.bend * plan.crouch(),
            None if faces_pet => self.style.petting.stance.bend,
            None => 0.0,
        };
        self.bend += (bend - self.bend) * ease(dt, 3.0);
        self.turn(dt, look_at, cursor_idle);
        self.spin += (self.spin_goal - self.spin) * ease(dt, 9.0);
        self.lean += (self.floats.unwrap_or(0.0) - self.lean) * ease(dt, 6.0);
        if let Some(t) = &mut self.waving {
            *t += dt;
            if *t > 1.9 {
                self.waving = None;
            }
        }
        self.react_cooldown -= dt;
        self.pose_age += dt;
        self.act(dt);
    }

    fn turn(&mut self, dt: f32, look_at: Vec3, cursor_idle: Option<f32>) {
        let snow = self.plan.is_some();
        let petting = self.petted.is_some();
        let busy = petting || snow;
        let looks = &self.style.look;
        let mut target = self.petted.unwrap_or(if snow { self.land } else { look_at });
        if !busy && looks.idle_glance && cursor_idle.is_some_and(|t| t > 4.0) {
            self.glance_timer -= dt;
            if self.glance_timer <= 0.0 {
                self.glance_timer = self.dice.between(looks.glance[0], looks.glance[1]);
                let dice = &mut self.dice;
                self.glance = Some(self.feet + Vec3::new(dice.between(-3.5, 3.5), dice.between(0.6, 2.4), dice.between(3.0, 5.0)));
            }
            target = self.glance.unwrap_or(target);
        } else {
            self.glance_timer = 0.0;
        }

        let look = Look::look_at(self.feet + Vec3::Y * EYE_HEIGHT, target, 0.0);
        let from_rest = |yaw: f32, most: f32| self.rest_yaw + wrap_degrees(yaw - self.rest_yaw).clamp(-most, most);
        let still = looks.still() && !busy;
        let want_yaw = match (busy, still) {
            (true, _) => look.yaw,
            (_, true) => self.rest_yaw,
            _ => from_rest(look.yaw, 125.0),
        };
        let follow = ease(dt, 6.0);
        let most = 220.0 * looks.head_speed * dt;
        self.head_yaw += (wrap_degrees(want_yaw - self.head_yaw) * follow).clamp(-most, most);
        let want_pitch = if still { 0.0 } else { look.pitch.clamp(-35.0, if petting { 75.0 } else { 40.0 }) };
        self.head_pitch += ((want_pitch - self.head_pitch) * follow).clamp(-160.0 * dt, 160.0 * dt);

        let twist = wrap_degrees(self.head_yaw - self.body_yaw);
        let body = if busy {
            look.yaw
        } else {
            let mut body = if twist.abs() > 40.0 { self.head_yaw - twist.signum() * 40.0 } else { self.body_yaw };
            if twist.abs() < 30.0 {
                body += wrap_degrees(self.rest_yaw - body) * 0.3;
            }
            from_rest(body, 70.0)
        };
        let (rate, most) = if busy { (6.0, 242.0) } else { (3.0, 110.0) };
        let most = most * looks.body_speed * dt;
        self.body_yaw += (wrap_degrees(body - self.body_yaw) * ease(dt, rate)).clamp(-most, most);
        self.head_yaw = self.body_yaw + wrap_degrees(self.head_yaw - self.body_yaw).clamp(-55.0, 55.0);
        let weight = match (busy, self.head_animated()) {
            (true, _) => 1.0,
            (_, true) => 0.35 * looks.cursor_follow,
            _ => looks.cursor_follow,
        };
        self.look_weight += (weight - self.look_weight) * ease(dt, 4.0);
    }

    /// Changes poses and starts gestures.
    fn act(&mut self, dt: f32) {
        let mut gesturing = self.animator.gesture(self.time).is_some();
        if !gesturing && self.idle_pose == "idle" && self.pose_age > 0.6 && let Some(queued) = self.queued.take() {
            self.animator.play(queued, self.time);
            gesturing = true;
        }
        if !self.at_ease() {
            if self.petted.is_some() || self.plan.is_some() {
                self.animator.stop(self.time);
                self.queued = None;
            }
            self.stand_easy();
            self.pose_timer = self.dice.between(6.0, 12.0);
            self.next_gesture = self.next_gesture.max(4.0);
            return;
        }
        if gesturing || self.queued.is_some() {
            return;
        }
        self.pose_timer -= dt;
        if self.pose_timer <= 0.0 {
            let timing = &self.style.timing;
            let next = if self.idle_pose == "idle" { self.style.pick_pose(&mut self.dice) } else { None };
            let ([least, most], pose) = next.map_or((timing.idle_hold, "idle"), |next| (timing.pose_hold, &next.clip));
            (self.idle_pose, self.pose_timer) = (pose, self.dice.between(least, most));
            self.pose_age = 0.0;
        }
        if self.idle_pose == "idle" && self.pose_age > 1.0 {
            self.next_gesture -= dt;
            if self.next_gesture <= 0.0 {
                let [least, most] = self.style.timing.gesture;
                self.next_gesture = self.dice.between(least, most);
                if let Some(gesture) = self.style.pick_gesture(&mut self.dice) {
                    self.animator.play(&gesture.clip, self.time);
                }
            }
        }
    }

    fn head_animated(&self) -> bool {
        clips::moves_head(&self.animator, self.time)
    }

    fn breath(&self) -> f32 {
        mth::sin(self.time * 1.8) * 0.006
    }

    fn pose(&mut self) -> Posed {
        let petting = self.petted.is_some() || self.plan.is_some();
        let frame = self.animator.sample(if petting { "idle" } else { self.idle_pose }, self.time);
        let yaw = wrap_degrees(self.head_yaw - self.body_yaw) * DEG * self.look_weight;
        let pitch = self.head_pitch * DEG * if petting { 1.0 } else { self.look_weight };
        let head = Quat::from_euler(EulerRot::ZYX, mth::sin(self.time * 0.45) * 0.04, yaw, pitch);
        let mut posed = Posed::new(&frame, head);
        let pet = Some(&self.style.petting).filter(|_| self.pets && self.plan.is_none());
        if self.floats.is_some() {
            posed.float(self.time);
        }
        posed.work(self.stance, self.bend, pet, self.plan.as_ref(), self.time);
        posed
    }

    /// The face as it is now.
    pub fn look(&mut self, face: &Face) -> Shown {
        let pose = if self.floats.is_some() { "idle" } else { self.idle_pose };
        let emotion = face::emotion(self.style, &self.animator, pose, self.plan.as_ref(), self.petted.is_some(), self.time);
        self.mood.show(face, emotion, self.time)
    }

    /// The body, with the face over it if there is one, and the cape.
    pub fn draw(&mut self, worn: &Worn, face: Option<&Shown>) -> Layers {
        let crouch = self.stance.crouch * share(self.stance, self.bend);
        let place = model::stand(self.feet + Vec3::Y * (self.breath() - crouch), 180.0 - self.body_yaw - self.spin)
            * Mat4::from_scale(Vec3::splat(self.size))
            * Mat4::from_translation(Vec3::Y * 0.9)
            * Mat4::from_rotation_x(self.lean * DEG)
            * Mat4::from_translation(Vec3::Y * -0.9)
            * model::flip(SCALE);
        let posed = self.pose();
        let mut out = posed.draw(place, worn, face);
        if self.plan.is_some() {
            self.hands = Some([RIGHT_ARM, LEFT_ARM].map(|arm| posed.hand(place, arm, worn.slim)));
        }
        if worn.cape {
            let sway = 6.0 + mth::sin(self.time * 1.1) * 2.5 + mth::sin(self.time * 2.9) * 0.8;
            out.push((Paint::Cape, posed.cape(place, sway, worn.jacket)));
        }
        out
    }

    /// Where the name floats: it swings after the head as if on a spring.
    pub fn tag(&mut self, dt: f32, camera: Look) -> Mat4 {
        let turn = wrap_degrees(self.head_yaw - self.body_yaw) * DEG;
        let (yaw, lean) = (self.head_yaw * DEG, self.head_pitch / 40.0 * 0.08);
        let anchor = self.feet
            + Vec3::new(-mth::sin(yaw) * lean - mth::sin(turn) * 0.04, 2.2 + self.breath(), mth::cos(yaw) * lean);
        let mut at = self.tag.unwrap_or(anchor);
        let step = dt.min(0.05);
        self.tag_speed += ((anchor - at) * 90.0 - self.tag_speed * 14.0) * step;
        at += self.tag_speed * step;
        self.tag = Some(at);
        Mat4::from_translation(at + Vec3::Y * mth::sin(self.time * 1.2) * 0.015)
            * Mat4::from_quat(Quat::from_euler(EulerRot::YXZ, -camera.yaw * DEG, camera.pitch * DEG, 0.0))
            * Mat4::from_rotation_y(180.0 * DEG)
            * Mat4::from_scale(Vec3::new(0.025, -0.025, 0.025))
    }
}

/// How far down the body is, from 0 to 1.
pub fn share(stance: Stance, bend: f32) -> f32 {
    if stance.bend <= 0.01 { 0.0 } else { (bend / stance.bend).clamp(0.0, 1.0) }
}

/// The snow.
impl Player {
    /// Changes to another style once it is picked.
    fn wear(&mut self) {
        let style = style::worn();
        if style.id == self.style.id {
            return;
        }
        self.style = style;
        self.idle_pose = "idle";
        self.pose_age = 0.0;
        self.queued = None;
        self.animator.stop(self.time);
        self.pose_timer = style.timing.pose_first;
        self.next_gesture = style.timing.gesture_first;
        self.glance_timer = 0.0;
    }

    fn can_throw(&self) -> bool {
        self.snow.as_ref().is_some_and(|s| !s.flies())
            && self.snow_wait <= 0.0
            && self.at_ease()
            && self.animator.gesture(self.time).is_none()
            && self.queued.is_none()
    }

    pub fn aims(&self) -> bool {
        self.plan.as_ref().is_some_and(Plan::aiming)
    }

    /// The mouse rests on `aim`; whether a click would pick up snow there.
    pub fn point_at(&mut self, ground: &Ground, aim: Option<Aim>) -> bool {
        if self.aims() && let Some(snow) = &mut self.snow {
            snow.set_aim(aim);
        }
        self.can_throw() && aim.is_some_and(|aim| Session::can_start(ground, &aim, self.feet))
    }

    pub fn click(&mut self, ground: &Ground, aim: Option<Aim>) {
        if self.aims() {
            if self.hand.click() && let Some(plan) = &mut self.plan {
                plan.commit();
            }
        } else if self.can_throw()
            && let Some(aim) = aim.filter(|aim| Session::can_start(ground, aim, self.feet))
            && let Some(snow) = &mut self.snow
        {
            snow.start(aim);
            self.hand = Hand::Pressed(0.0);
            self.plan = Some(Plan::new(&self.style.throw, true));
            self.land = aim.point;
            self.packed = false;
            (self.pets, self.stance) = (false, SNOW);
            self.queued = None;
            self.animator.stop(self.time);
        }
    }

    /// Drops the snowball in the making.
    fn cancel_snowball(&mut self) {
        let Some(plan) = self.plan.as_mut().filter(|p| !p.cancelled()) else { return };
        if let Some(snow) = &mut self.snow {
            if !plan.released() && plan.ball() > 0.05 && let Some([right, _]) = self.hands {
                snow.puffs.push(Emitter::new(&BREAK, right));
            }
            snow.set_aiming(false);
        }
        plan.cancel();
        self.hand = Hand::Off;
    }

    /// Puts the player back, with nothing in the hands.
    pub fn drop_snow(&mut self) {
        self.plan = None;
        self.hand = Hand::Off;
        if let Some(snow) = &mut self.snow {
            snow.clear();
        }
    }

    /// What the animals should know of the snowballs.
    pub fn news(&mut self) -> Vec<throw::News> {
        self.snow.as_mut().map(|s| std::mem::take(&mut s.news)).unwrap_or_default()
    }

    fn make_snowball(&mut self, dt: f32, balls: &[Ball], ground: Option<&Ground>, puffs: &mut Vec<Emitter>) {
        self.snow_wait = (self.snow_wait - dt).max(0.0);
        let (Some(snow), Some(ground)) = (&mut self.snow, ground) else { return };
        if let Some(plan) = &mut self.plan {
            if plan.aiming() && self.hand.update(dt, mod_dreamsmenu::left_held()) {
                plan.commit();
            }
            plan.advance(dt);
            let from = self.hands.map_or(self.feet + Vec3::Y * 1.1, |h| h[0]);
            let guide = plan.aiming() && plan.phase() != Phase::Roll;
            snow.set_aiming(guide);
            if plan.aiming() {
                self.land = snow.aim().map_or(self.land, |aim| aim.point);
                mod_dreamsmenu::title::set_aiming(self.hand.pressed());
            }
            if guide {
                snow.update_preview(ground, balls, from, plan.style);
            }
            if plan.phase() == Phase::Roll && !self.packed && plan.progress() > 0.45 && let Some([right, left]) = self.hands {
                self.packed = true;
                puffs.push(Emitter::new(&PACK, (right + left) / 2.0));
            }
            if plan.take_release() {
                snow.launch(ground, balls, from, plan.style);
            }
            if plan.phase() == Phase::Done {
                self.plan = None;
                self.snow_wait = 0.4;
                self.hand = Hand::Off;
                snow.set_aiming(false);
            }
        }
        snow.update(dt);
        puffs.append(&mut snow.puffs);
    }

    /// The snowball in the hands, the one in the air, and where it would go.
    pub fn draw_snow(&self, out: &mut Vec<Vertex>) {
        if let (Some(plan), Some([right, left])) = (&self.plan, self.hands) {
            let at = if plan.phase() == Phase::Roll { (right + left) / 2.0 } else { right };
            throw::cube(at, plan.ball(), self.time * 90.0, out);
        }
        if let Some(snow) = &self.snow {
            snow.draw(self.time, out);
        }
    }
}

/// The parts of someone who stands still.
fn standing() -> [Pose; 6] {
    [
        Pose::at(-5.0, 2.0, 0.0),
        Pose::at(5.0, 2.0, 0.0),
        Pose::at(-1.9, 12.0, 0.0),
        Pose::at(1.9, 12.0, 0.0),
        Pose::at(0.0, 0.0, 0.0),
        Pose::at(0.0, 0.0, 0.0),
    ]
}

impl Posed {
    pub fn new(frame: &Frame, head: Quat) -> Self {
        let mut parts = standing();
        let v = frame[clips::BODY];
        // The torso only turns and shifts a little; its lean becomes a curved spine below.
        let body = Quat::from_rotation_y(v[1] * DEG);
        parts[BODY].pos += Vec3::new(v[3].clamp(-1.0, 1.0), -v[4].min(0.0), v[5].clamp(-1.0, 1.0));
        let shift = parts[BODY].pos;
        let mut turns = [body; 6];
        for part in [RIGHT_ARM, LEFT_ARM, RIGHT_LEG, LEFT_LEG, HEAD] {
            let v = frame[if part == HEAD { clips::HEAD } else { clips::RIGHT_ARM + part }];
            let at = parts[part].pos + Vec3::new(v[3], -v[4], v[5]);
            let turn = if part == HEAD { head * clips::turn(v) } else { clips::turn(v) };
            let hangs = !matches!(part, RIGHT_LEG | LEFT_LEG);
            (parts[part].pos, turns[part]) = if hangs { (body * at + shift, body * turn) } else { (at, turn) };
        }
        let v = frame[clips::ROOT];
        let root = clips::turn(v);
        let ground = Vec3::Y * 24.0;
        for (part, turn) in parts.iter_mut().zip(turns) {
            part.pos = root * (part.pos - ground) + ground + Vec3::new(v[3], -v[4], v[5]);
            part.set_turn(root * turn);
        }
        let bend = |bone: usize| Bend { angle: frame[bone][0], way: frame[bone][1] };
        let limb = clips::RIGHT_FOREARM;
        let bends = [bend(limb), bend(limb + 1), bend(limb + 2), bend(limb + 3), bend(clips::SPINE)];
        let mut posed = Self { parts, bends };
        posed.add_spine(frame[clips::BODY][0], 0.0);
        posed.add_spine(frame[clips::BODY][2], -90.0);
        posed.bend_spine(posed.bends[SPINE]);
        posed
    }

    /// Arms and legs spread out in space.
    fn float(&mut self, time: f32) {
        let flutter = mth::sin(time * 9.0) * 0.08;
        let kick = mth::sin(time * 7.0) * 0.12;
        for (part, x, z) in [
            (RIGHT_ARM, -0.2, 2.1 + flutter),
            (LEFT_ARM, -0.2, -2.1 - flutter),
            (RIGHT_LEG, 0.25 + kick, 0.28),
            (LEFT_LEG, 0.25 - kick, -0.28),
        ] {
            let rot = &mut self.parts[part].rot;
            (rot.x, rot.z) = (x, z);
            self.bends[part] = Bend::default();
        }
    }

    /// Adds a lean to the spine's curve.
    fn add_spine(&mut self, angle: f32, way: f32) {
        if angle.abs() <= 0.001 {
            return;
        }
        let spine = &mut self.bends[SPINE];
        let (d0, d1) = (spine.way * DEG, way * DEG);
        let x = spine.angle * mth::cos(d0) + angle * mth::cos(d1);
        let z = spine.angle * mth::sin(d0) + angle * mth::sin(d1);
        *spine = if z.abs() < 0.001 {
            Bend { angle: x, way: 0.0 }
        } else {
            Bend { angle: x.hypot(z), way: z.atan2(x) / DEG }
        };
    }

    /// Tips all above the waist.
    fn bend_spine(&mut self, bend: Bend) {
        if bend.angle.abs() <= 0.01 {
            return;
        }
        let body = self.parts[BODY];
        let way = bend.way * DEG;
        let axis = body.turn() * Vec3::new(mth::cos(way), 0.0, -mth::sin(way));
        let tip = Quat::from_axis_angle(axis.normalize(), bend.angle * DEG);
        let waist = body.turn() * (Vec3::Y * 6.0) + body.pos;
        for part in [BODY, HEAD, RIGHT_ARM, LEFT_ARM] {
            let part = &mut self.parts[part];
            part.pos = waist + tip * (part.pos - waist);
            part.set_turn(tip * part.turn());
        }
    }

    /// Bends down by `bend` degrees, to pet an animal or make a snowball.
    pub fn work(&mut self, stance: Stance, bend: f32, pet: Option<&Petting>, plan: Option<&Plan>, time: f32) {
        let p = share(stance, bend);
        if p > 0.001 {
            for (leg, side) in [(RIGHT_LEG, 0), (LEFT_LEG, 1)] {
                self.parts[leg].rot.x += p * stance.thighs[side];
                let knee = &mut self.bends[leg];
                *knee = Bend { angle: lerp(p, knee.angle, stance.knees[side]), way: lerp(p, knee.way, 0.0) };
            }
            self.parts[HEAD].rot.x -= bend * SPINE_PER_LEAN * DEG;
            if let Some(pet) = pet.filter(|pet| !pet.look_only) {
                self.stroke(pet, p, time);
            }
        }
        if let Some((plan, w)) = plan.map(|plan| (plan, plan.weight())).filter(|(_, w)| *w > 0.001) {
            for (arm, [x, y, z, elbow]) in plan.arms(time).into_iter().enumerate() {
                self.arm(arm, w, Vec3::new(wrap_degrees(x / DEG) * DEG, y, z), elbow);
            }
        }
        if bend > 0.01 {
            let spine = bend * SPINE_PER_LEAN;
            self.add_spine(spine, 0.0);
            self.bend_spine(Bend { angle: spine, way: 0.0 });
        }
    }

    /// Brings an arm by `w` to a turn, and its elbow to an angle.
    fn arm(&mut self, arm: usize, w: f32, turn: Vec3, elbow: f32) {
        self.parts[arm].rot = self.parts[arm].rot.lerp(turn, w);
        let bend = &mut self.bends[arm];
        *bend = Bend { angle: lerp(w, bend.angle, elbow), way: lerp(w, bend.way, 0.0) };
    }

    fn stroke(&mut self, pet: &Petting, p: f32, time: f32) {
        for (arm, side, phase) in [(RIGHT_ARM, 1.0, 0.0), (LEFT_ARM, -1.0, std::f32::consts::PI)] {
            let [x, z] = pet.arms[arm];
            if arm == RIGHT_ARM || pet.two_hands {
                let stroke = pet.stroke(time, phase);
                self.arm(arm, p, Vec3::new(x + pet.amp * stroke, side * pet.yaw * stroke, z), pet.elbow - pet.elbow_amp * stroke);
            } else {
                let left = &mut self.parts[arm].rot;
                (left.x, left.z) = (lerp(p, left.x, x), lerp(p, left.z, z));
            }
        }
    }

    /// The cape, from the shoulders down: it hangs as its weight has it, but lies on what is
    /// behind the body instead of going through it.
    fn cape(&self, place: Mat4, sway: f32, jacket: bool) -> Vec<Vertex> {
        const HALF: f32 = 8.0;
        let back = if jacket { 2.3 } else { 2.05 };
        let body = self.parts[BODY].matrix();
        let to_body = body.inverse();
        let spine = self.bends[SPINE];
        // The hips, turned back against the lean, and the backs of the legs.
        let way = spine.way * DEG;
        let hips = Quat::from_axis_angle(Vec3::new(mth::cos(way), 0.0, -mth::sin(way)), -spine.angle * DEG);
        let waist = Vec3::Y * 6.0;
        let mut behind: Vec<Vec3> = [-4.0, 4.0].map(|x| waist + hips * Vec3::new(x, 6.0, back)).to_vec();
        for leg in [RIGHT_LEG, LEFT_LEG] {
            let part = to_body * self.parts[leg].matrix();
            let Bend { angle, way } = self.bends[leg];
            let knee = Quat::from_axis_angle(Vec3::new(mth::cos(way * DEG), 0.0, -mth::sin(way * DEG)), angle * DEG);
            for x in [-2.0, 2.0] {
                let spots = [Vec3::new(x, 0.0, back), Vec3::new(x, 5.0, back), Vec3::Y * 6.0 + knee * Vec3::new(x, 6.0, back)];
                behind.extend(spots.map(|at| part.transform_point3(at / 16.0) * 16.0));
            }
        }
        let down = body.to_scale_rotation_translation().1.inverse() * Vec3::Y;
        let hangs = (down.z.atan2(down.y.max(0.05)) / DEG).clamp(-60.0, 60.0) + sway;
        // How far out it has to be from a place on the back to clear all that is under that.
        let clear = |from: Vec3, reach: f32| {
            let behind = behind.iter().map(|at| *at - from).filter(|to| to.y > 1.0 && to.y < reach);
            behind.map(|to| to.z.atan2(to.y) / DEG).fold(f32::MIN, f32::max)
        };
        let top = Vec3::Z * back;
        // Its upper half lies on the straight upper back.
        let upper = hangs.max(1.5).max(clear(top, HALF + 1.0) + 1.5);
        let (sin, cos) = (mth::sin(upper * DEG), mth::cos(upper * DEG));
        let lower = hangs.max(clear(top + Vec3::new(0.0, cos, sin) * HALF, HALF + 1.0) + 1.5).clamp(upper - 60.0, upper + 60.0);
        let place = place
            * body
            * Mat4::from_translation(top / 16.0)
            * Mat4::from_rotation_x(upper * DEG)
            * Mat4::from_rotation_y(180.0 * DEG);
        let mut cape = Vec::new();
        CAPE.draw(place, Bend { angle: upper - lower, way: 0.0 }, &mut cape);
        cape
    }

    /// The middle of a hand.
    fn hand(&self, place: Mat4, arm: usize, slim: bool) -> Vec3 {
        let x = if slim { 0.5 } else { 1.0 } * if arm == RIGHT_ARM { -1.0 } else { 1.0 };
        let Bend { angle, way } = self.bends[arm];
        let way = way * DEG;
        let elbow = Vec3::new(x, 4.0, 0.0);
        let turn = Quat::from_axis_angle(Vec3::new(mth::cos(way), 0.0, -mth::sin(way)).normalize(), angle * DEG);
        (place * self.parts[arm].matrix()).transform_point3((elbow + turn * Vec3::Y * 7.0) / 16.0)
    }

    /// The hat is drawn after the face, which is seen through it.
    pub fn draw(&self, place: Mat4, worn: &Worn, face: Option<&Shown>) -> Layers {
        // A spine curves its lower half against the lean, so the hips stay put.
        let spine = Bend { angle: -self.bends[SPINE].angle, way: self.bends[SPINE].way };
        let spine = if spine.angle.abs() > 0.01 { spine } else { Bend::default() };
        let mut body = Vec::new();
        let skull = |uv, grow| Limb { min: [-4.0, -8.0, -4.0], size: [8.0; 3], uv, grow };
        let head = place * self.parts[HEAD].matrix();
        skull([0.0, 0.0], 0.0).draw(head, Bend::default(), &mut body);
        let mut draw = |part: usize, bend: Bend, size, min, uv, grow| {
            Limb { min, size, uv, grow }.draw(place * self.parts[part].matrix(), bend, &mut body);
        };
        let (torso, torso_at) = ([8.0, 12.0, 4.0], [-4.0, 0.0, -2.0]);
        draw(BODY, spine, torso, torso_at, [16.0, 16.0], 0.0);
        if worn.jacket {
            draw(BODY, spine, torso, torso_at, [16.0, 32.0], 0.25);
        }
        let (arm, right) = if worn.slim { (3.0, -2.0) } else { (4.0, -3.0) };
        let limbs = [
            ([arm, 12.0, 4.0], [right, -2.0, -2.0], [40.0, 16.0], [40.0, 32.0]),
            ([arm, 12.0, 4.0], [-1.0, -2.0, -2.0], [32.0, 48.0], [48.0, 48.0]),
            ([4.0, 12.0, 4.0], [-2.0, 0.0, -2.0], [0.0, 16.0], [0.0, 32.0]),
            ([4.0, 12.0, 4.0], [-2.0, 0.0, -2.0], [16.0, 48.0], [0.0, 48.0]),
        ];
        for (part, (size, min, uv, _)) in limbs.into_iter().enumerate() {
            draw(part, self.bends[part], size, min, uv, 0.0);
        }
        for (part, (size, min, _, uv)) in limbs.into_iter().enumerate().filter(|(p, _)| worn.outer[*p]) {
            draw(part, self.bends[part], size, min, uv, 0.25);
        }
        let mut out = vec![(Paint::Player, body)];
        out.extend(face.into_iter().flat_map(|shown| face::on_head(&head, shown)));
        if worn.hat {
            let mut hat = Vec::new();
            skull([32.0, 0.0], 0.5).draw(head, Bend::default(), &mut hat);
            out.push((Paint::Player, hat));
            out.extend(face.into_iter().flat_map(|shown| face::on_hat(&head, shown)));
        }
        out
    }
}

const CAPE: Limb = Limb { min: [-5.0, 0.0, -1.0], size: [10.0, 16.0, 1.0], uv: [0.0, 0.0], grow: 0.0 };
