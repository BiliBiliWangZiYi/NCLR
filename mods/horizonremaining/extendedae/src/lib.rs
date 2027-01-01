//! Horizon 26.4.1 port of ExtendedAE (`extendedae`).
//!
//! Pure domain rules, math, and state machines live in `rules.rs` (zero Horizon types,
//! unit-tested in `tests/logic/`). Horizon host integration lives here and in `game.rs`.

pub mod notice;
pub mod optional_data;
pub mod rules;
mod game;

use game::{
    base_block_id, block_id_at, block_state_at, lock, mix_u32, nbt_i64, offset_by_facing,
    set_block, simple_container, state_prop, tell,
};
use mod_api::*;
use rules::{
    Config, CrystalFixerState, FixerTickResult, MachineProgress, VoidMode,
    WIRELESS_HUB_MAX_PORTS,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

// Custom recipe type IDs declared in ExtendedAE's datapack.
pub const RECIPE_CRYSTAL_ASSEMBLER: &str = "extendedae:crystal_assembler";
pub const RECIPE_CIRCUIT_CUTTER: &str = "extendedae:circuit_cutter";
pub const RECIPE_CRYSTAL_FIXER: &str = "extendedae:crystal_fixer";

// Commands registered on the server command tree.
const COMMANDS: &[&str] = &[
    "extendedae",
    "extendedae info",
    "extendedae wireless",
    "extendedae wireless_calc <distance:integer> [energy_cards:integer]",
    "extendedae speed <cards:integer>",
    "extendedae matrix <min_x:integer> <min_y:integer> <min_z:integer> <max_x:integer> <max_y:integer> <max_z:integer>",
    "extendedae fixer_check <x:integer> <y:integer> <z:integer>",
];

/// A wireless link between two endpoints tracked by the mod.
#[derive(Debug, Clone, PartialEq)]
pub struct WirelessLink {
    pub dim: String,
    pub from: [i32; 3],
    pub to: [i32; 3],
    pub distance: f64,
    pub energy_cards: u32,
}

/// Runtime state shared across hooks and Parts.
#[derive(Default)]
pub struct State {
    pub config: Config,
    wireless_pending: Mutex<HashMap<u128, (String, [i32; 3])>>,
    pub wireless_links: Mutex<Vec<WirelessLink>>,
    pattern_mod_index: Mutex<HashMap<u128, usize>>,
    void_cell_mode: Mutex<HashMap<u128, VoidMode>>,
    packed_device: Mutex<HashMap<u128, String>>,
    rng_seq: AtomicU64,
}

impl State {
    fn next_rand(&self, pos: [i32; 3]) -> u32 {
        let seq = self.rng_seq.fetch_add(1, Ordering::Relaxed);
        let pos_hash = (pos[0] as u64).wrapping_mul(73_856_093)
            ^ (pos[1] as u64).wrapping_mul(19_349_663)
            ^ (pos[2] as u64).wrapping_mul(83_492_791);
        mix_u32(seq ^ pos_hash)
    }

    pub fn format_info(&self) -> String {
        let c = &self.config;
        let links = lock(&self.wireless_links).len();
        format!(
            "[ExtendedAE] blocks={} bus_speed={}x inf_cell={}AE/t wireless_range={} power_mult={} oversize={}x matrix_max={} (+1) links={}",
            rules::BLOCK_IDS.len(),
            c.ex_bus_speed,
            c.inf_cell_cost,
            c.wireless_max_range,
            c.wireless_power_multiplier,
            c.oversize_multiplier,
            c.assembler_matrix_size,
            links,
        )
    }
}

#[derive(Default)]
pub struct Extendedae {
    pub state: Arc<State>,
}

// --- Parts ---

/// Random-tick growth and decay for all 4 `entro_budding_*` blocks.
struct EntroBuddingPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for EntroBuddingPart {
    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(self_id) = [
            "extendedae:entro_budding_fully",
            "extendedae:entro_budding_mostly",
            "extendedae:entro_budding_half",
            "extendedae:entro_budding_hardly",
        ]
        .into_iter()
        .find(|id| level.block_state_id(id) == Some(event.state))
        else {
            return Flow::Continue;
        };
        let r1 = self.0.next_rand(pos);
        let r2 = self.0.next_rand([pos[0] + 1, pos[1], pos[2]]);
        let r3 = self.0.next_rand([pos[0], pos[1] + 1, pos[2]]);
        let dir_idx = (r2 as usize) % rules::DIRECTIONS.len();
        let (offset, facing) = rules::DIRECTIONS[dir_idx];
        let neighbor_pos = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
        let Some(neighbor_state) = level.block_state(neighbor_pos) else {
            return Flow::Continue;
        };
        let air = level.block_state_id("minecraft:air");
        let cave_air = level.block_state_id("minecraft:cave_air");
        let void_air = level.block_state_id("minecraft:void_air");
        let water = level.block_state_id("minecraft:water");
        let neighbor_id = if Some(neighbor_state) == air {
            "minecraft:air"
        } else if Some(neighbor_state) == cave_air {
            "minecraft:cave_air"
        } else if Some(neighbor_state) == void_air {
            "minecraft:void_air"
        } else if Some(neighbor_state) == water {
            "minecraft:water"
        } else if let Some(found) = [
            "extendedae:entro_cluster_small",
            "extendedae:entro_cluster_medium",
            "extendedae:entro_cluster_large",
            "extendedae:entro_cluster",
        ]
        .into_iter()
        .find(|cid| {
            level.block_state_id(&format!("{cid}[facing={facing},waterlogged=false]"))
                == Some(neighbor_state)
                || level.block_state_id(&format!("{cid}[facing={facing},waterlogged=true]"))
                    == Some(neighbor_state)
        }) {
            found
        } else {
            return Flow::Continue;
        };
        let outcome = rules::evaluate_entro_random_tick(self_id, neighbor_id, r1, dir_idx, r3);
        if let Some(new_cluster) = outcome.new_cluster_block {
            let waterlogged = neighbor_id == "minecraft:water";
            if let Some(new_state) =
                level.block_state_id(&format!("{new_cluster}[facing={facing},waterlogged={waterlogged}]"))
            {
                level.set_block(
                    neighbor_pos,
                    new_state,
                    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                );
            }
            if let Some(degraded) = outcome.degraded_self {
                if let Some(deg_state) = level.block_state_id(degraded) {
                    level.set_block(
                        pos,
                        deg_state,
                        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                    );
                }
            }
            return Flow::Cancel;
        }
        Flow::Continue
    }
}

