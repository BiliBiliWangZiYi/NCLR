//! Translate the separate object, living-entity and player spawns to the
//! unified spawn packet. Keep the old kind for subsequent metadata updates.
use super::super::v1_20_2_ids::{ATTRIBUTE_NAMES, ENTITY_TYPE_NAMES};
use super::*;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Actors {
    pub(super) kinds: HashMap<i32, i32>,
    players: HashMap<String, u128>,
    // 1.17–1.19.3 can remove just the local player in a position packet.
    // Keep only that vehicle, so rebuilding its seats preserves the other riders.
    ride: Option<(i32, Vec<i32>)>,
}

fn synthetic_uuid(id: i32) -> u128 {
    0x6e636c72000040008000000000000000u128 | id as u32 as u128
}

pub(super) fn sleeping(id: i32, pos: Option<[i32; 3]>) -> Packet {
    let mut w = Writer::new();
    w.varint(id);
    w.u8(6);
    w.varint(20);
    w.varint(if pos.is_some() { 2 } else { 0 });
    w.u8(14);
    w.varint(11);
    w.bool(pos.is_some());
    if let Some(pos) = pos {
        w.i64(crate::buf::pack_block_pos(pos));
    }
    w.u8(255);
    packet("entity_metadata", w.data)
}

fn kind(name: &str) -> i32 {
    ENTITY_TYPE_NAMES
        .iter()
        .position(|s| s.strip_prefix("minecraft:") == Some(name))
        .expect("unknown vanilla 764 entity") as i32
}

fn entity_id(p: i32, r: &mut Reader<'_>) -> Result<i32> {
    if p < 47 { r.i32() } else { r.varint() }
}
fn coords(p: i32, r: &mut Reader<'_>, w: &mut Writer) -> Result<()> {
    for _ in 0..3 {
        w.f64(if p < 107 {
            f64::from(r.i32()?) / 32.
        } else {
            r.f64()?
        });
    }
    Ok(())
}
fn display(r: &mut Reader<'_>, w: &mut Writer) -> Result<()> {
    let has = r.bool()?;
    w.bool(has);
    if has {
        w.string(&r.string(262144)?);
    }
    Ok(())
}

impl Bridge {
    pub(super) fn track_ride(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let vehicle = r.varint()?;
        let count = r.count(65536)?;
        let riders = (0..count).map(|_| r.varint()).collect::<Result<Vec<_>>>()?;
        if r.remaining() != 0 {
            return Err(fail("trailing passenger data"));
        }
        if riders.contains(&self.player) {
            self.actors.ride = Some((vehicle, riders));
        } else if let Some((current, seats)) = &mut self.actors.ride {
            if vehicle == *current {
                self.actors.ride = None;
            } else if !riders.is_empty() && seats.len() > 1 {
                // A rider may change vehicles before the old list is refreshed.
                let moved: std::collections::HashSet<_> = riders.into_iter().collect();
                seats.retain(|id| !moved.contains(id));
            }
        }
        Ok(())
    }

    pub(super) fn dismount_player(&mut self) -> Option<Packet> {
        let (vehicle, mut seats) = self.actors.ride.take()?;
        seats.retain(|&id| id != self.player);
        let mut w = Writer::new();
        w.varint(vehicle);
        w.varint(seats.len() as i32);
        for id in seats {
            w.varint(id);
        }
        Some(packet("set_passengers", w.data))
    }

