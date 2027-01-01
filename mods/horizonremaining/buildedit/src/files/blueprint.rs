//! `.bp`: a header, a picture, and the blocks. The layout follows `BlueprintIo.java`,
//! `BlueprintHeader.java` and `RawBlueprint.java` of AxiomPaperPlugin:
//!
//! MIT License, Copyright (c) 2023 Moulberry Pty Ltd (the text is in LICENSE-AxiomPaperPlugin)
use super::{Collect, DATA_VERSION, Format, Loaded, Palette, With, compound, int, placed, text};
use crate::world::biomes::Biomes;
use crate::world::clip::Clip;
use crate::world::edit::Cells;
use crate::world::nbt::{Compound, Tag};
use crate::world::states::{States, is};
use crate::world::{P, block_at};

const MAGIC: u32 = 0x0AE5_BB36;
const VERSION: i32 = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    pub version: i32,
    pub name: String,
    pub author: String,
    pub tags: Vec<String>,
    /// The camera of the picture, in degrees.
    pub yaw: f32,
    pub pitch: f32,
    /// The picture was chosen, not made by the camera.
    pub locked: bool,
    pub blocks: i32,
    pub air: bool,
}
impl Default for Header {
    fn default() -> Self {
        Self { version: VERSION, name: String::new(), author: String::new(), tags: Vec::new(), yaw: 135.0, pitch: 30.0, locked: false, blocks: 0, air: false }
    }
}
impl Header {
    fn load(c: &Compound) -> Self {
        let float = |k: &str, or: f32| c.number(k).map_or(or, |v| v as f32);
        let words = |k: &str| c.text(k).unwrap_or_default().to_owned();
        let tags = c.list("Tags").unwrap_or_default().iter().filter_map(|t| t.text().map(str::to_owned)).collect();
        Self { version: int(c, "Version"), name: words("Name"), author: words("Author"), tags, yaw: float("ThumbnailYaw", 135.0), pitch: float("ThumbnailPitch", 30.0), locked: int(c, "LockedThumbnail") != 0, blocks: int(c, "BlockCount"), air: int(c, "ContainsAir") != 0 }
    }
    fn save(&self) -> Compound {
        compound([
            ("Version", Tag::Int(VERSION)),
            ("Name", text(&self.name)),
            ("Author", text(&self.author)),
            ("Tags", Tag::List(self.tags.iter().map(text).collect())),
            ("ThumbnailYaw", Tag::Float(self.yaw)),
            ("ThumbnailPitch", Tag::Float(self.pitch)),
            ("LockedThumbnail", Tag::Byte(self.locked.into())),
            ("BlockCount", Tag::Int(self.blocks)),
            ("ContainsAir", Tag::Byte(self.air.into())),
        ])
    }
    /// The state that means "no block here".
    fn nothing(&self) -> &'static str {
        if self.version <= 1 { "minecraft:structure_void" } else { "minecraft:void_air" }
    }
}

/// The three parts after the magic number, each with its length before it.
fn parts(bytes: &[u8]) -> Option<[&[u8]; 3]> {
    let word = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    if word(0)? != MAGIC {
        return None;
    }
    let mut at = 4;
    let mut out = [&bytes[..0]; 3];
    for part in &mut out {
        let n = word(at)? as usize;
        *part = bytes.get(at + 4..(at + 4).checked_add(n)?)?;
        at += 4 + n;
    }
    Some(out)
}
fn damaged() -> String {
    "not a blueprint, or a damaged one".into()
}
/// The header and the picture's file, without the blocks.
pub fn head(bytes: &[u8]) -> Result<(Header, &[u8]), String> {
    let [h, picture, _] = parts(bytes).ok_or_else(damaged)?;
    Ok((Header::load(&Compound::from_file(h).ok_or_else(damaged)?), picture))
}
/// A copy with another header.
pub fn renamed(bytes: &[u8], h: &Header) -> Result<Vec<u8>, String> {
    let [old, picture, blocks] = parts(bytes).ok_or_else(damaged)?;
    // The version tells how to read the blocks, which stay as they are.
    let mut new = h.save();
    new.put("Version", Tag::Int(int(&Compound::from_file(old).ok_or_else(damaged)?, "Version")));
    Ok(joined(&new, picture, blocks))
}
fn joined(header: &Compound, picture: &[u8], blocks: &[u8]) -> Vec<u8> {
    let mut out = MAGIC.to_be_bytes().to_vec();
    for part in [&header.file("")[..], picture, blocks] {
        out.extend((part.len() as u32).to_be_bytes());
        out.extend(part);
    }
    out
}

