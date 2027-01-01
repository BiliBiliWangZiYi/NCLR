// First person drawing of the guns: bone models, animation clips, aiming, kick, player arms and muzzle flash, read from
// `assets/<ns>/gun_animations/`. Linked to: guns (which clip to play), lib (render_hand).

use mod_api::serde_json::{self, Value};
use mod_api::*;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex, RwLock};
use crate::locks::{MutexExt, RwLockExt};

// The assets folder that is read, with one subfolder per kind of file.
const DIRECTORY: &str = "gun_animations";
const SHOT: &str = "shot";
const AIM: &str = "aim";
const MODEL: &str = "model";
const CLIP: &str = "clip";

// A kick: the pose at its peak, the ticks to rise and to return, and the camera recoil of each shot
// (`camera_up`: how far it goes up; `camera_side`: largest sideways drift, in degrees).
#[derive(Clone, Copy)]
struct Shot {
    translation: [f32; 3],
    rotation: [f32; 3],
    rise: f32,
    fall: f32,
    camera_up: f32,
    camera_side: f32,
}

// Aiming: where the center of the gun ends up at full aim, `position` in blocks from the center of the screen
// ([right, up, toward you]; [0, 0, 0] puts the gun dead center), the rotation there, the ticks it takes to
// get there (`enter`) and back (`exit`), how many blocks the off hand item drops while aiming
// (`offhand_drop`; 0 leaves the other hand alone, for guns held with both hands), and how much
// the field of view narrows (`zoom`; 1 changes nothing, less than that brings the image closer). `hold` is the
// rest pose: how far the gun sits from the game's usual hand position when not aiming ([right, up, toward
// you], in blocks); it fades out while aiming, since the aim already ends where it was calibrated.
#[derive(Clone, Copy)]
struct Aim {
    position: [f32; 3],
    offhand_drop: f32,
    zoom: f32,
    rotation: [f32; 3],
    enter: f32,
    exit: f32,
    hold: [f32; 3],
}

// Animations of a gun without a file.
const DEFAULT_SHOT: Shot = Shot {
    translation: [0.0, 0.0, 0.1],
    rotation: [8.0, 0.0, 0.0],
    rise: 1.0,
    fall: 5.0,
    camera_up: 5.0,
    camera_side: 0.7,
};

const DEFAULT_AIM: Aim = Aim {
    position: [0.0, -0.2, 0.0],
    offhand_drop: 0.0,
    zoom: 0.85,
    rotation: [0.0, 0.0, 0.0],
    enter: 4.0,
    exit: 3.0,
    hold: [-0.29, 0.25, 0.14],
};

// The model of a gun drawn in the hand with boxes: a hierarchy of bones holding boxes, which are the elements of an
// item model JSON (each with its rotation and faces, UV if present), plus the scale the game gives the item
// in hand and the texture sprite.
#[derive(Clone)]
struct Cube {
    from: [f32; 3],
    to: [f32; 3],
    turn: Option<CubeTurn>,
    // The six faces in `native_draw_cube` order (down, up, north, south, west, east): `None` without the face,
    // `Some(None)` with the box's own UV and `Some(Some(uv))` with the UV from the file (0 to 16 per side).
    faces: [Option<Option<[f32; 4]>>; 6],
}

#[derive(Clone, Copy)]
struct CubeTurn {
    axis: [f32; 3],
    angle: f32,
    origin: [f32; 3],
}

// A bone: its boxes, the pivot it turns around (model space, 0 to 16 per side) and its child bones
// (indices into `Model::bones`), which follow its movement.
#[derive(Clone)]
struct Bone {
    name: String,
    cubes: Vec<Cube>,
    pivot: [f32; 3],
    children: Vec<usize>,
}

#[derive(Clone)]
struct Model {
    bones: Vec<Bone>,
    // Bones without a parent (where drawing starts).
    roots: Vec<usize>,
    scale: f32,
    sprite: String,
    // How many model units one unit of the original geometry is worth (the item model is that geometry scaled);
    // converts clip positions, which come in original geometry units.
    geo_scale: f32,
    // Signs that turn the clip rotations (X, Y, Z) into the degrees used when drawing: the original has X and Y inverted
    // and Z unchanged, so the default is [-1, -1, 1]. If a rotation comes out backwards, flip its sign in the model.
    rotation_signs: [f32; 3],
    // The muzzle flash, drawn with the gun (the `flash` block of the model).
    flash: Option<Flash>,
    // The bones where the player's arms are drawn (the `arms` block of the model), each with its pivot in original
    // geometry units.
    arms: Vec<(String, [f32; 3])>,
    // Whether the arm is stretched out, pointing, in third person (`"pose": "point"`).
    points: bool,
}

// Muzzle flash: the bone it follows, its center (model space, 0 to 16 per side), the side of the square
// (original units: 1.0 = 16 geometry units) and the sprite.
#[derive(Clone)]
struct Flash {
    bone: String,
    position: [f32; 3],
    size: f32,
    sprite: String,
}

// The flash that is lit now: which gun, for how many ticks, and the random roll.
struct LiveFlash {
    gun: String,
    age: u32,
    angle: f32,
    mirrored: bool,
}

const FLASH_TICKS: u32 = 2;
// Full light (block 15, sky 15).
const FULL_LIGHT: u32 = 0x00F0_00F0;

