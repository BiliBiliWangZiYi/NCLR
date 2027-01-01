//! `.schem`, the Sponge schematic: versions 1, 2 and 3 are read, 3 is written.
//! <https://github.com/SpongePowered/Schematic-Specification>
use super::{Collect, DATA_VERSION, Format, Loaded, With, cells, compound, int, placed, text, varint, varints};
use crate::world::biomes::Biomes;
use crate::world::clip::Clip;
use crate::world::nbt::{Compound, Tag};
use crate::world::states::States;
use crate::world::{Bounds, P};

pub struct Sponge;
impl Format for Sponge {
    fn name(&self) -> &'static str {
        "Schematic"
    }
    fn extensions(&self) -> &'static [&'static str] {
        &["schem"]
    }
    fn read(&self, bytes: &[u8], with: &With<'_>) -> Result<Loaded, String> {
        let root = super::nbt(bytes)?;
        let root = root.compound("Schematic").unwrap_or(&root);
        let version = int(root, "Version");
        if !(1..=3).contains(&version) {
            return Err(format!("schematics of version {version} are not known"));
        }
        // Version 1 has none: it began with 1.13.2.
        let from = Some(int(root, "DataVersion")).filter(|v| *v > 0).unwrap_or(1631);
        // Unsigned shorts.
        let [w, h, l] = ["Width", "Height", "Length"].map(|k| int(root, k) & 0xffff);
        let new = version == 3;
        let blocks = if new { root.compound("Blocks").ok_or("it holds no blocks")? } else { root };
        let mut palette = Vec::new();
        // Places nothing was saved of: writers, ours too, put this block there.
        let mut nothing = None;
        for (name, n) in &blocks.compound("Palette").ok_or("it has no palette")?.0 {
            let n = n.number().unwrap_or(0.0) as usize;
            if n > 1 << 20 {
                return Err("its palette is damaged".into());
            }
            if palette.len() <= n {
                palette.resize(n + 1, Err("?".to_owned()));
            }
            if name == "minecraft:structure_void" {
                nothing = Some(n);
            }
            palette[n] = super::state(&super::state_nbt(name), from, with);
        }
        let Some(Tag::Bytes(data)) = blocks.get(if new { "Data" } else { "BlockData" }) else { return Err("it holds no blocks".into()) };
        let mut out = Collect::default();
        let all = w as usize * h as usize * l as usize;
        let mut n = 0;
        for (i, v) in varints(data).take(all).enumerate() {
            let i32s = i as i32;
            let p = [i32s % w, i32s / (w * l), i32s / w % l];
            n = i + 1;
            if nothing != Some(v as usize) {
                out.set(p, palette.get(v as usize).ok_or("its block data is damaged")?);
            }
        }
        if n < all || all == 0 {
            return Err("its block data is too short".into());
        }
        let own = |t: &Compound| -> Compound {
            let mut nbt = if new { t.compound("Data").cloned().unwrap_or_default() } else { t.clone() };
            ["Id", "Pos"].iter().for_each(|k| _ = nbt.remove(k));
            nbt.put("id", text(t.text("Id").unwrap_or_default()));
            nbt
        };
        let list = |of: &Compound, k: &str| of.list(k).unwrap_or_default().iter().filter_map(|t| t.compound().cloned()).collect::<Vec<_>>();
        let tiles = if version == 1 { list(root, "TileEntities") } else { list(blocks, "BlockEntities") };
        for t in &tiles {
            if let Some(p) = t.numbers("Pos").filter(|p| p.len() == 3) {
                out.tile(std::array::from_fn(|i| p[i] as i32), &own(t), from, with);
            }
        }
        let size = [w, h, l];
        // Version 3 has a biome for each block, version 2 one for each column.
        let held = if new { root.compound("Biomes") } else { Some(root) };
        let (names, data) = if new { ("Palette", "Data") } else { ("BiomePalette", "BiomeData") };
        if let Some(Tag::Bytes(d)) = held.and_then(|b| b.get(data)) && let Some(names) = held.and_then(|b| b.compound(names)) {
            let mut list = vec![String::new(); names.0.len()];
            for (name, n) in &names.0 {
                if let Some(at) = list.get_mut(n.number().unwrap_or(-1.0) as usize) {
                    *at = name.clone();
                }
            }
            out.biomes = Biomes::new([0; 3], size).map(|b| b.with(list, varints(d).take(if new { all } else { (w * l) as usize }), size, new));
        }
        let offset = root.numbers("Offset").filter(|o| o.len() == 3).unwrap_or(vec![0.0; 3]);
        for e in &list(root, "Entities") {
            let Some(p) = e.numbers("Pos").filter(|p| p.len() == 3) else { continue };
            // Older writers count from the world, newer ones from the corner.
            let inside = (0..3).all(|i| (-1.0..=f64::from(size[i]) + 1.0).contains(&p[i]));
            let off: P = std::array::from_fn(|i| if inside { 0 } else { offset[i] as i32 });
            out.entity(std::array::from_fn(|i| p[i] - f64::from(off[i])), &own(e), from, off, with);
        }
        out.finish(Some(Bounds { min: [0; 3], max: size.map(|v| v - 1) }))
    }
    fn write(&self, clip: &Clip, states: &States) -> Option<Result<Vec<u8>, String>> {
        Some(write(clip, states))
    }
}
fn write(clip: &Clip, states: &States) -> Result<Vec<u8>, String> {
    let [w, h, l] = clip.size;
    if clip.size.iter().any(|v| *v > 0xffff) || i64::from(w) * i64::from(h) * i64::from(l) > 1 << 29 {
        return Err("it is too large for a schematic".into());
    }
    // Blocks that were not selected become structure voids, which tools leave out.
    let nothing = states.block("structure_void").map_or(0, |b| b.default);
    let mut grid = vec![0u32; (w * h * l) as usize];
    let mut palette = vec![nothing];
    let mut last = (u32::MAX, 0);
    for ([x, y, z], state) in cells(clip) {
        if last.0 != state {
            last = (state, palette.iter().position(|p| *p == state).unwrap_or_else(|| {
                palette.push(state);
                palette.len() - 1
            }) as u32);
        }
        grid[((y * l + z) * w + x) as usize] = last.1;
    }
    let mut data = Vec::with_capacity(grid.len());
    grid.into_iter().for_each(|v| varint(v, &mut data));
    let part = |mut nbt: Compound, pos: Tag| {
        let id = nbt.text("id").unwrap_or_default().to_owned();
        ["id", "Pos", "x", "y", "z"].iter().for_each(|k| _ = nbt.remove(k));
        Tag::Compound(compound([("Id", text(id)), ("Pos", pos), ("Data", Tag::Compound(nbt))]))
    };
    let tiles = clip.edit.tiles.iter().filter_map(|t| Some(part(Compound::from_network(&t.nbt)?, Tag::Ints(t.pos.to_vec())))).collect();
    let entities = clip.entities.iter().filter_map(|e| Some(part(placed(e)?, Tag::List(e.at.iter().map(|v| Tag::Double(*v)).collect())))).collect();
    let names = Compound(palette.iter().enumerate().map(|(i, s)| (states.text(*s), Tag::Int(i as i32))).collect());
    let blocks = compound([("Palette", Tag::Compound(names)), ("Data", Tag::Bytes(data)), ("BlockEntities", Tag::List(tiles))]);
    let mut root = compound([
        ("Version", Tag::Int(3)),
        ("DataVersion", Tag::Int(DATA_VERSION)),
        ("Width", Tag::Short(w as u16 as i16)),
        ("Height", Tag::Short(h as u16 as i16)),
        ("Length", Tag::Short(l as u16 as i16)),
        ("Offset", Tag::Ints(vec![0; 3])),
        ("Blocks", Tag::Compound(blocks)),
        ("Entities", Tag::List(entities)),
    ]);
    if let Some(b) = &clip.biomes {
        let (names, ids) = b.each_block(clip.size);
        let mut data = Vec::with_capacity(ids.len());
        ids.into_iter().for_each(|v| varint(v, &mut data));
        let names = Compound(names.into_iter().enumerate().map(|(i, n)| (n, Tag::Int(i as i32))).collect());
        root.put("Biomes", Tag::Compound(compound([("Palette", Tag::Compound(names)), ("Data", Tag::Bytes(data))])));
    }
    Ok(super::zip(&compound([("Schematic", Tag::Compound(root))]).file("")))
}

