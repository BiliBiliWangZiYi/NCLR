//! Original slot bodies are kept only for the active container and the
//! player's own inventory. Pre-1.17 clicks carry a transaction number and
//! the original clicked item for server-side verification.
use super::*;
use horizon_core::nbt::{self, NamedTag};
use std::collections::HashMap;
use std::io::{Read, Write};

#[derive(Default)]
pub(super) struct Inventory {
    slots: HashMap<(u8, i16), Vec<u8>>,
    retained: usize,
    held: i16,
    action: i16,
    active: u8,
    player_start: Option<i16>,
}
impl Inventory {
    fn select(&mut self, id: u8) {
        self.active = id;
        self.player_start = None;
        self.action = 0;
        self.slots.retain(|&(window, _), _| window == 0);
        self.retained = self.slots.values().map(Vec::len).sum();
    }
    fn remember(&mut self, window: u8, slot: i16, data: &[u8]) -> Result<()> {
        if (window != 0 && window != self.active) || !(0..4096).contains(&slot) {
            return Ok(());
        }
        if let Some(old) = self.slots.remove(&(window, slot)) {
            self.retained -= old.len();
        }
        if self.retained + data.len() > 4 * 1024 * 1024 {
            return Err(fail("inventory cache limit"));
        }
        self.retained += data.len();
        self.slots.insert((window, slot), data.to_vec());
        // A chest menu repeats the player's slots after its own inventory.
        // Preserve the new held item after the menu closes even if the
        // server does not send a second snapshot for window zero.
        if window != 0
            && let Some(start) = self.player_start
            && (start..start + 36).contains(&slot)
        {
            self.remember(0, 9 + slot - start, data)?;
        }
        Ok(())
    }
}

pub(super) fn named(p: i32, r: &mut Reader<'_>) -> Result<Tag> {
    if p >= 47 {
        return r.named_nbt();
    }
    let n = r.i16()?;
    if n < 0 {
        return Ok(Tag::End);
    }
    let compressed = r.bytes(n as usize)?;
    let mut plain = Vec::new();
    flate2::read::GzDecoder::new(compressed)
        .take(nbt::NETWORK_NBT_QUOTA + 1)
        .read_to_end(&mut plain)?;
    if plain.len() as u64 > nbt::NETWORK_NBT_QUOTA {
        return Err(fail("oversized compressed NBT"));
    }
    r.charge(plain.len())?;
    let mut inner = Reader::new(&plain);
    let tag = inner.named_nbt()?;
    r.charge(crate::retained::OwnedHeap::owned_heap_bytes(&tag))?;
    Ok(tag)
}

fn write_named(p: i32, w: &mut Writer, tag: Tag) -> Result<()> {
    if tag == Tag::End {
        if p < 47 {
            w.i16(-1);
        } else {
            w.u8(0);
        }
        return Ok(());
    }
    let bytes = nbt::write_named(
        &NamedTag {
            name: Default::default(),
            tag,
        },
        nbt::Limits::network(),
    )
    .map_err(|_| fail("invalid item NBT"))?;
    if p < 47 {
        let mut stream = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        stream.write_all(&bytes)?;
        let compressed = stream.finish()?;
        w.i16(i16::try_from(compressed.len()).map_err(|_| fail("compressed item too large"))?);
        w.bytes(&compressed);
    } else {
        w.bytes(&bytes);
    }
    Ok(())
}

fn wearable(id: i32) -> bool {
    matches!(id,256..=259|261|267..=279|283..=286|290..=294|298..=317|346|359|398|442|443)
}
fn normalize(tag: &mut Tag, p: i32, id: i32, damage: i16) {
    if p < 393 && damage > 0 && (wearable(id) || id == 358) {
        if *tag == Tag::End {
            *tag = Tag::Compound(Default::default());
        }
        if let Tag::Compound(map) = tag {
            map.insert(
                if id == 358 { "map" } else { "Damage" }.into(),
                Tag::Int(i32::from(damage)),
            );
        }
    }
    if let Some(display) = tag.get_mut("display") {
        let literal = |value: &mut Tag| {
            if let Tag::String(text) = value {
                *text = serde_json::json!({"text":text.to_string_lossy()})
                    .to_string()
                    .as_str()
                    .into();
            }
        };
        if p < 393
            && let Some(value) = display.get_mut("Name")
        {
            literal(value);
        }
        if p < 477
            && let Some(Tag::List(lines)) = display.get_mut("Lore")
        {
            for line in lines {
                literal(line);
            }
        }
    }
}