static LIVE_FLASH: Mutex<Option<LiveFlash>> = Mutex::new(None);
// Set once a flash has really been drawn (the sprite exists): only then is the shooter's flash particle hidden.
static FLASH_WORKS: AtomicBool = AtomicBool::new(false);

// Lights the gun's flash; `roll` and `mirrored` are picked at random by the caller.
pub fn flash(gun: &str, roll: f32, mirrored: bool) {
    *LIVE_FLASH.guard() = Some(LiveFlash {
        gun: gun.to_string(),
        age: 0,
        angle: roll * 360.0,
        mirrored,
    });
}

fn tick_flash() {
    let mut live = LIVE_FLASH.guard();
    if let Some(flash) = live.as_mut() {
        flash.age += 1;
        if flash.age >= FLASH_TICKS {
            *live = None;
        }
    }
}

pub fn points_arm(gun: &str) -> bool {
    MODELS.read_guard().get(gun).is_some_and(|model| model.points)
}

// Whether this gun's flash is drawn in the hand (the model has `flash` and drawing has worked).
pub fn draws_flash(gun: &str) -> bool {
    FLASH_WORKS.load(AtomicOrdering::Relaxed)
        && MODELS.read_guard().get(gun).is_some_and(|model| model.flash.is_some())
}

// The four corners (top left, bottom left, bottom right, top right) of a square of half side `half`
// around `center`, facing +z and rolled by `angle` degrees.
fn flash_corners(center: [f32; 3], half: f32, angle: f32) -> [[f32; 3]; 4] {
    let (sin, cos) = angle.to_radians().sin_cos();
    [[-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0], [1.0, 1.0]].map(|[x, y]: [f32; 2]| {
        [
            center[0] + half * (x * cos - y * sin),
            center[1] + half * (x * sin + y * cos),
            center[2],
        ]
    })
}

fn read_flash(json: &Value) -> Option<Flash> {
    let flash = json.get("flash")?;
    Some(Flash {
        bone: flash.get("bone")?.as_str()?.to_string(),
        position: read_triple(flash, "position", [8.0, 8.0, 0.0]),
        size: flash.get("size").and_then(Value::as_f64).unwrap_or(1.0).clamp(0.0, 8.0) as f32,
        sprite: flash
            .get("sprite")
            .and_then(Value::as_str)
            .unwrap_or("scguns:item/muzzle_flash")
            .to_string(),
    })
}

// A keyframe: the time (seconds into the clip), the value, and whether the curve into it is smooth (catmull-rom)
// or straight.
#[derive(Clone, Copy)]
struct Key {
    time: f32,
    value: [f32; 3],
    smooth: bool,
}

// Keyframes of a bone: rotation (degrees), position and scale.
#[derive(Clone, Default)]
struct Tracks {
    rotation: Vec<Key>,
    position: Vec<Key>,
    scale: Vec<Key>,
}

// An animation clip: length (seconds) and the keyframes of each bone, with the original values.
#[derive(Clone)]
struct Clip {
    length: f32,
    bones: BTreeMap<String, Tracks>,
}

// The clip playing: which gun, which clip, when it started (client ticks) and speed (1 = as in the original).
#[derive(Clone)]
struct ClipPlay {
    gun: String,
    name: String,
    start: f32,
    speed: f32,
}

// The pose of a bone at one moment of the clip.
#[derive(Clone, Copy)]
struct BonePose {
    rotation: [f32; 3],
    position: [f32; 3],
    scale: [f32; 3],
}

// Loaded animations, by gun id (`scguns:musket`).
static SHOTS: RwLock<BTreeMap<String, Shot>> = RwLock::new(BTreeMap::new());
static AIMS: RwLock<BTreeMap<String, Aim>> = RwLock::new(BTreeMap::new());
static MODELS: RwLock<BTreeMap<String, Model>> = RwLock::new(BTreeMap::new());
// Clips of each gun, by gun id and then clip name (`shoot`, `aim_shoot`, `draw`, `reload`).
static CLIPS: RwLock<BTreeMap<String, BTreeMap<String, Clip>>> = RwLock::new(BTreeMap::new());
static CLIP_PLAY: Mutex<Option<ClipPlay>> = Mutex::new(None);

// The kick playing: which one, when it started (client ticks) and the pose scale.
#[derive(Clone, Copy)]
struct Playing {
    shot: Shot,
    start: u32,
    scale: f32,
}

static PLAYING: Mutex<Option<Playing>> = Mutex::new(None);

// How far the aim is done (0 to 1) and the time (ticks) of the last frame that checked it.
struct AimState {
    amount: f32,
    at: f32,
}

static AIM_STATE: Mutex<AimState> = Mutex::new(AimState {
    amount: 0.0,
    at: -1000.0,
});

// Client ticks, to time the animations.
static TICKS: AtomicU32 = AtomicU32::new(0);

pub fn tick() {
    TICKS.fetch_add(1, AtomicOrdering::Relaxed);
    tick_flash();
}

// Where the game puts the main hand item in first person, from the center of the screen: 0.56 block toward the
// hand's side (right; left for left handed players) and 0.52 down. Aiming undoes this so the gun ends
// where `position` says.
const HAND_SIDE: f32 = 0.56;
const HAND_DOWN: f32 = 0.52;

// How much of the walking bob aiming removes (0.75 = the gun bobs 75% less on screen).
const BOB_CANCEL: f32 = 0.75;

// The current time in ticks, including the fraction of the tick.
fn now(partial: f32) -> f32 {
    TICKS.load(AtomicOrdering::Relaxed) as f32 + partial
}

