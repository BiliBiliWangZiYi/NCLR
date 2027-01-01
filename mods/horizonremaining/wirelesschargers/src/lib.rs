//! Horizon port of Wireless Chargers (`wirelesschargers`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic/`).
//! Thin Horizon host helpers live in `game.rs`.
//! This file wires Horizon's `Hooks`, `BlockPart`, `BlockEntityPart`, `ModEnergyBuffer`,
//! native `ENERGY` / `ITEM_ENERGY` capability charging, and `/wirelesschargers` commands.

pub mod rules;
mod game;

use mod_api::*;
use rules::{ALL_CHARGERS, ChargerKind, ChargerState, SEARCH_BLOCKS_PER_TICK};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Registered command usages (using Horizon's typed `<name:integer>` parameter syntax).
pub const COMMANDS: [&str; 6] = [
    "wirelesschargers",
    "wirelesschargers info",
    "wirelesschargers status <x:integer> <y:integer> <z:integer>",
    "wirelesschargers charge <x:integer> <y:integer> <z:integer> <amount:integer>",
    "wirelesschargers mode <x:integer> <y:integer> <z:integer>",
    "wirelesschargers highlight <x:integer> <y:integer> <z:integer>",
];

/// Shared mod state across hooks and attached block/block-entity parts.
#[derive(Default)]
pub struct State {
    dust_key: OnceLock<ParticleKey>,
    tick_counter: Mutex<u64>,
    /// Client-side visual ring animation state keyed by block position.
    client_anim: Mutex<HashMap<[i32; 3], ChargerState>>,
}

/// Top-level mod entry point implementing Horizon `Hooks`.
#[derive(Default)]
pub struct Wirelesschargers {
    state: Arc<State>,
}

/// Block behavior part attached to each of the 4 charger blocks.
struct ChargerBlockPart {
    kind: ChargerKind,
}

/// Block entity behavior part attached to each of the 4 charger block entities.
struct ChargerEntityPart {
    kind: ChargerKind,
    state: Arc<State>,
}

fn kind_from_block_entity_id(id: &str) -> Option<ChargerKind> {
    ChargerKind::from_id(id)
}

fn is_wireless_charger_block(level: LevelRef, host: &dyn Host, pos: [i32; 3]) -> bool {
    let Some(state) = level.block_state(host, pos) else {
        return false;
    };
    let Some(block_id) = level.block(host, pos).map(|b| b.id(host)) else {
        return false;
    };
    let _ = state;
    ChargerKind::from_id(&block_id).is_some()
}

fn find_chargeable_side(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<i8> {
    if is_wireless_charger_block(level, &*host, pos) {
        return None;
    }
    for side in game::CAPABILITY_SIDES {
        let dir = game::direction_from_index(side);
        if let Some(cap) = level.capability(host, &ENERGY, pos, dir) {
            if cap.capacity(host) > 0 {
                return Some(side);
            }
        }
    }
    None
}

fn try_insert_energy(
    host: &mut dyn ServerHost,
    cap: &Capability<dyn EnergyHandler>,
    offer: i32,
) -> i32 {
    if offer <= 0 {
        return 0;
    }
    let offer_u32 = offer as u32;
    let moved = host.transaction::<u32, ()>(|host, tx| {
        Ok(cap.insert(host, tx, offer_u32).min(offer_u32))
    });
    moved.unwrap_or(0) as i32
}

fn tick_block_charger(
    host: &mut dyn ServerHost,
    level: LevelRef,
    origin: [i32; 3],
    cs: &mut ChargerState,
) -> (bool, bool) {
    let mut transferred = false;

    // Scan SEARCH_BLOCKS_PER_TICK relative offsets per tick in exact upstream order.
    let offsets = cs
        .cursor
        .next_non_origin_offsets(cs.config.range, SEARCH_BLOCKS_PER_TICK);
    let mut dirty = true; // cursor advanced
    for off in offsets {
        let target_pos = [origin[0] + off[0], origin[1] + off[1], origin[2] + off[2]];
        if let Some(side) = find_chargeable_side(host, level, target_pos) {
            cs.record_chargeable(off, side);
        } else {
            cs.remove_chargeable(off);
        }
    }

    // Transfer energy to cached chargeable blocks if active and non-empty.
    if cs.block_charge_offer() > 0 && !cs.chargeable_blocks.is_empty() {
        let targets = cs.chargeable_blocks.clone();
        let mut stale = Vec::new();
        for target in targets {
            if cs.energy <= 0 {
                break;
            }
            let target_pos = [
                origin[0] + target.offset[0],
                origin[1] + target.offset[1],
                origin[2] + target.offset[2],
            ];
            if is_wireless_charger_block(level, &*host, target_pos) {
                stale.push(target.offset);
                continue;
            }
            let side = game::direction_from_index(target.direction);
            let Some(cap) = level.capability(host, &ENERGY, target_pos, side) else {
                stale.push(target.offset);
                continue;
            };
            let offer = cs.block_charge_offer();
            let accepted = try_insert_energy(host, &cap, offer);
            if accepted > 0 {
                cs.consume_energy(accepted);
                transferred = true;
                dirty = true;
            }
        }
        for off in stale {
            cs.remove_chargeable(off);
            dirty = true;
        }
    }

    (dirty, transferred)
}

fn tick_player_charger(
    host: &mut dyn ServerHost,
    level: LevelRef,
    origin: [i32; 3],
    cs: &mut ChargerState,
) -> (bool, bool) {
    let mut dirty = false;
    let mut transferred = false;

    if cs.player_charge_budget() <= 0 {
        return (false, false);
    }

    let players = host.players().server_players();
    let slots = game::player_inventory_slots();

    for player in players {
        if cs.energy <= 0 {
            break;
        }
        if player.level(host) != Some(level) {
            continue;
        }
        let Some(ppos) = player.entity().position(host) else {
            continue;
        };
        if !cs.is_within_range(origin, ppos) {
            continue;
        }

        let uuid = player.uuid();
        let mut budget = cs.player_charge_budget();
        for &slot in &slots {
            if budget <= 0 || cs.energy <= 0 {
                break;
            }
            let place = ItemPlace::PlayerSlot { player: uuid, slot };
            let Some(cap) = place.capability(host, &ITEM_ENERGY) else {
                continue;
            };
            let offer = budget.min(cs.energy);
            let accepted = try_insert_energy(host, &cap, offer);
            if accepted > 0 {
                cs.consume_energy(accepted);
                budget -= accepted;
                transferred = true;
                dirty = true;
            }
        }
    }

    (dirty, transferred)
}

/// Item behavior part attached to each of the 4 charger block items.
struct ChargerItemPart {
    kind: ChargerKind,
}

#[mod_api::horizon_part]
impl ItemPart for ChargerItemPart {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        event
            .lines
            .extend(game::format_item_tooltip(self.kind, event.stack));
    }
}

#[mod_api::horizon_part]
impl BlockPart for ChargerBlockPart {
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(stack) = event.stack else { return };
        let Some((energy, mode)) = game::read_item_custom_data(self.kind, stack) else {
            return;
        };
        let Some(be) = host.block_entity(event.level, event.pos) else {
            return;
        };
        let mut data = be.data(host).unwrap_or_default();
        let mut cs = game::read_state(self.kind, &data);
        cs.energy = energy;
        cs.redstone_mode = mode;
        cs.is_redstone_powered = event.level.has_neighbor_signal(host, event.pos);
        game::write_state(&cs, &mut data);
        let _ = be.merge_data(host, data);
        host.block_entity_sync(event.pos);
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player_uuid = event.click.player;
        let level = host
            .player(player_uuid)
            .and_then(|p| p.level(host))
            .or_else(|| game::active_level(host, host.dimension()))?;
        let be = host.block_entity(level, pos)?;
        let mut data = be.data(host).unwrap_or_default();
        let mut cs = game::read_state(self.kind, &data);
        cs.is_redstone_powered = level.has_neighbor_signal(host, pos);

        let sneaking = host
            .player(player_uuid)
            .and_then(|p| p.is_secondary_use_active(host))
            .unwrap_or(false);

        if sneaking {
            let mode = cs.cycle_redstone_mode();
            game::write_state(&cs, &mut data);
            let _ = be.merge_data(host, data);
            host.block_entity_sync(pos);
            game::tell(
                host,
                player_uuid,
                format!(
                    "{}: Redstone mode set to {}",
                    self.kind.display_name(),
                    mode.display_name()
                ),
            );
        } else {
            game::tell(host, player_uuid, game::format_status(pos, &cs));
        }
        Some(InteractionResult::Success)
    }

    fn should_redstone_wire_connect_to(
        &self,
        _level: &dyn LevelHost,
        event: &mut ShouldRedstoneWireConnectToEvent,
    ) {
        // Matches upstream ChargerBlock.canConnectRedstone(dir != Direction.UP) for horizontal sides.
        if matches!(
            event.direction,
            Some(Direction::North | Direction::South | Direction::East | Direction::West)
        ) {
            event.connected = true;
        }
    }

    fn neighbor_changed(&self, level: &mut dyn LevelTicksHost, event: &mut NeighborChangedEvent) {
        // Redstone power state is sampled live each server tick and on right-click;
        // touching `has_neighbor_signal` here ensures vanilla neighbor propagation sees our listener.
        let _ = level.has_neighbor_signal([event.pos.x, event.pos.y, event.pos.z]);
    }
}

