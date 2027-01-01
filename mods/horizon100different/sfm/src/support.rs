//! Game-side glue for the Super Factory Manager port (slice 1).
//!
//! The rules — the SFML parser, the timer predicate, the plan one trigger makes and the
//! retention accounting — live in [`crate::runtime`] and are unit-tested without a world.
//! This file is everything that needs the game: the manager's block entity, its tick, the
//! cable network, the container reads, the item moves and the `/sfm` commands.
//!
//! The manager is a content block (`sfm:manager`) with a declared block entity that keeps
//! what upstream keeps on the program disk: the program text and the label table
//! (label → positions). Each server tick the manager's block entity **queues itself**
//! (`block_entity_tick`), and the moves run once at `level_tick_post`, because the SDK cannot
//! enumerate a level's block entities and a block entity that is out of the world during its
//! own tick is a bad place to walk a cable network. Upstream does it in the block entity's
//! own tick; the 0.1.0 port did the same at `level_tick_post` and the queue keeps that shape.
//!
//! Read from Super Factory Manager 4.34.0 (`ManagerBlockEntity.serverTick`, `Program.tick`,
//! `InputStatement.gatherSlots`, `OutputStatement.tick`, `CableNetwork`,
//! `SFMBlockCapabilityDiscovery`, `LabelPositionHolder`). See `../../FINDINGS.md`.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, MutexGuard, OnceLock};

use crate::runtime::{
    CABLE_BLOCKS, CABLE_FACADES, Clocks, FACE_NAMES, FACE_OFFSETS, FacadeData, FacadeHand,
    FacadePlan, FacadeSpread, FacadeTransparency, FacadeWorld, GunMode, LabelTable, Labelled,
    MAX_NETWORK_VISITS, Move, PRESS_EXTRACT_ORDER, PRESS_INSERT_ORDER, ParseError, Pos, PressSlot,
    Program, ResetCell, ResourceKind, Slot, TagTable, World, cable_for_facade, contiguous_targets,
    diagnostics_permitted, disk_reset_count, executions, facade_block_of, facade_plan, face_name,
    face_of_offset, is_facadable_block, network_tool_paint_hand, plan, settle, walk_members,
    water_tank_active, water_tank_capacity,
};
use mod_api::{
    BlockClick, BlockDropsEvent, BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent,
    BlockKey, BlockMetadata, BlockPart, BlockSide, BlockState, BlockUpdateFlags, Capability,
    CapabilityKey, ClientHost, Command, CommandArgumentValue, CommandInvocation, Compound,
    CraftingGrid, CraftingRecipeCodec, CraftingRecipeKind, Direction, FLUIDS, Flow, FluidKey,
    FluidResource, FluidStack, FluidState, Hand, Host, HostBlockStates, HostSide, HostTransaction,
    ITEMS, Identifier, ItemKey, ItemResource, ItemStack, LevelHost, LevelRef, LevelTicksHost,
    LevelWriteHost, NeighborChangedEvent, PlayerRef, RegisterCommandsEvent, Registrar,
    ResourceHandler, RightClickBlockEvent, RunModCommandEvent, ServerHost, StateForPlacementEvent,
    Tag, Text, TickBlockEvent, Transaction, UseItemOnBlockEvent, UsePhase, UseWithoutItemEvent,
};

/// The manager block (`assets/sfm/block/manager.json` read as a template declaration).
pub(crate) const MANAGER: &str = "sfm:manager";
/// The two tunnelled cables: their capability is the opposite side's (upstream's
/// `createCapabilityProxy` registers it for every tunnelled block).
const TUNNELLED_CABLE: &str = "sfm:tunnelled_cable";
const TUNNELLED_FANCY_CABLE: &str = "sfm:tunnelled_fancy_cable";
/// The tunnelled cables' facades answer the same proxy as their cables (upstream
/// registers `TUNNELLED_CABLE_FACADE` and `TUNNELLED_FANCY_CABLE_FACADE` beside them).
const TUNNELLED_CABLE_FACADE: &str = "sfm:tunnelled_cable_facade";
const TUNNELLED_FANCY_CABLE_FACADE: &str = "sfm:tunnelled_fancy_cable_facade";
/// The water tank block, the fluid family's own SFM container.
pub(crate) const WATER_TANK: &str = "sfm:water_tank";
/// The block entity type this mod declares for the manager (its own namespace).
const MANAGER_TYPE: &str = "factory_manager";
/// The block entity's saved keys. Upstream keeps the program and the labels on the program
/// disk (`LabelPositionHolder`, `DiskItem`); the port keeps them on the manager and carries
/// them to and from a disk (see `load_disk_payload`), which is the recorded deviation.
const PROGRAM: &str = "Program";
const LABELS: &str = "Labels";
/// The manager's disk slot: the marker that a disk sits in it. The disk's payload is the
/// `Program`/`Labels` beside it, written onto the item when it leaves.
const DISK: &str = "Disk";
/// The item component a stack's own data rides in (`CustomData`).
const CUSTOM_DATA: &str = "minecraft:custom_data";
/// The label gun's selected label, edited by `/sfm gun` (its GUI is not ported).
const ACTIVE_LABEL: &str = "ActiveLabel";
/// The gun's click mode (`toggle`, `pull`, `clear`, `pick`) and whether a click
/// applies to the contiguous run: the command stand-ins for upstream's
/// modifier keys.
const MODE: &str = "Mode";
const CONTIGUOUS: &str = "Contiguous";
/// The two carried item ids.
const DISK_ID: &str = "sfm:disk";
const LABEL_GUN_ID: &str = "sfm:labelgun";
const NETWORK_TOOL_ID: &str = "sfm:network_tool";
/// The off-hand slot in vanilla's inventory numbering: after the 36 main slots
/// (0-35) and the four armour slots (36-39), the off hand is 40.
const OFFHAND_SLOT: u32 = 40;
/// Upstream's `Program.MAX_PROGRAM_LENGTH`, and the shorter cap a command line can carry.
const MAX_PROGRAM_LENGTH: usize = 32_000;
/// The facade block entity's saved key and fields, as upstream's `FacadeData.save` writes
/// them: the painted state, the painted face and the texture mode.
const FACADE_TAG: &str = "sfm:facade";
const FACADE_STATE: &str = "block_state";
const FACADE_DIRECTION: &str = "direction";
const FACADE_TEXTURE: &str = "texture_mode";
/// The facade blocks' own state property (upstream's `FacadeTransparency`).
const FACADE_TRANSPARENCY: &str = "facade_transparency";
/// The face a `/sfm facade` paints: a command has no click face, so it takes north
/// (index 2 of [`FACE_NAMES`]), the upstream default for a placed state.
const COMMAND_FACADE_DIRECTION: u8 = 2;

/// The registration keys, so a hot tick compares block identity instead of allocating a
/// string per block read. Registration runs before any hook.
static MANAGER_KEY: OnceLock<BlockKey> = OnceLock::new();
/// Every cable of the family and every facade (`runtime::CABLE_BLOCKS` +
/// `runtime::CABLE_FACADES`), each one a network member.
static CABLE_KEYS: OnceLock<[BlockKey; 12]> = OnceLock::new();
static WATER_TANK_KEY: OnceLock<BlockKey> = OnceLock::new();
/// The disk and the label gun, resolved once at registration.
static DISK_KEY: OnceLock<ItemKey> = OnceLock::new();
static GUN_KEY: OnceLock<ItemKey> = OnceLock::new();
/// The network tool, resolved once at registration.
static NETWORK_TOOL_KEY: OnceLock<ItemKey> = OnceLock::new();

/// What the last program tick did, and how far the manager has counted.
#[derive(Debug, Clone, Default)]
struct Entry {
    /// A hash of the program text, so a changed program recompiles.
    hash: u64,
    compiled: Option<Result<Program, ParseError>>,
    /// Upstream's `manager.tick`, which is not saved either.
    tick: u64,
    /// Program ticks that ran, and what the newest one moved.
    fired: u64,
    moved: u64,
    moves: usize,
    /// Upstream's `ManagerBlock.TRIGGERED` debounce: whether the manager was
    /// powered on the previous tick, so a rising edge is one pulse.
    powered: bool,
    /// Upstream's `ManagerBlockEntity.unprocessedRedstonePulses`, cleared
    /// after every program tick (`Program.tick`).
    pulses: u32,
}

/// One manager's state, keyed by its level and position. `LevelRef` is `Eq + Hash` but not
/// ordered, so this is a `HashMap`; nothing iterates it for output.
type Key = (LevelRef, Pos);
static STATE: Mutex<Option<HashMap<Key, Entry>>> = Mutex::new(None);

/// The managers whose block entity ticked this server tick, waiting for `level_tick_post`.
static QUEUED: Mutex<Vec<(LevelRef, Pos)>> = Mutex::new(Vec::new());

fn state() -> MutexGuard<'static, Option<HashMap<Key, Entry>>> {
    STATE.lock().expect("sfm state lock poisoned")
}

// ---------------------------------------------------------------------------
// The block entity: ticks queue, `level_tick_post` runs
// ---------------------------------------------------------------------------

/// The manager's block entity Part: it ticks, and its tick only queues the position.
pub(crate) struct ManagerPart;

/// The manager block's own clicks: an empty-hand click takes its disk out (the port's
/// stand-in for upstream's disk menu, whose GUI this slice does not port).
pub(crate) struct ManagerClicks;

#[mod_api::horizon_part]
impl BlockPart for ManagerPart {}

