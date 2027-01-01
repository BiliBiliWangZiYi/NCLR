//! Horizon port of SolarGeneration (`solargeneration`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, tested in `tests/logic/`).
//! Horizon `Hooks`, `Parts`, `Registrar`, capabilities, commands, tooltips, item bars,
//! and tick handlers live here and in `game.rs`.

pub mod rules;
mod game;

use crate::rules::SolarPanelLevel;
use mod_api::*;
use std::collections::BTreeMap;

/// Registered `/solargen` command usages.
const COMMANDS: [&str; 5] = [
    "solargen",
    "solargen info",
    "solargen stats",
    "solargen sun",
    "solargen panel <pos:block_pos>",
];

#[derive(Default)]
pub struct Solargeneration;

/// Block + BlockEntity behavior shared across all 7 solar panel tiers.
struct SolarPanelPart {
    tier: SolarPanelLevel,
}

#[mod_api::horizon_part]
impl BlockPart for SolarPanelPart {
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(stack) = event.stack else { return };
        let energy = game::read_item_energy(stack, self.tier.capacity());
        if energy == 0 {
            return;
        }
        let Some(be) = host.block_entity(event.level, event.pos) else {
            return;
        };
        let mut patch = Compound::new();
        patch.insert(
            rules::ENERGY_NBT_KEY.into(),
            Tag::Int(energy.min(i32::MAX as u32) as i32),
        );
        let _ = be.merge_data(host, patch);
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let dimension = event.click.dimension.key().to_string();
        let level = host.level(&dimension)?;
        let energy = host
            .block_entity(level, pos)
            .and_then(|be| be.data(host))
            .map(|nbt| game::read_u32(&nbt, rules::ENERGY_NBT_KEY))
            .unwrap_or(0);
        let (raw_prod, _, _, _, _) = game::live_generation(host, level, pos, self.tier);
        let line = rules::format_panel_status(self.tier, energy, raw_prod);
        game::tell(host, event.click.player, line);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for SolarPanelPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(
        &self,
        host: &mut dyn ServerHost,
        event: &mut BlockEntityTickEvent<'_>,
    ) {
        let Some(level) = host.level(&host.dimension()) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let (raw_prod, _, _, _, _) = game::live_generation(host, level, event.pos, self.tier);
        *event.reply =
            tick_panel_with_generation(host, level, event.pos, self.tier, &mut event.entity.nbt, raw_prod);
    }
}

/// Tooltip provider for solar panel block items.
struct SolarPanelItemPart {
    tier: SolarPanelLevel,
}

#[mod_api::horizon_part]
impl ItemPart for SolarPanelItemPart {
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let energy = game::read_item_energy(event.stack, self.tier.capacity());
        let shift = host.is_key_down("key.keyboard.left.shift")
            || host.is_key_down("key.keyboard.right.shift");
        let ctrl = host.is_key_down("key.keyboard.left.control")
            || host.is_key_down("key.keyboard.right.control");
        for (line, color) in rules::tooltip_lines(self.tier, energy, shift, ctrl) {
            event.lines.push((Text::literal(line), color));
        }
    }
}

/// Solar Helmet behavior: generates FE in slot 103, charges armor/inventory via `ITEM_ENERGY`,
/// draws energy bar (`item_bar`), and appends Shift/Ctrl tooltips.
struct SolarHelmetPart {
    tier: SolarPanelLevel,
}

#[mod_api::horizon_part]
impl ItemPart for SolarHelmetPart {
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        if event.slot != rules::HEAD_ARMOR_SLOT {
            return;
        }
        let Some(player) = host.acting_player() else {
            return;
        };
        let uuid = player.uuid();
        let Some(level) = player.level(host) else {
            return;
        };
        let Some(ppos) = player.entity().position(host) else {
            return;
        };
        let head_pos = [
            ppos[0].floor() as i32,
            ppos[1].floor() as i32 + 1,
            ppos[2].floor() as i32,
        ];

        let mut energy = game::read_item_energy(event.stack, self.tier.capacity());
        let orig_energy = energy;

        if energy < self.tier.capacity() {
            let (produced, _, _, _, _) = game::live_generation(host, level, head_pos, self.tier);
            energy = energy.saturating_add(produced).min(self.tier.capacity());
        }

