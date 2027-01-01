//! QuarryPlus for Horizon — the Quarry machine and its carried content.
//!
//! [`runtime`] is the port's pure logic (the dig area and its order, the FE cost of a
//! break, the mining tick and the drop plan) and carries its own tests; this file is
//! only the game glue.
//!
//! Upstream keeps a quarry's work as an `Area` (frame bounds), a `targetPos` iterator and
//! a `PowerEntity` energy buffer. A plain quarry mines one layer at a time from the top
//! down, one block per action, and each break costs `hardness * 25 FE` (no enchantments)
//! with a 10,000 FE buffer. The buffer is the game's default energy domain for a mod block
//! (`Registrar::block_energy`), saved in the block entity's `energy` int; the nine-slot
//! inventory is its default item domain (`Registrar::block_container`); the blocks come
//! from the `assets/` and `data/` this package carries.
mod runtime;

use std::sync::OnceLock;

use mod_api::{
    self, BlockDropsEvent, BlockEntityPart, BlockEntityRef, BlockEntityTickEvent,
    BlockEntityTickReply, BlockEntityTicksEvent, BlockPart, BlockState, BlockUpdateFlags, Command,
    CommandArgumentValue, CommandSource, Compound, Direction, Dist, ENTITY_ITEMS, FLUIDS, Flow,
    FluidResource, FluidStack, Hand, Hooks, HostBlockStates, HostSide, HostTransaction, Identifier,
    InteractionResult, ItemKey, ItemPart, ItemResource, ItemStack, LevelHost, LevelRef,
    MinecartKind, ModContainer, ModEnergyBuffer, ModFluidTanks, OnBlockPlacedByEvent,
    PlayerDestroyedBlockEvent, RegisterCommandsEvent, Registrar, RegistrationContext,
    RightClickBlockEvent, RunModCommandEvent, STORAGE, Screen, ScreenEvent, ScreenSlot, ServerHost,
    Tag, Text, TicketController, TicketOwner, ValidateTicketsEvent,
};

use runtime::{
    Area, AxisDir, ChunkBounds, DEFAULT_DEPTH, DEFAULT_RADIUS, Enchantments, Examined,
    FLEXIBLE_RANGE, Facing, Filter, FlexibleBounds, INSPECT_RANGE, LEVEL_ADMINS, MARKER_RANGE,
    MAX_ENERGY, MINE_TICKS, Mining, Movable, PumpPlan, Repeats, Rights, Stack as DropStack, Tank,
    Tick, WorkConfig, adoptable_link, adv_advance, adv_block_edge_cells, adv_break_cost,
    adv_capacity, adv_column_charge, adv_edge_cells, adv_footprint, adv_restored_energy,
    adv_sweep_box, adv_target, bedrock_cost, bedrock_removable, break_cost_enchanted, capacity_for,
    chunk_coord, chunk_directions, dig_interior, drain_tank, drop_plan, fill_tank, frame_bounds_of,
    frame_cells, frame_charge, frame_place_list, mark_started, marker_bounds, marker_direction,
    may_inspect, may_mine, placement_bounds, pump_chain, pump_edges, remove_bedrock, repeat_count,
    search_cost, spawn_protection_from, tank_summary,
};

/// The block and its item.
const QUARRY: &str = "quarryplus:quarry";
/// The block entity type this mod declares for the block, in its own namespace.
const QUARRY_TYPE: &str = "quarry";
/// The block entity type's registry id, which the item's
/// `minecraft:block_entity_data` payload is tagged with: vanilla's
/// `TypedEntityData.loadInto` applies only data whose `id` names the block
/// entity the item is placed as.
const QUARRY_TYPE_ID: &str = "quarryplus:quarry";
/// The vanilla component that carries a block entity's saved data on its item
/// (`BlockItem.updateCustomBlockEntityTag` applies it on placement).
const BLOCK_ENTITY_DATA: &str = "minecraft:block_entity_data";
/// The quarry item, resolved in `register` because `block_drops` runs with a
/// read-only level host that has no item registry.
static QUARRY_ITEM: OnceLock<ItemKey> = OnceLock::new();
/// The normal marker block: linked markers bound a quarry's dig area.
const MARKER: &str = "quarryplus:marker";
/// The flexible marker block: its own oriented box bounds the quarry's area.
const FLEXIBLE_MARKER: &str = "quarryplus:flexible_marker";
/// The block entity type this mod declares for the flexible marker, in its own namespace.
const FLEXIBLE_TYPE: &str = "flexible_marker";
/// The chunk marker block: its own chunk rectangle bounds the quarry's area.
const CHUNK_MARKER: &str = "quarryplus:chunk_marker";
/// The block entity type this mod declares for the chunk marker, in its own namespace.
const CHUNK_TYPE: &str = "chunk_marker";
/// The advanced quarry block and its item.
const ADV_QUARRY: &str = "quarryplus:adv_quarry";
/// The block entity type this mod declares for the advanced quarry, in its own namespace.
const ADV_TYPE: &str = "adv_quarry";
/// The advanced pump block and its item.
const ADV_PUMP: &str = "quarryplus:adv_pump";
/// The block entity type this mod declares for the advanced pump, in its own namespace.
const ADV_PUMP_TYPE: &str = "adv_pump";
/// The placeholder block the advanced pump leaves where it drained water
/// (upstream `SoftBlock`): a layer search floods through it, and it is removed
/// with its connected chain once the pump descends.
const SOFT_BLOCK: &str = "quarryplus:soft_block";
/// Placeholder-chain cells the pump's leftover removal takes per tick. The
/// chain is removed in bounded steps (upstream removes up to 16,383 per
/// delayed `SoftBlock.ChainBreakTask` run and reschedules the rest); the
/// unpaid frontier is saved in the block entity, so no chain is ever
/// truncated.
const LEFTOVER_BUDGET: usize = 4096;
/// The ticket controller the quarry holds its own chunk through (upstream
/// `QuarryChunkLoader`: `ServerLevel.setChunkForced` while the machine works).
/// Registered once in `register`; the handle is `Copy`.
static TICKET_CONTROLLER: OnceLock<TicketController> = OnceLock::new();
/// The frame block the quarry builds around a marker-adopted dig area.
const FRAME: &str = "quarryplus:frame";
/// The creative generator block: upstream's storage push skips it (with the
/// frame) as a target (`MachineStorage.cantBeStorage`); this port does not
/// declare it, but the skip stays faithful if content carries it.
const GENERATOR: &str = "quarryplus:creative_generator";
/// The unbreakable block the bedrock module may remove.
const BEDROCK: &str = "minecraft:bedrock";
/// The pickaxe drops are rolled with (upstream uses a netherite pickaxe).
const TOOL: &str = "minecraft:netherite_pickaxe";
/// The internal inventory's slot count (shown by the quarry's own menu).
const INVENTORY_SLOTS: usize = 9;
/// The quarry's own menu, a content menu type declared in
/// `data/quarryplus/horizon/menu/quarry_menu.json` (nine slots) and laid out
/// by the mod's screen - upstream's `GeneralScreenHandler` over its module
/// container, not a vanilla stand-in.
const MENU: &str = "quarryplus:quarry_menu";
/// Fallback when the item registry does not answer (vanilla stacks to 64).
const FALLBACK_MAX_STACK: u32 = 64;
/// The pump's tank: 16 buckets of one fluid (upstream storage is unbounded and
/// pushes to neighbours; this port keeps a bounded tank - recorded deviation).
const TANK_CAPACITY: i32 = 16_000;

/// One integer of the saved compound, by its Java key. `Compound` is a map keyed by Java's
/// lossless UTF-16 strings (`JavaString`), which the SDK does not export by name, so the lookup
/// spells the key the way Java does and compares the stored units.
fn int(nbt: &Compound, name: &str) -> Option<i32> {
    let units: Vec<u16> = name.encode_utf16().collect();
    match nbt.iter().find(|(key, _)| key.0 == units) {
        Some((_, Tag::Int(value))) => Some(*value),
        _ => None,
    }
}

fn put(nbt: &mut Compound, name: &str, value: i32) {
    nbt.insert(name.into(), Tag::Int(value));
}

/// The saved shaft bounds, or `None` when the compound has none (a fresh block).
fn read_area(nbt: &Compound) -> Option<Area> {
    let min = [int(nbt, "minX")?, int(nbt, "minY")?, int(nbt, "minZ")?];
    let max = [int(nbt, "maxX")?, int(nbt, "maxY")?, int(nbt, "maxZ")?];
    Area::new(min, max).ok()
}

fn write_area(nbt: &mut Compound, area: &Area) {
    put(nbt, "minX", area.min[0]);
    put(nbt, "minY", area.min[1]);
    put(nbt, "minZ", area.min[2]);
    put(nbt, "maxX", area.max[0]);
    put(nbt, "maxY", area.max[1]);
    put(nbt, "maxZ", area.max[2]);
}

/// One string of the saved compound, by its Java key (the `int` lookup's shape).
fn text(nbt: &Compound, name: &str) -> Option<String> {
    let units: Vec<u16> = name.encode_utf16().collect();
    match nbt.iter().find(|(key, _)| key.0 == units) {
        Some((_, Tag::String(value))) => Some(value.to_string_lossy()),
        _ => None,
    }
}

/// The flexible marker's saved bounds, or `None` when the compound has none
/// (a marker placed by `/setblock`, which runs no placement hook).
fn read_flexible(nbt: &Compound) -> Option<FlexibleBounds> {
    Some(FlexibleBounds {
        min: [int(nbt, "minX")?, int(nbt, "minY")?, int(nbt, "minZ")?],
        max: [int(nbt, "maxX")?, int(nbt, "maxY")?, int(nbt, "maxZ")?],
        direction: Facing::from_name(&text(nbt, "direction")?)?,
    })
}

fn write_flexible(nbt: &mut Compound, bounds: &FlexibleBounds) {
    put(nbt, "minX", bounds.min[0]);
    put(nbt, "minY", bounds.min[1]);
    put(nbt, "minZ", bounds.min[2]);
    put(nbt, "maxX", bounds.max[0]);
    put(nbt, "maxY", bounds.max[1]);
    put(nbt, "maxZ", bounds.max[2]);
    nbt.insert(
        "direction".into(),
        Tag::String(bounds.direction.name().into()),
    );
}

/// The chunk marker's saved box, under upstream's field names, or `None` when
/// the compound has none (a marker the placement hook never saw).
fn read_chunk_bounds(nbt: &Compound) -> Option<ChunkBounds> {
    Some(ChunkBounds {
        x: AxisDir::from_name(&text(nbt, "xDirection")?)?,
        z: AxisDir::from_name(&text(nbt, "zDirection")?)?,
        size: int(nbt, "size")?,
        min_y: int(nbt, "minY")?,
        max_y: int(nbt, "maxY")?,
    })
}

fn write_chunk_bounds(nbt: &mut Compound, bounds: &ChunkBounds) {
    nbt.insert("xDirection".into(), Tag::String(bounds.x.name().into()));
    nbt.insert("zDirection".into(), Tag::String(bounds.z.name().into()));
    put(nbt, "size", bounds.size);
    put(nbt, "minY", bounds.min_y);
    put(nbt, "maxY", bounds.max_y);
}

/// The saved mining state. The FE amount is the engine's `energy` int, the same field the
/// block's energy domain keeps its charge in.
fn read_mining(nbt: &Compound) -> Mining {
    let efficiency = int(nbt, "enchEff").unwrap_or(0);
    Mining {
        energy: runtime::restored_energy(int(nbt, "energy").unwrap_or(0), efficiency),
        progress: int(nbt, "progress").unwrap_or(0).clamp(0, MINE_TICKS - 1),
        cursor: int(nbt, "cursor").unwrap_or(0).max(0) as usize,
        mined: int(nbt, "mined").unwrap_or(0).max(0) as u32,
        skipped: int(nbt, "skipped").unwrap_or(0).max(0) as u32,
        pumped: int(nbt, "pumped").unwrap_or(0).max(0) as u32,
        finished: int(nbt, "finished").unwrap_or(0) != 0,
        started: int(nbt, "started").unwrap_or(0) != 0,
    }
}

fn write_mining(nbt: &mut Compound, mining: &Mining) {
    put(nbt, "energy", mining.energy);
    put(nbt, "progress", mining.progress);
    put(nbt, "cursor", mining.cursor as i32);
    put(nbt, "mined", mining.mined as i32);
    put(nbt, "skipped", mining.skipped as i32);
    put(nbt, "pumped", mining.pumped as i32);
    put(nbt, "finished", i32::from(mining.finished));
    put(nbt, "started", i32::from(mining.started));
}

/// The advanced quarry's saved state: the same fields as a quarry's, with its
/// energy clamped to its own 50,000 FE buffer.
fn read_adv_mining(nbt: &Compound) -> Mining {
    let efficiency = int(nbt, "enchEff").unwrap_or(0);
    Mining {
        energy: adv_restored_energy(int(nbt, "energy").unwrap_or(0), efficiency),
        ..read_mining(nbt)
    }
}

/// Whether the pump module is installed (`/quarryplus pump`; upstream keeps a
/// module item in a module inventory - recorded deviation).
fn pump_enabled(nbt: &Compound) -> bool {
    int(nbt, "pump").unwrap_or(0) != 0
}

/// Whether the bedrock module is installed (`/quarryplus bedrock`; upstream
/// keeps the module item in its module inventory - recorded deviation).
fn bedrock_enabled(nbt: &Compound) -> bool {
    int(nbt, "bedrock").unwrap_or(0) != 0
}

/// The repeat-tick module's stack size (`/quarryplus repeat`; upstream keeps
/// the module item in its module inventory - recorded deviation). 0 is no
/// module, the plain one action per tick.
fn repeat_stack(nbt: &Compound) -> i32 {
    int(nbt, "repeat")
        .unwrap_or(0)
        .clamp(0, runtime::MAX_REPEAT_STACK)
}

/// Whether the experience module is installed (`/quarryplus exp`; upstream
/// keeps the module item in its module inventory - recorded deviation).
fn exp_enabled(nbt: &Compound) -> bool {
    int(nbt, "exp").unwrap_or(0) != 0
}

/// Whether chest minecarts are swept (`/quarryplus minecart`; upstream's
/// `removeMinecartWithChest` config defaults to true, so an absent key is on).
fn minecart_enabled(nbt: &Compound) -> bool {
    int(nbt, "minecart").unwrap_or(1) != 0
}

/// The points the experience module holds: upstream's
/// `HOLDING_EXP_COMPONENT` on the module item, here an int in the saved
/// compound (the pump tank's pattern).
fn stored_exp(nbt: &Compound) -> i32 {
    int(nbt, "expPoints").unwrap_or(0).max(0)
}

/// Write the held points, dropping the key at zero (an emptied component).
fn write_exp(nbt: &mut Compound, points: i32) {
    if points == 0 {
        nbt.remove(&"expPoints".into());
        return;
    }
    put(nbt, "expPoints", points);
}

/// The filter module's saved item list (`/quarryplus filter`). Upstream keeps
/// it on the module item's component and installs the item through its module
/// inventory - recorded deviation.
fn read_filter(nbt: &Compound) -> Filter {
    let key = |name: &str| -> Vec<u16> { name.encode_utf16().collect() };
    let Some(Tag::List(list)) = nbt
        .iter()
        .find(|(stored, _)| stored.0 == key("filter"))
        .map(|(_, tag)| tag)
    else {
        return Filter::default();
    };
    Filter::new(list.iter().filter_map(|tag| match tag {
        Tag::String(id) => Some(id.to_string_lossy()),
        _ => None,
    }))
}

/// Write the filter list back, dropping the key when the list is empty (as an
/// emptied upstream component is removed).
fn write_filter(nbt: &mut Compound, filter: &Filter) {
    if filter.is_empty() {
        nbt.remove(&"filter".into());
        return;
    }
    nbt.insert(
        "filter".into(),
        Tag::List(
            filter
                .ids()
                .iter()
                .map(|id| Tag::String(id.as_str().into()))
                .collect(),
        ),
    );
}

/// The pump tank's saved contents, from the engine's `fluids` list (the first
/// tank this block declares), clamped to the tank's own capacity.
fn read_tank(nbt: &Compound, capacity: i32) -> Tank {
    let key = |name: &str| -> Vec<u16> { name.encode_utf16().collect() };
    let Some(Tag::List(list)) = nbt
        .iter()
        .find(|(stored, _)| stored.0 == key("fluids"))
        .map(|(_, tag)| tag)
    else {
        return Tank::default();
    };
    let Some(Tag::Compound(map)) = list.first() else {
        return Tank::default();
    };
    let field = |name: &str| {
        map.iter()
            .find(|(stored, _)| stored.0 == key(name))
            .map(|(_, tag)| tag)
    };
    let fluid = match field("Fluid") {
        Some(Tag::String(id)) if id.to_string_lossy() != "minecraft:empty" => {
            Some(id.to_string_lossy())
        }
        _ => None,
    };
    let amount = match field("Amount") {
        Some(Tag::Int(amount)) => (*amount).clamp(0, capacity),
        _ => 0,
    };
    Tank { fluid, amount }
}

/// Write the pump tank back as the engine's `fluids` list (one tank).
fn write_tank(nbt: &mut Compound, tank: &Tank) {
    let mut map = Compound::new();
    map.insert(
        "Fluid".into(),
        Tag::String(tank.fluid.as_deref().unwrap_or("minecraft:empty").into()),
    );
    map.insert("Amount".into(), Tag::Int(tank.amount));
    nbt.insert("fluids".into(), Tag::List(vec![Tag::Compound(map)]));
}

/// Add the source fluid at `pos` (one bucket) to the pump tank before the cell is
/// drained: upstream's `storage.addFluid(f.getType(), ONE_BUCKET)` for a source.
fn add_fluid(
    host: &dyn mod_api::Host,
    level: LevelRef,
    pos: runtime::Pos,
    tank: &mut Tank,
    capacity: i32,
) {
    if let Some(state) = level.fluid_state(host, pos)
        && state.is_source()
    {
        let id = state.fluid.id(host);
        fill_tank(tank, &id, 1000, capacity);
    }
}

/// Upstream `removeFluidAt`: what the pump does to one fluid-bearing cell. A
/// liquid source stores one bucket of its own fluid (`store` false discards it,
/// the advanced pump's delete switch) and takes `replacement`; a `BucketPickup`
/// (a waterlogged block) is picked up with a bucket - the block stays,
/// un-waterlogged - and `replacement` is never written; any other cell takes
/// `replacement`. The tank gains what the cell gave.
fn remove_fluid_at(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: runtime::Pos,
    replacement: BlockState,
    tank: &mut Tank,
    capacity: i32,
    store: bool,
) {
    let state_text = level
        .block_state(&*host, pos)
        .and_then(|state| host.block_state_string(state))
        .unwrap_or_default();
    let source = level
        .fluid_state(&*host, pos)
        .is_some_and(|fluid| fluid.is_source());
    match runtime::fluid_removal(&state_text, source) {
        runtime::FluidRemoval::Bucket => {
            // The pin's own `BucketPickup.pickupBlock` route; no player, so a
            // barrier refuses as it does for upstream's non-creative fake one.
            let picked = host
                .transaction(|h, tx| Ok::<_, ()>(level.pickup_fluid(h, pos, None, tx)))
                .ok()
                .flatten();
            if let Some(stack) = picked
                && let Some(key) = stack.key()
                && store
            {
                let id = key.id(&*host);
                let amount = i32::try_from(stack.amount).unwrap_or(i32::MAX);
                let _ = fill_tank(tank, &id, amount, capacity);
            }
        }
        runtime::FluidRemoval::Liquid => {
            if store {
                add_fluid(&*host, level, pos, tank, capacity);
            }
            let _ = level.set_block(&mut *host, pos, replacement, BlockUpdateFlags::CLIENTS);
        }
        runtime::FluidRemoval::Other => {
            let _ = level.set_block(&mut *host, pos, replacement, BlockUpdateFlags::CLIENTS);
        }
    }
}