#[mod_api::horizon_part]
impl BlockPart for ManagerClicks {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<mod_api::InteractionResult> {
        extract_disk(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ManagerPart {
    /// The manager's block entity ticks (`EntityBlock.getTicker`).
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// Queue the manager for this tick's pass and change nothing of its own payload.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        if let Some(level) = level_in_place(host) {
            let mut queue = QUEUED.lock().expect("sfm tick queue poisoned");
            queue.push((level, event.pos));
        }
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
    }
}

/// The facade blocks' block entity Part: the painted state lives in its saved compound,
/// written by `/sfm facade`, so it ticks nothing and adds no creation payload.
pub(crate) struct FacadePart;

#[mod_api::horizon_part]
impl BlockPart for FacadePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for FacadePart {}

/// Declare the manager's block entity type (held by the manager block) and attach the Part.
pub(crate) fn register(registrar: &mut dyn Registrar) {
    let manager = registrar.block_key(MANAGER);
    let cables = network_block_keys(registrar);
    let _ = MANAGER_KEY.set(manager);
    let _ = CABLE_KEYS.set(cables);
    let _ = DISK_KEY.set(registrar.item_key(DISK_ID));
    let _ = GUN_KEY.set(registrar.item_key(LABEL_GUN_ID));
    let _ = NETWORK_TOOL_KEY.set(registrar.item_key(NETWORK_TOOL_ID));
    let kind = registrar
        .block_entity_type(MANAGER_TYPE)
        .blocks(&[MANAGER])
        .build();
    let _ = registrar.block_entity_part(&kind, ManagerPart);
    registrar.block_part(manager, ManagerClicks);
    register_press(registrar);
    register_water_tank(registrar);
    register_buffer(registrar);
    register_tunnels(registrar);
    register_facades(registrar);
}

/// Every cable and facade key: the six cables first, then each cable's facade, the two
/// lists in `CABLE_BLOCKS`/`CABLE_FACADES` order.
fn network_block_keys(registrar: &mut dyn Registrar) -> [BlockKey; 12] {
    let mut ids = [""; 12];
    for (index, id) in CABLE_BLOCKS.into_iter().enumerate() {
        ids[index] = id;
    }
    for (index, (_, facade)) in CABLE_FACADES.into_iter().enumerate() {
        ids[CABLE_BLOCKS.len() + index] = facade;
    }
    ids.map(|id| registrar.block_key(id))
}

/// Declare one block entity type per facade (upstream's `SFMBlockEntities` has
/// `CABLE_FACADE`, `FANCY_CABLE_FACADE`, …), each held by its own block.
fn register_facades(registrar: &mut dyn Registrar) {
    for (_, facade) in CABLE_FACADES {
        let path = facade.strip_prefix("sfm:").unwrap_or(facade);
        let kind = registrar.block_entity_type(path).blocks(&[facade]).build();
        let _ = registrar.block_entity_part(&kind, FacadePart);
    }
}

/// Answer the item and fluid capabilities of the block on the opposite side, as upstream's
/// capability proxy does for its tunnelled blocks.
fn register_tunnels(registrar: &mut dyn Registrar) {
    for id in [
        TUNNELLED_CABLE,
        TUNNELLED_FANCY_CABLE,
        TUNNELLED_CABLE_FACADE,
        TUNNELLED_FANCY_CABLE_FACADE,
    ] {
        let block = registrar.block_key(id);
        registrar.block_capability(&ITEMS, &block, |_, at, _, _| {
            Tunnel::at(at).map(|tunnel| {
                Box::new(TunnelItems(tunnel)) as Box<dyn ResourceHandler<ItemResource>>
            })
        });
        registrar.block_capability(&FLUIDS, &block, |_, at, _, _| {
            Tunnel::at(at).map(|tunnel| {
                Box::new(TunnelFluids(tunnel)) as Box<dyn ResourceHandler<FluidResource>>
            })
        });
    }
}

/// Declare the water tank's fluid capability. Upstream answers it from its block entity's
/// `FluidTank`, whose capacity is the network's, so the provider computes it per lookup
/// instead of the static tank list `block_fluids` takes.
fn register_water_tank(registrar: &mut dyn Registrar) {
    let tank = registrar.block_key(WATER_TANK);
    let _ = WATER_TANK_KEY.set(tank);
    registrar.block_capability(&FLUIDS, &tank, |_, at, _, _| {
        Some(Box::new(WaterTank {
            level: at.level,
            pos: at.pos,
        }) as Box<dyn ResourceHandler<FluidResource>>)
    });
    registrar.block_part(tank, WaterTankState);
}

/// The level whose block entities the server ticks now. A block-entity tick is not told its
/// level; the level in place is the one being ticked.
fn level_in_place(host: &dyn ServerHost) -> Option<LevelRef> {
    host.levels()
        .list_levels()
        .into_iter()
        .find(|level| level.in_place(host))
}

/// After the level's tick: every manager that ticked counts up and runs what is due.
pub(crate) fn on_level_tick_post(host: &mut dyn ServerHost, level: LevelRef) {
    let mut positions: Vec<Pos> = {
        let mut queue = QUEUED.lock().expect("sfm tick queue poisoned");
        let all = std::mem::take(&mut *queue);
        let mut here = Vec::new();
        for (queued_level, pos) in all {
            if queued_level == level {
                here.push(pos);
            } else {
                queue.push((queued_level, pos));
            }
        }
        here
    };
    positions.sort_unstable();
    positions.dedup();
    for pos in &positions {
        tick_manager(host, level, *pos);
    }
    // The presses whose piston head rose this tick print here, where their own
    // block entity is back in the world and may write its saved slots.
    let presses: Vec<Pos> = {
        let mut queue = PRESS_QUEUED.lock().expect("sfm press queue poisoned");
        let all = std::mem::take(&mut *queue);
        let mut here = Vec::new();
        for (queued_level, pos) in all {
            if queued_level == level {
                here.push(pos);
            } else {
                queue.push((queued_level, pos));
            }
        }
        here
    };
    for pos in presses {
        perform_print(host, level, pos);
    }
    // A manager that is gone takes its counter with it, as upstream's state died with the
    // block entity.
    let mut guard = state();
    if let Some(entries) = guard.as_mut() {
        entries.retain(|(entry_level, pos), _| *entry_level != level || positions.contains(pos));
    }
}

fn tick_manager(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    let Some(data) = host
        .block_entity(level, pos)
        .and_then(|entity| entity.data(host))
    else {
        return;
    };
    let text = program_text(&data);
    let labels = read_labels(&data);
    let hash = hash_text(&text);
    // Upstream's `ManagerBlock.neighborChanged` debounce: the manager is
    // powered when a neighbour (or the block above) powers it, and only a
    // rising edge is a new pulse. The program tick clears the queue after it
    // runs (`Program.tick`).
    let powered = level.has_neighbor_signal(&*host, pos)
        || level.has_neighbor_signal(&*host, [pos[0], pos[1] + 1, pos[2]]);
    let (tick, pulses) = {
        let mut guard = state();
        let entries = guard.get_or_insert_with(HashMap::new);
        let entry = entries.entry((level, pos)).or_default();
        if powered && !entry.powered {
            entry.pulses = entry.pulses.saturating_add(1);
        }
        entry.powered = powered;
        if entry.compiled.is_none() || entry.hash != hash {
            entry.compiled = Some(Program::parse(&text));
            entry.hash = hash;
            entry.fired = 0;
            entry.moved = 0;
            entry.moves = 0;
        }
        entry.tick = entry.tick.saturating_add(1);
        // Upstream clears the queue inside `Program.tick`, so an invalid
        // program keeps its pulses until it compiles.
        let pulses = if matches!(&entry.compiled, Some(Ok(_))) {
            std::mem::take(&mut entry.pulses)
        } else {
            entry.pulses
        };
        (entry.tick, pulses)
    };
    // The two clocks a trigger may read: the manager's own counter and the
    // level's game time (upstream's `Interval` alignments).
    let clocks = Clocks {
        manager_tick: tick,
        game_time: level
            .game_time(&*host)
            .and_then(|time| u64::try_from(time).ok()),
    };

    // Nothing to do on most ticks: only a due trigger is worth reading the network's
    // containers for.
    let runs: u32 = {
        let guard = state();
        match guard
            .as_ref()
            .and_then(|entries| entries.get(&(level, pos)))
        {
            Some(Entry {
                compiled: Some(Ok(program)),
                ..
            }) => program
                .triggers
                .iter()
                .map(|trigger| executions(trigger, clocks, pulses))
                .sum(),
            _ => 0,
        }
    };
    if runs == 0 {
        return;
    }

    let world = snapshot(host, level, pos, &labels);
    // Plan under the lock: a ROUND ROBIN cursor lives in the compiled program, as
    // upstream's lives in its parsed AST, so it must survive to the next tick.
    let mut moves: Vec<Move> = Vec::new();
    {
        let mut guard = state();
        let Some(Entry {
            compiled: Some(Ok(program)),
            ..
        }) = guard
            .as_mut()
            .and_then(|entries| entries.get_mut(&(level, pos)))
        else {
            return;
        };
        for trigger in program.triggers.iter_mut() {
            // A pulse trigger runs its block once per pulse, as upstream's
            // `RedstoneTrigger.tick` loops it.
            for _ in 0..executions(trigger, clocks, pulses) {
                moves.extend(plan(trigger, &world));
            }
        }
    }
    let moved = execute(host, level, &moves);
    let mut guard = state();
    if let Some(entry) = guard
        .as_mut()
        .and_then(|entries| entries.get_mut(&(level, pos)))
    {
        entry.fired += u64::from(runs);
        entry.moved = moved;
        entry.moves = moves.len();
    }
}

// ---------------------------------------------------------------------------
// The network and the world one program tick sees
// ---------------------------------------------------------------------------

/// The position one block along `direction`.
fn step(pos: Pos, direction: Direction) -> Pos {
    let [dx, dy, dz] = direction.normal();
    [pos[0] + dx, pos[1] + dy, pos[2] + dz]
}

/// Whether `found` is one of the cable family's blocks.
fn is_cable(found: BlockKey) -> bool {
    CABLE_KEYS.get().is_some_and(|keys| keys.contains(&found))
}

/// Whether `pos` holds a cable of the family.
fn is_cable_at(host: &dyn Host, level: LevelRef, pos: Pos) -> bool {
    level.block(host, pos).is_some_and(is_cable)
}

/// Whether `pos` holds a manager or a cable.
fn is_member(host: &dyn Host, level: LevelRef, pos: Pos) -> bool {
    let Some(found) = level.block(host, pos) else {
        return false;
    };
    MANAGER_KEY.get().is_some_and(|key| *key == found) || is_cable(found)
}

/// Whether `pos` holds the block registered under `key`.
fn is_block(host: &dyn Host, level: LevelRef, pos: Pos, key: &OnceLock<BlockKey>) -> bool {
    let Some(found) = level.block(host, pos) else {
        return false;
    };
    key.get().is_some_and(|wanted| *wanted == found)
}

/// The positions the manager's cable network reaches: its cables and managers, and the
/// blocks touching them. Upstream's `isAdjacentToCable` refuses everything else, so a
/// labelled chest with no cable beside it is invisible.
fn network(host: &dyn Host, level: LevelRef, manager: Pos) -> Vec<Pos> {
    // A set walk with a visit budget: the membership test is asked once per position and a
    // player-built network cannot turn one tick into an unbounded read (the review finding).
    let members = walk_members(manager, MAX_NETWORK_VISITS, |pos| {
        is_member(host, level, pos)
    });
    let mut reachable: std::collections::BTreeSet<Pos> = std::collections::BTreeSet::new();
    for member in &members {
        reachable.insert(*member);
        for direction in Direction::ALL {
            reachable.insert(step(*member, direction));
        }
    }
    reachable.into_iter().collect()
}

/// The world one program tick sees: what the network reaches, the manager's labels, the
/// slots of every labelled container among them, and the redstone level at the manager.
fn snapshot(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, labels: &[Labelled]) -> World {
    let reachable = network(&*host, level, pos);
    let reachable_set: std::collections::BTreeSet<Pos> = reachable.iter().copied().collect();
    let mut slots: Vec<Slot> = Vec::new();
    let mut seen: std::collections::BTreeSet<Pos> = std::collections::BTreeSet::new();
    for entry in labels {
        if !reachable_set.contains(&entry.pos) || !seen.insert(entry.pos) {
            continue;
        }
        for side in 0..6usize {
            let direction = Direction::ALL[side];
            if let Some(handler) = level.capability(host, &ITEMS, entry.pos, Some(direction)) {
                for index in 0..handler.size(host) {
                    // Every slot the side reaches is recorded, empty ones included: an empty
                    // destination slot is exactly what an OUTPUT needs (its side is otherwise
                    // invisible, so a program could not fill a fresh chest). The item of an
                    // empty slot is the empty id, which matches no filter and is skipped by
                    // every gather.
                    let resource = handler.resource(host, index);
                    let id = resource
                        .as_ref()
                        .map(|resource| resource.item().id(&*host))
                        .unwrap_or_default();
                    let count = u64::from(handler.amount(host, index));
                    slots.push(Slot {
                        pos: entry.pos,
                        side: side as u8,
                        index,
                        kind: ResourceKind::Item,
                        resource: id,
                        count,
                        can_take: resource.is_some() && count > 0,
                    });
                }
            }
            // The same block may answer the fluid capability too (a tank block, or a
            // cauldron): its tanks are slots of the fluid kind, numbered per side.
            if let Some(handler) = level.capability(host, &FLUIDS, entry.pos, Some(direction)) {
                for index in 0..handler.size(host) {
                    let resource = handler.resource(host, index);
                    let id = resource
                        .as_ref()
                        .map(|resource| fluid_id(&*host, resource))
                        .unwrap_or_default();
                    let count = u64::from(handler.amount(host, index));
                    slots.push(Slot {
                        pos: entry.pos,
                        side: side as u8,
                        index,
                        kind: ResourceKind::Fluid,
                        resource: id,
                        count,
                        can_take: resource.is_some() && count > 0,
                    });
                }
            }
        }
    }
    slots.sort_by_key(|slot| (slot.pos, slot.side, slot.index));
    // The `facing` property of each labelled block, for the relative sides
    // (`LEFT`/`RIGHT`/`FRONT`/`BACK`): upstream's `Side.resolve` reads
    // `HORIZONTAL_FACING`, else `FACING`, of the block it is reading. Both are
    // the one `facing` property, its value saying which (a horizontal value is
    // never up/down), so one read serves both. A block without one is absent,
    // and a relative side on it resolves to no side.
    let mut facing: Vec<(Pos, u8)> = Vec::new();
    for entry in labels {
        if !reachable_set.contains(&entry.pos) || facing.iter().any(|(at, _)| *at == entry.pos) {
            continue;
        }
        if let Some(value) = level.block_property(&*host, entry.pos, "facing")
            && let Some(index) = facing_index(&value)
        {
            facing.push((entry.pos, index));
        }
    }
    // The manager's own redstone level, which `REDSTONE` conditions compare
    // (upstream's `BoolRedstone` reads `level.getBestNeighborSignal(manager)`).
    let redstone = level.best_neighbor_signal(&*host, pos).unwrap_or(0);
    // The tags of every distinct resource in reach, for `WITH TAG`: the pin's
    // merged-tag service answers an item's or a fluid's tags by name, and the
    // pure half matches the clause. One read per distinct resource, not per slot.
    let mut seen_resources: std::collections::BTreeSet<(ResourceKind, &str)> =
        std::collections::BTreeSet::new();
    let mut tag_entries: Vec<(ResourceKind, String, Vec<String>)> = Vec::new();
    for slot in &slots {
        if slot.resource.is_empty() || !seen_resources.insert((slot.kind, slot.resource.as_str())) {
            continue;
        }
        let names: Vec<String> = match slot.kind {
            ResourceKind::Item => {
                let Ok(identifier) = Identifier::parse(&slot.resource) else {
                    continue;
                };
                let Some(key) = host.item_key(&identifier) else {
                    continue;
                };
                let Some(tag_keys) = host.tags().item_tags(key) else {
                    continue;
                };
                tag_keys
                    .iter()
                    .filter_map(|tag| host.tags().name(*tag))
                    .map(|name| name.to_string())
                    .collect()
            }
            ResourceKind::Fluid => {
                let Some(key) = host.fluid_key(&slot.resource) else {
                    continue;
                };
                let Some(tag_keys) = host.tags().fluid_tags(key) else {
                    continue;
                };
                tag_keys
                    .iter()
                    .filter_map(|tag| host.tags().name(*tag))
                    .map(|name| name.to_string())
                    .collect()
            }
        };
        tag_entries.push((slot.kind, slot.resource.clone(), names));
    }
    let tags = TagTable::new(tag_entries);
    World {
        reachable,
        labels: labels.to_vec(),
        slots,
        redstone,
        tags,
        facing,
    }
}

/// The `facing` property's value as a `Direction::ALL` index: what the
/// relative sides resolve through (upstream's `Side.resolve`).
fn facing_index(value: &str) -> Option<u8> {
    match value {
        "down" => Some(0),
        "up" => Some(1),
        "north" => Some(2),
        "south" => Some(3),
        "west" => Some(4),
        "east" => Some(5),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The moves
// ---------------------------------------------------------------------------

/// Runs the plan's moves in one transaction per program tick: what a target refuses goes
/// back into the source slot, so a move never loses an item. Answers how many items moved.
///
/// A remainder the source can no longer take aborts the whole tick: [`settle`] answers `Err`,
/// the transaction rolls back, and nothing leaves any source (the review finding).
fn execute(host: &mut dyn ServerHost, level: LevelRef, moves: &[Move]) -> u64 {
    if moves.is_empty() {
        return 0;
    }
    host.transaction(|host, tx| {
        let mut moved = 0u64;
        for step in moves {
            moved += match step.kind {
                ResourceKind::Item => run_item_move(host, tx, level, step)?,
                ResourceKind::Fluid => run_fluid_move(host, tx, level, step)?,
            };
        }
        Ok::<u64, ()>(moved)
    })
    .unwrap_or(0)
}

/// One move: up to `step.max` of `step.resource` out of the source side into the target side.
fn run_item_move(
    host: &mut dyn ServerHost,
    tx: &Transaction,
    level: LevelRef,
    step: &Move,
) -> Result<u64, ()> {
    let max = u32::try_from(step.max).unwrap_or(u32::MAX);
    if max == 0 {
        return Ok(0);
    }
    let from = Direction::ALL[usize::from(step.from_side)];
    let to = Direction::ALL[usize::from(step.to_side)];
    let Some(source) = level.capability(host, &ITEMS, step.from, Some(from)) else {
        return Ok(0);
    };
    let (index, resource) = match step.from_slot {
        // A `SLOTS` range named the exact source slot: read it, never an
        // earlier slot that happens to hold the same item.
        Some(index) => {
            let Some(resource) = source.resource(host, index) else {
                return Ok(0);
            };
            if resource.item().id(&*host) != step.resource {
                return Ok(0);
            }
            (index, resource)
        }
        None => match first_of(host, &source, &step.resource) {
            Some(found) => found,
            None => return Ok(0),
        },
    };
    let Some(target) = level.capability(host, &ITEMS, step.to, Some(to)) else {
        return Ok(0);
    };
    let taken = source.extract(host, tx, index, &resource, max);
    if taken == 0 {
        return Ok(0);
    }
    // `EMPTY SLOTS IN` or `SLOTS` selected the destination slot in the plan;
    // without one the handler chooses (it stacks onto a matching slot before an
    // empty one).
    let put = match step.to_slot {
        Some(index) => target.insert(host, tx, index, &resource, taken),
        None => target.insert_any(host, tx, &resource, taken),
    };
    if put == taken {
        return Ok(u64::from(put));
    }
    // Give the refused part back: the slot it came from has room for it again, and the whole
    // program tick is one transaction. A source that cannot take it back is a lost item, so
    // the tick is rolled back instead of committed.
    let returned = source.insert(host, tx, index, &resource, taken - put);
    Ok(u64::from(settle(taken, put, returned).map_err(|_| ())?))
}

/// One fluid move: up to `step.max` millibuckets of `step.resource` out of the
/// source side's tank into the target side's, through the pin's fluid
/// capability. What the target refuses goes back into the source tank.
fn run_fluid_move(
    host: &mut dyn ServerHost,
    tx: &Transaction,
    level: LevelRef,
    step: &Move,
) -> Result<u64, ()> {
    let max = u32::try_from(step.max).unwrap_or(u32::MAX);
    if max == 0 {
        return Ok(0);
    }
    let from = Direction::ALL[usize::from(step.from_side)];
    let to = Direction::ALL[usize::from(step.to_side)];
    let Some(source) = level.capability(host, &FLUIDS, step.from, Some(from)) else {
        return Ok(0);
    };
    let (index, resource) = match step.from_slot {
        Some(index) => {
            let Some(resource) = source.resource(host, index) else {
                return Ok(0);
            };
            if fluid_id(&*host, &resource) != step.resource {
                return Ok(0);
            }
            (index, resource)
        }
        None => match first_fluid_of(host, &source, &step.resource) {
            Some(found) => found,
            None => return Ok(0),
        },
    };
    let Some(target) = level.capability(host, &FLUIDS, step.to, Some(to)) else {
        return Ok(0);
    };
    let taken = source.extract(host, tx, index, &resource, max);
    if taken == 0 {
        return Ok(0);
    }
    let put = match step.to_slot {
        Some(index) => target.insert(host, tx, index, &resource, taken),
        None => target.insert_any(host, tx, &resource, taken),
    };
    if put == taken {
        return Ok(u64::from(put));
    }
    let returned = source.insert(host, tx, index, &resource, taken - put);
    Ok(u64::from(settle(taken, put, returned).map_err(|_| ())?))
}

/// The id of a fluid a tank holds (`minecraft:water`); empty for an
/// unresolved saved fluid.
///
/// The pin resolves a fluid name to a key (`Host::fluid_key`) but exposes no
/// reverse read, so the registry's own name list is inverted here (one lookup
/// per name, and the list is small).
fn fluid_id(host: &dyn Host, resource: &FluidResource) -> String {
    let Some(key) = resource.fluid().key() else {
        return String::new();
    };
    fluid_names(host)
        .into_iter()
        .find(|(seen, _)| *seen == key)
        .map(|(_, name)| name)
        .unwrap_or_default()
}

/// Every registered fluid's key and id, read from the fluid registry.
fn fluid_names(host: &dyn Host) -> Vec<(FluidKey, String)> {
    let mut names = Vec::new();
    for id in host.registry_entries("minecraft:fluid").unwrap_or_default() {
        let name = id.to_string();
        if let Some(key) = host.fluid_key(&name) {
            names.push((key, name));
        }
    }
    names
}

/// The first tank of `handler` holding `fluid`, and the resource it holds.
fn first_fluid_of(
    host: &mut dyn ServerHost,
    handler: &Capability<dyn ResourceHandler<FluidResource>>,
    fluid: &str,
) -> Option<(usize, FluidResource)> {
    for index in 0..handler.size(host) {
        let Some(resource) = handler.resource(host, index) else {
            continue;
        };
        if fluid_id(&*host, &resource) == fluid {
            return Some((index, resource));
        }
    }
    None
}

/// The first slot of `handler` holding `item`, and the resource it holds.
fn first_of(
    host: &mut dyn ServerHost,
    handler: &Capability<dyn ResourceHandler<ItemResource>>,
    item: &str,
) -> Option<(usize, ItemResource)> {
    for index in 0..handler.size(host) {
        let Some(resource) = handler.resource(host, index) else {
            continue;
        };
        if resource.item().id(&*host) == item {
            return Some((index, resource));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// The water tank
// ---------------------------------------------------------------------------

/// The water tank's fluid handler, read from the world on every call: one tank whose
/// capacity is its network's (`2^(n-1)` buckets over the network's active members,
/// upstream's `WaterTankBlockEntity.updateTankCapacity`), holding water while the tank is
/// active. Upstream's `drain` hands out water without draining, so extraction never
/// changes anything, and its `FluidTank(0, fluidStack -> false)` refuses every fill.
struct WaterTank {
    level: LevelRef,
    pos: Pos,
}

impl WaterTank {
    /// Whether this tank itself is active: two adjacent water sources (`in_water`).
    fn active(&self, host: &dyn Host) -> bool {
        water_tank_active(water_sources_at(host, self.level, self.pos))
    }

    /// The number of active members in this tank's six-way network, itself included.
    fn active_members(&self, host: &dyn Host) -> u32 {
        let Some(tank) = WATER_TANK_KEY.get().copied() else {
            return 0;
        };
        let level = self.level;
        let members = walk_members(self.pos, MAX_NETWORK_VISITS, |pos| {
            level.block(host, pos) == Some(tank)
        });
        u32::try_from(
            members
                .into_iter()
                .filter(|pos| water_tank_active(water_sources_at(host, level, *pos)))
                .count(),
        )
        .unwrap_or(u32::MAX)
    }

    /// The tank capacity of one network member, in millibuckets.
    fn tank_capacity(&self, host: &dyn Host) -> u32 {
        water_tank_capacity(self.active_members(host))
    }

    /// Whether `resource` is the water this tank holds.
    fn is_water(host: &dyn Host, resource: &FluidResource) -> bool {
        host.fluid_key("minecraft:water")
            .is_some_and(|water| resource.fluid().key() == Some(water))
    }
}

/// How many of `pos`'s six neighbours hold a water source fluid, as upstream's
/// `WaterTankBlock.hasWaterNeighbours` counts them (flowing water is not a source).
fn water_sources(
    pos: Pos,
    water: Option<FluidKey>,
    fluid_at: impl Fn(Pos) -> Option<FluidState>,
) -> u32 {
    let Some(water) = water else {
        return 0;
    };
    let mut sources = 0u32;
    for offset in FACE_OFFSETS {
        let beside = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
        if fluid_at(beside).is_some_and(|state| state.is_source() && state.fluid == water) {
            sources += 1;
        }
    }
    sources
}

/// [`water_sources`] through a game host and a level handle.
fn water_sources_at(host: &dyn Host, level: LevelRef, pos: Pos) -> u32 {
    water_sources(pos, host.fluid_key("minecraft:water"), |at| {
        level.fluid_state(host, at)
    })
}

/// [`water_sources`] on a level host alone: the water key is the water block's own
/// fluid identity, read through the level's state table (a bare `LevelHost` has no
/// fluid-name lookup).
fn level_water_sources(level: &dyn LevelHost, pos: Pos) -> u32 {
    let water = level
        .block_state_id("minecraft:water")
        .and_then(|state| level.state_fluid_state(state))
        .map(|fluid| fluid.fluid);
    water_sources(pos, water, |at| level.fluid_state(at))
}

/// The `in_water` state property, upstream's `WaterTankBlock.IN_WATER`.
const IN_WATER: &str = "in_water";
/// The `in_water` value the water around `pos` implies: `"true"` with two sources.
fn in_water_word(level: &dyn LevelHost, pos: Pos) -> &'static str {
    if water_tank_active(level_water_sources(level, pos)) {
        "true"
    } else {
        "false"
    }
}

/// Keeps the water tank's `in_water` state equal to "two adjacent water sources", as
/// upstream's `WaterTankBlock` sets it at placement and on every neighbour change: a
/// change schedules the block's own tick, which writes the property back.
pub(crate) struct WaterTankState;

#[mod_api::horizon_part]
impl BlockPart for WaterTankState {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let pos = [
            event.context.pos.x,
            event.context.pos.y,
            event.context.pos.z,
        ];
        Some(Some(level.state_with_property(
            event.state,
            IN_WATER,
            in_water_word(level, pos),
        )?))
    }

    fn neighbor_changed(&self, level: &mut dyn LevelTicksHost, event: &mut NeighborChangedEvent) {
        let Some(tank) = WATER_TANK_KEY.get().copied() else {
            return;
        };
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        level.schedule_block_tick(pos, tank, 1);
    }

    fn tick_block(&self, level: &mut dyn LevelWriteHost, event: &mut TickBlockEvent) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let want = in_water_word(level, pos);
        if level.state_property(event.state, IN_WATER) != Some(want) {
            // UPDATE_ALL, as upstream's `level.setBlock(pos, newState, Block.UPDATE_ALL)`.
            level.set_block_property(pos, IN_WATER, want, 3);
        }
        Flow::Continue
    }
}

impl ResourceHandler<FluidResource> for WaterTank {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        if index != 0 || !self.active(&*host) {
            return None;
        }
        let water = host.fluid_key("minecraft:water")?;
        Some(FluidResource::of(&FluidStack::new(water, 1)))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index == 0 && self.active(&*host) {
            self.tank_capacity(&*host)
        } else {
            0
        }
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> u32 {
        if index != 0 || !Self::is_water(&*host, resource) {
            return 0;
        }
        self.tank_capacity(&*host)
    }

    fn is_valid(&self, _: &mut dyn ServerHost, _: usize, _: &FluidResource) -> bool {
        false
    }

    fn insert(
        &self,
        _: &mut dyn ServerHost,
        _: &Transaction,
        _: usize,
        _: &FluidResource,
        _: u32,
    ) -> u32 {
        0
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if index != 0 || !self.active(&*host) || !Self::is_water(&*host, resource) {
            return 0;
        }
        amount.min(self.tank_capacity(&*host))
    }
}

// ---------------------------------------------------------------------------
// The buffer
// ---------------------------------------------------------------------------

/// The buffer block, upstream's capability buffer.
pub(crate) const BUFFER: &str = "sfm:buffer";
/// The block entity type this mod declares for the buffer.
const BUFFER_TYPE: &str = "buffer";
/// The buffer's own state property: which resource it last showed (upstream's
/// `BufferBlock.CONTAINED_RESOURCE`).
const BUFFER_RESOURCE: &str = "resource";
/// The buffer's saved contents: the item stack, or the fluid tank, and the
/// fields of each (the vanilla item-stack names).
const BUFFER_ITEM: &str = "Item";
const BUFFER_FLUID: &str = "Fluid";
const BUFFER_ID: &str = "id";
const BUFFER_COUNT: &str = "count";
const BUFFER_DAMAGE: &str = "damage";
const BUFFER_COMPONENTS: &str = "components";
const BUFFER_AMOUNT: &str = "amount";

/// The buffer block entity's saved contents: one item stack (`Item`) or one fluid
/// tank (`Fluid`), never both (upstream's `BufferBlockEntityContents` keeps one
/// non-empty handler at a time).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct BufferSaved {
    item: Option<SavedItem>,
    fluid: Option<SavedFluid>,
}

/// The item a buffer holds: its id, count, the damage component and the rest of
/// its component patch, the fields an `ItemStack` is made of.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SavedItem {
    id: String,
    count: u32,
    damage: Option<u32>,
    components: Option<Compound>,
}

/// The fluid a buffer holds: its id and millibuckets.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SavedFluid {
    id: String,
    amount: u32,
}

