use super::super::v1_20_2_ids::SOUND_EVENT_NAMES;
use super::*;
use crate::buf::pack_block_pos;

fn text(s: &str) -> String {
    serde_json::json!({"text":s}).to_string()
}

impl Bridge {
    fn sound(&self, name: &str, r: &mut Reader<'_>) -> Result<Packets> {
        let p = self.p;
        let mut w = Writer::new();
        let entity = name == "entity_sound_effect";
        let raw = if name == "named_sound_effect" {
            0
        } else if p >= 761 {
            r.varint()?
        } else {
            r.varint()?.saturating_add(1)
        };
        if raw == 0 {
            let sound = r.string(32767)?;
            let sound = sound.strip_prefix("minecraft:").unwrap_or(&sound);
            let normalized = match sound {
                "random.click" => "ui.button.click",
                "random.pop" => "entity.item.pickup",
                "random.orb" => "entity.experience_orb.pickup",
                "random.levelup" => "entity.player.levelup",
                "random.explode" => "entity.generic.explode",
                "random.chestopen" => "block.chest.open",
                "random.chestclosed" => "block.chest.close",
                "random.bow" => "entity.arrow.shoot",
                "random.bowhit" => "entity.arrow.hit",
                "mob.pig.say" => "entity.pig.ambient",
                "mob.pig.death" => "entity.pig.death",
                "mob.zombie.say" => "entity.zombie.ambient",
                "mob.cow.say" => "entity.cow.ambient",
                "game.player.hurt" => "entity.player.hurt",
                "dig.stone" => "block.stone.break",
                "dig.grass" => "block.grass.break",
                "dig.wood" => "block.wood.break",
                "step.stone" => "block.stone.step",
                "step.grass" => "block.grass.step",
                s => s,
            };
            w.varint(0);
            if normalized.contains(':') {
                w.string(normalized);
            } else {
                w.string(&format!("minecraft:{normalized}"));
            }
            if p >= 761 && r.bool()? {
                w.bool(true);
                w.f32(r.f32()?);
            } else {
                w.bool(false);
            }
        } else {
            let Some(id) = self.profile.sounds.get(raw.saturating_sub(1)) else {
                return Ok(vec![]);
            };
            if id as usize >= SOUND_EVENT_NAMES.len() {
                return Ok(vec![]);
            }
            w.varint(id + 1);
        }
        let source = if p >= 107 { r.varint()? } else { 0 };
        w.varint(if p < 210 && source >= 6 {
            source.saturating_add(1)
        } else {
            source
        });
        if entity {
            w.varint(r.varint()?);
        } else {
            w.bytes(r.bytes(12)?);
        }
        w.f32(r.f32()?);
        w.f32(if p < 210 {
            f32::from(r.u8()?) / 63.
        } else {
            r.f32()?
        });
        w.i64(if p >= 759 { r.i64()? } else { 0 });
        Ok(one(
            if entity {
                "entity_sound_effect"
            } else {
                "sound_effect"
            },
            w,
        ))
    }

    fn particle_options(&self, id: i32, r: &mut Reader<'_>, w: &mut Writer) -> Result<bool> {
        match id {
            2 | 3 | 25 => {
                let value = r.varint()?;
                let state = if self.p < 393 {
                    ((value & 4095) << 4) | ((value >> 12) & 15)
                } else {
                    value
                };
                w.varint(self.state(state)?);
            }
            14 if self.p >= 393 => w.bytes(r.bytes(16)?),
            15 => w.bytes(r.bytes(28)?),
            31 => w.f32(r.f32()?),
            40 if self.p >= 393 => self.slot(r, w)?,
            40 => {
                let item = r.varint()?;
                let damage = r.varint()?;
                let Some(id) = self
                    .profile
                    .items
                    .get(item.saturating_mul(16).saturating_add(damage & 15))
                else {
                    return Ok(false);
                };
                w.bool(true);
                w.varint(id);
                w.i8(1);
                w.u8(0);
            }
            41 => {
                if self.p < 759 {
                    r.i64()?;
                }
                let source = r.string(128)?;
                w.string(&source);
                match source.as_str() {
                    "minecraft:block" | "block" => w.i64(r.i64()?),
                    "minecraft:entity" | "entity" => {
                        w.varint(r.varint()?);
                        w.f32(if self.p >= 759 { r.f32()? } else { 0. });
                    }
                    _ => return Ok(false),
                }
                w.varint(r.varint()?);
            }
            93 => w.varint(r.varint()?),
            _ => {}
        }
        Ok(true)
    }

    pub(super) fn particle(&self, r: &mut Reader<'_>, w: &mut Writer) -> Result<bool> {
        let Some(id) = self.profile.particles.get(r.varint()?) else {
            return Ok(false);
        };
        w.varint(id);
        self.particle_options(id, r, w)
    }