        // Write generated energy into the helmet place first so `ITEM_ENERGY` charges see it cleanly.
        let helmet_place = ItemPlace::PlayerSlot {
            player: uuid,
            slot: rules::HEAD_ARMOR_SLOT,
        };
        if energy != orig_energy {
            let mut updated = event.stack.clone();
            game::write_item_energy(&mut updated, energy, self.tier.capacity());
            let _ = host.transaction(|host, tx| {
                let _ = helmet_place.exchange(host, tx, &ItemResource::of(&updated), 1);
                Ok::<(), ()>(())
            });
        }

        // Charge other armor slots first (100..=102), then main inventory (0..36).
        let helmet_key = event.stack.item();
        for target_slot in rules::helmet_charge_slots() {
            if energy == 0 {
                break;
            }
            let target_place = ItemPlace::PlayerSlot {
                player: uuid,
                slot: target_slot,
            };
            let Some(target_stack) = target_place.stack(host) else {
                continue;
            };
            // Match SolarHelmet.chargeItem: skip stack count != 1 and skip same helmet in armor slots.
            if target_stack.count() != 1 {
                continue;
            }
            if target_slot >= 100 && target_stack.item() == helmet_key {
                continue;
            }
            let Some(receiver) = target_place.capability(host, &ITEM_ENERGY) else {
                continue;
            };
            // Match SolarHelmet.chargeItem: loop transferring up to max_transfer per step
            // until the target is full, helmet is empty, or receiver stops accepting.
            for _ in 0..1024 {
                let held = receiver.amount(host);
                let cap = receiver.capacity(host);
                if energy == 0 || held >= cap {
                    break;
                }
                let want = rules::helmet_transfer_step(energy, self.tier.max_transfer(), cap - held);
                if want == 0 {
                    break;
                }
                let moved = host.transaction(|host, tx| {
                    let accepted = receiver.insert(host, tx, want).min(want);
                    if accepted > 0 {
                        let mut updated = helmet_place
                            .stack(host)
                            .unwrap_or_else(|| event.stack.clone());
                        let cur = game::read_item_energy(&updated, self.tier.capacity());
                        game::write_item_energy(
                            &mut updated,
                            cur.saturating_sub(accepted),
                            self.tier.capacity(),
                        );
                        if helmet_place.exchange(host, tx, &ItemResource::of(&updated), 1) != 1 {
                            return Err(());
                        }
                    }
                    Ok::<u32, ()>(accepted)
                });
                match moved {
                    Ok(accepted) if accepted > 0 => {
                        energy = energy.saturating_sub(accepted);
                    }
                    _ => break,
                }
            }
        }
    }

    fn item_bar(&self, _host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        let energy = game::read_item_energy(event.stack, self.tier.capacity());
        let width = rules::item_bar_width(energy, self.tier.capacity());
        let color = rules::item_bar_color(energy, self.tier.capacity());
        *event.bar = Some((width, color));
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let energy = game::read_item_energy(event.stack, self.tier.capacity());
        let shift = host.is_key_down("key.keyboard.left.shift")
            || host.is_key_down("key.keyboard.right.shift");
        let ctrl = host.is_key_down("key.keyboard.left.control")
            || host.is_key_down("key.keyboard.right.control");
        for (line, color) in rules::tooltip_lines(self.tier, energy, shift, ctrl) {
            event.lines.push((Text::literal(line), color));
        }
    }
}

