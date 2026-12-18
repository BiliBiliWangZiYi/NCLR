//! Player statistics and held maps. 1.7 sends independent column, scale
//! and icon updates, so a pixel update must not clear existing decorations.
use super::super::v1_20_2_ids::{BLOCK_NAMES, ENTITY_TYPE_NAMES, OLD_ITEM_NAMES};
use super::*;

fn custom_key(key: &str) -> Option<i32> {
    // Legacy stat names date from before namespaced registries.
    let name = match key {
        "playOneMinute" => "play_time",
        "swimOneCm" => "walk_on_water_one_cm",
        "diveOneCm" => "walk_under_water_one_cm",
        "cakeSlicesEaten" => "eat_cake_slice",
        "cauldronFilled" => "fill_cauldron",
        "cauldronUsed" => "use_cauldron",
        "armorCleaned" => "clean_armor",
        "bannerCleaned" => "clean_banner",
        "brewingstandInteraction" => "interact_with_brewingstand",
        "beaconInteraction" => "interact_with_beacon",
        "dropperInspected" => "inspect_dropper",
        "hopperInspected" => "inspect_hopper",
        "dispenserInspected" => "inspect_dispenser",
        "noteblockPlayed" => "play_noteblock",
        "noteblockTuned" => "tune_noteblock",
        "flowerPotted" => "pot_flower",
        "trappedChestTriggered" => "trigger_trapped_chest",
        "enderchestOpened" => "open_enderchest",
        "itemEnchanted" => "enchant_item",
        "recordPlayed" => "play_record",
        "furnaceInteraction" => "interact_with_furnace",
        "craftingTableInteraction" => "interact_with_crafting_table",
        "chestOpened" => "open_chest",
        "shulkerBoxOpened" => "open_shulker_box",
        s => {
            return tables::CUSTOM_STATS
                .iter()
                .position(|id| {
                    id.bytes()
                        .filter(|&c| c != b'_')
                        .eq(s.bytes().map(|c| c.to_ascii_lowercase()))
                })
                .map(|i| i as i32);
        }
    };
    number(tables::CUSTOM_STATS, name)
}

impl Bridge {
    fn named_stat(&self, key: &str) -> Option<(i32, i32)> {
        let key = key.strip_prefix("stat.")?;
        let Some((kind, id)) = key.split_once('.') else {
            return Some((8, custom_key(key)?));
        };
        let kind = match kind {
            "mineBlock" => 0,
            "craftItem" => 1,
            "useItem" => 2,
            "breakItem" => 3,
            "pickup" => 4,
            "drop" => 5,
            "killEntity" => 6,
            "entityKilledBy" => 7,
            _ => return None,
        };
        let id = id.strip_prefix("minecraft.").unwrap_or(id);
        let translated = if let Ok(raw) = id.parse::<i32>() {
            match kind {
                0 => self.profile.blocks.get(raw),
                6 | 7 => self.profile.entities.get(raw),
                _ => self.profile.items.get(raw.checked_mul(16)?),
            }
        } else {
            let target = match kind {
                0 => BLOCK_NAMES,
                6 | 7 => ENTITY_TYPE_NAMES,
                _ => OLD_ITEM_NAMES,
            };
            let id = match id {
                "PigZombie" | "zombie_pigman" => "zombified_piglin",
                "LavaSlime" => "magma_cube",
                "Ozelot" => "ocelot",
                "VillagerGolem" => "iron_golem",
                "EntityHorse" => "horse",
                "grass" => "grass_block",
                "planks" => "oak_planks",
                "log" => "oak_log",
                "log2" => "acacia_log",
                "wool" => "white_wool",
                "dye" => "ink_sac",
                "wooden_door" => "oak_door",
                "wooden_button" => "oak_button",
                "golden_rail" => "powered_rail",
                "stonebrick" => "stone_bricks",
                "lit_redstone_ore" => "redstone_ore",
                "mob_spawner" => "spawner",
                "reeds" => "sugar_cane",
                "web" => "cobweb",
                "snow_layer" => "snow",
                "snow" => "snow_block",
                "fish" => "cod",
                "cooked_fish" => "cooked_cod",
                "speckled_melon" => "glistering_melon_slice",
                "melon" if kind != 0 => "melon_slice",
                "melon_block" => "melon",
                "skull" => "skeleton_skull",
                other => other,
            };
            if kind >= 6 {
                target
                    .iter()
                    .position(|s| {
                        s.trim_start_matches("minecraft:")
                            .bytes()
                            .filter(|&b| b != b'_')
                            .eq(id
                                .bytes()
                                .filter(|&b| b != b'_')
                                .map(|b| b.to_ascii_lowercase()))
                    })
                    .map(|i| i as i32)
            } else {
                number(target, &format!("minecraft:{id}"))
            }
        };
        Some((kind, translated?))
    }