/// The three vanilla blocks a quarry treats as nothing to mine (the engine's `isAir`,
/// which the SDK does not publish).
fn is_air(id: &str) -> bool {
    matches!(
        id,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    )
}

/// The energy domain: 10,000 FE, every face accepts a fill, none gives (upstream's quarry
/// only consumes FE). The amount lives in the entity's `energy` int.
fn buffer() -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: MAX_ENERGY,
        max_insert: MAX_ENERGY,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
        facing: None,
    }
}

/// The advanced quarry's energy domain: upstream's 50,000 FE buffer, every
/// face accepting a fill, none giving (the machine only consumes FE).
fn adv_buffer() -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: runtime::ADV_MAX_ENERGY,
        max_insert: runtime::ADV_MAX_ENERGY,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
        facing: None,
    }
}

/// The advanced pump's energy domain: upstream's 1024 FE buffer, every face
/// accepting a fill, none giving (the machine only consumes FE). The
/// registered domain stays the plain 1024 - a static capability cannot follow
/// a per-block-entity Efficiency level - while the block entity clamps its
/// buffer and reads its info denominator with `runtime::adv_pump_capacity`
/// (the plain quarry's recorded rule for its own buffer).
fn adv_pump_buffer() -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: runtime::ADV_PUMP_MAX_ENERGY,
        max_insert: runtime::ADV_PUMP_MAX_ENERGY,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
        facing: None,
    }
}

/// One tank of `capacity` millibuckets, reached from every face for both fill
/// and drain (a machine's storage is one side-agnostic handler, as upstream's
/// `MachineStorage` is).
fn one_tank(capacity: i32) -> ModFluidTanks {
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![capacity];
    tanks.faces = std::array::from_fn(|_| vec![0]);
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    tanks
}

/// The advanced pump's tank: upstream's 512-bucket fluid capacity, one tank,
/// reached from every face.
fn adv_pump_tanks() -> ModFluidTanks {
    one_tank(runtime::ADV_PUMP_FLUID_CAPACITY)
}

/// The item domain: nine slots, shown as the quarry's own menu and reachable
/// from every face. Upstream's storage is one side-agnostic `IItemHandler`
/// (`MachineStorageHandler`: `insertItem` ignores the slot, `extractItem`
/// takes any index) that the quarry pushes to all six neighbours
/// (`MachineStorage.passItems` walks every direction), so every face reaches
/// every slot and a hopper may both fill and drain each one.
fn container() -> ModContainer {
    let all: Vec<usize> = (0..INVENTORY_SLOTS).collect();
    ModContainer {
        slots: INVENTORY_SLOTS,
        faces: std::array::from_fn(|_| all.clone()),
        inputs: all.clone(),
        outputs: all,
        menu: Some(MENU.to_owned()),
        facing: None,
    }
}

/// The advanced quarry's storage: the same nine side-agnostic slots as the
/// quarry's (upstream's `MachineStorage`), with no menu - upstream's
/// `AdvQuarryContainer` holds no machine slots, and the pin's content menu
/// type needs at least one (the chunk marker's `blocked(menu-with-no-machine-slots)`
/// ruling), so the screen is not ported.
fn adv_container() -> ModContainer {
    ModContainer {
        menu: None,
        ..container()
    }
}

/// The quarry menu's screen layout (upstream's `ModuleScreen`): the nine
/// machine slots on the module grid, the player inventory at upstream's
/// (8, 84) in a 176 x 166 panel.
fn screen_layout() -> Screen {
    Screen {
        width: runtime::SCREEN_WIDTH,
        height: runtime::SCREEN_HEIGHT,
        slots: (0..INVENTORY_SLOTS)
            .map(runtime::screen_slot)
            .map(|slot| {
                slot.map(|position| ScreenSlot {
                    position,
                    no_item_icon: None,
                })
            })
            .collect(),
        inventory_x: runtime::SCREEN_INVENTORY_X,
        inventory_y: runtime::SCREEN_INVENTORY_Y,
        ..Screen::default()
    }
}

/// The enchantment levels stored on a quarry (0.2.8: NBT ints written by
/// `/quarryplus enchant`; upstream carries them as a component on the block
/// entity — recorded deviation, same debit-time read dynamics).
fn ench_of(nbt: &Compound) -> Enchantments {
    Enchantments {
        efficiency: int(nbt, "enchEff").unwrap_or(0),
        unbreaking: int(nbt, "enchUnb").unwrap_or(0),
        fortune: int(nbt, "enchFort").unwrap_or(0),
        silk_touch: int(nbt, "enchSilk").unwrap_or(0) > 0,
    }
}

/// The netherite pickaxe drops are rolled with, carrying the quarry's
/// enchantment levels as its `minecraft:enchantments` component (upstream
/// also marks it with its custom pickaxe enchantment; the engine's vanilla
/// loot reads the standard component here — recorded deviation).
fn enchanted_tool(host: &dyn mod_api::Host, ench: &Enchantments) -> Option<ItemStack> {
    let mut stack = ItemStack::of(item_key(host, TOOL)?);
    let mut map = Compound::new();
    let mut any = false;
    for (id, level) in [
        ("minecraft:efficiency", ench.efficiency),
        ("minecraft:unbreaking", ench.unbreaking),
        ("minecraft:fortune", ench.fortune),
    ] {
        if level > 0 {
            map.insert(id.into(), Tag::Int(level.min(255)));
            any = true;
        }
    }
    if ench.silk_touch {
        map.insert("minecraft:silk_touch".into(), Tag::Int(1));
        any = true;
    }
    if any {
        let mut patch = Compound::new();
        patch.insert("minecraft:enchantments".into(), Tag::Compound(map));
        stack.set_components(patch).ok()?;
    }
    Some(stack)
}

/// `/quarryplus info`'s one-line summary of a quarry. The pump and filter
/// parts are appended only when they are installed, so every earlier
/// assertion's line is unchanged.
fn info_line(
    area: &Area,
    mining: &Mining,
    capacity: i32,
    inventory: &str,
    pump: Option<&Tank>,
    filter: usize,
    exp: Option<i32>,
) -> String {
    let state = if mining.finished { "done" } else { "working" };
    let mut line = format!(
        "Quarry: {}/{} FE, mined {} of {}, {state}, inventory {inventory}",
        mining.energy,
        capacity,
        mining.mined,
        area.len()
    );
    if let Some(tank) = pump {
        line.push_str(&format!(
            ", pump {} cells, tank {}",
            mining.pumped,
            tank_summary(tank)
        ));
    }
    if filter > 0 {
        line.push_str(&format!(", filter {filter}"));
    }
    if let Some(points) = exp {
        line.push_str(&format!(", exp {points}"));
    }
    line
}

/// `/quarryplus info`'s one-line summary of an advanced quarry: the same
/// fields as a quarry's, over its column footprint and 50,000 FE buffer, plus
/// the clean-up pass's removed-cell count and the fluid tank's contents.
fn adv_info_line(
    area: &Area,
    mining: &Mining,
    capacity: i32,
    inventory: &str,
    cleaned: i32,
    tank: &Tank,
) -> String {
    let state = if mining.finished {
        "done"
    } else if mining.started {
        "working"
    } else {
        "waiting"
    };
    format!(
        "Adv Quarry: {}/{} FE, mined {} of {}, {state}, inventory {inventory}, cleaned {cleaned}, tank {}",
        mining.energy,
        capacity,
        mining.mined,
        adv_footprint(area),
        tank_summary(tank)
    )
}

/// `/quarryplus info`'s one-line summary of an advanced pump: its FE buffer
/// (against the Efficiency-scaled capacity) and the tank's contents against
/// its capacity.
fn adv_pump_info_line(energy: i32, capacity: i32, tank: &Tank) -> String {
    format!(
        "Adv Pump: {energy}/{capacity} FE, tank {} mB/{} mB {}",
        tank.amount,
        runtime::ADV_PUMP_FLUID_CAPACITY,
        tank.fluid.as_deref().unwrap_or("empty")
    )
}

/// The inventory as `item xN` pairs, in slot order; `empty` when it holds nothing.
fn inventory_summary(items: &[Option<ItemStack>], host: &dyn mod_api::Host) -> String {
    let stacks: Vec<String> = items
        .iter()
        .flatten()
        .filter(|stack| stack.count() > 0)
        .map(|stack| format!("{} x{}", stack.item().id(host), stack.count()))
        .collect();
    if stacks.is_empty() {
        "empty".to_owned()
    } else {
        stacks.join(", ")
    }
}

/// The server's `spawn-protection`, read beside the world directory. A file the server
/// does not carry falls back to vanilla's 16, the value it uses then.
fn spawn_protection_radius(host: &dyn ServerHost) -> i32 {
    let Some(root) = host
        .world_dir()
        .and_then(|dir| dir.parent().map(std::path::Path::to_path_buf))
    else {
        return runtime::VANILLA_SPAWN_PROTECTION;
    };
    match std::fs::read_to_string(root.join("server.properties")) {
        Ok(text) => spawn_protection_from(&text),
        Err(_) => runtime::VANILLA_SPAWN_PROTECTION,
    }
}

/// Whether `pos` is inside the level's border; no border answer means no refusal.
fn inside_border(border: Option<[f64; 4]>, pos: runtime::Pos) -> bool {
    border.is_none_or(|[min_x, min_z, max_x, max_z]| {
        let x = f64::from(pos[0]);
        let z = f64::from(pos[2]);
        x >= min_x && x <= max_x && z >= min_z && z <= max_z
    })
}

/// The protection facts for this level. A quarry has no owner, so it never claims an
/// operator's exemption; on an integrated server spawn protection does not apply.
fn mining_rights(host: &dyn ServerHost, level: LevelRef) -> Rights {
    let dedicated = host.dist() == Dist::DedicatedServer;
    Rights {
        op: false,
        may_build: true,
        inside_border: true,
        dedicated,
        spawn_protection: if dedicated {
            spawn_protection_radius(host)
        } else {
            0
        },
        spawn: level.respawn_data(host).map(|data| data.pos),
        in_overworld: level
            .dimension()
            .id(host)
            .is_some_and(|id| id == "minecraft:overworld"),
    }
}

/// Whether this command source may read the quarry at `pos`: an operator, or a player
/// in the same level within [`INSPECT_RANGE`] of the block.
fn may_read(
    host: &dyn ServerHost,
    source: &CommandSource,
    level: LevelRef,
    pos: runtime::Pos,
) -> bool {
    let op = source.permission().level() >= LEVEL_ADMINS;
    match source {
        CommandSource::Player { player, .. } => {
            let same_level = player.level(host) == Some(level);
            let distance = player
                .entity()
                .position(host)
                .map(|position| {
                    let at = [
                        f64::from(pos[0]) + 0.5,
                        f64::from(pos[1]) + 0.5,
                        f64::from(pos[2]) + 0.5,
                    ];
                    (0..3)
                        .map(|axis| (position[axis] - at[axis]).powi(2))
                        .sum::<f64>()
                        .sqrt()
                })
                .unwrap_or(f64::MAX);
            may_inspect(op, same_level, distance)
        }
        // The console, a command block and a function carry a permission of their own;
        // none has a body to be near the machine.
        _ => op,
    }
}

/// The block entity's nine slots, read one by one (the SDK publishes no whole-inventory
/// read for a saved handle).
fn slots_of(host: &dyn mod_api::Host, entity: BlockEntityRef) -> Vec<Option<ItemStack>> {
    (0..INVENTORY_SLOTS as u32)
        .map(|slot| entity.item_slot(host, slot).ok().flatten())
        .collect()
}

/// An item id as the registry key the game answers for it.
fn item_key(host: &dyn mod_api::Host, id: &str) -> Option<ItemKey> {
    host.item_key(&Identifier::parse(id).ok()?)
}

/// The authoritative level the server ticks now: the one a block entity's tick belongs to (a
/// parked level's block entities are not ticked, and a client of a server ticks no level).
fn in_place_level(host: &mut dyn ServerHost) -> Option<LevelRef> {
    host.levels()
        .list_levels()
        .into_iter()
        .find(|level| level.in_place(host))
}

/// The block id at `pos`, or `None` when the level cannot answer.
fn block_id(host: &dyn mod_api::Host, level: LevelRef, pos: runtime::Pos) -> Option<String> {
    level.block(host, pos).map(|block| block.id(host))
}

/// The nearest marker along `axis` from `from`, either direction, within
/// [`MARKER_RANGE`]: upstream's `NormalMarkerEntity.getMarker` search,
/// without the connected-status filter (markers here carry no entity state).
fn scan_marker(
    host: &dyn mod_api::Host,
    level: LevelRef,
    from: runtime::Pos,
    axis: usize,
) -> Option<runtime::Pos> {
    for distance in 1..=MARKER_RANGE {
        for sign in [1, -1] {
            let mut pos = from;
            pos[axis] += sign * distance;
            if block_id(host, level, pos).as_deref() == Some(MARKER) {
                return Some(pos);
            }
        }
    }
    None
}

/// The facing the state at `pos` serializes to (`[facing=north,…]`), read
/// through the block-state string the SDK publishes.
fn facing_of(host: &dyn mod_api::Host, level: LevelRef, pos: runtime::Pos) -> Option<Facing> {
    let state = level.block_state(host, pos)?;
    let text = host.block_state_string(state)?;
    Facing::from_name(runtime::state_property(&text, "facing")?)
}

/// First-tick marker adoption, upstream's placement-time rule moved to the
/// first tick (the port never reads placed facing at placement time, and a
/// tick has the mutable inventory the refund needs): a linked marker set
/// touching this quarry's facing cells bounds its dig area, the linked
/// marker blocks are consumed, and one marker item per consumed marker is
/// refunded into the nine slots. `None` leaves the default area in place.
fn try_adopt_markers(
    host: &mut dyn ServerHost,
    level: LevelRef,
    quarry: runtime::Pos,
    items: &mut [Option<ItemStack>],
) -> Option<Area> {
    let facing = facing_of(&*host, level, quarry)?;
    let offsets = facing.adoption_offsets()?;
    let mut master = None;
    for offset in offsets {
        let cell = [
            quarry[0] + offset[0],
            quarry[1] + offset[1],
            quarry[2] + offset[2],
        ];
        let id = block_id(&*host, level, cell);
        if id.as_deref() == Some(FLEXIBLE_MARKER) {
            return adopt_flexible(host, level, cell, items);
        }
        if id.as_deref() == Some(CHUNK_MARKER) {
            return adopt_chunk(host, level, cell, items);
        }
        if id.as_deref() == Some(MARKER) {
            master = Some(cell);
            break;
        }
    }
    let master = master?;
    let x_marker = scan_marker(&*host, level, master, 0)?;
    let z_marker = scan_marker(&*host, level, master, 2)?;
    let corner =
        scan_marker(&*host, level, x_marker, 2).or_else(|| scan_marker(&*host, level, z_marker, 0));
    let mut link = vec![master, x_marker, z_marker];
    if let Some(corner) = corner {
        link.push(corner);
    }
    if !adoptable_link(quarry, facing, &link) {
        return None;
    }
    let area = marker_bounds(&link)?;
    let mut consumed = 0u32;
    for marker in &link {
        if level
            .destroy_block(&mut *host, *marker, false, None, false)
            .is_ok()
        {
            consumed += 1;
        }
    }
    if consumed > 0
        && let Some(key) = item_key(&*host, MARKER)
    {
        let mut stack = ItemStack::of(key);
        let _ = stack.set_count(consumed);
        let _ = store_drop(&*host, items, stack);
    }
    Some(area)
}

/// Adopt a flexible marker touching the quarry: its own box is the link
/// (upstream `FlexibleMarkerLink.area()`), the marker block is consumed and
/// one marker item refunded (upstream's drops are one item per link). The
/// plate direction orients the marker's movables, not the dig box.
fn adopt_flexible(
    host: &mut dyn ServerHost,
    level: LevelRef,
    marker: runtime::Pos,
    items: &mut [Option<ItemStack>],
) -> Option<Area> {
    let (_, bounds) = flexible_at(&*host, level, marker)?;
    let area = dig_interior(bounds.min, bounds.max)?;
    if level
        .destroy_block(&mut *host, marker, false, None, false)
        .is_ok()
        && let Some(key) = item_key(&*host, FLEXIBLE_MARKER)
    {
        let _ = store_drop(&*host, items, ItemStack::of(key));
    }
    Some(area)
}

/// Adopt a chunk marker touching the quarry: its own box (upstream
/// `ChunkMarkerEntity.Link.area`) is the link, the marker block is consumed
/// and one marker item refunded (upstream's `drops` are one item).
fn adopt_chunk(
    host: &mut dyn ServerHost,
    level: LevelRef,
    marker: runtime::Pos,
    items: &mut [Option<ItemStack>],
) -> Option<Area> {
    let (_, bounds) = chunk_at(&*host, level, marker)?;
    let (min, max) = bounds.link_box(marker);
    let area = dig_interior(min, max)?;
    if level
        .destroy_block(&mut *host, marker, false, None, false)
        .is_ok()
        && let Some(key) = item_key(&*host, CHUNK_MARKER)
    {
        let _ = store_drop(&*host, items, ItemStack::of(key));
    }
    Some(area)
}

/// The frame bounds a marker/placement adoption computed, saved beside the
/// dig area (the dig can extend below the frame to the floor, so the frame
/// cannot be re-derived from it afterwards).
fn store_frame_bounds(nbt: &mut Compound, frame: &Area) {
    put(nbt, "frameMinX", frame.min[0]);
    put(nbt, "frameMinY", frame.min[1]);
    put(nbt, "frameMinZ", frame.min[2]);
    put(nbt, "frameMaxX", frame.max[0]);
    put(nbt, "frameMaxY", frame.max[1]);
    put(nbt, "frameMaxZ", frame.max[2]);
}

fn read_frame_bounds(nbt: &Compound) -> Option<Area> {
    Area::new(
        [
            int(nbt, "frameMinX")?,
            int(nbt, "frameMinY")?,
            int(nbt, "frameMinZ")?,
        ],
        [
            int(nbt, "frameMaxX")?,
            int(nbt, "frameMaxY")?,
            int(nbt, "frameMaxZ")?,
        ],
    )
    .ok()
}