impl Bridge {
    pub(super) fn slot(&self, r: &mut Reader<'_>, w: &mut Writer) -> Result<()> {
        let id = if self.p < 404 {
            i32::from(r.i16()?)
        } else if r.bool()? {
            r.varint()?
        } else {
            -1
        };
        if id < 0 {
            w.bool(false);
            return Ok(());
        }
        let count = r.i8()?;
        let damage = if self.p < 393 { r.i16()? } else { 0 };
        let mut tag = named(self.p, r)?;
        let mapped = if self.p < 393 {
            variants::enchantments(&mut tag, true);
            let meta = if (0..=15).contains(&damage) && !wearable(id) {
                damage
            } else {
                0
            };
            variants::item(self.p, id, damage, &mut tag)?
                .or_else(|| self.profile.items.get(id * 16 + i32::from(meta)))
                .or_else(|| self.profile.items.get(id * 16))
        } else {
            self.profile.items.get(id)
        };
        let Some(mapped) = mapped.filter(|v| *v > 0 && count > 0) else {
            w.bool(false);
            return Ok(());
        };
        normalize(&mut tag, self.p, id, damage);
        w.bool(true);
        w.varint(mapped);
        w.i8(count);
        w.nbt(&tag);
        Ok(())
    }

    fn empty(&self, w: &mut Writer) {
        if self.p < 404 {
            w.i16(-1);
        } else {
            w.bool(false);
        }
    }
    pub(super) fn write_slot(&self, r: &mut Reader<'_>, w: &mut Writer) -> Result<bool> {
        if !r.bool()? {
            self.empty(w);
            return Ok(true);
        }
        let mapped = r.varint()?;
        let count = r.i8()?;
        let mut tag = r.nbt()?;
        let map = &self.profile.items;
        let special = if self.p < 393 {
            variants::enchantments(&mut tag, false);
            variants::original(self.p, mapped, &mut tag)?
        } else {
            None
        };
        let (id, mut damage) = if let Some(value) = special {
            value
        } else {
            let Some(index) = (0..map.1 as i32).find(|&id| map.get(id) == Some(mapped)) else {
                return Ok(false);
            };
            if self.p < 393 {
                (index / 16, (index % 16) as i16)
            } else {
                (index, 0)
            }
        };
        if self.p < 404 {
            w.i16(id as i16);
        } else {
            w.bool(true);
            w.varint(id);
        }
        w.i8(count);
        if self.p < 393 {
            if let Tag::Compound(data) = &mut tag
                && (wearable(id) || id == 358)
            {
                let key = if id == 358 { "map" } else { "Damage" };
                if let Some(Tag::Int(v)) = data.remove(&key.into()) {
                    damage = v as i16;
                }
            }
            if matches!(&tag,Tag::Compound(data) if data.is_empty()) {
                tag = Tag::End;
            }
            w.i16(damage);
        }
        write_named(self.p, w, tag)?;
        Ok(true)
    }
    pub(super) fn held_stack(&self, w: &mut Writer) -> Result<()> {
        if let Some(raw) = self.inventory.slots.get(&(0, 36 + self.inventory.held)) {
            w.bytes(raw);
        } else {
            self.empty(w);
        }
        Ok(())
    }

    fn read_container_slot(
        &mut self,
        r: &mut Reader<'_>,
        w: &mut Writer,
        id: u8,
        slot: i16,
    ) -> Result<()> {
        let start = r.position();
        self.slot(r, w)?;
        if self.p < 755 {
            self.inventory.remember(id, slot, r.since(start))?;
        }
        Ok(())
    }

