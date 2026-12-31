use super::*;
use crate::buf::{pack_block_pos, unpack_block_pos};

pub(super) fn read_pos(p: i32, r: &mut Reader<'_>) -> Result<[i32; 3]> {
    if p < 47 {
        return Ok([r.i32()?, i32::from(r.i16()?), r.i32()?]);
    }
    let pos = r.i64()?;
    Ok(if p < 477 {
        [
            (pos >> 38) as i32,
            ((pos >> 26) & 4095) as i32,
            (pos << 38 >> 38) as i32,
        ]
    } else {
        unpack_block_pos(pos)
    })
}
fn write_pos(p: i32, w: &mut Writer, pos: [i32; 3]) {
    let [x, y, z] = pos;
    if p < 47 {
        w.i32(x);
        w.u8(y as u8);
        w.i32(z);
    } else if p < 477 {
        w.i64((i64::from(x) << 38) | ((i64::from(y) & 4095) << 26) | (i64::from(z) & 0x3ffffff));
    } else {
        w.i64(pack_block_pos(pos));
    }
}

impl Bridge {
    pub(super) fn heartbeat(&self, payload: &[u8]) -> Result<Vec<u8>> {
        let mut r = Reader::new(payload);
        let id = match self.p {
            ..=5 => i64::from(r.i32()?),
            ..=338 => i64::from(r.varint()?),
            _ => r.i64()?,
        };
        Ok(id.to_be_bytes().to_vec())
    }
    pub(super) fn pack_offer(&mut self, payload: &[u8]) -> Result<Vec<u8>> {
        let mut r = Reader::new(payload);
        r.string(32767)?;
        self.pack_hash = r.string(40)?;
        let mut data = payload.to_vec();
        if self.p < 755 {
            data.extend_from_slice(&[0, 0]);
        }
        Ok(data)
    }

    pub(super) fn custom(&self, r: &mut Reader<'_>, receive: bool) -> Result<Option<Vec<u8>>> {
        let mut w = Writer::new();
        let id = r.string(32767)?;
        if self.p >= 393 {
            w.string(&id);
            w.bytes(r.rest());
            return Ok(Some(w.data));
        }
        let channel = match (receive, id.as_str()) {
            (true, "MC|Brand") => "minecraft:brand",
            (false, "minecraft:brand") => "MC|Brand",
            (true, "REGISTER") => "minecraft:register",
            (false, "minecraft:register") => "REGISTER",
            (true, "UNREGISTER") => "minecraft:unregister",
            (false, "minecraft:unregister") => "UNREGISTER",
            _ => return Ok(None),
        };
        w.string(channel);
        if self.p < 47 {
            if receive {
                let n = usize::from(r.u16()?);
                let data = r.bytes(n)?;
                if id == "MC|Brand" {
                    w.byte_array(data);
                } else {
                    w.bytes(data);
                }
            } else {
                let data = if id == "minecraft:brand" {
                    r.string(256)?.into_bytes()
                } else {
                    r.rest().to_vec()
                };
                if data.len() > 32767 {
                    return Ok(None);
                }
                w.i16(data.len() as i16);
                w.bytes(&data);
            }
        } else {
            w.bytes(r.rest());
        }
        Ok(Some(w.data))
    }

    fn position(&mut self, r: &mut Reader<'_>) -> Result<Packets> {
        let mut w = Writer::new();
        let x = r.f64()?;
        let y = r.f64()? - if self.p < 47 { 1.62 } else { 0.0 };
        let z = r.f64()?;
        w.f64(x);
        w.f64(y);
        w.f64(z);
        w.f32(r.f32()?);
        w.f32(r.f32()?);
        let flags = r.u8()?;
        let flags = if self.p < 47 { 0 } else { flags };
        w.u8(flags);
        self.teleport = if self.p >= 107 {
            r.varint()?
        } else {
            self.teleport.wrapping_add(1)
        };
        w.varint(self.teleport);
        let mut result = vec![];
        // The 764 layout has no dismount bit. Apply it before the position:
        // the client intentionally ignores movement while it is still riding.
        if (755..=761).contains(&self.p)
            && r.bool()?
            && let Some(passengers) = self.dismount_player()
        {
            result.push(passengers);
        }
        if self.p < 477 && flags & 5 == 0 {
            let (cx, cz) = ((x.floor() as i32) >> 4, (z.floor() as i32) >> 4);
            self.world.positioned = true;
            self.world.early_bounds = None;
            result.push(chunk::view_center(cx, cz));
        }
        result.push(packet("position", w.data));
        Ok(result)
    }

