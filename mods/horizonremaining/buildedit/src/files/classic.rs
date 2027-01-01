//! `.schematic`, the old format of numbers from before 1.13. Read only.
use super::{Collect, Format, Kind, Loaded, With, compound, int, text};
use crate::world::Bounds;
use crate::world::nbt::{Compound, Tag};
use std::collections::HashMap;

/// 1.12.2, the last version that wrote such files.
const FROM: i32 = 1343;
pub struct Classic;
/// The state of an old number. The game knows them as what old falling blocks were made of.
fn numbered(id: u16, data: u8, with: &With<'_>) -> Result<u32, String> {
    let sand = compound([("id", text("minecraft:falling_block")), ("TileID", Tag::Int(id.into())), ("Data", Tag::Byte(data as i8))]);
    let new = with.upgrade.upgrade(Kind::Entity, &sand, FROM);
    let state = new.as_ref().and_then(|n| n.compound("BlockState").or_else(|| n.compound("block_state"))).cloned();
    let state = state.or_else(|| crate::editor::numbers::block(&format!("{id}:{data}")).map(super::state_nbt));
    match state {
        Some(s) if id == 0 || super::named(&s) != Some("minecraft:air") => super::state(&s, super::DATA_VERSION, with),
        _ => Err(format!("number {id}:{data}")),
    }
}
impl Format for Classic {
    fn name(&self) -> &'static str {
        "Old schematic"
    }
    fn extensions(&self) -> &'static [&'static str] {
        &["schematic"]
    }
    fn read(&self, bytes: &[u8], with: &With<'_>) -> Result<Loaded, String> {
        let root = super::nbt(bytes)?;
        let [w, h, l] = ["Width", "Height", "Length"].map(|k| int(&root, k) & 0xffff);
        let bytes = |k: &str| match root.get(k) {
            Some(Tag::Bytes(b)) => b.as_slice(),
            _ => &[],
        };
        let (blocks, data, more) = (bytes("Blocks"), bytes("Data"), bytes("AddBlocks"));
        let all = w as usize * h as usize * l as usize;
        if all == 0 || blocks.len() < all || data.len() < all {
            return Err("its block data is too short".into());
        }
        let mut known: HashMap<(u16, u8), Result<u32, String>> = HashMap::new();
        let mut out = Collect::default();
        for i in 0..all {
            let half = more.get(i / 2).map_or(0, |b| if i % 2 == 0 { *b as u8 & 15 } else { *b as u8 >> 4 });
            let key = (u16::from(half) << 8 | u16::from(blocks[i] as u8), data[i] as u8 & 15);
            let i = i as i32;
            out.set([i % w, i / (w * l), i / w % l], known.entry(key).or_insert_with(|| numbered(key.0, key.1, with)));
        }
        let list = |k: &str| root.list(k).unwrap_or_default().iter().filter_map(Tag::compound);
        list("TileEntities").for_each(|t: &Compound| out.tile(["x", "y", "z"].map(|k| int(t, k)), t, FROM, with));
        for e in list("Entities") {
            if let Some(p) = e.numbers("Pos").filter(|p| p.len() == 3) {
                out.entity([p[0], p[1], p[2]], e, FROM, [0; 3], with);
            }
        }
        out.finish(Some(Bounds { min: [0; 3], max: [w - 1, h - 1, l - 1] }))
    }
}