    pub(super) fn receive_inventory(&mut self, name: &str, r: &mut Reader<'_>) -> Result<Packets> {
        let mut w = Writer::new();
        let p = self.p;
        match name {
            "held_item_slot" => {
                let slot = r.u8()?;
                if slot >= 9 {
                    return Ok(vec![]);
                }
                self.inventory.held = i16::from(slot);
                w.u8(slot);
            }
            "window_items" | "set_slot" => {
                let id = r.u8()?;
                w.u8(id);
                w.varint(if p >= 756 { r.varint()? } else { 0 });
                if name == "set_slot" {
                    let slot = r.i16()?;
                    w.i16(slot);
                    self.read_container_slot(r, &mut w, id, slot)?;
                } else {
                    let n = if p >= 756 {
                        r.count(4096)?
                    } else {
                        usize::from(r.u16()?)
                    };
                    if n > 4096 {
                        return Err(fail("too many container slots"));
                    }
                    if id != 0 && self.inventory.active == id && n >= 36 {
                        self.inventory.player_start = Some((n - 36) as i16);
                    }
                    let no_offhand = p < 107 && id == 0 && n == 45;
                    w.varint((n + usize::from(no_offhand)) as i32);
                    for i in 0..n {
                        self.read_container_slot(r, &mut w, id, i as i16)?;
                    }
                    if no_offhand {
                        w.bool(false);
                    }
                    if p >= 756 {
                        self.slot(r, &mut w)?;
                    } else {
                        w.bool(false);
                    }
                }
                if r.remaining() != 0 {
                    return Err(fail("trailing inventory bytes"));
                }
            }
            "open_window" => {
                let id = if p >= 477 {
                    r.varint()?
                } else {
                    i32::from(r.u8()?)
                };
                self.inventory
                    .select(u8::try_from(id).map_err(|_| fail("invalid container id"))?);
                if p >= 477 {
                    let mut menu = r.varint()?;
                    if p < 735 && menu >= 20 {
                        menu += 1;
                    }
                    w.varint(id);
                    w.varint(menu);
                    w.string(&r.string(262144)?);
                } else {
                    let key = if p < 47 {
                        [
                            "chest",
                            "crafting_table",
                            "furnace",
                            "dispenser",
                            "enchanting_table",
                            "brewing_stand",
                            "villager",
                            "beacon",
                            "anvil",
                            "hopper",
                            "dropper",
                            "EntityHorse",
                        ]
                        .get(usize::from(r.u8()?))
                        .copied()
                        .unwrap_or("")
                        .to_string()
                    } else {
                        r.string(128)?.trim_start_matches("minecraft:").to_string()
                    };
                    let title = r.string(262144)?;
                    let slots = r.u8()?;
                    let title = if p < 47 {
                        let literal = r.bool()?;
                        if literal {
                            serde_json::json!({"text":title})
                        } else {
                            serde_json::json!({"translate":title})
                        }
                        .to_string()
                    } else {
                        title
                    };
                    let menu = match key.as_str() {
                        "EntityHorse" => {
                            w.u8(id as u8);
                            w.varint(i32::from(slots));
                            w.i32(r.i32()?);
                            return Ok(one("open_horse_window", w));
                        }
                        "chest" | "container" => (i32::from(slots) / 9 - 1).clamp(0, 5),
                        "dispenser" | "dropper" => 6,
                        "anvil" => 7,
                        "beacon" => 8,
                        "brewing_stand" => 10,
                        "crafting_table" => 11,
                        "enchanting_table" => 12,
                        "furnace" => 13,
                        "hopper" => 15,
                        "villager" => 18,
                        "shulker_box" => 19,
                        _ => return Err(fail("unsupported legacy menu")),
                    };
                    w.varint(id);
                    w.varint(menu);
                    w.string(&title);
                }
            }
            "transaction" => {
                let window = r.u8()?;
                let action = r.i16()?;
                if !r.bool()? {
                    w.u8(window);
                    w.i16(action);
                    w.bool(true);
                    self.reply("transaction", &w.data)?;
                }
                return Ok(vec![]);
            }
            "trade_list" => {
                w.varint(r.varint()?);
                let n = if p >= 760 {
                    r.count(1024)?
                } else {
                    usize::from(r.u8()?)
                };
                w.varint(n as i32);
                for _ in 0..n {
                    self.slot(r, &mut w)?;
                    self.slot(r, &mut w)?;
                    if p >= 759 || r.bool()? {
                        self.slot(r, &mut w)?;
                    } else {
                        w.bool(false);
                    }
                    w.bytes(r.bytes(21)?);
                    w.i32(if p >= 498 { r.i32()? } else { 0 });
                }
                w.varint(r.varint()?);
                w.varint(r.varint()?);
                w.bool(r.bool()?);
                w.bool(p >= 490 && r.bool()?);
            }
            "set_cooldown" => {
                let id = r.varint()?;
                let Some(item) =
                    self.profile
                        .items
                        .get(if p <= 340 { id.saturating_mul(16) } else { id })
                else {
                    return Ok(vec![]);
                };
                w.varint(item);
                w.varint(r.varint()?);
            }
            "close_window" => {
                self.inventory.select(0);
                w.u8(r.u8()?);
            }
            _ => w.bytes(r.rest()),
        }
        Ok(one(name, w))
    }