    fn player_info(&mut self, r: &mut Reader<'_>) -> Result<Packets> {
        let mut w = Writer::new();
        if self.p >= 761 {
            w.bytes(r.rest());
        } else if self.p < 47 {
            let name = r.string(64)?;
            let online = r.bool()?;
            let ping = i32::from(r.i16()?).max(0);
            let uuid = self
                .actors
                .players
                .get(&name)
                .copied()
                .unwrap_or_else(|| crate::crypto::offline_uuid(&name));
            if !online {
                self.actors.players.remove(&name);
                w.varint(1);
                w.uuid(uuid);
                return Ok(one("player_remove", w));
            }
            w.u8(1 | 8 | 16);
            w.varint(1);
            w.uuid(uuid);
            w.string(&name);
            w.varint(0);
            w.bool(true);
            w.varint(ping);
        } else {
            let action = r.varint()?;
            let mask = match action {
                0 => 1 | 4 | 8 | 16 | 32,
                1 => 4,
                2 => 16,
                3 => 32,
                4 => 0,
                _ => return Err(fail("bad player info update")),
            };
            let n = r.count(4096)?;
            if mask != 0 {
                w.u8(mask);
            }
            w.varint(n as i32);
            for _ in 0..n {
                w.uuid(r.uuid()?);
                if action == 0 {
                    w.string(&r.string(16)?);
                    let props = r.count(256)?;
                    w.varint(props as i32);
                    for _ in 0..props {
                        w.string(&r.string(32767)?);
                        w.string(&r.string(32767)?);
                        display(r, &mut w)?;
                    }
                }
                if mask & 4 != 0 {
                    w.varint(r.varint()?);
                }
                if mask & 8 != 0 {
                    w.bool(true);
                }
                if mask & 16 != 0 {
                    w.varint(r.varint()?);
                }
                if mask & 32 != 0 {
                    display(r, &mut w)?;
                }
                if action == 0 && self.p >= 759 && r.bool()? {
                    r.i64()?;
                    r.byte_array(16384)?;
                    r.byte_array(16384)?;
                }
            }
            if mask == 0 {
                return Ok(one("player_remove", w));
            }
        }
        Ok(one("player_info", w))
    }

    fn track_type(&mut self, id: i32, ty: i32) -> Result<()> {
        if self.actors.kinds.len() >= 65536 && !self.actors.kinds.contains_key(&id) {
            return Err(fail("too many active entities"));
        }
        self.actors.kinds.insert(id, ty);
        Ok(())
    }

    fn hanging_or_weather(&mut self, name: &str, r: &mut Reader<'_>) -> Result<Packets> {
        use super::super::v1_20_2_ids::PAINTING_VARIANT_NAMES;
        let p = self.p;
        let id = r.varint()?;
        let mut w = Writer::new();
        w.varint(id);
        let painting = name == "spawn_entity_painting";
        let uuid = if painting && p >= 107 {
            r.uuid()?
        } else {
            synthetic_uuid(id)
        };
        w.uuid(uuid);
        let ty = kind(if painting {
            "painting"
        } else {
            "lightning_bolt"
        });
        w.varint(ty);
        let (data, variant) = if painting {
            let variant = if p < 393 {
                let name = r.string(128)?;
                let name = name.strip_prefix("minecraft:").unwrap_or(&name);
                PAINTING_VARIANT_NAMES
                    .iter()
                    .position(|k| {
                        k.trim_start_matches("minecraft:")
                            .bytes()
                            .filter(|&c| c != b'_')
                            .eq(name
                                .bytes()
                                .filter(|&c| c != b'_')
                                .map(|c| c.to_ascii_lowercase()))
                    })
                    .unwrap_or_default() as i32
            } else {
                // 1.19 inserted the four elemental variants before donkey_kong.
                match r.varint()? {
                    25 => 29,
                    n @ 0..=24 => n,
                    _ => 0,
                }
            };
            let pos = if p < 47 {
                [r.i32()?, r.i32()?, r.i32()?]
            } else {
                play::read_pos(p, r)?
            };
            for v in pos {
                w.f64(f64::from(v));
            }
            let horizontal = if p < 47 { r.i32()? } else { i32::from(r.u8()?) };
            // South, west, north, east -> Direction's six-axis id.
            let direction = [3, 4, 2, 5]
                .get(horizontal as usize)
                .copied()
                .ok_or_else(|| fail("invalid painting face"))?;
            (direction, Some(variant))
        } else {
            if r.u8()? != 1 {
                return Ok(vec![]);
            }
            coords(p, r, &mut w)?;
            (0, None)
        };
        w.bytes(&[0; 3]);
        w.varint(data);
        w.bytes(&[0; 6]);
        self.track_type(id, ty)?;
        let mut out = one("spawn_entity", w);
        if let Some(variant) = variant {
            let mut meta = Writer::new();
            meta.varint(id);
            meta.u8(8);
            meta.varint(24);
            meta.varint(variant);
            meta.u8(255);
            out.push(packet("entity_metadata", meta.data));
        }
        Ok(out)
    }

    pub(super) fn bed_update(&self, r: &mut Reader<'_>) -> Result<Packets> {
        let id = entity_id(self.p, r)?;
        let pos = if self.p < 47 {
            [r.i32()?, i32::from(r.u8()?), r.i32()?]
        } else {
            play::read_pos(self.p, r)?
        };
        Ok(vec![sleeping(id, Some(pos))])
    }

