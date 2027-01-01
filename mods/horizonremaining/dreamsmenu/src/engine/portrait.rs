// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The player's portrait beside the animation styles: goes through all a style does, one after the other.
use super::{
    fnr_dreams_clips::{self as clips, Animator},
    fnr_dreams_face::{self as face, Layers},
    fnr_dreams_model::Paint,
    fnr_dreams_mth::{self as mth, DEG, ease},
    fnr_dreams_player::{Posed, SCALE, Worn, share},
    fnr_dreams_style::{self as style, Kind, SNOW, Stance, Style},
    fnr_dreams_throw::Plan,
};
use glam::{EulerRot, Mat4, Quat, Vec3};
use mod_dreamsmenu::{face::{Face, Mood, Shown}, portrait::{Ask, Step}};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Act {
    Idle,
    /// A clip that is held.
    Pose,
    Gesture,
    Petting,
    Throw,
}

struct Part {
    act: Act,
    clip: &'static str,
    caption: String,
    seconds: f32,
}

/// All a style does, over and over.
pub struct Sequence {
    parts: Vec<Part>,
    clock: f32,
    /// The part begun last.
    begun: Option<usize>,
}

impl Sequence {
    /// `whole`: with the petting and the snowball too.
    pub fn new(style: &Style, whole: bool) -> Self {
        let says = |key: &str| mod_dreamsmenu::lang::tr(&format!("styles.step.{key}"));
        let mut parts = vec![Part { act: Act::Idle, clip: "idle", caption: says("idle"), seconds: 3.2 }];
        let mut add = |name: &str| {
            let Some(clip) = clips::get(name) else { return false };
            let clip_name = clips::name(name);
            if parts[1..].iter().any(|p| p.clip == clip_name) {
                return false;
            }
            let (act, seconds) = if clip.is_pose() { (Act::Pose, 3.0) } else { (Act::Gesture, (clip.length() + 0.9).clamp(2.2, 5.0)) };
            parts.push(Part { act, clip: clip_name, caption: caption(name), seconds });
            true
        };
        if let Some(hello) = &style.hello {
            add(&hello.clip);
        }
        for (entries, most) in [(&style.gestures, 4), (&style.poses, 3)] {
            let mut left = most;
            for entry in entries {
                if left > 0 && add(&entry.clip) {
                    left -= 1;
                }
            }
        }
        if whole && style.animated() {
            let seconds = 0.8 + style.petting.time.min(3.2) + 0.7;
            parts.push(Part { act: Act::Petting, clip: "idle", caption: says("petting"), seconds });
            if style.throw.kind != Kind::Still {
                let seconds = (style.throw.total() + 0.9).clamp(2.5, 6.0);
                parts.push(Part { act: Act::Throw, clip: "idle", caption: says("snowball"), seconds });
            }
        }
        Self { parts, clock: 0.0, begun: None }
    }

    /// The part it is in, and for how long.
    fn at(&self) -> (usize, f32) {
        let total: f32 = self.parts.iter().map(|p| p.seconds).sum();
        let mut t = self.clock % total;
        for (i, part) in self.parts.iter().enumerate() {
            if t < part.seconds {
                return (i, t);
            }
            t -= part.seconds;
        }
        (self.parts.len() - 1, 0.0)
    }

    /// Moves on; the part that begins now, if one does.
    fn advance(&mut self, dt: f32) -> Option<&Part> {
        self.clock += dt;
        let (at, _) = self.at();
        (self.begun.replace(at) != Some(at)).then(|| &self.parts[at])
    }

    /// Moves on; the clip that begins now, if one does.
    pub fn next_clip(&mut self, dt: f32) -> Option<&'static str> {
        self.advance(dt).map(|part| part.clip)
    }

    pub fn step(&self) -> Step {
        let (index, time) = self.at();
        Step { caption: self.parts[index].caption.clone(), index, count: self.parts.len(), time }
    }
}

/// A clip's name in words.
fn caption(clip: &str) -> String {
    let key = format!("clip.{clip}");
    let said = mod_dreamsmenu::lang::tr(&key);
    if !said.ends_with(&key) {
        return said;
    }
    let words = clip.replace('_', " ");
    let mut chars = words.trim().chars();
    chars.next().map_or_else(|| clip.to_owned(), |c| c.to_uppercase().chain(chars).collect())
}

pub struct Portrait {
    style: &'static Style,
    sequence: Sequence,
    animator: Animator,
    pose: &'static str,
    time: f32,
    /// The head's yaw and pitch.
    head: [f32; 2],
    plan: Option<Plan>,
    pets: bool,
    stance: Stance,
    bend: f32,
    mood: Mood,
}

impl Portrait {
    pub fn new(id: &str) -> Self {
        let style = style::get(id);
        Self {
            style,
            sequence: Sequence::new(style, true),
            animator: Animator::new(),
            pose: "idle",
            time: 0.0,
            head: [0.0; 2],
            plan: None,
            pets: false,
            stance: style::get("classic").petting.stance,
            bend: 0.0,
            mood: Mood::default(),
        }
    }

    fn wear(&mut self, id: &str) {
        let style = style::get(id);
        if style.id == self.style.id {
            return;
        }
        self.style = style;
        self.sequence = Sequence::new(style, true);
        if let Some(plan) = &mut self.plan {
            plan.cancel();
        }
        self.animator.stop(self.time);
    }