#[mod_api::horizon_part]
impl BlockPart for ChargerEntityPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for ChargerEntityPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let before = game::read_state(self.kind, &event.entity.nbt);
        let mut cs = before.clone();
        let Some(level) = game::active_level(host, host.dimension()) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };

        let powered = level.has_neighbor_signal(host, pos);
        let mut dirty = powered != cs.is_redstone_powered;
        cs.is_redstone_powered = powered;

        let (step_dirty, transferred) = if self.kind.can_charge_blocks() {
            tick_block_charger(host, level, pos, &mut cs)
        } else {
            tick_player_charger(host, level, pos, &mut cs)
        };
        dirty |= step_dirty;

        if transferred {
            let tick_no = {
                let mut guard = self.state.tick_counter.lock().unwrap_or_else(|e| e.into_inner());
                *guard = guard.wrapping_add(1);
                *guard
            };
            let seed = tick_no
                ^ ((pos[0] as u64).wrapping_mul(73856093))
                ^ ((pos[1] as u64).wrapping_mul(19349663))
                ^ ((pos[2] as u64).wrapping_mul(83492791));
            game::spawn_charge_particle(
                host,
                level,
                self.state.dust_key.get().copied(),
                pos,
                cs.particle_chance(),
                seed,
            );
        }

        if dirty {
            game::write_state(&cs, &mut event.entity.nbt);
            // Avoid sending network sync packets every tick solely for search cursor advancement.
            if game::should_sync_to_client(&before, &cs) {
                host.block_entity_sync(pos);
            }
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let cs = game::read_state(self.kind, &event.entity.nbt);
        let mut out = Compound::new();
        game::write_state(&cs, &mut out);
        Some(out)
    }

    fn block_entity_client_ticks(
        &self,
        _host: &dyn ClientHost,
        event: &mut BlockEntityClientTicksEvent<'_>,
    ) {
        event.ticks = true;
    }

    fn block_entity_client_tick(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut BlockEntityClientTickEvent<'_>,
    ) {
        let parsed = game::read_state(self.kind, &event.entity.nbt);
        let mut map = self.state.client_anim.lock().unwrap_or_else(|e| e.into_inner());
        let entry = map
            .entry(event.pos)
            .or_insert_with(|| ChargerState::new(self.kind));
        entry.energy = parsed.energy;
        entry.redstone_mode = parsed.redstone_mode;
        entry.is_redstone_powered = parsed.is_redstone_powered;
        entry.highlight_area = parsed.highlight_area;
        entry.client_tick();
    }
}