    fn spawn(&mut self, name: &str, r: &mut Reader<'_>) -> Result<Packets> {
        let p = self.p;
        let id = r.varint()?;
        let mut w = Writer::new();
        w.varint(id);
        if name == "spawn_entity_experience_orb" {
            coords(p, r, &mut w)?;
            w.i16(r.i16()?);
            return Ok(one(name, w));
        }
        let player = name == "named_entity_spawn";
        let mob = name == "spawn_entity_living";
        let mut out = vec![];
        let uuid = if player && p < 47 {
            let uuid = r.string(36)?.replace('-', "");
            let uuid = u128::from_str_radix(&uuid, 16).map_err(|_| fail("invalid player UUID"))?;
            let name = r.string(16)?;
            if self.actors.players.len() < 4096 {
                self.actors.players.insert(name.clone(), uuid);
            }
            let mut info = Writer::new();
            info.u8(1 | 8);
            info.varint(1);
            info.uuid(uuid);
            info.string(&name);
            let n = if p == 4 { 0 } else { r.count(256)? };
            info.varint(n as i32);
            for _ in 0..n {
                info.string(&r.string(32767)?);
                info.string(&r.string(32767)?);
                info.bool(true);
                info.string(&r.string(32767)?);
            }
            info.bool(true);
            out.push(packet("player_info", info.data));
            uuid
        } else if p >= 107 || player {
            r.uuid()?
        } else {
            synthetic_uuid(id)
        };
        let raw = if player {
            0
        } else if (mob && p >= 315) || p >= 477 {
            r.varint()?
        } else {
            i32::from(r.u8()?)
        };
        let mut ty = if player {
            kind("player")
        } else if !mob && p < 477 {
            let Some(ty) = tables::OBJECTS.get(raw) else {
                return Ok(out);
            };
            ty
        } else {
            let Some(ty) = self.profile.entities.get(raw) else {
                return Ok(out);
            };
            ty
        };
        let mut pos = Writer::new();
        coords(p, r, &mut pos)?;
        let (yaw, pitch) = if player || mob {
            (r.i8()?, r.i8()?)
        } else {
            let pitch = r.i8()?;
            (r.i8()?, pitch)
        };
        let head = if mob || p >= 759 && !player {
            r.i8()?
        } else {
            yaw
        };
        let mut data = if mob || player {
            0
        } else if p >= 759 {
            r.varint()?
        } else {
            r.i32()?
        };
        if p < 477 && !mob && !player && raw == 10 {
            ty = kind(match data {
                1 => "chest_minecart",
                2 => "furnace_minecart",
                3 => "tnt_minecart",
                4 => "spawner_minecart",
                5 => "hopper_minecart",
                6 => "command_block_minecart",
                _ => "minecart",
            });
            data = 0;
        }
        if ty == kind("falling_block") {
            let block = if p < 393 {
                ((data & 4095) << 4) | ((data >> 12) & 15)
            } else {
                data
            };
            data = self.state(block)?;
        }
        w.uuid(uuid);
        w.varint(ty);
        w.bytes(&pos.data);
        w.i8(pitch);
        w.i8(yaw);
        w.i8(head);
        w.varint(data);
        if !player && (mob || p >= 107 || r.remaining() >= 6) {
            w.bytes(r.bytes(6)?);
        } else {
            w.bytes(&[0; 6]);
        }
        if player && p < 107 {
            r.i16()?;
        }
        self.track_type(id, ty)?;
        out.push(packet("spawn_entity", w.data));
        if (player || mob) && p < 573 && r.remaining() > 0 {
            out.extend(self.metadata(id, r)?);
        }
        Ok(out)
    }

    fn attributes(&self, r: &mut Reader<'_>) -> Result<Packets> {
        let p = self.p;
        let mut w = Writer::new();
        w.varint(entity_id(p, r)?);
        let n = if p >= 755 {
            r.count(1024)?
        } else {
            r.i32()? as usize
        };
        if n > 1024 {
            return Err(fail("too many attributes"));
        }
        let mut kept = 0;
        let mut entries = Writer::new();
        for _ in 0..n {
            let k = r.string(32767)?;
            let key = k
                .trim_start_matches("minecraft:")
                .replace('_', "")
                .to_ascii_lowercase();
            let key = if key == "zombie.spawnreinforcements" {
                "zombie.spawnreinforcements"
            } else {
                &key
            };
            let key = ATTRIBUTE_NAMES
                .iter()
                .find(|s| s[10..].replace('_', "") == key);
            let value = r.f64()?;
            let n = if p < 47 {
                usize::from(r.u16()?)
            } else {
                r.count(65536)?
            };
            let modifiers = r.bytes(n * 25)?;
            if let Some(key) = key {
                entries.string(key);
                entries.f64(value);
                entries.varint(n as i32);
                entries.bytes(modifiers);
                kept += 1;
            }
        }
        w.varint(kept);
        w.bytes(&entries.data);
        Ok(one("entity_update_attributes", w))
    }