/// What the saved contents are as the pure rules see them.
fn buffer_contents(saved: &BufferSaved) -> crate::runtime::BufferContents {
    crate::runtime::BufferContents {
        item: saved
            .item
            .as_ref()
            .map(|item| (item.id.clone(), item.count)),
        fluid: saved
            .fluid
            .as_ref()
            .map(|fluid| (fluid.id.clone(), fluid.amount)),
    }
}

/// The buffer contents saved in a block entity's compound. A shape that is not
/// a saved stack or tank reads as absent, as the manager's own codecs do.
fn read_buffer(nbt: &Compound) -> BufferSaved {
    BufferSaved {
        item: read_saved_item(nbt),
        fluid: read_saved_fluid(nbt),
    }
}

/// The saved item: `{id, count, damage?, components?}`.
fn read_saved_item(nbt: &Compound) -> Option<SavedItem> {
    read_item_tag(nbt, BUFFER_ITEM)
}

/// The item saved under `key` in a block entity's compound: `{id, count, damage?, components?}`.
fn read_item_tag(nbt: &Compound, key: &str) -> Option<SavedItem> {
    let Tag::Compound(item) = tag(nbt, key)? else {
        return None;
    };
    read_saved_stack(item)
}

/// The item a compound in the saved shape is: `{id, count, damage?, components?}`.
fn read_saved_stack(item: &Compound) -> Option<SavedItem> {
    let Some(Tag::String(id)) = tag(item, BUFFER_ID) else {
        return None;
    };
    let count = match tag(item, BUFFER_COUNT) {
        Some(Tag::Int(count)) => u32::try_from(*count).unwrap_or(1),
        _ => 1,
    };
    let damage = match tag(item, BUFFER_DAMAGE) {
        Some(Tag::Int(damage)) => u32::try_from(*damage).ok(),
        _ => None,
    };
    let components = match tag(item, BUFFER_COMPONENTS) {
        Some(Tag::Compound(components)) => Some(components.clone()),
        _ => None,
    };
    Some(SavedItem {
        id: id.to_string_lossy(),
        count,
        damage,
        components,
    })
}

/// How a saved item is written: its registry id, count, damage and component patch.
fn saved_item_tag(item: &SavedItem) -> Compound {
    let mut entry = Compound::new();
    entry.insert(BUFFER_ID.into(), Tag::String(item.id.as_str().into()));
    entry.insert(
        BUFFER_COUNT.into(),
        Tag::Int(i32::try_from(item.count).unwrap_or(i32::MAX)),
    );
    if let Some(damage) = item.damage {
        entry.insert(
            BUFFER_DAMAGE.into(),
            Tag::Int(i32::try_from(damage).unwrap_or(i32::MAX)),
        );
    }
    if let Some(components) = &item.components {
        entry.insert(BUFFER_COMPONENTS.into(), Tag::Compound(components.clone()));
    }
    entry
}

/// The saved tank: `{id, amount}`.
fn read_saved_fluid(nbt: &Compound) -> Option<SavedFluid> {
    let Some(Tag::Compound(fluid)) = tag(nbt, BUFFER_FLUID) else {
        return None;
    };
    let Some(Tag::String(id)) = tag(fluid, BUFFER_ID) else {
        return None;
    };
    let amount = match tag(fluid, BUFFER_AMOUNT) {
        Some(Tag::Int(amount)) => u32::try_from(*amount).unwrap_or(0),
        _ => 0,
    };
    Some(SavedFluid {
        id: id.to_string_lossy(),
        amount,
    })
}

/// Write the buffer contents back, replacing both keys: a moved-out resource has
/// to disappear, and a merge cannot delete a key.
fn save_buffer(nbt: &mut Compound, saved: &BufferSaved) {
    clear(nbt, BUFFER_ITEM);
    clear(nbt, BUFFER_FLUID);
    if let Some(item) = &saved.item {
        nbt.insert(BUFFER_ITEM.into(), Tag::Compound(saved_item_tag(item)));
    }
    if let Some(fluid) = &saved.fluid {
        let mut entry = Compound::new();
        entry.insert(BUFFER_ID.into(), Tag::String(fluid.id.as_str().into()));
        entry.insert(
            BUFFER_AMOUNT.into(),
            Tag::Int(i32::try_from(fluid.amount).unwrap_or(i32::MAX)),
        );
        nbt.insert(BUFFER_FLUID.into(), Tag::Compound(entry));
    }
}

/// The live item stack a saved item is, resolved against the item registry.
fn saved_item_stack(host: &dyn Host, item: &SavedItem) -> Option<ItemStack> {
    let identifier = Identifier::parse(&item.id).ok()?;
    let key = host.item_key(&identifier)?;
    let mut stack = ItemStack::new(key, item.count)?;
    if let Some(damage) = item.damage {
        stack.set_damage(damage);
    }
    if let Some(components) = &item.components {
        stack.set_components(components.clone()).ok()?;
    }
    Some(stack)
}

/// How a live stack is saved: its registry id, count, damage and component patch.
fn save_item_stack(host: &dyn Host, stack: &ItemStack) -> SavedItem {
    SavedItem {
        id: stack.item().id(host),
        count: stack.count(),
        damage: stack.damage_component(),
        components: stack
            .components()
            .map(|components| components.as_nbt().clone()),
    }
}

/// The live fluid a saved tank is, resolved against the fluid registry.
fn saved_fluid_resource(host: &dyn Host, fluid: &SavedFluid) -> Option<FluidResource> {
    let key = host.fluid_key(&fluid.id)?;
    Some(FluidResource::of(&FluidStack::new(key, fluid.amount)))
}

/// The buffer's saved contents in its block entity.
fn read_buffer_at(host: &dyn Host, level: LevelRef, pos: Pos) -> BufferSaved {
    host.block_entity(level, pos)
        .and_then(|entity| entity.data(host))
        .map(|data| read_buffer(&data))
        .unwrap_or_default()
}

/// Write the contents back; false when the block entity is gone (nothing is written).
fn write_buffer_at(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    saved: &BufferSaved,
) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let mut data = entity.data(&*host).unwrap_or_else(Compound::new);
    save_buffer(&mut data, saved);
    entity.replace_data(host, data).unwrap_or(false)
}

/// Whether the buffer offers `kind`'s handler right now (only one kind at a time).
fn buffer_offers(host: &dyn Host, level: LevelRef, pos: Pos, kind: ResourceKind) -> bool {
    buffer_contents(&read_buffer_at(host, level, pos)).offers(kind)
}

/// Put items into the buffer: up to what its one slot takes, and only the item
/// (with these components) it already holds, or any item while it is empty.
fn insert_item(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    resource: &ItemResource,
    amount: u32,
) -> u32 {
    if amount == 0 {
        return 0;
    }
    let mut saved = read_buffer_at(&*host, level, pos);
    let incoming = resource.as_stack();
    let held = match &saved.item {
        Some(item) => match saved_item_stack(&*host, item) {
            Some(held) if held.is_stackable_with(incoming) => Some(held),
            _ => return 0,
        },
        None => None,
    };
    let mut contents = buffer_contents(&saved);
    let accepted = contents.insert(ResourceKind::Item, &incoming.item().id(&*host), amount);
    if accepted == 0 {
        return 0;
    }
    let stored = match held {
        Some(mut held) => {
            let _ = held.grow(accepted);
            held
        }
        None => match resource.to_stack(accepted) {
            Some(stack) => stack,
            None => return 0,
        },
    };
    saved.item = Some(save_item_stack(&*host, &stored));
    if write_buffer_at(host, level, pos, &saved) {
        accepted
    } else {
        0
    }
}

/// Take items out of the buffer, if it holds exactly this item (components too).
fn extract_item(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    resource: &ItemResource,
    amount: u32,
) -> u32 {
    if amount == 0 {
        return 0;
    }
    let mut saved = read_buffer_at(&*host, level, pos);
    let Some(item) = saved.item.clone() else {
        return 0;
    };
    let Some(stack) = saved_item_stack(&*host, &item) else {
        return 0;
    };
    if !resource.matches(&stack) {
        return 0;
    }
    let mut contents = buffer_contents(&saved);
    let taken = contents.extract(ResourceKind::Item, &item.id, amount);
    if taken == 0 {
        return 0;
    }
    saved.item = stack
        .shrink(taken)
        .map(|rest| save_item_stack(&*host, &rest));
    if write_buffer_at(host, level, pos, &saved) {
        taken
    } else {
        0
    }
}

/// Put fluid into the buffer's tank: up to an `int`'s worth, and only the fluid
/// it already holds, or any fluid while it is empty.
fn insert_fluid(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    resource: &FluidResource,
    amount: u32,
) -> u32 {
    if amount == 0 {
        return 0;
    }
    let id = fluid_id(&*host, resource);
    if id.is_empty() {
        return 0;
    }
    let mut saved = read_buffer_at(&*host, level, pos);
    if saved.fluid.as_ref().is_some_and(|fluid| fluid.id != id) {
        return 0;
    }
    let mut contents = buffer_contents(&saved);
    let accepted = contents.insert(ResourceKind::Fluid, &id, amount);
    if accepted == 0 {
        return 0;
    }
    saved.fluid = contents.fluid.map(|(id, amount)| SavedFluid { id, amount });
    if write_buffer_at(host, level, pos, &saved) {
        accepted
    } else {
        0
    }
}

/// Take fluid out of the buffer's tank, if it holds this fluid.
fn extract_fluid(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    resource: &FluidResource,
    amount: u32,
) -> u32 {
    if amount == 0 {
        return 0;
    }
    let mut saved = read_buffer_at(&*host, level, pos);
    let Some(fluid) = saved.fluid.clone() else {
        return 0;
    };
    let Some(stored) = saved_fluid_resource(&*host, &fluid) else {
        return 0;
    };
    if stored != *resource {
        return 0;
    }
    let mut contents = buffer_contents(&saved);
    let taken = contents.extract(ResourceKind::Fluid, &fluid.id, amount);
    if taken == 0 {
        return 0;
    }
    saved.fluid = contents.fluid.map(|(id, amount)| SavedFluid { id, amount });
    if write_buffer_at(host, level, pos, &saved) {
        taken
    } else {
        0
    }
}

/// The buffer's item handler: one slot backed by its block entity's saved
/// compound (upstream's `ItemStackHandler` over `BufferBlockEntityContents`).
struct BufferItems {
    level: LevelRef,
    pos: Pos,
}

impl ResourceHandler<ItemResource> for BufferItems {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        if index != 0 {
            return None;
        }
        let saved = read_buffer_at(&*host, self.level, self.pos);
        let stack = saved_item_stack(&*host, saved.item.as_ref()?)?;
        Some(ItemResource::of(&stack))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index != 0 {
            return 0;
        }
        read_buffer_at(&*host, self.level, self.pos)
            .item
            .map_or(0, |item| item.count)
    }

    fn capacity(&self, _: &mut dyn ServerHost, index: usize, _: &ItemResource) -> u32 {
        if index == 0 {
            crate::runtime::BufferContents::ITEM_CAPACITY
        } else {
            0
        }
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, _: &ItemResource) -> bool {
        index == 0 && buffer_offers(&*host, self.level, self.pos, ResourceKind::Item)
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        if index != 0 {
            return 0;
        }
        insert_item(host, self.level, self.pos, resource, amount)
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        if index != 0 {
            return 0;
        }
        extract_item(host, self.level, self.pos, resource, amount)
    }
}

/// The buffer's fluid handler: one tank backed by the same saved compound.
struct BufferTank {
    level: LevelRef,
    pos: Pos,
}

impl ResourceHandler<FluidResource> for BufferTank {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        if index != 0 {
            return None;
        }
        let saved = read_buffer_at(&*host, self.level, self.pos);
        saved_fluid_resource(&*host, saved.fluid.as_ref()?)
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index != 0 {
            return 0;
        }
        read_buffer_at(&*host, self.level, self.pos)
            .fluid
            .map_or(0, |fluid| fluid.amount)
    }

    fn capacity(&self, _: &mut dyn ServerHost, index: usize, _: &FluidResource) -> u32 {
        if index == 0 {
            crate::runtime::BufferContents::FLUID_CAPACITY
        } else {
            0
        }
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, _: &FluidResource) -> bool {
        index == 0 && buffer_offers(&*host, self.level, self.pos, ResourceKind::Fluid)
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if index != 0 {
            return 0;
        }
        insert_fluid(host, self.level, self.pos, resource, amount)
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if index != 0 {
            return 0;
        }
        extract_fluid(host, self.level, self.pos, resource, amount)
    }
}