    pub(super) fn statistics(&self, r: &mut Reader<'_>) -> Result<Packets> {
        let mut entries = Writer::new();
        let mut kept = 0;
        for _ in 0..r.count(131072)? {
            let stat = if self.p < 393 {
                self.named_stat(&r.string(32767)?)
            } else {
                let ty = r.varint()?;
                let id = r.varint()?;
                let mapped = match ty {
                    0 => self.profile.blocks.get(id),
                    1..=5 => self.profile.items.get(id),
                    6 | 7 => self.profile.entities.get(id),
                    8 => self.profile.stats.get(id),
                    _ => None,
                };
                mapped.map(|id| (ty, id))
            };
            let count = r.varint()?;
            if let Some((ty, id)) = stat {
                entries.varint(ty);
                entries.varint(id);
                entries.varint(count);
                kept += 1;
            }
        }
        let mut w = Writer::new();
        w.varint(kept);
        w.bytes(&entries.data);
        // Empty replies still close the statistics screen's loading state.
        Ok(one("statistics", w))
    }

    pub(super) fn map_update(&mut self, r: &mut Reader<'_>) -> Result<Packets> {
        let id = r.varint()?;
        let mut w = Writer::new();
        w.varint(id);
        if self.p < 47 {
            let n = usize::from(r.u16()?);
            let mut data = Reader::new(r.bytes(n)?);
            let mode = data.u8()?;
            if mode == 2 {
                let scale = data.i8()?;
                if self.map_scales.len() >= 2048 && !self.map_scales.contains_key(&id) {
                    self.map_scales.clear();
                }
                self.map_scales.insert(id, scale);
            }
            w.i8(self.map_scales.get(&id).copied().unwrap_or(0));
            w.bool(false);
            w.bool(mode == 1);
            match mode {
                0 => {
                    let x = data.u8()?;
                    let y = data.u8()?;
                    let pixels = data.rest();
                    if pixels.is_empty() || x >= 128 || y as usize + pixels.len() > 128 {
                        return Err(fail("invalid legacy map column"));
                    }
                    w.u8(1);
                    w.u8(pixels.len() as u8);
                    w.u8(x);
                    w.u8(y);
                    w.byte_array(pixels);
                }
                1 => {
                    let n = data.remaining();
                    if n % 3 != 0 || n > 3 * 4096 {
                        return Err(fail("invalid legacy map markers"));
                    }
                    w.varint((n / 3) as i32);
                    for _ in 0..n / 3 {
                        old_marker(&mut data, &mut w)?;
                    }
                    w.u8(0);
                }
                2 => w.u8(0),
                _ => return Ok(vec![]),
            }
            return Ok(one("map", w));
        }
        w.i8(r.i8()?);
        if (107..755).contains(&self.p) {
            r.bool()?;
        }
        w.bool(self.p >= 477 && r.bool()?);
        let markers = self.p < 755 || r.bool()?;
        w.bool(markers);
        if markers {
            let count = r.count(4096)?;
            w.varint(count as i32);
            for _ in 0..count {
                if self.p < 393 {
                    old_marker(r, &mut w)?;
                } else {
                    w.varint(r.varint()?);
                    w.bytes(r.bytes(3)?);
                    let name = r.bool()?;
                    w.bool(name);
                    if name {
                        w.string(&r.string(262144)?);
                    }
                }
            }
        }
        let dx = r.u8()?;
        w.u8(dx);
        if dx != 0 {
            let dy = r.u8()?;
            let x = r.u8()?;
            let y = r.u8()?;
            let pixels = r.byte_array(16384)?;
            if dy == 0
                || u16::from(x) + u16::from(dx) > 128
                || u16::from(y) + u16::from(dy) > 128
                || pixels.len() != dx as usize * dy as usize
            {
                return Err(fail("invalid map update"));
            }
            w.u8(dy);
            w.u8(x);
            w.u8(y);
            w.byte_array(&pixels);
        }
        Ok(one("map", w))
    }
}

fn old_marker(r: &mut Reader<'_>, w: &mut Writer) -> Result<()> {
    let marker = r.u8()?;
    w.varint(i32::from(marker >> 4));
    w.bytes(r.bytes(2)?);
    w.u8(marker & 15);
    w.bool(false);
    Ok(())
}