// Id of the first gun known to the animations for which `matches` says yes (the client knows a gun
// by its animation files: `aim/` or `shot/`).
pub fn find_gun(matches: impl Fn(&str) -> bool) -> Option<String> {
    let aims = AIMS.read_guard();
    let shots = SHOTS.read_guard();
    let found = aims
        .keys()
        .chain(shots.keys())
        .find(|id| matches(id.as_str()))
        .cloned();
    found
}

// How much the field of view narrows when aiming this gun.
pub fn zoom(gun: &str) -> f32 {
    AIMS.read_guard()
        .get(gun)
        .map_or(DEFAULT_AIM.zoom, |aim| aim.zoom)
}

// Camera recoil of the gun per shot: (how far up, largest sideways drift), in degrees.
pub fn camera_kick(gun: &str) -> (f32, f32) {
    let shot = SHOTS
        .read_guard()
        .get(gun)
        .copied()
        .unwrap_or(DEFAULT_SHOT);
    (shot.camera_up, shot.camera_side)
}

// Starts the gun's kick (the shot happened). `scale` shrinks the pose (when aiming, for example). If the model has a
// shoot clip, the clip animates the kick and the generic one is skipped.
pub fn play_shot(gun: &str, scale: f32, aiming: bool) {
    let name = if aiming { "aim_shoot" } else { "shoot" };
    if play_clip(gun, name, None) || play_clip(gun, "shoot", None) {
        return;
    }
    let shot = SHOTS
        .read_guard()
        .get(gun)
        .copied()
        .unwrap_or(DEFAULT_SHOT);
    *PLAYING.guard() = Some(Playing {
        shot,
        start: TICKS.load(AtomicOrdering::Relaxed),
        scale,
    });
}

// Shape of the kick (0 to 1) `ticks` after it starts: rises fast to the peak and returns slowly.
fn shot_curve(ticks: f32, rise: f32, fall: f32) -> f32 {
    let (rise, fall) = (rise.max(0.01), fall.max(0.01));
    if ticks <= 0.0 {
        0.0
    } else if ticks < rise {
        let u = ticks / rise;
        1.0 - (1.0 - u) * (1.0 - u)
    } else if ticks < rise + fall {
        let u = (ticks - rise) / fall;
        (1.0 - u) * (1.0 - u)
    } else {
        0.0
    }
}

// How much of the aim applies now (0 to 1, eased at both ends). Advances by the time since the last
// frame: `enter` ticks to reach 1 while aiming, `exit` ticks to return to 0. A long gap without
// frames (the gun left the hand) starts over.
fn aim_amount(aim: &Aim, aiming: bool, at: f32) -> f32 {
    let mut state = AIM_STATE.guard();
    let mut elapsed = at - state.at;
    if elapsed > 20.0 {
        state.amount = 0.0;
        elapsed = 0.0;
    }
    let elapsed = elapsed.max(0.0);
    let rate = if aiming {
        1.0 / aim.enter.max(0.01)
    } else {
        -1.0 / aim.exit.max(0.01)
    };
    state.amount = (state.amount + rate * elapsed).clamp(0.0, 1.0);
    state.at = state.at.max(at);
    state.amount * state.amount * (3.0 - 2.0 * state.amount)
}

// The off hand item sinks off screen while aiming and comes back up after, in step with the gun.
// Called every frame for the off hand while the main hand holds a gun.
pub fn offhand(gun: &str, translation: &mut [f32; 3]) {
    let aim = AIMS.read_guard().get(gun).copied().unwrap_or(DEFAULT_AIM);
    if aim.offhand_drop <= 0.0 {
        return;
    }
    let amount = AIM_STATE.guard().amount;
    translation[1] -= aim.offhand_drop * amount * amount * (3.0 - 2.0 * amount);
}

// Rest pose of a bone model gun: how far it sits from the game's usual hand position (`hold` in
// `aim/<gun>.json`; without the field the default applies, measured in the original). The offset fades with the aim
// progress, so at full aim the gun ends where the aim was calibrated. Called every frame after `apply`, which
// is what advances the aim. With the left hand the side flips.
pub fn hold(gun: &str, left_handed: bool) -> [f32; 3] {
    let aim = AIMS.read_guard().get(gun).copied().unwrap_or(DEFAULT_AIM);
    let amount = AIM_STATE.guard().amount;
    let free = 1.0 - amount * amount * (3.0 - 2.0 * amount);
    let side = if left_handed { -1.0 } else { 1.0 };
    [
        aim.hold[0] * side * free,
        aim.hold[1] * free,
        aim.hold[2] * free,
    ]
}

// Adds aim and kick to the hand pose of this frame. `partial` is the fraction of the tick.
pub fn apply(
    gun: &str,
    aiming: bool,
    left_handed: bool,
    bob: [f32; 2],
    partial: f32,
    translation: &mut [f32; 3],
    rotation: &mut [f32; 3],
) {
    let at = now(partial);
    let aim = AIMS.read_guard().get(gun).copied().unwrap_or(DEFAULT_AIM);
    let held = aim_amount(&aim, aiming, at);
    if held > 0.0 {
        let side = if left_handed { HAND_SIDE } else { -HAND_SIDE };
        let offset = [
            aim.position[0] + side,
            aim.position[1] + HAND_DOWN,
            aim.position[2],
        ];
        for axis in 0..3 {
            translation[axis] += offset[axis] * held;
            rotation[axis] += aim.rotation[axis] * held;
        }
        // The walking bob shakes a centered gun: remove part of it while aiming.
        translation[0] -= BOB_CANCEL * bob[0] * held;
        translation[1] -= BOB_CANCEL * bob[1] * held;
    }
    let Some(playing) = *PLAYING.guard() else {
        return;
    };
    let ticks = TICKS
        .load(AtomicOrdering::Relaxed)
        .saturating_sub(playing.start) as f32
        + partial;
    let amount = shot_curve(ticks, playing.shot.rise, playing.shot.fall) * playing.scale;
    if amount > 0.0 {
        for axis in 0..3 {
            translation[axis] += playing.shot.translation[axis] * amount;
            rotation[axis] += playing.shot.rotation[axis] * amount;
        }
    }
}