/// Interactive block behavior & comparator output for ExtendedAE machines.
struct MachineBlockPart(Arc<State>);

impl MachineBlockPart {
    fn describe(
        &self,
        host: &mut dyn ServerHost,
        state: BlockState,
        pos: [i32; 3],
        player: u128,
    ) -> Option<InteractionResult> {
        let state_str = host.block_state_string(state)?;
        let id = base_block_id(&state_str);
        let msg = match id {
            "extendedae:crystal_assembler" => format!(
                "[ExtendedAE] Crystal Assembler at {:?}: {} slots + {} mB tank, {} AE/t max, {} base ticks",
                pos,
                rules::CRYSTAL_ASSEMBLER_SLOTS,
                rules::CRYSTAL_ASSEMBLER_TANK_CAP,
                rules::CRYSTAL_ASSEMBLER_POWER_MAX,
                rules::ticks_for_machine(rules::CRYSTAL_ASSEMBLER_MAX_PROGRESS, 0)
            ),
            "extendedae:circuit_cutter" => format!(
                "[ExtendedAE] Circuit Slicer at {:?}: {} AE/t max, {} base ticks",
                pos,
                rules::CIRCUIT_CUTTER_POWER_MAX,
                rules::ticks_for_machine(rules::CIRCUIT_CUTTER_MAX_PROGRESS, 0)
            ),
            "extendedae:crystal_fixer" => {
                let facing = state_prop(&state_str, "facing").unwrap_or("north");
                format!(
                    "[ExtendedAE] Crystal Fixer at {:?} facing {} ({} AE/t max, {} progress)",
                    pos, facing, rules::CRYSTAL_FIXER_POWER_MAX, rules::CRYSTAL_FIXER_MAX_PROGRESS
                )
            }
            "extendedae:ex_drive" => format!(
                "[ExtendedAE] ME Extended Drive at {:?}: {} cell slots",
                pos, rules::EX_DRIVE_CELL_SLOTS
            ),
            "extendedae:ex_interface" | "extendedae:ex_emc_interface" => format!(
                "[ExtendedAE] ME Extended Interface at {:?}: {} slots",
                pos, rules::EX_INTERFACE_SLOTS
            ),
            "extendedae:oversize_interface" => format!(
                "[ExtendedAE] ME Oversize Interface at {:?}: {} slots ({}x stack limit)",
                pos, rules::EX_INTERFACE_SLOTS, self.0.config.oversize_multiplier
            ),
            "extendedae:ex_pattern_provider" => format!(
                "[ExtendedAE] ME Extended Pattern Provider at {:?}: {} pattern slots",
                pos, rules::EX_PATTERN_PROVIDER_SLOTS
            ),
            "extendedae:ex_molecular_assembler" => format!(
                "[ExtendedAE] Extended Molecular Assembler at {:?}: {} crafting threads",
                pos, rules::EX_MOLECULAR_ASSEMBLER_THREADS
            ),
            "extendedae:ex_inscriber" => format!(
                "[ExtendedAE] Extended Inscriber at {:?}: {} threads (stack size {})",
                pos, rules::EX_INSCRIBER_THREADS, rules::EX_INSCRIBER_STACK_SIZE
            ),
            "extendedae:ex_charger" => format!(
                "[ExtendedAE] Extended Charger at {:?}: {} threads ({} AE/t max)",
                pos, rules::EX_CHARGER_THREADS, rules::EX_CHARGER_POWER_MAX
            ),
            "extendedae:ex_io_port" => format!(
                "[ExtendedAE] ME Extended IO Port at {:?}: {} cell slots",
                pos, rules::EX_IO_PORT_CELL_SLOTS
            ),
            "extendedae:ingredient_buffer" => format!(
                "[ExtendedAE] ME Ingredient Buffer at {:?}: {} slots, {} mB fluid",
                pos, rules::INGREDIENT_BUFFER_SLOTS, rules::INGREDIENT_BUFFER_FLUID_CAP
            ),
            "extendedae:caner" => format!(
                "[ExtendedAE] ME Caner at {:?}: {} AE max, {} AE/op",
                pos, rules::CANER_POWER_MAX, rules::CANER_POWER_USAGE
            ),
            "extendedae:wireless_connect" => format!(
                "[ExtendedAE] ME Wireless Connector at {:?} (max range {} blocks)",
                pos, self.0.config.wireless_max_range
            ),
            "extendedae:wireless_hub" => format!(
                "[ExtendedAE] ME Wireless Hub at {:?} ({} ports, max range {} blocks)",
                pos, WIRELESS_HUB_MAX_PORTS, self.0.config.wireless_max_range
            ),
            _ => return None,
        };
        tell(host, player, msg);
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockPart for MachineBlockPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        self.describe(host, event.state, event.click.pos, event.click.player)
    }