/// The buffer's block entity Part: its `resource` state follows its contents,
/// as upstream's `BufferBlockEntity.serverTick` mirrors `lastUsedResource`.
pub(crate) struct BufferPart;

#[mod_api::horizon_part]
impl BlockPart for BufferPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for BufferPart {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let word = buffer_contents(&read_buffer(&event.entity.nbt)).state_word();
        if let Some(level) = level_in_place(host)
            && level
                .block_property(&*host, event.pos, BUFFER_RESOURCE)
                .as_deref()
                != Some(word)
        {
            host.set_block_property(event.pos, BUFFER_RESOURCE, word);
        }
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
    }
}

/// Declare the buffer's block entity type, its Part and its item and fluid
/// capabilities (upstream's `BufferBlockCapabilityProvider` answers every
/// resource type's handler from the entity's contents).
fn register_buffer(registrar: &mut dyn Registrar) {
    let kind = registrar
        .block_entity_type(BUFFER_TYPE)
        .blocks(&[BUFFER])
        .build();
    let _ = registrar.block_entity_part(&kind, BufferPart);
    registrar.block_entity_capability(&ITEMS, &kind, |host, at| {
        buffer_offers(&*host, at.level, at.pos, ResourceKind::Item).then(|| {
            Box::new(BufferItems {
                level: at.level,
                pos: at.pos,
            }) as Box<dyn ResourceHandler<ItemResource>>
        })
    });
    registrar.block_entity_capability(&FLUIDS, &kind, |host, at| {
        buffer_offers(&*host, at.level, at.pos, ResourceKind::Fluid).then(|| {
            Box::new(BufferTank {
                level: at.level,
                pos: at.pos,
            }) as Box<dyn ResourceHandler<FluidResource>>
        })
    });
}

// ---------------------------------------------------------------------------
// The tunnelled cables
// ---------------------------------------------------------------------------

/// A tunnelled block's pass-through: a capability asked on one side is the block on the
/// opposite side's, asked through the same side (upstream's `createCapabilityProxy`).
#[derive(Clone, Copy)]
struct Tunnel {
    level: LevelRef,
    pos: Pos,
    side: Direction,
}

thread_local! {
    /// Nested tunnel lookups on this thread: a tunnelled block answering another tunnelled
    /// block would ask forever, so a nested lookup answers nothing instead.
    static TUNNEL_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

impl Tunnel {
    /// The tunnel a capability query names: a query with no side reaches no face, as upstream's
    /// proxy answers null for one.
    fn at(at: BlockSide) -> Option<Self> {
        Some(Self {
            level: at.level,
            pos: at.pos,
            side: at.side?,
        })
    }

    /// The opposite position's `key` handler, asked through this tunnel's side, with `f` run
    /// inside the depth guard: a handler that forwards to another tunnel cannot recurse back.
    fn with_opposite<T: ?Sized + 'static, U>(
        &self,
        host: &mut dyn ServerHost,
        key: &CapabilityKey<T>,
        f: impl FnOnce(&mut dyn ServerHost, &Capability<T>) -> U,
    ) -> Option<U> {
        if TUNNEL_DEPTH.with(|depth| depth.get()) > 0 {
            return None;
        }
        let opposite = Direction::ALL[usize::from(crate::runtime::opposite_face(self.side as u8))];
        let offset = opposite.normal();
        let target = [
            self.pos[0] + offset[0],
            self.pos[1] + offset[1],
            self.pos[2] + offset[2],
        ];
        TUNNEL_DEPTH.with(|depth| depth.set(depth.get() + 1));
        let inner = self.level.capability(host, key, target, Some(self.side));
        let answer = inner.as_ref().map(|inner| f(host, inner));
        TUNNEL_DEPTH.with(|depth| depth.set(depth.get() - 1));
        answer
    }
}

/// The tunnelled blocks' item capability.
struct TunnelItems(Tunnel);

impl ResourceHandler<ItemResource> for TunnelItems {
    fn set_max_stack_size(&self, host: &mut dyn ServerHost, tx: &Transaction, limit: u32) -> bool {
        self.0
            .with_opposite(host, &ITEMS, |host, inner| {
                inner.set_max_stack_size(host, tx, limit)
            })
            .unwrap_or(false)
    }

    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.0
            .with_opposite(host, &ITEMS, |host, inner| inner.size(host))
            .unwrap_or(0)
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.0
            .with_opposite(host, &ITEMS, |host, inner| inner.resource(host, index))
            .flatten()
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.0
            .with_opposite(host, &ITEMS, |host, inner| inner.amount(host, index))
            .unwrap_or(0)
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> u32 {
        self.0
            .with_opposite(host, &ITEMS, |host, inner| {
                inner.capacity(host, index, resource)
            })
            .unwrap_or(0)
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        self.0
            .with_opposite(host, &ITEMS, |host, inner| {
                inner.is_valid(host, index, resource)
            })
            .unwrap_or(false)
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        self.0
            .with_opposite(host, &ITEMS, |host, inner| {
                inner.insert(host, tx, index, resource, amount)
            })
            .unwrap_or(0)
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        self.0
            .with_opposite(host, &ITEMS, |host, inner| {
                inner.extract(host, tx, index, resource, amount)
            })
            .unwrap_or(0)
    }

    fn insert_any(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        self.0
            .with_opposite(host, &ITEMS, |host, inner| {
                inner.insert_any(host, tx, resource, amount)
            })
            .unwrap_or(0)
    }

    fn extract_any(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        self.0
            .with_opposite(host, &ITEMS, |host, inner| {
                inner.extract_any(host, tx, resource, amount)
            })
            .unwrap_or(0)
    }
}

/// The tunnelled blocks' fluid capability.
struct TunnelFluids(Tunnel);

impl ResourceHandler<FluidResource> for TunnelFluids {
    fn set_max_stack_size(&self, host: &mut dyn ServerHost, tx: &Transaction, limit: u32) -> bool {
        self.0
            .with_opposite(host, &FLUIDS, |host, inner| {
                inner.set_max_stack_size(host, tx, limit)
            })
            .unwrap_or(false)
    }

    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.0
            .with_opposite(host, &FLUIDS, |host, inner| inner.size(host))
            .unwrap_or(0)
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        self.0
            .with_opposite(host, &FLUIDS, |host, inner| inner.resource(host, index))
            .flatten()
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.0
            .with_opposite(host, &FLUIDS, |host, inner| inner.amount(host, index))
            .unwrap_or(0)
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> u32 {
        self.0
            .with_opposite(host, &FLUIDS, |host, inner| {
                inner.capacity(host, index, resource)
            })
            .unwrap_or(0)
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> bool {
        self.0
            .with_opposite(host, &FLUIDS, |host, inner| {
                inner.is_valid(host, index, resource)
            })
            .unwrap_or(false)
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        self.0
            .with_opposite(host, &FLUIDS, |host, inner| {
                inner.insert(host, tx, index, resource, amount)
            })
            .unwrap_or(0)
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        self.0
            .with_opposite(host, &FLUIDS, |host, inner| {
                inner.extract(host, tx, index, resource, amount)
            })
            .unwrap_or(0)
    }

    fn insert_any(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        self.0
            .with_opposite(host, &FLUIDS, |host, inner| {
                inner.insert_any(host, tx, resource, amount)
            })
            .unwrap_or(0)
    }

    fn extract_any(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        self.0
            .with_opposite(host, &FLUIDS, |host, inner| {
                inner.extract_any(host, tx, resource, amount)
            })
            .unwrap_or(0)
    }
}

// ---------------------------------------------------------------------------
// The printing press
// ---------------------------------------------------------------------------

/// The printing press block (`assets/sfm/blockstates/printing_press.json`).
pub(crate) const PRINTING_PRESS: &str = "sfm:printing_press";
/// The press's block entity type (this mod's namespace) and recipe type.
const PRESS_TYPE: &str = "printing_press";
const PRESS_RECIPE_TYPE: &str = "sfm:printing_press";
/// The form item: the one item the press's form slot takes (it wraps a reference
/// stack; `xp_goop` is the enchanted book copy's ink, a recipe ingredient).
const FORM_ID: &str = "sfm:form";
/// The form's inner reference, kept in the form stack's own `CustomData`
/// (upstream stores it in the `sfm:form_reference` component; the port adds no
/// component type, so the payload rides where the disk's program does).
const FORM_REFERENCE: &str = "FormReference";

static FORM_KEY: OnceLock<ItemKey> = OnceLock::new();
/// The press block's own item, so a broken press can carry its contents.
static PRESS_ITEM_KEY: OnceLock<ItemKey> = OnceLock::new();

/// The printing press's Part: its clicks insert into and take from the three
/// slots (upstream has no menu for it), and its block entity tick notices a
/// piston head arriving above it, which is the print trigger.
pub(crate) struct PressPart;

#[mod_api::horizon_part]
impl BlockPart for PressPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::UseItemOnEvent<'_>,
    ) -> Option<mod_api::InteractionResult> {
        press_click(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<mod_api::InteractionResult> {
        press_take(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for PressPart {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// A piston head above the press is a press (upstream's `neighborChanged`).
    /// The block entity's own tick may not write its data, so a rising edge only
    /// queues the position; the pass at `level_tick_post` prints.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = level_in_place(host) else {
            return;
        };
        let pos = event.pos;
        let above = [pos[0], pos[1] + 1, pos[2]];
        let states = host.block_states();
        let head = level
            .block(&*host, above)
            .and_then(|key| states.name(key).ok())
            .is_some_and(|name| name == "minecraft:piston_head");
        let newly_pressed = {
            let mut pressed = PRESSED.lock().expect("sfm press state poisoned");
            let key = (level, pos);
            if head {
                if pressed.contains(&key) {
                    false
                } else {
                    pressed.push(key);
                    true
                }
            } else {
                pressed.retain(|entry| *entry != key);
                false
            }
        };
        if newly_pressed {
            PRESS_QUEUED
                .lock()
                .expect("sfm press queue poisoned")
                .push((level, pos));
        }
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
    }
}

/// Declare the press's block entity type, attach its Part, and register the
/// recipe type and serializer its copy recipes load through.
fn register_press(registrar: &mut dyn Registrar) {
    let _ = FORM_KEY.set(registrar.item_key(FORM_ID));
    let _ = PRESS_ITEM_KEY.set(registrar.item_key(PRINTING_PRESS));
    let kind = registrar
        .block_entity_type(PRESS_TYPE)
        .blocks(&[PRINTING_PRESS])
        .build();
    // The Part attached to the type also runs as the block's BlockPart (the
    // registrar expands it), so it is attached once.
    let _ = registrar.block_entity_part(&kind, PressPart);
    // The pin's recipe surface for mod types is read-only: declaring the type
    // and a serializer makes the game load and publish `sfm:printing_press`
    // files, and the press matches them in memory (`recipes_of_type` +
    // `recipe_ingredient`), the documented route for a mod-owned type.
    registrar.register_recipe_type(PRESS_RECIPE_TYPE);
    registrar.register_raw_recipe_serializer(PRESS_TYPE, PRESS_RECIPE_TYPE);
    // The disk reset is a special crafting recipe (the jar's
    // data/minecraft/recipe/disk_reset.json; upstream's `DiskResetRecipe
    // extends CustomRecipe`): registered against vanilla's crafting type, so
    // the crafting menu asks it to match a grid of disks.
    let disk = registrar.item_key(DISK_ID);
    registrar.register_crafting_recipe_serializer("disk_reset", DiskResetKind { disk });
}

/// The crafting kind of the jar's `sfm:disk_reset` special recipe: a grid with
/// only disks (at least one) yields that many empty disks (upstream's
/// `DiskResetRecipe`). The JSON carries only a category, so the decoded value
/// is a marker.
struct DiskResetKind {
    disk: ItemKey,
}

impl CraftingRecipeKind for DiskResetKind {
    type Value = u32;

    fn codec(&self) -> Option<CraftingRecipeCodec<Self::Value>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, json: &str) -> Result<Self::Value, String> {
        json.trim_start()
            .starts_with('{')
            .then_some(0)
            .ok_or_else(|| "a disk reset recipe is an object".to_owned())
    }

    fn write(&self, _: &Self::Value) -> Result<String, String> {
        Ok("{}".to_owned())
    }

    fn matches(&self, _: &Self::Value, grid: CraftingGrid) -> bool {
        disk_reset_count(&reset_cells(&self.disk, &grid)).is_some()
    }

    fn assemble(&self, _: &Self::Value, grid: CraftingGrid) -> Option<ItemStack> {
        let count = disk_reset_count(&reset_cells(&self.disk, &grid))?;
        ItemStack::new(self.disk, count)
    }
}

/// Map a crafting grid to the disk reset's view: an empty cell, a disk or
/// another item.
fn reset_cells(disk: &ItemKey, grid: &CraftingGrid) -> Vec<ResetCell> {
    grid.cells
        .iter()
        .map(|cell| match cell {
            Some(stack) if stack.count() > 0 => {
                if stack.item() == *disk {
                    ResetCell::Disk
                } else {
                    ResetCell::Other
                }
            }
            _ => ResetCell::Empty,
        })
        .collect()
}

/// The presses whose piston head rose this tick, waiting for `level_tick_post`.
static PRESS_QUEUED: Mutex<Vec<(LevelRef, Pos)>> = Mutex::new(Vec::new());
/// The presses already seen pressed, so one piston extension prints once.
static PRESSED: Mutex<Vec<(LevelRef, Pos)>> = Mutex::new(Vec::new());

/// The three saved slots of one press: what each holds, or nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct PressSaved {
    form: Option<SavedItem>,
    ink: Option<SavedItem>,
    paper: Option<SavedItem>,
}

impl PressSaved {
    fn slot(&self, slot: PressSlot) -> Option<&SavedItem> {
        match slot {
            PressSlot::Form => self.form.as_ref(),
            PressSlot::Ink => self.ink.as_ref(),
            PressSlot::Paper => self.paper.as_ref(),
        }
    }

    fn set(&mut self, slot: PressSlot, item: Option<SavedItem>) {
        match slot {
            PressSlot::Form => self.form = item,
            PressSlot::Ink => self.ink = item,
            PressSlot::Paper => self.paper = item,
        }
    }

    /// Every saved slot in form, ink, paper order (the press drops these).
    fn occupied(&self) -> Vec<SavedItem> {
        [self.form.clone(), self.ink.clone(), self.paper.clone()]
            .into_iter()
            .flatten()
            .collect()
    }
}

/// The press's slots saved in its block entity compound, under upstream's own
/// `form`/`ink`/`paper` keys.
fn read_press_data(nbt: &Compound) -> PressSaved {
    PressSaved {
        form: read_item_tag(nbt, PressSlot::Form.key()),
        ink: read_item_tag(nbt, PressSlot::Ink.key()),
        paper: read_item_tag(nbt, PressSlot::Paper.key()),
    }
}

/// Write the slots back, replacing each key: a taken item has to disappear and a
/// merge cannot delete a key.
fn save_press_data(nbt: &mut Compound, saved: &PressSaved) {
    for slot in [PressSlot::Form, PressSlot::Ink, PressSlot::Paper] {
        clear(nbt, slot.key());
        if let Some(item) = saved.slot(slot) {
            nbt.insert(slot.key().into(), Tag::Compound(saved_item_tag(item)));
        }
    }
}

fn read_press(host: &dyn Host, level: LevelRef, pos: Pos) -> PressSaved {
    host.block_entity(level, pos)
        .and_then(|entity| entity.data(host))
        .map(|data| read_press_data(&data))
        .unwrap_or_default()
}

fn write_press(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, saved: &PressSaved) -> bool {
    edit_manager(host, level, pos, |data| {
        save_press_data(data, saved);
        true
    })
}

/// The inner stack a form wraps, read from its `CustomData` payload.
fn form_reference(host: &dyn Host, form: &ItemStack) -> Option<ItemStack> {
    let payload = stack_payload(form);
    let Tag::Compound(inner) = tag(&payload, FORM_REFERENCE)? else {
        return None;
    };
    let saved = read_saved_stack(inner)?;
    saved_item_stack(host, &saved)
}

/// One item of `stack`, or none for an empty stack.
fn one_of(stack: &ItemStack) -> Option<ItemStack> {
    let mut one = stack.clone();
    one.set_count(1).ok()?;
    Some(one)
}

/// Whether a press slot would take `stack`: the form slot takes only a form, the
/// ink and paper slots any stack a carried press recipe names there.
fn press_slot_accepts(host: &dyn Host, slot: PressSlot, stack: &ItemStack) -> bool {
    match slot {
        PressSlot::Form => is_held_item(stack, &FORM_KEY),
        PressSlot::Ink | PressSlot::Paper => press_recipes(host).iter().any(|recipe| {
            press_ingredient(host, recipe, slot)
                .is_some_and(|ingredient| ingredient.test(host, stack))
        }),
    }
}

fn press_recipes(host: &dyn Host) -> std::sync::Arc<[mod_api::Recipe]> {
    host.recipes_of_type(PRESS_RECIPE_TYPE)
}