// A list of three numbers from the file; a missing field uses the default.
fn read_triple(json: &Value, key: &str, default: [f32; 3]) -> [f32; 3] {
    let Some(list) = json.get(key).and_then(Value::as_array) else {
        return default;
    };
    let mut out = default;
    for (slot, value) in out.iter_mut().zip(list) {
        if let Some(number) = value.as_f64() {
            *slot = number as f32;
        }
    }
    out
}

fn read_number(json: &Value, key: &str, default: f32) -> f32 {
    json.get(key)
        .and_then(Value::as_f64)
        .map_or(default, |value| value as f32)
}

fn read_shot(json: &Value) -> Shot {
    Shot {
        translation: read_triple(json, "translation", DEFAULT_SHOT.translation),
        rotation: read_triple(json, "rotation", DEFAULT_SHOT.rotation),
        rise: read_number(json, "rise", DEFAULT_SHOT.rise),
        fall: read_number(json, "fall", DEFAULT_SHOT.fall),
        camera_up: read_number(json, "camera_up", DEFAULT_SHOT.camera_up),
        camera_side: read_number(json, "camera_side", DEFAULT_SHOT.camera_side),
    }
}

fn read_aim(json: &Value) -> Aim {
    Aim {
        position: read_triple(json, "position", DEFAULT_AIM.position),
        rotation: read_triple(json, "rotation", DEFAULT_AIM.rotation),
        offhand_drop: read_number(json, "offhand_drop", DEFAULT_AIM.offhand_drop),
        zoom: read_number(json, "zoom", DEFAULT_AIM.zoom),
        enter: read_number(json, "enter", DEFAULT_AIM.enter),
        exit: read_number(json, "exit", DEFAULT_AIM.exit),
        hold: read_triple(json, "hold", DEFAULT_AIM.hold),
    }
}

// Starts a clip of the gun. `ticks` is how long it must last (a reload lasts as long as the gun takes to
// reload); without it, the original speed is used. Returns whether the gun has the clip.
pub fn play_clip(gun: &str, name: &str, ticks: Option<f32>) -> bool {
    let clips = CLIPS.read_guard();
    let Some(clip) = clips.get(gun).and_then(|clips| clips.get(name)) else {
        return false;
    };
    let speed = match ticks {
        Some(ticks) if ticks > 0.0 => clip.length / (ticks / 20.0),
        _ => 1.0,
    };
    *CLIP_PLAY.guard() = Some(ClipPlay {
        gun: gun.to_string(),
        name: name.to_string(),
        start: TICKS.load(AtomicOrdering::Relaxed) as f32,
        speed,
    });
    true
}

// Catmull-rom interpolation between frame `i` and the next.
fn catmull(keys: &[Key], i: usize, u: f32) -> [f32; 3] {
    let p0 = keys[i.saturating_sub(1)].value;
    let p1 = keys[i].value;
    let p2 = keys[i + 1].value;
    let p3 = keys[(i + 2).min(keys.len() - 1)].value;
    let mut out = [0.0; 3];
    for axis in 0..3 {
        out[axis] = 0.5
            * (2.0 * p1[axis]
                + (-p0[axis] + p2[axis]) * u
                + (2.0 * p0[axis] - 5.0 * p1[axis] + 4.0 * p2[axis] - p3[axis]) * u * u
                + (-p0[axis] + 3.0 * p1[axis] - 3.0 * p2[axis] + p3[axis]) * u * u * u);
    }
    out
}

// Value of a keyframe list at `time`: it holds still before the first and after the last.
fn sample(keys: &[Key], time: f32, default: [f32; 3]) -> [f32; 3] {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return default;
    };
    if time <= first.time {
        return first.value;
    }
    if time >= last.time {
        return last.value;
    }
    let Some(i) = keys.iter().rposition(|key| key.time <= time) else {
        return first.value;
    };
    let (from, to) = (keys[i], keys[i + 1]);
    let u = ((time - from.time) / (to.time - from.time).max(1e-6)).clamp(0.0, 1.0);
    if to.smooth {
        catmull(keys, i, u)
    } else {
        [
            from.value[0] + (to.value[0] - from.value[0]) * u,
            from.value[1] + (to.value[1] - from.value[1]) * u,
            from.value[2] + (to.value[2] - from.value[2]) * u,
        ]
    }
}

