//! Entity data changed both serializer numbers and inheritance offsets.
//! Indices here refer to the intermediate 1.20.2 entity classes.
use super::super::v1_20_2_ids::ENTITY_TYPE_NAMES;
use super::*;

fn ty(p: i32, wire: i32) -> i32 {
    if p >= 762 {
        return wire;
    }
    let mut n = wire;
    if p < 393 && n >= 5 {
        n += 1;
    } // optional component
    if p < 761 && n >= 2 {
        n += 1;
    } // long
    if n >= 14 {
        n += 1;
    } // distinct non-optional block state
    n
}
fn index(p: i32, kind: &str, i: u8) -> Option<u8> {
    if p >= 755 || i < 5 {
        return Some(i);
    }
    let i = i.checked_add(u8::from(p < 210))?;
    let i = if p < 477 && i >= 6 {
        i.checked_add(1)?
    } else {
        i
    };
    let i = if i >= 7 { i.checked_add(1)? } else { i };
    let living = !matches!(
        kind,
        "item"
            | "falling_block"
            | "item_frame"
            | "painting"
            | "leash_knot"
            | "end_crystal"
            | "boat"
            | "fishing_bobber"
            | "firework_rocket"
            | "arrow"
            | "trident"
            | "tnt"
            | "potion"
            | "area_effect_cloud"
            | "snowball"
    ) && !kind.ends_with("minecart");
    if !living {
        return Some(i);
    }
    let i = if p < 573 && i >= 13 {
        i.checked_add(1)?
    } else {
        i
    };
    if p < 477 && i >= 14 {
        i.checked_add(1)
    } else {
        Some(i)
    }
}

impl Bridge {
    pub(super) fn metadata(&self, id: i32, r: &mut Reader<'_>) -> Result<Packets> {
        let p = self.p;
        let mut w = Writer::new();
        w.varint(id);
        let name = if id == self.player {
            "player"
        } else {
            self.actors
                .kinds
                .get(&id)
                .and_then(|&n| ENTITY_TYPE_NAMES.get(n as usize))
                .and_then(|s| s.strip_prefix("minecraft:"))
                .unwrap_or("")
        };
        let mut died = false;
        for _ in 0..256 {
            let key = r.u8()?;
            if key == if p < 107 { 127 } else { 255 } {
                break;
            }
            if p < 107 && id == self.player && key == 0x66 {
                // 1.7/1.8 can report local death only through watched health.
                // There need not be a SetHealth or a combat event at zero.
                let health = r.f32()?;
                died = health <= 0.0;
                w.u8(9);
                w.varint(3);
                w.f32(health);
                continue;
            }
            if p < 107 {
                self.early_field(name, key, r, &mut w)?;
                continue;
            }
            let serializer = ty(p, r.varint()?);
            let mut data = Writer::new();
            let mut dest = serializer;
            match serializer {
                0 | 8 => data.u8(r.u8()?),
                1 | 12 | 19 | 20 | 21 | 22 | 24 | 25 => data.varint(r.varint()?),
                2 => data.varlong(r.varlong()?),
                3 => data.f32(r.f32()?),
                4 if p < 393 && key == 2 => {
                    let s = r.string(32767)?;
                    dest = 6;
                    data.bool(!s.is_empty());
                    if !s.is_empty() {
                        data.string(&serde_json::json!({"text":s}).to_string());
                    }
                }
                4 | 5 => data.string(&r.string(262144)?),
                6 => {
                    let show = r.bool()?;
                    data.bool(show);
                    if show {
                        data.string(&r.string(262144)?);
                    }
                }
                7 => self.slot(r, &mut data)?,
                9 | 26 => data.bytes(r.bytes(12)?),
                10 => data.i64(crate::buf::pack_block_pos(play::read_pos(p, r)?)),
                11 | 23 => {
                    let some = r.bool()?;
                    data.bool(some);
                    if some {
                        if serializer == 23 {
                            data.string(&r.string(32767)?);
                        }
                        data.i64(crate::buf::pack_block_pos(play::read_pos(p, r)?));
                    }
                }
                13 => {
                    let some = r.bool()?;
                    data.bool(some);
                    if some {
                        data.uuid(r.uuid()?);
                    }
                }
                14 | 15 => {
                    let value = r.varint()?;
                    data.varint(if value == 0 { 0 } else { self.state(value)? });
                }
                16 => data.nbt(&r.named_nbt()?),
                17 => {
                    if !self.particle(r, &mut data)? {
                        break;
                    }
                }
                18 => {
                    for _ in 0..3 {
                        data.varint(r.varint()?);
                    }
                }
                27 => data.bytes(r.bytes(16)?),
                _ => break, // A new serializer cannot be skipped field by field.
            }
            if let Some(i) = index(p, name, key) {
                w.u8(i);
                w.varint(dest);
                w.bytes(&data.data);
            }
        }
        w.u8(255);
        let mut packets = one("entity_metadata", w);
        if died {
            let mut update = Writer::new();
            update.f32(0.0);
            update.varint(0);
            update.f32(0.0);
            packets.push(packet("update_health", update.data));
        }
        Ok(packets)
    }

    fn early_field(&self, kind: &str, key: u8, r: &mut Reader<'_>, w: &mut Writer) -> Result<()> {
        let i = key & 31;
        let ser = key >> 5;
        let mut value = Writer::new();
        let mut dest = match ser {
            0 => {
                value.u8(r.u8()?);
                0
            }
            1 => {
                value.varint(i32::from(r.i16()?));
                1
            }
            2 => {
                value.varint(r.i32()?);
                1
            }
            3 => {
                value.f32(r.f32()?);
                3
            }
            4 => {
                let s = r.string(32767)?;
                value.bool(!s.is_empty());
                if !s.is_empty() {
                    value.string(&serde_json::json!({"text":s}).to_string());
                }
                6
            }
            5 => {
                self.slot(r, &mut value)?;
                7
            }
            6 => {
                value.i64(crate::buf::pack_block_pos([r.i32()?, r.i32()?, r.i32()?]));
                10
            }
            _ => {
                value.bytes(r.bytes(12)?);
                9
            }
        };
        let target = match (kind, i, ser) {
            (_, 0, 0) => 0,
            (_, 1, 1) => 1,
            (_, 2, 4) => 2,
            (_, 3, 0) => 3,
            (_, 4, 0) => 4,
            ("item", 10, 5)
            | ("item_frame", 8, 5)
            | ("potion", 8, 5)
            | ("firework_rocket", 8, 5) => 8,
            ("item_frame", 9, 0) => {
                dest = 1;
                9
            }
            ("player", 10, 0) => 17,
            ("player", 17, 3) => 15,
            ("player", 18, 2) => 16,
            ("armor_stand", 10, 0) => 15,
            ("armor_stand", 11..=16, 7) => i + 5,
            ("pig", 16, 0) => 17,
            ("sheep", 16, 0) => 17,
            (
                "zombie" | "villager" | "pig" | "chicken" | "sheep" | "cow" | "horse" | "wolf",
                12,
                0,
            ) => 16,
            (_, 6, 3) => 9,
            (_, 7, 2) => 10,
            (_, 8, 0) => 11,
            (_, 9, 0) => {
                dest = 1;
                12
            }
            _ => return Ok(()),
        };
        if matches!(target, 3 | 4 | 11)
            || (target == 16 && ser == 0)
            || (kind == "pig" && target == 17)
        {
            dest = 8;
            value.data[0] = u8::from(value.data[0] != 0);
        }
        w.u8(target);
        w.varint(dest);
        w.bytes(&value.data);
        Ok(())
    }
}
