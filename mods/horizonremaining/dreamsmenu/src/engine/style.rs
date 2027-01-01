// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The animation styles: how the player stands, greets, pets an animal and throws snow.
use super::fnr_dreams_mth::Dice;
use serde_json::Value;
use std::sync::OnceLock;

/// A clip a style plays, how often beside the others, and the face made with it.
pub struct Entry {
    pub clip: String,
    weight: usize,
    pub emotion: Option<String>,
}

/// A range of seconds.
type Span = [f32; 2];

pub struct Timing {
    pub pose_first: f32,
    pub pose_hold: Span,
    pub idle_hold: Span,
    pub gesture_first: f32,
    pub gesture: Span,
}

pub struct Look {
    pub idle_glance: bool,
    pub glance: Span,
    pub cursor_follow: f32,
    pub head_speed: f32,
    pub body_speed: f32,
}

impl Look {
    /// Never looks about.
    pub fn still(&self) -> bool {
        self.cursor_follow <= 0.001
    }
}

/// How the legs stand: the lean in degrees, how far down, then the thighs and the knees, right first.
#[derive(Clone, Copy)]
pub struct Stance {
    pub bend: f32,
    pub crouch: f32,
    pub thighs: [f32; 2],
    pub knees: [f32; 2],
}

/// Squatting to roll a snowball.
pub const SNOW: Stance = Stance { bend: 24.0, crouch: 0.36, thighs: [-1.0; 2], knees: [105.0; 2] };

pub struct Petting {
    pub stance: Stance,
    /// The arms' x and z, right first.
    pub arms: [[f32; 2]; 2],
    pub two_hands: bool,
    speed: f32,
    pub amp: f32,
    pub yaw: f32,
    pub elbow: f32,
    pub elbow_amp: f32,
    pats: bool,
    pub look_only: bool,
    pub time: f32,
    pub emotion: String,
}