/// The quarry block entity at `pos`, if the block there is ours.
fn quarry_at(
    host: &dyn mod_api::Host,
    level: LevelRef,
    pos: runtime::Pos,
) -> Option<BlockEntityRef> {
    let block = level.block(host, pos)?;
    (block.id(host) == QUARRY).then(|| host.block_entity(level, pos))?
}

/// The advanced quarry block entity at `pos`, if the block there is ours.
fn adv_at(host: &dyn mod_api::Host, level: LevelRef, pos: runtime::Pos) -> Option<BlockEntityRef> {
    let block = level.block(host, pos)?;
    (block.id(host) == ADV_QUARRY).then(|| host.block_entity(level, pos))?
}

/// The advanced pump block entity at `pos`, if the block there is ours.
fn adv_pump_at(
    host: &dyn mod_api::Host,
    level: LevelRef,
    pos: runtime::Pos,
) -> Option<BlockEntityRef> {
    let block = level.block(host, pos)?;
    (block.id(host) == ADV_PUMP).then(|| host.block_entity(level, pos))?
}

/// The flexible marker block entity at `pos` with its bounds: the saved ones,
/// or upstream's init box for a marker the placement hook never saw (a
/// `/setblock` marker, whose plate defaults to north).
fn flexible_at(
    host: &dyn mod_api::Host,
    level: LevelRef,
    pos: runtime::Pos,
) -> Option<(BlockEntityRef, FlexibleBounds)> {
    if block_id(host, level, pos).as_deref() != Some(FLEXIBLE_MARKER) {
        return None;
    }
    let entity = host.block_entity(level, pos)?;
    let bounds = entity
        .data(host)
        .and_then(|data| read_flexible(&data))
        .unwrap_or_else(|| FlexibleBounds::init(pos, Facing::North));
    Some((entity, bounds))
}

/// The chunk marker block entity at `pos` with its box: the saved one, or
/// upstream's field defaults for a marker the placement hook never saw (a
/// `/setblock` marker: positive directions, size 16, Y zero).
fn chunk_at(
    host: &dyn mod_api::Host,
    level: LevelRef,
    pos: runtime::Pos,
) -> Option<(BlockEntityRef, ChunkBounds)> {
    if block_id(host, level, pos).as_deref() != Some(CHUNK_MARKER) {
        return None;
    }
    let entity = host.block_entity(level, pos)?;
    let bounds = entity
        .data(host)
        .and_then(|data| read_chunk_bounds(&data))
        .unwrap_or_default();
    Some((entity, bounds))
}

/// What one target asks of the runtime: `None` when the level cannot answer (the quarry
/// waits), `Some(cost)` otherwise, where `cost` is `None` for air, a fluid, a waterlogged
/// block or an unbreakable one.
fn target_cost(
    host: &dyn mod_api::Host,
    level: LevelRef,
    pos: runtime::Pos,
    ench: &Enchantments,
) -> Option<Option<i32>> {
    let block = level.block(host, pos)?;
    if is_air(&block.id(host)) {
        return Some(None);
    }
    if level
        .fluid_state(host, pos)
        .is_some_and(|fluid| !fluid.is_empty())
    {
        return Some(None);
    }
    let hardness = level
        .block_state(host, pos)
        .and_then(|state| host.block_states().destroy_speed(state));
    Some(hardness.and_then(|h| break_cost_enchanted(h, ench)))
}

/// Keep the quarry's own chunk ticket equal to its working state: upstream
/// `QuarryChunkLoader` forces the machine's chunk with `setChunkForced` when
/// it enters a working state and releases it when the state stops working
/// (its `enableChunkLoader` config defaults true). At this pin a mod holds a
/// chunk through its ticket controller instead. The ticket set is the state
/// (no saved flag): held exactly while `working`. True when the tickets
/// changed.
fn sync_chunk_ticket(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: runtime::Pos,
    working: bool,
) -> bool {
    let Some(controller) = TICKET_CONTROLLER.get().copied() else {
        return false;
    };
    let Some(tickets) = level.mod_forced_chunks(&*host, controller) else {
        return false;
    };
    let chunk = [chunk_coord(pos[0]), chunk_coord(pos[2])];
    let held = tickets
        .iter()
        .any(|(owner, at, _)| *owner == TicketOwner::Block(pos) && *at == chunk);
    if held == working {
        return false;
    }
    let Some(chunk_ref) = level.chunk_ref(&*host, chunk) else {
        return false;
    };
    chunk_ref.set_mod_forced(
        &mut *host,
        controller,
        TicketOwner::Block(pos),
        working,
        false,
    )
}

/// Write the quarry's own `working` block property: upstream keeps
/// `QpBlockProperty.WORKING` equal to `QuarryState.isWorking` with
/// `Level.setBlock(..., UPDATE_ALL)`. `ServerHost::set_block_property` is the
/// pin's documented property write ("as a furnace's tick sets its `lit` … The
/// block entity stays"): it changes only `working` on the live state (so
/// `facing` is kept), writes with `UPDATE_ALL`, and answers false when the
/// property already has the value. The same working state drives the chunk
/// ticket. True when either changed.
fn sync_working(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: runtime::Pos,
    machine: &Mining,
) -> bool {
    let value = if runtime::working_state(machine) {
        "true"
    } else {
        "false"
    };
    let property = host.set_block_property(pos, "working", value);
    let ticket = sync_chunk_ticket(host, level, pos, runtime::working_state(machine));
    property || ticket
}

/// The game direction a runtime facing names.
fn direction_of(face: Facing) -> Direction {
    match face {
        Facing::North => Direction::North,
        Facing::South => Direction::South,
        Facing::East => Direction::East,
        Facing::West => Direction::West,
        Facing::Up => Direction::Up,
        Facing::Down => Direction::Down,
    }
}

/// Upstream `MachineStorage.passItems`, run by the push ticker after the machine
/// ticker every tick whatever the machine's state: walk the six neighbours in
/// upstream's order (S, W, N, E, DOWN, UP), skip air, the frame and the creative
/// generator, and offer each stored slot to the neighbour's item handler,
/// spending at most [`runtime::MAX_TRANSFER`] successful transfers. The port's
/// storage is its nine slots, not upstream's unbounded keyed map, so one slot is
/// one entry (recorded deviation). True when anything moved.
fn push_items(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) -> bool {
    if event.entity.items.iter().all(Option::is_none) {
        return false;
    }
    let pos = event.pos;
    let Some(level) = in_place_level(host) else {
        return false;
    };
    let mut transfers = runtime::Transfers::new();
    'faces: for face in runtime::PUSH_FACES {
        let offset = face.offset();
        let target = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
        let neighbour = block_id(&*host, level, target);
        if runtime::push_skips(neighbour.as_deref(), FRAME, GENERATOR)
            || neighbour.as_deref().is_some_and(is_air)
        {
            continue;
        }
        // The neighbour is reached through the face toward the quarry, as a
        // hopper above a chest reaches its UP side.
        let side = direction_of(face).opposite();
        let Some(storage) = level.capability(&mut *host, &STORAGE, target, Some(side)) else {
            continue;
        };
        for slot in event.entity.items.iter_mut() {
            let Some(stack) = slot.clone() else {
                continue;
            };
            let resource = ItemResource::of(&stack);
            let amount = stack.count();
            let moved = host
                .transaction(|h, tx| {
                    Ok::<u64, ()>(storage.insert(h, tx, &resource, u64::from(amount)))
                })
                .unwrap_or(0) as u32;
            if moved == 0 {
                continue;
            }
            let keep = amount - moved;
            if keep == 0 {
                *slot = None;
            } else if let Some(stack) = slot.as_mut() {
                let _ = stack.set_count(keep);
            }
            transfers.record();
            if !transfers.open() {
                break 'faces;
            }
        }
    }
    transfers.done() > 0
}

/// Upstream `MachineStorage.passFluids`, run by the fluid push ticker after the
/// item push every tick: walk the six neighbours in upstream's order (S, W, N,
/// E, DOWN, UP), skip air, the frame and the creative generator, and offer the
/// tank's fluid to the neighbour's fluid handler, spending at most
/// [`runtime::MAX_TRANSFER`] successful transfers. The port's tank is one
/// bounded tank, not upstream's unbounded keyed fluid map, so it is one entry
/// (recorded deviation); an unresolved stored fluid id is not pushed. True when
/// anything moved.
fn push_fluids(
    host: &mut dyn ServerHost,
    event: &mut BlockEntityTickEvent<'_>,
    capacity: i32,
) -> bool {
    let mut tank = read_tank(&event.entity.nbt, capacity);
    let Some(id) = tank.fluid.clone() else {
        return false;
    };
    if tank.amount <= 0 {
        return false;
    }
    let Some(key) = host.fluid_key(&id) else {
        return false;
    };
    let pos = event.pos;
    let Some(level) = in_place_level(host) else {
        return false;
    };
    let resource = FluidResource::of(&FluidStack::new(key, 1));
    let mut transfers = runtime::Transfers::new();
    for face in runtime::PUSH_FACES {
        let offset = face.offset();
        let target = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
        let neighbour = block_id(&*host, level, target);
        if runtime::push_skips(neighbour.as_deref(), FRAME, GENERATOR)
            || neighbour.as_deref().is_some_and(is_air)
        {
            continue;
        }
        let side = direction_of(face).opposite();
        let Some(storage) = level.capability(&mut *host, &FLUIDS, target, Some(side)) else {
            continue;
        };
        let offered = u32::try_from(tank.amount).unwrap_or(0);
        let moved = host
            .transaction(|h, tx| Ok::<u32, ()>(storage.insert_any(h, tx, &resource, offered)))
            .unwrap_or(0);
        if moved == 0 {
            continue;
        }
        drain_tank(&mut tank, i32::try_from(moved).unwrap_or(i32::MAX));
        transfers.record();
        if !transfers.open() || tank.amount == 0 {
            break;
        }
    }
    let changed = transfers.done() > 0;
    if changed {
        write_tank(&mut event.entity.nbt, &tank);
    }
    changed
}

/// One server tick of a quarry: the machine tick, then upstream's storage
/// push tickers (items, then fluids).
fn quarry_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    quarry_machine_tick(host, event);
    // Upstream registers `MachineStorage.pushItemTicker` and
    // `MachineStorage.pushFluidTicker` after `QuarryEntity::serverTick`; their
    // writes belong to this tick too, so a reply of Unchanged from the machine
    // tick is overridden when either moved.
    let items = push_items(host, event);
    let fluids = push_fluids(host, event, TANK_CAPACITY);
    if items || fluids {
        *event.reply = BlockEntityTickReply::Changed;
    }
}

/// The machine half of a quarry tick: inspect the next unvisited target, skip air/fluids
/// and unbreakable blocks, advance the four-tick break budget, and destroy a block once
/// with collected drops.
fn quarry_machine_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let pos = event.pos;
    let Some(level) = in_place_level(host) else {
        return;
    };
    let mut changed = false;
    if event.entity.items.len() < INVENTORY_SLOTS {
        event.entity.items.resize(INVENTORY_SLOTS, None);
        changed = true;
    }
    let area = match read_area(&event.entity.nbt) {
        Some(area) => area,
        None => {
            // Fresh block entity: adopt a linked marker set touching this
            // quarry's facing cells (consuming the markers and refunding
            // them into the slots), upstream's placement-time rule at first
            // tick. The one-shot `adopted` flag is written either way, so
            // markers placed later never adopt — upstream adopts only at
            // placement; `/quarryplus link` remains the fallback route.
            let adopted = if int(&event.entity.nbt, "adopted").unwrap_or(0) == 0 {
                try_adopt_markers(host, level, pos, &mut event.entity.items)
            } else {
                None
            };
            let (area, frame_owed, frame) = match adopted {
                Some(area) => {
                    let frame = frame_bounds_of(&area);
                    (area, true, frame)
                }
                None => {
                    // Upstream's placement-derived static area (11x11x5
                    // frame, 9x9 interior dug to the DigMinY floor) owes a
                    // frame like an adopted one; command-set areas clear it
                    // below and stay frame-free. The floor is the level's
                    // lowest buildable Y + 1, read live from its dimension
                    // type; without that read the legacy centred default
                    // stands and owes no frame.
                    let placed = facing_of(&*host, level, pos).and_then(|facing| {
                        level
                            .dimension_type(&*host)
                            .and_then(|dim| placement_bounds(pos, facing, dim.min_y + 1))
                    });
                    match placed {
                        Some((dig, frame)) => (dig, true, frame),
                        None => {
                            let area = Area::default_at(pos, DEFAULT_RADIUS, DEFAULT_DEPTH);
                            let frame = frame_bounds_of(&area);
                            (area, false, frame)
                        }
                    }
                }
            };
            write_area(&mut event.entity.nbt, &area);
            put(&mut event.entity.nbt, "adopted", 1);
            if frame_owed {
                put(&mut event.entity.nbt, "frame_pending", 1);
                store_frame_bounds(&mut event.entity.nbt, &frame);
            }
            changed = true;
            area
        }
    };
    let before = read_mining(&event.entity.nbt);
    let mut machine = before;
    // Upstream's state machine leaves WAITING only above 0.5 % of the
    // capacity (`QuarryEntity.waiting`) and then keeps its active state - and
    // its working flag - while it waits for FE. `started` is saved with the
    // machine.
    let ench = ench_of(&event.entity.nbt);
    mark_started(&mut machine, capacity_for(ench.efficiency));
    // Frame construction (upstream MAKE_FRAME, before any digging): owed
    // only for marker-adopted areas. All-or-nothing behind the FE gate -
    // upstream places one cell per tick at 15 FE, breaking non-air cells
    // first; this port places every pending cell in one tick and starts
    // digging the next (recorded deviation; total FE identical).
    if int(&event.entity.nbt, "frame_pending").unwrap_or(0) != 0
        && int(&event.entity.nbt, "framed").unwrap_or(0) == 0
    {
        let frame = read_frame_bounds(&event.entity.nbt).unwrap_or_else(|| frame_bounds_of(&area));
        let cells = frame_cells(&frame);
        let existing: Vec<runtime::Pos> = cells
            .iter()
            .copied()
            .filter(|cell| block_id(&*host, level, *cell).as_deref() == Some(FRAME))
            .collect();
        let pending = frame_place_list(&cells, pos, &existing);
        if let Some(cost) = frame_charge(machine.energy, &pending) {
            let _ = cost;
            let mut placed = 0u32;
            if let Some(state) = host.block_state_id(FRAME) {
                for cell in &pending {
                    if level
                        .set_block(&mut *host, *cell, state, BlockUpdateFlags::CLIENTS)
                        .is_ok_and(|ok| ok)
                    {
                        placed += 1;
                    }
                }
            }
            machine.energy -= runtime::FRAME_COST_PER_BLOCK * placed as i32;
            if placed as usize == pending.len() {
                put(&mut event.entity.nbt, "framed", 1);
                put(&mut event.entity.nbt, "frame_pending", 0);
            }
            if machine != before {
                write_mining(&mut event.entity.nbt, &machine);
                changed = true;
            }
        }
        // The block state follows the machine even when the frame cannot be
        // paid: a waiting quarry is upstream's WAITING (not working), a
        // started one is working until the area finishes.
        if sync_working(host, level, pos, &machine) {
            changed = true;
        }
        if !changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
        return;
    }
    if area.is_empty() || machine.cursor > area.len() {
        machine.cursor = area.len();
        machine.finished = true;
    }
    let border = level.world_border(&*host);
    let rights = mining_rights(host, level);
    let pump_on = pump_enabled(&event.entity.nbt);
    let bedrock_on = bedrock_enabled(&event.entity.nbt);
    // The chest-minecart sweep (upstream `shouldRemoveMinecarts`, the
    // `removeMinecartWithChest` config, default on).
    let minecart_on = minecart_enabled(&event.entity.nbt);
    // The filter module (upstream `ItemConverter.ToEmptyConverter`): drops whose
    // item id is listed are voided after the break, never the break itself.
    let filter = read_filter(&event.entity.nbt);
    // The repeat-tick module: the number of state-machine actions this tick may
    // run (upstream's serverTick loop). Spent only on productive actions, so a
    // tick without the module is unchanged, and never past the area's end.
    let mut repeats = Repeats::new(repeat_stack(&event.entity.nbt));
    // The experience module (upstream `shouldCollectExp`): at x/z multiples of
    // 3 the orbs in five blocks are stored in the block entity and killed. The
    // break path spawns a broken block's experience as orbs, so block XP
    // arrives here too. Upstream holds the points on the module item's
    // component; this port keeps them in the saved compound - recorded
    // deviation.
    let exp_on = exp_enabled(&event.entity.nbt);
    let exp_before = stored_exp(&event.entity.nbt);
    let mut exp_points = exp_before;
    // The level's height bounds the pump chain (`getMaxBuildHeight`) and the
    // bedrock module's bottom window (`getMinBuildHeight`).
    let dimension = level.dimension_type(&*host);
    let max_y = dimension
        .as_ref()
        .map(|dim| dim.min_y.saturating_add(dim.height))
        .unwrap_or(area.max[1] + 1);
    let min_y = dimension
        .as_ref()
        .map(|dim| dim.min_y)
        .unwrap_or(area.min[1]);
    let dimension_id = dimension.as_ref().map(|dim| dim.id.as_str()).unwrap_or("");
    let mut examined = Examined::new();
    loop {
        if machine.finished {
            break;
        }
        let Some(target) = area.target(machine.cursor) else {
            machine.finished = true;
            break;
        };
        // The per-tick budget: a large area full of skipped targets resumes next tick
        // instead of walking all of it on the server thread.
        if !examined.try_one() {
            break;
        }
        // Wait for a chunk that is not loaded rather than skipping a block the quarry will
        // be able to mine when the chunk comes back.
        if !level.is_loaded(&*host, target) {
            break;
        }
        // The write below is actor-free (`Level.destroyBlock` never asks who is acting),
        // so the gate a player's own break would pass is applied per target: the world
        // border and a dedicated server's spawn protection. A protected target stops the
        // quarry at that block instead of mining around it.
        let target_rights = Rights {
            inside_border: inside_border(border, target),
            ..rights
        };
        if !may_mine(target, &target_rights) {
            break;
        }
        // Upstream's gather-drops branch (`breakBlock`, at x/z multiples of 3,
        // reached only while the quarry has FE - `hasEnoughEnergy` returns
        // first otherwise): dropped item entities within five blocks are
        // converted and stored, then killed; experience orbs are summed into
        // the exp module.
        if runtime::sweeps(machine.energy, target) {
            let min = [
                f64::from(target[0]) - 5.0,
                f64::from(target[1]) - 5.0,
                f64::from(target[2]) - 5.0,
            ];
            let max = [
                f64::from(target[0]) + 6.0,
                f64::from(target[1]) + 6.0,
                f64::from(target[2]) + 6.0,
            ];
            // The item converter: the identity without the filter module, the
            // filter's `ToEmptyConverter` with it (upstream applies it here too).
            changed |= sweep_item_entities(host, level, &mut event.entity.items, min, max, &filter);
            if exp_on {
                exp_points = sweep_experience(host, level, min, max, exp_points);
            }
            // The chest-minecart sweep (upstream `shouldRemoveMinecarts`).
            if runtime::removes_minecarts(machine.energy, target, minecart_on) {
                changed |= sweep_minecarts(host, level, &mut event.entity.items, min, max, &filter);
            }
        }
        // The pump module (upstream REMOVE_FLUID): a fluid target is drained with
        // its connected chain, the frame edges it touches are dammed, and every
        // drained or dammed cell costs 125 FE. An edge the chain drains is not
        // charged again (PumpPlan::new; upstream's HashSet order is the defect).
        // All-or-nothing: without the FE the quarry waits on the target
        // (upstream force-charges into the negative - recorded deviation).
        if pump_on
            && let Some(fluid) = level.fluid_state(&*host, target)
            && !fluid.is_empty()
        {
            let frame =
                read_frame_bounds(&event.entity.nbt).unwrap_or_else(|| frame_bounds_of(&area));
            let chain = pump_chain(&frame, target, max_y, |cell| {
                level
                    .fluid_state(&*host, cell)
                    .is_some_and(|state| !state.is_empty())
            });
            let mut edge_candidates: Vec<runtime::Pos> = Vec::new();
            for cell in &chain {
                for edge in pump_edges(&frame, *cell) {
                    if level
                        .fluid_state(&*host, edge)
                        .is_some_and(|state| !state.is_empty())
                    {
                        edge_candidates.push(edge);
                    }
                }
            }
            let plan = PumpPlan::new(chain, edge_candidates);
            if let Some(_cost) = runtime::pump(&mut machine, &area, &plan) {
                let Some(air) = host.block_state_id("minecraft:air") else {
                    break;
                };
                let Some(damming) = host.block_state_id("quarryplus:frame[damming=true]") else {
                    break;
                };
                let mut tank = read_tank(&event.entity.nbt, TANK_CAPACITY);
                for cell in &plan.chain {
                    remove_fluid_at(host, level, *cell, air, &mut tank, TANK_CAPACITY, true);
                }
                for edge in &plan.edges {
                    remove_fluid_at(host, level, *edge, damming, &mut tank, TANK_CAPACITY, true);
                }
                write_tank(&mut event.entity.nbt, &tank);
                changed = true;
                if repeats.take(&area, machine.cursor) {
                    continue;
                }
                break;
            }
            break;
        }
        // The bedrock module (upstream `breakBlockModuleOverride`): bedrock in
        // the bottom window is charged the unbreakable formula and set to air -
        // upstream writes air itself, never the destroy path, so there are no
        // drops. All-or-nothing FE (upstream force-charges; this port waits -
        // the pump's deviation).
        if bedrock_on
            && block_id(&*host, level, target).as_deref() == Some(BEDROCK)
            && bedrock_removable(target[1], min_y, dimension_id)
        {
            let cost = bedrock_cost(ench.efficiency);
            if remove_bedrock(&mut machine, &area, cost).is_some() {
                if let Some(air) = host.block_state_id("minecraft:air") {
                    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                    let _ = level.set_block(&mut *host, target, air, flags);
                }
                changed = true;
                if repeats.take(&area, machine.cursor) {
                    continue;
                }
            }
            break;
        }
        let Some(cost) = target_cost(&*host, level, target, &ench) else {
            break;
        };
        match runtime::tick(&mut machine, &area, cost) {
            Tick::Working => {
                if repeats.take(&area, machine.cursor) {
                    continue;
                }
                break;
            }
            Tick::NoEnergy | Tick::Done => break,
            Tick::Skipped => continue,
            Tick::Broke { pos: at, .. } => {
                let tool = enchanted_tool(&*host, &ench);
                let drops = level
                    .destroy_block(&mut *host, at, true, tool.as_ref(), true)
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                for drop in drops {
                    if !filter.keeps(&drop.item().id(&*host)) {
                        continue;
                    }
                    let _ = store_drop(&*host, &mut event.entity.items, drop);
                }
                changed = true;
                if repeats.take(&area, machine.cursor) {
                    continue;
                }
                break;
            }
        }
    }
    if machine != before {
        write_mining(&mut event.entity.nbt, &machine);
        changed = true;
    }
    if exp_points != exp_before {
        write_exp(&mut event.entity.nbt, exp_points);
        changed = true;
    }
    // The carried `working` property, kept equal to the machine state as
    // upstream keeps `QpBlockProperty.WORKING` equal to `QuarryState.isWorking`.
    if sync_working(host, level, pos, &machine) {
        changed = true;
    }
    // Ticking alone must not dirty the chunk: the tick is `Changed` only when it did.
    if !changed {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

/// The advanced quarry's tick: upstream `AdvQuarryEntity.serverTick` with the
/// quarry's state shapes, but one target is a whole (x, z) column from the
/// block's Y-1 down to the DigMinY floor. The search energy is paid once per
/// target before the column is planned, the column's FE is charged
/// all-or-nothing, and a column with nothing to break is skipped. Then the
/// storage push tickers run, as upstream registers them after the machine.
fn adv_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    adv_machine_tick(host, event);
    let items = push_items(host, event);
    let fluids = push_fluids(host, event, TANK_CAPACITY);
    if items || fluids {
        *event.reply = BlockEntityTickReply::Changed;
    }
}

