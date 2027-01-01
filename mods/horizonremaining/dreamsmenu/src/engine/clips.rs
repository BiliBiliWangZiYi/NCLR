// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The player's animations: Bedrock clips, and the mixing of a held pose with a gesture.
use super::fnr_dreams_mth::{self as mth, DEG, lerp};
use glam::{EulerRot, Quat};
use serde_json::Value;
use std::{collections::HashMap, sync::OnceLock};

pub const ROOT: usize = 0;
pub const BODY: usize = 1;
pub const HEAD: usize = 2;
pub const RIGHT_ARM: usize = 3;
pub const RIGHT_FOREARM: usize = 7;
pub const SPINE: usize = 11;
const BONES: usize = 12;

/// Each bone's rotation in degrees, then its position.
pub type Frame = [[f32; 6]; BONES];

fn bone(name: &str) -> Option<usize> {
    Some(match name.to_ascii_lowercase().replace('_', "").as_str() {
        "root" | "waist" | "main" | "all" => ROOT,
        "body" | "torso" | "chest" => BODY,
        "head" => HEAD,
        "rightarm" => RIGHT_ARM,
        "leftarm" => 4,
        "rightleg" => 5,
        "leftleg" => 6,
        "rightforearm" | "rightlowerarm" | "rightarmlower" | "rightelbow" | "rightarm2" => RIGHT_FOREARM,
        "leftforearm" | "leftlowerarm" | "leftarmlower" | "leftelbow" | "leftarm2" => 8,
        "rightlowerleg" | "rightshin" | "rightleglower" | "rightknee" | "rightleg2" => 9,
        "leftlowerleg" | "leftshin" | "leftleglower" | "leftknee" | "leftleg2" => 10,
        "spine" | "belly" | "midriff" | "torsobend" => SPINE,
        _ => return None,
    })
}

struct Key {
    at: f32,
    pre: [f32; 3],
    post: [f32; 3],
    smooth: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Repeat {
    Loop,
    Once,
    Hold,
}

pub struct Clip {
    repeat: Repeat,
    length: f32,
    additive: bool,
    /// Rotation and position keys, in order of time.
    bones: [[Vec<Key>; 2]; BONES],
}

impl Clip {
    fn parse(value: &Value) -> Self {
        let mut bones: [[Vec<Key>; 2]; BONES] = Default::default();
        for (name, channels) in value["bones"].as_object().into_iter().flatten() {
            let Some(bone) = bone(name) else { continue };
            for (i, name) in ["rotation", "position"].into_iter().enumerate() {
                if let Some(channel) = channels.get(name) {
                    bones[bone][i] = keys(channel);
                }
            }
        }
        let last = bones.iter().flatten().flatten().map(|k| k.at).fold(0.0, f32::max);
        Self {
            repeat: match &value["loop"] {
                Value::Bool(true) => Repeat::Loop,
                Value::String(s) if s == "hold_on_last_frame" => Repeat::Hold,
                _ => Repeat::Once,
            },
            length: value["animation_length"].as_f64().map_or(last, |l| l as f32),
            additive: value["storynpc_additive"].as_bool().unwrap_or(false),
            bones,
        }
    }

    pub fn moves(&self, bone: usize) -> bool {
        self.bones[bone].iter().any(|c| !c.is_empty())
    }

    pub fn length(&self) -> f32 {
        self.length
    }

    /// It is held, rather than played once.
    pub fn is_pose(&self) -> bool {
        self.repeat != Repeat::Once
    }