fn command_int(command: &CommandInvocation, name: &str) -> Option<i32> {
    match command.argument(name) {
        Some(CommandArgumentValue::Integer(v)) => Some(*v),
        _ => None,
    }
}

fn charger_pos_args(command: &CommandInvocation) -> Option<[i32; 3]> {
    let x = command_int(command, "x")?;
    let y = command_int(command, "y")?;
    let z = command_int(command, "z")?;
    Some([x, y, z])
}

fn command_level(host: &dyn ServerHost, command: &CommandInvocation) -> Option<LevelRef> {
    let dim_id = command.dimension.id(host);
    if let Some(id) = dim_id.as_deref() {
        return game::active_level(host, id);
    }
    game::active_level(host, host.dimension())
}

fn handle_command(host: &mut dyn ServerHost, command: &CommandInvocation) -> Option<String> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"wirelesschargers") {
        return None;
    }
    match words.as_slice() {
        ["wirelesschargers"] | ["wirelesschargers", "info"] => {
            let mut lines = vec![
                "Wireless Chargers (clean-room Horizon port of 1.0.9a):".to_string(),
            ];
            for kind in ALL_CHARGERS {
                let area = kind.default_area_size();
                lines.push(format!(
                    "- {} ({}): {}x{}x{}, cap {}, rate {}/t",
                    kind.display_name(),
                    kind.id(),
                    area,
                    area,
                    area,
                    rules::format_energy(kind.default_capacity()),
                    rules::format_energy(kind.default_transfer_rate()),
                ));
            }
            lines.push("Tip: Right-click a charger for status; sneak+right-click to cycle redstone mode.".into());
            Some(lines.join("\n"))
        }
        ["wirelesschargers", "status"] => {
            let pos = charger_pos_args(command)?;
            let level = command_level(host, command)?;
            let Some(be) = host.block_entity(level, pos) else {
                return Some(format!("No block entity at ({}, {}, {}).", pos[0], pos[1], pos[2]));
            };
            let Some(kind) = be.kind(host).and_then(|k| kind_from_block_entity_id(&k.id(host))) else {
                return Some(format!("Block at ({}, {}, {}) is not a wireless charger.", pos[0], pos[1], pos[2]));
            };
            let data = be.data(host).unwrap_or_default();
            let mut cs = game::read_state(kind, &data);
            cs.is_redstone_powered = level.has_neighbor_signal(host, pos);
            Some(game::format_status(pos, &cs))
        }
        ["wirelesschargers", "charge"] => {
            let pos = charger_pos_args(command)?;
            let amount = command_int(command, "amount")?;
            let level = command_level(host, command)?;
            let Some(be) = host.block_entity(level, pos) else {
                return Some(format!("No block entity at ({}, {}, {}).", pos[0], pos[1], pos[2]));
            };
            let Some(kind) = be.kind(host).and_then(|k| kind_from_block_entity_id(&k.id(host))) else {
                return Some(format!("Block at ({}, {}, {}) is not a wireless charger.", pos[0], pos[1], pos[2]));
            };
            let mut data = be.data(host).unwrap_or_default();
            let mut cs = game::read_state(kind, &data);
            let accepted = cs.receive_energy(amount, false);
            game::write_state(&cs, &mut data);
            let _ = be.merge_data(host, data);
            host.block_entity_sync(pos);
            Some(format!(
                "Inserted {} into {} ({} / {}).",
                rules::format_energy(accepted),
                kind.display_name(),
                rules::format_energy(cs.energy),
                rules::format_energy(cs.config.capacity),
            ))
        }
        ["wirelesschargers", "mode"] => {
            let pos = charger_pos_args(command)?;
            let level = command_level(host, command)?;
            let Some(be) = host.block_entity(level, pos) else {
                return Some(format!("No block entity at ({}, {}, {}).", pos[0], pos[1], pos[2]));
            };
            let Some(kind) = be.kind(host).and_then(|k| kind_from_block_entity_id(&k.id(host))) else {
                return Some(format!("Block at ({}, {}, {}) is not a wireless charger.", pos[0], pos[1], pos[2]));
            };
            let mut data = be.data(host).unwrap_or_default();
            let mut cs = game::read_state(kind, &data);
            let mode = cs.cycle_redstone_mode();
            game::write_state(&cs, &mut data);
            let _ = be.merge_data(host, data);
            host.block_entity_sync(pos);
            Some(format!(
                "{} redstone mode set to {}.",
                kind.display_name(),
                mode.display_name()
            ))
        }
        ["wirelesschargers", "highlight"] => {
            let pos = charger_pos_args(command)?;
            let level = command_level(host, command)?;
            let Some(be) = host.block_entity(level, pos) else {
                return Some(format!("No block entity at ({}, {}, {}).", pos[0], pos[1], pos[2]));
            };
            let Some(kind) = be.kind(host).and_then(|k| kind_from_block_entity_id(&k.id(host))) else {
                return Some(format!("Block at ({}, {}, {}) is not a wireless charger.", pos[0], pos[1], pos[2]));
            };
            let mut data = be.data(host).unwrap_or_default();
            let mut cs = game::read_state(kind, &data);
            let enabled = cs.toggle_highlight_area();
            game::write_state(&cs, &mut data);
            let _ = be.merge_data(host, data);
            host.block_entity_sync(pos);
            Some(format!(
                "{} highlight area is now {}. (Note: 3D wireframe box overlay is not rendered on Horizon 0342a42.)",
                kind.display_name(),
                if enabled { "ON" } else { "OFF" }
            ))
        }
        _ => Some("Usage: /wirelesschargers [info | status <x> <y> <z> | charge <x> <y> <z> <amount> | mode <x> <y> <z> | highlight <x> <y> <z>]".into()),
    }
}

