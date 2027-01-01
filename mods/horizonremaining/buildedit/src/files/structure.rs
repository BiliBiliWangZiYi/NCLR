//! `.nbt`, the game's own structure files.
use super::{Collect, DATA_VERSION, Format, Loaded, Palette, With, cells, compound, int, placed, text};
use crate::world::clip::Clip;
use crate::world::nbt::{Compound, Tag};
use crate::world::states::States;
use crate::world::{Bounds, P};
use std::collections::HashMap;

pub struct Structure;
fn ints(p: P) -> Tag {
    Tag::List(p.map(Tag::Int).to_vec())
}
fn place(c: &Compound, key: &str) -> Option<P> {
    c.numbers(key).filter(|p| p.len() == 3).map(|p| std::array::from_fn(|i| p[i] as i32))
}
impl Format for Structure {
    fn name(&self) -> &'static str {
        "Structure"
    }
    fn extensions(&self) -> &'static [&'static str] {
        &["nbt"]
    }
    fn read(&self, bytes: &[u8], with: &With<'_>) -> Result<Loaded, String> {
        let root = super::nbt(bytes)?;
        let from = Some(int(&root, "DataVersion")).filter(|v| *v > 0).unwrap_or(500);
        // Some have several palettes to choose from by chance: the first.
        let list = root.list("palette").or_else(|| match root.list("palettes")?.first()? {
            Tag::List(l) => Some(l),
            _ => None,
        });
        let palette = Palette::of(list.ok_or("it is not a structure")?, from, with).0;
        let mut out = Collect::default();
        for b in root.list("blocks").unwrap_or_default().iter().filter_map(Tag::compound) {
            let Some(p) = place(b, "pos") else { continue };
            out.set(p, palette.get(int(b, "state") as usize).ok_or("its block data is damaged")?);
            if let Some(nbt) = b.compound("nbt") {
                out.tile(p, nbt, from, with);
            }
        }
        for e in root.list("entities").unwrap_or_default().iter().filter_map(Tag::compound) {
            if let (Some(p), Some(nbt)) = (e.numbers("pos").filter(|p| p.len() == 3), e.compound("nbt")) {
                let mut nbt = nbt.clone();
                if let Some(b) = place(e, "blockPos").filter(|_| nbt.get("block_pos").is_some() || nbt.get("TileX").is_some()) {
                    nbt.put("block_pos", Tag::Ints(b.to_vec()));
                }
                out.entity([p[0], p[1], p[2]], &nbt, from, [0; 3], with);
            }
        }
        out.finish(place(&root, "size").filter(|s| s.iter().all(|v| *v > 0)).map(|s| Bounds { min: [0; 3], max: s.map(|v| v - 1) }))
    }
    fn write(&self, clip: &Clip, states: &States) -> Option<Result<Vec<u8>, String>> {
        let mut tiles: HashMap<P, Compound> = clip.edit.tiles.iter().filter_map(|t| Some((t.pos, Compound::from_network(&t.nbt)?))).collect();
        let (mut palette, mut numbers) = (Vec::new(), HashMap::new());
        let blocks = cells(clip).map(|(p, s)| {
            let n = *numbers.entry(s).or_insert_with(|| {
                palette.push(Tag::Compound(super::state_nbt(&states.text(s))));
                palette.len() as i32 - 1
            });
            let mut b = compound([("pos", ints(p)), ("state", Tag::Int(n))]);
            if let Some(mut nbt) = tiles.remove(&p) {
                ["x", "y", "z"].iter().for_each(|k| _ = nbt.remove(k));
                b.put("nbt", Tag::Compound(nbt));
            }
            Tag::Compound(b)
        }).collect();
        let entities = clip.entities.iter().filter_map(|e| {
            let at = e.at.map(|v| v.floor() as i32);
            Some(Tag::Compound(compound([("pos", Tag::List(e.at.map(Tag::Double).to_vec())), ("blockPos", ints(at)), ("nbt", Tag::Compound(placed(e)?))])))
        }).collect();
        let root = compound([("DataVersion", Tag::Int(DATA_VERSION)), ("size", ints(clip.size)), ("palette", Tag::List(palette)), ("blocks", Tag::List(blocks)), ("entities", Tag::List(entities)), ("author", text(""))]);
        Some(Ok(super::zip(&root.file(""))))
    }
}

#[cfg(test)]
mod tests {
    use super::super::Same;
    use super::*;
    use crate::world::edit::Builder;
    use crate::world::states::sample;
    #[test]
    fn a_structure_keeps_its_gaps() {
        let s = sample();
        let mut b = Builder::default();
        [([0, 0, 0], 1), ([3, 1, 2], 4), ([1, 1, 1], 0)].iter().for_each(|(p, v)| b.set(*p, *v));
        let c = Clip { edit: b.finish(""), size: [4, 3, 3], entities: vec![], biomes: None };
        let l = Structure.read(&Structure.write(&c, &s).unwrap().unwrap(), &With { states: &s, upgrade: &Same }).unwrap();
        assert!(cells(&l.clip).eq(cells(&c)) && l.clip.size == c.size);
    }
}
