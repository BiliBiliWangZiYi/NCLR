//! What the Java client keeps outside its screens: the stands (copied from the game each tick,
//! since the API gives a client no armor stand data), `invulnerable` from the Locked packet,
//! `GroupHelper` and `GlowHandler`.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use mod_api::{Compound, Tag};
use mod_api::Text;

use crate::nbt;

#[derive(Clone, Default)]
pub struct ClientStand {
    pub id: u32,
    pub uuid: u128,
    /// The custom name's plain text.
    pub name: Option<String>,
    pub position: [f64; 3],
    pub yaw: f32,
    pub small: bool,
    pub show_arms: bool,
    pub no_base_plate: bool,
    pub invisible: bool,
    pub no_gravity: bool,
    pub name_visible: bool,
    pub scale: f32,
    /// Head, body, left arm, right arm, left leg, right leg.
    pub pose: [[f32; 3]; 6],
}

const POSE: [(&str, [f32; 3]); 6] = [
    ("Head", [0.0, 0.0, 0.0]),
    ("Body", [0.0, 0.0, 0.0]),
    ("LeftArm", [-10.0, 0.0, -10.0]),
    ("RightArm", [-15.0, 0.0, 10.0]),
    ("LeftLeg", [-1.0, 0.0, -1.0]),
    ("RightLeg", [1.0, 0.0, 1.0]),
];

impl ClientStand {
    /// `BlockPos.containing(position)`.
    pub fn block_pos(&self) -> [i32; 3] {
        self.position.map(|v| v.floor() as i32)
    }

