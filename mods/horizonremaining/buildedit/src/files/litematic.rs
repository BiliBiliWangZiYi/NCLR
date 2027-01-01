//! `.litematic`: regions with a place and a size, sizes may be negative.
use super::{Collect, DATA_VERSION, Format, Loaded, Palette, With, cells, compound, int, placed, text};
use crate::world::P;
use crate::world::clip::Clip;
use crate::world::nbt::{Compound, Tag};
use crate::world::states::{States, is};
use std::collections::HashMap;

pub struct Litematic;
impl Format for Litematic {
    fn name(&self) -> &'static str {
        "Litematic"
    }
    fn extensions(&self) -> &'static [&'static str] {
        &["litematic"]
    }
    fn read(&self, bytes: &[u8], with: &With<'_>) -> Result<Loaded, String> {
        let root = super::nbt(bytes)?;
        // Version 1 files of 1.12 leave it out.
        let from = Some(int(&root, "MinecraftDataVersion")).filter(|v| *v > 0).unwrap_or(1343);
        let mut out = Collect::default();
        for (name, region) in &root.compound("Regions").ok_or("it has no regions")?.0 {
            let Some(region) = region.compound() else { continue };
            read(region, from, with, &mut out).map_err(|e| format!("region {name}: {e}"))?;
        }
        out.finish(None)
    }
    fn write(&self, clip: &Clip, states: &States) -> Option<Result<Vec<u8>, String>> {
        Some(write(clip, states, "", ""))
    }
}
fn xyz(v: P) -> Tag {
    Tag::Compound(compound([("x", Tag::Int(v[0])), ("y", Tag::Int(v[1])), ("z", Tag::Int(v[2]))]))
}
/// One region from the lowest corner on. Places that were not selected are air.
pub fn write(clip: &Clip, states: &States, name: &str, author: &str) -> Result<Vec<u8>, String> {
    let [w, h, l] = clip.size.map(|v| v.max(0) as usize);
    let all = w.checked_mul(h).and_then(|v| v.checked_mul(l)).filter(|v| (1..=1 << 29).contains(v)).ok_or("it is too large for a litematic")?;
    // Air is always the first of the palette.
    let mut palette = vec![0];
    let mut numbers = HashMap::from([(0, 0u64)]);
    let mut grid = vec![0u32; all];
    let mut blocks = 0;
    for ([x, y, z], state) in cells(clip) {
        let n = *numbers.entry(state).or_insert_with(|| {
            palette.push(state);
            palette.len() as u64 - 1
        });
        blocks += i32::from(states.states.get(state as usize).is_some_and(|s| s.is & is::AIR == 0));
        grid[(y as usize * l + z as usize) * w + x as usize] = n as u32;
    }
    let bits = (usize::BITS - (palette.len() - 1).leading_zeros()).max(2) as usize;
    let mut words = vec![0u64; (all * bits).div_ceil(64)];
    for (i, v) in grid.into_iter().enumerate() {
        let (n, s) = (i * bits / 64, i * bits % 64);
        words[n] |= u64::from(v) << s;
        if s + bits > 64 {
            words[n + 1] |= u64::from(v) >> (64 - s);
        }
    }
    let palette = palette.into_iter().map(|s| Tag::Compound(super::state_nbt(&if s == 0 { "minecraft:air".into() } else { states.text(s) }))).collect();
    let tiles = clip.edit.tiles.iter().filter_map(|t| {
        let mut nbt = Compound::from_network(&t.nbt)?;
        ["x", "y", "z"].iter().zip(t.pos).for_each(|(k, v)| nbt.put(k, Tag::Int(v)));
        Some(Tag::Compound(nbt))
    }).collect();
    let entities = clip.entities.iter().filter_map(|e| {
        let mut nbt = placed(e)?;
        nbt.put("Pos", Tag::List(e.at.map(Tag::Double).to_vec()));
        Some(Tag::Compound(nbt))
    }).collect();
    let region = compound([
        ("Position", xyz([0; 3])),
        ("Size", xyz(clip.size)),
        ("BlockStatePalette", Tag::List(palette)),
        ("BlockStates", Tag::Longs(words.into_iter().map(|w| w as i64).collect())),
        ("TileEntities", Tag::List(tiles)),
        ("Entities", Tag::List(entities)),
        ("PendingBlockTicks", Tag::List(Vec::new())),
        ("PendingFluidTicks", Tag::List(Vec::new())),
    ]);
    let name = if name.trim().is_empty() { "Unnamed" } else { name.trim() };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    let about = compound([
        ("Name", text(name)),
        ("Author", text(author)),
        ("Description", text("")),
        ("RegionCount", Tag::Int(1)),
        ("TotalVolume", Tag::Int(all as i32)),
        ("TotalBlocks", Tag::Int(blocks)),
        ("TimeCreated", Tag::Long(now)),
        ("TimeModified", Tag::Long(now)),
        ("EnclosingSize", xyz(clip.size)),
    ]);
    let root = compound([
        ("MinecraftDataVersion", Tag::Int(DATA_VERSION)),
        ("Version", Tag::Int(7)),
        ("SubVersion", Tag::Int(1)),
        ("Metadata", Tag::Compound(about)),
        ("Regions", Tag::Compound(compound([(name, Tag::Compound(region))]))),
    ]);
    Ok(super::zip(&root.file("")))
}
fn place(c: &Compound, key: &str) -> P {
    c.compound(key).map_or([0; 3], |c| ["x", "y", "z"].map(|k| int(c, k)))
}
fn read(region: &Compound, from: i32, with: &With<'_>, out: &mut Collect) -> Result<(), String> {
    let (at, size) = (place(region, "Position"), place(region, "Size"));
    let min: P = std::array::from_fn(|i| at[i] + if size[i] < 0 { size[i] + 1 } else { 0 });
    let [w, h, l] = size.map(|v| v.unsigned_abs() as usize);
    let list = region.list("BlockStatePalette").ok_or("no palette")?;
    let palette = Palette::of(list, from, with).0;
    let Some(Tag::Longs(data)) = region.get("BlockStates") else { return Err("no blocks".into()) };
    // Packed without gaps: a number may lie across two longs.
    let bits = (usize::BITS - palette.len().saturating_sub(1).leading_zeros()).max(2) as usize;
    let all = w.checked_mul(h).and_then(|v| v.checked_mul(l)).ok_or("its size is damaged")?;
    if all > data.len() * 64 / bits {
        return Err("its block data is too short".into());
    }
    for i in 0..all {
        let bit = i * bits;
        let (n, s) = (bit / 64, bit % 64);
        let mut v = data[n] as u64 >> s;
        if s + bits > 64 {
            v |= (data[n + 1] as u64) << (64 - s);
        }
        let state = palette.get((v & ((1 << bits) - 1)) as usize).ok_or("its block data is damaged")?;
        out.set([min[0] + (i % w) as i32, min[1] + (i / (w * l)) as i32, min[2] + (i / w % l) as i32], state);
    }
    // Block entities count from the region's own lowest corner, entities from its position.
    for t in region.list("TileEntities").unwrap_or_default().iter().filter_map(Tag::compound) {
        out.tile(std::array::from_fn(|i| min[i] + int(t, ["x", "y", "z"][i])), t, from, with);
    }
    for e in region.list("Entities").unwrap_or_default().iter().filter_map(Tag::compound) {
        if let Some(p) = e.numbers("Pos").filter(|p| p.len() == 3) {
            out.entity(std::array::from_fn(|i| p[i] + f64::from(at[i])), e, from, at.map(|v| -v), with);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{Same, zip};
    use super::*;
    use crate::world::edit::Builder;
    use crate::world::states::sample;
    #[test]
    fn a_litematic_comes_back() {
        let s = sample();
        let mut b = Builder::default();
        (0..5).for_each(|x| (0..3).for_each(|y| (0..7).for_each(|z| b.set([x, y, z], (x + 2 * y + z) as u32 % 6))));
        let c = Clip { edit: b.finish(""), size: [5, 3, 7], entities: vec![], biomes: None };
        let file = write(&c, &s, "House", "Somebody").unwrap();
        let l = Litematic.read(&file, &With { states: &s, upgrade: &Same }).unwrap();
        assert!(l.clip.size == c.size && cells(&l.clip).eq(cells(&c)));
        let root = super::super::nbt(&file).unwrap();
        assert_eq!(root.compound("Metadata").unwrap().text("Name"), Some("House"));
    }
    #[test]
    fn numbers_across_longs_and_negative_sizes() {
        let s = sample();
        let names = ["air", "stone", "oak_stairs", "birch_stairs", "stone"];
        let palette = names.map(|n| Tag::Compound(compound([("Name", text(format!("minecraft:{n}")))]))).to_vec();
        // 3 bits each, 30 blocks: 90 bits.
        let mut words = [0u64; 2];
        for i in 0..30usize {
            let v = (i % 5) as u64;
            words[i * 3 / 64] |= v << (i * 3 % 64);
            if i * 3 % 64 > 61 {
                words[i * 3 / 64 + 1] |= v >> (64 - i * 3 % 64);
            }
        }
        let p = |v: P| Tag::Compound(compound([("x", Tag::Int(v[0])), ("y", Tag::Int(v[1])), ("z", Tag::Int(v[2]))]));
        let region = compound([("Position", p([10, 0, 0])), ("Size", p([-5, 2, 3])), ("BlockStatePalette", Tag::List(palette)), ("BlockStates", Tag::Longs(words.map(|w| w as i64).to_vec()))]);
        let root = compound([("MinecraftDataVersion", Tag::Int(super::super::DATA_VERSION)), ("Regions", Tag::Compound(compound([("a", Tag::Compound(region))])))]);
        let l = Litematic.read(&zip(&root.file("")), &With { states: &s, upgrade: &Same }).unwrap();
        assert_eq!((l.clip.size, l.clip.edit.blocks()), ([5, 2, 3], 30));
        let want = [0, 1, s.block("oak_stairs").unwrap().default, s.block("birch_stairs").unwrap().default, 1];
        cells(&l.clip).for_each(|(p, v)| assert_eq!(v, want[p[0] as usize], "{p:?}"));
    }
}