impl Petting {
    /// Where the stroking hand is, from -1 to 1.
    pub fn stroke(&self, time: f32, phase: f32) -> f32 {
        let s = (time * self.speed + phase).sin();
        if self.pats { s.signum() * s.abs().powf(0.35) } else { s }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Underarm,
    Overhand,
    Wild,
    /// The ball flies by itself.
    Still,
}

pub struct Throw {
    pub kind: Kind,
    pub roll: f32,
    pub windup: f32,
    pub release: f32,
    pub follow: f32,
    pub speed: f32,
    pub arc_base: f32,
    pub arc_per_block: f32,
    /// How far off it may land.
    pub spread: f32,
    pub roll_emotion: String,
    pub throw_emotion: String,
}

impl Throw {
    pub fn total(&self) -> f32 {
        self.roll + self.windup + self.release + self.follow
    }
}

pub struct Style {
    pub id: &'static str,
    pub poses: Vec<Entry>,
    pub gestures: Vec<Entry>,
    pub hello: Option<Entry>,
    /// What it answers a wave with; none for a style that never does.
    pub reply: Option<String>,
    pub timing: Timing,
    pub look: Look,
    pub petting: Petting,
    pub throw: Throw,
}

impl Style {
    fn parse(id: &'static str, v: &Value) -> Self {
        let float = |v: &Value, key: &str, other: f32| v[key].as_f64().map_or(other, |f| f as f32);
        let text = |v: &Value, key: &str, other: &str| v[key].as_str().unwrap_or(other).to_owned();
        let entry = |v: &Value| {
            Some(Entry {
                clip: v.as_str().or_else(|| v["clip"].as_str())?.to_owned(),
                weight: v["weight"].as_u64().unwrap_or(1).max(1) as usize,
                emotion: v["emotion"].as_str().map(str::to_owned),
            })
        };
        let entries = |key: &str| v[key].as_array().into_iter().flatten().filter_map(entry).collect();
        let (t, l, p, s) = (&v["timing"], &v["look"], &v["petting"], &v["snowball"]);
        let kind = match s["kind"].as_str() {
            Some("underarm") => Kind::Underarm,
            Some("wild") => Kind::Wild,
            Some("still") => Kind::Still,
            _ => Kind::Overhand,
        };
        let takes = |key: &str, moving: f32, still: f32| float(s, key, if kind == Kind::Still { still } else { moving });
        Self {
            id,
            poses: entries("poses"),
            gestures: entries("gestures"),
            hello: entry(&v["hello"]),
            reply: (v["react"] != false).then(|| text(&v["react"], "wave", "wave")),
            timing: Timing {
                pose_first: float(t, "pose_first", 10.0),
                pose_hold: [float(t, "pose_hold_min", 8.0), float(t, "pose_hold_max", 16.0)],
                idle_hold: [float(t, "idle_hold_min", 10.0), float(t, "idle_hold_max", 22.0)],
                gesture_first: float(t, "gesture_first", 7.0),
                gesture: [float(t, "gesture_min", 8.0), float(t, "gesture_max", 16.0)],
            },
            look: Look {
                idle_glance: l["idle_glance"].as_bool().unwrap_or(true),
                glance: [float(l, "glance_min", 2.5), float(l, "glance_max", 5.5)],
                cursor_follow: float(l, "cursor_follow", 1.0),
                head_speed: float(l, "head_speed", 1.0),
                body_speed: float(l, "body_speed", 1.0),
            },
            petting: Petting {
                stance: Stance {
                    bend: float(p, "bend", 14.0),
                    crouch: float(p, "crouch", 0.3),
                    thighs: [float(p, "right_thigh", -1.45), float(p, "left_thigh", 0.1)],
                    knees: [float(p, "right_knee", 95.0), float(p, "left_knee", 95.0)],
                },
                arms: [
                    [float(p, "arm_x", -0.95), float(p, "arm_z", 0.05)],
                    [float(p, "left_arm_x", -0.35), float(p, "left_arm_z", -0.15)],
                ],
                two_hands: p["two_hands"] == true,
                speed: float(p, "stroke_speed", 4.2),
                amp: float(p, "stroke_amp", 0.2),
                yaw: float(p, "stroke_yaw", 0.15),
                elbow: float(p, "elbow", -25.0),
                elbow_amp: float(p, "elbow_amp", 10.0),
                pats: p["pats"] == true,
                look_only: p["look_only"] == true,
                time: float(p, "time", 4.5).clamp(1.5, 12.0),
                emotion: text(p, "emotion", "joy"),
            },
            throw: Throw {
                kind,
                roll: takes("roll_time", 1.1, 0.0),
                windup: takes("windup_time", 0.4, 0.0),
                release: takes("release_time", 0.22, 0.0),
                follow: takes("follow_time", 0.6, 0.3),
                speed: float(s, "speed", 6.0).max(2.0),
                arc_base: float(s, "arc_base", 0.5),
                arc_per_block: float(s, "arc_per_block", 0.2),
                spread: float(s, "spread", 0.0).max(0.0),
                roll_emotion: text(s, "roll_emotion", "neutral"),
                throw_emotion: text(s, "throw_emotion", "joy"),
            },
        }
    }

    pub fn pick_pose(&self, dice: &mut Dice) -> Option<&Entry> {
        pick(&self.poses, dice)
    }
    pub fn pick_gesture(&self, dice: &mut Dice) -> Option<&Entry> {
        pick(&self.gestures, dice)
    }
    /// The face the style makes with a clip; the last one listed counts.
    pub fn emotion(&self, clip: &str) -> Option<&str> {
        let all = self.poses.iter().chain(&self.gestures).chain(&self.hello);
        all.filter(|e| e.clip == clip).filter_map(|e| e.emotion.as_deref()).last()
    }
    pub fn animated(&self) -> bool {
        !self.poses.is_empty() || !self.gestures.is_empty() || self.hello.is_some()
    }
}

fn pick<'a>(all: &'a [Entry], dice: &mut Dice) -> Option<&'a Entry> {
    let total: usize = all.iter().map(|e| e.weight).sum();
    let mut roll = (total > 0).then(|| dice.below(total))?;
    all.iter().find(|e| {
        let hit = roll < e.weight;
        roll = roll.saturating_sub(e.weight);
        hit
    })
}

/// The style of this name, or the classic one.
pub fn get(id: &str) -> &'static Style {
    static STYLES: OnceLock<Vec<Style>> = OnceLock::new();
    let all = STYLES.get_or_init(|| {
        let parse = |&(id, json): &(&'static str, &str)| Style::parse(id, &serde_json::from_str(json).unwrap_or_default());
        mod_dreamsmenu::moves::STYLES.iter().map(parse).collect()
    });
    all.iter().find(|s| s.id == id).unwrap_or(&all[0])
}

/// The style the player wears.
pub fn worn() -> &'static Style {
    mod_dreamsmenu::config::read(|c| get(&c.animation_style))
}