fn tick_panel_with_generation(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    tier: SolarPanelLevel,
    nbt: &mut Compound,
    raw_prod: u32,
) -> BlockEntityTickReply {
    let stored = game::read_u32(nbt, rules::ENERGY_NBT_KEY);
    let last_energy = game::read_u32(nbt, rules::LAST_ENERGY_NBT_KEY);
    let last_prod = game::read_u32(nbt, rules::LAST_PRODUCTION_NBT_KEY);

    let mut battery = rules::SolarPanelBattery::with_energy(tier, stored);
    battery.generate_power(raw_prod);
    game::push_panel_energy(host, level, pos, tier, &mut battery);

    let new_energy = battery.energy();
    let shown_prod = battery.displayed_production(raw_prod);

    if new_energy == stored && new_energy == last_energy && shown_prod == last_prod {
        return BlockEntityTickReply::Unchanged;
    }

    nbt.insert(
        rules::ENERGY_NBT_KEY.into(),
        Tag::Int(new_energy.min(i32::MAX as u32) as i32),
    );
    nbt.insert(
        rules::LAST_ENERGY_NBT_KEY.into(),
        Tag::Int(new_energy.min(i32::MAX as u32) as i32),
    );
    nbt.insert(
        rules::LAST_PRODUCTION_NBT_KEY.into(),
        Tag::Int(shown_prod.min(i32::MAX as u32) as i32),
    );
    BlockEntityTickReply::Changed
}

fn dimension_name_for_command(host: &dyn ServerHost, dim: DimensionKey) -> String {
    if dim == DimensionKey::OVERWORLD {
        "minecraft:overworld".to_owned()
    } else if dim == DimensionKey::NETHER {
        "minecraft:the_nether".to_owned()
    } else if dim == DimensionKey::END {
        "minecraft:the_end".to_owned()
    } else {
        host.dimension().to_owned()
    }
}

fn solar_panel_block_shapes() -> BlockShapes {
    BlockShapes {
        properties: Vec::new(),
        values: BTreeMap::new(),
        default: Some(rules::solar_panel_shapes().to_vec()),
    }
}

fn run_command(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    command: &CommandInvocation,
) -> Option<Text> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"solargen") {
        return None;
    }
    match words.get(1).copied() {
        None | Some("info") => Some(Text::literal(
            "SolarGeneration (Horizon port): 7 solar panels & helmets (1 to 262,144 FE/t). Use /solargen stats, /solargen sun, or /solargen panel <x> <y> <z>.",
        )),
        Some("stats") => {
            let mut lines = Vec::with_capacity(SolarPanelLevel::ALL.len());
            for tier in SolarPanelLevel::ALL {
                lines.push(format!(
                    "{}: {} FE/t | Transfer {} FE/t | Cap {} FE | {}",
                    tier.tier_name(),
                    tier.energy_generation(),
                    tier.max_transfer(),
                    tier.capacity(),
                    tier.armor_tier().name(),
                ));
            }
            Some(Text::literal(lines.join("\n")))
        }
        Some("sun") => {
            let cmd_dim = dimension_name_for_command(host, command.dimension);
            let (level, pos) = match source {
                CommandSource::Player { player, .. } => {
                    let lvl = player
                        .level(host)
                        .or_else(|| host.level(&cmd_dim));
                    let p = player
                        .entity()
                        .position(host)
                        .map(|v| [v[0].floor() as i32, v[1].floor() as i32 + 1, v[2].floor() as i32])
                        .unwrap_or([0, 64, 0]);
                    (lvl, p)
                }
                _ => (host.level(&cmd_dim), [0, 64, 0]),
            };
            let Some(level) = level else {
                return Some(Text::literal("SolarGeneration: no active level"));
            };
            let can_see_sky = level.can_see_sky_from_below_water(host, pos).unwrap_or(false);
            let day_time = level.day_time(host).unwrap_or(0);
            let raining = level.is_raining(host).unwrap_or(false);
            let thundering = level.is_thundering(host).unwrap_or(false);
            let angle = rules::sun_angle_from_day_time(day_time);
            let base = rules::compute_sun_intensity(
                can_see_sky,
                angle,
                SolarPanelLevel::Hardened,
                raining,
                thundering,
            );
            let ult_out = rules::current_energy_produced(
                SolarPanelLevel::Ultimate,
                can_see_sky,
                day_time,
                raining,
                thundering,
            );
            Some(Text::literal(format!(
                "Sun @ [{}, {}, {}] | day_time={} | sky={} | rain={} | thunder={} | intensity={:.0}% | ultimate={} FE/t",
                pos[0],
                pos[1],
                pos[2],
                day_time % 24_000,
                can_see_sky,
                raining,
                thundering,
                base * 100.0,
                ult_out,
            )))
        }
        Some("panel") => {
            let Some(CommandArgumentValue::BlockPos(pos)) = command.argument("pos") else {
                return Some(Text::literal("Usage: /solargen panel <x> <y> <z>"));
            };
            let cmd_dim = dimension_name_for_command(host, command.dimension);
            let level = host.level(&cmd_dim).or_else(|| match source {
                CommandSource::Player { player, .. } => player.level(host),
                _ => None,
            });
            let Some(level) = level else {
                return Some(Text::literal("SolarGeneration: no active level"));
            };
            let Some(block_key) = level.block(host, *pos) else {
                return Some(Text::literal(format!("No block loaded at {:?}", pos)));
            };
            let block_name = block_key.id(host);
            let Some(tier) = SolarPanelLevel::from_panel_id(&block_name) else {
                return Some(Text::literal(format!(
                    "Block at [{}, {}, {}] is {block_name}, not a solar panel",
                    pos[0], pos[1], pos[2]
                )));
            };
            let energy = host
                .block_entity(level, *pos)
                .and_then(|be| be.data(host))
                .map(|nbt| game::read_u32(&nbt, rules::ENERGY_NBT_KEY))
                .unwrap_or(0);
            let (raw_prod, _, _, _, _) = game::live_generation(host, level, *pos, tier);
            Some(Text::literal(rules::format_panel_status(tier, energy, raw_prod)))
        }
        Some(_) => None,
    }
}