    pub(super) fn send_inventory(
        &mut self,
        name: &str,
        r: &mut Reader<'_>,
    ) -> Result<Option<Vec<u8>>> {
        let Some(id) = number(self.profile.outgoing, name) else {
            return Ok(None);
        };
        let mut w = Writer::new();
        match name {
            "held_item_slot" => {
                let slot = r.i16()?;
                if !(0..9).contains(&slot) {
                    return Ok(None);
                }
                self.inventory.held = slot;
                w.i16(slot);
            }
            "window_click" => {
                let window = r.u8()?;
                let state = r.varint()?;
                let slot = r.i16()?;
                let button = r.i8()?;
                let mode = r.varint()?;
                if self.p < 107 && mode == 2 && button == 40 {
                    return Ok(None);
                }
                w.u8(window);
                if self.p >= 756 {
                    w.varint(state);
                }
                w.i16(slot);
                w.i8(button);
                if self.p < 755 {
                    self.inventory.action = self.inventory.action.wrapping_add(1);
                    w.i16(self.inventory.action);
                    w.u8(mode as u8);
                    if matches!(mode, 0 | 1)
                        && let Some(value) = self.inventory.slots.get(&(window, slot))
                    {
                        w.bytes(value);
                    } else {
                        self.empty(&mut w);
                    }
                } else {
                    w.varint(mode);
                    let n = r.count(4096)?;
                    w.varint(n as i32);
                    for _ in 0..n {
                        w.i16(r.i16()?);
                        if !self.write_slot(r, &mut w)? {
                            return Ok(None);
                        }
                    }
                    if !self.write_slot(r, &mut w)? {
                        return Ok(None);
                    }
                }
            }
            "set_creative_slot" => {
                let slot = r.i16()?;
                if self.p < 107 && slot == 45 {
                    return Ok(None);
                }
                w.i16(slot);
                let at = w.data.len();
                if !self.write_slot(r, &mut w)? {
                    return Ok(None);
                }
                self.inventory.remember(0, slot, &w.data[at..])?;
            }
            "close_window" => {
                self.inventory.select(0);
                w.bytes(r.rest());
            }
            _ => return Ok(None),
        }
        Ok(Some(body(id, &w.data)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::v1_20_2_ids::OLD_ITEM_NAMES;
    use super::*;

    fn slot(p: i32, id: i16, meta: i16, tag: Tag, expect: &str) -> Tag {
        let b = Bridge::new(p).unwrap();
        let mut raw = Writer::new();
        raw.i16(id);
        raw.i8(1);
        raw.i16(meta);
        write_named(p, &mut raw, tag).unwrap();
        let mut normalized = Writer::new();
        b.slot(&mut Reader::new(&raw.data), &mut normalized)
            .unwrap();
        let mut r = Reader::new(&normalized.data);
        assert!(r.bool().unwrap());
        assert_eq!(OLD_ITEM_NAMES[r.varint().unwrap() as usize], expect);
        assert_eq!(r.i8().unwrap(), 1);
        let source = r.nbt().unwrap();
        let mut wire = Writer::new();
        assert!(
            b.write_slot(&mut Reader::new(&normalized.data), &mut wire)
                .unwrap()
        );
        let mut r = Reader::new(&wire.data);
        assert_eq!(r.i16().unwrap(), id);
        assert_eq!(r.i8().unwrap(), 1);
        assert_eq!(r.i16().unwrap(), meta);
        assert_eq!(
            named(p, &mut r).unwrap(),
            named(p, &mut Reader::new(&raw.data[5..])).unwrap()
        );
        source
    }

    #[test]
    fn variants_and_sword_enchantments_round_trip() {
        for p in [4, 5, 47] {
            slot(p, 383, 54, Tag::End, "minecraft:zombie_spawn_egg");
            slot(p, 383, 57, Tag::End, "minecraft:zombified_piglin_spawn_egg");
            slot(p, 373, 16421, Tag::End, "minecraft:splash_potion");
            let ench = Tag::compound([("id", Tag::Short(16)), ("lvl", Tag::Short(2))]);
            let tag = slot(
                p,
                268,
                48,
                Tag::compound([("ench", Tag::List(vec![ench]))]),
                "minecraft:wooden_sword",
            );
            assert_eq!(tag.get("Damage"), Some(&Tag::Int(48)));
            let Some(Tag::List(values)) = tag.get("Enchantments") else {
                panic!("no enchants")
            };
            assert_eq!(
                values[0].get("id"),
                Some(&Tag::String("minecraft:sharpness".into()))
            );
        }
        for (p, id) in [(107, "Zombie"), (340, "minecraft:zombie")] {
            let entity = Tag::compound([("id", Tag::String(id.into()))]);
            slot(
                p,
                383,
                0,
                Tag::compound([("EntityTag", entity)]),
                "minecraft:zombie_spawn_egg",
            );
        }
    }

    #[test]
    fn shift_click_updates_the_zero_window_held_stack() {
        let mut b = Bridge::new(47).unwrap();
        b.inventory.select(6);
        b.inventory.player_start = Some(27);
        let stack = [1, 12, 1, 0, 3, 0];
        b.inventory.remember(6, 54, &stack).unwrap();
        b.inventory.select(0);
        let mut w = Writer::new();
        b.held_stack(&mut w).unwrap();
        assert_eq!(w.data, stack);
        assert_eq!(b.inventory.retained, stack.len());
    }

    #[test]
    fn old_chest_events_have_a_real_block_id() {
        for p in [4, 5, 47, 107, 340] {
            for id in [50, 54, 61, 62, 65, 68, 75, 76, 90, 130, 146] {
                assert!(
                    profile(p).unwrap().blocks.get(id).is_some_and(|v| v != 0),
                    "{p}/{id}"
                );
            }
        }
    }
}