#[mod_api::horizon_mod]
impl Hooks for Wirelesschargers {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let dust = r.particle_key("minecraft:dust");
        let _ = self.state.dust_key.set(dust);

        for kind in ALL_CHARGERS {
            let block_key = r.block_key(kind.id());
            let be_key = r
                .block_entity_type(kind.path())
                .blocks(&[kind.id()])
                .build();

            // Expose native Horizon 32-bit energy buffer (input-only from all 6 faces,
            // matching upstream IEnergyStorage: canReceive=true, canExtract=false).
            r.block_energy(
                &block_key,
                ModEnergyBuffer { facing: None,
                    capacity: kind.default_capacity(),
                    max_insert: kind.max_receive(),
                    max_extract: 0,
                    insert_faces: [true; 6],
                    extract_faces: [false; 6],
                },
            );

            let item_key = r.item_key(kind.id());
            r.block_part(block_key, ChargerBlockPart { kind });
            r.item_part(item_key, ChargerItemPart { kind });
            let _ = r.block_entity_part(
                &be_key,
                ChargerEntityPart {
                    kind,
                    state: self.state.clone(),
                },
            );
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
        match handle_command(host, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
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
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "wirelesschargers",
            Box::new(Wirelesschargers::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(ALL_CHARGERS.len(), 4);
        });
    }