    fn has_analog_output(&self, _host: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, host: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        let active = host.state_string(event.state).is_some_and(|s| {
            ["working", "connected", "powered"]
                .iter()
                .any(|prop| state_prop(&s, prop) == Some("true"))
        });
        event.output = if active { 15 } else { 0 };
    }
}

/// Crystal Fixer block entity: ticks progress and repairs budding crystal directly in front.
struct CrystalFixerBePart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for CrystalFixerBePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for CrystalFixerBePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let state_str = block_state_at(&*host, level, event.pos).unwrap_or_default();
        let facing = state_prop(&state_str, "facing").unwrap_or("north");
        let target_pos = offset_by_facing(event.pos, facing);
        let Some(target_id) = block_id_at(&*host, level, target_pos) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };

        let mut fixer = CrystalFixerState {
            progress: nbt_i64(&event.entity.nbt, "progress", 0) as u32,
            energy: nbt_i64(&event.entity.nbt, "energy", 0) as u32,
            fuel_count: nbt_i64(&event.entity.nbt, "fuel", 0) as u32,
        };
        let step = 2 + (self.0.next_rand(event.pos) % 2);
        let roll = self.0.next_rand([event.pos[0], event.pos[1], event.pos[2] + 1]);
        match fixer.tick(&target_id, step, roll) {
            FixerTickResult::Idle => {
                if nbt_i64(&event.entity.nbt, "progress", 0) == 0 {
                    *event.reply = BlockEntityTickReply::Unchanged;
                    return;
                }
            }
            FixerTickResult::Working { .. } => {}
            FixerTickResult::Succeeded { output } => {
                let _ = set_block(host, level, target_pos, output);
            }
            FixerTickResult::Failed => {}
        }
        event.entity.nbt.insert("progress".into(), Tag::Int(fixer.progress as i32));
        event.entity.nbt.insert("energy".into(), Tag::Int(fixer.energy as i32));
        event.entity.nbt.insert("fuel".into(), Tag::Int(fixer.fuel_count as i32));
    }
}

/// Crystal Assembler & Circuit Slicer block entity: tracks progress and `speed_cards` in NBT.
struct ProcessorBePart {
    max_progress: u32,
}

#[mod_api::horizon_part]
impl BlockPart for ProcessorBePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for ProcessorBePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, _host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let can_run = nbt_i64(&event.entity.nbt, "active", 0) != 0;
        let prev_progress = nbt_i64(&event.entity.nbt, "progress", 0) as u32;
        if !can_run && prev_progress == 0 {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let mut machine = MachineProgress {
            progress: prev_progress,
            max_progress: self.max_progress,
            speed_cards: nbt_i64(&event.entity.nbt, "speed_cards", 0) as u32,
            working: can_run,
        };
        let completed = machine.tick(can_run);
        event.entity.nbt.insert("progress".into(), Tag::Int(machine.progress as i32));
        event.entity.nbt.insert("working".into(), Tag::Byte(i8::from(machine.working)));
        if completed {
            let done = nbt_i64(&event.entity.nbt, "completed", 0) + 1;
            event.entity.nbt.insert("completed".into(), Tag::Long(done));
            event.entity.nbt.insert("active".into(), Tag::Byte(0));
        }
    }
}

/// Marker block entity part for passive/storage ExtendedAE blocks.
struct PassiveBePart;

#[mod_api::horizon_part]
impl BlockPart for PassiveBePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for PassiveBePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = false;
    }
}