/// The numbers of a chunk section's palette: 4096 of at least 4 bits, whole ones in each long.
pub fn unpack(data: &[i64], palette: usize) -> Option<Box<[u16; 4096]>> {
    let mut out = Box::new([0u16; 4096]);
    if palette < 2 {
        return Some(out);
    }
    let bits = (usize::BITS - (palette - 1).leading_zeros()).max(4) as usize;
    let per = 64 / bits;
    if data.len() < 4096usize.div_ceil(per) {
        return None;
    }
    for (i, v) in out.iter_mut().enumerate() {
        *v = (data[i / per] as u64 >> (i % per * bits) & ((1 << bits) - 1)) as u16;
    }
    Some(out)
}
pub fn pack(cells: &[u16; 4096], palette: usize) -> Vec<i64> {
    let bits = (usize::BITS - (palette - 1).leading_zeros()).max(4) as usize;
    cells.chunks(64 / bits).map(|c| c.iter().enumerate().fold(0u64, |w, (i, &v)| w | u64::from(v) << (i * bits)) as i64).collect()
}

/// Our own entry beside those of the format, which has no place for biomes.
const BIOMES: &str = "BuilderBiomes";

pub struct Blueprints;
impl Format for Blueprints {
    fn name(&self) -> &'static str {
        "Blueprint"
    }
    fn extensions(&self) -> &'static [&'static str] {
        &["bp"]
    }
    fn read(&self, bytes: &[u8], with: &With<'_>) -> Result<Loaded, String> {
        let header = head(bytes)?.0;
        let [_, _, blocks] = parts(bytes).ok_or_else(damaged)?;
        let nbt = super::nbt(blocks)?;
        let from = Some(int(&nbt, "DataVersion")).filter(|v| *v > 0).unwrap_or(DATA_VERSION);
        let mut out = Collect::default();
        for region in nbt.list("BlockRegion").unwrap_or_default().iter().filter_map(Tag::compound) {
            let at: P = ["X", "Y", "Z"].map(|k| int(region, k));
            let Some(cells) = region.compound("BlockStates") else { continue };
            let list = cells.list("palette").unwrap_or_default();
            let none: Vec<bool> = list.iter().map(|t| t.compound().and_then(super::named) == Some(header.nothing())).collect();
            let palette = Palette::of(list, from, with).0;
            let data = match cells.get("data") {
                Some(Tag::Longs(l)) => l.as_slice(),
                _ => &[],
            };
            let numbers = unpack(data, list.len()).ok_or("its block data is too short")?;
            for (i, &n) in numbers.iter().enumerate() {
                let Some(state) = palette.get(usize::from(n)) else { return Err("its block data is damaged".into()) };
                if !none[usize::from(n)] {
                    out.set(block_at(at, i), state);
                }
            }
        }
        out.biomes = nbt.compound(BIOMES).and_then(Biomes::load);
        for t in nbt.list("BlockEntities").unwrap_or_default().iter().filter_map(Tag::compound) {
            out.tile(["x", "y", "z"].map(|k| int(t, k)), t, from, with);
        }
        for e in nbt.list("Entities").unwrap_or_default().iter().filter_map(Tag::compound) {
            if let Some(p) = e.numbers("Pos").filter(|p| p.len() == 3) {
                out.entity([p[0], p[1], p[2]], e, from, [0; 3], with);
            }
        }
        out.finish(None)
    }
}
/// The file of a clip; `picture` is a whole PNG file.
pub fn write(clip: &Clip, header: &Header, picture: &[u8], states: &States) -> Vec<u8> {
    let mut header = Header { version: VERSION, blocks: 0, air: false, ..header.clone() };
    let mut regions = Vec::new();
    for s in &clip.edit.sections {
        let mut palette: Vec<Option<u32>> = Vec::new();
        let mut numbers = [0u16; 4096];
        for (i, n) in numbers.iter_mut().enumerate() {
            let state = s.mask.get(i).then(|| s.states.get(i));
            if let Some(state) = state {
                let air = states.is(state, is::AIR);
                header.air |= air;
                header.blocks = header.blocks.saturating_add((!air).into());
            }
            *n = palette.iter().position(|p| *p == state).unwrap_or_else(|| {
                palette.push(state);
                palette.len() - 1
            }) as u16;
        }
        let names = palette.iter().map(|p| Tag::Compound(p.map_or_else(|| super::state_nbt(header.nothing()), |s| super::state_nbt(&states.text(s))))).collect();
        let mut cells = compound([("palette", Tag::List(names))]);
        if palette.len() > 1 {
            cells.put("data", Tag::Longs(pack(&numbers, palette.len())));
        }
        regions.push(Tag::Compound(compound([("X", Tag::Int(s.at[0])), ("Y", Tag::Int(s.at[1])), ("Z", Tag::Int(s.at[2])), ("BlockStates", Tag::Compound(cells))])));
    }
    let tiles = clip.edit.tiles.iter().filter_map(|t| {
        let mut nbt = Compound::from_network(&t.nbt)?;
        ["x", "y", "z"].iter().zip(t.pos).for_each(|(k, v)| nbt.put(k, Tag::Int(v)));
        Some(Tag::Compound(nbt))
    });
    let mut blocks = compound([
        ("DataVersion", Tag::Int(DATA_VERSION)),
        ("BlockRegion", Tag::List(regions)),
        ("BlockEntities", Tag::List(tiles.collect())),
        ("Entities", Tag::List(clip.entities.iter().filter_map(placed).map(Tag::Compound).collect())),
    ]);
    if let Some(b) = &clip.biomes {
        blocks.put(BIOMES, Tag::Compound(b.save()));
    }
    joined(&header.save(), picture, &super::zip(&blocks.file("")))
}
/// States used in a clip, once each.
pub fn used(clip: &Clip) -> Vec<u32> {
    let mut all: Vec<u32> = clip.edit.sections.iter().flat_map(|s| match &s.states {
        Cells::One(s) => vec![*s],
        Cells::Packed { palette, .. } => palette.clone(),
    }).collect();
    all.sort_unstable();
    all.dedup();
    all
}