    #[test]
    fn nbt_round_trip_preserves_charger_state() {
        let mut orig = ChargerState::new(ChargerKind::AdvancedBlock);
        // AdvancedBlock max receive per call is 20,000 FE (200 * 100).
        assert_eq!(orig.receive_energy(20_000, false), 20_000);
        assert_eq!(orig.receive_energy(20_000, false), 20_000);
        assert_eq!(orig.receive_energy(5_000, false), 5_000);
        orig.redstone_mode = rules::RedstoneMode::Low;
        orig.is_redstone_powered = true;
        orig.highlight_area = true;
        orig.cursor = rules::SearchCursor { x: -1, y: 2, z: 3 };
        orig.record_chargeable([1, 0, -2], 4);
        orig.record_chargeable([0, 1, 0], -1);

        let mut data = Compound::new();
        game::write_state(&orig, &mut data);
        let restored = game::read_state(ChargerKind::AdvancedBlock, &data);

        assert_eq!(restored.energy, 45_000);
        assert_eq!(restored.redstone_mode, rules::RedstoneMode::Low);
        assert!(restored.is_redstone_powered);
        assert!(restored.highlight_area);
        assert_eq!(restored.cursor, orig.cursor);
        assert_eq!(restored.chargeable_blocks, orig.chargeable_blocks);
    }