/// ME Wireless Setup Kit (`extendedae:wireless_tool`): links two wireless connectors/hubs.
struct WirelessToolPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for WirelessToolPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let level = host.level(host.dimension())?;
        let block_id = block_id_at(&*host, level, event.pos)?;
        if block_id != "extendedae:wireless_connect" && block_id != "extendedae:wireless_hub" {
            return None;
        }
        let dim = host.dimension().to_string();
        let mut pending = lock(&self.0.wireless_pending);
        if let Some((first_dim, first_pos)) = pending.remove(&event.player) {
            match rules::validate_wireless_link(
                &first_dim,
                first_pos,
                &dim,
                event.pos,
                self.0.config.wireless_max_range,
            ) {
                Ok(distance) => {
                    let power = rules::wireless_link_power(
                        distance,
                        0,
                        0,
                        self.0.config.wireless_power_multiplier,
                    );
                    lock(&self.0.wireless_links).push(WirelessLink {
                        dim,
                        from: first_pos,
                        to: event.pos,
                        distance,
                        energy_cards: 0,
                    });
                    drop(pending);
                    tell(
                        host,
                        event.player,
                        format!(
                            "[ExtendedAE] Linked {:?} <-> {:?} (distance {:.1} blocks, {:.2} AE/t)",
                            first_pos, event.pos, distance, power
                        ),
                    );
                }
                Err(err) => {
                    drop(pending);
                    tell(
                        host,
                        event.player,
                        format!("[ExtendedAE] Wireless link refused: {err:?}"),
                    );
                }
            }
        } else {
            pending.insert(event.player, (dim, event.pos));
            drop(pending);
            tell(
                host,
                event.player,
                format!("[ExtendedAE] Wireless endpoint selected: {:?}", event.pos),
            );
        }
        Some(InteractionResult::SuccessServer)
    }
}

/// ME Packing Tape (`extendedae:me_packing_tape`): packs whitelisted ExtendedAE machines.
struct PackingTapePart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for PackingTapePart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let level = host.level(host.dimension())?;
        let block_id = block_id_at(&*host, level, event.pos)?;
        if rules::is_packable_device(&block_id) {
            lock(&self.0.packed_device).insert(event.player, block_id.clone());
            let _ = set_block(host, level, event.pos, "minecraft:air");
            tell(
                host,
                event.player,
                format!(
                    "[ExtendedAE] Packed {} (durability cap {})",
                    block_id,
                    rules::PACKING_TAPE_DURABILITY
                ),
            );
            return Some(InteractionResult::SuccessServer);
        }
        if let Some(saved) = lock(&self.0.packed_device).remove(&event.player) {
            let place_pos = [
                event.pos[0] + event.face[0],
                event.pos[1] + event.face[1],
                event.pos[2] + event.face[2],
            ];
            let _ = set_block(host, level, place_pos, &saved);
            tell(host, event.player, format!("[ExtendedAE] Unpacked {} at {:?}", saved, place_pos));
            return Some(InteractionResult::SuccessServer);
        }
        None
    }
}

/// Pattern Modifier (`extendedae:pattern_modifier`): cycles multiplier `[2, 3, 5, 7]`.
struct PatternModifierPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for PatternModifierPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let mut map = lock(&self.0.pattern_mod_index);
        let idx = (map.get(&event.player).copied().unwrap_or(0) + 1) % 4;
        map.insert(event.player, idx);
        drop(map);
        let mult = self.0.config.pattern_modifier_number(idx);
        tell(host, event.player, format!("[ExtendedAE] Pattern Modifier multiplier: {mult}x"));
        Some(InteractionResult::SuccessServer)
    }
}

/// Void Cell (`extendedae:void_cell`): cycles `Trash -> Matter Balls -> Singularity`.
struct VoidCellPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for VoidCellPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let mut map = lock(&self.0.void_cell_mode);
        let next = map.get(&event.player).copied().unwrap_or_default().next();
        map.insert(event.player, next);
        drop(map);
        tell(
            host,
            event.player,
            format!(
                "[ExtendedAE] Void Cell mode: {} ({} items per output)",
                next.name(),
                next.required_energy()
            ),
        );
        Some(InteractionResult::SuccessServer)
    }
}

/// Infinity Cells (`infinity_cobblestone_cell`, `infinity_water_cell`).
struct InfinityCellPart {
    state: Arc<State>,
    resource: &'static str,
}

#[mod_api::horizon_part]
impl ItemPart for InfinityCellPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        tell(
            host,
            event.player,
            format!(
                "[ExtendedAE] Infinity {} Cell: infinite virtual stock ({:.1} AE/t idle)",
                self.resource, self.state.config.inf_cell_cost
            ),
        );
        Some(InteractionResult::SuccessServer)
    }
}

// --- Command handling ---

fn arg_f64(cmd: &CommandInvocation, name: &str) -> Option<f64> {
    match cmd.argument(name)? {
        CommandArgumentValue::Number(v) => Some(*v),
        CommandArgumentValue::Integer(v) => Some(f64::from(*v)),
        CommandArgumentValue::Long(v) => Some(*v as f64),
        CommandArgumentValue::String(s) => s.parse().ok(),
        _ => None,
    }
}

fn arg_i32(cmd: &CommandInvocation, name: &str) -> Option<i32> {
    match cmd.argument(name)? {
        CommandArgumentValue::Integer(v) => Some(*v),
        CommandArgumentValue::Long(v) => i32::try_from(*v).ok(),
        CommandArgumentValue::Number(v) => Some(*v as i32),
        CommandArgumentValue::String(s) => s.parse().ok(),
        _ => None,
    }
}

/// Execute a parsed `/extendedae` command invocation against a live Horizon server host.
pub fn handle_command(state: &State, host: &mut dyn ServerHost, cmd: &CommandInvocation) -> Option<String> {
    handle_command_with_blocks(state, cmd, |pos| {
        let level = host.level(host.dimension())?;
        block_id_at(&*host, level, pos)
    })
}