    /// Moves on by `dt`; what it shows then.
    pub fn update(&mut self, dt: f32, ask: &Ask) -> Step {
        self.wear(&ask.style);
        self.time += dt;
        if let Some(part) = self.sequence.advance(dt) {
            self.pose = "idle";
            match part.act {
                Act::Gesture => self.animator.play(part.clip, self.time),
                act => {
                    self.animator.stop(self.time);
                    match act {
                        Act::Pose => self.pose = part.clip,
                        Act::Petting => {
                            (self.plan, self.pets, self.stance) = (None, true, self.style.petting.stance);
                        }
                        Act::Throw => {
                            (self.plan, self.pets, self.stance) = (Some(Plan::new(&self.style.throw, false)), false, SNOW);
                        }
                        _ => {}
                    }
                }
            }
        }
        let (at, t) = self.sequence.at();
        let part = &self.sequence.parts[at];
        let petting = part.act == Act::Petting && t > 0.15 && t < part.seconds - 0.5;
        let mut bend = 0.0;
        if let Some(plan) = &mut self.plan {
            plan.advance(dt);
            bend = SNOW.bend * plan.crouch();
            if plan.is_done() {
                self.plan = None;
            }
        } else if petting {
            bend = self.style.petting.stance.bend;
        }
        self.bend += (bend - self.bend) * ease(dt, 3.0);

        let (scale, [x, feet]) = frame(ask);
        let look = &self.style.look;
        let follow = if clips::moves_head(&self.animator, self.time) { 0.0 } else { look.cursor_follow };
        let eyes = feet - scale * 1.62 * SCALE;
        let mut want = [((ask.mouse[0] - x) * 0.22).clamp(-32.0, 32.0) * follow, ((ask.mouse[1] - eyes) * 0.08).clamp(-18.0, 18.0) * follow];
        if petting {
            want = [0.0, 22.0];
        }
        let rate = ease(dt, 9.0 * look.head_speed.max(0.2));
        for (now, want) in self.head.iter_mut().zip(want) {
            *now += (want - *now) * rate;
        }
        self.sequence.step()
    }

    /// The face as it is now.
    pub fn look(&mut self, face: &Face) -> Shown {
        let is_petting = self.sequence.parts[self.sequence.at().0].act == Act::Petting && self.bend > 1.0;
        let emotion = face::emotion(self.style, &self.animator, self.pose, self.plan.as_ref(), is_petting, self.time);
        self.mood.show(face, emotion, self.time)
    }

    /// The body, in GUI pixels from the portrait's corner.
    pub fn draw(&mut self, ask: &Ask, worn: &Worn, face: Option<&Shown>) -> Layers {
        let (scale, [x, feet]) = frame(ask);
        let [yaw, pitch] = self.head;
        let body = (yaw * 0.35 * self.style.look.body_speed).clamp(-12.0, 12.0);
        let sway = mth::sin(self.time * 0.45) * 0.04;
        let head = Quat::from_euler(EulerRot::ZYX, sway, (yaw - body) * DEG, pitch * DEG);
        let mut posed = Posed::new(&self.animator.sample(self.pose, self.time), head);
        let pet = Some(&self.style.petting).filter(|_| self.pets && self.plan.is_none());
        posed.work(self.stance, self.bend, pet, self.plan.as_ref(), self.time);
        let crouch = self.stance.crouch * share(self.stance, self.bend);
        let place = Mat4::from_translation(Vec3::new(x, feet, 50.0))
            * Mat4::from_scale(Vec3::new(scale, scale, -scale))
            * Mat4::from_rotation_y(body * DEG)
            * Mat4::from_translation(Vec3::Y * crouch)
            * Mat4::from_scale(Vec3::splat(SCALE))
            * Mat4::from_translation(Vec3::Y * -1.501);
        let mut out = posed.draw(place, worn, face);
        // Its own two lights, from both sides above the viewer.
        let lights = [0.5, -0.5].map(|x| Vec3::new(x, -0.75, -0.5).normalize());
        for vertex in out.iter_mut().flat_map(|(_, vertices)| vertices) {
            let [nx, ny, nz, _] = vertex.normal.map(|n| f32::from(n) / 127.0);
            let sum: f32 = lights.iter().map(|l| l.dot(Vec3::new(nx, ny, nz)).max(0.0)).sum();
            let light = (sum * 0.6 + 0.4).min(1.0);
            let [r, g, b, a] = vertex.color;
            let [r, g, b] = [r, g, b].map(|c| (f32::from(c) * light).round() as u8);
            vertex.color = [r, g, b, a];
        }
        for (paint, _) in &mut out {
            *paint = match *paint {
                Paint::Face => Paint::PortraitFace,
                Paint::FaceOnHat => Paint::PortraitFaceOnHat,
                other => other,
            };
        }
        out
    }
}

/// How many pixels make a block, and where the feet's middle is.
fn frame(ask: &Ask) -> (f32, [f32; 2]) {
    let [w, h] = ask.size;
    ((h / 1.95).min(w / 1.3), [w / 2.0, h - 2.0])
}