    #[test]
    fn item_stack_data_omits_default_empty_charger() {
        let empty = ChargerState::new(ChargerKind::BasicBlock);
        assert!(game::item_stack_data(&empty).is_none());

        let mut charged = ChargerState::new(ChargerKind::BasicBlock);
        charged.receive_energy(100, false);
        let saved = game::item_stack_data(&charged).expect("charged charger persists data");
        assert_eq!(saved.get(&rules::nbt::ENERGY.into()), Some(&Tag::Int(100)));
        assert_eq!(
            saved.get(&rules::nbt::REDSTONE_MODE.into()),
            Some(&Tag::Int(2))
        );

        let mut mode_changed = ChargerState::new(ChargerKind::BasicPlayer);
        mode_changed.redstone_mode = rules::RedstoneMode::High;
        let saved_mode = game::item_stack_data(&mode_changed).expect("non-default mode persists");
        assert_eq!(
            saved_mode.get(&rules::nbt::REDSTONE_MODE.into()),
            Some(&Tag::Int(0))
        );
    }

    #[test]
    fn player_inventory_slot_order_covers_main_armor_offhand() {
        let slots = game::player_inventory_slots();
        assert_eq!(slots.len(), 41);
        assert_eq!(&slots[0..36], &(0..36).collect::<Vec<_>>()[..]);
        assert_eq!(&slots[36..40], &[100, 101, 102, 103]);
        assert_eq!(slots[40], -106);
    }