/// Core command dispatcher parameterized on a block-ID lookup closure so tests can verify
/// world-reading subcommands (`matrix`, `fixer_check`) cleanly on `FakeHost` levels.
pub fn handle_command_with_blocks<F>(
    state: &State,
    cmd: &CommandInvocation,
    mut block_at: F,
) -> Option<String>
where
    F: FnMut([i32; 3]) -> Option<String>,
{
    let words: Vec<&str> = cmd.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"extendedae") {
        return None;
    }
    match words.get(1).copied() {
        None | Some("info") => Some(state.format_info()),
        Some("wireless") => {
            let links = lock(&state.wireless_links);
            if links.is_empty() {
                Some("[ExtendedAE] No wireless links registered.".into())
            } else {
                let mut out = format!("[ExtendedAE] {} wireless link(s):", links.len());
                for (i, l) in links.iter().enumerate() {
                    let p = rules::wireless_link_power(
                        l.distance,
                        l.energy_cards,
                        0,
                        state.config.wireless_power_multiplier,
                    );
                    out.push_str(&format!(
                        " #{i}: {:?} <-> {:?} ({:.1}m, {:.2} AE/t)",
                        l.from, l.to, l.distance, p
                    ));
                }
                Some(out)
            }
        }
        Some("wireless_calc") => {
            let Some(dist) = arg_f64(cmd, "distance").filter(|v| *v >= 0.0) else {
                return Some("[ExtendedAE] Usage: /extendedae wireless_calc <distance> [energy_cards]".into());
            };
            let cards = arg_i32(cmd, "energy_cards").unwrap_or(0).max(0) as u32;
            let power = rules::wireless_link_power(dist, cards, 0, state.config.wireless_power_multiplier);
            Some(format!(
                "[ExtendedAE] Wireless power: distance={dist:.1} energy_cards={cards} -> {power:.2} AE/t"
            ))
        }
        Some("speed") => {
            let Some(cards) = arg_i32(cmd, "cards").map(|c| c.max(0) as u32) else {
                return Some("[ExtendedAE] Usage: /extendedae speed <cards>".into());
            };
            let mult = rules::speed_card_map(cards, 1);
            let ticks = rules::ticks_for_machine(rules::CRYSTAL_ASSEMBLER_MAX_PROGRESS, cards);
            Some(format!(
                "[ExtendedAE] Speed cards={cards}: {mult}x progress/tick ({ticks} ticks for 200 progress)"
            ))
        }
        Some("matrix") => {
            let (Some(x1), Some(y1), Some(z1), Some(x2), Some(y2), Some(z2)) = (
                arg_i32(cmd, "min_x"),
                arg_i32(cmd, "min_y"),
                arg_i32(cmd, "min_z"),
                arg_i32(cmd, "max_x"),
                arg_i32(cmd, "max_y"),
                arg_i32(cmd, "max_z"),
            ) else {
                return Some("[ExtendedAE] Usage: /extendedae matrix <min_x> <min_y> <min_z> <max_x> <max_y> <max_z>".into());
            };
            let min = [x1.min(x2), y1.min(y2), z1.min(z2)];
            let max = [x1.max(x2), y1.max(y2), z1.max(z2)];
            match rules::validate_matrix(min, max, state.config.assembler_matrix_size, &mut block_at) {
                Ok(m) => Some(format!(
                    "[ExtendedAE] Valid Assembler Matrix {:?}: {} crafters ({} threads), {} patterns ({} slots), {} speed cores",
                    m.dimensions(),
                    m.crafters,
                    m.total_threads(),
                    m.patterns,
                    m.total_pattern_slots(),
                    m.speed_cores
                )),
                Err(e) => Some(format!("[ExtendedAE] Invalid Assembler Matrix: {e}")),
            }
        }
        Some("fixer_check") => {
            let (Some(x), Some(y), Some(z)) = (
                arg_i32(cmd, "x"),
                arg_i32(cmd, "y"),
                arg_i32(cmd, "z"),
            ) else {
                return Some("[ExtendedAE] Usage: /extendedae fixer_check <x> <y> <z>".into());
            };
            let Some(id) = block_at([x, y, z]) else {
                return Some("[ExtendedAE] Block not loaded.".into());
            };
            match rules::find_fixer_recipe(&id) {
                Some(r) => Some(format!(
                    "[ExtendedAE] Fixable: {} -> {} ({:.1}% chance, fuel: {})",
                    r.input,
                    r.output,
                    f64::from(r.chance) / 100.0,
                    r.fuel
                )),
                None => Some(format!("[ExtendedAE] Not fixable by Crystal Fixer: {id}")),
            }
        }
        Some(other) => Some(format!("[ExtendedAE] Unknown subcommand '{other}'. Try /extendedae info")),
    }
}

#[mod_api::horizon_mod]
impl Hooks for Extendedae {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = &self.state;