fn declare_blocks(out: &mut Vec<Block>) {
    for tier in SolarPanelLevel::ALL {
        let mut block = Block::new(tier.panel_id(), "minecraft:iron_block");
        block.properties.hardness = Some(1.5);
        block.properties.explosion_resistance = Some(6.0);
        block.properties.requires_tool = Some(true);
        block.properties.occludes = Some(false);
        block.properties.sounds = Some("minecraft:iron_block".to_owned());
        let shapes = solar_panel_block_shapes();
        block.shapes = Some(shapes.clone());
        block.collision_shapes = Some(shapes);
        block
            .state_properties
            .insert("waterlogged".to_owned(), BlockStateProperty::Boolean);
        block
            .default_state
            .insert("waterlogged".to_owned(), "false".to_owned());
        out.push(block);
    }
}

fn declare_items(out: &mut Vec<Item>) {
    for item_path in rules::COMPONENT_ITEMS {
        out.push(Item::new(
            format!("{}:{item_path}", rules::MOD_ID),
            "minecraft:iron_ingot",
        ));
    }
    for tier in SolarPanelLevel::ALL {
        out.push(Item::new(tier.core_id(), "minecraft:iron_ingot"));

        let armor = tier.armor_tier();
        let mut helmet = Item::new(tier.helmet_id(), armor.helmet_template());
        helmet.max_stack_size = Some(1);
        let mut equippable = Compound::new();
        equippable.insert("slot".into(), Tag::String("head".into()));
        equippable.insert("asset_id".into(), Tag::String(tier.helmet_id().into()));
        equippable.insert(
            "equip_sound".into(),
            Tag::String(armor.equip_sound().into()),
        );
        helmet
            .components
            .push(("minecraft:equippable".to_owned(), Some(Tag::Compound(equippable))));
        out.push(helmet);
    }
}

#[mod_api::horizon_mod]
impl Hooks for Solargeneration {
    fn blocks(&self, _ctx: &RegistrationContext, event: &mut BlocksEvent<'_>) {
        declare_blocks(event.blocks);
    }

