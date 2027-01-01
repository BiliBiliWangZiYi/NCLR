//! Blueprints, schematics, presets and hotbars on disk: bytes in, [`Clip`]s and plain data out.
pub mod axiom;
pub mod blueprint;
pub mod classic;
pub mod litematic;
pub mod pick;
pub mod sponge;
pub mod structure;
pub mod table;
pub mod trial;

use crate::world::clip::{Clip, Entity};
use crate::world::edit::{Builder, Tile};
use crate::world::nbt::{Compound, Tag};
use crate::world::states::States;
use crate::world::{Bounds, P};
use std::collections::BTreeMap;
use std::io::{Read, Write};

/// The data version of the game this is built for (26.3).
pub const DATA_VERSION: i32 = 5023;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    State,
    Tile,
    Entity,
    Item,
}
/// The game's own upgrade of data that an older version saved.
pub trait Upgrade {
    /// None where it cannot.
    fn upgrade(&self, kind: Kind, nbt: &Compound, from: i32) -> Option<Compound>;
}
/// Changes nothing.
pub struct Same;
impl Upgrade for Same {
    fn upgrade(&self, _: Kind, nbt: &Compound, _: i32) -> Option<Compound> {
        Some(nbt.clone())
    }
}
impl Upgrade for &dyn mod_api::ClientHost {
    fn upgrade(&self, kind: Kind, nbt: &Compound, from: i32) -> Option<Compound> {
        let kind = match kind {
            Kind::State => mod_api::DataKind::BlockState,
            Kind::Tile => mod_api::DataKind::BlockEntity,
            Kind::Entity => mod_api::DataKind::Entity,
            Kind::Item => mod_api::DataKind::ItemStack,
        };
        self.data_fix(kind, to_game(nbt), from, DATA_VERSION).ok().map(|c| from_game(&c))
    }
}
// `to_game` to `tag_from_game` follow the Horizon port of Litematica. Copyright (C) masa,
// sakura-ryoko and the authors of the Horizon port; LGPL-3.0-only, see LICENSE and NOTICE.
pub fn to_game(c: &Compound) -> mod_api::Compound {
    c.0.iter().map(|(k, v)| (k.as_str().into(), tag_to_game(v))).collect()
}
pub fn tag_to_game(t: &Tag) -> mod_api::Tag {
    use mod_api::Tag as G;
    match t {
        Tag::Byte(v) => G::Byte(*v),
        Tag::Short(v) => G::Short(*v),
        Tag::Int(v) => G::Int(*v),
        Tag::Long(v) => G::Long(*v),
        Tag::Float(v) => G::Float(v.to_bits()),
        Tag::Double(v) => G::Double(v.to_bits()),
        Tag::Bytes(v) => G::ByteArray(v.iter().map(|b| *b as u8).collect()),
        Tag::Text(v) => G::String(v.as_str().into()),
        Tag::List(v) => G::List(v.iter().map(tag_to_game).collect()),
        Tag::Compound(v) => G::Compound(to_game(v)),
        Tag::Ints(v) => G::IntArray(v.clone()),
        Tag::Longs(v) => G::LongArray(v.clone()),
    }
}
pub fn from_game(c: &mod_api::Compound) -> Compound {
    Compound(c.iter().map(|(k, v)| (k.to_string_lossy().to_string(), tag_from_game(v))).collect())
}
pub fn tag_from_game(t: &mod_api::Tag) -> Tag {
    use mod_api::Tag as G;
    match t {
        G::End => Tag::Byte(0),
        G::Byte(v) => Tag::Byte(*v),
        G::Short(v) => Tag::Short(*v),
        G::Int(v) => Tag::Int(*v),
        G::Long(v) => Tag::Long(*v),
        G::Float(v) => Tag::Float(f32::from_bits(*v)),
        G::Double(v) => Tag::Double(f64::from_bits(*v)),
        G::ByteArray(v) => Tag::Bytes(v.iter().map(|b| *b as i8).collect()),
        G::String(v) => Tag::Text(v.to_string_lossy().to_string()),
        G::List(v) => Tag::List(v.iter().map(tag_from_game).collect()),
        G::Compound(v) => Tag::Compound(from_game(v)),
        G::IntArray(v) => Tag::Ints(v.clone()),
        G::LongArray(v) => Tag::Longs(v.clone()),
    }
}

