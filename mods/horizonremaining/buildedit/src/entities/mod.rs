//! Display entities, markers and interaction entities: seen, moved, edited and made.
//!
//! The server's side ([`serve`]) sends what stands near the camera and runs small changes at
//! once, so a drag shows as it goes. [`hands`] holds what is chosen and turns the mouse and keys
//! into changes, for the tool in the editor and for normal play; when a change rests, it becomes
//! one step of the history.
pub mod hands;
pub mod play;
pub mod snbt;
pub mod windows;

use crate::world::nbt::{Compound, Tag};
use glam::{DMat4, DQuat, DVec3, EulerRot};
use mod_api::ServerHost;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Item,
    Block,
    Text,
    Marker,
    Interaction,
}
impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Item, Kind::Block, Kind::Text, Kind::Marker, Kind::Interaction];
    pub fn id(self) -> &'static str {
        ["minecraft:item_display", "minecraft:block_display", "minecraft:text_display", "minecraft:marker", "minecraft:interaction"][self as usize]
    }
    pub fn name(self) -> &'static str {
        ["Item", "Block", "Text", "Marker", "Interaction"][self as usize]
    }
    pub fn of(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.id() == id)
    }
    pub fn display(self) -> bool {
        !matches!(self, Kind::Marker | Kind::Interaction)
    }
}