/// One named ingredient of a press recipe, resolved by the host's own parser.
fn press_ingredient(
    host: &dyn Host,
    recipe: &mod_api::Recipe,
    slot: PressSlot,
) -> Option<mod_api::Ingredient> {
    let json = recipe.json.to_string();
    let fields = crate::runtime::press_recipe_fields(&json)?;
    host.recipe_ingredient(fields.ingredient(slot))
        .ok()
        .flatten()
}

/// A click with a stack on the press: insert into the first slot upstream's
/// order accepts (one item; every press slot holds one), else into the next.
/// Upstream always answers SUCCESS on the press, even when nothing is taken.
fn press_click(
    host: &mut dyn ServerHost,
    event: &mut mod_api::UseItemOnEvent<'_>,
) -> Option<mod_api::InteractionResult> {
    let click = event.click;
    let stack = click.stack?;
    let level = click_level(&*host, click)?;
    let pos = click.pos;
    let mut saved = read_press(&*host, level, pos);
    let Some(slot) = crate::runtime::press_first(PRESS_INSERT_ORDER, |slot| {
        saved.slot(slot).is_none() && press_slot_accepts(&*host, slot, stack)
    }) else {
        return Some(mod_api::InteractionResult::Success);
    };
    let Some(one) = one_of(stack) else {
        return Some(mod_api::InteractionResult::Success);
    };
    saved.set(slot, Some(save_item_stack(&*host, &one)));
    if write_press(host, level, pos, &saved) {
        if let Some(player) = host.players().acting_player() {
            take_one(host, player, click.hand, stack);
        }
        let id = one.item().id(&*host);
        feedback(host, format!("sfm: {id} inserted into {}", slot.key()));
    }
    Some(mod_api::InteractionResult::Success)
}

/// An empty-hand click on the press: take out the first occupied slot in
/// upstream's order (paper, form, ink) into a free inventory slot.
fn press_take(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<mod_api::InteractionResult> {
    let click = event.click;
    let level = click_level(&*host, click)?;
    let pos = click.pos;
    let mut saved = read_press(&*host, level, pos);
    let Some(slot) =
        crate::runtime::press_first(PRESS_EXTRACT_ORDER, |slot| saved.slot(slot).is_some())
    else {
        return Some(mod_api::InteractionResult::Success);
    };
    let Some(stack) = saved
        .slot(slot)
        .and_then(|item| saved_item_stack(&*host, item))
    else {
        return Some(mod_api::InteractionResult::Success);
    };
    let Some(player) = host.players().acting_player() else {
        return Some(mod_api::InteractionResult::Success);
    };
    let slots = player.inventory_slots(host).unwrap_or_default();
    let selected = player
        .selected_slot(host)
        .and_then(|s| u32::try_from(s).ok());
    let Some(free) = free_slot(&*host, &slots, selected) else {
        feedback(
            host,
            "sfm: no empty inventory slot for the press's contents",
        );
        return Some(mod_api::InteractionResult::Success);
    };
    saved.set(slot, None);
    if !write_press(host, level, pos, &saved) {
        return Some(mod_api::InteractionResult::Success);
    }
    let _ = player.set_inventory_slot(host, free, Some(stack));
    feedback(
        host,
        format!("sfm: took {} out of {}", slot.key(), format_pos(pos)),
    );
    Some(mod_api::InteractionResult::Success)
}

/// Match a carried `sfm:printing_press` recipe against the press's slots and,
/// on a match, replace the paper with a copy of the form's inner stack (its
/// count is the paper's) and spend one ink.
fn perform_print(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    let saved = read_press(&*host, level, pos);
    let (Some(form), Some(ink), Some(paper)) = (&saved.form, &saved.ink, &saved.paper) else {
        return;
    };
    let Some(form_stack) = saved_item_stack(&*host, form) else {
        return;
    };
    let Some(ink_stack) = saved_item_stack(&*host, ink) else {
        return;
    };
    let Some(paper_stack) = saved_item_stack(&*host, paper) else {
        return;
    };
    let Some(inner) = form_reference(&*host, &form_stack) else {
        return;
    };
    let matched = press_recipes(&*host).iter().any(|recipe| {
        [PressSlot::Form, PressSlot::Ink, PressSlot::Paper]
            .into_iter()
            .all(|slot| {
                let stack = match slot {
                    PressSlot::Form => &inner,
                    PressSlot::Ink => &ink_stack,
                    PressSlot::Paper => &paper_stack,
                };
                press_ingredient(&*host, recipe, slot)
                    .is_some_and(|ingredient| ingredient.test(&*host, stack))
            })
    });
    if !matched {
        return;
    }
    let mut output = inner;
    let _ = output.set_count(paper_stack.count());
    let mut next = saved;
    next.paper = Some(save_item_stack(&*host, &output));
    let left = ink_stack.count().saturating_sub(1);
    next.ink = if left == 0 {
        None
    } else {
        let mut ink_left = ink_stack;
        let _ = ink_left.set_count(left);
        Some(save_item_stack(&*host, &ink_left))
    };
    write_press(host, level, pos, &next);
}

/// `/sfm form <item>`: wrap an item (its components included) in a form and put
/// it in the player's first free slot (upstream makes forms by dropping items
/// under a falling anvil; the pin has no falling-block hook, so this command is
/// the stand-in).
fn form_command(host: &mut dyn ServerHost, invocation: &CommandInvocation) {
    let Some(CommandArgumentValue::String(text)) = invocation.argument("stack") else {
        feedback(host, "usage: /sfm form <item>");
        return;
    };
    let inner = Identifier::parse(text)
        .ok()
        .and_then(|id| host.item_key(&id));
    let Some(key) = inner else {
        feedback(host, format!("sfm: unknown item {text:?}"));
        return;
    };
    let Some(player) = host.players().acting_player() else {
        feedback(host, "sfm: /sfm form needs a player");
        return;
    };
    // Upstream's anvil wraps the item entity as it is, components included; the
    // held stack is that item when it is the named one, so a program disk keeps
    // its program (a plain id would wrap a fresh disk).
    let selected = player
        .selected_slot(host)
        .and_then(|s| u32::try_from(s).ok());
    let held = selected.and_then(|slot| {
        player
            .inventory_slots(host)
            .unwrap_or_default()
            .into_iter()
            .find(|(at, stack)| *at == slot && stack.count() > 0 && stack.item() == key)
    });
    let inner = match &held {
        Some((_, stack)) => one_of(stack),
        None => ItemStack::new(key, 1),
    };
    let Some(inner) = inner else {
        return;
    };
    let inner = save_item_stack(&*host, &inner);
    let Some(form_key) = FORM_KEY.get() else {
        return;
    };
    let Some(form) = ItemStack::new(*form_key, 1) else {
        return;
    };
    let mut payload = Compound::new();
    payload.insert(FORM_REFERENCE.into(), Tag::Compound(saved_item_tag(&inner)));
    let form = with_payload(form, &payload);
    let slots = player.inventory_slots(host).unwrap_or_default();
    let selected = player
        .selected_slot(host)
        .and_then(|s| u32::try_from(s).ok());
    let Some(free) = free_slot(&*host, &slots, selected) else {
        feedback(host, "sfm: no empty inventory slot for the form");
        return;
    };
    if player.set_inventory_slot(host, free, Some(form)).is_err() {
        feedback(host, "sfm: the form could not be written");
        return;
    }
    // The wrapped stack left the hand once the form was written.
    if let Some((slot, stack)) = held {
        let left = stack.count().saturating_sub(1);
        let replacement = if left == 0 {
            None
        } else {
            let mut smaller = stack;
            let _ = smaller.set_count(left);
            Some(smaller)
        };
        let _ = player.set_inventory_slot(host, slot, replacement);
    }
    feedback(
        host,
        format!("sfm: made a form of {} x{}", inner.id, inner.count),
    );
}

/// `/sfm press <pos>`: what the press at `pos` holds, as `key=value` pairs
/// (`id#count`, or `none`), so the harness can match one field at a time. It
/// also reports how many press recipes are visible and read, and the first ink
/// field: a press with no recipe inserts nothing but the form.
fn press_readout(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    let saved = read_press(&*host, level, pos);
    let name = |item: &Option<SavedItem>| {
        item.as_ref().map_or_else(
            || "none".to_owned(),
            |item| format!("{}#{}", item.id, item.count),
        )
    };
    let recipes = press_recipes(&*host);
    let mut parsed = 0usize;
    let mut ink0 = "none".to_owned();
    for recipe in recipes.iter() {
        if let Some(fields) = crate::runtime::press_recipe_fields(&recipe.json.to_string()) {
            if parsed == 0 {
                ink0 = fields.ink.chars().take(48).collect();
            }
            parsed += 1;
        }
    }
    feedback(
        host,
        format!(
            "press pos={},{},{} form={} ink={} paper={} recipes={} parsed={parsed} ink0={ink0}",
            pos[0],
            pos[1],
            pos[2],
            name(&saved.form),
            name(&saved.ink),
            name(&saved.paper),
            recipes.len()
        ),
    );
}

// ---------------------------------------------------------------------------
// The disk and the label gun
// ---------------------------------------------------------------------------

/// Whether `stack` is the item registered under `key`.
fn is_held_item(stack: &ItemStack, key: &OnceLock<ItemKey>) -> bool {
    key.get().is_some_and(|wanted| *wanted == stack.item())
}

/// Whether a stack from an inventory listing is empty (the game lists empty
/// slots as air or a zero count).
fn is_empty_stack(host: &dyn Host, stack: &ItemStack) -> bool {
    stack.count() == 0 || stack.item().id(host) == "minecraft:air"
}

/// The inventory slot a hand's stack sits in: the selected hotbar slot for the
/// main hand, 40 for the off hand (vanilla's numbering).
fn hand_slot(player: PlayerRef, hand: Hand, host: &dyn Host) -> u32 {
    match hand {
        Hand::Main => player
            .selected_slot(host)
            .and_then(|slot| u32::try_from(slot).ok())
            .unwrap_or(0),
        _ => 40,
    }
}

/// The off-hand stack, read by vanilla's slot number: the inventory listing
/// carries only non-empty slots, so an empty off hand is `None`.
fn offhand_stack(host: &dyn ServerHost, player: PlayerRef) -> Option<ItemStack> {
    player
        .inventory_slots(host)?
        .into_iter()
        .find_map(|(slot, stack)| (slot == OFFHAND_SLOT).then_some(stack))
}

/// The click's level, from the dimension it names.
fn click_level(host: &dyn ServerHost, click: &BlockClick<'_>) -> Option<LevelRef> {
    host.level(click.dimension.key().id())
}

/// A stack's own data (`CustomData`), or an empty compound.
fn stack_payload(stack: &ItemStack) -> Compound {
    let Some(components) = stack.components() else {
        return Compound::new();
    };
    match tag(components.as_nbt(), CUSTOM_DATA) {
        Some(Tag::Compound(payload)) => payload.clone(),
        _ => Compound::new(),
    }
}

/// `stack` carrying `payload` as its `CustomData` (taken off when the payload is empty).
fn with_payload(mut stack: ItemStack, payload: &Compound) -> ItemStack {
    let mut patch = Compound::new();
    if payload.is_empty() && stack.components().is_some() {
        patch.insert(
            "!minecraft:custom_data".into(),
            Tag::Compound(Compound::new()),
        );
    } else if !payload.is_empty() {
        patch.insert(CUSTOM_DATA.into(), Tag::Compound(payload.clone()));
    }
    if !patch.is_empty() {
        let _ = stack.set_components(patch);
    }
    stack
}

/// Remove `key` from a compound (its key type is the SDK's, so match on the spelling).
fn clear(nbt: &mut Compound, key: &str) {
    let units: Vec<u16> = key.encode_utf16().collect();
    nbt.retain(|name, _| name.0 != units);
}

/// The label gun's saved state: its table, the active label, the click mode and
/// whether a click applies to the contiguous run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Gun {
    table: LabelTable,
    active: String,
    mode: GunMode,
    contiguous: bool,
}

/// Read a gun's payload (table, active label, mode, contiguous flag).
fn read_gun(nbt: &Compound) -> Gun {
    let mode = match tag(nbt, MODE) {
        Some(Tag::String(name)) => GunMode::parse(&name.to_string_lossy()).unwrap_or_default(),
        _ => GunMode::default(),
    };
    let contiguous = matches!(tag(nbt, CONTIGUOUS), Some(Tag::Int(1)));
    let active = match tag(nbt, ACTIVE_LABEL) {
        Some(Tag::String(name)) => name.to_string_lossy(),
        _ => String::new(),
    };
    Gun {
        table: read_table(nbt),
        active,
        mode,
        contiguous,
    }
}

/// Write a gun's payload back, replacing every key it owns.
fn write_gun(nbt: &mut Compound, gun: &Gun) {
    save_table(nbt, &gun.table);
    if gun.active.is_empty() {
        clear(nbt, ACTIVE_LABEL);
    } else {
        nbt.insert(ACTIVE_LABEL.into(), Tag::String(gun.active.as_str().into()));
    }
    nbt.insert(MODE.into(), Tag::String(gun.mode.name().into()));
    nbt.insert(
        CONTIGUOUS.into(),
        Tag::Int(if gun.contiguous { 1 } else { 0 }),
    );
}

/// Write the hand's stack back (a component write on the clicked stack is not
/// visible on the copy the hook was handed).
fn write_held(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: ItemStack) {
    let slot = hand_slot(player, hand, &*host);
    let _ = player.set_inventory_slot(host, slot, Some(stack));
}

/// Take one item off the hand's stack (the disk went into the manager).
fn take_one(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: &ItemStack) {
    let slot = hand_slot(player, hand, &*host);
    let left = stack.count().saturating_sub(1);
    let replacement = if left == 0 {
        None
    } else {
        let mut smaller = stack.clone();
        let _ = smaller.set_count(left);
        Some(smaller)
    };
    let _ = player.set_inventory_slot(host, slot, replacement);
}

/// The first free inventory slot: the selected one when it is free, else the
/// hotbar and main inventory, then the off hand. None when the player is full.
fn free_slot(host: &dyn Host, slots: &[(u32, ItemStack)], selected: Option<u32>) -> Option<u32> {
    let taken: std::collections::BTreeSet<u32> = slots
        .iter()
        .filter(|(_, stack)| !is_empty_stack(host, stack))
        .map(|(at, _)| *at)
        .collect();
    let free = |slot: u32| !taken.contains(&slot);
    selected
        .filter(|slot| free(*slot))
        .or_else(|| (0..=35).chain([40]).find(|slot| free(*slot)))
}

/// The disk item a manager's saved data carries: its program and label table.
fn disk_stack(data: &Compound) -> Option<ItemStack> {
    let key = *DISK_KEY.get()?;
    Some(with_payload(ItemStack::of(key), &disk_payload(data)))
}

/// `Hooks::use_item_on_block`: the disk into the manager, the label gun onto the
/// manager (push its labels) or onto any block (toggle its active label), and the
/// network tool onto a cable (paint its facade from the off-hand stack).
pub(crate) fn on_use_item_on_block(
    host: HostSide<'_>,
    event: &mut UseItemOnBlockEvent<'_>,
) -> Flow {
    match host {
        HostSide::Server(server) => on_use_item_on_block_server(server, event),
        HostSide::Client(client) => on_use_item_on_block_client(client, event),
    }
}

/// The client's pass: cancel the use of the network tool on a cable so the client
/// does not predict the off-hand block placement the server refuses. The server
/// paints and consumes the click; the client changes nothing.
fn on_use_item_on_block_client(
    host: &mut dyn ClientHost,
    event: &mut UseItemOnBlockEvent<'_>,
) -> Flow {
    if event.phase != UsePhase::Block {
        return Flow::Continue;
    }
    let click = event.click;
    let Some(stack) = click.stack else {
        return Flow::Continue;
    };
    if !is_held_item(stack, &NETWORK_TOOL_KEY) {
        return Flow::Continue;
    }
    let Some(level) = host.level(click.dimension.key().id()) else {
        return Flow::Continue;
    };
    let Some(clicked) = block_id(&*host, level, click.pos) else {
        return Flow::Continue;
    };
    if !is_facadable_block(&clicked) {
        return Flow::Continue;
    }
    *event.cancellation_result = mod_api::InteractionResult::Success;
    Flow::Cancel
}

/// The server's pass: the mod's items do their work here.
fn on_use_item_on_block_server(
    server: &mut dyn ServerHost,
    event: &mut UseItemOnBlockEvent<'_>,
) -> Flow {
    // Once per click, in the block phase: the item-before-block phase only runs
    // for an item that asks for it, and the item-after-block one only after the
    // block passed.
    if event.phase != UsePhase::Block {
        return Flow::Continue;
    }
    let click = event.click;
    let Some(stack) = click.stack else {
        return Flow::Continue;
    };
    let is_disk = is_held_item(stack, &DISK_KEY);
    let is_gun = is_held_item(stack, &GUN_KEY);
    let is_tool = is_held_item(stack, &NETWORK_TOOL_KEY);
    if !is_disk && !is_gun && !is_tool {
        return Flow::Continue;
    }
    let Some(level) = click_level(&*server, click) else {
        return Flow::Continue;
    };
    let pos = click.pos;
    let manager = manager_at(server, level, pos);
    if is_disk && !manager {
        return Flow::Continue;
    }
    let Some(player) = server.players().acting_player() else {
        return Flow::Continue;
    };
    if is_tool {
        // This port's arrangement: the tool is held and the paint is in the
        // off hand. A click that is not on a facadable block falls through, so
        // the off hand still places its block anywhere else.
        let paint = offhand_stack(&*server, player);
        if !network_tool_click(server, level, pos, click.hit.face, paint.as_ref()) {
            return Flow::Continue;
        }
        *event.cancellation_result = mod_api::InteractionResult::Success;
        return Flow::Cancel;
    }
    if is_disk {
        insert_disk(server, level, pos, stack, player, click.hand);
    } else if manager {
        let mode = read_gun(&stack_payload(stack)).mode;
        if mode == GunMode::Pull {
            pull_labels(server, level, pos, stack, player, click.hand);
        } else {
            push_labels(server, level, pos, stack);
        }
    } else {
        gun_click(server, level, pos, stack, player, click.hand);
    }
    *event.cancellation_result = mod_api::InteractionResult::Success;
    Flow::Cancel
}