    fn items(&self, _ctx: &RegistrationContext, event: &mut ItemsEvent<'_>) {
        declare_items(event.items);
    }

    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        for tier in SolarPanelLevel::ALL {
            let panel_item = r.item_key(tier.panel_id());
            let helmet_item = r.item_key(tier.helmet_id());

            let be_type = r
                .block_entity_type(tier.panel_path())
                .blocks(&[tier.panel_id()])
                .build();
            let _ = r.block_entity_part(&be_type, SolarPanelPart { tier });


            r.item_part(panel_item, SolarPanelItemPart { tier });
            r.item_part(helmet_item, SolarHelmetPart { tier });
            r.item_capability(&ITEM_ENERGY, tier.helmet_id(), move |_, place| {
                Some(Box::new(game::HelmetEnergyHandler {
                    place: place.clone(),
                    tier,
                }))
            });
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match run_command(host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(line);
                Flow::Cancel
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_all_blocks_items_and_commands_cleanly() {
        let entries = vec![ModEntry::new("solargeneration", Box::new(Solargeneration::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));

            let mut block_list = Vec::new();
            declare_blocks(&mut block_list);
            assert_eq!(block_list.len(), 7);
            for (b, tier) in block_list.iter().zip(SolarPanelLevel::ALL) {
                assert_eq!(b.id, tier.panel_id());
                assert_eq!(b.properties.hardness, Some(1.5));
                assert_eq!(b.properties.explosion_resistance, Some(6.0));
                assert_eq!(b.properties.requires_tool, Some(true));
                assert_eq!(b.properties.occludes, Some(false));
                assert!(b.state_properties.contains_key("waterlogged"));
                assert_eq!(b.shapes.as_ref().and_then(|s| s.default.as_ref()).map(Vec::len), Some(7));
            }

            let mut item_list = Vec::new();
            declare_items(&mut item_list);
            // 2 component items + 7 cores + 7 helmets = 16 standalone items (+7 block items = 23 total)
            assert_eq!(item_list.len(), 16);
            assert!(item_list.iter().any(|i| i.id == "solargeneration:lapis_shard"));
            assert!(item_list.iter().any(|i| i.id == "solargeneration:photovoltaic_cell"));
            for tier in SolarPanelLevel::ALL {
                assert!(item_list.iter().any(|i| i.id == tier.core_id()));
                let helmet = item_list.iter().find(|i| i.id == tier.helmet_id()).unwrap();
                assert_eq!(helmet.template, tier.armor_tier().helmet_template());
                assert_eq!(helmet.max_stack_size, Some(1));
            }

            let mod_ref = Solargeneration::default();
            let mut cmds = Vec::new();
            let mut cmd_ev = RegisterCommandsEvent {
                commands: &mut cmds,
            };
            mod_ref.register_commands(&mut host, &mut cmd_ev);
            assert_eq!(cmds.len(), COMMANDS.len());
        });
    }

    #[test]
    fn battery_and_components_helpers_round_trip() {
        let comp = game::energy_components_compound(420, 1_000);
        let Some(Tag::Compound(custom)) = comp.get(&"minecraft:custom_data".into()) else {
            panic!("missing minecraft:custom_data");
        };
        assert_eq!(game::read_u32(custom, rules::ITEM_ENERGY_KEY), 420);

        let mut bat = rules::SolarPanelBattery::for_level(SolarPanelLevel::Leadstone);
        bat.generate_power(750);
        assert_eq!(bat.extract(100), 2);
        assert_eq!(bat.energy(), 748);
        assert_eq!(bat.percent(), 74);
    }

    #[cfg(any())] // ABI 1 testing host has no custom NBT storage or component collection hook.
    #[test]
    fn block_entity_collect_components_returns_energy_only_when_nonzero() {
        let part = SolarPanelPart {
            tier: SolarPanelLevel::Hardened,
        };
        let empty = ModBlockEntity::new(
            SolarPanelLevel::Hardened.panel_id().into(),
            Default::default(),
        );
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);
        let mut ev_empty = BlockEntityCollectComponentsEvent {
            pos: [0, 64, 0],
            level,
            entity: &empty,
        };
        assert!(part.block_entity_collect_components(&mut ev_empty).is_none());

        let mut full = ModBlockEntity::new(
            SolarPanelLevel::Hardened.panel_id().into(),
            Default::default(),
        );
        let mut nbt = Compound::new();
        nbt.insert(rules::ENERGY_NBT_KEY.into(), Tag::Int(2_500));
        full.merge_update_tag(&nbt);
        let mut ev_full = BlockEntityCollectComponentsEvent {
            pos: [0, 64, 0],
            level,
            entity: &full,
        };
        let got = part.block_entity_collect_components(&mut ev_full).unwrap();
        let Some(Tag::Compound(custom)) = got.get(&"minecraft:custom_data".into()) else {
            panic!("expected custom_data");
        };
        assert_eq!(game::read_u32(&custom, rules::ITEM_ENERGY_KEY), 2_500);
    }