#[cfg(test)]
mod tests {
    use super::super::{Same, zip};
    use super::*;
    use crate::world::edit::Builder;
    use crate::world::states::sample;
    #[test]
    fn a_schematic_comes_back() {
        let s = sample();
        let mut b = Builder::default();
        (0..5).for_each(|x| (0..4).for_each(|z| b.set([x, x % 2, z], (x + z) as u32 % 6)));
        let c = Clip { edit: b.finish(""), size: [5, 2, 4], entities: vec![], biomes: None };
        let file = Sponge.write(&c, &s).unwrap().unwrap();
        let l = Sponge.read(&file, &With { states: &s, upgrade: &Same }).unwrap();
        // The sample has no structure void: gaps are its block 0, air.
        assert_eq!(l.clip.size, c.size);
        cells(&c).for_each(|(p, v)| assert!(cells(&l.clip).any(|c| c == (p, v))));
    }
    #[test]
    fn version_2_with_a_block_from_elsewhere() {
        let s = sample();
        let palette = compound([("minecraft:stone", Tag::Int(0)), ("minecraft:structure_void", Tag::Int(1)), ("mod:thing[a=b]", Tag::Int(300))]);
        let root = compound([
            ("Version", Tag::Int(2)),
            ("DataVersion", Tag::Int(DATA_VERSION)),
            ("Width", Tag::Short(3)),
            ("Height", Tag::Short(1)),
            ("Length", Tag::Short(1)),
            ("Palette", Tag::Compound(palette)),
            ("BlockData", Tag::Bytes(vec![0, (300 & 127 | 128) as u8 as i8, 2, 1])),
        ]);
        let l = Sponge.read(&zip(&root.file("Schematic")), &With { states: &s, upgrade: &Same }).unwrap();
        assert_eq!((l.clip.edit.blocks(), l.clip.size, l.missing["mod:thing"]), (1, [3, 1, 1], 1), "a structure void is no block");
        assert!(l.complaint().unwrap().contains("mod:thing"));
    }
}