/// `Hooks::right_click_block`: upstream's network tool arrangement (the tool in
/// the off hand, the paint in the main one), where an empty main hand clears.
/// The main-hand pass is the one read; a click whose off hand holds no tool is
/// left alone.
pub(crate) fn on_right_click_block(
    host: HostSide<'_>,
    event: &mut RightClickBlockEvent<'_>,
) -> Flow {
    let HostSide::Server(server) = host else {
        return Flow::Continue;
    };
    if event.cancelled {
        return Flow::Continue;
    }
    let click = event.click;
    if !matches!(click.hand, Hand::Main) {
        return Flow::Continue;
    }
    let Some(player) = server.players().acting_player() else {
        return Flow::Continue;
    };
    let offhand = offhand_stack(&*server, player);
    let offhand_is_tool = offhand
        .as_ref()
        .is_some_and(|stack| is_held_item(stack, &NETWORK_TOOL_KEY));
    if network_tool_paint_hand(false, offhand_is_tool) != Some(FacadeHand::Main) {
        return Flow::Continue;
    }
    let Some(level) = click_level(&*server, click) else {
        return Flow::Continue;
    };
    if !network_tool_click(server, level, click.pos, click.hit.face, click.stack) {
        return Flow::Continue;
    }
    *event.cancellation_result = mod_api::InteractionResult::Success;
    Flow::Cancel
}

/// The paint a network tool click uses: the block the paint stack places, its
/// default state and the paint's render shape, or air for an empty hand (a
/// clear). None when the stack places no block (a stick), which upstream also
/// plans nothing for (`Block.byItem` is air).
fn paint_of(
    host: &dyn Host,
    stack: Option<&ItemStack>,
) -> Option<(String, String, FacadeTransparency)> {
    let Some(stack) = stack.filter(|stack| !is_empty_stack(host, stack)) else {
        return Some((
            "minecraft:air".to_owned(),
            "minecraft:air".to_owned(),
            FacadeTransparency::Opaque,
        ));
    };
    let block = host.item_block(stack.item())?;
    let state = host.block_state_default(block)?;
    let name = host.block_states().name(block).ok().map(str::to_owned)?;
    let text = host.block_state_string(state)?;
    let solid = host.block_states().is_solid_render(state).unwrap_or(true);
    Some((name, text, FacadeTransparency::from_solid_render(solid)))
}

/// The network tool's click on a block: paint, clear or re-shape the clicked
/// cable's facade with `paint`'s stack (upstream's `FacadePlanner` with the
/// single spread, the click face as the saved direction). True when the click
/// was the tool's: the clicked block can carry a facade.
fn network_tool_click(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: [i32; 3],
    paint: Option<&ItemStack>,
) -> bool {
    let Some(clicked) = block_id(&*host, level, pos) else {
        return false;
    };
    if !is_facadable_block(&clicked) {
        return false;
    }
    let Some((paint_block, paint_state, transparency)) = paint_of(&*host, paint) else {
        feedback(host, "sfm: the held stack places no block to paint with");
        return true;
    };
    let direction = face_of_offset(face).unwrap_or(COMMAND_FACADE_DIRECTION);
    let plan = {
        let view_host: &dyn Host = &*host;
        let view = FacadeView {
            host: view_host,
            level,
        };
        facade_plan(
            pos,
            &paint_block,
            &paint_state,
            direction,
            FacadeSpread::Single,
            transparency,
            &view,
        )
    };
    let Some(plan) = plan else {
        return true;
    };
    let (set, skipped) = apply_facade_plan(host, level, &plan);
    feedback(
        host,
        format!(
            "sfm: facade {}: {set} position(s) set, {skipped} skipped",
            plan.name()
        ),
    );
    true
}

/// Right-click the manager with a disk: it goes into the disk slot and what it
/// carries becomes the manager's program and labels (upstream's disk is the
/// program's only home).
fn insert_disk(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    stack: &ItemStack,
    player: PlayerRef,
    hand: Hand,
) {
    let occupied = host
        .block_entity(level, pos)
        .and_then(|entity| entity.data(host))
        .is_some_and(|data| tag(&data, DISK).is_some());
    if occupied {
        feedback(host, "sfm: this manager already holds a disk");
        return;
    }
    let payload = stack_payload(stack);
    let inserted = edit_manager(host, level, pos, |data| {
        data.insert(DISK.into(), Tag::String(DISK_ID.into()));
        load_disk_payload(data, &payload);
        true
    });
    if inserted {
        take_one(host, player, hand, stack);
        feedback(host, "sfm: disk inserted");
    } else {
        feedback(host, "sfm: the disk could not be inserted");
    }
}

/// Right-click the manager with the label gun: merge the gun's labels into the
/// manager's table (upstream's push; it needs a disk, as upstream's does).
fn push_labels(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, stack: &ItemStack) {
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let Some(mut data) = entity.data(host) else {
        return;
    };
    if tag(&data, DISK).is_none() {
        feedback(host, "sfm: insert a disk first");
        return;
    }
    let gun = read_table(&stack_payload(stack));
    let mut table = read_table(&data);
    let added = table.merge(&gun);
    if added > 0 {
        save_table(&mut data, &table);
        let _ = entity.replace_data(host, data);
    }
    feedback(host, format!("sfm: pushed {added} label(s)"));
}

/// Right-click the manager with the label gun in pull mode: the manager's
/// labels (the disk's) replace the gun's, as upstream's disk-to-gun copy.
fn pull_labels(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    stack: &ItemStack,
    player: PlayerRef,
    hand: Hand,
) {
    let Some(data) = host
        .block_entity(level, pos)
        .and_then(|entity| entity.data(host))
    else {
        return;
    };
    if tag(&data, DISK).is_none() {
        feedback(host, "sfm: insert a disk first");
        return;
    }
    let pulled = read_table(&data);
    let mut payload = stack_payload(stack);
    let mut gun = read_gun(&payload);
    gun.table = pulled;
    write_gun(&mut payload, &gun);
    write_held(host, player, hand, with_payload(stack.clone(), &payload));
    feedback(host, format!("sfm: pulled {} label(s)", gun.table.count()));
}

/// Right-click a block with the label gun: the gun's mode decides what happens
/// to the target block or the contiguous run beside it.
fn gun_click(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    stack: &ItemStack,
    player: PlayerRef,
    hand: Hand,
) {
    let payload = stack_payload(stack);
    let mut gun = read_gun(&payload);
    let targets = if gun.contiguous {
        contiguous_at(host, level, pos)
    } else {
        vec![pos]
    };
    let message = match gun.mode {
        GunMode::Clear => {
            let removed = gun.table.clear_targets(&gun.active, &targets);
            format!(
                "sfm: cleared {removed} label(s) from {} block(s)",
                targets.len()
            )
        }
        GunMode::Pick => match gun.table.pick_next(&gun.active, &targets) {
            Some(next) => {
                gun.active = next.clone();
                format!("label gun: active label {next:?}")
            }
            None => "sfm: no labels on that block to pick".to_owned(),
        },
        // Pull only acts on a manager (handled above); on a block it is a toggle.
        GunMode::Toggle | GunMode::Pull => match gun.table.toggle_targets(&gun.active, &targets) {
            Some(on) => format!(
                "label {:?} {} {} block(s)",
                gun.active,
                if on { "on" } else { "off" },
                targets.len()
            ),
            None => "sfm: choose a label first with /sfm gun <name>".to_owned(),
        },
    };
    let mut next = payload;
    write_gun(&mut next, &gun);
    write_held(host, player, hand, with_payload(stack.clone(), &next));
    feedback(host, message);
}

/// The contiguous run of the clicked block: the positions of the same block
/// that touch a cable network discovered from the clicked block's cable
/// neighbours (upstream's `LabelGunPlanTargets.getTargets`).
fn contiguous_at(host: &mut dyn ServerHost, level: LevelRef, start: Pos) -> Vec<Pos> {
    let host: &dyn Host = &*host;
    let Some(block) = level.block(host, start) else {
        return vec![start];
    };
    let cables = cable_positions(host, level, start);
    contiguous_targets(
        start,
        MAX_NETWORK_VISITS,
        |pos| level.block(host, pos) == Some(block),
        |pos| {
            FACE_OFFSETS.iter().any(|offset| {
                cables.contains(&[pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]])
            })
        },
    )
}

/// The cable positions of every cable network touching `around`: upstream
/// discovers a network from each cable neighbour and collects its cables.
fn cable_positions(
    host: &dyn Host,
    level: LevelRef,
    around: Pos,
) -> std::collections::BTreeSet<Pos> {
    let mut cables = std::collections::BTreeSet::new();
    for offset in FACE_OFFSETS {
        let beside = [
            around[0] + offset[0],
            around[1] + offset[1],
            around[2] + offset[2],
        ];
        if !is_cable_at(host, level, beside) {
            continue;
        }
        for member in walk_members(beside, MAX_NETWORK_VISITS, |pos| {
            is_member(host, level, pos)
        }) {
            if is_cable_at(host, level, member) {
                cables.insert(member);
            }
        }
    }
    cables
}

/// An empty-hand click on the manager takes its disk out (the stand-in for
/// upstream's disk menu, whose GUI this slice does not port): the disk leaves
/// with the program and the labels, and the manager is left empty as one is
/// with no disk upstream.
fn extract_disk(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<mod_api::InteractionResult> {
    let click = event.click;
    let level = click_level(&*host, click)?;
    let pos = click.pos;
    if !manager_at(host, level, pos) {
        return None;
    }
    let data = host
        .block_entity(level, pos)
        .and_then(|entity| entity.data(host))?;
    tag(&data, DISK)?;
    let stack = disk_stack(&data)?;
    let player = host.players().acting_player()?;
    let slots = player.inventory_slots(host).unwrap_or_default();
    let selected = player
        .selected_slot(host)
        .and_then(|s| u32::try_from(s).ok());
    let Some(slot) = free_slot(&*host, &slots, selected) else {
        feedback(host, "sfm: no empty inventory slot for the disk");
        return Some(mod_api::InteractionResult::Success);
    };
    if player.set_inventory_slot(host, slot, Some(stack)).is_err() {
        feedback(host, "sfm: the disk could not be given back");
        return Some(mod_api::InteractionResult::Success);
    }
    let taken = edit_manager(host, level, pos, |data| {
        clear(data, DISK);
        clear(data, PROGRAM);
        clear(data, LABELS);
        true
    });
    if !taken {
        // The disk was already in the slot: take it back rather than duplicate it.
        let _ = player.set_inventory_slot(host, slot, None);
        return Some(mod_api::InteractionResult::Success);
    }
    feedback(host, "sfm: disk removed");
    Some(mod_api::InteractionResult::Success)
}

/// `Hooks::block_drops`: a broken manager gives back the disk it holds, with
/// its program and labels on it.
pub(crate) fn on_block_drops(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
    match level.state_block(event.state) {
        Some(MANAGER) => {}
        Some(PRINTING_PRESS) => {
            drop_press_contents(level, event);
            return Flow::Continue;
        }
        _ => return Flow::Continue,
    }
    let Some(entity) = event.block_entity else {
        return Flow::Continue;
    };
    let Some(data) = level.block_entity_data(entity) else {
        return Flow::Continue;
    };
    if tag(&data, DISK).is_none() {
        return Flow::Continue;
    }
    let Some(stack) = disk_stack(&data) else {
        return Flow::Continue;
    };
    let pos = event.pos;
    event.drops.push(mod_api::ItemDrop::new(
        stack,
        [
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + 0.5,
            f64::from(pos.z) + 0.5,
        ],
        [0.0, 0.0, 0.0],
        10,
    ));
    Flow::Continue
}

/// A broken press carries what it held on its own dropped item as
/// `minecraft:block_entity_data`, so placing it back restores the slots (the
/// campaign's storage-block route: `rftoolsutility` proved it in game). The
/// drops hook is given a level, not a host, so the saved compound is moved
/// as it stands rather than re-resolved into stacks.
fn drop_press_contents(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) {
    let Some(entity) = event.block_entity else {
        return;
    };
    let Some(data) = level.block_entity_data(entity) else {
        return;
    };
    if read_press_data(&data).occupied().is_empty() {
        return;
    }
    let Some(press_item) = PRESS_ITEM_KEY.get() else {
        return;
    };
    let mut payload = data;
    let id = format!("sfm:{PRESS_TYPE}");
    payload.insert("id".into(), Tag::String(id.as_str().into()));
    for drop in &mut *event.drops {
        if drop.stack.item() != *press_item {
            continue;
        }
        let mut patch = Compound::new();
        patch.insert(
            "minecraft:block_entity_data".into(),
            Tag::Compound(payload.clone()),
        );
        if drop.stack.set_components(patch).is_ok() {
            return;
        }
    }
}

// ---------------------------------------------------------------------------
// The cable facades
// ---------------------------------------------------------------------------

/// Save `facade` into a block entity's compound under `sfm:facade`, as upstream's
/// `FacadeData.save` does. The painted state is its canonical text, not vanilla's NBT
/// block-state payload: this pin has no `NbtUtils.readBlockState`, and `block_state_id`
/// resolves the text back to the same state (a recorded deviation).
fn save_facade(nbt: &mut Compound, facade: &FacadeData) {
    let (state, direction, texture) = facade.saved();
    let mut entry = Compound::new();
    entry.insert(FACADE_STATE.into(), Tag::String(state.into()));
    entry.insert(FACADE_DIRECTION.into(), Tag::String(direction.into()));
    entry.insert(FACADE_TEXTURE.into(), Tag::String(texture.into()));
    nbt.insert(FACADE_TAG.into(), Tag::Compound(entry));
}

/// The facade a block entity's compound holds, none when it carries none or names a face
/// or a texture mode the game does not know (upstream's `FacadeData.load` drops it).
fn read_facade(nbt: &Compound) -> Option<FacadeData> {
    let Some(Tag::Compound(entry)) = tag(nbt, FACADE_TAG) else {
        return None;
    };
    let text = |key: &str| match tag(entry, key) {
        Some(Tag::String(value)) => Some(value.to_string_lossy()),
        _ => None,
    };
    FacadeData::from_saved(
        &text(FACADE_STATE)?,
        &text(FACADE_DIRECTION)?,
        &text(FACADE_TEXTURE)?,
    )
}

/// The id of the block at `pos`.
fn block_id(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<String> {
    let key = level.block(host, pos)?;
    host.block_states().name(key).ok().map(str::to_owned)
}

/// The facade the block entity at `pos` holds.
fn facade_data(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<FacadeData> {
    let entity = host.block_entity(level, pos)?;
    let data = entity.data(host)?;
    read_facade(&data)
}

/// The state `facade_block` takes at `pos`: its default state with the six connection
/// properties the block there has (a facade keeps the cable's connections), and the
/// painted transparency when the block has the property.
fn facade_state(
    host: &dyn Host,
    level: LevelRef,
    pos: Pos,
    facade_block: &str,
    transparency: Option<FacadeTransparency>,
) -> Option<BlockState> {
    let facade_key = host.block_key(facade_block)?;
    let metadata = host.block_states();
    let mut state = host.block_state_default(facade_key)?;
    if let Some(old) = level.block_state(host, pos) {
        for name in FACE_NAMES {
            let Ok(Some(value)) = old.property(&metadata, name) else {
                continue;
            };
            if let Ok(next) = state.with(&metadata, name, value) {
                state = next;
            }
        }
    }
    if let Some(transparency) = transparency
        && let Ok(next) = state.with(&metadata, FACADE_TRANSPARENCY, transparency.name())
    {
        state = next;
    }
    Some(state)
}

/// Write `facade` into the block entity at `pos`.
fn write_facade_data(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    facade: &FacadeData,
) -> Result<bool, mod_api::BlockEntityError> {
    let entity = host
        .block_entity(level, pos)
        .ok_or(mod_api::BlockEntityError::Stale)?;
    let mut data = entity.data(&*host).unwrap_or_default();
    save_facade(&mut data, facade);
    entity.replace_data(host, data)
}

/// The facade plan's view of one level: the block at a position and the facade its block
/// entity holds.
struct FacadeView<'a> {
    host: &'a dyn Host,
    level: LevelRef,
}

impl FacadeView<'_> {
    fn read_block(&self, pos: Pos) -> Option<String> {
        block_id(self.host, self.level, pos)
    }

    fn read_facade(&self, pos: Pos) -> Option<FacadeData> {
        facade_data(self.host, self.level, pos)
    }
}

impl FacadeWorld for FacadeView<'_> {
    fn block(&self, pos: Pos) -> Option<String> {
        self.read_block(pos)
    }

    fn facade(&self, pos: Pos) -> Option<FacadeData> {
        self.read_facade(pos)
    }
}