    fn world_particles(&self, r: &mut Reader<'_>) -> Result<Packets> {
        let mut w = Writer::new();
        let p = self.p;
        let id = if p < 47 {
            let n = r.string(128)?;
            let Some(index) = super::tables::EARLY_PARTICLES.iter().position(|&v| v == n) else {
                return Ok(vec![]);
            };
            index as i32
        } else if p < 759 {
            r.i32()?
        } else {
            r.varint()?
        };
        let Some(id) = self.profile.particles.get(id) else {
            return Ok(vec![]);
        };
        w.varint(id);
        w.bool(p >= 47 && r.bool()?);
        for _ in 0..3 {
            w.f64(if p < 573 {
                f64::from(r.f32()?)
            } else {
                r.f64()?
            });
        }
        let offsets = [r.f32()?, r.f32()?, r.f32()?];
        for f in offsets {
            w.f32(f);
        }
        w.f32(r.f32()?);
        w.i32(r.i32()?);
        if id == 14 && p < 393 {
            for v in offsets {
                w.f32(v);
            }
            w.f32(1.);
        } else if !self.particle_options(id, r, &mut w)? {
            return Ok(vec![]);
        }
        Ok(one("world_particles", w))
    }

    pub(super) fn tags(&self, r: &mut Reader<'_>) -> Result<Vec<u8>> {
        let p = self.p;
        let n = if p >= 755 {
            r.count(256)?
        } else if p >= 477 {
            4
        } else {
            3
        };
        let mut w = Writer::new();
        w.varint(n as i32);
        for i in 0..n {
            let registry = if p >= 755 {
                r.string(32767)?
            } else {
                [
                    "minecraft:block",
                    "minecraft:item",
                    "minecraft:fluid",
                    "minecraft:entity_type",
                ][i]
                    .to_string()
            };
            w.string(&registry);
            let ids = match registry.as_str() {
                "minecraft:block" => Some(&self.profile.blocks),
                "minecraft:item" => Some(&self.profile.items),
                "minecraft:entity_type" => Some(&self.profile.entities),
                _ => None,
            };
            let tags = r.count(65536)?;
            w.varint(tags as i32);
            for _ in 0..tags {
                w.string(&r.string(32767)?);
                let len = r.count(65536)?;
                let mut values = Vec::new();
                for _ in 0..len {
                    let raw = r.varint()?;
                    let mapped = if registry == "minecraft:worldgen/biome"
                        && !self.world.biome_ids.is_empty()
                    {
                        self.world
                            .biome_ids
                            .get(raw as usize)
                            .copied()
                            .filter(|&id| id >= 0)
                    } else {
                        ids.map_or(Some(raw), |m| m.get(raw))
                    };
                    if let Some(id) = mapped {
                        values.push(id);
                    }
                }
                w.varint(values.len() as i32);
                for v in values {
                    w.varint(v);
                }
            }
        }
        Ok(w.data)
    }

    fn old_chat(&mut self, r: &mut Reader<'_>) -> Result<Packets> {
        // These releases' chat proof cannot be verified by the 26.3 signature
        // codec. Preserve the filter, render the sender and never mark it signed.
        let (sender, content) = if self.p == 759 {
            let signed = r.string(262144)?;
            let message = if r.bool()? { r.string(262144)? } else { signed };
            r.varint()?;
            r.uuid()?;
            (r.string(262144)?, message)
        } else {
            if r.bool()? {
                r.byte_array(4096)?;
            }
            let sender_id = r.uuid()?;
            let signature = r.byte_array(4096)?;
            if let Some(ack) = self.chat.as_ref().unwrap().received(sender_id, &signature) {
                self.reply("message_acknowledgement", &ack)?;
            }
            let plain = r.string(256)?;
            let mut rich = if r.bool()? {
                r.string(262144)?
            } else {
                text(&plain)
            };
            r.i64()?;
            r.i64()?;
            let n = r.count(64)?;
            for _ in 0..n {
                r.uuid()?;
                r.byte_array(4096)?;
            }
            if r.bool()? {
                rich = r.string(262144)?;
            }
            match r.varint()? {
                0 => {}
                2 => {
                    let mask = r.long_array()?;
                    let chars = plain
                        .encode_utf16()
                        .enumerate()
                        .map(|(i, c)| {
                            if mask.get(i / 64).is_some_and(|v| v & (1 << (i % 64)) != 0) {
                                35
                            } else {
                                c
                            }
                        })
                        .collect::<Vec<_>>();
                    rich = text(&String::from_utf16_lossy(&chars));
                }
                _ => return Ok(vec![]),
            }
            r.varint()?;
            (r.string(262144)?, rich)
        };
        let mut w = Writer::new();
        w.string(&format!(
            r#"{{"translate":"chat.type.text","with":[{sender},{content}]}}"#
        ));
        w.bool(false);
        Ok(one("system_chat", w))
    }