        // 1. Register ExtendedAE custom recipe types & raw serializers.
        for kind in [RECIPE_CRYSTAL_ASSEMBLER, RECIPE_CIRCUIT_CUTTER, RECIPE_CRYSTAL_FIXER] {
            r.register_recipe_type(kind);
            r.register_raw_recipe_serializer(kind, kind);
        }

        // 2. Register block entity types & ticking Parts.
        let ca_be = r.block_entity_type("crystal_assembler").blocks(&["extendedae:crystal_assembler"]).build();
        let _ = r.block_entity_part(&ca_be, ProcessorBePart { max_progress: rules::CRYSTAL_ASSEMBLER_MAX_PROGRESS });

        let cc_be = r.block_entity_type("circuit_cutter").blocks(&["extendedae:circuit_cutter"]).build();
        let _ = r.block_entity_part(&cc_be, ProcessorBePart { max_progress: rules::CIRCUIT_CUTTER_MAX_PROGRESS });

        let cf_be = r.block_entity_type("crystal_fixer").blocks(&["extendedae:crystal_fixer"]).build();
        let _ = r.block_entity_part(&cf_be, CrystalFixerBePart(s.clone()));

        let passive_be = r
            .block_entity_type("extended_device")
            .blocks(&[
                "extendedae:ex_drive",
                "extendedae:ex_interface",
                "extendedae:ex_emc_interface",
                "extendedae:oversize_interface",
                "extendedae:ex_pattern_provider",
                "extendedae:ex_molecular_assembler",
                "extendedae:ex_inscriber",
                "extendedae:ex_charger",
                "extendedae:ex_io_port",
                "extendedae:ingredient_buffer",
                "extendedae:caner",
                "extendedae:wireless_connect",
                "extendedae:wireless_hub",
                "extendedae:assembler_matrix_frame",
                "extendedae:assembler_matrix_wall",
                "extendedae:assembler_matrix_glass",
                "extendedae:assembler_matrix_pattern",
                "extendedae:assembler_matrix_crafter",
                "extendedae:assembler_matrix_speed",
            ])
            .build();
        let _ = r.block_entity_part(&passive_be, PassiveBePart);

        // 3. Register containers for hopper & automation compatibility.
        let ca_key = r.block_key("extendedae:crystal_assembler");
        r.block_container(&ca_key, simple_container(10, (0..9).collect(), vec![9]));

        let cc_key = r.block_key("extendedae:circuit_cutter");
        r.block_container(&cc_key, simple_container(2, vec![0], vec![1]));

        let cf_key = r.block_key("extendedae:crystal_fixer");
        r.block_container(&cf_key, simple_container(1, vec![0], vec![]));

        let buf_key = r.block_key("extendedae:ingredient_buffer");
        r.block_container(
            &buf_key,
            simple_container(rules::INGREDIENT_BUFFER_SLOTS, (0..36).collect(), (0..36).collect()),
        );

        let drv_key = r.block_key("extendedae:ex_drive");
        r.block_container(
            &drv_key,
            simple_container(rules::EX_DRIVE_CELL_SLOTS, (0..20).collect(), (0..20).collect()),
        );

        for id in [
            "extendedae:ex_interface",
            "extendedae:ex_emc_interface",
            "extendedae:oversize_interface",
            "extendedae:ex_pattern_provider",
        ] {
            let k = r.block_key(id);
            r.block_container(
                &k,
                simple_container(rules::EX_INTERFACE_SLOTS, (0..36).collect(), (0..36).collect()),
            );
        }

        // 4. Attach BlockParts to Entro budding blocks for random-tick growth & decay.
        for id in [
            "extendedae:entro_budding_fully",
            "extendedae:entro_budding_mostly",
            "extendedae:entro_budding_half",
            "extendedae:entro_budding_hardly",
        ] {
            let key = r.block_key(id);
            r.block_part(key, EntroBuddingPart(s.clone()));
        }

        // 5. Attach interactive MachineBlockPart to all machines & wireless devices.
        for id in [
            "extendedae:crystal_assembler",
            "extendedae:circuit_cutter",
            "extendedae:crystal_fixer",
            "extendedae:caner",
            "extendedae:ingredient_buffer",
            "extendedae:ex_charger",
            "extendedae:ex_drive",
            "extendedae:ex_inscriber",
            "extendedae:ex_io_port",
            "extendedae:ex_interface",
            "extendedae:ex_emc_interface",
            "extendedae:oversize_interface",
            "extendedae:ex_molecular_assembler",
            "extendedae:ex_pattern_provider",
            "extendedae:wireless_connect",
            "extendedae:wireless_hub",
        ] {
            let key = r.block_key(id);
            r.block_part(key, MachineBlockPart(s.clone()));
        }

        // 6. Attach ItemParts to tools & special cells.
        let wt = r.item_key("extendedae:wireless_tool");
        r.item_part(wt, WirelessToolPart(s.clone()));

        let tape = r.item_key("extendedae:me_packing_tape");
        r.item_part(tape, PackingTapePart(s.clone()));

        let pm = r.item_key("extendedae:pattern_modifier");
        r.item_part(pm, PatternModifierPart(s.clone()));

        let vc = r.item_key("extendedae:void_cell");
        r.item_part(vc, VoidCellPart(s.clone()));