    pub(super) fn receive_entity(&mut self, name: &str, r: &mut Reader<'_>) -> Result<Packets> {
        let p = self.p;
        let mut w = Writer::new();
        match name {
            "spawn_entity"
            | "spawn_entity_living"
            | "named_entity_spawn"
            | "spawn_entity_experience_orb" => return self.spawn(name, r),
            "spawn_entity_painting" | "spawn_entity_weather" => {
                return self.hanging_or_weather(name, r);
            }
            "entity_metadata" => return self.metadata(entity_id(p, r)?, r),
            "player_info" => return self.player_info(r),
            "update_attributes" | "entity_update_attributes" => return self.attributes(r),
            "entity_destroy" | "destroy_entity" => {
                let n = if p == 755 {
                    1
                } else if p < 47 {
                    usize::from(r.u8()?)
                } else {
                    r.count(65536)?
                };
                w.varint(n as i32);
                let mut removed = std::collections::HashSet::new();
                for _ in 0..n {
                    let id = entity_id(p, r)?;
                    self.actors.kinds.remove(&id);
                    if self.actors.ride.is_some() {
                        removed.insert(id);
                    }
                    w.varint(id);
                }
                if let Some((vehicle, seats)) = &mut self.actors.ride {
                    if removed.contains(vehicle) || removed.contains(&self.player) {
                        self.actors.ride = None;
                    } else {
                        seats.retain(|id| !removed.contains(id));
                    }
                }
                return Ok(one("entity_destroy", w));
            }
            "entity_velocity" | "entity_head_rotation" => {
                w.varint(entity_id(p, r)?);
                w.bytes(r.rest());
            }
            "entity_teleport" | "rel_entity_move" | "entity_move_look" | "entity_look" => {
                w.varint(entity_id(p, r)?);
                if name == "entity_teleport" {
                    coords(p, r, &mut w)?;
                } else if name != "entity_look" {
                    for _ in 0..3 {
                        w.i16(if p < 107 {
                            i16::from(r.i8()?) * 128
                        } else {
                            r.i16()?
                        });
                    }
                }
                if name != "rel_entity_move" {
                    w.bytes(r.bytes(2)?);
                }
                w.bool(p >= 47 && r.bool()?);
            }
            "collect" => {
                w.varint(entity_id(p, r)?);
                w.varint(entity_id(p, r)?);
                w.varint(if p >= 315 { r.varint()? } else { 1 });
            }
            "entity_equipment" => {
                w.varint(entity_id(p, r)?);
                for _ in 0..32 {
                    let slot = if p < 107 {
                        match r.i16()? {
                            0 => 0,
                            n @ 1..=4 => (n + 1) as u8,
                            _ => return Err(fail("invalid equipment slot")),
                        }
                    } else if p < 735 {
                        r.varint()? as u8
                    } else {
                        r.u8()?
                    };
                    w.u8(slot);
                    self.slot(r, &mut w)?;
                    if slot & 128 == 0 {
                        break;
                    }
                }
                if r.remaining() > 0 {
                    return Err(fail("invalid equipment list"));
                }
            }
            "entity_effect" | "remove_entity_effect" => {
                w.varint(entity_id(p, r)?);
                let id = if p < 758 {
                    i32::from(r.u8()?)
                } else {
                    r.varint()?
                };
                let Some(mapped) = self.profile.effects.get(id) else {
                    return Ok(vec![]);
                };
                w.varint(mapped);
                if name == "entity_effect" {
                    w.i8(r.i8()?);
                    w.varint(if p < 47 {
                        i32::from(r.i16()?)
                    } else {
                        r.varint()?
                    });
                    w.u8(if p < 47 { 2 } else { r.u8()? });
                    if p >= 759 && r.bool()? {
                        w.bool(true);
                        w.nbt(&r.named_nbt()?);
                    } else {
                        w.bool(false);
                    }
                }
            }
            _ => return Ok(vec![]),
        }
        Ok(one(name, w))
    }
}