    pub(super) fn receive_play(&mut self, name: &'static str, payload: Vec<u8>) -> Result<Packets> {
        let p = self.p;
        let mut r = Reader::new(&payload);
        let mut w = Writer::new();
        match name {
            "respawn" => return self.respawn(&mut r),
            "declare_recipes" => return self.recipes(&mut r),
            "unlock_recipes" => return self.recipe_book(&mut r),
            "craft_recipe_response" if p >= 393 => return Ok(vec![packet(name, payload)]),
            "advancements" => return self.advancements(&mut r),
            "keep_alive" => return Ok(vec![packet(name, self.heartbeat(&payload)?)]),
            "position" => return self.position(&mut r),
            "set_passengers" if (755..=761).contains(&p) => {
                self.track_ride(&mut r)?;
                return Ok(vec![packet(name, payload)]);
            }
            "map_chunk" => return self.map_chunk(&mut r),
            "map_chunk_bulk" => return self.bulk(&mut r),
            "update_light" => return self.light(&mut r),
            "unload_chunk" => {
                let (x, z) = (r.i32()?, r.i32()?);
                self.world.lights.remove(&(x, z));
                self.world.loaded.remove(&(x, z));
                return Ok(vec![chunk::unload(x, z)]);
            }
            "spawn_position" => {
                let pos = if p < 47 {
                    [r.i32()?, r.i32()?, r.i32()?]
                } else {
                    read_pos(p, &mut r)?
                };
                w.i64(pack_block_pos(pos));
                w.f32(if p >= 755 { r.f32()? } else { 0.0 });
                self.world.spawn_seen = true;
            }
            "difficulty" => {
                w.u8(r.u8()?);
                w.bool(p >= 477 && r.bool()?);
            }
            "resource_pack_send" => return Ok(vec![packet(name, self.pack_offer(&payload)?)]),
            "custom_payload" => return self.receive_custom(&payload),
            "update_health" if p < 47 => {
                w.f32(r.f32()?);
                w.varint(i32::from(r.i16()?));
                w.f32(r.f32()?);
            }
            "experience" if p < 47 => {
                w.f32(r.f32()?);
                w.varint(i32::from(r.i16()?));
                w.varint(i32::from(r.i16()?));
            }
            "chat" | "system_chat" => {
                w.string(&r.string(262144)?);
                w.bool(match p {
                    ..=5 => false,
                    ..=759 => r.varint()? == 2,
                    _ => r.bool()?,
                });
                return Ok(one("system_chat", w));
            }
            "server_data" if p < 762 => {
                if r.bool()? {
                    w.string(&r.string(262144)?);
                } else {
                    w.string("\"\"");
                }
                if r.bool()? {
                    r.string(262144)?;
                }
                w.bool(false);
                if p <= 760 {
                    r.bool()?;
                }
                w.bool(p >= 760 && r.bool()?);
            }
            "block_change" => {
                let pos = if p < 47 {
                    [r.i32()?, i32::from(r.u8()?), r.i32()?]
                } else {
                    read_pos(p, &mut r)?
                };
                w.i64(pack_block_pos(pos));
                let id = r.varint()?;
                let id = if p < 47 {
                    (id << 4) | i32::from(r.u8()? & 15)
                } else {
                    id
                };
                w.varint(self.state(id)?);
            }
            "block_action" => {
                w.i64(pack_block_pos(read_pos(p, &mut r)?));
                w.bytes(r.bytes(2)?);
                let id = r.varint()?;
                let Some(block) = self.profile.blocks.get(id) else {
                    return Ok(vec![]);
                };
                w.varint(block);
            }
            "multi_block_change" => return self.changes(&mut r),
            "held_item_slot" | "window_items" | "set_slot" | "open_window" | "close_window"
            | "transaction" | "set_cooldown" | "trade_list" | "craft_progress_bar"
            | "open_horse_window" => return self.receive_inventory(name, &mut r),
            "spawn_entity"
            | "spawn_entity_living"
            | "named_entity_spawn"
            | "spawn_entity_painting"
            | "spawn_entity_weather"
            | "spawn_entity_experience_orb"
            | "entity_destroy"
            | "destroy_entity"
            | "entity_velocity"
            | "entity_teleport"
            | "entity_head_rotation"
            | "entity_equipment"
            | "entity_metadata"
            | "entity_update_attributes"
            | "update_attributes"
            | "entity_effect"
            | "remove_entity_effect"
            | "rel_entity_move"
            | "entity_move_look"
            | "entity_look"
            | "collect"
            | "player_info" => return self.receive_entity(name, &mut r),
            // These bodies use the same wire layout throughout the relevant releases.
            "bundle_delimiter"
            | "abilities"
            | "entity_status"
            | "kick_disconnect"
            | "update_health"
            | "experience"
            | "update_time"
            | "game_state_change"
            | "ping"
            | "vehicle_move"
            | "update_view_position"
            | "update_view_distance"
            | "simulation_distance"
            | "server_data"
            | "profileless_chat"
            | "player_remove"
            | "playerlist_header"
            | "set_title_text"
            | "set_title_subtitle"
            | "set_title_time"
            | "clear_titles"
            | "action_bar"
            | "camera"
            | "world_border_center"
            | "world_border_lerp_size"
            | "world_border_size"
            | "world_border_warning_delay"
            | "world_border_warning_reach"
            | "initialize_world_border"
            | "chunk_biomes"
            | "set_passengers"
            | "select_advancement_tab"
            | "open_book" => return Ok(vec![packet(name, payload)]),
            "player_chat" | "hide_message" if p >= 761 => return Ok(vec![packet(name, payload)]),
            "acknowledge_player_digging" if p >= 759 => return Ok(vec![packet(name, payload)]),
            _ => return self.auxiliary(name, &mut r),
        }
        Ok(one(name, w))
    }