    fn sample(&self, t: f32, out: &mut Frame) {
        let t = match self.repeat {
            Repeat::Loop if self.length > 0.0 => t.rem_euclid(self.length),
            Repeat::Loop => 0.0,
            Repeat::Once | Repeat::Hold => t.clamp(0.0, self.length),
        };
        for bone in (0..BONES).filter(|&b| self.moves(b)) {
            for (i, channel) in self.bones[bone].iter().enumerate() {
                out[bone][i * 3..][..3].copy_from_slice(&at(channel, t));
            }
        }
    }
}

fn keys(channel: &Value) -> Vec<Key> {
    let Some(timed) = channel.as_object().filter(|o| !o.contains_key("vector")) else {
        let v = vector(channel);
        return vec![Key { at: 0.0, pre: v, post: v, smooth: false }];
    };
    let mut keys: Vec<Key> = timed
        .iter()
        .filter_map(|(at, value)| {
            let at = at.parse().ok()?;
            let [pre, post] = ["pre", "post"].map(|side| value.get(side).map(vector));
            let post = post.or(pre).unwrap_or_else(|| vector(value));
            let smooth = value.get("lerp_mode").and_then(Value::as_str) == Some("catmullrom");
            Some(Key { at, pre: pre.unwrap_or(post), post, smooth })
        })
        .collect();
    keys.sort_by(|a, b| a.at.total_cmp(&b.at));
    keys
}

fn vector(value: &Value) -> [f32; 3] {
    let number = |v: &Value| {
        v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()).unwrap_or(0.0) as f32
    };
    match value.get("vector").unwrap_or(value) {
        Value::Array(a) => std::array::from_fn(|i| a.get(i).map_or(0.0, number)),
        Value::Object(_) => [0.0; 3],
        one => [number(one); 3],
    }
}

fn at(keys: &[Key], t: f32) -> [f32; 3] {
    let next = keys.partition_point(|k| k.at < t);
    let Some(hi) = keys.get(next).or(keys.last()) else { return [0.0; 3] };
    if hi.at == t || next == keys.len() {
        return hi.post;
    }
    let Some(before) = next.checked_sub(1) else { return hi.pre };
    let lo = &keys[before];
    let f = (t - lo.at) / (hi.at - lo.at);
    let (a, b) = (lo.post, hi.pre);
    if !lo.smooth && !hi.smooth {
        return std::array::from_fn(|i| a[i] + (b[i] - a[i]) * f);
    }
    let p0 = before.checked_sub(1).map_or(a, |i| keys[i].post);
    let p3 = keys.get(next + 1).map_or(b, |k| k.pre);
    std::array::from_fn(|i| mth::catmull(p0[i], a[i], b[i], p3[i], f))
}

fn all() -> &'static HashMap<String, Clip> {
    static CLIPS: OnceLock<HashMap<String, Clip>> = OnceLock::new();
    CLIPS.get_or_init(|| {
        let named = |(key, clip): (&String, &Value)| {
            (key.rsplit('.').next().unwrap_or(key).to_ascii_lowercase(), Clip::parse(clip))
        };
        // The player's own clips take the place of the original's, as there.
        let own = std::fs::read(super::Game::game_dir().join("config/dreamsmenu/player.animation.json")).ok();
        let own = own.and_then(|json| serde_json::from_slice::<Value>(&json).ok());
        let files = [mod_dreamsmenu::clips::STYLES, mod_dreamsmenu::clips::PLAYER].map(|json| serde_json::from_str(json).unwrap_or_default());
        let own = own.map(|mut own: Value| own.get_mut("animations").map(Value::take).unwrap_or(own));
        let mut all = HashMap::new();
        for file in files.iter().chain(&own) {
            all.extend(file.as_object().into_iter().flatten().filter(|(_, clip)| clip.is_object()).map(named));
        }
        all
    })
}

pub fn get(name: &str) -> Option<&'static Clip> {
    all().get(name)
}

/// The clip's name as it is kept here; `idle` for one that isn't.
pub fn name(name: &str) -> &'static str {
    all().get_key_value(name).map_or("idle", |(name, _)| name)
}

const POSE_BLEND: f32 = 0.6;
const GESTURE_BLEND: f32 = 0.35;
const GESTURE_OUT: f32 = 0.45;