    #[test]
    fn block_entity_ticks_enabled() {
        let entries = vec![ModEntry::new("solargeneration", Box::new(Solargeneration::default()))];
        testing::with_mods(entries.into(), || {
            let host = FakeHost::new();
            let part = SolarPanelPart {
                tier: SolarPanelLevel::Leadstone,
            };
            let mut ev = BlockEntityTicksEvent {
                block: SolarPanelLevel::Leadstone.panel_id(),
                ticks: false,
            };
            part.block_entity_ticks(&host, &mut ev);
            assert!(ev.ticks);
        });
    }

    #[cfg(any())] // ABI 1 testing host has no custom NBT storage or component collection hook.
    #[test]
    fn panel_energy_handler_is_extract_only_and_rate_limited() {
        use mod_api::prelude::EntitiesHost;
        let entries = vec![ModEntry::new("solargeneration", Box::new(Solargeneration::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let pos = [4, 64, 4];
            let mut data = Compound::new();
            data.insert(rules::ENERGY_NBT_KEY.into(), Tag::Int(100));
            host.level
                .block_entity(pos)
                .of_type(SolarPanelLevel::Hardened.panel_id())
                .data = data;

            let level = EntitiesHost::level(&host, "minecraft:overworld").unwrap();
            let handler = game::PanelEnergyHandler {
                at: BlockSide {
                    level,
                    pos,
                    side: None,
                },
                tier: SolarPanelLevel::Hardened,
            };
            assert_eq!(handler.amount(&mut host), 100);
            assert_eq!(handler.capacity(&mut host), 8_000);

            // External insert is always refused
            let inserted = host
                .transaction(|h, tx| Ok::<u32, ()>(handler.insert(h, tx, 500)))
                .unwrap();
            assert_eq!(inserted, 0);
            assert_eq!(handler.amount(&mut host), 100);

            // Extract is capped by Hardened max_transfer (16 FE/t)
            let extracted = host
                .transaction(|h, tx| Ok::<u32, ()>(handler.extract(h, tx, 50)))
                .unwrap();
            assert_eq!(extracted, 16);
            assert_eq!(handler.amount(&mut host), 84);
        });
    }

    #[test]
    fn push_panel_energy_transfers_to_adjacent_battery_and_skips_up() {
        use mod_api::prelude::EntitiesHost;
        use mod_api::testing::FakeBattery;
        let entries = vec![ModEntry::new("solargeneration", Box::new(Solargeneration::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let panel = [0, 64, 0];
            let above = [0, 65, 0];
            let east = [1, 64, 0];

            host.level.block_entity(above).energy = Some(FakeBattery::new(0, 1_000));
            host.level.block_entity(east).energy = Some(FakeBattery::new(0, 1_000));

            let level = EntitiesHost::level(&host, "minecraft:overworld").unwrap();
            let mut bat = rules::SolarPanelBattery::with_energy(SolarPanelLevel::Redstone, 500);
            let sent = game::push_panel_energy(&mut host, level, panel, SolarPanelLevel::Redstone, &mut bat);

            // Redstone max_transfer = 128 FE/t; UP must remain 0, EAST receives 128
            assert_eq!(sent, 128);
            assert_eq!(bat.energy(), 372);
            assert_eq!(host.level.block_entity_at(above).unwrap().energy.as_ref().unwrap().amount, 0);
            assert_eq!(host.level.block_entity_at(east).unwrap().energy.as_ref().unwrap().amount, 128);
        });
    }

    #[test]
    fn solargen_command_info_and_stats_return_expected_text() {
        let entries = vec![ModEntry::new("solargeneration", Box::new(Solargeneration::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let console = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };
            let info = run_command(
                &mut host,
                &console,
                &CommandInvocation::new(
                    vec!["solargen".into(), "info".into()],
                    Vec::new(),
                    DimensionKey::OVERWORLD,
                    [0.0, 64.0, 0.0],
                ),
            );
            assert!(info.is_some());

            let stats = run_command(
                &mut host,
                &console,
                &CommandInvocation::new(
                    vec!["solargen".into(), "stats".into()],
                    Vec::new(),
                    DimensionKey::OVERWORLD,
                    [0.0, 64.0, 0.0],
                ),
            )
            .unwrap();
            let stats_str = format!("{stats:?}");
            assert!(stats_str.contains("leadstone: 1 FE/t"));
            assert!(stats_str.contains("ultimate: 262144 FE/t"));

            // Unrelated command returns None so other mods/vanilla continue
            let other = run_command(
                &mut host,
                &console,
                &CommandInvocation::new(
                    vec!["say".into()],
                    Vec::new(),
                    DimensionKey::OVERWORLD,
                    [0.0, 64.0, 0.0],
                ),
            );
            assert!(other.is_none());
        });
    }

    #[test]
    fn helmet_energy_handler_round_trip_and_rate_limit() {
        use mod_api::prelude::ItemsHost;
        let entries = vec![ModEntry::new("solargeneration", Box::new(Solargeneration::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let uuid: u128 = 0x1234_5678_9abc_def0;
            let helmet_id = Identifier::from_parts(rules::MOD_ID, SolarPanelLevel::Hardened.helmet_path()).unwrap();
            host.registries.resolve_items([helmet_id.clone()]).unwrap();
            let helmet_key = ItemsHost::item_key(&host, &helmet_id).expect("hardened helmet key");
            let stack = ItemStack::new(helmet_key, 1).expect("stack");
            host.join(uuid, 1)
                .slots
                .insert(rules::HEAD_ARMOR_SLOT, stack);

            let helmet_place = ItemPlace::PlayerSlot {
                player: uuid,
                slot: rules::HEAD_ARMOR_SLOT,
            };
            let handler = game::HelmetEnergyHandler {
                place: helmet_place,
                tier: SolarPanelLevel::Hardened,
            };
            assert_eq!(handler.amount(&mut host), 0);
            assert_eq!(handler.capacity(&mut host), 8_000);

            // Hardened max_transfer is 16 FE/t
            let inserted = host
                .transaction(|h, tx| Ok::<u32, ()>(handler.insert(h, tx, 100)))
                .unwrap();
            assert_eq!(inserted, 16);
            assert_eq!(handler.amount(&mut host), 16);

            let extracted = host
                .transaction(|h, tx| Ok::<u32, ()>(handler.extract(h, tx, 10)))
                .unwrap();
            assert_eq!(extracted, 10);
            assert_eq!(handler.amount(&mut host), 6);

            let extracted_rest = host
                .transaction(|h, tx| Ok::<u32, ()>(handler.extract(h, tx, 50)))
                .unwrap();
            assert_eq!(extracted_rest, 6);
            assert_eq!(handler.amount(&mut host), 0);
        });
    }

    #[test]
    fn solargen_panel_command_usage_and_unloaded_handling() {
        let entries = vec![ModEntry::new("solargeneration", Box::new(Solargeneration::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let console = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };

            let usage = run_command(
                &mut host,
                &console,
                &CommandInvocation::new(
                    vec!["solargen".into(), "panel".into()],
                    Vec::new(),
                    DimensionKey::OVERWORLD,
                    [0.0, 100.0, 0.0],
                ),
            )
            .unwrap();
            assert!(format!("{usage:?}").contains("Usage: /solargen panel"));

            let unloaded = run_command(
                &mut host,
                &console,
                &CommandInvocation::new(
                    vec!["solargen".into(), "panel".into()],
                    vec![CommandArgument::new(
                        "pos".into(),
                        CommandArgumentValue::BlockPos([2, 100, 0]),
                    )],
                    DimensionKey::OVERWORLD,
                    [0.0, 100.0, 0.0],
                ),
            )
            .unwrap();
            assert!(format!("{unloaded:?}").contains("No block loaded"));

            // Also verify run_mod_command returns Flow::Cancel for handled commands
            let cmd = CommandInvocation::new(
                vec!["solargen".into(), "info".into()],
                Vec::new(),
                DimensionKey::OVERWORLD,
                [0.0, 100.0, 0.0],
            );
            let mut ev = RunModCommandEvent {
                source: &console,
                command: &cmd,
                cancelled: false,
            };
            assert_eq!(Solargeneration::default().run_mod_command(&mut host, &mut ev), Flow::Cancel);
        });
    }

    #[test]
    fn block_entity_tick_pushes_to_adjacent_and_updates_nbt() {
        use mod_api::prelude::EntitiesHost;
        use mod_api::testing::FakeBattery;
        let entries = vec![ModEntry::new("solargeneration", Box::new(Solargeneration::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let pos = [3, 100, 3];
            let below = [3, 99, 3];
            host.level.block_entity(below).energy = Some(FakeBattery::new(0, 10_000));
            let level = EntitiesHost::level(&host, "minecraft:overworld").unwrap();

            // Tick 1: starts at 1000, generates 1000 (=2000), pushes 1024 DOWN -> 976 left
            let mut nbt = Compound::new();
            nbt.insert(rules::ENERGY_NBT_KEY.into(), Tag::Int(1_000));
            let reply =
                tick_panel_with_generation(&mut host, level, pos, SolarPanelLevel::Signalum, &mut nbt, 1_000);
            assert_eq!(reply, BlockEntityTickReply::Changed);
            assert_eq!(game::read_u32(&nbt, rules::ENERGY_NBT_KEY), 976);
            assert_eq!(game::read_u32(&nbt, rules::LAST_ENERGY_NBT_KEY), 976);
            assert_eq!(game::read_u32(&nbt, rules::LAST_PRODUCTION_NBT_KEY), 1_000);
            assert_eq!(
                host.level
                    .block_entity_at(below)
                    .unwrap()
                    .energy
                    .as_ref()
                    .unwrap()
                    .amount,
                1_024
            );

            // Tick 2: no generation drains remaining 976 FE
            let reply2 =
                tick_panel_with_generation(&mut host, level, pos, SolarPanelLevel::Signalum, &mut nbt, 0);
            assert_eq!(reply2, BlockEntityTickReply::Changed);
            assert_eq!(game::read_u32(&nbt, rules::ENERGY_NBT_KEY), 0);
            assert_eq!(game::read_u32(&nbt, rules::LAST_PRODUCTION_NBT_KEY), 0);

            // Tick 3: empty & 0 generation is Unchanged
            let reply3 =
                tick_panel_with_generation(&mut host, level, pos, SolarPanelLevel::Signalum, &mut nbt, 0);
            assert_eq!(reply3, BlockEntityTickReply::Unchanged);
        });
    }

    #[test]
    fn item_bar_and_write_item_energy_preserve_other_custom_data() {
        use mod_api::prelude::ItemsHost;
        let entries = vec![ModEntry::new("solargeneration", Box::new(Solargeneration::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let ult_id = Identifier::from_parts(rules::MOD_ID, SolarPanelLevel::Ultimate.helmet_path()).unwrap();
            host.registries.resolve_items([ult_id.clone()]).unwrap();
            let ult_key = ItemsHost::item_key(&host, &ult_id).expect("ultimate helmet key");
            let mut stack = ItemStack::new(ult_key, 1).expect("stack");
            let mut custom = Compound::new();
            custom.insert("other_mod:flag".into(), Tag::Byte(1));
            let _ = stack.set(&game::Nbt("minecraft:custom_data"), Tag::Compound(custom));

            game::write_item_energy(&mut stack, 131_072_000, SolarPanelLevel::Ultimate.capacity());
            assert_eq!(
                game::read_item_energy(&stack, SolarPanelLevel::Ultimate.capacity()),
                131_072_000
            );
            let Some(Tag::Compound(after)) = stack.get(&game::Nbt("minecraft:custom_data")) else {
                panic!("missing custom_data");
            };
            assert_eq!(after.get(&"other_mod:flag".into()), Some(&Tag::Byte(1)));

            let part = SolarHelmetPart {
                tier: SolarPanelLevel::Ultimate,
            };
            let mut bar = None;
            let mut ev = ItemBarEvent {
                stack: &stack,
                bar: &mut bar,
            };
            part.item_bar(&host, &mut ev);
            assert_eq!(bar, Some((7, 0xFFFF00)));
        });
    }
}