/// Set one position's block and write its facade (or clear it). True when the position was
/// handled: the block was set or already stood, and the facade data was written when the
/// plan has one.
fn set_facade_block(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    state: BlockState,
    facade: Option<&FacadeData>,
) -> bool {
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    if level.set_block(host, pos, state, flags).is_err() {
        return false;
    }
    match facade {
        Some(facade) => write_facade_data(host, level, pos, facade).is_ok(),
        None => true,
    }
}

/// Apply a plan: every position's block is set and its facade written (apply), kept
/// (change) or dropped (clear). Returns the positions handled and the ones skipped.
fn apply_facade_plan(
    host: &mut dyn ServerHost,
    level: LevelRef,
    plan: &FacadePlan,
) -> (usize, usize) {
    let (mut set, mut skipped) = (0usize, 0usize);
    match plan {
        FacadePlan::Apply {
            facade,
            transparency,
            positions,
        } => {
            for &pos in positions {
                let Some(current) = block_id(&*host, level, pos) else {
                    skipped += 1;
                    continue;
                };
                let Some(facade_block) = facade_block_of(&current) else {
                    skipped += 1;
                    continue;
                };
                let state = facade_state(&*host, level, pos, facade_block, Some(*transparency));
                let Some(state) = state else {
                    skipped += 1;
                    continue;
                };
                if set_facade_block(host, level, pos, state, Some(facade)) {
                    set += 1;
                } else {
                    skipped += 1;
                }
            }
        }
        FacadePlan::Clear { positions } => {
            for &pos in positions {
                let Some(current) = block_id(&*host, level, pos) else {
                    skipped += 1;
                    continue;
                };
                let cable = match cable_for_facade(&current) {
                    Some(cable) => cable,
                    None => current.as_str(),
                };
                let state = facade_state(&*host, level, pos, cable, None);
                let Some(state) = state else {
                    skipped += 1;
                    continue;
                };
                if set_facade_block(host, level, pos, state, None) {
                    set += 1;
                } else {
                    skipped += 1;
                }
            }
        }
        FacadePlan::ChangeWorldBlock {
            facade_block,
            positions,
        } => {
            let facade_block = *facade_block;
            for &pos in positions {
                let Some(old_facade) = facade_data(&*host, level, pos) else {
                    // Nothing painted here: just the new cable (upstream's else branch).
                    let Some(cable) = cable_for_facade(facade_block) else {
                        skipped += 1;
                        continue;
                    };
                    let state = facade_state(&*host, level, pos, cable, None);
                    let Some(state) = state else {
                        skipped += 1;
                        continue;
                    };
                    if set_facade_block(host, level, pos, state, None) {
                        set += 1;
                    } else {
                        skipped += 1;
                    }
                    continue;
                };
                let transparency = level
                    .block_property(&*host, pos, FACADE_TRANSPARENCY)
                    .and_then(|word| FacadeTransparency::parse(&word))
                    .unwrap_or(FacadeTransparency::Opaque);
                let state = facade_state(&*host, level, pos, facade_block, Some(transparency));
                let Some(state) = state else {
                    skipped += 1;
                    continue;
                };
                if set_facade_block(host, level, pos, state, Some(&old_facade)) {
                    set += 1;
                } else {
                    skipped += 1;
                }
            }
        }
    }
    (set, skipped)
}

// ---------------------------------------------------------------------------
// The `/sfm` surface
// ---------------------------------------------------------------------------

/// The commands. Upstream has no commands: its program editor is a GUI on the disk, which
/// this slice does not port, so the program and the labels are set by command (precedent:
/// `/charginggadgets item`, `/ftbultimine shape`).
pub(crate) fn declare_commands(event: &mut RegisterCommandsEvent<'_>) {
    event
        .commands
        .push(Command::op("sfm program <pos:block_pos> <program:text>", 2));
    event
        .commands
        .push(Command::new("sfm show <pos:block_pos>"));
    event.commands.push(Command::op(
        "sfm label <pos:block_pos> <target:block_pos> <name:text>",
        2,
    ));
    event.commands.push(Command::op(
        "sfm unlabel <pos:block_pos> <target:block_pos> <name:text>",
        2,
    ));
    event
        .commands
        .push(Command::new("sfm labels <pos:block_pos>"));
    event
        .commands
        .push(Command::op("sfm tick <pos:block_pos> <value:integer>", 2));
    // The label gun's GUI is not ported, so its active label, mode and table are read and
    // set here. One usage per literal keeps every branch explicit (a bare prefix usage is
    // not executable in the merged tree, measured in run 49854382458).
    event.commands.push(Command::new("sfm gun info"));
    event.commands.push(Command::new("sfm gun <name:text>"));
    event
        .commands
        .push(Command::new("sfm gun mode <mode:text>"));
    event
        .commands
        .push(Command::new("sfm gun contiguous <value:text>"));
    event.commands.push(Command::new("sfm gun list"));
    // The network tool is not ported, so facades are applied here: the literal picks
    // upstream's spread (`SINGLE` when absent), and `show` reads a facade block entity.
    event
        .commands
        .push(Command::op("sfm facade <pos:block_pos> <paint:text>", 2));
    event.commands.push(Command::op(
        "sfm facade network <pos:block_pos> <paint:text>",
        2,
    ));
    event.commands.push(Command::op(
        "sfm facade same <pos:block_pos> <paint:text>",
        2,
    ));
    event.commands.push(Command::op(
        "sfm facade contiguous <pos:block_pos> <paint:text>",
        2,
    ));
    event
        .commands
        .push(Command::new("sfm facade show <pos:block_pos>"));
    // The printing press has no menu (upstream opens none either): its slots are
    // filled by clicking it, and these two commands stand in for the parts a
    // command can reach - making a form (upstream drops items under a falling
    // anvil, a hook this pin lacks) and reading the slots.
    event.commands.push(Command::new("sfm form <stack:text>"));
    event
        .commands
        .push(Command::new("sfm press <pos:block_pos>"));
}

const USAGE: &str = "usage: /sfm program|show|label|unlabel|labels|tick <x> <y> <z> … | /sfm gun [<name>|info|mode <mode>|contiguous <on|off|toggle>|list] | /sfm facade [network|same|contiguous] <x> <y> <z> <block state> | /sfm form | /sfm press <x> <y> <z>";

/// `/sfm program|show|label|unlabel|labels|tick`, with the arguments the command tree
/// resolved. Answers `Flow::Cancel` when it handled one.
pub(crate) fn run_command(host: &mut dyn ServerHost, event: &RunModCommandEvent<'_>) -> Flow {
    let invocation = event.command;
    if invocation.literals.first().map(String::as_str) != Some("sfm") {
        return Flow::Continue;
    }
    let Some(subcommand) = invocation.literals.get(1).map(String::as_str) else {
        feedback(host, USAGE);
        return Flow::Cancel;
    };
    if subcommand == "gun" {
        gun_command(host, invocation);
        return Flow::Cancel;
    }
    if subcommand == "facade" {
        facade_command(host, invocation);
        return Flow::Cancel;
    }
    if subcommand == "form" {
        form_command(host, invocation);
        return Flow::Cancel;
    }
    if subcommand == "press" {
        let Some(CommandArgumentValue::BlockPos(pos)) = invocation.argument("pos") else {
            feedback(host, "usage: /sfm press <x> <y> <z>");
            return Flow::Cancel;
        };
        let Some(level) = level_of(host, invocation) else {
            feedback(host, "sfm: no such dimension");
            return Flow::Cancel;
        };
        if !diagnostics_allowed(host, *pos) {
            feedback(host, INFO_DENIED);
            return Flow::Cancel;
        }
        press_readout(host, level, *pos);
        return Flow::Cancel;
    }
    let Some(CommandArgumentValue::BlockPos(pos)) = invocation.argument("pos") else {
        feedback(host, USAGE);
        return Flow::Cancel;
    };
    let pos = *pos;
    let Some(level) = level_of(host, invocation) else {
        feedback(host, format!("no {MANAGER} at {}", format_pos(pos)));
        return Flow::Cancel;
    };
    if !manager_at(host, level, pos) {
        feedback(host, format!("no {MANAGER} at {}", format_pos(pos)));
        return Flow::Cancel;
    }
    // `show` and `labels` report the manager's counters and its label table, which are its
    // owner's build, so they are a nearby read or an operator's, not a remote probe.
    if matches!(subcommand, "show" | "labels") && !diagnostics_allowed(host, pos) {
        feedback(host, INFO_DENIED);
        return Flow::Cancel;
    }
    match subcommand {
        "program" => {
            let text = match invocation.argument("program") {
                Some(CommandArgumentValue::String(text)) => text.replace(';', "\n"),
                _ => String::new(),
            };
            if text.trim().is_empty() {
                feedback(host, "usage: /sfm program <x> <y> <z> <program>");
                return Flow::Cancel;
            }
            if text.len() > MAX_PROGRAM_LENGTH {
                feedback(
                    host,
                    format!(
                        "the program is {} characters; the limit is {MAX_PROGRAM_LENGTH}",
                        text.len()
                    ),
                );
                return Flow::Cancel;
            }
            let compiled = Program::parse(&text);
            // The program is stored as typed, as upstream keeps it on the disk; an
            // unreadable one makes the manager report its state, not crash.
            set_program(host, level, pos, &text);
            match compiled {
                Ok(program) => feedback(
                    host,
                    format!(
                        "program set: {} trigger(s) at {}",
                        program.triggers.len(),
                        format_pos(pos)
                    ),
                ),
                Err(error) => feedback(
                    host,
                    format!("program set, but it does not compile: {error}"),
                ),
            }
        }
        "show" => show(host, level, pos),
        "label" | "unlabel" => {
            // The manager's position comes first, then the block to label (the label gun's
            // click, which a command cannot make).
            let target = match invocation.argument("target") {
                Some(CommandArgumentValue::BlockPos(target)) => *target,
                _ => {
                    feedback(
                        host,
                        format!("usage: /sfm {subcommand} <manager x y z> <block x y z> <name>"),
                    );
                    return Flow::Cancel;
                }
            };
            let name = match invocation.argument("name") {
                Some(CommandArgumentValue::String(name)) => name.trim().to_owned(),
                _ => String::new(),
            };
            if name.is_empty() {
                feedback(
                    host,
                    format!("usage: /sfm {subcommand} <manager x y z> <block x y z> <name>"),
                );
                return Flow::Cancel;
            }
            let adding = subcommand == "label";
            let changed = edit_manager(host, level, pos, |data| {
                if adding {
                    add_label(data, target, &name)
                } else {
                    remove_label(data, target, &name)
                }
            });
            let state = if adding { "on" } else { "off" };
            feedback(
                host,
                if changed {
                    format!("label {name:?} {state} {}", format_pos(target))
                } else {
                    format!("label {name:?} was already {state}")
                },
            );
        }
        "labels" => labels_readout(host, level, pos),
        "tick" => {
            let value = match invocation.argument("value") {
                Some(CommandArgumentValue::Integer(value)) => u64::try_from(*value).ok(),
                _ => None,
            };
            let Some(value) = value else {
                feedback(host, "usage: /sfm tick <x> <y> <z> <value>");
                return Flow::Cancel;
            };
            let mut guard = state();
            let entries = guard.get_or_insert_with(HashMap::new);
            let entry = entries.entry((level, pos)).or_default();
            entry.tick = value;
            drop(guard);
            feedback(host, format!("tick set to {value} at {}", format_pos(pos)));
        }
        _ => feedback(host, USAGE),
    }
    Flow::Cancel
}

/// The facade commands' usage.
const FACADE_USAGE: &str = "usage: /sfm facade [network|same|contiguous] <x> <y> <z> <block state> | /sfm facade show <x> <y> <z>";

/// `/sfm facade [network|same|contiguous] <pos> <block state>` and `show`: the network
/// tool's click (its item is not ported) and a readback of a facade block entity.
fn facade_command(host: &mut dyn ServerHost, invocation: &CommandInvocation) {
    let Some(level) = level_of(host, invocation) else {
        feedback(host, "sfm: no such dimension");
        return;
    };
    let Some(CommandArgumentValue::BlockPos(pos)) = invocation.argument("pos") else {
        feedback(host, FACADE_USAGE);
        return;
    };
    let pos = *pos;
    if invocation.literals.get(2).map(String::as_str) == Some("show") {
        if !diagnostics_allowed(host, pos) {
            feedback(host, INFO_DENIED);
            return;
        }
        facade_show(host, level, pos);
        return;
    }
    let spread = invocation
        .literals
        .get(2)
        .and_then(|word| FacadeSpread::parse(word))
        .unwrap_or_default();
    let text = match invocation.argument("paint") {
        Some(CommandArgumentValue::String(text)) => text.trim().to_owned(),
        _ => String::new(),
    };
    let Some(paint_state) = host.block_state_id(&text) else {
        feedback(host, format!("sfm: unknown block state {text:?}"));
        return;
    };
    let resolved = {
        let metadata = host.block_states();
        let block = metadata.name(paint_state.block()).ok().map(str::to_owned);
        let solid = metadata.is_solid_render(paint_state).unwrap_or(true);
        (
            block,
            host.block_state_string(paint_state),
            FacadeTransparency::from_solid_render(solid),
        )
    };
    let (Some(paint_block), Some(paint_text), transparency) = resolved else {
        feedback(host, format!("sfm: cannot name the block state {text:?}"));
        return;
    };
    let plan = {
        let view_host: &dyn Host = &*host;
        let view = FacadeView {
            host: view_host,
            level,
        };
        facade_plan(
            pos,
            &paint_block,
            &paint_text,
            COMMAND_FACADE_DIRECTION,
            spread,
            transparency,
            &view,
        )
    };
    let Some(plan) = plan else {
        feedback(
            host,
            format!("sfm: nothing facadable at {}", format_pos(pos)),
        );
        return;
    };
    let (set, skipped) = apply_facade_plan(host, level, &plan);
    feedback(
        host,
        format!(
            "facade {}: {set} position(s) set, {skipped} skipped",
            plan.name()
        ),
    );
}

/// `/sfm facade show`: the block at `pos` and the facade its block entity holds.
fn facade_show(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    let block = block_id(&*host, level, pos).unwrap_or_else(|| "none".to_owned());
    let Some(facade) = facade_data(&*host, level, pos) else {
        feedback(
            host,
            format!(
                "SFM facade pos={} block={block} state=none",
                format_pos(pos)
            ),
        );
        return;
    };
    let wraps = cable_for_facade(&block).unwrap_or("none");
    let direction = face_name(facade.direction).unwrap_or("none");
    let transparency = level
        .block_property(&*host, pos, FACADE_TRANSPARENCY)
        .unwrap_or_else(|| "none".to_owned());
    feedback(
        host,
        format!(
            "SFM facade pos={} block={block} wraps={wraps} state={} direction={direction} texture={} transparency={transparency}",
            format_pos(pos),
            facade.state,
            facade.texture_mode.name()
        ),
    );
}

/// The refusal `/sfm show` and `/sfm labels` answer a source without reach or permission.
const INFO_DENIED: &str =
    "sfm: too far away; stand within 6 blocks of the manager or ask an operator";

/// Whether the command's source may read a manager at `pos`: the acting player needs reach or
/// an operator's permission; the console may read anywhere.
fn diagnostics_allowed(host: &dyn ServerHost, pos: Pos) -> bool {
    let Some(player) = host.players().acting_player() else {
        return diagnostics_permitted(None, None);
    };
    let permission = player.permission_level(host);
    let distance = player
        .entity()
        .distance_to_sqr(
            host,
            [
                f64::from(pos[0]) + 0.5,
                f64::from(pos[1]) + 0.5,
                f64::from(pos[2]) + 0.5,
            ],
        )
        .map(f64::sqrt);
    diagnostics_permitted(permission, distance)
}

/// Whether `pos` holds the manager block with its block entity.
fn manager_at(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> bool {
    is_block(host, level, pos, &MANAGER_KEY) && host.block_entity(level, pos).is_some()
}

fn set_program(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, text: &str) {
    edit_manager(host, level, pos, |data| {
        data.insert(PROGRAM.into(), Tag::String(text.into()));
        true
    });
}

/// Read the manager's payload, let `edit` change it, and write it back as a whole: the
/// label table has to lose keys, and `merge_data` is a recursive merge that cannot delete
/// one (`/data merge block`). The payload is the manager's own — `Program` and `Labels`.
fn edit_manager(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    edit: impl FnOnce(&mut Compound) -> bool,
) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let Some(mut data) = entity.data(host) else {
        return false;
    };
    if !edit(&mut data) {
        return false;
    }
    entity.replace_data(host, data).unwrap_or(false)
}