fn adv_machine_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let pos = event.pos;
    let Some(level) = in_place_level(host) else {
        return;
    };
    let mut changed = false;
    if event.entity.items.len() < INVENTORY_SLOTS {
        event.entity.items.resize(INVENTORY_SLOTS, None);
        changed = true;
    }
    let area = match read_area(&event.entity.nbt) {
        Some(area) => area,
        None => {
            // Upstream `AdvQuarryBlock.createDefaultArea` with the default
            // (whole-chunk) limit: the chunk's bounds one block out, Y from
            // the machine up four. `/setblock` runs no placement hook, so the
            // first tick writes it; the item placement sets the same box.
            let cx = chunk_coord(pos[0]) * runtime::CHUNK_SIZE;
            let cz = chunk_coord(pos[2]) * runtime::CHUNK_SIZE;
            let area = Area::new([cx - 1, pos[1], cz - 1], [cx + 16, pos[1] + 4, cz + 16])
                .unwrap_or_else(|_| Area::default_at(pos, DEFAULT_RADIUS, DEFAULT_DEPTH));
            write_area(&mut event.entity.nbt, &area);
            changed = true;
            area
        }
    };
    // The screen's three switches (`WorkConfig`): start immediately, place the
    // area frame, work chunk by chunk. A `/setblock` machine has no placement
    // hook and keeps upstream's field default (all on); the item placement
    // writes start=false, as upstream's `setPlacedBy` does.
    let config = WorkConfig::from_flags(
        int(&event.entity.nbt, "wcStart").unwrap_or(1),
        int(&event.entity.nbt, "wcFrame").unwrap_or(1),
        int(&event.entity.nbt, "wcChunk").unwrap_or(0),
    );
    let ench = ench_of(&event.entity.nbt);
    let capacity = adv_capacity(ench.efficiency);
    let before = read_adv_mining(&event.entity.nbt);
    let mut machine = before;
    if config.start_immediately {
        mark_started(&mut machine, capacity);
    }
    // The sweeps of the column box (upstream `breakBlocks` runs them at every
    // target before the column is read): the filter module's converter, the
    // experience module, and the chest-minecart switch.
    let filter = read_filter(&event.entity.nbt);
    let exp_on = exp_enabled(&event.entity.nbt);
    let exp_before = stored_exp(&event.entity.nbt);
    let mut exp_points = exp_before;
    let minecart_on = minecart_enabled(&event.entity.nbt);
    // The machine's fluid tank (upstream's `MachineStorage` fluid half): what
    // the column, edge and block-edge drains remove is stored here, bounded to
    // the same 16-bucket tank the plain quarry's pump uses. Written back below
    // only when it changed.
    let tank_before = read_tank(&event.entity.nbt, TANK_CAPACITY);
    let mut tank = tank_before.clone();
    // The DigMinY floor: a setter item upstream, `/quarryplus floor` here; the
    // default is the level's bottom + 1.
    let floor = int(&event.entity.nbt, "floorY").unwrap_or_else(|| {
        level
            .dimension_type(&*host)
            .map(|dim| dim.min_y + 1)
            .unwrap_or(area.min[1])
    });
    // Upstream's CLEAN_UP state: when the target iterator is exhausted the
    // machine re-walks the area before it is FINISHED (:392-398, :406-437).
    // The walk's saved column: -1 while the dig runs, 0.. while cleaning.
    let mut clean_cursor = int(&event.entity.nbt, "cleanCursor").unwrap_or(-1);
    if clean_cursor >= 0 && machine.cursor < adv_footprint(&area) {
        // A new area or a link reset the dig under the walk: forget it.
        clean_cursor = -1;
    }
    if machine.cursor >= adv_footprint(&area) && clean_cursor < 0 {
        clean_cursor = 0;
    }
    // The frame the edge sweep reads: command-set areas store none, so it is
    // the dig box grown by one (as the pump's chain code derives it).
    let frame = read_frame_bounds(&event.entity.nbt).unwrap_or_else(|| frame_bounds_of(&area));
    let mut repeats = Repeats::new(repeat_stack(&event.entity.nbt));
    let mut examined = Examined::new();
    let border = level.world_border(&*host);
    let rights = mining_rights(host, level);
    loop {
        if machine.finished || clean_cursor >= 0 {
            break;
        }
        let Some(target) = adv_target(&area, machine.cursor, config.chunk_by_chunk) else {
            // The dig iterator is exhausted: the clean-up walk owns the
            // machine from the next tick (upstream's CLEAN_UP), so the flag
            // stays unset here.
            break;
        };
        if !examined.try_one() {
            break;
        }
        if !level.is_loaded(&*host, target) {
            break;
        }
        let target_rights = Rights {
            inside_border: inside_border(border, target),
            ..rights
        };
        if !may_mine(target, &target_rights) {
            break;
        }
        // Upstream's search energy: once per target, before the column is read.
        if int(&event.entity.nbt, "search").unwrap_or(0) == 0 {
            let cost = search_cost(target[1]);
            if machine.energy < cost {
                break;
            }
            machine.energy -= cost;
            put(&mut event.entity.nbt, "search", 1);
            changed = true;
        }
        // The column sweeps (upstream `breakBlocks` before its column scan):
        // item entities, experience orbs (module), chest minecarts (switch).
        // The box is the whole column and runs at EVERY target - no x/z%3 rule
        // - while the machine has FE (`hasEnoughEnergy`). Falling blocks are
        // not swept: the pin has no typed read of a falling block's carried
        // state (recorded gap).
        if machine.energy > 0 {
            let (min, max) = adv_sweep_box(target, pos[1], floor);
            changed |= sweep_item_entities(host, level, &mut event.entity.items, min, max, &filter);
            changed |=
                sweep_falling_blocks(host, level, &mut event.entity.items, min, max, &filter);
            if exp_on {
                exp_points = sweep_experience(host, level, min, max, exp_points);
            }
            if minecart_on {
                changed |= sweep_minecarts(host, level, &mut event.entity.items, min, max, &filter);
            }
        }
        // Upstream `removeEdgeFluid`: the frame-edge columns of this target are
        // swept from the machine's Y-1 down to strictly above the floor (the
        // floor layer is not swept, unlike the column above), and each fluid
        // cell found is charged one fluid cell and dammed after the work.
        let mut edge_fluids: Vec<runtime::Pos> = Vec::new();
        for edge in adv_edge_cells(&frame, target) {
            let mut edge_y = pos[1] - 1;
            while edge_y > floor {
                let at = [edge[0], edge_y, edge[2]];
                if level
                    .fluid_state(&*host, at)
                    .is_some_and(|fluid| !fluid.is_empty())
                {
                    edge_fluids.push(at);
                }
                edge_y -= 1;
            }
        }
        // Plan the column: every block from the machine's Y-1 down to the floor.
        let mut breaks: Vec<i32> = Vec::new();
        let mut fluids = 0usize;
        // Upstream `breakOneBlock`'s own edge check (:488-492): a broken block
        // also drains its frame-edge neighbours at its Y, 125 FE each. A cell
        // the column sweep above already charged is not charged again
        // (upstream drains it before the block breaks).
        let mut block_edge_fluids: Vec<runtime::Pos> = Vec::new();
        let mut unreadable = false;
        let mut y = pos[1] - 1;
        while y >= floor {
            let at = [target[0], y, target[2]];
            let Some(block) = level.block(&*host, at) else {
                unreadable = true;
                break;
            };
            if is_air(&block.id(&*host)) {
                y -= 1;
                continue;
            }
            if level
                .fluid_state(&*host, at)
                .is_some_and(|fluid| !fluid.is_empty())
            {
                fluids += 1;
                y -= 1;
                continue;
            }
            let hardness = level
                .block_state(&*host, at)
                .and_then(|state| host.block_states().destroy_speed(state));
            if let Some(cost) = hardness.and_then(|h| adv_break_cost(h, &ench)) {
                breaks.push(cost);
                for edge in adv_block_edge_cells(&frame, at) {
                    if edge_fluids.contains(&edge) {
                        continue;
                    }
                    if level
                        .fluid_state(&*host, edge)
                        .is_some_and(|fluid| !fluid.is_empty())
                    {
                        block_edge_fluids.push(edge);
                    }
                }
            }
            y -= 1;
        }
        if unreadable {
            break;
        }
        let edge_cells = edge_fluids.len().saturating_add(block_edge_fluids.len());
        let charge = if breaks.is_empty() && fluids == 0 && edge_cells == 0 {
            None
        } else {
            Some(adv_column_charge(&breaks, fluids, edge_cells))
        };
        match adv_advance(&mut machine, &area, config.chunk_by_chunk, charge) {
            Tick::NoEnergy | Tick::Done | Tick::Working => break,
            Tick::Skipped => {
                put(&mut event.entity.nbt, "search", 0);
                continue;
            }
            Tick::Broke { .. } => {
                let tool = enchanted_tool(&*host, &ench);
                let mut y = pos[1] - 1;
                while y >= floor {
                    let at = [target[0], y, target[2]];
                    if let Some(block) = level.block(&*host, at)
                        && !is_air(&block.id(&*host))
                    {
                        if level
                            .fluid_state(&*host, at)
                            .is_some_and(|fluid| !fluid.is_empty())
                        {
                            // Upstream's drain loop goes through FluidDrain:
                            // a LiquidBlock source stores one bucket of its
                            // own fluid in the machine's storage and takes
                            // the replacement state; a BucketPickup block
                            // decides its own post-removal state (it stays,
                            // un-waterlogged) and its picked bucket fills
                            // the tank; anything else takes the replacement.
                            // The tank is bounded where upstream's storage is
                            // not (recorded deviation).
                            if let Some(air) = host.block_state_id("minecraft:air") {
                                remove_fluid_at(
                                    host,
                                    level,
                                    at,
                                    air,
                                    &mut tank,
                                    TANK_CAPACITY,
                                    true,
                                );
                            }
                        } else {
                            let drops = level
                                .destroy_block(&mut *host, at, true, tool.as_ref(), true)
                                .ok()
                                .flatten()
                                .unwrap_or_default();
                            for drop in drops {
                                let _ = store_drop(&*host, &mut event.entity.items, drop);
                            }
                        }
                    }
                    y -= 1;
                }
                put(&mut event.entity.nbt, "search", 0);
                changed = true;
                // Upstream drains each charged fluid into the damming frame -
                // the column sweep's cells, then the broken blocks' own edge
                // cells - storing what it removes in the machine's fluid
                // storage (here the bounded tank, written back below).
                if (!edge_fluids.is_empty() || !block_edge_fluids.is_empty())
                    && let Some(damming) = host.block_state_id("quarryplus:frame[damming=true]")
                {
                    for edge in edge_fluids.iter().chain(block_edge_fluids.iter()) {
                        remove_fluid_at(
                            host,
                            level,
                            *edge,
                            damming,
                            &mut tank,
                            TANK_CAPACITY,
                            true,
                        );
                    }
                }
                if repeats.take(&area, machine.cursor) {
                    continue;
                }
                break;
            }
        }
    }
    // Upstream's CLEAN_UP walk (:406-437 -> cleanUpFluid :642-664): re-walk
    // the area and clear the leftovers, 32 successful columns per tick, then
    // FINISHED. It costs no FE.
    if clean_cursor >= 0 && !machine.finished {
        let start = clean_cursor as usize;
        let step = runtime::clean_columns(adv_footprint(&area), start, |index| {
            let Some(target) = adv_target(&area, index, config.chunk_by_chunk) else {
                return runtime::CleanColumn::Kept;
            };
            if !level.is_loaded(&*host, target) {
                return runtime::CleanColumn::Stop;
            }
            let mut removed = false;
            let mut y = pos[1] - 1;
            while y >= floor {
                let at = [target[0], y, target[2]];
                let Some(block) = level.block(&*host, at) else {
                    y -= 1;
                    continue;
                };
                let block_id = block.id(&*host);
                let fluid_non_source = level
                    .fluid_state(&*host, at)
                    .is_some_and(|fluid| !fluid.is_empty() && !fluid.is_source());
                let action = runtime::clean_cell(&block_id, fluid_non_source, SOFT_BLOCK);
                if action == runtime::CleanAction::Remove
                    && let Some(air) = host.block_state_id("minecraft:air")
                {
                    // Upstream writes with `UPDATE_ALL`.
                    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                    let _ = level.set_block(&mut *host, at, air, flags);
                    removed = true;
                }
                y -= 1;
            }
            if removed {
                runtime::CleanColumn::Removed
            } else {
                runtime::CleanColumn::Kept
            }
        });
        clean_cursor = step.next as i32;
        put(&mut event.entity.nbt, "cleanCursor", clean_cursor);
        if step.removed > 0 {
            let cleaned = int(&event.entity.nbt, "cleaned").unwrap_or(0).max(0);
            let cleaned = cleaned.saturating_add(i32::try_from(step.removed).unwrap_or(i32::MAX));
            put(&mut event.entity.nbt, "cleaned", cleaned);
        }
        if step.done {
            machine.finished = true;
        }
        if step.next != start || step.removed > 0 || step.done {
            changed = true;
        }
    }
    if machine != before {
        write_mining(&mut event.entity.nbt, &machine);
        changed = true;
    }
    if exp_points != exp_before {
        write_exp(&mut event.entity.nbt, exp_points);
        changed = true;
    }
    if tank != tank_before {
        write_tank(&mut event.entity.nbt, &tank);
        changed = true;
    }
    if sync_working(host, level, pos, &machine) {
        changed = true;
    }
    if !changed {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

/// One server tick of an advanced pump: upstream `AdvPumpEntity.serverTick`
/// (the repeat-tick module's `repeatCount` layer drains) and then the storage
/// push tickers.
fn adv_pump_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    for _ in 0..runtime::repeat_count(repeat_stack(&event.entity.nbt)) {
        adv_pump_drain_once(host, event);
    }
    let items = push_items(host, event);
    let fluids = push_fluids(host, event, runtime::ADV_PUMP_FLUID_CAPACITY);
    if items || fluids {
        *event.reply = BlockEntityTickReply::Changed;
    }
}