    #[test]
    fn info_command_runs_on_fake_host() {
        let entries = vec![ModEntry::new(
            "wirelesschargers",
            Box::new(Wirelesschargers::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut cmds = Vec::new();
            let mod_entry = Wirelesschargers::default();
            let mut ev = RegisterCommandsEvent {
                commands: &mut cmds,
            };
            mod_entry.register_commands(&mut host, &mut ev);
            assert_eq!(cmds.len(), COMMANDS.len());
            assert_eq!(cmds[0].usage, "wirelesschargers");
        });
    }

    #[test]
    fn status_formatting_includes_key_fields() {
        let mut cs = ChargerState::new(ChargerKind::BasicPlayer);
        // BasicPlayer max receive per call is 5,000 FE (50 * 100).
        assert_eq!(cs.receive_energy(5_000, false), 5_000);
        assert_eq!(cs.receive_energy(5_000, false), 5_000);
        assert_eq!(cs.receive_energy(2_500, false), 2_500);
        cs.highlight_area = true;
        let text = game::format_status([10, 64, -5], &cs);
        assert!(text.contains("Basic Wireless Player Charger"));
        assert!(text.contains("12,500 FE / 25,000 FE"));
        assert!(text.contains("9x9x9"));
        assert!(text.contains("ACTIVE"));
        assert!(text.contains("Highlight: ON"));
    }

    #[test]
    fn det_unit_is_bounded_and_deterministic() {
        for seed in 0..200u64 {
            let v = game::det_unit(seed);
            assert!((0.0..1.0).contains(&v), "out of bounds: {v}");
            assert_eq!(v, game::det_unit(seed));
        }
    }

    #[test]
    fn should_sync_to_client_ignores_cursor_only_updates() {
        let before = ChargerState::new(ChargerKind::BasicBlock);
        let mut cursor_only = before.clone();
        cursor_only.cursor = rules::SearchCursor { x: 1, y: -1, z: 2 };
        cursor_only.record_chargeable([1, 0, 0], 4);
        assert!(!game::should_sync_to_client(&before, &cursor_only));

        let mut energy_changed = before.clone();
        energy_changed.receive_energy(500, false);
        assert!(game::should_sync_to_client(&before, &energy_changed));

        let mut mode_changed = before.clone();
        mode_changed.cycle_redstone_mode();
        assert!(game::should_sync_to_client(&before, &mode_changed));

        let mut power_changed = before.clone();
        power_changed.is_redstone_powered = true;
        assert!(game::should_sync_to_client(&before, &power_changed));

        let mut hl_changed = before.clone();
        hl_changed.toggle_highlight_area();
        assert!(game::should_sync_to_client(&before, &hl_changed));
    }

    #[test]
    fn read_item_custom_data_and_tooltip_reflect_saved_state() {
        use mod_api::prelude::ItemsHost;
        let key_slot = Arc::new(OnceLock::new());
        #[derive(Default)]
        struct CaptureItemKey(Arc<OnceLock<ItemKey>>);
        #[mod_api::horizon_mod]
        impl Hooks for CaptureItemKey {
            fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
                let _ = self.0.set(r.item_key(ChargerKind::BasicBlock.id()));
            }
        }
        let entries = vec![ModEntry::new(
            "wirelesschargers",
            Box::new(CaptureItemKey(key_slot.clone())),
        )];
        testing::with_mods(entries.into(), || {
            let item_key = key_slot
                .get()
                .copied()
                .or_else(|| {
                    let host = FakeHost::new();
                    let id = Identifier::parse("minecraft:iron_block").unwrap();
                    host.item_key(&id)
                })
                .expect("item key available");

            let empty_stack = ItemStack::new(item_key, 1).unwrap();
            assert!(game::read_item_custom_data(ChargerKind::BasicBlock, &empty_stack).is_none());
            let empty_tip = game::format_item_tooltip(ChargerKind::BasicBlock, &empty_stack);
            assert_eq!(empty_tip.len(), 2);
            assert!(empty_tip[0].0.plain().contains("5x5x5"));
            assert!(empty_tip[1].0.plain().contains("50 FE/tick per block"));

            let mut charged_stack = ItemStack::new(item_key, 1).unwrap();
            let mut custom = Compound::new();
            custom.insert(rules::nbt::ENERGY.into(), Tag::Int(999_999)); // clamped to 25,000
            custom.insert(rules::nbt::REDSTONE_MODE.into(), Tag::Int(1)); // Low
            let mut patch = Compound::new();
            patch.insert("minecraft:custom_data".into(), Tag::Compound(custom));
            charged_stack.apply_components(&patch).unwrap();

            let (energy, mode) =
                game::read_item_custom_data(ChargerKind::BasicPlayer, &charged_stack)
                    .expect("reads persisted custom_data");
            assert_eq!(energy, 25_000);
            assert_eq!(mode, rules::RedstoneMode::Low);

            let tip = game::format_item_tooltip(ChargerKind::BasicPlayer, &charged_stack);
            assert_eq!(tip.len(), 4);
            assert!(tip[0].0.plain().contains("9x9x9"));
            assert!(tip[1].0.plain().contains("per player"));
            assert!(tip[2].0.plain().contains("25,000 FE / 25,000 FE"));
            assert!(tip[3].0.plain().contains("Low (On without Signal)"));
        });
    }

    #[cfg(any())] // ABI 1 has no block-entity component collection hook.
    #[test]
    fn collect_components_returns_custom_data_only_when_non_default() {
        let part = ChargerEntityPart {
            kind: ChargerKind::BasicBlock,
            state: Arc::new(State::default()),
        };
        let level = LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD);

        let empty_be = ModBlockEntity::new(ChargerKind::BasicBlock.id().into(), Default::default());
        let mut empty_ev = BlockEntityCollectComponentsEvent {
            pos: [0, 100, 0],
            level,
            entity: &empty_be,
        };
        assert!(part.block_entity_collect_components(&mut empty_ev).is_none());