/// The state line `/sfm show` prints: `key=value` pairs the harness parses.
fn show(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    let Some(data) = host
        .block_entity(level, pos)
        .and_then(|entity| entity.data(host))
    else {
        return;
    };
    let text = program_text(&data);
    let labels = read_labels(&data);
    // Diagnostics for the harness: what the network reaches and how many slots it saw.
    let world = snapshot(host, level, pos, &labels);
    let reachable = world.reachable.len();
    let slots = world.slots.len();
    let tanks = world
        .slots
        .iter()
        .filter(|slot| slot.kind == ResourceKind::Fluid)
        .count();
    let hash = hash_text(&text);
    let (entry, program) = {
        let mut guard = state();
        let entries = guard.get_or_insert_with(HashMap::new);
        let entry = entries.entry((level, pos)).or_default();
        if entry.compiled.is_none() || entry.hash != hash {
            entry.compiled = Some(Program::parse(&text));
            entry.hash = hash;
        }
        (
            entry.clone(),
            entry
                .compiled
                .as_ref()
                .and_then(|compiled| compiled.as_ref().ok().cloned()),
        )
    };
    let state_word = if text.trim().is_empty() {
        "no_program"
    } else if program.is_none() {
        "invalid"
    } else {
        "running"
    };
    let triggers = program
        .as_ref()
        .map_or(0, |program: &Program| program.triggers.len());
    let disk = if tag(&data, DISK).is_some() {
        DISK_ID
    } else {
        "none"
    };
    feedback(
        host,
        format!(
            "SFM pos={} tick={} state={} triggers={} labels={} fired={} moved={} moves={} reachable={reachable} slots={slots} tanks={tanks} disk={disk} redstone={}",
            format_pos(pos),
            entry.tick,
            state_word,
            triggers,
            labels.len(),
            entry.fired,
            entry.moved,
            entry.moves,
            world.redstone,
        ),
    );
    if let Some(Err(error)) = entry.compiled.as_ref() {
        feedback(host, format!("program error: {error}"));
    }
}

/// `/sfm labels`: the manager's label table, one label per line.
fn labels_readout(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    let Some(data) = host
        .block_entity(level, pos)
        .and_then(|entity| entity.data(host))
    else {
        return;
    };
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for entry in read_labels(&data) {
        *counts.entry(entry.label).or_default() += 1;
    }
    if counts.is_empty() {
        feedback(host, format!("no labels at {}", format_pos(pos)));
        return;
    }
    for (label, count) in counts {
        feedback(host, format!("label {label:?}: {count} block(s)"));
    }
}

/// `/sfm gun [<name>|mode <mode>|contiguous <on|off|toggle>|list]`: the gun's GUI is not
/// ported, so its active label, mode and table are read and set here.
fn gun_command(host: &mut dyn ServerHost, invocation: &CommandInvocation) {
    let Some(player) = host.players().acting_player() else {
        feedback(host, "sfm: no player holds the label gun");
        return;
    };
    let slot = hand_slot(player, Hand::Main, &*host);
    let stack = player
        .inventory_slots(host)
        .and_then(|slots| slots.into_iter().find(|(at, _)| *at == slot))
        .map(|(_, stack)| stack)
        .filter(|stack| is_held_item(stack, &GUN_KEY));
    let Some(stack) = stack else {
        feedback(host, "sfm: hold the label gun");
        return;
    };
    let mut payload = stack_payload(&stack);
    let mut gun = read_gun(&payload);
    match invocation.literals.get(2).map(String::as_str) {
        Some("mode") => {
            let text = match invocation.argument("mode") {
                Some(CommandArgumentValue::String(text)) => text.trim().to_owned(),
                _ => String::new(),
            };
            let Some(mode) = GunMode::parse(&text) else {
                let names: Vec<&str> = GunMode::ALL.iter().map(|mode| mode.name()).collect();
                feedback(host, format!("usage: /sfm gun mode {}", names.join("|")));
                return;
            };
            gun.mode = mode;
            feedback(host, format!("label gun: mode {}", mode.name()));
        }
        Some("contiguous") => {
            let value = match invocation.argument("value") {
                Some(CommandArgumentValue::String(text)) => text.trim().to_ascii_lowercase(),
                _ => String::new(),
            };
            gun.contiguous = match value.as_str() {
                "on" | "true" | "1" => true,
                "off" | "false" | "0" => false,
                "toggle" => !gun.contiguous,
                _ => {
                    feedback(host, "usage: /sfm gun contiguous <on|off|toggle>");
                    return;
                }
            };
            let word = if gun.contiguous { "on" } else { "off" };
            feedback(host, format!("label gun: contiguous {word}"));
        }
        Some("list") => {
            if gun.table.is_empty() {
                feedback(host, "the label gun holds no labels");
            }
            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
            for entry in gun.table.to_labelled() {
                *counts.entry(entry.label).or_default() += 1;
            }
            for (label, count) in counts {
                feedback(host, format!("gun label {label:?}: {count} block(s)"));
            }
            return;
        }
        _ => {
            let name = match invocation.argument("name") {
                Some(CommandArgumentValue::String(name)) => name.trim().to_owned(),
                _ => String::new(),
            };
            if name.is_empty() {
                let contiguous = if gun.contiguous { "on" } else { "off" };
                feedback(
                    host,
                    format!(
                        "label gun: active label {:?} mode={} contiguous={contiguous} labels={}",
                        gun.active,
                        gun.mode.name(),
                        gun.table.count()
                    ),
                );
                return;
            }
            gun.active = name.clone();
            feedback(host, format!("label gun: active label {name:?}"));
        }
    }
    write_gun(&mut payload, &gun);
    write_held(host, player, Hand::Main, with_payload(stack, &payload));
}

/// The level a command executes in, from the dimension its invocation named.
fn level_of(host: &dyn ServerHost, invocation: &CommandInvocation) -> Option<LevelRef> {
    invocation.dimension.id(host).and_then(|id| host.level(&id))
}

fn feedback(host: &mut dyn ServerHost, line: impl Into<String>) {
    let _ = host.commands().feedback(Text::literal(line.into()));
}

// ---------------------------------------------------------------------------
// The saved compound
// ---------------------------------------------------------------------------

/// `key`'s tag, with Java's UTF-16 key spelling.
fn tag<'a>(nbt: &'a Compound, key: &str) -> Option<&'a Tag> {
    let units: Vec<u16> = key.encode_utf16().collect();
    nbt.iter()
        .find(|(name, _)| name.0 == units)
        .map(|(_, tag)| tag)
}

/// The program text the manager holds (`Program`), or an empty program.
pub(crate) fn program_text(nbt: &Compound) -> String {
    match tag(nbt, PROGRAM) {
        Some(Tag::String(text)) => text.to_string_lossy(),
        _ => String::new(),
    }
}

/// `"x, y, z"`, the key a position is saved under.
pub(crate) fn format_pos(pos: Pos) -> String {
    format!("{}, {}, {}", pos[0], pos[1], pos[2])
}

/// Three comma-separated numbers (`"4, 100, 0"`) as a position.
fn parse_pos(text: &str) -> Option<Pos> {
    let mut parts = text.split(',').map(|part| part.trim().parse::<i32>().ok());
    let x = parts.next()??;
    let y = parts.next()??;
    let z = parts.next()??;
    if parts.next().is_some() {
        return None;
    }
    Some([x, y, z])
}

/// The label table as the manager saves it, rebuilt from the runtime's own
/// (label → sorted positions) type: one codec for the saved compound and the
/// disk payload.
pub(crate) fn read_table(nbt: &Compound) -> LabelTable {
    let mut table = LabelTable::default();
    let Some(Tag::Compound(saved)) = tag(nbt, LABELS) else {
        return table;
    };
    for (label, positions) in saved {
        let Tag::List(list) = positions else {
            continue;
        };
        for entry in list {
            let Tag::String(text) = entry else {
                continue;
            };
            if let Some(pos) = parse_pos(&text.to_string_lossy()) {
                table.add(&label.to_string_lossy(), pos);
            }
        }
    }
    table
}

/// Write `table` back, replacing the key's value (a label that lost its last
/// position has to disappear, and a merge cannot delete a key).
pub(crate) fn save_table(nbt: &mut Compound, table: &LabelTable) {
    let mut saved = Compound::new();
    for (label, positions) in table.labels() {
        let list: Vec<Tag> = positions
            .iter()
            .map(|pos| Tag::String(format_pos(*pos).as_str().into()))
            .collect();
        saved.insert(label.into(), Tag::List(list));
    }
    nbt.insert(LABELS.into(), Tag::Compound(saved));
}

/// What a disk carries: the program text and the label table, under the same
/// keys the manager saves them with.
pub(crate) fn disk_payload(nbt: &Compound) -> Compound {
    let mut payload = Compound::new();
    let text = program_text(nbt);
    if !text.is_empty() {
        payload.insert(PROGRAM.into(), Tag::String(text.as_str().into()));
    }
    let table = read_table(nbt);
    if !table.is_empty() {
        save_table(&mut payload, &table);
    }
    payload
}

/// Load a disk's payload into a manager: the disk is the program's home
/// upstream, so what it carries replaces what the manager held.
pub(crate) fn load_disk_payload(nbt: &mut Compound, payload: &Compound) {
    nbt.insert(
        PROGRAM.into(),
        Tag::String(program_text(payload).as_str().into()),
    );
    save_table(nbt, &read_table(payload));
}

/// The label table: one key per label, a list of positions under it.
pub(crate) fn read_labels(nbt: &Compound) -> Vec<Labelled> {
    read_table(nbt).to_labelled()
}

/// Put `pos` under `label`. False when that label already names it.
pub(crate) fn add_label(nbt: &mut Compound, pos: Pos, label: &str) -> bool {
    let mut table = read_table(nbt);
    if !table.add(label, pos) {
        return false;
    }
    save_table(nbt, &table);
    true
}

/// Take `pos` off `label`; a label with nothing left goes away. False when it did not name it.
pub(crate) fn remove_label(nbt: &mut Compound, pos: Pos, label: &str) -> bool {
    let mut table = read_table(nbt);
    if !table.remove(label, pos) {
        return false;
    }
    save_table(nbt, &table);
    true
}

/// FNV-1a of the program text, enough to notice a changed program.
pub(crate) fn hash_text(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x1000_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compound() -> Compound {
        Compound::new()
    }

    #[test]
    fn a_position_round_trips_through_its_saved_form() {
        assert_eq!(format_pos([4, 100, -7]), "4, 100, -7");
        assert_eq!(parse_pos("4, 100, -7"), Some([4, 100, -7]));
        assert_eq!(parse_pos("4,100,-7"), Some([4, 100, -7]));
        assert_eq!(parse_pos("4, 100"), None);
        assert_eq!(parse_pos("4, 100, x"), None);
    }

    #[test]
    fn the_program_text_is_read_from_its_key_and_an_empty_manager_reads_empty() {
        let mut nbt = compound();
        assert_eq!(program_text(&nbt), "");
        nbt.insert(PROGRAM.into(), Tag::String("EVERY 20 TICKS DO\nEND".into()));
        assert_eq!(program_text(&nbt), "EVERY 20 TICKS DO\nEND");
        // A key holding another tag is not a program, not a crash.
        nbt.insert(PROGRAM.into(), Tag::Int(3));
        assert_eq!(program_text(&nbt), "");
    }

    #[test]
    fn a_label_is_added_once_and_read_back_with_its_position() {
        let mut nbt = compound();
        assert!(add_label(&mut nbt, [4, 100, 0], "a"));
        assert_eq!(
            read_labels(&nbt),
            vec![Labelled {
                label: "a".to_owned(),
                pos: [4, 100, 0]
            }]
        );
        // The same position under the same label is already there.
        assert!(!add_label(&mut nbt, [4, 100, 0], "a"));
        // The same label on another position is a second entry.
        assert!(add_label(&mut nbt, [6, 100, 0], "a"));
        assert_eq!(read_labels(&nbt).len(), 2);
        // A different label keeps its own list.
        assert!(add_label(&mut nbt, [4, 100, 0], "b"));
        assert_eq!(read_labels(&nbt).len(), 3);
    }

    #[test]
    fn a_label_is_removed_and_an_emptied_label_disappears_from_the_table() {
        let mut nbt = compound();
        add_label(&mut nbt, [4, 100, 0], "a");
        add_label(&mut nbt, [6, 100, 0], "a");
        assert!(remove_label(&mut nbt, [4, 100, 0], "a"));
        assert_eq!(
            read_labels(&nbt),
            vec![Labelled {
                label: "a".to_owned(),
                pos: [6, 100, 0]
            }]
        );
        assert!(remove_label(&mut nbt, [6, 100, 0], "a"));
        assert!(read_labels(&nbt).is_empty());
        // Removing what is not there changes nothing.
        assert!(!remove_label(&mut nbt, [6, 100, 0], "a"));
        let Some(Tag::Compound(table)) = tag(&nbt, LABELS) else {
            panic!("the label table key is gone, not an empty table");
        };
        assert!(table.is_empty());
    }

    #[test]
    fn a_saved_position_that_is_not_a_position_is_skipped_not_fatal() {
        let mut nbt = compound();
        let mut table = Compound::new();
        table.insert(
            "a".into(),
            Tag::List(vec![
                Tag::String("4, 100, 0".into()),
                Tag::String("nonsense".into()),
                Tag::Int(2),
            ]),
        );
        nbt.insert(LABELS.into(), Tag::Compound(table));
        assert_eq!(
            read_labels(&nbt),
            vec![Labelled {
                label: "a".to_owned(),
                pos: [4, 100, 0]
            }]
        );
    }

    #[test]
    fn the_program_hash_is_stable_and_changes_with_the_text() {
        let one = hash_text("EVERY 20 TICKS DO\nEND");
        assert_eq!(one, hash_text("EVERY 20 TICKS DO\nEND"));
        assert_ne!(one, hash_text("EVERY 40 TICKS DO\nEND"));
        assert_ne!(hash_text(""), one);
    }

    #[test]
    fn the_label_table_round_trips_through_the_saved_compound() {
        let mut table = LabelTable::default();
        table.add("a", [4, 100, 0]);
        table.add("a", [6, 100, 0]);
        table.add("b", [4, 100, 0]);
        let mut nbt = compound();
        save_table(&mut nbt, &table);
        assert_eq!(read_table(&nbt), table);
        // A saved table with a nonsense position reads what it can, not a crash.
        let mut saved = Compound::new();
        saved.insert("a".into(), Tag::List(vec![Tag::String("nonsense".into())]));
        nbt.insert(LABELS.into(), Tag::Compound(saved));
        assert!(read_table(&nbt).is_empty());
    }

    #[test]
    fn a_disk_payload_carries_the_program_and_the_labels() {
        let mut manager = compound();
        manager.insert(PROGRAM.into(), Tag::String("EVERY 20 TICKS DO\nEND".into()));
        let mut table = LabelTable::default();
        table.add("a", [4, 100, 0]);
        save_table(&mut manager, &table);

        let payload = disk_payload(&manager);
        let mut restored = compound();
        load_disk_payload(&mut restored, &payload);
        assert_eq!(program_text(&restored), "EVERY 20 TICKS DO\nEND");
        assert_eq!(read_table(&restored), table);
    }

    #[test]
    fn loading_a_disk_payload_replaces_what_the_manager_held() {
        // The disk is the program's home upstream: a disk with nothing on it
        // leaves the manager with nothing, not with the old program.
        let mut manager = compound();
        manager.insert(PROGRAM.into(), Tag::String("EVERY 20 TICKS DO\nEND".into()));
        let mut table = LabelTable::default();
        table.add("a", [4, 100, 0]);
        save_table(&mut manager, &table);
        load_disk_payload(&mut manager, &Compound::new());
        assert_eq!(program_text(&manager), "");
        assert!(read_table(&manager).is_empty());
    }

    #[test]
    fn a_gun_round_trips_its_table_its_active_label_and_its_mode() {
        let mut gun = Gun {
            table: LabelTable::default(),
            active: "g".to_owned(),
            mode: GunMode::Pick,
            contiguous: true,
        };
        gun.table.add("g", [4, 100, 0]);
        let mut nbt = compound();
        write_gun(&mut nbt, &gun);
        assert_eq!(read_gun(&nbt), gun);
        // An unwritten gun is the defaults: toggle, not contiguous, no active label.
        let default = read_gun(&compound());
        assert_eq!(default.mode, GunMode::Toggle);
        assert!(!default.contiguous);
        assert!(default.active.is_empty());
        assert!(default.table.is_empty());
        // A mode name the item cannot hold reads as the default, not a crash.
        let mut odd = compound();
        odd.insert(MODE.into(), Tag::String("nonsense".into()));
        assert_eq!(read_gun(&odd).mode, GunMode::Toggle);
    }

    #[test]
    fn a_buffer_item_round_trips_through_its_saved_compound() {
        let mut components = Compound::new();
        components.insert("minecraft:custom_name".into(), Tag::String("held".into()));
        let saved = BufferSaved {
            item: Some(SavedItem {
                id: "minecraft:diamond".to_owned(),
                count: 5,
                damage: Some(3),
                components: Some(components),
            }),
            fluid: None,
        };
        let mut nbt = compound();
        save_buffer(&mut nbt, &saved);
        assert_eq!(read_buffer(&nbt), saved);
        assert_eq!(buffer_contents(&saved).state_word(), "item");
        // A saved shape that is not an item reads as empty, not a crash.
        let mut odd = compound();
        odd.insert(BUFFER_ITEM.into(), Tag::Int(2));
        assert_eq!(read_buffer(&odd), BufferSaved::default());
    }

    #[test]
    fn a_buffer_tank_round_trips_and_a_write_replaces_both_keys() {
        let mut nbt = compound();
        save_buffer(
            &mut nbt,
            &BufferSaved {
                item: Some(SavedItem {
                    id: "minecraft:diamond".to_owned(),
                    count: 1,
                    damage: None,
                    components: None,
                }),
                fluid: None,
            },
        );
        let tank = BufferSaved {
            item: None,
            fluid: Some(SavedFluid {
                id: "minecraft:water".to_owned(),
                amount: 1000,
            }),
        };
        save_buffer(&mut nbt, &tank);
        assert_eq!(read_buffer(&nbt), tank);
        assert_eq!(buffer_contents(&tank).state_word(), "fluid");
        assert_eq!(
            buffer_contents(&BufferSaved::default()).state_word(),
            "unknown"
        );
    }
}