        let ic = r.item_key("extendedae:infinity_cobblestone_cell");
        r.item_part(ic, InfinityCellPart { state: s.clone(), resource: "Cobblestone" });

        let iw = r.item_key("extendedae:infinity_water_cell");
        r.item_part(iw, InfinityCellPart { state: s.clone(), resource: "Water" });
    }

    fn data_pack_files(&self, host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        let loaded = host.mods();
        let ids: Vec<&str> = loaded.ids().collect();
        event.files.extend(optional_data::entries_for_mods(&ids));
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match handle_command(&self.state, host, event.command) {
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

    fn cmd(dim: DimensionKey, literals: &[&str], args: Vec<(&str, CommandArgumentValue)>) -> CommandInvocation {
        CommandInvocation::new(
            literals.iter().map(|s| s.to_string()).collect(),
            args.into_iter()
                .map(|(n, v)| CommandArgument::new(n.to_string(), v))
                .collect(),
            dim,
            [0.0; 3],
        )
    }

    fn with_world_host(f: impl FnOnce(&mut FakeHost, DimensionKey)) {
        let entries = vec![ModEntry::new("extendedae", Box::new(Extendedae::default()))];
        testing::with_mods(entries.into(), || {
            let _phase = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
            let mut host = FakeHost::new();
            let dim = mod_api::prelude::EntitiesHost::level(&host, "minecraft:overworld")
                .unwrap()
                .dimension();
            f(&mut host, dim);
        });
    }

    #[test]
    fn registers_cleanly_on_fake_host() {
        with_world_host(|host, dim| {
            let mod_inst = Extendedae::default();
            let info = handle_command(&mod_inst.state, host, &cmd(dim, &["extendedae", "info"], vec![])).unwrap();
            assert!(info.contains("blocks=35"));
            assert!(info.contains("bus_speed=8x"));
            assert!(info.contains("oversize=16x"));
        });
    }

    #[test]
    fn command_wireless_and_speed_calculations() {
        with_world_host(|host, dim| {
            let mod_inst = Extendedae::default();
            let w = handle_command(
                &mod_inst.state,
                host,
                &cmd(dim, &["extendedae", "wireless_calc"], vec![("distance", CommandArgumentValue::Number(100.0))]),
            )
            .unwrap();
            assert!(w.contains("460.52 AE/t"), "unexpected wireless output: {w}");

            let w4 = handle_command(
                &mod_inst.state,
                host,
                &cmd(
                    dim,
                    &["extendedae", "wireless_calc"],
                    vec![
                        ("distance", CommandArgumentValue::Number(100.0)),
                        ("energy_cards", CommandArgumentValue::Integer(4)),
                    ],
                ),
            )
            .unwrap();
            assert!(w4.contains("276.31 AE/t"), "unexpected wireless 4-card output: {w4}");

            let sp = handle_command(
                &mod_inst.state,
                host,
                &cmd(dim, &["extendedae", "speed"], vec![("cards", CommandArgumentValue::Integer(4))]),
            )
            .unwrap();
            assert!(sp.contains("50x progress/tick"));
            assert!(sp.contains("4 ticks"));

            assert!(handle_command(&mod_inst.state, host, &cmd(dim, &["say"], vec![])).is_none());
        });
    }

    #[test]
    fn matrix_and_fixer_commands_read_world_blocks() {
        with_world_host(|_host, dim| {
            let mod_inst = Extendedae::default();
            let mut world = std::collections::BTreeMap::<[i32; 3], &str>::new();

            for x in 0..=2 {
                for y in 0..=2 {
                    for z in 0..=2 {
                        let name = match rules::matrix_cell_role([x, y, z], [0, 0, 0], [2, 2, 2]) {
                            rules::MatrixCellRole::Edge => "extendedae:assembler_matrix_frame",
                            rules::MatrixCellRole::Face => "extendedae:assembler_matrix_glass",
                            rules::MatrixCellRole::Interior => "extendedae:assembler_matrix_crafter",
                        };
                        world.insert([x, y, z], name);
                    }
                }
            }
            let res = handle_command_with_blocks(
                &mod_inst.state,
                &cmd(
                    dim,
                    &["extendedae", "matrix"],
                    vec![
                        ("min_x", CommandArgumentValue::Integer(0)),
                        ("min_y", CommandArgumentValue::Integer(0)),
                        ("min_z", CommandArgumentValue::Integer(0)),
                        ("max_x", CommandArgumentValue::Integer(2)),
                        ("max_y", CommandArgumentValue::Integer(2)),
                        ("max_z", CommandArgumentValue::Integer(2)),
                    ],
                ),
                |pos| world.get(&pos).copied().map(str::to_string),
            )
            .unwrap();
            assert!(res.contains("Valid Assembler Matrix [3, 3, 3]"), "got: {res}");
            assert!(res.contains("1 crafters (8 threads)"), "got: {res}");

            world.insert([10, 64, 10], "extendedae:entro_budding_half");
            let fx = handle_command_with_blocks(
                &mod_inst.state,
                &cmd(
                    dim,
                    &["extendedae", "fixer_check"],
                    vec![
                        ("x", CommandArgumentValue::Integer(10)),
                        ("y", CommandArgumentValue::Integer(64)),
                        ("z", CommandArgumentValue::Integer(10)),
                    ],
                ),
                |pos| world.get(&pos).copied().map(str::to_string),
            )
            .unwrap();
            assert!(fx.contains("extendedae:entro_budding_mostly"), "got: {fx}");
            assert!(fx.contains("70.0%"), "got: {fx}");
        });
    }

    #[test]
    fn wireless_link_state_and_command_listing() {
        with_world_host(|host, dim| {
            let mod_inst = Extendedae::default();
            lock(&mod_inst.state.wireless_links).push(WirelessLink {
                dim: "minecraft:overworld".into(),
                from: [0, 64, 0],
                to: [30, 64, 40],
                distance: 50.0,
                energy_cards: 0,
            });
            let list = handle_command(&mod_inst.state, host, &cmd(dim, &["extendedae", "wireless"], vec![])).unwrap();
            assert!(list.contains("1 wireless link(s)"));
            assert!(list.contains("50.0m"));
        });
    }

    #[test]
    fn optional_data_gates_cross_mod_entries_and_notice_is_bundled() {
        assert!(notice::NOTICE.contains("ExtendedAE"));
        assert!(notice::NOTICE.contains("GlodBlock"));
        assert!(notice::NOTICE.contains("LGPL-3.0"));

        assert!(!optional_data::ENTRIES.is_empty());
        assert!(optional_data::entries_for_mods(&[]).is_empty());

        let with_ae2 = optional_data::entries_for_mods(&["ae2"]);
        assert!(!with_ae2.is_empty(), "expected ae2-gated recipes/advancements");
        for (k, bytes) in &with_ae2 {
            assert!(
                k.starts_with("recipe/") || k.starts_with("advancement/") || k.starts_with("tags/"),
                "bad key: {k}"
            );
            let txt = std::str::from_utf8(bytes).expect("utf-8 json");
            assert!(txt.trim_start().starts_with('{'), "not json object: {k}");
            assert!(!txt.contains("\"appliede:"), "appliede leaked under ae2 only: {k}");
            if k.starts_with("advancement/") {
                assert!(!txt.contains("\"recipe\":"), "1.21.1 recipe key in advancement {k}");
                assert!(txt.contains("\"recipes\":"), "missing 26.4.1 recipes key in advancement {k}");
            }
        }

        let with_both = optional_data::entries_for_mods(&["ae2", "appliede"]);
        assert!(
            with_both.len() > with_ae2.len(),
            "expected additional appliede-gated entries ({} vs {})",
            with_both.len(),
            with_ae2.len()
        );
    }

    #[test]
    fn command_error_paths_and_usage_placeholders() {
        for usage in COMMANDS {
            for tok in usage.split_whitespace() {
                if tok.starts_with('<') || tok.starts_with('[') {
                    assert!(tok.contains(':'), "placeholder missing :kind in {usage}: {tok}");
                }
            }
        }
        with_world_host(|host, dim| {
            let mod_inst = Extendedae::default();
            let empty_wl = handle_command(&mod_inst.state, host, &cmd(dim, &["extendedae", "wireless"], vec![])).unwrap();
            assert!(empty_wl.contains("No wireless links"));

            let unk = handle_command(&mod_inst.state, host, &cmd(dim, &["extendedae", "nope"], vec![])).unwrap();
            assert!(unk.contains("Unknown subcommand"));

            let bad_fx = handle_command_with_blocks(
                &mod_inst.state,
                &cmd(
                    dim,
                    &["extendedae", "fixer_check"],
                    vec![
                        ("x", CommandArgumentValue::Integer(1)),
                        ("y", CommandArgumentValue::Integer(100)),
                        ("z", CommandArgumentValue::Integer(1)),
                    ],
                ),
                |_| Some("minecraft:stone".into()),
            )
            .unwrap();
            assert!(bad_fx.contains("Not fixable"));

            let unl_fx = handle_command_with_blocks(
                &mod_inst.state,
                &cmd(
                    dim,
                    &["extendedae", "fixer_check"],
                    vec![
                        ("x", CommandArgumentValue::Integer(1)),
                        ("y", CommandArgumentValue::Integer(100)),
                        ("z", CommandArgumentValue::Integer(1)),
                    ],
                ),
                |_| None,
            )
            .unwrap();
            assert!(unl_fx.contains("not loaded"));

            let bad_mat = handle_command_with_blocks(
                &mod_inst.state,
                &cmd(
                    dim,
                    &["extendedae", "matrix"],
                    vec![
                        ("min_x", CommandArgumentValue::Integer(0)),
                        ("min_y", CommandArgumentValue::Integer(0)),
                        ("min_z", CommandArgumentValue::Integer(0)),
                        ("max_x", CommandArgumentValue::Integer(1)),
                        ("max_y", CommandArgumentValue::Integer(1)),
                        ("max_z", CommandArgumentValue::Integer(1)),
                    ],
                ),
                |_| Some("extendedae:assembler_matrix_frame".into()),
            )
            .unwrap();
            assert!(bad_mat.contains("Invalid Assembler Matrix"));
        });
    }
}