    /// The client's `saveWithoutId`, the keys the mod reads or the server takes: a pose part at
    /// its default is left out, as `ArmorStandPose.CODEC` leaves it.
    pub fn save(&self) -> Compound {
        let mut c = Compound::default();
        let flag = |c: &mut Compound, k: &str, v: bool| nbt::put(c, k, nbt::boolean_tag(v));
        flag(&mut c, "Invisible", self.invisible);
        flag(&mut c, "NoBasePlate", self.no_base_plate);
        flag(&mut c, "NoGravity", self.no_gravity);
        flag(&mut c, "ShowArms", self.show_arms);
        flag(&mut c, "Small", self.small);
        flag(&mut c, "CustomNameVisible", self.name_visible);
        flag(&mut c, "Invulnerable", locked(self.id));
        // Not sent to clients: theirs is always 0.
        nbt::put(&mut c, "DisabledSlots", Tag::Int(0));
        nbt::put(&mut c, "Rotation", Tag::List(vec![nbt::float_tag(self.yaw), nbt::float_tag(0.0)]));
        let mut pose = Compound::default();
        for ((key, default), part) in POSE.iter().zip(self.pose) {
            if part != *default {
                nbt::put(&mut pose, key, Tag::List(part.iter().map(|v| nbt::float_tag(*v)).collect()));
            }
        }
        nbt::put(&mut c, "Pose", Tag::Compound(pose));
        c
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

static STANDS: Mutex<Vec<ClientStand>> = Mutex::new(Vec::new());

pub fn set_stands(stands: Vec<ClientStand>) {
    *lock(&STANDS) = stands;
}

pub fn stands() -> Vec<ClientStand> {
    lock(&STANDS).clone()
}

pub fn stand(id: u32) -> Option<ClientStand> {
    lock(&STANDS).iter().find(|s| s.id == id).cloned()
}

pub fn stand_by_uuid(uuid: u128) -> Option<ClientStand> {
    lock(&STANDS).iter().find(|s| s.uuid == uuid).cloned()
}

static LOCKED: Mutex<Option<HashMap<u32, bool>>> = Mutex::new(None);

pub fn set_locked(id: u32, locked: bool) {
    lock(&LOCKED).get_or_insert_default().insert(id, locked);
}

pub fn locked(id: u32) -> bool {
    lock(&LOCKED).as_ref().and_then(|m| m.get(&id).copied()).unwrap_or(false)
}

/// `sendOverlayMessage`, shown by the next frame (the input hooks can't write).
static OVERLAY: Mutex<Option<Text>> = Mutex::new(None);

pub fn show_overlay(text: Text) {
    *lock(&OVERLAY) = Some(text);
}

pub fn take_overlay() -> Option<Text> {
    lock(&OVERLAY).take()
}

/// `Player.lookAt`, turned by the next frame.
static LOOK: Mutex<Option<(f32, f32)>> = Mutex::new(None);

pub fn look(yaw: f32, pitch: f32) {
    *lock(&LOOK) = Some((yaw, pitch));
}

pub fn take_look() -> Option<(f32, f32)> {
    lock(&LOOK).take()
}

/// A left world's entity ids mean nothing in the next one.
pub fn forget_world() {
    *lock(&LOCKED) = None;
    lock(&STANDS).clear();
    *lock(&GLOW) = None;
}

/// `GroupHelper`.
pub mod groups {
    use super::{HashMap, HashSet, Mutex, lock};

    static GROUPS: Mutex<Option<HashMap<String, Vec<u128>>>> = Mutex::new(None);

    /// `DEFAULT_GROUP_MAP`: the group and its `ChatFormatting`.
    pub const DEFAULT: [(&str, &str); 8] = [
        ("group 1", "red"),
        ("group 2", "green"),
        ("group 3", "blue"),
        ("group 4", "yellow"),
        ("group 5", "aqua"),
        ("group 6", "light_purple"),
        ("group 7", "gold"),
        ("group 8", "dark_purple"),
    ];

    fn with<R>(f: impl FnOnce(&mut HashMap<String, Vec<u128>>) -> R) -> R {
        f(lock(&GROUPS).get_or_insert_default())
    }

    pub fn color(group: &str) -> &'static str {
        DEFAULT.iter().find(|(name, _)| *name == group).map_or("white", |(_, color)| color)
    }

    pub fn add(group: &str, stand: u128) {
        with(|g| g.entry(group.to_owned()).or_default().push(stand));
    }

    pub fn remove(group: &str, stand: u128) {
        with(|g| {
            if let Some(members) = g.get_mut(group) {
                if let Some(at) = members.iter().position(|u| *u == stand) {
                    members.remove(at);
                }
                if members.is_empty() {
                    g.remove(group);
                }
            }
        });
    }

    /// The stand's groups, sorted.
    pub fn of(stand: u128) -> Vec<String> {
        let mut names: Vec<String> =
            with(|g| g.iter().filter(|(_, m)| m.contains(&stand)).map(|(k, _)| k.clone()).collect());
        names.sort();
        names
    }

    pub fn members(group: &str) -> Vec<u128> {
        with(|g| g.get(group).cloned().unwrap_or_default())
    }

    /// Takes the group away and gives the stands that were in it.
    pub fn take(group: &str) -> Vec<u128> {
        with(|g| g.remove(group).unwrap_or_default())
    }

    pub fn contains(group: &str, stand: u128) -> bool {
        with(|g| g.get(group).is_some_and(|m| m.contains(&stand)))
    }

    pub fn is_empty(group: &str) -> bool {
        with(|g| g.get(group).is_none_or(Vec::is_empty))
    }

    /// `pruneInvalid`.
    pub fn prune(valid: &HashSet<u128>) {
        with(|g| g.values_mut().for_each(|m| m.retain(|u| valid.contains(u))));
    }

    /// `syncGroups`.
    pub fn sync(stands: Vec<(u128, Vec<String>)>) {
        with(|g| {
            g.clear();
            for (stand, names) in stands {
                for name in names {
                    g.entry(name).or_default().push(stand);
                }
            }
        });
    }
}

/// `GlowHandler`.
static GLOW: Mutex<Option<(u128, Instant)>> = Mutex::new(None);
/// When the debug overlay last asked for the mod's `show_armor_stands` entry.
static DEBUG_SEEN: Mutex<Option<Instant>> = Mutex::new(None);

pub fn start_glowing(stand: u128) {
    *lock(&GLOW) = Some((stand, Instant::now()));
}

/// The entry is on while the game keeps asking for its lines, once a frame.
pub fn debug_entry_asked() {
    *lock(&DEBUG_SEEN) = Some(Instant::now());
}

pub fn is_glowing(stand: u128) -> bool {
    if lock(&DEBUG_SEEN).is_some_and(|at| at.elapsed() < Duration::from_millis(500)) {
        return true;
    }
    let mut glow = lock(&GLOW);
    if glow.is_some_and(|(_, at)| at.elapsed() > Duration::from_millis(5000)) {
        *glow = None;
    }
    glow.is_some_and(|(uuid, _)| uuid == stand)
}