/// Whether what is played turns the head by itself.
pub fn moves_head(animator: &Animator, t: f32) -> bool {
    let pose = get(animator.pose).filter(|_| animator.pose != "idle");
    [pose, animator.gesture(t)].into_iter().flatten().any(|c| c.moves(HEAD))
}

/// Plays a held pose with gestures over it, each change blended.
pub struct Animator {
    pose: &'static str,
    pose_start: f32,
    gesture: &'static str,
    gesture_start: f32,
    from: Frame,
    change_at: f32,
    change_length: f32,
    last: Option<Frame>,
}

impl Animator {
    pub fn new() -> Self {
        Self {
            pose: "",
            pose_start: 0.0,
            gesture: "",
            gesture_start: -100.0,
            from: Frame::default(),
            change_at: -100.0,
            change_length: POSE_BLEND,
            last: None,
        }
    }

    pub fn play(&mut self, name: &'static str, t: f32) {
        self.gesture = name;
        self.gesture_start = t;
        if !get(name).is_some_and(|g| g.additive) {
            self.change(t, GESTURE_BLEND);
        }
    }

    pub fn stop(&mut self, t: f32) {
        if self.gesture(t).is_some() {
            self.gesture = "";
            self.change(t, GESTURE_BLEND);
        }
    }

    pub fn pose(&self) -> &'static str {
        self.pose
    }

    /// The name of the gesture being played.
    pub fn gesture_name(&self, t: f32) -> Option<&'static str> {
        self.gesture(t).map(|_| self.gesture)
    }

    /// The gesture being played.
    pub fn gesture(&self, t: f32) -> Option<&'static Clip> {
        get(self.gesture).filter(|g| !g.is_pose() && t - self.gesture_start < g.length + GESTURE_OUT)
    }

    fn change(&mut self, t: f32, length: f32) {
        if let Some(last) = self.last {
            self.from = last;
            self.change_at = t;
            self.change_length = length;
        }
    }

    pub fn sample(&mut self, wanted: &'static str, t: f32) -> Frame {
        let wanted = if get(wanted).is_some() { wanted } else { "idle" };
        if wanted != self.pose {
            self.pose = wanted;
            self.pose_start = t;
            self.change(t, POSE_BLEND);
        }
        let mut out = Frame::default();
        if let Some(pose) = get(self.pose) {
            pose.sample(t - self.pose_start, &mut out);
        }
        let since = t - self.gesture_start;
        if let Some(g) = self.gesture(t).filter(|_| since >= 0.0) {
            let w = mth::smooth((g.length + GESTURE_OUT - since) / GESTURE_OUT);
            let mut with = if g.additive { Frame::default() } else { out };
            g.sample(since.min(g.length), &mut with);
            if g.additive {
                for (o, v) in out.iter_mut().flatten().zip(with.iter().flatten()) {
                    *o += v * w;
                }
            } else {
                out = mix(&out, &with, w, |bone| g.moves(bone));
            }
        }
        let s = mth::smooth((t - self.change_at) / self.change_length);
        if s < 1.0 {
            out = mix(&self.from, &out, s, |_| true);
        }
        self.last = Some(out);
        out
    }
}

fn mix(from: &Frame, to: &Frame, w: f32, moves: impl Fn(usize) -> bool) -> Frame {
    std::array::from_fn(|bone| {
        let (a, b) = (from[bone], to[bone]);
        if !moves(bone) {
            return a;
        }
        let mut out: [f32; 6] = std::array::from_fn(|i| lerp(w, a[i], b[i]));
        // Bends are an angle and a direction; every other bone turns the short way.
        if bone < RIGHT_FOREARM {
            let (z, y, x) = turn(a).slerp(turn(b), w).to_euler(EulerRot::ZYX);
            [out[0], out[1], out[2]] = [x / DEG, y / DEG, z / DEG];
        }
        out
    })
}

/// A bone's rotation.
pub fn turn(v: [f32; 6]) -> Quat {
    Quat::from_euler(EulerRot::ZYX, v[2] * DEG, v[1] * DEG, v[0] * DEG)
}