/// What reading needs: the game's blocks, and its upgrades.
pub struct With<'a> {
    pub states: &'a States,
    pub upgrade: &'a dyn Upgrade,
}
/// What a file held.
#[derive(Clone, Default)]
pub struct Loaded {
    pub clip: Clip,
    /// Blocks this game does not have, and how many of each were left out.
    pub missing: BTreeMap<String, u64>,
}
impl Loaded {
    /// What the user should know, if anything.
    pub fn complaint(&self) -> Option<String> {
        if self.missing.is_empty() {
            return None;
        }
        let n: u64 = self.missing.values().sum();
        let names: Vec<&str> = self.missing.keys().take(4).map(String::as_str).collect();
        Some(format!("{n} blocks left out, unknown here: {}{}", names.join(", "), if self.missing.len() > 4 { ", ..." } else { "" }))
    }
}

/// A file format of blocks.
pub trait Format: Sync {
    fn name(&self) -> &'static str;
    /// Without the dot: `bp`, `schem`, `litematic`.
    fn extensions(&self) -> &'static [&'static str];
    fn read(&self, bytes: &[u8], with: &With<'_>) -> Result<Loaded, String>;
    /// None for a format that is only read.
    fn write(&self, _: &Clip, _: &States) -> Option<Result<Vec<u8>, String>> {
        None
    }
}
pub fn formats() -> &'static [&'static dyn Format] {
    &[&blueprint::Blueprints, &sponge::Sponge, &litematic::Litematic, &classic::Classic, &structure::Structure]
}
/// The ends of all files that can be read.
pub fn ends() -> Vec<&'static str> {
    formats().iter().flat_map(|f| f.extensions()).copied().collect()
}
/// Reads a file by the format its name ends with.
pub fn open(path: &std::path::Path, with: &With<'_>) -> Result<Loaded, String> {
    let end = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let f = formats().iter().find(|f| f.extensions().contains(&end.as_str())).ok_or_else(|| format!(".{end} is not a known kind of file"))?;
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    // A file with nonsense in it must not take the game down.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f.read(&bytes, with))).unwrap_or_else(|_| Err("it is damaged".into()))
}
/// The longest side of a build. More comes only from damaged places, and would not fit into numbers.
const LONGEST: i64 = 1 << 16;

/// The states of a file's palette: known ones, or the name of one this game lacks.
pub struct Palette(pub Vec<Result<u32, String>>);
impl Palette {
    /// Of `{Name, Properties}`.
    pub fn of(list: &[Tag], version: i32, with: &With<'_>) -> Self {
        Self(list.iter().map(|t| state(t.compound().unwrap_or(&Compound::default()), version, with)).collect())
    }
}
/// A saved state's block: 26.3 calls it `id`, older games `Name`.
pub fn named(nbt: &Compound) -> Option<&str> {
    nbt.text("id").or_else(|| nbt.text("Name"))
}
/// A block state as entities keep it: a block without properties is only its name there.
pub fn held(nbt: &Compound, key: &str) -> Option<Compound> {
    match nbt.get(key)? {
        Tag::Compound(c) => Some(c.clone()),
        t => t.text().map(|name| state_nbt(name)),
    }
}
/// The state of `{Name, Properties}` saved by the game version `from`.
pub fn state(nbt: &Compound, from: i32, with: &With<'_>) -> Result<u32, String> {
    let new = (from < DATA_VERSION).then(|| {
        let mut old = nbt.clone();
        ["id", "properties"].iter().for_each(|k| _ = old.remove(k));
        with.upgrade.upgrade(Kind::State, &old, from)
    }).flatten();
    let nbt = new.as_ref().unwrap_or(nbt);
    let name = named(nbt).unwrap_or("?");
    let Some(block) = with.states.block(name) else { return Err(name.to_owned()) };
    let list = nbt.compound("properties").or_else(|| nbt.compound("Properties")).map(|p| p.0.as_slice()).unwrap_or_default();
    // A property a newer game dropped keeps the default.
    Ok(list.iter().fold(block.default, |s, (k, v)| v.text().and_then(|v| with.states.with(s, k, v)).unwrap_or(s)))
}
/// `minecraft:oak_stairs[facing=east]` under the names of 26.3 and under the older ones, so other
/// versions read it too.
pub fn state_nbt(from: &str) -> Compound {
    let (name, rest) = from.split_once('[').unwrap_or((from, ""));
    let name = if name.contains(':') { name.into() } else { format!("minecraft:{name}") };
    let mut out = compound([("id", text(&name)), ("Name", text(&name))]);
    let p: Vec<(String, Tag)> = rest.trim_end_matches(']').split(',').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.trim().into(), Tag::Text(v.trim().into()))).collect();
    if !p.is_empty() {
        ["properties", "Properties"].iter().for_each(|k| out.put(k, Tag::Compound(Compound(p.clone()))));
    }
    out
}