    pub(super) fn auxiliary(&mut self, name: &str, r: &mut Reader<'_>) -> Result<Packets> {
        let p = self.p;
        let mut w = Writer::new();
        match name {
            "tags" => return Ok(vec![packet("tags", self.tags(r)?)]),
            "map" => return self.map_update(r),
            "statistics" => return self.statistics(r),
            "player_chat" if (759..761).contains(&p) => return self.old_chat(r),
            "sound_effect" | "entity_sound_effect" | "named_sound_effect" => {
                return self.sound(name, r);
            }
            "world_particles" => return self.world_particles(r),
            "declare_commands" => return self.commands(r),
            "world_border" => {
                let Some(name) = [
                    "world_border_size",
                    "world_border_lerp_size",
                    "world_border_center",
                    "initialize_world_border",
                    "world_border_warning_delay",
                    "world_border_warning_reach",
                ]
                .get(r.varint()? as usize) else {
                    return Ok(vec![]);
                };
                w.bytes(r.rest());
                return Ok(one(name, w));
            }
            "world_event" => {
                let event = r.i32()?;
                w.i32(event);
                let pos = if p < 47 {
                    [r.i32()?, i32::from(r.u8()?), r.i32()?]
                } else {
                    play::read_pos(p, r)?
                };
                w.i64(pack_block_pos(pos));
                let value = r.i32()?;
                w.i32(match event {
                    2001 => self.state(if p < 393 {
                        ((value & 4095) << 4) | ((value >> 12) & 15)
                    } else {
                        value
                    })?,
                    1010 if value != 0 => self
                        .profile
                        .items
                        .get(if p < 393 {
                            value.saturating_mul(16)
                        } else {
                            value
                        })
                        .unwrap_or(0),
                    _ => value,
                });
                w.bool(r.bool()?);
            }
            "explosion" => {
                for _ in 0..3 {
                    w.f64(if p < 761 {
                        f64::from(r.f32()?)
                    } else {
                        r.f64()?
                    });
                }
                w.f32(r.f32()?);
                let n = if p < 755 {
                    r.i32()? as usize
                } else {
                    r.count(1 << 20)?
                };
                if n > 1 << 20 {
                    return Err(fail("explosion record limit"));
                }
                w.varint(n as i32);
                w.bytes(r.bytes(n * 3 + 12)?);
            }
            "block_break_animation" => {
                w.varint(r.varint()?);
                let pos = if p < 47 {
                    [r.i32()?, r.i32()?, r.i32()?]
                } else {
                    play::read_pos(p, r)?
                };
                w.i64(pack_block_pos(pos));
                w.u8(r.u8()?);
            }
            "tile_entity_data" => {
                w.i64(pack_block_pos(play::read_pos(p, r)?));
                let action = if p < 757 {
                    i32::from(r.u8()?)
                } else {
                    r.varint()?
                };
                let tag = items::named(p, r)?;
                let kind = if p >= 757 {
                    chunk::block_entity_id(p, action)
                } else {
                    let Some(kind) = chunk::block_entity_name(&tag).or_else(|| {
                        [-1, 9, 22, 14, 15, 26, 19, 20, 21, 7, 23, 25, 30, 32, 33]
                            .get(action as usize)
                            .copied()
                            .filter(|v| *v >= 0)
                    }) else {
                        return Ok(vec![]);
                    };
                    kind
                };
                w.varint(kind);
                w.nbt(&tag);
            }
            "open_sign_entity" => {
                w.i64(pack_block_pos(play::read_pos(p, r)?));
                w.bool(p < 763 || r.bool()?);
            }
            "update_sign" => {
                let pos = play::read_pos(p, r)?;
                w.i64(pack_block_pos(pos));
                w.varint(7);
                let mut tag = Tag::Compound(Default::default());
                if let Tag::Compound(map) = &mut tag {
                    let mut lines = Vec::new();
                    for _ in 0..4 {
                        let line = r.string(32767)?;
                        lines.push(Tag::String(
                            if p < 47 { text(&line) } else { line }.as_str().into(),
                        ));
                    }
                    map.insert(
                        "front_text".into(),
                        Tag::compound([("messages", Tag::List(lines))]),
                    );
                }
                w.nbt(&tag);
                return Ok(one("tile_entity_data", w));
            }
            "attach_entity" => {
                let entity = r.i32()?;
                let vehicle = r.i32()?;
                if p < 107 && !r.bool()? {
                    if vehicle < 0 {
                        return Ok(vec![]);
                    }
                    w.varint(vehicle);
                    w.varint(1);
                    w.varint(entity);
                    return Ok(one("set_passengers", w));
                }
                w.i32(entity);
                w.i32(vehicle);
            }
            "title" => {
                let action = r.varint()?;
                let action = if p < 315 && action >= 2 {
                    action + 1
                } else {
                    action
                };
                let target = match action {
                    0 => "set_title_text",
                    1 => "set_title_subtitle",
                    2 => "action_bar",
                    3 => "set_title_time",
                    4 | 5 => "clear_titles",
                    _ => return Ok(vec![]),
                };
                if action >= 4 {
                    w.bool(action == 5);
                } else {
                    w.bytes(r.rest());
                }
                return Ok(one(target, w));
            }
            "scoreboard_display_objective" => {
                w.varint(i32::from(r.u8()?));
                w.string(&r.string(32767)?);
            }
            "scoreboard_objective" if p < 393 => {
                w.string(&r.string(32767)?);
                let legacy = if p < 47 { Some(r.string(32767)?) } else { None };
                let action = r.u8()?;
                w.u8(action);
                if action == 0 || action == 2 {
                    let title = match legacy {
                        Some(t) => t,
                        None => r.string(32767)?,
                    };
                    w.string(&text(&title));
                    w.varint(i32::from(p >= 47 && r.string(32)? == "hearts"));
                }
            }
            "scoreboard_score" if p < 47 => {
                w.string(&r.string(32767)?);
                let action = r.u8()?;
                w.varint(i32::from(action));
                if action == 1 {
                    w.string("");
                } else {
                    w.string(&r.string(32767)?);
                    w.varint(r.i32()?);
                }
            }
            "teams" | "scoreboard_team" if p < 393 => {
                w.string(&r.string(32767)?);
                let action = r.u8()?;
                w.u8(action);
                if action == 0 || action == 2 {
                    w.string(&text(&r.string(32767)?));
                    let prefix = r.string(32767)?;
                    let suffix = r.string(32767)?;
                    w.u8(r.u8()?);
                    if p >= 47 {
                        w.string(&r.string(64)?);
                    } else {
                        w.string("always");
                    }
                    if p >= 107 {
                        w.string(&r.string(64)?);
                    } else {
                        w.string("always");
                    }
                    let color = if p >= 47 { r.i8()? } else { -1 };
                    w.varint(if color < 0 { 21 } else { i32::from(color) });
                    w.string(&text(&prefix));
                    w.string(&text(&suffix));
                }
                if matches!(action, 0 | 3 | 4) {
                    let n = if p < 47 {
                        usize::from(r.u16()?)
                    } else {
                        r.count(65536)?
                    };
                    w.varint(n as i32);
                    w.bytes(r.rest());
                }
                return Ok(one("teams", w));
            }
            "tab_complete" if p < 393 => {
                let tail = self.completion_text.rsplit(' ').next().unwrap_or_default();
                let len = tail.encode_utf16().count();
                w.varint(self.completion_id);
                w.varint((self.completion_text.encode_utf16().count() - len) as i32);
                w.varint(len as i32);
                let n = r.count(32767)?;
                w.varint(n as i32);
                for _ in 0..n {
                    w.string(&r.string(32767)?);
                    w.bool(false);
                }
            }
            "combat_event" | "death_combat_event" | "end_combat_event" | "enter_combat_event" => {
                let action = match name {
                    "combat_event" => r.varint()?,
                    "death_combat_event" => 2,
                    "end_combat_event" => 1,
                    _ => 0,
                };
                if action == 0 {
                    return Ok(one("enter_combat_event", w));
                }
                w.varint(r.varint()?);
                if p < 763 {
                    r.i32()?;
                }
                if action == 2 {
                    w.string(&r.string(262144)?);
                }
                return Ok(one(
                    if action == 1 {
                        "end_combat_event"
                    } else {
                        "death_combat_event"
                    },
                    w,
                ));
            }
            "nbt_query_response" => {
                w.varint(r.varint()?);
                w.nbt(&r.named_nbt()?);
            }
            "bed" => return self.bed_update(r),
            "animation" if p < 477 => {
                let id = r.varint()?;
                let action = r.u8()?;
                w.varint(id);
                w.u8(action);
                let mut out = one("animation", w);
                if action == 2 {
                    out.push(entities::sleeping(id, None));
                }
                return Ok(out);
            }
            "animation"
            | "boss_bar"
            | "chat_suggestions"
            | "scoreboard_score"
            | "scoreboard_objective"
            | "teams"
            | "stop_sound"
            | "face_player"
            | "tab_complete"
            | "damage_event"
            | "hurt_animation" => w.bytes(r.rest()),
            _ => return Ok(vec![]),
        }
        Ok(one(name, w))
    }
}