/// One `AdvPumpEntity.drainOnce`: search the pump's current Y layer for fluid
/// (a flood through fluid and drained placeholders, top-outside-in), drain it
/// paying 100 FE per source, or descend one layer when the search is empty and
/// finish on a solid floor.
fn adv_pump_drain_once(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let pos = event.pos;
    let Some(level) = in_place_level(host) else {
        return;
    };
    let mut changed = false;
    let ench = ench_of(&event.entity.nbt);
    // Upstream `updateMaxEnergyWithEnchantment`: the buffer is
    // `1024 * 2^efficiency`. The registered energy domain stays the plain
    // 1024 (a static capability), while this internal clamp and the info
    // denominator are the scaled capacity, as the plain quarry records.
    let capacity = runtime::adv_pump_capacity(ench.efficiency);
    let stored_energy = int(&event.entity.nbt, "energy").unwrap_or(0);
    let mut energy = stored_energy.clamp(0, capacity);
    let tank_before = read_tank(&event.entity.nbt, runtime::ADV_PUMP_FLUID_CAPACITY);
    let mut tank = tank_before.clone();
    let stored_y = int(&event.entity.nbt, "currentY");
    let mut current_y = stored_y.unwrap_or(pos[1] - 1);
    let stored_finished = int(&event.entity.nbt, "finished").unwrap_or(0) != 0;
    let mut finished = stored_finished;
    let downward = int(&event.entity.nbt, "searchDownward").unwrap_or(0) != 0;
    let delete = int(&event.entity.nbt, "deleteFluid").unwrap_or(0) != 0;
    // Upstream `range(level)`: Fortune raises the radius and Silk Touch counts
    // as level three.
    let range = runtime::adv_pump_range(ench.fortune, ench.silk_touch);
    let init = [pos[0], current_y, pos[2]];
    // Upstream `drainOnce` returns before anything else without FE or once
    // finished (`hasEnoughEnergy`); the layer search runs only then.
    let can_work = energy > 0 && !finished;
    let target = if can_work {
        runtime::adv_pump_target(
            init,
            range,
            downward,
            |cell| {
                level
                    .fluid_state(&*host, cell)
                    .is_some_and(|fluid| !fluid.is_empty())
            },
            |cell| block_id(&*host, level, cell).as_deref() == Some(SOFT_BLOCK),
        )
    } else {
        Vec::new()
    };
    for cell in &target {
        let Some(fluid) = level.fluid_state(&*host, *cell) else {
            continue;
        };
        if fluid.is_empty() {
            continue;
        }
        if fluid.is_source()
            && runtime::adv_pump_drain(&mut energy, runtime::adv_pump_energy(0)).is_none()
        {
            // Without the FE the port waits (upstream force-charges).
            break;
        }
        let fluid_id = fluid.fluid.id(&*host);
        // Upstream `getStateForReplace` checks `FluidTags.WATER`, not the exact
        // id: a flowing water cell takes the placeholder too. The tag is the
        // level's; the same-family check covers a level with no fluid tag map.
        let water = match host.fluid_in_tag(&fluid_id, "minecraft:water") {
            Some(in_tag) => in_tag,
            None => host.fluid_is_same(&fluid_id, "minecraft:water"),
        };
        let replacement = match runtime::pump_replace(water) {
            runtime::PumpReplace::Placeholder => host.block_state_id(SOFT_BLOCK),
            runtime::PumpReplace::Air => host.block_state_id("minecraft:air"),
        };
        let Some(replacement) = replacement else {
            continue;
        };
        remove_fluid_at(
            host,
            level,
            *cell,
            replacement,
            &mut tank,
            runtime::ADV_PUMP_FLUID_CAPACITY,
            !delete,
        );
        changed = true;
    }
    if can_work && target.is_empty() {
        // Go to the next Y, unless fluid flowed back in.
        current_y -= 1;
        let center = [pos[0], current_y, pos[2]];
        let has_fluid = level
            .fluid_state(&*host, center)
            .is_some_and(|fluid| !fluid.is_empty());
        let block = block_id(&*host, level, center);
        let air_or_replace = block
            .as_deref()
            .is_some_and(|id| is_air(id) || id == SOFT_BLOCK);
        if runtime::adv_pump_should_finish(has_fluid, air_or_replace) {
            finished = true;
        }
    }
    if energy != stored_energy {
        put(&mut event.entity.nbt, "energy", energy);
        changed = true;
    }
    if tank != tank_before {
        write_tank(&mut event.entity.nbt, &tank);
        changed = true;
    }
    if Some(current_y) != stored_y {
        put(&mut event.entity.nbt, "currentY", current_y);
        changed = true;
    }
    if finished != stored_finished {
        put(&mut event.entity.nbt, "finished", i32::from(finished));
        changed = true;
    }
    if finished && remove_leftover(host, level, pos, current_y, &mut event.entity.nbt) {
        changed = true;
    }
    let machine = Mining {
        started: energy > 0,
        finished,
        ..Mining::default()
    };
    if sync_working(host, level, pos, &machine) {
        changed = true;
    }
    if !changed {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

/// The saved leftover frontier, three parallel `IntArray`s (x, y, z), or an
/// empty list when the chain walk is done or has not started.
fn read_leftover(nbt: &Compound) -> Vec<runtime::Pos> {
    let array = |name: &str| -> Option<Vec<i32>> {
        let units: Vec<u16> = name.encode_utf16().collect();
        match nbt.iter().find(|(key, _)| key.0 == units) {
            Some((_, Tag::IntArray(values))) => Some(values.clone()),
            _ => None,
        }
    };
    let (Some(xs), Some(ys), Some(zs)) =
        (array("leftoverX"), array("leftoverY"), array("leftoverZ"))
    else {
        return Vec::new();
    };
    let len = xs.len().min(ys.len()).min(zs.len());
    (0..len).map(|i| [xs[i], ys[i], zs[i]]).collect()
}

/// Save the leftover frontier; an empty one removes the keys so a finished
/// pump carries no stale cells.
fn write_leftover(nbt: &mut Compound, cells: &[runtime::Pos]) {
    if cells.is_empty() {
        for name in ["leftoverX", "leftoverY", "leftoverZ"] {
            let units: Vec<u16> = name.encode_utf16().collect();
            let key = nbt.keys().find(|key| key.0 == units).cloned();
            if let Some(key) = key {
                nbt.remove(&key);
            }
        }
        return;
    }
    let axis = |i: usize| cells.iter().map(|cell| cell[i]).collect::<Vec<i32>>();
    for (name, values) in [
        ("leftoverX", axis(0)),
        ("leftoverY", axis(1)),
        ("leftoverZ", axis(2)),
    ] {
        nbt.insert(name.into(), Tag::IntArray(values));
    }
}

/// Upstream `AdvPumpEntity.removeLeftoverPlaceholder`: walk the pump's own
/// column from just below it down to the layer that finished, and at the first
/// placeholder found remove it and its connected chain (upstream's delayed
/// `SoftBlock.ChainBreakTask`, here one bounded step per tick); a non-air block
/// stops the walk. The unpaid rest of the chain is kept in the saved compound,
/// so successive ticks remove a chain of any size instead of truncating it at
/// one budget. Returns whether it changed the world or the saved frontier.
fn remove_leftover(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: runtime::Pos,
    min_y: i32,
    nbt: &mut Compound,
) -> bool {
    if int(nbt, "leftoverDone").unwrap_or(0) != 0 {
        return false;
    }
    let Some(air) = host.block_state_id("minecraft:air") else {
        return false;
    };
    let mut frontier = read_leftover(nbt);
    if frontier.is_empty() {
        for y in (min_y + 1..pos[1]).rev() {
            let at = [pos[0], y, pos[2]];
            match block_id(&*host, level, at).as_deref() {
                Some(SOFT_BLOCK) => {
                    frontier = vec![at];
                    break;
                }
                Some(id) if is_air(id) => continue,
                _ => break,
            }
        }
    }
    if frontier.is_empty() {
        put(nbt, "leftoverDone", 1);
        return true;
    }
    let (removed, mut next) = runtime::soft_chain_step(
        &frontier,
        |cell| block_id(&*host, level, cell).as_deref() == Some(SOFT_BLOCK),
        LEFTOVER_BUDGET,
    );
    for cell in &removed {
        // A cell the level refuses stays in the frontier for the next tick.
        if level
            .set_block(&mut *host, *cell, air, BlockUpdateFlags::CLIENTS)
            .is_err()
        {
            next.push(*cell);
        }
    }
    write_leftover(nbt, &next);
    if next.is_empty() {
        put(nbt, "leftoverDone", 1);
    }
    !removed.is_empty() || !next.is_empty()
}

/// Merge one rolled drop into the quarry's slots: same item and damage into partial stacks
/// first, then empty slots, at most the item's stack size. A full inventory keeps the
/// leftover out (slice 1 has no overflow buffer).
fn store_drop(host: &dyn mod_api::Host, items: &mut [Option<ItemStack>], drop: ItemStack) -> u32 {
    let max_stack = host
        .max_stack_size(drop.item())
        .unwrap_or(FALLBACK_MAX_STACK)
        .max(1);
    let existing: Vec<Option<DropStack>> = items
        .iter()
        .map(|slot| {
            slot.as_ref()
                .map(|stack| DropStack::new(&stack.item().id(host), stack.count(), stack.damage()))
        })
        .collect();
    let plan = drop_plan(
        &existing,
        &DropStack::new(&drop.item().id(host), drop.count(), drop.damage()),
        max_stack,
    );
    let mut placed = 0;
    for (slot, amount) in plan {
        let Some(current) = items.get_mut(slot) else {
            continue;
        };
        match current {
            Some(stack) => {
                let grown = stack.count().saturating_add(amount);
                let _ = stack.set_count(grown);
            }
            None => {
                let mut copy = drop.clone();
                let _ = copy.set_count(amount);
                *current = Some(copy);
            }
        }
        placed += amount;
    }
    drop.count().saturating_sub(placed)
}

/// Sweep the dropped item entities in a box into a machine's slots, as
/// upstream's gather-drops branch does: each entity's whole stack goes
/// through the item converter (the filter voids a listed item, and the
/// entity is removed anyway, as upstream kills it after converting) and into
/// storage when it fits whole, then the entity is removed. A stack the slots
/// cannot hold whole stays in the world (upstream's `MachineStorage` is
/// unbounded - recorded deviation). Returns whether a stack was stored.
fn sweep_item_entities(
    host: &mut dyn ServerHost,
    level: LevelRef,
    items: &mut [Option<ItemStack>],
    min: [f64; 3],
    max: [f64; 3],
    filter: &Filter,
) -> bool {
    let mut changed = false;
    let Some(entities) = level.entities_in(&*host, min, max) else {
        return false;
    };
    for entity in entities {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        let Some(stack) = item.stack(&*host) else {
            continue;
        };
        if stack.count() == 0 {
            continue;
        }
        if !filter.keeps(&stack.item().id(&*host)) {
            // Converted to nothing: the stack is voided, the entity still
            // removed, as upstream kills it after converting.
            let _ = entity.discard(&mut *host);
            continue;
        }
        let max_stack = host
            .max_stack_size(stack.item())
            .unwrap_or(FALLBACK_MAX_STACK)
            .max(1);
        let existing: Vec<Option<DropStack>> = items
            .iter()
            .map(|slot| {
                slot.as_ref().map(|held| {
                    DropStack::new(&held.item().id(&*host), held.count(), held.damage())
                })
            })
            .collect();
        let key = DropStack::new(&stack.item().id(&*host), stack.count(), stack.damage());
        if !runtime::stores_whole(&existing, &key, max_stack) {
            continue;
        }
        let _ = store_drop(&*host, items, stack);
        let _ = entity.discard(&mut *host);
        changed = true;
    }
    changed
}

/// Sweep the falling blocks in a box into a machine's slots (upstream
/// `breakBlocks`' `FallingBlockEntity` branch): the carried `BlockState` names
/// a block, its item goes through the item converter, and the stack is stored
/// when the slots hold it whole - then the entity is removed. Upstream's
/// storage is unbounded, so it always stores and discards; the nine slots are
/// not, so a stack that cannot be stored whole stays in the world (the
/// item-entity sweep's recorded deviation). Returns whether a stack was
/// stored.
fn sweep_falling_blocks(
    host: &mut dyn ServerHost,
    level: LevelRef,
    items: &mut [Option<ItemStack>],
    min: [f64; 3],
    max: [f64; 3],
    filter: &Filter,
) -> bool {
    let mut changed = false;
    let Some(entities) = level.entities_in(&*host, min, max) else {
        return false;
    };
    for entity in entities {
        let Some(nbt) = entity.nbt(&mut *host) else {
            continue;
        };
        let Some(name) = falling_block_name(&nbt) else {
            continue;
        };
        let Some(block) = host.block_key(&name) else {
            continue;
        };
        let Some(item) = host.block_item(block) else {
            // `Block.asItem()` of a block with no item is air: nothing is
            // stored, and upstream discards the entity all the same.
            let _ = entity.discard(&mut *host);
            continue;
        };
        let id = item.id(&*host);
        if id == "minecraft:air" || !filter.keeps(&id) {
            // An empty stack, or one the converter voids: upstream stores
            // nothing and still kills the entity.
            let _ = entity.discard(&mut *host);
            continue;
        }
        let max_stack = host
            .max_stack_size(item)
            .unwrap_or(FALLBACK_MAX_STACK)
            .max(1);
        let existing: Vec<Option<DropStack>> = items
            .iter()
            .map(|slot| {
                slot.as_ref().map(|held| {
                    DropStack::new(&held.item().id(&*host), held.count(), held.damage())
                })
            })
            .collect();
        // One falling block carries one block: a single-item stack.
        let key = DropStack::new(&id, 1, 0);
        if !runtime::stores_whole(&existing, &key, max_stack) {
            continue;
        }
        let Some(stack) = ItemStack::new(item, 1) else {
            continue;
        };
        let _ = store_drop(&*host, items, stack);
        let _ = entity.discard(&mut *host);
        changed = true;
    }
    changed
}

/// The block id a falling block's carried `BlockState` names, read through the
/// pure shape rule: a bare block name (a default state), or a compound with
/// 26.3's `id` and/or the legacy `Name`.
fn falling_block_name(nbt: &Compound) -> Option<String> {
    let key = |name: &str| -> Vec<u16> { name.encode_utf16().collect() };
    let (_, state) = nbt
        .iter()
        .find(|(stored, _)| stored.0 == key("BlockState"))?;
    match state {
        Tag::String(name) => {
            let name = name.to_string_lossy();
            runtime::carried_block_id(runtime::CarriedState::Named(&name)).map(str::to_owned)
        }
        Tag::Compound(map) => {
            let field = |name: &str| -> Option<String> {
                match map.iter().find(|(stored, _)| stored.0 == key(name)) {
                    Some((_, Tag::String(value))) => Some(value.to_string_lossy()),
                    _ => None,
                }
            };
            let modern = field("id");
            let legacy = field("Name");
            runtime::carried_block_id(runtime::CarriedState::Compound {
                modern: modern.as_deref(),
                legacy: legacy.as_deref(),
            })
            .map(str::to_owned)
        }
        _ => None,
    }
}

/// Sweep the live experience orbs in a box into a machine's stored points
/// (the experience module): each orb is worth `value` once per merged orb
/// (`count`), upstream's `getValue()` sum corrected (see `runtime::orb_points`).
/// Returns the new stored total.
fn sweep_experience(
    host: &mut dyn ServerHost,
    level: LevelRef,
    min: [f64; 3],
    max: [f64; 3],
    stored: i32,
) -> i32 {
    let Some(dimension) = level.dimension().id(&*host) else {
        return stored;
    };
    let orbs = host.experience_orbs(&dimension, min, max);
    if orbs.is_empty() {
        return stored;
    }
    let worth: Vec<runtime::Orb> = orbs
        .iter()
        .map(|orb| runtime::Orb {
            value: orb.value,
            count: orb.count,
        })
        .collect();
    let points = runtime::add_exp(stored, runtime::sweep_points(&worth));
    for orb in &orbs {
        // The removal is queued for the level's departure sweep, so a later
        // sweep in this tick would read the orb again: make it worthless
        // first (this write is immediate), then discard it.
        let _ = host.set_experience_orb(&dimension, orb.id, Some(0), Some(1), None);
        if let Some(entity) = host.entity(orb.id) {
            let _ = entity.discard(&mut *host);
        }
    }
    points
}

/// Sweep the chest minecarts in a box into a machine's slots (upstream
/// `shouldRemoveMinecarts`): every cart's whole container goes through the
/// item converter, and only when the kept stacks all fit is anything stored -
/// then every slot is extracted inside a transaction and the cart discarded.
/// Emptied first: a discarded chest minecart still drops what it holds. A cart
/// the slots cannot hold whole stays in the world (upstream's storage is
/// unbounded - recorded deviation). Returns whether a cart was moved.
fn sweep_minecarts(
    host: &mut dyn ServerHost,
    level: LevelRef,
    items: &mut [Option<ItemStack>],
    min: [f64; 3],
    max: [f64; 3],
    filter: &Filter,
) -> bool {
    let mut changed = false;
    let Some(entities) = level.entities_in(&*host, min, max) else {
        return false;
    };
    for entity in entities {
        let Some(cart) = host.minecart(entity) else {
            continue;
        };
        if cart.kind(&*host) != Some(MinecartKind::Chest) {
            continue;
        }
        let Some(handler) = entity.capability(host, &ENTITY_ITEMS, ()) else {
            continue;
        };
        // Every non-empty slot, and the part of it the converter keeps.
        let mut contents = Vec::new();
        let mut kept = Vec::new();
        let mut stored = Vec::new();
        for index in 0..handler.size(host) {
            let Some(resource) = handler.resource(host, index) else {
                continue;
            };
            let amount = handler.amount(host, index);
            if amount == 0 {
                continue;
            }
            if filter.keeps(&resource.item().id(&*host)) {
                let max_stack = host
                    .max_stack_size(resource.item())
                    .unwrap_or(FALLBACK_MAX_STACK)
                    .max(1);
                kept.push(runtime::SweepDrop {
                    stack: DropStack::new(
                        &resource.item().id(&*host),
                        amount,
                        resource.as_stack().damage(),
                    ),
                    max_stack,
                });
                stored.push((resource.clone(), amount));
            }
            contents.push((index, resource, amount));
        }
        let existing: Vec<Option<DropStack>> = items
            .iter()
            .map(|slot| {
                slot.as_ref().map(|held| {
                    DropStack::new(&held.item().id(&*host), held.count(), held.damage())
                })
            })
            .collect();
        if runtime::minecart_plan(&existing, &kept).is_none() {
            continue;
        }
        for (resource, amount) in &stored {
            if let Some(stack) = resource.to_stack(*amount) {
                let _ = store_drop(&*host, items, stack);
            }
        }
        if !stored.is_empty() {
            changed = true;
        }
        let cleared = host
            .transaction(|host, tx| {
                let mut cleared = true;
                for (index, resource, amount) in &contents {
                    cleared &= handler.extract(host, tx, *index, resource, *amount) == *amount;
                }
                Ok::<bool, ()>(cleared)
            })
            .unwrap_or(false);
        if cleared {
            let _ = entity.discard(&mut *host);
            changed = true;
        }
    }
    changed
}

/// The command's success feedback, routed to its originating source (the player who typed
/// it, the console, a command block) as the command service does.
fn feedback(host: &mut dyn ServerHost, line: &str) {
    let _ = host.commands().feedback(Text::literal(line));
}

/// The `minecraft:block_entity_data` payload a broken quarry's item carries:
/// the block entity's saved compound tagged with its type id. Vanilla's
/// `TypedEntityData.loadInto` loads a payload only when its `id` names the
/// block entity it is placed as, so the tag is what makes the restore apply.
fn carried_payload(saved: &Compound) -> Compound {
    let mut payload = saved.clone();
    payload.insert("id".into(), Tag::String(QUARRY_TYPE_ID.into()));
    payload
}

/// The component patch that saves a broken quarry's block entity onto its item.
fn save_to_item_patch(saved: &Compound) -> Compound {
    let mut patch = Compound::new();
    patch.insert(
        BLOCK_ENTITY_DATA.into(),
        Tag::Compound(carried_payload(saved)),
    );
    patch
}

/// The quarry: its block entity (ticking, nine slots) and its commands.
struct Quarry;

// A block entity Part is also the block's Part (the same type answers both),
// so the trait bound needs an implementation; the block's own hooks come from
// the block-part table, where [`QuarryBlockPart`] is registered separately
// (block_entity_part only feeds the block entity dispatch).
#[mod_api::horizon_part]
impl BlockPart for Quarry {}

/// The placer's yaw for [`runtime::placement_facing`]: a player's view yaw, or
/// 0.0 for a non-player directional placer (upstream `BlockPlaceContext`
/// `getHorizontalDirection` reads north when there is no player).
fn placement_yaw(context: &mod_api::PlacementContext) -> f32 {
    context.yaw
}

/// The quarry block's own Part: the placement facing. Block hooks dispatch from
/// the block-part table (`Registrar::block_part`), a different table from the
/// block entity one the ticking [`Quarry`] Part lives in.
struct QuarryBlockPart;

#[mod_api::horizon_part]
impl BlockPart for QuarryBlockPart {
    /// Upstream `QuarryBlock.getStateForPlacement`: the placed quarry faces the
    /// placer (the opposite of their horizontal view direction), north for a
    /// placer without one (a dispenser's context). `/setblock` names the state
    /// itself and never asks this hook.
    fn state_for_placement(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<mod_api::BlockState>> {
        if level.state_block(event.state) != Some(QUARRY) {
            return None;
        }
        let facing = runtime::placement_facing(placement_yaw(event.context)).name();
        Some(Some(level.state_with_property(
            event.state,
            "facing",
            facing,
        )?))
    }
}

/// The quarry item's placement notice: vanilla has already merged the carried
/// `minecraft:block_entity_data` into the new block entity, so this writes the
/// restored state back through this build's clamps (the energy to the capacity
/// the restored enchantment levels allow, the tick fields into their ranges) -
/// the same clamps a running machine's reads apply.
struct QuarryItemPart;

#[mod_api::horizon_part]
impl ItemPart for QuarryItemPart {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(level) = in_place_level(host) else {
            return;
        };
        let Some(entity) = quarry_at(&*host, level, event.pos) else {
            return;
        };
        let Some(mut data) = entity.data(&*host) else {
            return;
        };
        // The merged payload can hold values this build never writes (another
        // version's save, or a hand-written /data merge): write the state back
        // through the same clamps a fresh read applies (the energy to the
        // capacity the restored enchantments allow, the tick fields into their
        // ranges).
        let mining = read_mining(&data);
        write_mining(&mut data, &mining);
        let _ = entity.replace_data(host, data);
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Quarry {
    /// The quarry ticks on the server (`EntityBlock.getTicker`).
    fn block_entity_ticks(&self, _host: &dyn mod_api::Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        quarry_tick(host, event);
    }

    /// The quarry menu's screen, for this block's menu only: upstream's
    /// module-screen geometry laid over the nine slots.
    fn screen(&self, _host: &dyn mod_api::Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        (event.block == QUARRY).then(screen_layout)
    }
}

/// The flexible marker item's placement notice: upstream
/// `FlexibleMarkerBlock.setPlacedBy` stores the placer's own direction
/// (`Direction.fromYRot(head yaw)`, not the quarry's opposite) and initialises
/// the marker's box from it.
struct FlexibleMarkerItemPart;

#[mod_api::horizon_part]
impl ItemPart for FlexibleMarkerItemPart {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(level) = in_place_level(host) else {
            return;
        };
        if block_id(&*host, level, event.pos).as_deref() != Some(FLEXIBLE_MARKER) {
            return;
        }
        let direction = event
            .placer
            .and_then(|placer| placer.entity().head_yaw(&*host))
            .map(marker_direction)
            .unwrap_or(Facing::South);
        let Some(entity) = host.block_entity(level, event.pos) else {
            return;
        };
        let Some(mut data) = entity.data(&*host) else {
            return;
        };
        let bounds = FlexibleBounds::init(event.pos, direction);
        write_flexible(&mut data, &bounds);
        let _ = entity.replace_data(host, data);
    }
}

/// The chunk marker item's placement notice: upstream
/// `ChunkMarkerBlock.setPlacedBy` turns the placer's head yaw into the box's
/// two axis directions and initialises the span and Y from the marker.
struct ChunkMarkerItemPart;

#[mod_api::horizon_part]
impl ItemPart for ChunkMarkerItemPart {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(level) = in_place_level(host) else {
            return;
        };
        if block_id(&*host, level, event.pos).as_deref() != Some(CHUNK_MARKER) {
            return;
        }
        let yaw = event
            .placer
            .and_then(|placer| placer.entity().head_yaw(&*host))
            .unwrap_or(0.0);
        let (x, z) = chunk_directions(yaw);
        let Some(entity) = host.block_entity(level, event.pos) else {
            return;
        };
        let Some(mut data) = entity.data(&*host) else {
            return;
        };
        let bounds = ChunkBounds::init(event.pos, x, z);
        write_chunk_bounds(&mut data, &bounds);
        let _ = entity.replace_data(host, data);
    }
}

/// The advanced quarry's block entity Part: the server tick.
struct AdvQuarry;

// The same type answers the block-part table, which only feeds the block
// entity dispatch (as with [`Quarry`]).
#[mod_api::horizon_part]
impl BlockPart for AdvQuarry {}

/// The advanced quarry block's own Part: the placement facing, upstream
/// `AdvQuarryBlock.getStateForPlacement`.
struct AdvQuarryBlockPart;

#[mod_api::horizon_part]
impl BlockPart for AdvQuarryBlockPart {
    fn state_for_placement(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<mod_api::BlockState>> {
        if level.state_block(event.state) != Some(ADV_QUARRY) {
            return None;
        }
        let facing = runtime::placement_facing(placement_yaw(event.context)).name();
        Some(Some(level.state_with_property(
            event.state,
            "facing",
            facing,
        )?))
    }
}

/// The advanced quarry item's placement notice: upstream
/// `AdvQuarryBlock.setPlacedBy` switches the work config to no-auto-start
/// (its screen asks before starting) and sets the placement area; the
/// first-tick init writes the same chunk area for a `/setblock` machine.
struct AdvQuarryItemPart;

#[mod_api::horizon_part]
impl ItemPart for AdvQuarryItemPart {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(level) = in_place_level(host) else {
            return;
        };
        if block_id(&*host, level, event.pos).as_deref() != Some(ADV_QUARRY) {
            return;
        }
        let Some(entity) = host.block_entity(level, event.pos) else {
            return;
        };
        let Some(mut data) = entity.data(&*host) else {
            return;
        };
        put(&mut data, "wcStart", 0);
        let _ = entity.replace_data(host, data);
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for AdvQuarry {
    fn block_entity_ticks(&self, _host: &dyn mod_api::Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        adv_tick(host, event);
    }
}

/// The advanced pump's block entity Part: the server tick.
struct AdvPump;

// The same type answers the block-part table, which only feeds the block
// entity dispatch (as with [`Quarry`]).
#[mod_api::horizon_part]
impl BlockPart for AdvPump {}

#[mod_api::horizon_part]
impl BlockEntityPart for AdvPump {
    fn block_entity_ticks(&self, _host: &dyn mod_api::Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        adv_pump_tick(host, event);
    }
}

#[derive(Default)]
struct Mod;
#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Declare the quarry's block entity, held by its block, with the FE buffer and the nine
    /// slots the game's default capabilities give it.
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let block = r.block_key(QUARRY);
        let kind = r.block_entity_type(QUARRY_TYPE).blocks(&[QUARRY]).build();
        let _ = r.block_entity_part(&kind, Quarry);
        // The block's own hooks (placement facing) come from the block-part
        // table; block_entity_part only feeds the block entity dispatch.
        r.block_part(block, QuarryBlockPart);
        // The quarry item hears its own placement (the carried-data clamp),
        // and its key is kept for `block_drops`, which has no item registry.
        let item = r.item_key(QUARRY);
        let _ = QUARRY_ITEM.set(item);
        r.item_part(item, QuarryItemPart);
        // The flexible marker's block entity holds its oriented box, and its
        // item's placement seeds the box from the placer's direction.
        let flexible_kind = r
            .block_entity_type(FLEXIBLE_TYPE)
            .blocks(&[FLEXIBLE_MARKER])
            .build();
        let _ = flexible_kind;
        let flexible_item = r.item_key(FLEXIBLE_MARKER);
        r.item_part(flexible_item, FlexibleMarkerItemPart);
        // The chunk marker's block entity holds its own chunk rectangle, and
        // its item's placement seeds the directions from the placer's head.
        let chunk_kind = r
            .block_entity_type(CHUNK_TYPE)
            .blocks(&[CHUNK_MARKER])
            .build();
        let _ = chunk_kind;
        let chunk_item = r.item_key(CHUNK_MARKER);
        r.item_part(chunk_item, ChunkMarkerItemPart);
        // The advanced quarry: its own block entity, 50,000 FE buffer, nine
        // storage slots and placement facing. Its screen is not ported (the
        // pin's menu type needs machine slots upstream's container has none
        // of), so its container declares no menu.
        let adv_block = r.block_key(ADV_QUARRY);
        let adv_kind = r.block_entity_type(ADV_TYPE).blocks(&[ADV_QUARRY]).build();
        let _ = r.block_entity_part(&adv_kind, AdvQuarry);
        r.block_part(adv_block, AdvQuarryBlockPart);
        let adv_item = r.item_key(ADV_QUARRY);
        r.item_part(adv_item, AdvQuarryItemPart);
        r.block_energy(&adv_block, adv_buffer());
        r.block_container(&adv_block, adv_container());
        // The advanced quarry's tank: the pump's bounded tank shape, where the
        // machine stores what its column, edge and clean-up drains remove
        // (upstream's unbounded MachineStorage fluid half - recorded deviation).
        r.block_fluids(&adv_block, one_tank(TANK_CAPACITY));
        // The advanced pump: its own block entity, 1024 FE buffer and fluid
        // tank. Its screen is not ported (the pin's menu type needs machine
        // slots upstream's module container has none of).
        let pump_block = r.block_key(ADV_PUMP);
        let pump_kind = r
            .block_entity_type(ADV_PUMP_TYPE)
            .blocks(&[ADV_PUMP])
            .build();
        let _ = r.block_entity_part(&pump_kind, AdvPump);
        r.block_energy(&pump_block, adv_pump_buffer());
        r.block_fluids(&pump_block, adv_pump_tanks());
        // The quarry holds its own chunk through this controller while it
        // works (upstream QuarryChunkLoader); `validates` asks the
        // `validate_tickets` hook to drop a saved ticket whose machine is gone.
        let controller = r.register_ticket_controller("quarry", true);
        let _ = TICKET_CONTROLLER.set(controller);
        r.block_energy(&block, buffer());
        r.block_container(&block, container());
        // A broken quarry keeps its nine slots: upstream moves the storage onto
        // the item (collectImplicitComponents) instead of scattering it, so the
        // engine must not spill the container beside the payload that carries it.
        r.block_container_keeps_contents(&block);
        // The pump's tank: one 16-bucket tank, reached from every face.
        r.block_fluids(&block, one_tank(TANK_CAPACITY));
    }

    /// Drop a saved chunk ticket whose machine is gone (NeoForge's
    /// `LoadingValidationCallback`): a quarry that was broken while it held its
    /// chunk leaves its ticket in the world's saved data, and the quarry block
    /// at the ticket's owner position no longer exists when the level loads.
    /// Only this mod's controller is looked at, and only a position we can
    /// positively see is pruned - an unavailable level keeps its tickets for
    /// the next load.
    fn validate_tickets(&self, host: &mut dyn ServerHost, event: &mut ValidateTicketsEvent<'_>) {
        let Some(controller) = TICKET_CONTROLLER.get().copied() else {
            return;
        };
        if event.controller != controller {
            return;
        }
        let dimension = event.dimension;
        let Some(level) = host
            .levels()
            .list_levels()
            .into_iter()
            .find(|level| level.dimension().id(&*host).as_deref() == Some(dimension))
        else {
            return;
        };
        for (pos, _) in event.validation.block_tickets() {
            if quarry_at(&*host, level, pos).is_none() && adv_pump_at(&*host, level, pos).is_none()
            {
                event.validation.remove_block_tickets(pos);
            }
        }
    }

    /// A broken quarry's item carries its block entity: the quarry drop gets
    /// the saved compound as vanilla's `minecraft:block_entity_data` (what
    /// upstream's `collectImplicitComponents` moves onto the item), so placing
    /// it back restores the FE, the inventory, the area and the mining state.
    /// The hook runs inside the level's write with a read-only level host: the
    /// saved data is read here, and the item it goes on was resolved in
    /// `register`.
    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        if level.state_block(event.state) != Some(QUARRY) {
            return Flow::Continue;
        }
        let Some(item) = QUARRY_ITEM.get() else {
            return Flow::Continue;
        };
        let Some(entity) = event.block_entity else {
            return Flow::Continue;
        };
        let Some(saved) = level.block_entity_data(entity) else {
            return Flow::Continue;
        };
        let patch = save_to_item_patch(&saved);
        for drop in event.drops.iter_mut() {
            if drop.stack.item() == *item {
                let _ = drop.stack.apply_components(&patch);
            }
        }
        Flow::Continue
    }

    /// A right click on the quarry opens its menu. The engine's own plain-click
    /// path does not open a mod block's content menu at this pin (measured on
    /// bibliocraft; the cookingforblockheads precedent), so the mod asks for its
    /// own menu through the player handle, as a block's `getMenuProvider` would.
    /// Both sides consume the click on the quarry so a held item is not used
    /// behind the menu; only the server opens it, and a refused open leaves the
    /// click to the game.
    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        if event.cancelled {
            return Flow::Continue;
        }
        let click = event.click;
        if click.hand != Hand::Main {
            return Flow::Continue;
        }
        let open = match host {
            HostSide::Server(server) => {
                let Some(level) = server.level(server.dimension()) else {
                    return Flow::Continue;
                };
                let Some(block) = level.block(&*server, click.pos) else {
                    return Flow::Continue;
                };
                if block.id(&*server) != QUARRY {
                    return Flow::Continue;
                }
                let Some(entity) = server.block_entity(level, click.pos) else {
                    return Flow::Continue;
                };
                let Some(player) = server.player(click.player) else {
                    return Flow::Continue;
                };
                player.open_menu(server, entity).unwrap_or(false)
            }
            HostSide::Client(client) => {
                let Some(level) = client.level(client.dimension()) else {
                    return Flow::Continue;
                };
                let Some(block) = level.block(&*client, click.pos) else {
                    return Flow::Continue;
                };
                block.id(&*client) == QUARRY
            }
        };
        if !open {
            return Flow::Continue;
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    /// A player's break has removed a block: when it was one of the advanced
    /// pump's placeholders, remove its connected chain now, as upstream's
    /// `SoftBlock.onRemove` schedules `ChainBreakTask`. The whole chain runs in
    /// bounded steps (upstream reschedules the rest over ticks; a broken cell
    /// has no block entity to persist a frontier in). Level-side removals (an
    /// explosion, another machine's write) have no writable post-removal
    /// surface at this pin - the recorded deviation.
    fn player_destroyed_block(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerDestroyedBlockEvent,
    ) {
        let Some(text) = host.block_state_string(event.state) else {
            return;
        };
        if runtime::state_block_name(&text) != SOFT_BLOCK {
            return;
        }
        let Some(player) = host.players().acting_player() else {
            return;
        };
        let Some(level) = player.level(&*host) else {
            return;
        };
        let removed = runtime::soft_chain_all(
            event.pos,
            |cell| block_id(&*host, level, cell).as_deref() == Some(SOFT_BLOCK),
            LEFTOVER_BUDGET,
        );
        for cell in removed {
            let _ = level.remove_block(&mut *host, cell, false);
        }
    }

    /// `/quarryplus info|energy|area`.
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event
            .commands
            .push(Command::new("quarryplus info <pos:block_pos>"));
        event.commands.push(Command::op(
            "quarryplus energy <amount:integer> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "quarryplus area <pos:block_pos> <radius:integer> <depth:integer>",
            2,
        ));
        event
            .commands
            .push(Command::op("quarryplus link <pos:block_pos>", 2));
        event.commands.push(Command::op(
            "quarryplus enchant <eff:integer> <unb:integer> <fort:integer> <silk:integer> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "quarryplus pump <enabled:integer> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "quarryplus bedrock <enabled:integer> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "quarryplus repeat <stack:integer> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "quarryplus filter <pos:block_pos> <id:text>",
            2,
        ));
        event.commands.push(Command::op(
            "quarryplus exp <enabled:integer> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "quarryplus minecart <enabled:integer> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "quarryplus flexible <movable:word> <amount:integer> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "quarryplus chunk <size:integer> <miny:integer> <maxy:integer> <pos:block_pos>",
            2,
        ));
        event
            .commands
            .push(Command::op("quarryplus chunks <pos:block_pos>", 2));
        event.commands.push(Command::op(
            "quarryplus floor <y:integer> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "quarryplus advpump <frame:integer> <delete:integer> <downward:integer> <pos:block_pos>",
            2,
        ));
    }

    /// Run the `/quarryplus` commands a player types.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let invocation = event.command;
        let literals: Vec<&str> = invocation.literals.iter().map(String::as_str).collect();
        let Some(CommandArgumentValue::BlockPos(pos)) = invocation.argument("pos") else {
            return Flow::Continue;
        };
        let pos = *pos;
        let Some(level) = host
            .levels()
            .list_levels()
            .into_iter()
            .find(|level| level.dimension() == invocation.dimension)
        else {
            return Flow::Continue;
        };
        match literals.as_slice() {
            ["quarryplus", "info"] => {
                if !may_read(&*host, event.source, level, pos) {
                    feedback(
                        host,
                        &format!(
                            "You must be an operator or within {INSPECT_RANGE:.0} blocks of the quarry."
                        ),
                    );
                    return Flow::Cancel;
                }
                let Some(entity) = quarry_at(&*host, level, pos) else {
                    if let Some(entity) = adv_at(&*host, level, pos) {
                        let Some(data) = entity.data(&*host) else {
                            feedback(host, "No Quarry there.");
                            return Flow::Cancel;
                        };
                        let area = read_area(&data).unwrap_or_else(|| {
                            Area::default_at(pos, DEFAULT_RADIUS, DEFAULT_DEPTH)
                        });
                        let mining = read_adv_mining(&data);
                        let capacity = adv_capacity(int(&data, "enchEff").unwrap_or(0));
                        let inventory = inventory_summary(&slots_of(&*host, entity), &*host);
                        let cleaned = int(&data, "cleaned").unwrap_or(0).max(0);
                        let tank = read_tank(&data, TANK_CAPACITY);
                        feedback(
                            host,
                            &adv_info_line(&area, &mining, capacity, &inventory, cleaned, &tank),
                        );
                        return Flow::Cancel;
                    }
                    if let Some(entity) = adv_pump_at(&*host, level, pos) {
                        let Some(data) = entity.data(&*host) else {
                            feedback(host, "No Quarry there.");
                            return Flow::Cancel;
                        };
                        let capacity =
                            runtime::adv_pump_capacity(int(&data, "enchEff").unwrap_or(0));
                        let energy = int(&data, "energy").unwrap_or(0).clamp(0, capacity);
                        let tank = read_tank(&data, runtime::ADV_PUMP_FLUID_CAPACITY);
                        feedback(host, &adv_pump_info_line(energy, capacity, &tank));
                        return Flow::Cancel;
                    }
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let Some(data) = entity.data(&*host) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let area = read_area(&data)
                    .unwrap_or_else(|| Area::default_at(pos, DEFAULT_RADIUS, DEFAULT_DEPTH));
                let mining = read_mining(&data);
                let inventory = inventory_summary(&slots_of(&*host, entity), &*host);
                let pump = pump_enabled(&data).then(|| read_tank(&data, TANK_CAPACITY));
                feedback(
                    host,
                    &info_line(
                        &area,
                        &mining,
                        capacity_for(ench_of(&data).efficiency),
                        &inventory,
                        pump.as_ref(),
                        read_filter(&data).len(),
                        exp_enabled(&data).then(|| stored_exp(&data)),
                    ),
                );
            }
            ["quarryplus", "energy"] => {
                let Some(CommandArgumentValue::Integer(amount)) = invocation.argument("amount")
                else {
                    feedback(host, "The energy must be a whole number.");
                    return Flow::Cancel;
                };
                let Some(entity) = quarry_at(&*host, level, pos) else {
                    if let Some(entity) = adv_at(&*host, level, pos) {
                        let Some(mut data) = entity.data(&*host) else {
                            feedback(host, "No Quarry there.");
                            return Flow::Cancel;
                        };
                        let capacity = adv_capacity(int(&data, "enchEff").unwrap_or(0));
                        let energy = (*amount).clamp(0, capacity);
                        put(&mut data, "energy", energy);
                        if entity.replace_data(host, data).is_err() {
                            feedback(host, "No Quarry there.");
                            return Flow::Cancel;
                        }
                        feedback(
                            host,
                            &format!("Adv Quarry energy set to {energy}/{capacity} FE."),
                        );
                        return Flow::Cancel;
                    }
                    if let Some(entity) = adv_pump_at(&*host, level, pos) {
                        let Some(mut data) = entity.data(&*host) else {
                            feedback(host, "No Quarry there.");
                            return Flow::Cancel;
                        };
                        let capacity =
                            runtime::adv_pump_capacity(int(&data, "enchEff").unwrap_or(0));
                        let energy = (*amount).clamp(0, capacity);
                        put(&mut data, "energy", energy);
                        if entity.replace_data(host, data).is_err() {
                            feedback(host, "No Quarry there.");
                            return Flow::Cancel;
                        }
                        feedback(
                            host,
                            &format!("Adv Pump energy set to {energy}/{capacity} FE."),
                        );
                        return Flow::Cancel;
                    }
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let Some(mut data) = entity.data(&*host) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let capacity = capacity_for(int(&data, "enchEff").unwrap_or(0));
                let energy = (*amount).clamp(0, capacity);
                put(&mut data, "energy", energy);
                if entity.replace_data(host, data).is_err() {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                }
                feedback(
                    host,
                    &format!("Quarry energy set to {energy}/{capacity} FE."),
                );
            }
            ["quarryplus", "area"] => {
                let (
                    Some(CommandArgumentValue::Integer(radius)),
                    Some(CommandArgumentValue::Integer(depth)),
                ) = (invocation.argument("radius"), invocation.argument("depth"))
                else {
                    feedback(host, "The radius and depth must be whole numbers.");
                    return Flow::Cancel;
                };
                let Some(entity) = quarry_at(&*host, level, pos) else {
                    if let Some(entity) = adv_at(&*host, level, pos) {
                        let Some(mut data) = entity.data(&*host) else {
                            feedback(host, "No Quarry there.");
                            return Flow::Cancel;
                        };
                        let area = Area::default_at(pos, *radius, *depth);
                        let mining = read_adv_mining(&data);
                        write_area(&mut data, &area);
                        put(&mut data, "adopted", 1);
                        // A fresh dig: the clean-up walk and its count start over.
                        put(&mut data, "cleanCursor", -1);
                        put(&mut data, "cleaned", 0);
                        // The screen's Start button: a command-set area starts
                        // immediately and owes no frame construction.
                        put(&mut data, "wcStart", 1);
                        put(&mut data, "frame_pending", 0);
                        put(&mut data, "framed", 1);
                        put(&mut data, "search", 0);
                        write_mining(
                            &mut data,
                            &Mining {
                                energy: mining.energy,
                                ..Mining::default()
                            },
                        );
                        if entity.replace_data(host, data).is_err() {
                            feedback(host, "No Quarry there.");
                            return Flow::Cancel;
                        }
                        feedback(
                            host,
                            &format!("Adv Quarry area set to {} columns.", adv_footprint(&area)),
                        );
                        return Flow::Cancel;
                    }
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let Some(mut data) = entity.data(&*host) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let area = Area::default_at(pos, *radius, *depth);
                let mining = read_mining(&data);
                write_area(&mut data, &area);
                put(&mut data, "adopted", 1);
                // Command-set areas owe no frame construction this slice, and the
                // pump derives the frame from the dig box itself (a stale
                // placement/adoption frame would misplace the chain's XZ bounds).
                put(&mut data, "frame_pending", 0);
                put(&mut data, "framed", 1);
                store_frame_bounds(&mut data, &frame_bounds_of(&area));
                write_mining(
                    &mut data,
                    &Mining {
                        energy: mining.energy,
                        ..Mining::default()
                    },
                );
                if entity.replace_data(host, data).is_err() {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                }
                feedback(host, &format!("Quarry area set to {} blocks.", area.len()));
            }
            ["quarryplus", "link"] => {
                // `pos` names a marker. A normal marker's link set mirrors
                // upstream's tryConnect (nearest marker on each axis, then the
                // far corner); a flexible marker links its own saved box. The
                // quarry adopted is a horizontal neighbour of a linked marker.
                // Recorded deviations from upstream: the fallback route does not
                // consume the markers (first-tick adoption does), and a
                // flexible marker's box is read from its block entity.
                let id = block_id(&*host, level, pos);
                let (link, area) = if id.as_deref() == Some(FLEXIBLE_MARKER) {
                    let Some((_, bounds)) = flexible_at(&*host, level, pos) else {
                        feedback(host, "No flexible marker there.");
                        return Flow::Cancel;
                    };
                    let Some(area) = dig_interior(bounds.min, bounds.max) else {
                        feedback(host, "The flexible marker bounds no dig area.");
                        return Flow::Cancel;
                    };
                    (vec![pos], area)
                } else if id.as_deref() == Some(MARKER) {
                    let x_marker = scan_marker(&*host, level, pos, 0);
                    let z_marker = scan_marker(&*host, level, pos, 2);
                    let corner = x_marker
                        .and_then(|x| scan_marker(&*host, level, x, 2))
                        .or_else(|| z_marker.and_then(|z| scan_marker(&*host, level, z, 0)));
                    let (Some(x_marker), Some(z_marker)) = (x_marker, z_marker) else {
                        feedback(host, "Marker link failed: markers are needed on both axes.");
                        return Flow::Cancel;
                    };
                    let mut link = vec![pos, x_marker, z_marker];
                    if let Some(corner) = corner {
                        link.push(corner);
                    }
                    let Some(area) = marker_bounds(&link) else {
                        feedback(host, "The markers bound no dig area.");
                        return Flow::Cancel;
                    };
                    (link, area)
                } else {
                    feedback(host, "No Marker there.");
                    return Flow::Cancel;
                };
                let found = link.iter().find_map(|marker| {
                    [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
                        .iter()
                        .filter_map(|d| {
                            let at = [marker[0] + d[0], marker[1] + d[1], marker[2] + d[2]];
                            quarry_at(&*host, level, at).map(|entity| (at, entity))
                        })
                        .next()
                });
                let Some((_, entity)) = found else {
                    feedback(host, "No Quarry next to the markers.");
                    return Flow::Cancel;
                };
                let Some(mut data) = entity.data(&*host) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let mining = read_mining(&data);
                write_area(&mut data, &area);
                put(&mut data, "adopted", 1);
                // Command-set areas owe no frame construction this slice; the
                // pump derives the frame from the dig box itself.
                put(&mut data, "frame_pending", 0);
                put(&mut data, "framed", 1);
                store_frame_bounds(&mut data, &frame_bounds_of(&area));
                write_mining(
                    &mut data,
                    &Mining {
                        energy: mining.energy,
                        ..Mining::default()
                    },
                );
                if entity.replace_data(host, data).is_err() {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                }
                feedback(
                    host,
                    &format!(
                        "Quarry linked to {} markers: {} blocks.",
                        link.len(),
                        area.len()
                    ),
                );
            }
            ["quarryplus", "enchant"] => {
                let (
                    Some(CommandArgumentValue::Integer(eff)),
                    Some(CommandArgumentValue::Integer(unb)),
                    Some(CommandArgumentValue::Integer(fort)),
                    Some(CommandArgumentValue::Integer(silk)),
                ) = (
                    invocation.argument("eff"),
                    invocation.argument("unb"),
                    invocation.argument("fort"),
                    invocation.argument("silk"),
                )
                else {
                    feedback(host, "The enchantment levels must be whole numbers.");
                    return Flow::Cancel;
                };
                let eff = (*eff).clamp(0, 255);
                let unb = (*unb).clamp(0, 255);
                let fort = (*fort).clamp(0, 255);
                let silk = (*silk).clamp(0, 255);
                if let Some(entity) = adv_pump_at(&*host, level, pos) {
                    let Some(mut data) = entity.data(&*host) else {
                        feedback(host, "No Quarry there.");
                        return Flow::Cancel;
                    };
                    put(&mut data, "enchEff", eff);
                    put(&mut data, "enchUnb", unb);
                    put(&mut data, "enchFort", fort);
                    put(&mut data, "enchSilk", silk);
                    let capacity = runtime::adv_pump_capacity(eff);
                    let energy = int(&data, "energy").unwrap_or(0).clamp(0, capacity);
                    put(&mut data, "energy", energy);
                    if entity.replace_data(host, data).is_err() {
                        feedback(host, "No Quarry there.");
                        return Flow::Cancel;
                    }
                    feedback(
                        host,
                        &format!(
                            "Adv Pump enchanted: efficiency {eff}, unbreaking {unb}, fortune {fort}, silk touch {silk}."
                        ),
                    );
                    return Flow::Cancel;
                }
                let Some(entity) = quarry_at(&*host, level, pos) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let Some(mut data) = entity.data(&*host) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                put(&mut data, "enchEff", eff);
                put(&mut data, "enchUnb", unb);
                put(&mut data, "enchFort", fort);
                put(&mut data, "enchSilk", silk);
                let energy = int(&data, "energy")
                    .unwrap_or(0)
                    .clamp(0, capacity_for(eff));
                put(&mut data, "energy", energy);
                if entity.replace_data(host, data).is_err() {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                }
                feedback(
                    host,
                    &format!(
                        "Quarry enchanted: efficiency {eff}, unbreaking {unb}, fortune {fort}, silk touch {silk}."
                    ),
                );
            }
            ["quarryplus", "pump"] => {
                let Some(CommandArgumentValue::Integer(enabled)) = invocation.argument("enabled")
                else {
                    feedback(host, "The pump switch must be a whole number.");
                    return Flow::Cancel;
                };
                let Some(entity) = quarry_at(&*host, level, pos) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let Some(mut data) = entity.data(&*host) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let on = *enabled != 0;
                put(&mut data, "pump", i32::from(on));
                if entity.replace_data(host, data).is_err() {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                }
                feedback(
                    host,
                    if on {
                        "Quarry pump module: on."
                    } else {
                        "Quarry pump module: off."
                    },
                );
            }
            ["quarryplus", "bedrock"] => {
                let Some(CommandArgumentValue::Integer(enabled)) = invocation.argument("enabled")
                else {
                    feedback(host, "The bedrock switch must be a whole number.");
                    return Flow::Cancel;
                };
                let Some(entity) = quarry_at(&*host, level, pos) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let Some(mut data) = entity.data(&*host) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let on = *enabled != 0;
                put(&mut data, "bedrock", i32::from(on));
                if entity.replace_data(host, data).is_err() {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                }
                feedback(
                    host,
                    if on {
                        "Quarry bedrock module: on."
                    } else {
                        "Quarry bedrock module: off."
                    },
                );
            }
            ["quarryplus", "repeat"] => {
                let Some(CommandArgumentValue::Integer(stack)) = invocation.argument("stack")
                else {
                    feedback(host, "The repeat stack must be a whole number.");
                    return Flow::Cancel;
                };
                let Some(entity) = quarry_at(&*host, level, pos) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let Some(mut data) = entity.data(&*host) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let stack = (*stack).clamp(0, runtime::MAX_REPEAT_STACK);
                put(&mut data, "repeat", stack);
                if entity.replace_data(host, data).is_err() {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                }
                feedback(
                    host,
                    &format!(
                        "Quarry repeat module: stack {stack}, {} actions per tick.",
                        repeat_count(stack)
                    ),
                );
            }
            ["quarryplus", "filter"] => {
                let Some(CommandArgumentValue::String(id)) = invocation.argument("id") else {
                    feedback(host, "The filter entry must be an item id.");
                    return Flow::Cancel;
                };
                let Ok(identifier) = Identifier::parse(id) else {
                    feedback(host, &format!("Unknown item '{id}'."));
                    return Flow::Cancel;
                };
                let canonical = identifier.to_string();
                if host.item_key(&identifier).is_none() {
                    feedback(host, &format!("Unknown item '{id}'."));
                    return Flow::Cancel;
                }
                let Some(entity) = quarry_at(&*host, level, pos) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let Some(mut data) = entity.data(&*host) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let mut filter = read_filter(&data);
                let held = filter.contains(&canonical);
                let now = filter.toggle(&canonical);
                if !held && !now {
                    feedback(
                        host,
                        &format!("The filter holds {} items already.", filter.len()),
                    );
                    return Flow::Cancel;
                }
                write_filter(&mut data, &filter);
                if entity.replace_data(host, data).is_err() {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                }
                feedback(
                    host,
                    &format!(
                        "Quarry filter module: {canonical} {}, {} item(s).",
                        if now { "added" } else { "removed" },
                        filter.len()
                    ),
                );
            }
            ["quarryplus", "exp"] => {
                let Some(CommandArgumentValue::Integer(enabled)) = invocation.argument("enabled")
                else {
                    feedback(host, "The experience switch must be a whole number.");
                    return Flow::Cancel;
                };
                let Some(entity) = quarry_at(&*host, level, pos) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let Some(mut data) = entity.data(&*host) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let on = *enabled != 0;
                put(&mut data, "exp", i32::from(on));
                if entity.replace_data(host, data).is_err() {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                }
                feedback(
                    host,
                    if on {
                        "Quarry experience module: on."
                    } else {
                        "Quarry experience module: off."
                    },
                );
            }
            ["quarryplus", "minecart"] => {
                let Some(CommandArgumentValue::Integer(enabled)) = invocation.argument("enabled")
                else {
                    feedback(host, "The minecart switch must be a whole number.");
                    return Flow::Cancel;
                };
                let Some(entity) = quarry_at(&*host, level, pos) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let Some(mut data) = entity.data(&*host) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let on = *enabled != 0;
                put(&mut data, "minecart", i32::from(on));
                if entity.replace_data(host, data).is_err() {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                }
                feedback(
                    host,
                    if on {
                        "Quarry minecart sweep: on."
                    } else {
                        "Quarry minecart sweep: off."
                    },
                );
            }
            ["quarryplus", "flexible"] => {
                let (
                    Some(CommandArgumentValue::String(movable)),
                    Some(CommandArgumentValue::Integer(amount)),
                ) = (
                    invocation.argument("movable"),
                    invocation.argument("amount"),
                )
                else {
                    feedback(
                        host,
                        "The movable and amount must be a name and a whole number.",
                    );
                    return Flow::Cancel;
                };
                let Some(movable) = Movable::from_name(movable) else {
                    feedback(
                        host,
                        "Unknown movable. Use up, left, forward, right or down.",
                    );
                    return Flow::Cancel;
                };
                let Some((entity, mut bounds)) = flexible_at(&*host, level, pos) else {
                    feedback(host, "No flexible marker there.");
                    return Flow::Cancel;
                };
                let Some(mut data) = entity.data(&*host) else {
                    feedback(host, "No flexible marker there.");
                    return Flow::Cancel;
                };
                let (min_y, max_y) = level
                    .dimension_type(&*host)
                    .map(|dim| (dim.min_y, dim.min_y + dim.height))
                    .unwrap_or((i32::MIN, i32::MAX));
                bounds.move_by(pos, movable, *amount, FLEXIBLE_RANGE, min_y, max_y);
                write_flexible(&mut data, &bounds);
                if entity.replace_data(host, data).is_err() {
                    feedback(host, "No flexible marker there.");
                    return Flow::Cancel;
                }
                // The flexible marker's GUI sends exactly this move to the server
                // (FlexibleMarkerMessage); this command is its representation
                // (the marker menu has no machine slot the pin's menu type could
                // hold, see notes).
                feedback(
                    host,
                    &format!(
                        "Flexible marker: min ({}, {}, {}), max ({}, {}, {}), direction {}.",
                        bounds.min[0],
                        bounds.min[1],
                        bounds.min[2],
                        bounds.max[0],
                        bounds.max[1],
                        bounds.max[2],
                        bounds.direction.name()
                    ),
                );
            }
            ["quarryplus", "chunk"] => {
                let (
                    Some(CommandArgumentValue::Integer(size)),
                    Some(CommandArgumentValue::Integer(min_y)),
                    Some(CommandArgumentValue::Integer(max_y)),
                ) = (
                    invocation.argument("size"),
                    invocation.argument("miny"),
                    invocation.argument("maxy"),
                )
                else {
                    feedback(host, "The size and Y bounds must be whole numbers.");
                    return Flow::Cancel;
                };
                let Some((entity, mut bounds)) = chunk_at(&*host, level, pos) else {
                    feedback(host, "No chunk marker there.");
                    return Flow::Cancel;
                };
                let Some(mut data) = entity.data(&*host) else {
                    feedback(host, "No chunk marker there.");
                    return Flow::Cancel;
                };
                let (floor, top) = level
                    .dimension_type(&*host)
                    .map(|dim| (dim.min_y, dim.min_y + dim.height))
                    .unwrap_or((i32::MIN, i32::MAX));
                bounds.set(*size, *min_y, *max_y, floor, top);
                write_chunk_bounds(&mut data, &bounds);
                if entity.replace_data(host, data).is_err() {
                    feedback(host, "No chunk marker there.");
                    return Flow::Cancel;
                }
                let (min, max) = bounds.link_box(pos);
                let chunks = bounds.chunks(pos);
                feedback(
                    host,
                    &format!(
                        "Chunk marker: size {}, min ({}, {}, {}), max ({}, {}, {}), chunks {}.",
                        bounds.size,
                        min[0],
                        min[1],
                        min[2],
                        max[0],
                        max[1],
                        max[2],
                        chunks.display()
                    ),
                );
            }
            ["quarryplus", "chunks"] => {
                let Some(controller) = TICKET_CONTROLLER.get().copied() else {
                    feedback(host, "No chunk ticket controller is registered.");
                    return Flow::Cancel;
                };
                let Some(tickets) = level.mod_forced_chunks(&*host, controller) else {
                    feedback(host, "No chunk tickets are readable in this level.");
                    return Flow::Cancel;
                };
                let held: Vec<[i32; 2]> = tickets
                    .iter()
                    .filter(|(owner, _, _)| *owner == TicketOwner::Block(pos))
                    .map(|(_, at, _)| *at)
                    .collect();
                if held.is_empty() {
                    feedback(host, "Quarry chunk tickets: none.");
                } else {
                    let list = held
                        .iter()
                        .map(|[x, z]| format!("[{x}, {z}]"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    feedback(
                        host,
                        &format!("Quarry chunk tickets: {} at {list}.", held.len()),
                    );
                }
            }
            ["quarryplus", "floor"] => {
                let Some(CommandArgumentValue::Integer(y)) = invocation.argument("y") else {
                    feedback(host, "The floor must be a whole number.");
                    return Flow::Cancel;
                };
                let Some(entity) =
                    quarry_at(&*host, level, pos).or_else(|| adv_at(&*host, level, pos))
                else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                let Some(mut data) = entity.data(&*host) else {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                };
                put(&mut data, "floorY", *y);
                if entity.replace_data(host, data).is_err() {
                    feedback(host, "No Quarry there.");
                    return Flow::Cancel;
                }
                feedback(host, &format!("Quarry floor set to Y = {y}."));
            }
            ["quarryplus", "advpump"] => {
                let (
                    Some(CommandArgumentValue::Integer(frame)),
                    Some(CommandArgumentValue::Integer(delete)),
                    Some(CommandArgumentValue::Integer(downward)),
                ) = (
                    invocation.argument("frame"),
                    invocation.argument("delete"),
                    invocation.argument("downward"),
                )
                else {
                    feedback(host, "The pump switches must be whole numbers.");
                    return Flow::Cancel;
                };
                let Some(entity) = adv_pump_at(&*host, level, pos) else {
                    feedback(host, "No Advanced Pump there.");
                    return Flow::Cancel;
                };
                let Some(mut data) = entity.data(&*host) else {
                    feedback(host, "No Advanced Pump there.");
                    return Flow::Cancel;
                };
                put(&mut data, "placeFrame", i32::from(*frame != 0));
                put(&mut data, "deleteFluid", i32::from(*delete != 0));
                put(&mut data, "searchDownward", i32::from(*downward != 0));
                if entity.replace_data(host, data).is_err() {
                    feedback(host, "No Advanced Pump there.");
                    return Flow::Cancel;
                }
                // The blocked screen's three checkboxes, as the marker's and
                // the flexible marker's commands stand in for theirs.
                feedback(
                    host,
                    &format!(
                        "Advanced pump: frame {}, delete {}, search downward {}.",
                        if *frame != 0 { "on" } else { "off" },
                        if *delete != 0 { "on" } else { "off" },
                        if *downward != 0 { "on" } else { "off" }
                    ),
                );
            }
            _ => return Flow::Continue,
        }
        Flow::Cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_mining() -> Mining {
        Mining {
            energy: 3_210,
            progress: 2,
            cursor: 19,
            mined: 5,
            skipped: 1,
            pumped: 3,
            finished: false,
            started: true,
        }
    }

    #[test]
    fn the_mining_state_round_trips_through_the_saved_compound() {
        let mining = sample_mining();
        let mut nbt = Compound::new();
        write_mining(&mut nbt, &mining);
        assert_eq!(read_mining(&nbt), mining);
    }

    #[test]
    fn the_started_flag_round_trips_through_the_saved_compound() {
        let mut nbt = Compound::new();
        assert!(
            !read_mining(&nbt).started,
            "a fresh quarry has not left WAITING"
        );
        let mining = Mining {
            started: true,
            ..sample_mining()
        };
        write_mining(&mut nbt, &mining);
        assert_eq!(read_mining(&nbt), mining);
    }

    #[test]
    fn a_hand_written_compound_is_clamped_to_the_slice() {
        let mut nbt = Compound::new();
        put(&mut nbt, "energy", MAX_ENERGY + 1);
        put(&mut nbt, "progress", MINE_TICKS + 3);
        put(&mut nbt, "cursor", -4);
        let mining = read_mining(&nbt);
        assert_eq!(mining.energy, MAX_ENERGY);
        assert_eq!(mining.progress, MINE_TICKS - 1);
        assert_eq!(mining.cursor, 0);
    }

    #[test]
    fn the_area_round_trips_through_the_saved_compound() {
        let area = Area::default_at([4, 70, -9], 2, 5);
        let mut nbt = Compound::new();
        write_area(&mut nbt, &area);
        assert_eq!(read_area(&nbt), Some(area));
        assert_eq!(read_area(&Compound::new()), None);
    }

    #[test]
    fn the_flexible_markers_bounds_round_trip_through_the_saved_compound() {
        let bounds = FlexibleBounds::init([7, 64, -3], Facing::East);
        let mut nbt = Compound::new();
        write_flexible(&mut nbt, &bounds);
        assert_eq!(read_flexible(&nbt), Some(bounds));
        assert_eq!(read_flexible(&Compound::new()), None);
        // A corrupt direction name reads as no bounds, so the init default stands.
        nbt.insert("direction".into(), Tag::String("sideways".into()));
        assert_eq!(read_flexible(&nbt), None);
    }

    #[test]
    fn the_three_vanilla_air_blocks_are_the_only_air() {
        assert!(is_air("minecraft:air"));
        assert!(is_air("minecraft:cave_air"));
        assert!(is_air("minecraft:void_air"));
        assert!(!is_air("minecraft:stone"));
        assert!(!is_air("quarryplus:quarry"));
    }

    #[test]
    fn the_buffer_takes_energy_on_every_face_and_gives_none() {
        let energy = buffer();
        assert_eq!(energy.capacity, MAX_ENERGY);
        assert_eq!(energy.max_extract, 0);
        assert_eq!(energy.insert_faces, [true; 6]);
        assert_eq!(energy.extract_faces, [false; 6]);
    }

    #[test]
    fn the_inventory_is_nine_slots_shown_as_the_quarrys_own_menu() {
        let container = container();
        assert_eq!(container.slots, INVENTORY_SLOTS);
        // The mod's own content menu, not a vanilla stand-in.
        assert_eq!(container.menu.as_deref(), Some("quarryplus:quarry_menu"));
    }

    #[test]
    fn the_container_exposes_every_face_and_slot_to_automation() {
        let container = container();
        let all: Vec<usize> = (0..INVENTORY_SLOTS).collect();
        // Upstream's storage is one IItemHandler with no per-slot or per-side
        // restriction (`insertItem` ignores the slot, `extractItem` takes any
        // index) and the quarry pushes it to every neighbour
        // (`MachineStorage.passItems` walks all six directions), so every face
        // reaches every slot and a hopper may both put into and take from each.
        let every_face: [Vec<usize>; 6] = std::array::from_fn(|_| all.clone());
        assert_eq!(container.faces, every_face);
        assert_eq!(container.inputs, all, "a hopper may put into every slot");
        assert_eq!(container.outputs, all, "a hopper may take from every slot");
    }

    #[test]
    fn the_screen_shows_all_nine_slots_of_the_quarrys_menu() {
        let screen = screen_layout();
        assert_eq!(screen.slots.len(), INVENTORY_SLOTS);
        assert!(screen.slots.iter().all(Option::is_some));
        assert_eq!((screen.width, screen.height), (176.0, 166.0));
        assert_eq!((screen.inventory_x, screen.inventory_y), (8.0, 84.0));
    }

    #[test]
    fn the_info_line_reports_energy_progress_state_and_inventory() {
        let area = Area::default_at([0, 100, 0], 1, 3);
        let done = Mining {
            energy: 1,
            mined: 27,
            finished: true,
            ..Mining::default()
        };
        assert_eq!(
            info_line(
                &area,
                &done,
                10_000,
                "minecraft:cobblestone x27",
                None,
                0,
                None
            ),
            "Quarry: 1/10000 FE, mined 27 of 27, done, inventory minecraft:cobblestone x27"
        );
        let working = Mining::default();
        assert!(
            info_line(&area, &working, 10_000, "empty", None, 0, None)
                .ends_with("mined 0 of 27, working, inventory empty")
        );
    }

    #[test]
    fn the_info_line_appends_the_pump_only_when_it_is_installed() {
        let area = Area::default_at([0, 100, 0], 1, 3);
        let mining = Mining {
            pumped: 4,
            ..Mining::default()
        };
        let tank = Tank {
            fluid: Some("minecraft:water".to_owned()),
            amount: 4000,
        };
        assert_eq!(
            info_line(&area, &mining, 10_000, "empty", Some(&tank), 0, None),
            "Quarry: 0/10000 FE, mined 0 of 27, working, inventory empty, pump 4 cells, tank 4000 mB minecraft:water"
        );
        assert_eq!(
            info_line(
                &area,
                &mining,
                10_000,
                "empty",
                Some(&Tank::default()),
                0,
                None
            ),
            "Quarry: 0/10000 FE, mined 0 of 27, working, inventory empty, pump 4 cells, tank empty"
        );
        assert!(!info_line(&area, &mining, 10_000, "empty", None, 0, None).contains("pump"));
    }

    #[test]
    fn the_pump_tank_round_trips_through_the_saved_compound() {
        let mut nbt = Compound::new();
        assert_eq!(
            read_tank(&nbt, TANK_CAPACITY),
            Tank::default(),
            "a fresh entity has no tank"
        );
        let tank = Tank {
            fluid: Some("minecraft:lava".to_owned()),
            amount: 2500,
        };
        write_tank(&mut nbt, &tank);
        assert_eq!(read_tank(&nbt, TANK_CAPACITY), tank);
        nbt.insert("fluids".into(), Tag::List(Vec::new()));
        assert_eq!(
            read_tank(&nbt, TANK_CAPACITY),
            Tank::default(),
            "an empty list is an empty tank"
        );
    }

    #[test]
    fn the_adv_pump_info_line_reports_energy_and_tank() {
        let tank = Tank {
            fluid: Some("minecraft:water".to_owned()),
            amount: 9000,
        };
        assert_eq!(
            adv_pump_info_line(124, 1024, &tank),
            "Adv Pump: 124/1024 FE, tank 9000 mB/512000 mB minecraft:water"
        );
        assert_eq!(
            adv_pump_info_line(1024, 1024, &Tank::default()),
            "Adv Pump: 1024/1024 FE, tank 0 mB/512000 mB empty"
        );
        assert_eq!(
            adv_pump_info_line(32668, 32768, &tank),
            "Adv Pump: 32668/32768 FE, tank 9000 mB/512000 mB minecraft:water"
        );
    }

    #[test]
    fn the_bedrock_switch_reads_the_saved_compound() {
        let mut nbt = Compound::new();
        assert!(
            !bedrock_enabled(&nbt),
            "a fresh entity has no bedrock module"
        );
        put(&mut nbt, "bedrock", 1);
        assert!(bedrock_enabled(&nbt));
        put(&mut nbt, "bedrock", 0);
        assert!(!bedrock_enabled(&nbt));
    }

    #[test]
    fn the_repeat_module_reads_its_stack_from_the_saved_compound() {
        let mut nbt = Compound::new();
        assert_eq!(repeat_stack(&nbt), 0, "a fresh entity has no repeat module");
        put(&mut nbt, "repeat", 2);
        assert_eq!(repeat_stack(&nbt), 2);
        put(&mut nbt, "repeat", -1);
        assert_eq!(repeat_stack(&nbt), 0, "a negative stack is no module");
        put(&mut nbt, "repeat", 500);
        assert_eq!(
            repeat_stack(&nbt),
            runtime::MAX_REPEAT_STACK,
            "a stack clamps to 64"
        );
    }

    #[test]
    fn the_filter_list_round_trips_through_the_saved_compound() {
        let mut nbt = Compound::new();
        assert!(read_filter(&nbt).is_empty(), "a fresh entity has no filter");
        let mut filter = runtime::Filter::default();
        filter.toggle("minecraft:cobblestone");
        filter.toggle("minecraft:dirt");
        write_filter(&mut nbt, &filter);
        assert_eq!(read_filter(&nbt), filter);
        let one = runtime::Filter::new(["minecraft:cobblestone".to_owned()]);
        write_filter(&mut nbt, &one);
        assert_eq!(read_filter(&nbt), one);
        write_filter(&mut nbt, &runtime::Filter::default());
        assert!(
            read_filter(&nbt).is_empty(),
            "an emptied filter drops the key"
        );
        nbt.insert("filter".into(), Tag::List(vec![Tag::Int(3)]));
        assert!(
            read_filter(&nbt).is_empty(),
            "a non-string entry is ignored"
        );
    }

    #[test]
    fn the_exp_module_reads_its_flag_and_stored_points() {
        let mut nbt = Compound::new();
        assert!(!exp_enabled(&nbt), "a fresh entity has no exp module");
        assert_eq!(stored_exp(&nbt), 0);
        put(&mut nbt, "exp", 1);
        assert!(exp_enabled(&nbt));
        put(&mut nbt, "expPoints", 12);
        assert_eq!(stored_exp(&nbt), 12);
        write_exp(&mut nbt, 0);
        assert_eq!(stored_exp(&nbt), 0, "an emptied store reads as none");
        assert!(
            !nbt.iter()
                .any(|(key, _)| key.0 == "expPoints".encode_utf16().collect::<Vec<_>>()),
            "an emptied store drops the key"
        );
    }

    #[test]
    fn the_info_line_appends_experience_only_when_installed() {
        let area = Area::default_at([0, 100, 0], 1, 3);
        let mining = Mining::default();
        assert_eq!(
            info_line(&area, &mining, 10_000, "empty", None, 0, Some(5)),
            "Quarry: 0/10000 FE, mined 0 of 27, working, inventory empty, exp 5"
        );
        assert!(!info_line(&area, &mining, 10_000, "empty", None, 0, None).contains("exp"));
    }

    #[test]
    fn a_fresh_quarry_removes_chest_minecarts() {
        let mut nbt = Compound::new();
        assert!(
            minecart_enabled(&nbt),
            "the removeMinecartWithChest config defaults to on"
        );
        put(&mut nbt, "minecart", 0);
        assert!(!minecart_enabled(&nbt));
        put(&mut nbt, "minecart", 1);
        assert!(minecart_enabled(&nbt));
    }

    #[test]
    fn the_carried_payload_is_the_saved_data_tagged_with_the_quarry_type() {
        let mut saved = Compound::new();
        put(&mut saved, "energy", 926);
        let payload = carried_payload(&saved);
        assert_eq!(int(&payload, "energy"), Some(926));
        let id = payload.get(&"id".into());
        assert_eq!(id, Some(&Tag::String("quarryplus:quarry".into())));
        assert_eq!(int(&saved, "id"), None, "the saved data is not mutated");
        let patch = save_to_item_patch(&saved);
        let Some(Tag::Compound(data)) = patch.get(&BLOCK_ENTITY_DATA.into()) else {
            panic!("the patch holds the block entity data component");
        };
        assert_eq!(int(data, "energy"), Some(926));
    }

    #[test]
    fn the_chunk_markers_bounds_round_trip_through_the_saved_compound() {
        let bounds = ChunkBounds::init([7, 64, -3], AxisDir::Negative, AxisDir::Positive);
        let mut nbt = Compound::new();
        assert_eq!(
            read_chunk_bounds(&nbt),
            None,
            "a fresh marker has no bounds"
        );
        write_chunk_bounds(&mut nbt, &bounds);
        assert_eq!(read_chunk_bounds(&nbt), Some(bounds));
        nbt.insert("xDirection".into(), Tag::String("SIDEWAYS".into()));
        assert_eq!(
            read_chunk_bounds(&nbt),
            None,
            "an unknown axis direction reads as no bounds"
        );
    }

    #[test]
    fn the_adv_quarry_info_line_reports_its_tank() {
        let area = Area::default_at([0, 100, 0], 1, 3);
        let mining = Mining {
            energy: 207,
            mined: 1,
            finished: true,
            ..Mining::default()
        };
        assert_eq!(
            adv_info_line(
                &area,
                &mining,
                50_000,
                "minecraft:cobblestone x1",
                0,
                &Tank::default()
            ),
            "Adv Quarry: 207/50000 FE, mined 1 of 9, done, inventory minecraft:cobblestone x1, cleaned 0, tank empty"
        );
        let tank = Tank {
            fluid: Some("minecraft:water".to_owned()),
            amount: 1000,
        };
        assert_eq!(
            adv_info_line(&area, &mining, 50_000, "minecraft:cobblestone x1", 0, &tank),
            "Adv Quarry: 207/50000 FE, mined 1 of 9, done, inventory minecraft:cobblestone x1, cleaned 0, tank 1000 mB minecraft:water"
        );
    }

    #[test]
    fn the_leftover_frontier_round_trips_through_the_saved_compound() {
        let cells = vec![[1, -64, 3], [-2, 200, 0], [5, 0, -7]];
        let mut nbt = Compound::new();
        assert!(
            read_leftover(&nbt).is_empty(),
            "a fresh compound has no leftover frontier"
        );
        write_leftover(&mut nbt, &cells);
        assert_eq!(read_leftover(&nbt), cells);
        write_leftover(&mut nbt, &[]);
        assert!(read_leftover(&nbt).is_empty());
        assert!(
            nbt.is_empty(),
            "an empty frontier removes its keys: {nbt:?}"
        );
    }
}