/// Collects a file's blocks, wherever they are counted from.
#[derive(Default)]
pub struct Collect {
    blocks: Builder,
    bounds: Option<Bounds>,
    tiles: Vec<Tile>,
    entities: Vec<Entity>,
    /// In the counting of the blocks before [`Self::finish`].
    pub biomes: Option<crate::world::biomes::Biomes>,
    missing: BTreeMap<String, u64>,
}
impl Collect {
    pub fn set(&mut self, p: P, state: &Result<u32, String>) {
        match state {
            Ok(s) => {
                self.blocks.set(p, *s);
                let own = Bounds { min: p, max: p };
                self.bounds = Some(self.bounds.map_or(own, |b| b.union(&own)));
            }
            Err(name) => *self.missing.entry(name.clone()).or_default() += 1,
        }
    }
    /// A block entity; `nbt` holds its `id` as saved.
    pub fn tile(&mut self, pos: P, nbt: &Compound, from: i32, with: &With<'_>) {
        let new = if from < DATA_VERSION { with.upgrade.upgrade(Kind::Tile, nbt, from) } else { None };
        let mut nbt = new.unwrap_or_else(|| nbt.clone());
        nbt.remove("keepPacked");
        // The game loads only data that names a place, whichever.
        ["x", "y", "z"].iter().zip(pos).for_each(|(k, v)| nbt.put(k, Tag::Int(v)));
        self.tiles.push(Tile { pos, nbt: nbt.network() });
    }
    /// An entity standing at `at`; what it hangs on is saved as `block_pos` in the file's own
    /// counting, `off` more than ours.
    pub fn entity(&mut self, at: [f64; 3], nbt: &Compound, from: i32, off: P, with: &With<'_>) {
        let new = if from < DATA_VERSION { with.upgrade.upgrade(Kind::Entity, nbt, from) } else { None };
        let mut nbt = new.unwrap_or_else(|| nbt.clone());
        if nbt.text("id").is_none() {
            return;
        }
        nbt.remove("Pos");
        if let Some(b) = nbt.numbers("block_pos").filter(|b| b.len() == 3) {
            nbt.put("block_pos", Tag::Ints((0..3).map(|i| b[i] as i32 - off[i] - at[i].floor() as i32).collect()));
        }
        self.entities.push(Entity { at, nbt: nbt.network() });
    }
    /// `keep`: the box the file names, kept even where its edge holds no block.
    pub fn finish(self, keep: Option<Bounds>) -> Result<Loaded, String> {
        let Some(b) = keep.or(self.bounds) else {
            let names: Vec<&String> = self.missing.keys().take(4).collect();
            return Err(if names.is_empty() { "it holds no blocks".into() } else { format!("this game knows none of its blocks: {names:?}") });
        };
        if (0..3).any(|i| i64::from(b.max[i]) - i64::from(b.min[i]) >= LONGEST || i64::from(b.min[i]).abs() > 1 << 30) {
            return Err("it is damaged: its blocks lie too far apart".into());
        }
        let by: P = b.min.map(|v| -v);
        let mut edit = self.blocks.finish("Paste");
        edit.tiles = self.tiles;
        let edit = edit.moved(by);
        let entities = self.entities.into_iter().map(|e| Entity { at: std::array::from_fn(|i| e.at[i] + f64::from(by[i])), nbt: e.nbt }).collect();
        Ok(Loaded { clip: Clip { edit, size: b.size(), entities, biomes: self.biomes.map(|b| b.shifted(by)) }, missing: self.missing })
    }
}