#[cfg(test)]
mod tests {
    use super::super::{Same, cells};
    use super::*;
    use crate::world::edit::{Builder, Tile};
    use crate::world::states::sample;
    pub fn clip() -> Clip {
        let mut b = Builder::default();
        (0..20).for_each(|x| (0..3).for_each(|y| b.set([x, y, 2 * y], [1, 0, 3 + x as u32 % 4][y as usize])));
        let mut tile = compound([("id", text("minecraft:chest"))]);
        tile.put("Items", Tag::List(vec![]));
        let mut edit = b.finish("");
        edit.tiles = vec![Tile { pos: [17, 0, 0], nbt: tile.network() }];
        Clip { edit, size: [20, 3, 5], entities: vec![crate::world::clip::Entity { at: [2.5, 0.0, 1.5], nbt: compound([("id", text("minecraft:pig"))]).network() }], biomes: None }
    }
    #[test]
    fn a_blueprint_comes_back() {
        let (s, c) = (sample(), clip());
        let h = Header { name: "House".into(), author: "me".into(), tags: vec!["a".into(), "b".into()], ..Default::default() };
        let file = write(&c, &h, &[1, 2, 3], &s);
        let (back, picture) = head(&file).unwrap();
        assert_eq!((back.name.as_str(), back.tags.len(), back.blocks, back.air, picture), ("House", 2, 40, true, &[1u8, 2, 3][..]));
        let l = Blueprints.read(&file, &With { states: &s, upgrade: &Same }).unwrap();
        assert!(cells(&l.clip).eq(cells(&c)) && l.clip.size == c.size && l.missing.is_empty());
        assert!(l.clip.biomes.is_none());
        let mut b = Biomes::new([2, 0, 3], c.size).unwrap();
        b.names = ["minecraft:desert", "minecraft:plains"].map(str::to_owned).into();
        (0..20).for_each(|x| b.set([x, 0, 1], u16::from(x > 5)));
        let l2 = Blueprints.read(&write(&Clip { biomes: Some(b.clone()), ..c.clone() }, &h, &[], &s), &With { states: &s, upgrade: &Same }).unwrap();
        let name = |b: &Biomes, x| b.get([x, 0, 1]).map(|i| b.names[usize::from(i)].clone());
        assert!((0..20).all(|x| name(&b, x) == name(l2.clip.biomes.as_ref().unwrap(), x)));
        assert_eq!((l.clip.edit.tiles[0].pos, l.clip.entities[0].at), ([17, 0, 0], [2.5, 0.0, 1.5]));
        // Without its place the game would drop the data.
        assert_eq!(Compound::from_network(&l.clip.edit.tiles[0].nbt).unwrap().number("x"), Some(17.0));
        assert!(head(&file[..30]).is_err() && Blueprints.read(b"abcdefgh", &With { states: &s, upgrade: &Same }).is_err());
    }
    #[test]
    fn every_blueprint_in_a_folder() {
        // BLUEPRINTS=folder: counts against each header, with every named block known.
        let Ok(folder) = std::env::var("BLUEPRINTS") else { return };
        let mut n = 0;
        for f in std::fs::read_dir(folder).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "bp")) {
            let bytes = std::fs::read(f.path()).unwrap();
            let h = head(&bytes).unwrap().0;
            let nbt = super::super::nbt(parts(&bytes).unwrap()[2]).unwrap();
            let mut names: Vec<String> = nbt.list("BlockRegion").unwrap().iter().flat_map(|r| r.compound().unwrap().compound("BlockStates").unwrap().list("palette").unwrap().iter().map(|p| p.compound().unwrap().text("Name").unwrap().to_owned())).filter(|n| n != h.nothing()).collect();
            names.sort();
            names.dedup();
            let state = |i: u32| crate::world::states::State { block: i, properties: vec![], is: 0 };
            let block = |id: &String| crate::world::states::Block { id: id.clone(), name: id.clone(), default: 0, states: vec![], item: true };
            let s = States::new((0..names.len() as u32).map(state).collect(), names.iter().map(block).collect());
            let l = Blueprints.read(&bytes, &With { states: &s, upgrade: &Same }).unwrap();
            assert_eq!((l.clip.edit.blocks(), l.missing.len()), (h.blocks as u64, 0), "{:?}", f.path());
            n += 1;
        }
        println!("{n} blueprints");
    }
}