// Bone poses of the clip playing, by bone name (empty when no clip of this gun is playing).
fn current_poses(gun: &str, partial: f32) -> BTreeMap<String, BonePose> {
    let mut poses = BTreeMap::new();
    let clips = CLIPS.read_guard();
    let Some(clips) = clips.get(gun) else {
        return poses;
    };
    // The `idle` clip is the rest pose (the arms); the clip being played overrides it.
    if let Some(idle) = clips.get("idle") {
        add_poses(&mut poses, idle, 0.0);
    }
    let play = match CLIP_PLAY.guard().as_ref() {
        Some(play) if play.gun == gun => play.clone(),
        _ => return poses,
    };
    let seconds = (now(partial) - play.start).max(0.0) / 20.0 * play.speed;
    let Some(clip) = clips.get(&play.name) else {
        return poses;
    };
    if seconds >= clip.length {
        // The clip ended: the bone returns to rest.
        *CLIP_PLAY.guard() = None;
        return poses;
    }
    add_poses(&mut poses, clip, seconds);
    poses
}

fn add_poses(poses: &mut BTreeMap<String, BonePose>, clip: &Clip, seconds: f32) {
    for (bone, tracks) in &clip.bones {
        poses.insert(
            bone.clone(),
            BonePose {
                rotation: sample(&tracks.rotation, seconds, [0.0, 0.0, 0.0]),
                position: sample(&tracks.position, seconds, [0.0, 0.0, 0.0]),
                scale: sample(&tracks.scale, seconds, [1.0, 1.0, 1.0]),
            },
        );
    }
}

// Reads a keyframe list: each one is `[time, x, y, z, 1 if the curve is smooth]`.
fn read_keys(value: Option<&Value>) -> Vec<Key> {
    let Some(list) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|key| {
            let key = key.as_array()?;
            if key.len() < 4 {
                return None;
            }
            Some(Key {
                time: key[0].as_f64()? as f32,
                value: [
                    key[1].as_f64()? as f32,
                    key[2].as_f64()? as f32,
                    key[3].as_f64()? as f32,
                ],
                smooth: key.get(4).and_then(Value::as_f64).unwrap_or(0.0) > 0.5,
            })
        })
        .collect()
}

// Reads the clips of a gun (`clips`: name, `length` and `bones` with `rotation`, `position` and `scale`).
fn read_clips(json: &Value) -> BTreeMap<String, Clip> {
    let mut clips = BTreeMap::new();
    let Some(object) = json.get("clips").and_then(Value::as_object) else {
        return clips;
    };
    for (name, clip) in object {
        let length = clip
            .get("length")
            .and_then(Value::as_f64)
            .unwrap_or(1.0)
            .max(0.01) as f32;
        let mut bones = BTreeMap::new();
        if let Some(list) = clip.get("bones").and_then(Value::as_object) {
            for (bone, tracks) in list {
                bones.insert(
                    bone.clone(),
                    Tracks {
                        rotation: read_keys(tracks.get("rotation")),
                        position: read_keys(tracks.get("position")),
                        scale: read_keys(tracks.get("scale")),
                    },
                );
            }
        }
        clips.insert(name.clone(), Clip { length, bones });
    }
    clips
}

// Reads a box (one element of an item model).
fn read_cube(element: &Value) -> Cube {
    let turn = element.get("rotation").and_then(|turn| {
        let axis = match turn.get("axis")?.as_str()? {
            "x" => [1.0, 0.0, 0.0],
            "y" => [0.0, 1.0, 0.0],
            "z" => [0.0, 0.0, 1.0],
            _ => return None,
        };
        Some(CubeTurn {
            axis,
            angle: turn.get("angle")?.as_f64()? as f32,
            origin: read_triple(turn, "origin", [8.0, 8.0, 8.0]),
        })
    });
    let mut faces: [Option<Option<[f32; 4]>>; 6] = [None; 6];
    for (slot, key) in ["down", "up", "north", "south", "west", "east"]
        .iter()
        .enumerate()
    {
        let Some(face) = element.get("faces").and_then(|faces| faces.get(*key)) else {
            continue;
        };
        let uv = face
            .get("uv")
            .and_then(Value::as_array)
            .filter(|uv| uv.len() == 4)
            .and_then(|uv| {
                Some([
                    uv[0].as_f64()? as f32,
                    uv[1].as_f64()? as f32,
                    uv[2].as_f64()? as f32,
                    uv[3].as_f64()? as f32,
                ])
            });
        faces[slot] = Some(uv);
    }
    Cube {
        from: read_triple(element, "from", [0.0; 3]),
        to: read_triple(element, "to", [0.0; 3]),
        turn,
        faces,
    }
}