/// Unpacks gzip if it is that.
pub fn unzip(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if !bytes.starts_with(&[0x1f, 0x8b]) {
        return Ok(bytes.to_vec());
    }
    unpacked(bytes, LARGEST)
}
/// More than this no build has; a small file that unpacks to more is broken or meant to harm.
const LARGEST: u64 = 2 << 30;
fn unpacked(bytes: &[u8], most: u64) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    flate2::read::MultiGzDecoder::new(bytes).take(most + 1).read_to_end(&mut out).map_err(|e| e.to_string())?;
    if out.len() as u64 > most { Err("it is too large".into()) } else { Ok(out) }
}
pub fn zip(bytes: &[u8]) -> Vec<u8> {
    let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    // Writing into memory does not fail.
    let _ = z.write_all(bytes);
    z.finish().unwrap_or_default()
}
/// A file's NBT, zipped or not.
pub fn nbt(bytes: &[u8]) -> Result<Compound, String> {
    Compound::from_file(&unzip(bytes)?).ok_or_else(|| "it is damaged: no NBT data".into())
}
/// The numbers of a file by name, whole.
pub fn int(c: &Compound, key: &str) -> i32 {
    c.number(key).unwrap_or(0.0) as i32
}
/// Reads numbers of varying length, as `.schem` packs them.
pub fn varints(data: &[i8]) -> impl Iterator<Item = u32> + '_ {
    let mut at = data.iter();
    std::iter::from_fn(move || {
        let (mut v, mut shift) = (0u32, 0);
        loop {
            let b = *at.next()? as u8;
            v |= u32::from(b & 127).checked_shl(shift).unwrap_or(0);
            shift += 7;
            if b & 128 == 0 {
                return Some(v);
            }
        }
    })
}
pub fn varint(mut v: u32, out: &mut Vec<i8>) {
    while v > 127 {
        out.push((v as u8 & 127 | 128) as i8);
        v >>= 7;
    }
    out.push(v as i8);
}
/// Texts and lists made shorter to write down.
pub fn text(v: impl Into<String>) -> Tag {
    Tag::Text(v.into())
}
pub fn compound<const N: usize>(all: [(&str, Tag); N]) -> Compound {
    Compound(all.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}
/// Every block of a clip with its state.
pub fn cells(clip: &Clip) -> impl Iterator<Item = (P, u32)> + '_ {
    clip.edit.sections.iter().flat_map(|s| s.mask.iter().map(move |i| (crate::world::block_at(s.at, i), s.states.get(i))))
}
/// An entity's data with its place, and what it hangs on counted from the clip's corner.
pub fn placed(e: &Entity) -> Option<Compound> {
    let mut nbt = Compound::from_network(&e.nbt)?;
    if let Some(b) = nbt.numbers("block_pos").filter(|b| b.len() == 3) {
        nbt.put("block_pos", Tag::Ints((0..3).map(|i| b[i] as i32 + e.at[i].floor() as i32).collect()));
    }
    nbt.put("Pos", Tag::List(e.at.iter().map(|v| Tag::Double(*v)).collect()));
    Some(nbt)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn harmful_files_are_refused() {
        // A megabyte that was a few hundred bytes.
        let small = zip(&vec![0; 1 << 20]);
        assert!(small.len() < 4096 && unpacked(&small, 1000).is_err() && unpacked(&small, 1 << 20).unwrap().len() == 1 << 20);
        let mut c = Collect::default();
        c.set([0; 3], &Ok(1));
        c.set([i32::MAX - 1, 0, 0], &Ok(1));
        assert!(c.finish(None).is_err());
        assert!(Collect::default().finish(Some(Bounds { min: [0; 3], max: [i32::MAX - 1; 3] })).is_err());
    }
    /// Every format reads its own file with bytes cut off or changed: an error or a clip, no panic.
    #[test]
    fn broken_files_never_panic() {
        let s = crate::world::states::sample();
        let with = With { states: &s, upgrade: &Same };
        let mut b = Builder::default();
        (0..20).for_each(|x| b.set([x, x % 3, 2 * x], x as u32 % 6));
        let clip = Clip { edit: b.finish(""), size: [20, 3, 39], entities: vec![], biomes: None };
        let files = [(0, blueprint::write(&clip, &Default::default(), &[], &s)), (1, sponge::Sponge.write(&clip, &s).unwrap().unwrap()), (2, litematic::Litematic.write(&clip, &s).unwrap().unwrap()), (4, structure::Structure.write(&clip, &s).unwrap().unwrap())];
        for (f, whole) in files {
            let f = formats()[f];
            assert!(f.read(&whole, &with).is_ok());
            for n in (0..whole.len()).step_by(7) {
                let _ = f.read(&whole[..n], &with);
            }
            // Inside the packed part too, where a checksum would else catch it.
            let plain = if f.name() == "Blueprint" { whole.clone() } else { unzip(&whole).unwrap() };
            let mut r = 7u32;
            for _ in 0..3000 {
                let mut bad = plain.clone();
                for _ in 0..3 {
                    r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let at = r as usize / 5 % bad.len();
                    bad[at] = (r >> 24) as u8;
                }
                let _ = f.read(&bad, &with);
            }
        }
    }
    #[test]
    fn a_held_block_is_a_name_or_a_whole_state() {
        let name = compound([("block_state", Tag::Text("minecraft:gold_block".into()))]);
        let whole = compound([("block_state", Tag::Compound(state_nbt("minecraft:oak_log[axis=x]")))]);
        assert_eq!(held(&name, "block_state").as_ref().and_then(named), Some("minecraft:gold_block"));
        assert_eq!(held(&whole, "block_state"), Some(state_nbt("minecraft:oak_log[axis=x]")));
        assert_eq!(held(&whole, "other"), None);
    }
}