    fn changes(&self, r: &mut Reader<'_>) -> Result<Packets> {
        if self.p >= 751 {
            let mut w = Writer::new();
            w.i64(r.i64()?);
            if self.p < 763 {
                r.bool()?;
            }
            let n = r.count(4096)?;
            w.varint(n as i32);
            for _ in 0..n {
                let value = r.varlong()?;
                w.varlong((i64::from(self.state((value >> 12) as i32)?) << 12) | (value & 4095));
            }
            return Ok(one("multi_block_change", w));
        }
        let (x, z) = (r.i32()?, r.i32()?);
        let n = if self.p < 47 {
            let count = usize::from(r.u16()?);
            if r.i32()? != count as i32 * 4 {
                return Err(fail("invalid block change length"));
            }
            count
        } else {
            r.count(65536)?
        };
        let mut groups: [Vec<i64>; 16] = Default::default();
        for _ in 0..n {
            let xz = i64::from(r.u8()?);
            let y = r.u8()?;
            let id = if self.p < 47 {
                // Both 1.7.2 and 1.7.10 write (block ID << 4) | metadata.
                i32::from(r.u16()?)
            } else {
                r.varint()?
            };
            groups[(y / 16) as usize]
                .push((i64::from(self.state(id)?) << 12) | (xz << 4) | i64::from(y & 15));
        }
        Ok(groups
            .iter()
            .enumerate()
            .filter(|(_, g)| !g.is_empty())
            .map(|(y, g)| chunk::section_update(x, y as i32, z, g))
            .collect())
    }