// Reads a gun model: the right hand first person scale, the texture and the bones (`bones`, each with
// `name`, `parent`, `pivot` and `cubes`). A plain item model JSON (`elements`) becomes a single bone.
fn read_model(json: &Value) -> Option<Model> {
    let scale = json
        .get("display")
        .and_then(|display| display.get("firstperson_righthand"))
        .and_then(|hand| hand.get("scale"))
        .and_then(Value::as_array)
        .and_then(|scale| scale.first())
        .and_then(Value::as_f64)
        .unwrap_or(1.0) as f32;
    let textures = json.get("textures")?.as_object()?;
    let sprite = textures
        .get("0")
        .or_else(|| textures.values().next())?
        .as_str()?
        .to_string();
    let mut bones: Vec<Bone> = Vec::new();
    let mut roots = Vec::new();
    if let Some(list) = json.get("bones").and_then(Value::as_array) {
        let mut index: BTreeMap<String, usize> = BTreeMap::new();
        for bone in list {
            let at = bones.len();
            bones.push(Bone {
                name: bone
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                cubes: bone
                    .get("cubes")
                    .and_then(Value::as_array)
                    .map(|cubes| cubes.iter().map(read_cube).collect())
                    .unwrap_or_default(),
                pivot: read_triple(bone, "pivot", [8.0, 8.0, 8.0]),
                children: Vec::new(),
            });
            let parent = bone
                .get("parent")
                .and_then(Value::as_str)
                .and_then(|parent| index.get(parent).copied());
            match parent {
                Some(parent) => bones[parent].children.push(at),
                None => roots.push(at),
            }
            if let Some(name) = bone.get("name").and_then(Value::as_str) {
                index.insert(name.to_string(), at);
            }
        }
    } else {
        bones.push(Bone {
            name: String::new(),
            cubes: json
                .get("elements")?
                .as_array()?
                .iter()
                .map(read_cube)
                .collect(),
            pivot: [8.0, 8.0, 8.0],
            children: Vec::new(),
        });
        roots.push(0);
    }
    Some(Model {
        bones,
        roots,
        scale,
        sprite,
        geo_scale: json
            .get("geo_scale")
            .and_then(Value::as_f64)
            .unwrap_or(1.0) as f32,
        rotation_signs: read_triple(json, "rotation_signs", [-1.0, -1.0, 1.0]),
        flash: read_flash(json),
        points: json.get("pose").and_then(Value::as_str) == Some("point"),
        arms: json
            .get("arms")
            .and_then(Value::as_object)
            .map(|arms| {
                arms.keys()
                    .map(|name| {
                        let pivot = read_triple(&json["arms"], name, [0.0; 3]);
                        (name.clone(), pivot)
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}

// Whether the gun has a model to draw with boxes (a file in `model/`).
pub fn has_model(gun: &str) -> bool {
    MODELS.read_guard().contains_key(gun)
}

// What the hand that is not holding the gun does in first person: the item it carries (two handed guns only) and its
// swing when interacting with something (0 to 1).
#[derive(Clone, Copy, Default)]
pub struct OtherHand<'a> {
    pub item: Option<&'a ItemStack>,
    pub swing: f32,
}

// How far (blocks, along the arm) and how much (degrees) the arm reaches when interacting.
const REACH: f32 = 0.2;
const REACH_TURN: f32 = 25.0;

// Draws the first person gun with boxes instead of the game's drawing. `translation` and `rotation` are the aim
// and kick pose (from `apply`), `side` is 1 for a right main hand and -1 for a left one, and `equip` is how far the
// item is lowered while switching. The pose stack of `draw` starts in hand space, without the game's pose or item
// placement, so this repeats what the game does: the pose, the hand position (0.56 aside, 0.52 down, 0.72
// forward), the display scale and the model center. Returns whether any box was drawn.
pub fn draw_model(
    draw: &mut dyn BlockEntityDrawContext,
    gun: &str,
    translation: [f32; 3],
    rotation: [f32; 3],
    side: f32,
    equip: f32,
    partial: f32,
    skin: Option<(&str, bool)>,
    other_hand: OtherHand<'_>,
) -> bool {
    let models = MODELS.read_guard();
    let Some(model) = models.get(gun) else {
        return false;
    };
    draw.push();
    draw.translate(translation);
    draw.rotate_about([1.0, 0.0, 0.0], rotation[0], [0.0, 0.0, 0.0]);
    draw.rotate_about([0.0, 1.0, 0.0], rotation[1], [0.0, 0.0, 0.0]);
    draw.rotate_about([0.0, 0.0, 1.0], rotation[2], [0.0, 0.0, 0.0]);
    draw.translate([HAND_SIDE * side, -HAND_DOWN - 0.6 * equip, -0.72]);
    draw.scale([model.scale, model.scale, model.scale]);
    draw.translate([-0.5, -0.5, -0.5]);
    let poses = current_poses(gun, partial);
    let mut drew = false;
    for &root in &model.roots {
        drew |= draw_bone(draw, model, &poses, root);
    }
    if let Some((sprite, slim)) = skin {
        for (name, pivot) in &model.arms {
            for &root in &model.roots {
                at_bone(draw, model, &poses, root, name, &mut |draw, bone| {
                    let left = name.starts_with("left");
                    let hand = if left {
                        other_hand
                    } else {
                        OtherHand::default()
                    };
                    draw_arm(draw, model, bone, *pivot, left, sprite, slim, hand)
                });
            }
        }
    }
    // The flash goes last: its full light applies to everything drawn after it.
    if let Some(flash) = &model.flash {
        if let Some(live) = LIVE_FLASH.guard().as_ref().filter(|live| live.gun == gun) {
            // Grows from half to full size while it lasts.
            let grow = 0.5 + 0.5 * ((live.age as f32 + partial) / FLASH_TICKS as f32).clamp(0.0, 1.0);
            for &root in &model.roots {
                at_bone(draw, model, &poses, root, &flash.bone, &mut |draw, _| {
                    draw_flash(draw, model, flash, live, grow)
                });
            }
        }
    }
    draw.pop();
    drew
}

// Pushes a bone's pose (the clip's offset and rotation around the pivot); the caller pops it.
fn push_bone(
    draw: &mut dyn BlockEntityDrawContext,
    model: &Model,
    poses: &BTreeMap<String, BonePose>,
    index: usize,
) {
    let bone = &model.bones[index];
    let pose = poses.get(&bone.name).copied();
    let pivot = [
        bone.pivot[0] / 16.0,
        bone.pivot[1] / 16.0,
        bone.pivot[2] / 16.0,
    ];
    draw.push();
    if let Some(pose) = pose {
        let unit = model.geo_scale / 16.0;
        draw.translate([
            -pose.position[0] * unit,
            pose.position[1] * unit,
            pose.position[2] * unit,
        ]);
    }
    draw.translate(pivot);
    if let Some(pose) = pose {
        let signs = model.rotation_signs;
        draw.rotate_about([0.0, 0.0, 1.0], signs[2] * pose.rotation[2], [0.0, 0.0, 0.0]);
        draw.rotate_about([0.0, 1.0, 0.0], signs[1] * pose.rotation[1], [0.0, 0.0, 0.0]);
        draw.rotate_about([1.0, 0.0, 0.0], signs[0] * pose.rotation[0], [0.0, 0.0, 0.0]);
        if pose.scale != [1.0, 1.0, 1.0] {
            draw.scale(pose.scale);
        }
    }
    draw.translate([-pivot[0], -pivot[1], -pivot[2]]);
}

// Walks down the tree to the bone `name`, pushing the same poses used to draw, and runs `action` on it.
fn at_bone(
    draw: &mut dyn BlockEntityDrawContext,
    model: &Model,
    poses: &BTreeMap<String, BonePose>,
    index: usize,
    name: &str,
    action: &mut dyn FnMut(&mut dyn BlockEntityDrawContext, &Bone),
) {
    let bone = &model.bones[index];
    push_bone(draw, model, poses, index);
    if bone.name == name {
        action(draw, bone);
    }
    for &child in &bone.children {
        at_bone(draw, model, poses, child, name, action);
    }
    draw.pop();
}

fn draw_flash(
    draw: &mut dyn BlockEntityDrawContext,
    model: &Model,
    flash: &Flash,
    live: &LiveFlash,
    grow: f32,
) {
    let center = flash.position.map(|value| value / 16.0);
    let half = flash.size * model.geo_scale * grow / 2.0;
    let uv = if live.mirrored {
        [16.0, 0.0, 0.0, 16.0]
    } else {
        [0.0, 0.0, 16.0, 16.0]
    };
    draw.set_light(FULL_LIGHT);
    if draw.quad(&flash.sprite, flash_corners(center, half, live.angle), uv, 0xFFFFFF) {
        FLASH_WORKS.store(true, AtomicOrdering::Relaxed);
    }
}

// The original's numbers for each player arm: scale and offset (blocks) applied before it.
const RIGHT_ARM: ([f32; 3], [f32; 3]) = ([0.66, 0.78, 0.66], [0.25, -0.1, 0.1625]);
const LEFT_ARM: ([f32; 3], [f32; 3]) = ([0.66, 0.79, 0.66], [-0.25, -0.1, 0.1625]);

// Player arm and sleeve at bone `bone`, whose pivot in the original geometry is `pivot` (its units).
fn draw_arm(
    draw: &mut dyn BlockEntityDrawContext,
    model: &Model,
    bone: &Bone,
    pivot: [f32; 3],
    left: bool,
    sprite: &str,
    slim: bool,
    hand: OtherHand<'_>,
) {
    let (scale, shift) = if left { LEFT_ARM } else { RIGHT_ARM };
    let pivot = pivot.map(|value| value / 16.0);
    draw.push();
    draw.translate(bone.pivot.map(|value| value / 16.0));
    draw.scale([model.geo_scale; 3]);
    draw.translate(std::array::from_fn(|axis| {
        scale[axis] * (pivot[axis] + shift[axis]) - pivot[axis]
    }));
    draw.scale(scale);
    // Interacting with something: this arm reaches forward and comes back (the gun hand stays firm).
    let reach = (hand.swing.clamp(0.0, 1.0) * std::f32::consts::PI).sin();
    if reach > 0.001 {
        draw.translate([0.0, REACH * reach, 0.0]);
        draw.rotate_about([1.0, 0.0, 0.0], -REACH_TURN * reach, [0.0; 3]);
    }
    // The off hand item sits on the second pixel from the tip of the arm (the last one is the fingers), turned as the
    // game turns a held item. The arm is stretched unevenly; the item is not.
    if let Some(stack) = hand.item {
        let center = if slim { 0.5 } else { 1.0 };
        draw.push();
        draw.translate([center / 16.0, 8.5 / 16.0, -2.0 / 16.0]);
        draw.scale([1.0, scale[0] / scale[1], scale[0] / scale[2]]);
        draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0; 3]);
        draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
        draw.item(stack, ItemDisplayContext::ThirdPersonLeftHand, None, 0);
        draw.pop();
    }
    // The player arm box, in texels, as in the game's model.
    let width = if slim { 3.0 } else { 4.0 };
    let x = if left {
        -1.0
    } else if slim {
        -2.0
    } else {
        -3.0
    };
    let (skin, sleeve) = if left {
        ([32.0, 48.0], [48.0, 48.0])
    } else {
        ([40.0, 16.0], [40.0, 32.0])
    };
    for (texture, inflate) in [(skin, 0.0), (sleeve, 0.25)] {
        for (corners, uv) in arm_faces([x, -2.0, -2.0], [width, 12.0, 4.0], texture, inflate) {
            draw.quad(sprite, corners, uv, 0xFFFFFF);
        }
    }
    draw.pop();
}

// The six faces of an entity box (position and size in texels, `texture` its corner on the 64x64 skin): corners
// in blocks, in `quad` order, and UV (16 per side), built the way the game's `ModelPart.Cube` does it.
fn arm_faces(
    from: [f32; 3],
    size: [f32; 3],
    texture: [f32; 2],
    inflate: f32,
) -> [([[f32; 3]; 4], [f32; 4]); 6] {
    let [x0, y0, z0] = from.map(|value| (value - inflate) / 16.0);
    let [x1, y1, z1]: [f32; 3] =
        std::array::from_fn(|axis| (from[axis] + size[axis] + inflate) / 16.0);
    let [w, h, d] = size;
    let [u, v] = texture;
    let (u0, u1, u2) = (u, u + d, u + d + w);
    let (u3, u4, u5) = (u2 + w, u2 + d, u2 + d + w);
    let (v0, v1, v2) = (v, v + d, v + d + h);
    let a = [x0, y0, z0];
    let b = [x1, y0, z0];
    let c = [x1, y1, z0];
    let e = [x0, y1, z0];
    let f = [x0, y0, z1];
    let g = [x1, y0, z1];
    let i = [x1, y1, z1];
    let j = [x0, y1, z1];
    [
        ([g, f, a, b], [u1, v0, u2, v1]),
        ([c, e, j, i], [u2, v1, u3, v0]),
        ([a, f, j, e], [u0, v1, u1, v2]),
        ([b, a, e, c], [u1, v1, u2, v2]),
        ([g, b, c, i], [u2, v1, u4, v2]),
        ([f, g, i, j], [u4, v1, u5, v2]),
    ]
    // The game gives the first vertex the top right corner; `quad` starts at the top left.
    .map(|([p, q, r, s], uv)| ([q, r, s, p], uv.map(|value| value / 4.0)))
}

// Draws a bone and its children. With a clip pose the bone moves and turns around its pivot (and scales),
// carrying the children. Clip values follow the original's convention: position in geometry units with the
// X axis mirrored from the model, rotation uses the model's `rotation_signs` (the original
// inverts X and Y); the order is Z, Y, X.
fn draw_bone(
    draw: &mut dyn BlockEntityDrawContext,
    model: &Model,
    poses: &BTreeMap<String, BonePose>,
    index: usize,
) -> bool {
    let bone = &model.bones[index];
    push_bone(draw, model, poses, index);
    let mut drew = false;
    for cube in &bone.cubes {
        let faces: [Option<CubeFace<'_>>; 6] = std::array::from_fn(|slot| {
            cube.faces[slot].map(|uv| match uv {
                Some(uv) => CubeFace::new(&model.sprite).with_uv(uv),
                None => CubeFace::new(&model.sprite),
            })
        });
        draw.push();
        if let Some(turn) = cube.turn {
            let pivot = [
                turn.origin[0] / 16.0,
                turn.origin[1] / 16.0,
                turn.origin[2] / 16.0,
            ];
            draw.rotate_about(turn.axis, turn.angle, pivot);
        }
        drew |= draw.cube(cube.from, cube.to, faces, 0xFFFFFF);
        draw.pop();
    }
    for &child in &bone.children {
        drew |= draw_bone(draw, model, poses, child);
    }
    draw.pop();
    drew
}

// Folder reader, registered in lib.rs: loads the animations on every resource reload.
struct Listener;

impl ClientReloadListener for Listener {
    fn prepare(
        &self,
        context: &ClientReloadContext,
    ) -> Result<Box<dyn ReloadApply>, ReloadResourceError> {
        let mut shots = BTreeMap::new();
        let mut aims = BTreeMap::new();
        let mut models = BTreeMap::new();
        let mut clips = BTreeMap::new();
        let clip_prefix = format!("{CLIP}/");
        let shot_prefix = format!("{SHOT}/");
        let aim_prefix = format!("{AIM}/");
        let model_prefix = format!("{MODEL}/");
        for id in context.list() {
            let path = id.path();
            let (kind, name) = if let Some(name) = path.strip_prefix(shot_prefix.as_str()) {
                (0, name)
            } else if let Some(name) = path.strip_prefix(aim_prefix.as_str()) {
                (1, name)
            } else if let Some(name) = path.strip_prefix(model_prefix.as_str()) {
                (2, name)
            } else if let Some(name) = path.strip_prefix(clip_prefix.as_str()) {
                (3, name)
            } else {
                continue;
            };
            // A file that fails to read is left out; the rest goes on.
            let Some(json) = context
                .read(id)
                .and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok())
            else {
                continue;
            };
            let key = format!("{}:{}", id.namespace(), name);
            match kind {
                0 => {
                    shots.insert(key, read_shot(&json));
                }
                1 => {
                    aims.insert(key, read_aim(&json));
                }
                2 => {
                    if let Some(model) = read_model(&json) {
                        models.insert(key, model);
                    }
                }
                _ => {
                    clips.insert(key, read_clips(&json));
                }
            }
        }
        Ok(<dyn ReloadApply>::new(move || {
            *SHOTS.write_guard() = shots;
            *AIMS.write_guard() = aims;
            *MODELS.write_guard() = models;
            *CLIPS.write_guard() = clips;
        }))
    }
}

pub fn register(event: &mut AddClientReloadListenersEvent<'_>) {
    if let (Ok(id), Ok(converter)) = (
        Identifier::parse("scguns:gun_animations"),
        FileToIdConverter::json(DIRECTORY),
    ) {
        let _ = event.listeners.add_listener(id, converter, Arc::new(Listener));
    }
}