/// An entity as the server has it.
#[derive(Clone, PartialEq, Debug)]
pub struct Seen {
    pub uuid: u128,
    pub at: [f64; 3],
    pub kind: Kind,
    /// Its whole data, with `id`.
    pub nbt: Compound,
}
/// `transformation` of a display: M = translation, left rotation, scale, right rotation.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    pub move_: DVec3,
    pub left: DQuat,
    pub scale: DVec3,
    pub right: DQuat,
}
pub fn floats(v: &[f64]) -> Tag {
    Tag::List(v.iter().map(|v| Tag::Float(*v as f32)).collect())
}
pub fn doubles(v: &[f64]) -> Tag {
    Tag::List(v.iter().map(|v| Tag::Double(*v)).collect())
}
impl Pose {
    pub const NONE: Pose = Pose { move_: DVec3::ZERO, left: DQuat::IDENTITY, scale: DVec3::ONE, right: DQuat::IDENTITY };
    pub fn of(nbt: &Compound) -> Self {
        let Some(t) = nbt.compound("transformation") else { return Self::NONE };
        let vec = |k: &str, or: DVec3| t.numbers(k).filter(|v| v.len() == 3).map_or(or, |v| DVec3::new(v[0], v[1], v[2]));
        let turn = |k: &str| t.numbers(k).filter(|v| v.len() == 4).map(|v| DQuat::from_xyzw(v[0], v[1], v[2], v[3]).normalize()).filter(|q| q.is_finite()).unwrap_or(DQuat::IDENTITY);
        Self { move_: vec("translation", DVec3::ZERO), left: turn("left_rotation"), scale: vec("scale", DVec3::ONE), right: turn("right_rotation") }
    }
    pub fn put(&self, nbt: &mut Compound) {
        let all = [("left_rotation", floats(&self.left.to_array())), ("right_rotation", floats(&self.right.to_array())), ("scale", floats(&self.scale.to_array())), ("translation", floats(&self.move_.to_array()))];
        nbt.put("transformation", Tag::Compound(Compound(all.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())));
    }
    pub fn matrix(&self) -> DMat4 {
        DMat4::from_scale_rotation_translation(self.scale, self.left, self.move_) * DMat4::from_quat(self.right)
    }
    /// Another size about the entity's own place, so what stands there stays there.
    pub fn sized(&mut self, scale: DVec3) {
        let ratio = DVec3::from_array(std::array::from_fn(|i| if self.scale[i].abs() < 1e-6 { 1.0 } else { scale[i] / self.scale[i] }));
        self.move_ = self.left * ((self.left.inverse() * self.move_) * ratio);
        self.scale = scale;
    }
}
/// Degrees about x, y and z.
pub fn angles(q: DQuat) -> [f64; 3] {
    let (x, y, z) = q.to_euler(EulerRot::XYZ);
    [x, y, z].map(f64::to_degrees)
}
pub fn turned(deg: [f64; 3]) -> DQuat {
    DQuat::from_euler(EulerRot::XYZ, deg[0].to_radians(), deg[1].to_radians(), deg[2].to_radians())
}
impl Seen {
    pub fn new(kind: Kind, at: [f64; 3], mut nbt: Compound) -> Self {
        let uuid = number();
        nbt.put("id", Tag::Text(kind.id().into()));
        nbt.put("UUID", uuid_tag(uuid));
        let mut s = Self { uuid, at, kind, nbt };
        s.put(at);
        s
    }
    pub fn put(&mut self, at: [f64; 3]) {
        self.at = at;
        self.nbt.put("Pos", doubles(&at));
    }
    /// The entity's own yaw and pitch, which turn all of it.
    pub fn facing(&self) -> DQuat {
        let r = self.nbt.numbers("Rotation").filter(|r| r.len() == 2).unwrap_or(vec![0.0; 2]);
        DQuat::from_rotation_y(-r[0].to_radians()) * DQuat::from_rotation_x(r[1].to_radians())
    }
    /// Its own axes in the world.
    pub fn axes(&self) -> DQuat {
        if self.kind.display() { self.facing() * Pose::of(&self.nbt).left } else { DQuat::IDENTITY }
    }
    /// Turns it in the world about its place.
    pub fn turn(&mut self, by: DQuat) {
        if self.kind.display() {
            let own = self.facing().inverse() * by * self.facing();
            let mut p = Pose::of(&self.nbt);
            p.move_ = own * p.move_;
            p.left = (own * p.left).normalize();
            p.put(&mut self.nbt);
        }
    }
    pub fn size(&self) -> DVec3 {
        match self.kind {
            Kind::Marker => DVec3::ONE,
            Kind::Interaction => {
                let v = |k| self.nbt.number(k).unwrap_or(1.0);
                DVec3::new(v("width"), v("height"), v("width"))
            }
            _ => Pose::of(&self.nbt).scale,
        }
    }
    pub fn resize(&mut self, size: DVec3) {
        match self.kind {
            Kind::Marker => {}
            Kind::Interaction => {
                let old = self.size();
                let wide = if size.x == old.x { size.z } else { size.x };
                self.nbt.put("width", Tag::Float(wide.max(0.0) as f32));
                self.nbt.put("height", Tag::Float(size.y.max(0.0) as f32));
            }
            _ => {
                let mut p = Pose::of(&self.nbt);
                p.sized(size);
                p.put(&mut self.nbt);
            }
        }
    }
    /// The corners of what it shows, in the world: x fastest, then y, then z.
    pub fn corners(&self) -> Option<[DVec3; 8]> {
        let (min, max, at) = match self.kind {
            Kind::Block => (DVec3::ZERO, DVec3::ONE, self.shape()),
            Kind::Item => (DVec3::splat(-0.5), DVec3::splat(0.5), self.shape()),
            Kind::Text => (DVec3::new(-0.5, 0.0, 0.0), DVec3::new(0.5, 0.25, 0.0), self.shape()),
            Kind::Interaction => {
                let s = self.size();
                (DVec3::new(-s.x / 2.0, 0.0, -s.x / 2.0), DVec3::new(s.x / 2.0, s.y, s.x / 2.0), DMat4::from_translation(self.at.into()))
            }
            Kind::Marker => {
                let (a, b) = self.region()?;
                (a.into(), b.into(), DMat4::IDENTITY)
            }
        };
        let pick = |i: usize, k: usize| if i >> k & 1 == 0 { min[k] } else { max[k] };
        Some(std::array::from_fn(|i| at.transform_point3(DVec3::new(pick(i, 0), pick(i, 1), pick(i, 2)))))
    }
    fn shape(&self) -> DMat4 {
        DMat4::from_rotation_translation(self.facing(), self.at.into()) * Pose::of(&self.nbt).matrix()
    }
    /// A marker's box: `min` and `max` in its data, numbers or texts, `~` counting from it.
    pub fn region(&self) -> Option<([f64; 3], [f64; 3])> {
        let data = self.nbt.compound("data")?;
        let corner = |key: &str| {
            let l = match data.get(key)? {
                Tag::List(l) => l.clone(),
                Tag::Ints(l) => l.iter().map(|v| Tag::Int(*v)).collect(),
                _ => return None,
            };
            let mut out = [0.0; 3];
            for (i, o) in out.iter_mut().enumerate() {
                // A mixed list keeps its values wrapped.
                let t = l.get(i)?;
                let t = t.compound().and_then(|c| c.get("")).unwrap_or(t);
                *o = match t.text() {
                    Some(t) => match t.trim().strip_prefix('~') {
                        Some("") => self.at[i],
                        Some(off) => self.at[i] + off.parse::<f64>().ok()?,
                        None => t.trim().parse().ok()?,
                    },
                    None => t.number()?,
                };
            }
            Some(out)
        };
        let (a, b) = (corner("min")?, corner("max")?);
        Some((std::array::from_fn(|i| a[i].min(b[i])), std::array::from_fn(|i| a[i].max(b[i]))))
    }
    /// What it is, for a list.
    pub fn title(&self) -> String {
        let text = match self.kind {
            Kind::Item => self.nbt.compound("item").and_then(|i| i.text("id")).map(|t| t.trim_start_matches("minecraft:").to_owned()),
            Kind::Block => crate::files::held(&self.nbt, "block_state").as_ref().and_then(crate::files::named).map(|t| t.trim_start_matches("minecraft:").to_owned()),
            Kind::Text => self.nbt.get("text").map(|t| t.compound().and_then(|c| c.text("sprite").or(c.text("text")).or(c.text("translate"))).or(t.text()).map_or_else(|| snbt::value(t), str::to_owned)),
            Kind::Marker => self.nbt.compound("data").and_then(|d| d.text("name")).map(str::to_owned),
            Kind::Interaction => None,
        };
        let text: String = text.unwrap_or_default().chars().take(24).collect();
        if text.is_empty() { self.kind.name().into() } else { format!("{}: {text}", self.kind.name()) }
    }
}
/// A number no other entity has.
pub fn number() -> u128 {
    use std::hash::{BuildHasher, Hasher};
    let half = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    // Version 4, as the game makes them.
    (u128::from(half()) << 64 | u128::from(half())) & !(0xF << 76 | 3 << 62) | 4 << 76 | 2 << 62
}
pub fn uuid_tag(v: u128) -> Tag {
    Tag::Ints((0..4).map(|i| (v >> (96 - 32 * i)) as u32 as i32).collect())
}
pub fn uuid_text(v: u128) -> String {
    let h = format!("{v:032x}");
    [&h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]].join("-")
}