    pub(super) fn send_play(
        &mut self,
        mut name: &'static str,
        payload: &[u8],
    ) -> Result<Option<Vec<u8>>> {
        let p = self.p;
        let mut r = Reader::new(payload);
        let mut w = Writer::new();
        match name {
            "displayed_recipe" | "recipe_book" if p < 751 => return self.old_book(name, &mut r),
            "recipe_book" | "displayed_recipe" | "craft_recipe_request" if p >= 393 => {
                w.bytes(payload)
            }
            "keep_alive" => {
                let id = r.i64()?;
                if p < 47 {
                    w.i32(id as i32);
                } else if p < 340 {
                    w.varint(id as i32);
                } else {
                    w.i64(id);
                }
            }
            "settings" => {
                let locale = r.string(16)?;
                w.string(if p < 107 {
                    locale.get(..7).unwrap_or(&locale)
                } else {
                    &locale
                });
                w.i8(r.i8()?);
                let mode = r.varint()?;
                if p < 107 {
                    w.i8(mode as i8);
                } else {
                    w.varint(mode);
                }
                w.bool(r.bool()?);
                let parts = r.u8()?;
                if p < 47 {
                    w.u8(2);
                    w.bool(parts & 1 != 0);
                } else {
                    w.u8(parts);
                }
                if p >= 107 {
                    w.varint(r.varint()?);
                }
                if p >= 755 {
                    let filter = r.bool()?;
                    w.bool(if p < 757 { !filter } else { filter });
                }
                if p >= 757 {
                    w.bool(r.bool()?);
                }
            }
            "custom_payload" => {
                let Some(bytes) = self.custom(&mut r, false)? else {
                    return Ok(None);
                };
                w.bytes(&bytes);
            }
            "resource_pack_receive" => {
                if p < 210 {
                    w.string(&self.pack_hash);
                }
                w.varint(r.varint()?);
            }
            "position" | "position_look" if p < 47 => {
                w.f64(r.f64()?);
                let y = r.f64()?;
                w.f64(y);
                w.f64(y + 1.62);
                w.bytes(r.rest());
            }
            "abilities" if p < 735 => {
                w.u8(r.u8()?);
                w.f32(0.05);
                w.f32(0.1);
            }
            "tab_complete" if p < 393 => {
                self.completion_id = r.varint()?;
                let text = r.string(32767)?;
                self.completion_text = text.clone();
                w.string(&text);
                if p >= 107 {
                    w.bool(false);
                }
                if p >= 47 {
                    w.bool(false);
                }
            }
            "arm_animation" if p < 107 => {
                if r.varint()? != 0 {
                    return Ok(None);
                }
                if p < 47 {
                    w.i32(self.player);
                    w.u8(1);
                }
            }
            "entity_action" if p < 107 => {
                let id = r.varint()?;
                let action = r.varint()?;
                if action == 6 || action > 7 {
                    return Ok(None);
                }
                let data = r.varint()?;
                if p < 47 {
                    w.i32(id);
                    w.u8((action + 1) as u8);
                    w.i32(data);
                } else {
                    w.varint(id);
                    w.varint(if action == 7 { 6 } else { action });
                    w.varint(data);
                }
            }
            "steer_vehicle" if p < 47 => {
                w.bytes(r.bytes(8)?);
                let flags = r.u8()?;
                w.bool(flags & 1 != 0);
                w.bool(flags & 2 != 0);
            }
            "use_entity" => {
                let id = r.varint()?;
                let action = r.varint()?;
                // The inner adapter emits INTERACT_AT followed by INTERACT.
                // 1.7 has only INTERACT and ATTACK. Folding both packets into
                // the same action would mount and immediately dismount.
                if p < 47 && action == 2 {
                    return Ok(None);
                }
                if p < 47 {
                    w.i32(id);
                    w.u8(action as u8);
                } else {
                    w.varint(id);
                    w.varint(action);
                }
                if action == 2 {
                    let hit = r.bytes(12)?;
                    if p >= 47 {
                        w.bytes(hit);
                    }
                }
                if action != 1 {
                    let hand = r.varint()?;
                    if p >= 107 {
                        w.varint(hand);
                    } else if hand != 0 {
                        return Ok(None);
                    }
                }
                if p >= 735 {
                    w.bool(r.bool()?);
                }
            }
            "block_dig" => {
                let action = r.varint()?;
                if action == 6 && p < 107 {
                    return Ok(None);
                }
                if p < 47 {
                    w.u8(action as u8);
                } else {
                    w.varint(action);
                }
                write_pos(p, &mut w, unpack_block_pos(r.i64()?));
                w.u8(r.u8()?);
                self.sequence(&mut r, &mut w)?;
            }
            "block_place" | "use_item" => {
                let hand = r.varint()?;
                if p < 107 && hand != 0 {
                    return Ok(None);
                }
                if name == "use_item" && p >= 107 {
                    w.varint(hand);
                } else {
                    let air = name == "use_item";
                    name = "block_place";
                    let pos = if air {
                        [-1, -1, -1]
                    } else {
                        unpack_block_pos(r.i64()?)
                    };
                    let face = if air { 255 } else { r.varint()? };
                    if p >= 477 {
                        w.varint(hand);
                    }
                    write_pos(p, &mut w, pos);
                    if p >= 107 {
                        w.varint(face);
                    } else {
                        w.u8(face as u8);
                    }
                    if p < 107 {
                        self.held_stack(&mut w)?;
                    } else if p < 477 {
                        w.varint(hand);
                    }
                    for _ in 0..3 {
                        let f = if air { 0.0 } else { r.f32()? };
                        if p < 315 {
                            w.u8((f * 16.).clamp(0., 16.) as u8);
                        } else {
                            w.f32(f);
                        }
                    }
                    if !air {
                        let inside = r.bool()?;
                        if p >= 477 {
                            w.bool(inside);
                        }
                    }
                }
                self.sequence(&mut r, &mut w)?;
            }
            "update_sign" => {
                let pos = unpack_block_pos(r.i64()?);
                if p < 47 {
                    w.i32(pos[0]);
                    w.i16(pos[1] as i16);
                    w.i32(pos[2]);
                } else {
                    write_pos(p, &mut w, pos);
                }
                let front = r.bool()?;
                if p >= 763 {
                    w.bool(front);
                } else if !front {
                    return Ok(None);
                }
                for _ in 0..4 {
                    let line = r.string(384)?;
                    if p == 47 {
                        w.string(&serde_json::json!({"text":line}).to_string());
                    } else {
                        w.string(&line);
                    }
                }
            }
            "chat_message" | "chat_command" if p < 759 => {
                let text = r.string(32767)?;
                let text = if name == "chat_command" {
                    format!("/{text}")
                } else {
                    text
                };
                if text.encode_utf16().count() > if p < 315 { 100 } else { 256 } {
                    return Err(fail("message exceeds the server character limit"));
                }
                w.string(&text);
                name = "chat";
            }
            "chat_message" | "chat_command" if p < 761 => {
                self.chat
                    .as_ref()
                    .unwrap()
                    .write(name == "chat_command", &mut r, &mut w)?;
            }
            "message_acknowledgement" | "chat_session_update" if p < 761 => return Ok(None),
            "edit_book" | "set_beacon_effect" | "name_item" | "select_trade" => {
                return self.menu_action(name, &mut r);
            }
            "held_item_slot" | "window_click" | "set_creative_slot" | "close_window" => {
                return self.send_inventory(name, &mut r);
            }
            "update_command_block" | "update_structure_block" if p >= 393 => {
                // Packed position changed axes in 1.14. The strict-placement
                // flag was introduced after the intermediate release.
                write_pos(p, &mut w, unpack_block_pos(r.i64()?));
                if name == "update_structure_block" {
                    let Some((&flags, fields)) = r.rest().split_last() else {
                        return Err(fail("missing structure flags"));
                    };
                    w.bytes(fields);
                    w.u8(flags & 7);
                } else {
                    w.bytes(r.rest());
                }
            }
            "update_command_block_minecart" if p >= 393 => w.bytes(payload),
            "generate_structure" | "update_jigsaw_block" if p >= 735 => w.bytes(payload),
            "query_block_nbt" if p < 477 => {
                w.varint(r.varint()?);
                write_pos(p, &mut w, unpack_block_pos(r.i64()?));
            }
            "teleport_confirm"
            | "set_difficulty"
            | "query_block_nbt"
            | "message_acknowledgement"
            | "chat_command"
            | "chat_message"
            | "chat_session_update"
            | "client_command"
            | "tab_complete"
            | "enchant_item"
            | "query_entity_nbt"
            | "lock_difficulty"
            | "position"
            | "position_look"
            | "look"
            | "flying"
            | "vehicle_move"
            | "steer_boat"
            | "pick_item"
            | "abilities"
            | "entity_action"
            | "steer_vehicle"
            | "pong"
            | "advancement_tab"
            | "arm_animation"
            | "spectate" => w.bytes(payload),
            _ => return Ok(None),
        }
        Ok(number(self.profile.outgoing, name).map(|id| body(id, &w.data)))
    }

    fn sequence(&mut self, r: &mut Reader<'_>, w: &mut Writer) -> Result<()> {
        let id = r.varint()?;
        if self.p >= 759 {
            w.varint(id);
        } else if id > 0 {
            self.ack = Some(id);
        }
        Ok(())
    }
}