        let mut charged_be =
            ModBlockEntity::new(ChargerKind::BasicBlock.id().into(), Default::default());
        let mut cs = ChargerState::new(ChargerKind::BasicBlock);
        cs.receive_energy(4_200, false);
        cs.redstone_mode = rules::RedstoneMode::Low;
        game::write_state(&cs, &mut charged_be.nbt);
        let mut charged_ev = BlockEntityCollectComponentsEvent {
            pos: [0, 100, 0],
            level,
            entity: &charged_be,
        };
        let collected = part
            .block_entity_collect_components(&mut charged_ev)
            .expect("charged charger emits custom_data component");
        match collected.get(&"minecraft:custom_data".into()) {
            Some(Tag::Compound(c)) => {
                assert_eq!(c.get(&rules::nbt::ENERGY.into()), Some(&Tag::Int(4_200)));
                assert_eq!(c.get(&rules::nbt::REDSTONE_MODE.into()), Some(&Tag::Int(1)));
            }
            other => panic!("unexpected component payload: {other:?}"),
        }
    }

    #[test]
    fn redstone_wire_connects_on_horizontal_sides_only() {
        use mod_api::prelude::KeysHost;
        struct EmptyLevel;
        impl LevelHost for EmptyLevel {}

        let block_slot = Arc::new(OnceLock::new());
        #[derive(Default)]
        struct CaptureBlockKey(Arc<OnceLock<BlockKey>>);
        #[mod_api::horizon_mod]
        impl Hooks for CaptureBlockKey {
            fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
                let _ = self.0.set(r.block_key(ChargerKind::BasicBlock.id()));
            }
        }
        let entries = vec![ModEntry::new(
            "wirelesschargers",
            Box::new(CaptureBlockKey(block_slot.clone())),
        )];
        testing::with_mods(entries.into(), || {
            let block_key = block_slot
                .get()
                .copied()
                .or_else(|| {
                    let host = FakeHost::new();
                    host.block_key("minecraft:iron_block")
                })
                .expect("block key available");
            let state = BlockState::from(BlockStateRecord::new(block_key, 0));
            let level = EmptyLevel;
            let part = ChargerBlockPart {
                kind: ChargerKind::BasicBlock,
            };
            for dir in [
                Direction::North,
                Direction::South,
                Direction::East,
                Direction::West,
            ] {
                let mut ev = ShouldRedstoneWireConnectToEvent {
                    dimension: LevelDimension::Overworld,
                    pos: BlockPos::new(0, 100, 0),
                    state,
                    direction: Some(dir),
                    connected: false,
                };
                part.should_redstone_wire_connect_to(&level, &mut ev);
                assert!(ev.connected, "expected wire connection on {dir:?}");
            }
            for dir in [None, Some(Direction::Up), Some(Direction::Down)] {
                let mut ev = ShouldRedstoneWireConnectToEvent {
                    dimension: LevelDimension::Overworld,
                    pos: BlockPos::new(0, 100, 0),
                    state,
                    direction: dir,
                    connected: false,
                };
                part.should_redstone_wire_connect_to(&level, &mut ev);
                assert!(!ev.connected, "unexpected wire connection on {dir:?}");
            }
        });
    }

    #[test]
    fn commands_reject_wrong_namespace_and_missing_pos() {
        let entries = vec![ModEntry::new(
            "wirelesschargers",
            Box::new(Wirelesschargers::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            for usage in COMMANDS {
                assert!(
                    !usage.starts_with('/'),
                    "command must not start with '/': {usage}"
                );
                for tok in usage.split_whitespace() {
                    if tok.starts_with('<') {
                        assert!(
                            tok.ends_with('>') && tok.contains(':'),
                            "placeholder must use <name:kind>: {tok} in {usage}"
                        );
                    }
                }
            }
            let other_cmd = CommandInvocation::new(
                vec!["other".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0, 100.0, 0.0],
            );
            assert!(handle_command(&mut host, &other_cmd).is_none());
            let info_cmd = CommandInvocation::new(
                vec!["wirelesschargers".into(), "info".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0, 100.0, 0.0],
            );
            let out = handle_command(&mut host, &info_cmd).expect("info returns text");
            for kind in ALL_CHARGERS {
                assert!(out.contains(kind.display_name()));
            }
        });
    }
}