// ---- between the client's and the server's thread ----

struct Want {
    dimension: String,
    from: [f64; 3],
    reach: f64,
    when: Instant,
}
#[derive(Default)]
struct Desk {
    want: Option<Want>,
    lines: Vec<String>,
    /// Lines given in, and run, since the start.
    given: u64,
    run: u64,
    seen: Vec<Seen>,
    /// Lines run when `seen` was read.
    upto: u64,
    ticks: u32,
    name: String,
}
static DESK: Mutex<Option<Desk>> = Mutex::new(None);
fn desk<T>(f: impl FnOnce(&mut Desk) -> T) -> T {
    let mut d: MutexGuard<'_, Option<Desk>> = DESK.lock().unwrap_or_else(|e| e.into_inner());
    f(d.get_or_insert_default())
}
/// The player's name in their own world, empty before it is known.
pub fn player() -> String {
    desk(|d| d.name.clone())
}
/// Runs a command on the server at its next tick, without a word in the chat.
pub fn tell(line: String) {
    desk(|d| {
        d.lines.push(line);
        d.given += 1;
    });
}
pub fn left_world() {
    desk(|d| *d = Desk { name: std::mem::take(&mut d.name), ..Default::default() });
    hands::with(|h| *h = Default::default());
    play::left_world();
}
/// Each level of the server, before its tick; `game` is in it.
pub fn serve(host: &mut dyn ServerHost, dimension: &str, unlisted: &[u32]) {
    if desk(|d| d.name.is_empty()) {
        let name = host.players().server_players().first().copied().and_then(|p| p.name(host));
        desk(|d| d.name = name.unwrap_or_default());
    }
    let (lines, look) = desk(|d| {
        d.ticks = d.ticks.wrapping_add(1);
        let Some(w) = d.want.as_ref().filter(|w| w.dimension == dimension && w.when.elapsed() < Duration::from_secs(1)) else { return (Vec::new(), None) };
        let lines = std::mem::take(&mut d.lines);
        // Every other tick is enough while nothing changes.
        let look = (!lines.is_empty() || d.ticks % 2 == 0 || d.upto < d.run).then_some((w.from, w.reach));
        (lines, look)
    });
    for l in &lines {
        if !host.commands().run_command(l) {
            log::warn!("entities: the server refused {}", l.chars().take(160).collect::<String>());
        }
    }
    let Some((from, reach)) = look else { return };
    let mut seen = Vec::new();
    if let Some(level) = host.level(dimension) {
        let mut all = level.entities_in(host, from.map(|v| v - reach), from.map(|v| v + reach)).unwrap_or_default();
        all.extend(unlisted.iter().filter_map(|n| host.entity(*n)));
        for e in all {
            let Some(kind) = e.kind(host).and_then(|k| Kind::of(&k.id(host).to_string())) else { continue };
            let (Some(at), Some(uuid), Some(nbt)) = (e.position(host), e.uuid(host), e.nbt(host)) else { continue };
            // The game lists some twice or from anywhere in the level.
            if (0..3).any(|i| (at[i] - from[i]).abs() > reach) || seen.iter().any(|s: &Seen| s.uuid == uuid) {
                continue;
            }
            let mut nbt = crate::files::from_game(&nbt);
            nbt.put("id", Tag::Text(kind.id().into()));
            seen.push(Seen { uuid, at, kind, nbt });
        }
    }
    desk(|d| {
        d.run += lines.len() as u64;
        d.upto = d.run;
        d.seen = seen;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: DVec3, b: DVec3) -> bool {
        (a - b).length() < 1e-5
    }
    fn block() -> Seen {
        let mut s = Seen::new(Kind::Block, [10.5, 64.5, -3.5], Compound::default());
        Pose { move_: DVec3::splat(-0.5), ..Pose::NONE }.put(&mut s.nbt);
        s
    }
    #[test]
    fn a_block_turns_and_grows_about_its_middle() {
        let mut s = block();
        let middle = |s: &Seen| s.corners().unwrap().iter().sum::<DVec3>() / 8.0;
        s.turn(DQuat::from_rotation_y(0.7));
        assert!(near(middle(&s), s.at.into()));
        s.resize(DVec3::new(3.0, 1.0, 2.0));
        assert!(near(middle(&s), s.at.into()));
        assert_eq!(s.size(), DVec3::new(3.0, 1.0, 2.0));
        // Turned back it lies along the axes again.
        s.turn(DQuat::from_rotation_y(-0.7));
        assert!(near(s.corners().unwrap()[7], DVec3::new(12.0, 65.0, -2.5)));
    }
    #[test]
    fn turns_are_the_worlds_own_whatever_way_it_faces() {
        let mut s = block();
        s.nbt.put("Rotation", floats(&[90.0, 0.0]));
        let before = s.corners().unwrap()[1] - DVec3::from(s.at);
        let q = DQuat::from_rotation_x(0.5);
        s.turn(q);
        assert!(near(s.corners().unwrap()[1] - DVec3::from(s.at), q * before));
    }
    #[test]
    fn a_markers_box() {
        let mut s = Seen::new(Kind::Marker, [1.5, 2.0, 3.5], Compound::default());
        assert_eq!(s.region(), None);
        s.nbt.put("data", Tag::Compound(snbt::read(r#"{min:["~-1","~","~2"],max:[4,"~1.5",0]}"#).unwrap()));
        assert_eq!(s.region(), Some(([0.5, 2.0, 0.0], [4.0, 3.5, 5.5])));
    }
    #[test]
    fn numbers_as_the_game_writes_them() {
        let n = number();
        let t = uuid_text(n);
        assert_eq!((t.len(), &t[14..15]), (36, "4"));
        assert_eq!(uuid_tag(0x0102_0304_FFFF_FFFF_0000_0000_0000_0007), Tag::Ints(vec![0x0102_0304, -1, 0, 7]));
    }
}
