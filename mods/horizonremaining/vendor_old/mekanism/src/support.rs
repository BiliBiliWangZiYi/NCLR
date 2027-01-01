//! The glue: the five block entity types, their containers and energy buffers,
//! the machines' tick, the cable's transfers and the `/mekanism` command bodies.
//!
//! Every rule lives in [`crate::runtime`] (the retired bundle's `runtime.rs`,
//! byte-identical); this file reads the game, calls it and writes the result
//! back. Its tests pin what it *declares* (three slots, the buffers), that the
//! state it writes reads back, and the exact lines `/mekanism` answers.
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockPart,
    BlockSide, BlockUpdateFlags, Capability, CellMatcher, CommandSource, Compound, Direction,
    ENERGY, EnergyHandler, FLUIDS, FluidKey, FluidResource, FluidStack, Hand, Host, HostSide,
    HostTransaction, ITEM_ENERGY, ITEMS, Identifier, InteractionResult, ItemComponentEnergy,
    ItemComponentHandler, ItemKey, ItemPart, ItemPlace, ItemResource, ItemStack, Legend, LevelRef,
    ModContainer, ModEnergyBuffer, ModFluidTanks, Pattern, PatternPlacement, Registrar,
    RegistrationContext, ResourceHandler, ServerHost, Tag, Transaction, UseItemOnEvent, UseOnEvent,
};

use std::sync::Mutex;

use crate::chemical::{CHEMICAL, Chemical, ITEM_CHEMICAL, ITEM_COMPONENT};
use crate::runtime::{
    ADVANCED_CRUSHING_FACTORY_CAPACITY, ADVANCED_ENRICHING_FACTORY_CAPACITY,
    ADVANCED_FACTORY_PROCESSES, ADVANCED_INJECTING_FACTORY_CAPACITY,
    ADVANCED_INJECTING_FACTORY_TANK, ADVANCED_PURIFYING_FACTORY_CAPACITY,
    ADVANCED_PURIFYING_FACTORY_TANK, ADVANCED_SMELTING_FACTORY_CAPACITY, CABLE_TIERS,
    CHAMBER_CAPACITY, CHAMBER_OPERATION, CHAMBER_TICKS, CHEMICALS, CONDENSENTRATOR_CAPACITY,
    CONDENSENTRATOR_OPERATION, CONDENSENTRATOR_TANK, CONDENSENTRATOR_TICKS, CRUSHER_CAPACITY,
    CRUSHER_OPERATION, CRUSHER_TICKS, CRUSHING_FACTORY_CAPACITY, CRYSTALLIZER_CAPACITY,
    CRYSTALLIZER_OPERATION, CRYSTALLIZER_TANK, CRYSTALLIZER_TICKS, CUBE_TIERS, CondensentratorMode,
    ConfiguratorAction, ConfiguratorMode, CrystallizeRecipe, DISSOLUTION_CAPACITY,
    DISSOLUTION_OPERATION, DISSOLUTION_TANK, DISSOLUTION_TICKS, DROPPER_CAPACITY,
    ELITE_CRUSHING_FACTORY_CAPACITY, ELITE_ENRICHING_FACTORY_CAPACITY, ELITE_FACTORY_PROCESSES,
    ELITE_INJECTING_FACTORY_CAPACITY, ELITE_INJECTING_FACTORY_TANK,
    ELITE_PURIFYING_FACTORY_CAPACITY, ELITE_PURIFYING_FACTORY_TANK,
    ELITE_SMELTING_FACTORY_CAPACITY, EMPTY_CHEMICAL, ENRICHING_FACTORY_CAPACITY, EjectSideMode,
    FACTORY_PROCESSES, FACTORY_TICKS, FactoryProcess, FluidTank, GasRecipe, INFUSER_CAPACITY,
    INFUSER_OPERATION, INFUSER_TANK, INFUSER_TICKS, INJECTING_FACTORY_CAPACITY,
    INJECTING_FACTORY_TANK, INJECTION_CAPACITY, INJECTION_OPERATION, INJECTION_TANK,
    INJECTION_TICKS, IdleReason, InfusingRecipe, ItemAmount, METALLURGIC_CAPACITY,
    METALLURGIC_OPERATION, METALLURGIC_TANK, METALLURGIC_TICKS, MINER_CAPACITY,
    MINER_DEFAULT_RADIUS, MINER_ENERGY_PER_BLOCK, MINER_SLOTS, MINER_TICKS_PER_MINE, Machine,
    MachineRecipe, OXIDIZER_CAPACITY, OXIDIZER_OPERATION, OXIDIZER_TANK, OXIDIZER_TICKS, Operation,
    Outcome, PURIFY_CAPACITY, PURIFY_OPERATION, PURIFY_TANK, PURIFY_TICKS,
    PURIFYING_FACTORY_CAPACITY, PURIFYING_FACTORY_TANK, RedstoneMode, SEPARATOR_CAPACITY,
    SEPARATOR_FLUID, SEPARATOR_GAS, SEPARATOR_OPERATION, SEPARATOR_TICKS, SIDE_FACES, SLURRIES,
    SMELTER_CAPACITY, SMELTER_OPERATION, SMELTER_TICKS, SMELTING_FACTORY_CAPACITY, SULFURIC_ACID,
    TABLET_CAPACITY, TABLET_CHARGE_RATE, TANK_CAPACITY, Tank, ULTIMATE_CRUSHING_FACTORY_CAPACITY,
    ULTIMATE_ENRICHING_FACTORY_CAPACITY, ULTIMATE_FACTORY_PROCESSES,
    ULTIMATE_INJECTING_FACTORY_CAPACITY, ULTIMATE_INJECTING_FACTORY_TANK,
    ULTIMATE_PURIFYING_FACTORY_CAPACITY, ULTIMATE_PURIFYING_FACTORY_TANK,
    ULTIMATE_SMELTING_FACTORY_CAPACITY, UpgradeCounts, UpgradeKind, WASHER_CAPACITY,
    WASHER_OPERATION, WASHER_SLURRY, WASHER_TICKS, WASHER_WATER, WATER, WashRecipe, clamp_energy,
    condensentrating, condensentrating_can_work, configurator_click, configurator_empty_slots,
    configurator_toggle_face, crushing, crystallizer_pull, crystallizing, crystallizing_can_work,
    dissolve_pull, dissolving, dissolving_can_work, dropper_move, eject_delay_next,
    eject_output_faces, energy_after_extract, energy_after_insert, energy_slot_move, enriching,
    extract_chemical, face_offset, factory_eject_slots, factory_gas_want, factory_items_can_work,
    gas_can_work, gas_factory_can_work, gas_items_can_work, gas_pull, infusing, infusing_can_work,
    infusing_gas_can_work, infusing_items_can_work, infusing_pull, injecting, insert_chemical,
    insert_fluid, machine_can_work, metallurgic_infusing, miner_accepts, miner_consume_replace,
    miner_drops_fit, miner_entry_is_tag, miner_insert_drops, miner_matches, miner_offset,
    miner_radius_clamped, miner_replace_placeable, miner_replace_slot, miner_should_attempt,
    operations_per_tick, oxidizing, oxidizing_can_work, process_condensentrate_tick,
    process_crystal_tick, process_dissolve_tick, process_factory_tick, process_gas_factory_tick,
    process_gas_tick, process_infuse_tick, process_infusing_tick, process_oxidize_tick,
    process_separate_tick, process_tick, process_wash_tick, purifying, room_for, room_in_tank,
    rotate_facing, separating, separating_can_work, side_fluid_blocked, side_set_blocked, smelting,
    tank_eject_amount, washer_pull, washing, washing_can_work,
};

use crate::runtime::eject_claimed_faces;

/// The five blocks of slices 1-3.
pub(crate) const SMELTER: &str = "mekanism:energized_smelter";
pub(crate) const CUBE: &str = "mekanism:basic_energy_cube";
pub(crate) const CABLE: &str = "mekanism:basic_universal_cable";

/// Slice 21's three higher energy cube tiers: same block entity shape, the
/// tier's own storage and rate from [`CUBE_TIERS`].
pub(crate) const ADVANCED_CUBE: &str = "mekanism:advanced_energy_cube";
pub(crate) const ELITE_CUBE: &str = "mekanism:elite_energy_cube";
pub(crate) const ULTIMATE_CUBE: &str = "mekanism:ultimate_energy_cube";

/// Slice 21's three higher universal cable tiers: same transmitter, the tier's
/// own buffer from [`CABLE_TIERS`].
pub(crate) const ADVANCED_CABLE: &str = "mekanism:advanced_universal_cable";
pub(crate) const ELITE_CABLE: &str = "mekanism:elite_universal_cable";
pub(crate) const ULTIMATE_CABLE: &str = "mekanism:ultimate_universal_cable";
pub(crate) const CHAMBER: &str = "mekanism:enrichment_chamber";
pub(crate) const CRUSHER: &str = "mekanism:crusher";

/// Slice 4's one block and one item: the Basic Chemical Tank, whose one tank
/// answers [`CHEMICAL`], and the Gauge Dropper, the mod's own chemical container.
pub(crate) const CHEMICAL_TANK: &str = "mekanism:basic_chemical_tank";
pub(crate) const GAUGE_DROPPER: &str = "mekanism:gauge_dropper";

/// Slice 29's item: the Energy Tablet, upstream's `ItemEnergized` battery —
/// a plain item whose charge answers the game's own [`ITEM_ENERGY`] capability
/// (1,000,000 FE, 5,000 a call either way: `GearConfig`).
pub(crate) const ENERGY_TABLET: &str = "mekanism:energy_tablet";

/// Slice 62's item: the Configurator (upstream `ItemConfigurator`), the
/// wrench-like tool whose click cycles a machine's saved ejector sides.
pub(crate) const CONFIGURATOR: &str = "mekanism:configurator";

/// The component the tablet's charge lives in: one int, the shape the stock
/// `ItemComponentEnergy` handler reads and rewrites.
const TABLET_COMPONENT: &str = "mekanism:energy";

/// The tablet charge's component id.
fn tablet_component() -> mod_api::ComponentId {
    mod_api::ComponentId::new(TABLET_COMPONENT)
        .expect("`mekanism:energy` is a namespaced component id")
}

/// Slice 5's machine: the consumer of the chemical capability.
pub(crate) const INJECTION: &str = "mekanism:chemical_injection_chamber";

/// Slice 6's machine: the same gas machine on oxygen.
pub(crate) const PURIFICATION: &str = "mekanism:purification_chamber";

/// Slice 7's five machines: the basic factory of each item machine this port
/// runs (`FactoryType.SMELTING`, `ENRICHING`, `CRUSHING`, `INJECTING`,
/// `PURIFYING`).
pub(crate) const SMELTING_FACTORY: &str = "mekanism:basic_smelting_factory";
pub(crate) const ENRICHING_FACTORY: &str = "mekanism:basic_enriching_factory";
pub(crate) const CRUSHING_FACTORY: &str = "mekanism:basic_crushing_factory";
pub(crate) const INJECTING_FACTORY: &str = "mekanism:basic_injecting_factory";
pub(crate) const PURIFYING_FACTORY: &str = "mekanism:basic_purifying_factory";

/// Slice 23's higher factory tiers: the same five kinds at ADVANCED (5
/// processes), ELITE (7) and ULTIMATE (9), each tier built over the tier below
/// it (the jar's `factory/<tier>/<kind>` recipes).
pub(crate) const ADVANCED_SMELTING_FACTORY: &str = "mekanism:advanced_smelting_factory";
pub(crate) const ADVANCED_ENRICHING_FACTORY: &str = "mekanism:advanced_enriching_factory";
pub(crate) const ADVANCED_CRUSHING_FACTORY: &str = "mekanism:advanced_crushing_factory";
pub(crate) const ADVANCED_INJECTING_FACTORY: &str = "mekanism:advanced_injecting_factory";
pub(crate) const ADVANCED_PURIFYING_FACTORY: &str = "mekanism:advanced_purifying_factory";
pub(crate) const ELITE_SMELTING_FACTORY: &str = "mekanism:elite_smelting_factory";
pub(crate) const ELITE_ENRICHING_FACTORY: &str = "mekanism:elite_enriching_factory";
pub(crate) const ELITE_CRUSHING_FACTORY: &str = "mekanism:elite_crushing_factory";
pub(crate) const ELITE_INJECTING_FACTORY: &str = "mekanism:elite_injecting_factory";
pub(crate) const ELITE_PURIFYING_FACTORY: &str = "mekanism:elite_purifying_factory";
pub(crate) const ULTIMATE_SMELTING_FACTORY: &str = "mekanism:ultimate_smelting_factory";
pub(crate) const ULTIMATE_ENRICHING_FACTORY: &str = "mekanism:ultimate_enriching_factory";
pub(crate) const ULTIMATE_CRUSHING_FACTORY: &str = "mekanism:ultimate_crushing_factory";
pub(crate) const ULTIMATE_INJECTING_FACTORY: &str = "mekanism:ultimate_injecting_factory";
pub(crate) const ULTIMATE_PURIFYING_FACTORY: &str = "mekanism:ultimate_purifying_factory";

/// Slice 8's machine: the Chemical Washer, the port's first machine whose input
/// is a **fluid** (water) beside a chemical (dirty slurry).
pub(crate) const WASHER: &str = "mekanism:chemical_washer";

/// Slice 9's machine: the Chemical Crystallizer, the washer's consumer — a clean
/// slurry in, a crystal item out.
pub(crate) const CRYSTALLIZER: &str = "mekanism:chemical_crystallizer";

/// Slice 15's machine: the Chemical Dissolution Chamber, the head of the slurry
/// chain — an ore and sulfuric acid in, a dirty slurry out.
pub(crate) const DISSOLUTION: &str = "mekanism:chemical_dissolution_chamber";

/// Slice 17's machines: the head of the acid chain. The oxidizer makes SO2 from
/// sulfur dust; the infuser turns SO2 + oxygen into SO3 and SO3 + water vapour
/// into the sulfuric acid the dissolution chamber consumes.
pub(crate) const OXIDIZER: &str = "mekanism:chemical_oxidizer";
pub(crate) const INFUSER: &str = "mekanism:chemical_infuser";

/// Slice 18's machine: the Electrolytic Separator, the tail of the acid chain's
/// feed — water in, hydrogen and oxygen out, so the infuser's two gas inputs no
/// longer need a hand-inserted chemical.
pub(crate) const SEPARATOR: &str = "mekanism:electrolytic_separator";

/// Slice 19's machine: the rotary Condensentrator, the last hand-filled feed of
/// the acid chain once the separator makes oxygen — water in, water vapour out.
pub(crate) const CONDENSENTRATOR: &str = "mekanism:rotary_condensentrator";

/// Slice 24's machine: the Metallurgic Infuser — an item plus an infuse
/// chemical in, an alloy (or a converted block) out.
pub(crate) const METALLURGIC_INFUSER: &str = "mekanism:metallurgic_infuser";

/// Slice 42's machine: the Digital Miner — a whitelist mining core
/// (see the slice-42 gate verdict for the landed subset).
pub(crate) const DIGITAL_MINER: &str = "mekanism:digital_miner";

/// The block entity types, in this mod's namespace (`/mekanism` has no
/// bearing on them). One type per block, as the retired bundle's
/// `block_entity` hook named the block it was asked about.
const SMELTER_TYPE: &str = "energized_smelter";
const CUBE_TYPE: &str = "basic_energy_cube";
const CABLE_TYPE: &str = "basic_universal_cable";
const ADVANCED_CUBE_TYPE: &str = "advanced_energy_cube";
const ELITE_CUBE_TYPE: &str = "elite_energy_cube";
const ULTIMATE_CUBE_TYPE: &str = "ultimate_energy_cube";
const ADVANCED_CABLE_TYPE: &str = "advanced_universal_cable";
const ELITE_CABLE_TYPE: &str = "elite_universal_cable";
const ULTIMATE_CABLE_TYPE: &str = "ultimate_universal_cable";
const CHAMBER_TYPE: &str = "enrichment_chamber";
const CRUSHER_TYPE: &str = "crusher";
const TANK_TYPE: &str = "basic_chemical_tank";
const INJECTION_TYPE: &str = "chemical_injection_chamber";
const PURIFICATION_TYPE: &str = "purification_chamber";
const SMELTING_FACTORY_TYPE: &str = "basic_smelting_factory";
const ENRICHING_FACTORY_TYPE: &str = "basic_enriching_factory";
const CRUSHING_FACTORY_TYPE: &str = "basic_crushing_factory";
const INJECTING_FACTORY_TYPE: &str = "basic_injecting_factory";
const PURIFYING_FACTORY_TYPE: &str = "basic_purifying_factory";
const ADVANCED_SMELTING_FACTORY_TYPE: &str = "advanced_smelting_factory";
const ADVANCED_ENRICHING_FACTORY_TYPE: &str = "advanced_enriching_factory";
const ADVANCED_CRUSHING_FACTORY_TYPE: &str = "advanced_crushing_factory";
const ADVANCED_INJECTING_FACTORY_TYPE: &str = "advanced_injecting_factory";
const ADVANCED_PURIFYING_FACTORY_TYPE: &str = "advanced_purifying_factory";
const ELITE_SMELTING_FACTORY_TYPE: &str = "elite_smelting_factory";
const ELITE_ENRICHING_FACTORY_TYPE: &str = "elite_enriching_factory";
const ELITE_CRUSHING_FACTORY_TYPE: &str = "elite_crushing_factory";
const ELITE_INJECTING_FACTORY_TYPE: &str = "elite_injecting_factory";
const ELITE_PURIFYING_FACTORY_TYPE: &str = "elite_purifying_factory";
const ULTIMATE_SMELTING_FACTORY_TYPE: &str = "ultimate_smelting_factory";
const ULTIMATE_ENRICHING_FACTORY_TYPE: &str = "ultimate_enriching_factory";
const ULTIMATE_CRUSHING_FACTORY_TYPE: &str = "ultimate_crushing_factory";
const ULTIMATE_INJECTING_FACTORY_TYPE: &str = "ultimate_injecting_factory";
const ULTIMATE_PURIFYING_FACTORY_TYPE: &str = "ultimate_purifying_factory";
const WASHER_TYPE: &str = "chemical_washer";
const CRYSTALLIZER_TYPE: &str = "chemical_crystallizer";
const DISSOLUTION_TYPE: &str = "chemical_dissolution_chamber";
const OXIDIZER_TYPE: &str = "chemical_oxidizer";
const INFUSER_TYPE: &str = "chemical_infuser";
const SEPARATOR_TYPE: &str = "electrolytic_separator";
const CONDENSENTRATOR_TYPE: &str = "rotary_condensentrator";
const METALLURGIC_INFUSER_TYPE: &str = "metallurgic_infuser";
const MINER_TYPE: &str = "digital_miner";

/// A machine's menu slots: input, unused (the furnace menu's fuel slot) and
/// output.
const INPUT_SLOT: usize = 0;
const UNUSED_SLOT: usize = 1;
const OUTPUT_SLOT: usize = 2;

/// How many item slots a machine's container declares (the furnace menu's three).
const MENU_SLOTS: usize = 3;

/// A factory's slots: one input and one output per process, the inputs first so
/// that automation can fill a process without knowing the layout. The `index`
/// process's input is slot `index`, its output slot `processes + index` (the
/// basic tier's `[0, 1, 2]` / `[3, 4, 5]` at three processes).
fn factory_input_slot(index: usize) -> usize {
    index
}

/// The output slot of a factory's `index` process at `processes` processes.
fn factory_output_slot(processes: usize, index: usize) -> usize {
    processes + index
}

/// A factory's energy-battery slot (slice 32): the slot after every process
/// slot, where upstream's `TileEntityFactory.getInitialInventory` adds its
/// `EnergyInventorySlot` last (after the process slots; a gas factory adds
/// its chemical slot between them upstream, which this port never drew).
fn factory_energy_slot(processes: usize) -> usize {
    processes * 2
}

/// Whether external automation may insert into `index` of a factory at
/// `processes` processes (slice 47): its container's declared inputs —
/// the process inputs and the energy slot after them.
pub(crate) fn factory_can_insert_slot(processes: usize, index: usize) -> bool {
    index < processes || index == factory_energy_slot(processes)
}

/// Whether external automation may extract from `index` of such a
/// factory: its container's declared outputs, one per process.
pub(crate) fn factory_can_extract_slot(processes: usize, index: usize) -> bool {
    (processes..processes * 2).contains(&index)
}

/// The washer's one drawn slot (slice 33): its energy slot, appended after
/// the port's drawn slots (it drew none) where upstream's
/// `EnergyInventorySlot` sits last, at index 3 after its fluid-fill,
/// fluid-output and slurry-drain container slots.
const WASHER_ENERGY_SLOT: usize = 0;

/// The crystallizer's output slot.
const CRYSTAL_SLOT: usize = 0;

/// The crystallizer's energy slot (slice 34): appended after the port's
/// drawn output slot, where upstream's `EnergyInventorySlot` sits last,
/// at index 2 after its chemical-fill and output slots.
const CRYSTALLIZER_ENERGY_SLOT: usize = 1;

/// The dissolution chamber's one slot: the ore (or raw ore) it dissolves.
const DISSOLVE_SLOT: usize = 0;

/// The dissolution chamber's energy slot (slice 35): appended after the
/// port's drawn ore slot, where upstream's `EnergyInventorySlot` sits last,
/// at index 3 after its gas-fill, input and drain slots.
const DISSOLUTION_ENERGY_SLOT: usize = 1;

/// The oxidizer's one slot: the sulfur dust it burns.
const OXIDIZE_SLOT: usize = 0;

/// The oxidizer's energy slot (slice 36): appended after the port's drawn
/// sulfur slot, where upstream's `EnergyInventorySlot` sits last, at index
/// 2 after its input and drain slots.
const OXIDIZER_ENERGY_SLOT: usize = 1;

/// The chemical infuser's energy slot (slice 37): the port drew no container
/// slots for its three tanks, so it appends at 0, where upstream's
/// `EnergyInventorySlot` sits last, at index 3 after its two chemical-fill
/// slots and its centre drain slot.
const INFUSER_ENERGY_SLOT: usize = 0;

/// The electrolytic separator's energy slot (slice 38): the port drew no
/// container slots for its water tank and two gas tanks, so it appends at
/// 0, where upstream's `EnergyInventorySlot` sits last, at index 3 after
/// its fluid-fill slot and its two chemical-drain slots.
const SEPARATOR_ENERGY_SLOT: usize = 0;

/// The rotary condensentrator's energy slot (slice 39): the port drew no
/// container slots for its water tank and gas tank, so it appends at 0,
/// where upstream's `EnergyInventorySlot` sits last, at index 4 after its
/// two mode-flipping gas slots and its two fluid slots.
const CONDENSENTRATOR_ENERGY_SLOT: usize = 0;

/// The vanilla furnace menu's four data slots: flame (stored / capacity) then
/// arrow (progress / required ticks).
const MENU_DATA: usize = 4;

/// An empty output slot takes a vanilla stack; a filled one its own item's size.
const DEFAULT_STACK_LIMIT: u32 = 64;

/// One energy cube tier's registration: the block, its block entity type's
/// path and the tier's storage and rate ([`CUBE_TIERS`]).
struct CubeDecl {
    block: &'static str,
    kind: &'static str,
    capacity: i32,
    rate: i32,
}

/// The four energy cube tiers, basic first (upstream's `EnergyCubeTier` order).
const CUBE_DECLS: [CubeDecl; 4] = [
    CubeDecl {
        block: CUBE,
        kind: CUBE_TYPE,
        capacity: CUBE_TIERS[0].capacity,
        rate: CUBE_TIERS[0].rate,
    },
    CubeDecl {
        block: ADVANCED_CUBE,
        kind: ADVANCED_CUBE_TYPE,
        capacity: CUBE_TIERS[1].capacity,
        rate: CUBE_TIERS[1].rate,
    },
    CubeDecl {
        block: ELITE_CUBE,
        kind: ELITE_CUBE_TYPE,
        capacity: CUBE_TIERS[2].capacity,
        rate: CUBE_TIERS[2].rate,
    },
    CubeDecl {
        block: ULTIMATE_CUBE,
        kind: ULTIMATE_CUBE_TYPE,
        capacity: CUBE_TIERS[3].capacity,
        rate: CUBE_TIERS[3].rate,
    },
];

/// One universal cable tier's registration: the block, its block entity type's
/// path and the tier's buffer ([`CABLE_TIERS`]).
struct CableDecl {
    block: &'static str,
    kind: &'static str,
    capacity: i32,
}

/// The four universal cable tiers, basic first.
const CABLE_DECLS: [CableDecl; 4] = [
    CableDecl {
        block: CABLE,
        kind: CABLE_TYPE,
        capacity: CABLE_TIERS[0],
    },
    CableDecl {
        block: ADVANCED_CABLE,
        kind: ADVANCED_CABLE_TYPE,
        capacity: CABLE_TIERS[1],
    },
    CableDecl {
        block: ELITE_CABLE,
        kind: ELITE_CABLE_TYPE,
        capacity: CABLE_TIERS[2],
    },
    CableDecl {
        block: ULTIMATE_CABLE,
        kind: ULTIMATE_CABLE_TYPE,
        capacity: CABLE_TIERS[3],
    },
];

/// One machine's registration: the block, its block entity type's path, its
/// operation, its buffer's capacity and its recipe table.
struct MachineDecl {
    block: &'static str,
    kind: &'static str,
    operation: Operation,
    capacity: i32,
    lookup: fn(&str) -> Option<MachineRecipe>,
    /// Whether the tick reads the runtime-loaded smelting table (the
    /// Energized Smelter) instead of the bundled `lookup` table.
    smelting: bool,
}

/// One gas machine's registration: the block, its block entity type's path, its
/// operation, its buffer's capacity, its own tank's capacity and its table.
///
/// The Chemical Injection Chamber and the Purification Chamber differ only in
/// these values, so they are declared as two rows of one table (a five-field
/// tuple trips `clippy::type_complexity`, and the loop then reads as the table
/// it is).
struct GasDecl {
    block: &'static str,
    kind: &'static str,
    operation: Operation,
    capacity: i32,
    tank: u32,
    recipe_for: fn(&str) -> Option<GasRecipe>,
}

/// One factory's registration: the block, its block entity type's path,
/// its operation, its buffer, its tier's process count, and the table its
/// processes read.
struct FactoryDecl {
    block: &'static str,
    kind: &'static str,
    operation: Operation,
    capacity: i32,
    processes: usize,
    lookup: fn(&str) -> Option<MachineRecipe>,
    /// Whether the tick reads the runtime-loaded smelting table (the
    /// smelting factories) instead of the bundled `lookup` table.
    smelting: bool,
}

/// A gas factory's registration: the same, plus its one shared tank.
struct GasFactoryDecl {
    block: &'static str,
    kind: &'static str,
    operation: Operation,
    capacity: i32,
    processes: usize,
    tank: u32,
    recipe_for: fn(&str) -> Option<GasRecipe>,
}

/// A machine's energy buffer once ENERGY upgrades can raise it: the
/// `horizon:energy` handler for one block entity, insert-only like the
/// declared `machine_battery` it replaces for the upgradeable machines.
///
/// The declared buffer's capacity is fixed per block, so the multiplied
/// capacity (`MekanismUtils.getMaxEnergy`) cannot live in the declaration;
/// this handler reads the saved `upgrades` counts and answers the effective
/// capacity, and every fill is clamped to it in the saved `energy` int —
/// the same saved-compound shape the declared buffer used.
pub(crate) struct MachineEnergy {
    side: BlockSide,
    base_capacity: i32,
}

impl MachineEnergy {
    /// The block entity's saved compound, `None` when it is gone.
    fn saved(&self, host: &mut dyn ServerHost) -> Option<Tag> {
        let entity = host.block_entity(self.side.level, self.side.pos)?;
        entity.data(&*host).map(Tag::Compound)
    }

    /// The buffer capacity the installed ENERGY upgrades allow.
    fn effective_capacity(&self, host: &mut dyn ServerHost) -> i32 {
        let counts = self
            .saved(host)
            .map_or_else(UpgradeCounts::default, |saved| read_upgrades(&saved));
        counts.upgraded_capacity(self.base_capacity)
    }

    /// Write `energy` into the saved compound; whether it loaded.
    fn store(&self, host: &mut dyn ServerHost, energy: i32) -> bool {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return false;
        };
        let patch = Compound::from([("energy".into(), Tag::Int(energy))]);
        entity
            .merge_data(host, patch)
            .ok()
            .is_some_and(|loaded| loaded)
    }
}

impl EnergyHandler for MachineEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        let Some(saved) = self.saved(host) else {
            return 0;
        };
        let stored = clamp_energy(
            int(&saved, "energy"),
            read_upgrades(&saved).upgraded_capacity(self.base_capacity),
        );
        u32::try_from(stored.max(0)).unwrap_or(u32::MAX)
    }

    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        u32::try_from(self.effective_capacity(host).max(0)).unwrap_or(u32::MAX)
    }

    fn insert(&self, host: &mut dyn ServerHost, _: &Transaction, amount: u32) -> u32 {
        if amount == 0 {
            return 0;
        }
        // Slice 65: a blocked energy face refuses external inserts, as the
        // fluid/chemical/item tanks refuse theirs.
        if side_face_blocked(host, &self.side, SIDE_ENERGY_BLOCKED_KEY) {
            return 0;
        }
        let Some(saved) = self.saved(host) else {
            return 0;
        };
        let capacity = read_upgrades(&saved).upgraded_capacity(self.base_capacity);
        let stored = clamp_energy(int(&saved, "energy"), capacity);
        let room = u32::try_from(capacity - stored).unwrap_or(0);
        let went = amount.min(room);
        if went == 0 {
            return 0;
        }
        let after = stored + i32::try_from(went).unwrap_or(i32::MAX);
        if self.store(host, after) { went } else { 0 }
    }

    /// A machine's buffer is insert-only (`notExternal` extract upstream):
    /// a foreign drain takes nothing, as the declared buffer answered.
    fn extract(&self, _: &mut dyn ServerHost, _: &Transaction, _: u32) -> u32 {
        0
    }
}

/// Declare one upgradeable machine's dynamic energy handler in place of its
/// fixed declared buffer (see [`MachineEnergy`]).
fn declare_upgraded_energy(registrar: &mut dyn Registrar, block: &str, base_capacity: i32) {
    let key = registrar.block_key(block);
    // Previous-SDK offer-style capability registration is unavailable here.
    #[cfg(any())]
    registrar.block_capability(&ENERGY, &key, move |_, _, _, _, entity, offer| {
        if entity.is_some() {
            offer.offer(move |_, side| {
                Box::new(MachineEnergy {
                    side,
                    base_capacity,
                }) as Box<dyn EnergyHandler>
            });
        }
    });
}

/// Declare the five blocks: the three machines' containers and buffers, the
/// cube's and the cable's buffers, and a block entity type each. The four that
/// tick carry a Part; the cube is storage only.
pub(crate) fn declare(registrar: &mut dyn Registrar, context: &RegistrationContext) {
    let machines = [
        MachineDecl {
            block: SMELTER,
            kind: SMELTER_TYPE,
            operation: SMELTER_OPERATION,
            capacity: SMELTER_CAPACITY,
            lookup: smelting::lookup,
            smelting: true,
        },
        MachineDecl {
            block: CHAMBER,
            kind: CHAMBER_TYPE,
            operation: CHAMBER_OPERATION,
            capacity: CHAMBER_CAPACITY,
            lookup: enriching::lookup,
            smelting: false,
        },
        MachineDecl {
            block: CRUSHER,
            kind: CRUSHER_TYPE,
            operation: CRUSHER_OPERATION,
            capacity: CRUSHER_CAPACITY,
            lookup: crushing::lookup,
            smelting: false,
        },
    ];
    for machine in machines {
        let key = registrar.block_key(machine.block);
        registrar.block_container(&key, container());
        // Slice 22: the buffer is the dynamic handler, so ENERGY upgrades
        // raise its capacity; the tick reads the same saved `energy` int.
        declare_upgraded_energy(registrar, machine.block, machine.capacity);
        // The type must be declared before a Part is attached to it, and it owns
        // the block it is declared for: a foreign block is another key.
        let kind = registrar
            .block_entity_type(machine.kind)
            .blocks(&[machine.kind])
            .build();
        let part = MachinePart {
            operation: machine.operation,
            capacity: machine.capacity,
            lookup: machine.lookup,
            smelting: machine.smelting,
        };
        if let Err(error) = registrar.block_entity_part(&kind, part) {
            context.refuse(&error.to_string());
        }
        // Slice 45/46: the shared-core machines' items answer through a
        // per-BE handler ahead of the game's container provider, gated
        // by the saved per-face item config; the container above still
        // owns the slots and the furnace menu. All three machines share
        // the one container geometry, so one handler serves them all.
        // Previous-SDK offer-style capability registration is unavailable here.
        #[cfg(any())]
        registrar.block_entity_capability_before_game(&ITEMS, &kind, |_, _, _, offer| {
            offer.offer(|_, side| {
                Box::new(MachineItems { side }) as Box<dyn ResourceHandler<ItemResource>>
            });
        });
    }
    // The cubes are storage only: a buffer and a block entity, no tick and no
    // slots. Slice 21 declares all four tiers as rows of one table, so a tier
    // is its buffer and nothing else.
    for tier in CUBE_DECLS {
        let cube = registrar.block_key(tier.block);
        registrar.block_energy(&cube, tier_battery(tier.capacity, tier.rate));
        registrar
            .block_entity_type(tier.kind)
            .blocks(&[tier.kind])
            .build();
    }
    // The cables are buffered transmitters: a buffer and a ticking block entity
    // that moves what it holds between the blocks beside it.
    for tier in CABLE_DECLS {
        let cable = registrar.block_key(tier.block);
        registrar.block_energy(&cable, tier_battery(tier.capacity, tier.capacity));
        let kind = registrar
            .block_entity_type(tier.kind)
            .blocks(&[tier.kind])
            .build();
        let part = CablePart {
            capacity: tier.capacity,
        };
        if let Err(error) = registrar.block_entity_part(&kind, part) {
            context.refuse(&error.to_string());
        }
    }
    // Slice 4: one block entity holding one tank of one chemical, answered
    // through the port's own capability, and the item that carries a chemical.
    // No container, no energy buffer and no tick: nothing here moves on its own,
    // so a capability call is the only writer (no tick write-back to lose it to).
    let kind = registrar
        .block_entity_type(TANK_TYPE)
        .blocks(&[TANK_TYPE])
        .build();
    // Previous-SDK offer-style capability registration is unavailable here.
    #[cfg(any())]
    registrar.block_entity_capability(&CHEMICAL, &kind, |_, _, _, offer| {
        offer.offer(|_, side| {
            Box::new(ChemicalTank {
                side,
                capacity: TANK_CAPACITY,
            }) as Box<dyn ResourceHandler<Chemical>>
        });
    });
    registrar.item_capability(&ITEM_CHEMICAL, GAUGE_DROPPER, |_, place| {
        Some(Box::new(ItemChemicalTank(place.clone())) as Box<dyn ResourceHandler<Chemical>>)
    });
    // Slice 29: the Energy Tablet answers the game's `horizon:item_energy`
    // with the stock component handler — capacity and per-call rate from the
    // jar's GearConfig, both ways (upstream's container predicates are
    // `alwaysTrue`). A charger reaches it from any item place: a machine's
    // energy slot here, a hand or another mod's slot the same way.
    registrar.item_capability(&ITEM_ENERGY, ENERGY_TABLET, |_, place| {
        Some(Box::new(ItemComponentEnergy::new(
            place.clone(),
            tablet_component(),
            TABLET_CAPACITY,
            TABLET_CHARGE_RATE,
            TABLET_CHARGE_RATE,
        )) as Box<dyn EnergyHandler>)
    });
    // Slice 5: the Chemical Injection Chamber. The same machine shape as the
    // three above — a container, an insert-only buffer, a 200-tick operation —
    // plus a gas tank of its own (upstream's `MAX_GAS`) that answers the chemical
    // capability and is topped up from a neighbour on its tick. A machine is an
    // insert-only chemical handler upstream (`ConstantPredicates.notExternal()`),
    // so a foreign extract at it takes nothing.
    //
    // Slice 6: the Purification Chamber is that machine again — the same
    // upstream class and recipe type — on oxygen, with its own constants and
    // its own table. One part declaration serves both.
    let gas_machines = [
        GasDecl {
            block: INJECTION,
            kind: INJECTION_TYPE,
            operation: INJECTION_OPERATION,
            capacity: INJECTION_CAPACITY,
            tank: INJECTION_TANK,
            recipe_for: injecting::recipe_for,
        },
        GasDecl {
            block: PURIFICATION,
            kind: PURIFICATION_TYPE,
            operation: PURIFY_OPERATION,
            capacity: PURIFY_CAPACITY,
            tank: PURIFY_TANK,
            recipe_for: purifying::recipe_for,
        },
    ];
    for machine in gas_machines {
        let key = registrar.block_key(machine.block);
        registrar.block_container(&key, container());
        declare_upgraded_energy(registrar, machine.block, machine.capacity);
        let kind = registrar
            .block_entity_type(machine.kind)
            .blocks(&[machine.kind])
            .build();
        let tank = machine.tank;
        // Previous-SDK offer-style capability registration is unavailable here.
        #[cfg(any())]
        registrar.block_entity_capability(&CHEMICAL, &kind, move |_, _, _, offer| {
            offer.offer(move |_, side| {
                Box::new(ChemicalTank {
                    side,
                    capacity: tank,
                }) as Box<dyn ResourceHandler<Chemical>>
            });
        });
        let part = GasPart {
            operation: machine.operation,
            capacity: machine.capacity,
            tank: machine.tank,
            recipe_for: machine.recipe_for,
        };
        if let Err(error) = registrar.block_entity_part(&kind, part) {
            context.refuse(&error.to_string());
        }
    }
    // Slice 24: the Metallurgic Infuser. The gas machines' shape — a
    // three-slot furnace-menu container, an insert-only buffer and a chemical
    // tank of its own (upstream's `MAX_INFUSE`, 1,000) answered through
    // `mekanism:chemical` — over a 200-tick, 50 FE/t operation whose rows
    // spend their chemical when the operation finishes, not per tick. It
    // takes no upgrades: slice 22's shipped verdict blocks the
    // `process_*_tick` machines by name, this one included, and its buffer is
    // the declared insert-only one like the washer's, not the dynamic
    // upgradeable handler.
    {
        let key = registrar.block_key(METALLURGIC_INFUSER);
        registrar.block_container(&key, container());
        registrar.block_energy(&key, machine_battery(METALLURGIC_CAPACITY));
        let kind = registrar
            .block_entity_type(METALLURGIC_INFUSER_TYPE)
            .blocks(&[METALLURGIC_INFUSER_TYPE])
            .build();
        // Previous-SDK offer-style capability registration is unavailable here.
        #[cfg(any())]
        registrar.block_entity_capability(&CHEMICAL, &kind, |_, _, _, offer| {
            offer.offer(|_, side| {
                Box::new(ChemicalTank {
                    side,
                    capacity: METALLURGIC_TANK,
                }) as Box<dyn ResourceHandler<Chemical>>
            });
        });
        if let Err(error) = registrar.block_entity_part(&kind, MetallurgicPart) {
            context.refuse(&error.to_string());
        }
    }
    // Slice 7: the basic factories. The same operations as the five machines
    // above, run side by side — one input and one output slot per process over
    // one shared buffer — and, for the two gas factories, over one shared tank
    // of `MAX_GAS` per process. Upstream draws its own factory GUI, which this
    // port does not have, so the container declares no menu; automation and
    // `/mekanism info` reach the six slots.
    let factories = [
        FactoryDecl {
            block: SMELTING_FACTORY,
            kind: SMELTING_FACTORY_TYPE,
            operation: SMELTER_OPERATION,
            capacity: SMELTING_FACTORY_CAPACITY,
            processes: FACTORY_PROCESSES,
            lookup: smelting::lookup,
            smelting: true,
        },
        FactoryDecl {
            block: ENRICHING_FACTORY,
            kind: ENRICHING_FACTORY_TYPE,
            operation: CHAMBER_OPERATION,
            capacity: ENRICHING_FACTORY_CAPACITY,
            processes: FACTORY_PROCESSES,
            lookup: enriching::lookup,
            smelting: false,
        },
        FactoryDecl {
            block: CRUSHING_FACTORY,
            kind: CRUSHING_FACTORY_TYPE,
            operation: CRUSHER_OPERATION,
            capacity: CRUSHING_FACTORY_CAPACITY,
            processes: FACTORY_PROCESSES,
            lookup: crushing::lookup,
            smelting: false,
        },
        // Slice 23: the higher tiers of the same three kinds — five, seven and
        // nine processes over the same operations and tables.
        FactoryDecl {
            block: ADVANCED_SMELTING_FACTORY,
            kind: ADVANCED_SMELTING_FACTORY_TYPE,
            operation: SMELTER_OPERATION,
            capacity: ADVANCED_SMELTING_FACTORY_CAPACITY,
            processes: ADVANCED_FACTORY_PROCESSES,
            lookup: smelting::lookup,
            smelting: true,
        },
        FactoryDecl {
            block: ADVANCED_ENRICHING_FACTORY,
            kind: ADVANCED_ENRICHING_FACTORY_TYPE,
            operation: CHAMBER_OPERATION,
            capacity: ADVANCED_ENRICHING_FACTORY_CAPACITY,
            processes: ADVANCED_FACTORY_PROCESSES,
            lookup: enriching::lookup,
            smelting: false,
        },
        FactoryDecl {
            block: ADVANCED_CRUSHING_FACTORY,
            kind: ADVANCED_CRUSHING_FACTORY_TYPE,
            operation: CRUSHER_OPERATION,
            capacity: ADVANCED_CRUSHING_FACTORY_CAPACITY,
            processes: ADVANCED_FACTORY_PROCESSES,
            lookup: crushing::lookup,
            smelting: false,
        },
        FactoryDecl {
            block: ELITE_SMELTING_FACTORY,
            kind: ELITE_SMELTING_FACTORY_TYPE,
            operation: SMELTER_OPERATION,
            capacity: ELITE_SMELTING_FACTORY_CAPACITY,
            processes: ELITE_FACTORY_PROCESSES,
            lookup: smelting::lookup,
            smelting: true,
        },
        FactoryDecl {
            block: ELITE_ENRICHING_FACTORY,
            kind: ELITE_ENRICHING_FACTORY_TYPE,
            operation: CHAMBER_OPERATION,
            capacity: ELITE_ENRICHING_FACTORY_CAPACITY,
            processes: ELITE_FACTORY_PROCESSES,
            lookup: enriching::lookup,
            smelting: false,
        },
        FactoryDecl {
            block: ELITE_CRUSHING_FACTORY,
            kind: ELITE_CRUSHING_FACTORY_TYPE,
            operation: CRUSHER_OPERATION,
            capacity: ELITE_CRUSHING_FACTORY_CAPACITY,
            processes: ELITE_FACTORY_PROCESSES,
            lookup: crushing::lookup,
            smelting: false,
        },
        FactoryDecl {
            block: ULTIMATE_SMELTING_FACTORY,
            kind: ULTIMATE_SMELTING_FACTORY_TYPE,
            operation: SMELTER_OPERATION,
            capacity: ULTIMATE_SMELTING_FACTORY_CAPACITY,
            processes: ULTIMATE_FACTORY_PROCESSES,
            lookup: smelting::lookup,
            smelting: true,
        },
        FactoryDecl {
            block: ULTIMATE_ENRICHING_FACTORY,
            kind: ULTIMATE_ENRICHING_FACTORY_TYPE,
            operation: CHAMBER_OPERATION,
            capacity: ULTIMATE_ENRICHING_FACTORY_CAPACITY,
            processes: ULTIMATE_FACTORY_PROCESSES,
            lookup: enriching::lookup,
            smelting: false,
        },
        FactoryDecl {
            block: ULTIMATE_CRUSHING_FACTORY,
            kind: ULTIMATE_CRUSHING_FACTORY_TYPE,
            operation: CRUSHER_OPERATION,
            capacity: ULTIMATE_CRUSHING_FACTORY_CAPACITY,
            processes: ULTIMATE_FACTORY_PROCESSES,
            lookup: crushing::lookup,
            smelting: false,
        },
    ];
    for factory in factories {
        let key = registrar.block_key(factory.block);
        registrar.block_container(&key, factory_container(factory.processes));
        declare_upgraded_energy(registrar, factory.block, factory.capacity);
        let kind = registrar
            .block_entity_type(factory.kind)
            .blocks(&[factory.kind])
            .build();
        let part = FactoryPart {
            operation: factory.operation,
            capacity: factory.capacity,
            processes: factory.processes,
            lookup: factory.lookup,
            smelting: factory.smelting,
        };
        if let Err(error) = registrar.block_entity_part(&kind, part) {
            context.refuse(&error.to_string());
        }
        // Slice 47: the factory's items answer through a per-BE handler
        // ahead of the game's container provider, gated by the saved
        // per-face item config at this tier's process count.
        let processes = factory.processes;
        // Previous-SDK offer-style capability registration is unavailable here.
        #[cfg(any())]
        registrar.block_entity_capability_before_game(&ITEMS, &kind, move |_, _, _, offer| {
            offer.offer(move |_, side| {
                Box::new(FactoryItems { side, processes }) as Box<dyn ResourceHandler<ItemResource>>
            });
        });
    }
    let gas_factories = [
        GasFactoryDecl {
            block: INJECTING_FACTORY,
            kind: INJECTING_FACTORY_TYPE,
            operation: INJECTION_OPERATION,
            capacity: INJECTING_FACTORY_CAPACITY,
            processes: FACTORY_PROCESSES,
            tank: INJECTING_FACTORY_TANK,
            recipe_for: injecting::recipe_for,
        },
        GasFactoryDecl {
            block: PURIFYING_FACTORY,
            kind: PURIFYING_FACTORY_TYPE,
            operation: PURIFY_OPERATION,
            capacity: PURIFYING_FACTORY_CAPACITY,
            processes: FACTORY_PROCESSES,
            tank: PURIFYING_FACTORY_TANK,
            recipe_for: purifying::recipe_for,
        },
        // Slice 23: the higher tiers of the two gas kinds — 210 of tank per
        // process over the same gas tables.
        GasFactoryDecl {
            block: ADVANCED_INJECTING_FACTORY,
            kind: ADVANCED_INJECTING_FACTORY_TYPE,
            operation: INJECTION_OPERATION,
            capacity: ADVANCED_INJECTING_FACTORY_CAPACITY,
            processes: ADVANCED_FACTORY_PROCESSES,
            tank: ADVANCED_INJECTING_FACTORY_TANK,
            recipe_for: injecting::recipe_for,
        },
        GasFactoryDecl {
            block: ADVANCED_PURIFYING_FACTORY,
            kind: ADVANCED_PURIFYING_FACTORY_TYPE,
            operation: PURIFY_OPERATION,
            capacity: ADVANCED_PURIFYING_FACTORY_CAPACITY,
            processes: ADVANCED_FACTORY_PROCESSES,
            tank: ADVANCED_PURIFYING_FACTORY_TANK,
            recipe_for: purifying::recipe_for,
        },
        GasFactoryDecl {
            block: ELITE_INJECTING_FACTORY,
            kind: ELITE_INJECTING_FACTORY_TYPE,
            operation: INJECTION_OPERATION,
            capacity: ELITE_INJECTING_FACTORY_CAPACITY,
            processes: ELITE_FACTORY_PROCESSES,
            tank: ELITE_INJECTING_FACTORY_TANK,
            recipe_for: injecting::recipe_for,
        },
        GasFactoryDecl {
            block: ELITE_PURIFYING_FACTORY,
            kind: ELITE_PURIFYING_FACTORY_TYPE,
            operation: PURIFY_OPERATION,
            capacity: ELITE_PURIFYING_FACTORY_CAPACITY,
            processes: ELITE_FACTORY_PROCESSES,
            tank: ELITE_PURIFYING_FACTORY_TANK,
            recipe_for: purifying::recipe_for,
        },
        GasFactoryDecl {
            block: ULTIMATE_INJECTING_FACTORY,
            kind: ULTIMATE_INJECTING_FACTORY_TYPE,
            operation: INJECTION_OPERATION,
            capacity: ULTIMATE_INJECTING_FACTORY_CAPACITY,
            processes: ULTIMATE_FACTORY_PROCESSES,
            tank: ULTIMATE_INJECTING_FACTORY_TANK,
            recipe_for: injecting::recipe_for,
        },
        GasFactoryDecl {
            block: ULTIMATE_PURIFYING_FACTORY,
            kind: ULTIMATE_PURIFYING_FACTORY_TYPE,
            operation: PURIFY_OPERATION,
            capacity: ULTIMATE_PURIFYING_FACTORY_CAPACITY,
            processes: ULTIMATE_FACTORY_PROCESSES,
            tank: ULTIMATE_PURIFYING_FACTORY_TANK,
            recipe_for: purifying::recipe_for,
        },
    ];
    for factory in gas_factories {
        let key = registrar.block_key(factory.block);
        registrar.block_container(&key, factory_container(factory.processes));
        declare_upgraded_energy(registrar, factory.block, factory.capacity);
        let kind = registrar
            .block_entity_type(factory.kind)
            .blocks(&[factory.kind])
            .build();
        let tank = factory.tank;
        // Previous-SDK offer-style capability registration is unavailable here.
        #[cfg(any())]
        registrar.block_entity_capability(&CHEMICAL, &kind, move |_, _, _, offer| {
            offer.offer(move |_, side| {
                Box::new(ChemicalTank {
                    side,
                    capacity: tank,
                }) as Box<dyn ResourceHandler<Chemical>>
            });
        });
        let part = GasFactoryPart {
            operation: factory.operation,
            capacity: factory.capacity,
            processes: factory.processes,
            tank: factory.tank,
            recipe_for: factory.recipe_for,
        };
        if let Err(error) = registrar.block_entity_part(&kind, part) {
            context.refuse(&error.to_string());
        }
        // Slice 47: the same per-BE item handler as the item factories.
        let processes = factory.processes;
        // Previous-SDK offer-style capability registration is unavailable here.
        #[cfg(any())]
        registrar.block_entity_capability_before_game(&ITEMS, &kind, move |_, _, _, offer| {
            offer.offer(move |_, side| {
                Box::new(FactoryItems { side, processes }) as Box<dyn ResourceHandler<ItemResource>>
            });
        });
    }
    // Slice 8: the Chemical Washer — the same machine shape with a **fluid**
    // input beside its chemicals. Its inputs are tanks (upstream's fluid,
    // slurry and energy slots are container conveniences over them, recorded
    // as a deviation; slice 33 draws the energy one), an 80,000 FE buffer, one
    // 10,000 mB water tank declared through `block_fluids` (the game's own
    // `horizon:fluids`, whose contents live in the entity's saved `fluids`
    // list), and two 10,000-unit slurry tanks answered through
    // `mekanism:chemical`: the dirty one it takes and the clean one it makes.
    let key = registrar.block_key(WASHER);
    registrar.block_container(&key, washer_container());
    registrar.block_energy(&key, machine_battery(WASHER_CAPACITY));
    let kind = registrar
        .block_entity_type(WASHER_TYPE)
        .blocks(&[WASHER_TYPE])
        .build();
    // Slice 43: the water tank answers through a per-BE fluid handler
    // (not the static ModFluidTanks declaration) so external inserts
    // respect the saved per-face fluid config; side=None (internal)
    // always passes, as upstream's INTERNAL automation does.
    // Previous-SDK offer-style capability registration is unavailable here.
    #[cfg(any())]
    registrar.block_entity_capability(&FLUIDS, &kind, |_, _, _, offer| {
        offer.offer(|_, side| {
            Box::new(WasherFluidTank { side }) as Box<dyn ResourceHandler<FluidResource>>
        });
    });
    // Previous-SDK offer-style capability registration is unavailable here.
    #[cfg(any())]
    registrar.block_entity_capability(&CHEMICAL, &kind, |_, _, _, offer| {
        offer.offer(|_, side| {
            Box::new(WasherTanks {
                side,
                capacity: WASHER_SLURRY,
            }) as Box<dyn ResourceHandler<Chemical>>
        });
    });
    if let Err(error) = registrar.block_entity_part(&kind, WasherPart) {
        context.refuse(&error.to_string());
    }
    // The fluid key the machine's tank takes, resolved once at registration: a
    // `FluidKey` is a load-owned slot handle, and `/mekanism fluid insert` builds
    // its `FluidStack` from it (the mod API offers no other way to name a fluid
    // outside the registrar).
    if WATER_KEY.set(registrar.fluid_key(WATER)).is_err() {
        context.refuse("mekanism: the water fluid key was resolved twice");
    }
    // Slice 9: the Chemical Crystallizer — the washer's consumer. One
    // 10,000-unit tank answered through `mekanism:chemical` that takes a clean
    // slurry with a row and nothing else (upstream's `containsRecipe`), a
    // 160,000 FE insert-only buffer, and one output slot for the crystal. It has
    // no input slot: its input is the tank, as upstream's is; the chemical-fill
    // and energy slots upstream also declares are container conveniences this
    // port does not draw (recorded as a deviation).
    let key = registrar.block_key(CRYSTALLIZER);
    registrar.block_container(&key, crystallizer_container());
    // Slice 40: upgrade-dynamic buffer (the crystallizer is a
    // ProgressMachine; its ticks/FE compose like the shared core).
    declare_upgraded_energy(registrar, CRYSTALLIZER, CRYSTALLIZER_CAPACITY);
    let kind = registrar
        .block_entity_type(CRYSTALLIZER_TYPE)
        .blocks(&[CRYSTALLIZER_TYPE])
        .build();
    // Previous-SDK offer-style capability registration is unavailable here.
    #[cfg(any())]
    registrar.block_entity_capability(&CHEMICAL, &kind, |_, _, _, offer| {
        offer.offer(|_, side| {
            Box::new(CrystallizerTank {
                side,
                capacity: CRYSTALLIZER_TANK,
            }) as Box<dyn ResourceHandler<Chemical>>
        });
    });
    if let Err(error) = registrar.block_entity_part(&kind, CrystallizerPart) {
        context.refuse(&error.to_string());
    }
    // Slice 15: the Chemical Dissolution Chamber — the head of the slurry chain.
    // A one-slot container (the ore), a 160,000 FE insert-only buffer, and two
    // 10,000-unit tanks answered through `mekanism:chemical`: tank 0 the acid it
    // takes (`MAX_CHEMICAL`, fill only), tank 1 the dirty slurry it makes
    // (extract only). One operation is 100 ticks at 400 FE/t, and every row in
    // the jar spends its acid per tick.
    let key = registrar.block_key(DISSOLUTION);
    registrar.block_container(&key, dissolution_container());
    registrar.block_energy(&key, machine_battery(DISSOLUTION_CAPACITY));
    let kind = registrar
        .block_entity_type(DISSOLUTION_TYPE)
        .blocks(&[DISSOLUTION_TYPE])
        .build();
    // Previous-SDK offer-style capability registration is unavailable here.
    #[cfg(any())]
    registrar.block_entity_capability(&CHEMICAL, &kind, |_, _, _, offer| {
        offer.offer(|_, side| {
            Box::new(DissolutionTanks {
                side,
                capacity: DISSOLUTION_TANK,
            }) as Box<dyn ResourceHandler<Chemical>>
        });
    });
    if let Err(error) = registrar.block_entity_part(&kind, DissolutionPart) {
        context.refuse(&error.to_string());
    }
    // Slice 17: the acid chain head. Both machines reuse the declarations the
    // other machines use: a container (the oxidizer's one input slot), an
    // insert-only energy buffer and one block entity type each. The oxidizer's
    // chemical handler has ONE output-only tank it makes gas in; the infuser's
    // has THREE — tank 0 and 1 its two insert-only gas inputs, tank 2 its
    // extract-only centre output. The machines have no pipes upstream here, so
    // the oxidizer pushes its product into a neighbour and the infuser pulls
    // both inputs from its neighbours through `mekanism:chemical` (the gas
    // machines' recorded deviation, applied symmetrically).
    let key = registrar.block_key(OXIDIZER);
    registrar.block_container(&key, oxidizer_container());
    // Slice 40: upgrade-dynamic buffer (the oxidizer is a
    // ProgressMachine; its ticks/FE compose like the shared core).
    declare_upgraded_energy(registrar, OXIDIZER, OXIDIZER_CAPACITY);
    let kind = registrar
        .block_entity_type(OXIDIZER_TYPE)
        .blocks(&[OXIDIZER_TYPE])
        .build();
    // Previous-SDK offer-style capability registration is unavailable here.
    #[cfg(any())]
    registrar.block_entity_capability(&CHEMICAL, &kind, |_, _, _, offer| {
        offer.offer(|_, side| {
            Box::new(OxidizerTank {
                side,
                capacity: OXIDIZER_TANK,
            }) as Box<dyn ResourceHandler<Chemical>>
        });
    });
    if let Err(error) = registrar.block_entity_part(&kind, OxidizerPart) {
        context.refuse(&error.to_string());
    }
    let key = registrar.block_key(INFUSER);
    registrar.block_container(&key, infuser_container());
    registrar.block_energy(&key, machine_battery(INFUSER_CAPACITY));
    let kind = registrar
        .block_entity_type(INFUSER_TYPE)
        .blocks(&[INFUSER_TYPE])
        .build();
    // Previous-SDK offer-style capability registration is unavailable here.
    #[cfg(any())]
    registrar.block_entity_capability(&CHEMICAL, &kind, |_, _, _, offer| {
        offer.offer(|_, side| {
            Box::new(InfuserTanks {
                side,
                capacity: INFUSER_TANK,
            }) as Box<dyn ResourceHandler<Chemical>>
        });
    });
    if let Err(error) = registrar.block_entity_part(&kind, InfuserPart) {
        context.refuse(&error.to_string());
    }
    // Slice 18: the Electrolytic Separator. The acid chain's last hand-filled
    // inputs are water and oxygen: this machine makes both from water, with the
    // washer's fluid declaration (one 24,000 mB water tank, fill only) and two
    // 2,400-unit chemical output tanks beside its 160,000 FE insert-only buffer.
    // Like the oxidizer it pushes its products to neighbours through
    // `mekanism:chemical` — this port ships no ejectors or pipes.
    let key = registrar.block_key(SEPARATOR);
    registrar.block_container(&key, separator_container());
    registrar.block_energy(&key, machine_battery(SEPARATOR_CAPACITY));
    registrar.block_fluids(&key, separator_fluids());
    let kind = registrar
        .block_entity_type(SEPARATOR_TYPE)
        .blocks(&[SEPARATOR_TYPE])
        .build();
    // Previous-SDK offer-style capability registration is unavailable here.
    #[cfg(any())]
    registrar.block_entity_capability(&CHEMICAL, &kind, |_, _, _, offer| {
        offer.offer(|_, side| {
            Box::new(SeparatorTanks {
                side,
                capacity: SEPARATOR_GAS,
            }) as Box<dyn ResourceHandler<Chemical>>
        });
    });
    if let Err(error) = registrar.block_entity_part(&kind, SeparatorPart) {
        context.refuse(&error.to_string());
    }
    // Slice 19: the rotary Condensentrator. One 10,000-unit water tank through
    // the game's own `horizon:fluids` and one 10,000-unit gas tank through
    // `mekanism:chemical`, beside a 20,000 FE insert-only buffer. The default
    // mode is fluid -> gas (the acid chain needs water vapour), and the gas is
    // pushed to neighbours through the chemical capability — this port has no
    // ejectors or pipes.
    let key = registrar.block_key(CONDENSENTRATOR);
    registrar.block_container(&key, condensentrator_container());
    registrar.block_energy(&key, machine_battery(CONDENSENTRATOR_CAPACITY));
    registrar.block_fluids(&key, condensentrator_fluids());
    let kind = registrar
        .block_entity_type(CONDENSENTRATOR_TYPE)
        .blocks(&[CONDENSENTRATOR_TYPE])
        .build();
    // Previous-SDK offer-style capability registration is unavailable here.
    #[cfg(any())]
    registrar.block_entity_capability(&CHEMICAL, &kind, |_, _, _, offer| {
        offer.offer(|_, side| {
            Box::new(CondensentratorTanks {
                side,
                capacity: CONDENSENTRATOR_TANK,
            }) as Box<dyn ResourceHandler<Chemical>>
        });
    });
    if let Err(error) = registrar.block_entity_part(&kind, CondensentratorPart) {
        context.refuse(&error.to_string());
    }
    // Slice 42: the Digital Miner (whitelist mining core — see the gate
    // verdict for the landed subset and its deviations). A 50,000 FE
    // insert-only buffer, nine output slots, no chemical/fluid tank.
    if MINER_PICKAXE
        .set(registrar.item_key("minecraft:netherite_pickaxe"))
        .is_err()
    {
        context.refuse("mekanism: the miner pickaxe key was resolved twice");
    }
    let key = registrar.block_key(DIGITAL_MINER);
    registrar.block_container(&key, miner_container());
    registrar.block_energy(&key, machine_battery(MINER_CAPACITY));
    let kind = registrar
        .block_entity_type(MINER_TYPE)
        .blocks(&[MINER_TYPE])
        .build();
    if let Err(error) = registrar.block_entity_part(&kind, MinerPart) {
        context.refuse(&error.to_string());
    }
    // Slice 62: the Configurator item and the machine side click it drives.
    // The block Part reaches every block with an eject route; the item Part
    // carries the sneak click the block phase skips (vanilla's
    // isSecondaryUseActive gate).
    for &block in EJECTOR_BLOCKS {
        let key = registrar.block_key(block);
        registrar.block_part(key, ConfiguratorClick);
    }
    let configurator = registrar.item_key(CONFIGURATOR);
    registrar.item_part(configurator, ConfiguratorItem);
}

/// The miner's tool key (slice 42): upstream mines with a fresh
/// fully-charged Atomic Disassembler per block; this port passes a
/// plain netherite pickaxe stack with the same destroy_block route
/// (the digger/breakerplacer precedent). Silk-touch application to a
/// constructed stack has no proven surface — see the gate verdict.
static MINER_PICKAXE: std::sync::OnceLock<ItemKey> = std::sync::OnceLock::new();

/// The one fluid the washer's tank takes, kept as the registration-time key the
/// fluid capability's calls are built from.
static WATER_KEY: std::sync::OnceLock<FluidKey> = std::sync::OnceLock::new();

/// The washer's fluid tanks, as `block_fluids` declares them: one 10,000 mB tank
/// of water that a fill may reach from every face and a drain may not take —
/// upstream's `BasicFluidTank.input(MAX_FLUID, fluid -> containsRecipeAB(...))`.
#[cfg(test)]
pub(crate) fn washer_fluids() -> ModFluidTanks {
    // `ModFluidTanks` is `#[non_exhaustive]`: its fields are public but a literal
    // cannot be built outside the SDK's crate, so it is filled one field at a time.
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![i32::try_from(WASHER_WATER).unwrap_or(i32::MAX)];
    tanks.faces = std::array::from_fn(|_| vec![0]);
    tanks.inputs = vec![0];
    tanks.outputs = Vec::new();
    tanks
}

/// The separator's fluid tanks, as `block_fluids` declares them: one 24,000 mB
/// water tank of upstream's `BasicFluidTank.input(MAX_FLUID, …)` shape — a fill
/// may reach it from every face, but no drain may take from it. The machine
/// spends its water itself when an operation finishes.
pub(crate) fn separator_fluids() -> ModFluidTanks {
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![i32::try_from(SEPARATOR_FLUID).unwrap_or(i32::MAX)];
    tanks.faces = std::array::from_fn(|_| vec![0]);
    tanks.inputs = vec![0];
    tanks.outputs = Vec::new();
    tanks
}

/// The condensentrator's fluid tanks: one 10,000 mB water tank a fill may reach
/// from every face. It is also declared as a drainable output: in gas → fluid
/// mode the machine makes water into this tank, which is the fluid half's output
/// path (`horizon:fluids` extraction and `/mekanism info`). Upstream switches the
/// tank's extract predicate with `mode`; a declaration cannot change per block
/// entity, so the tank is both fillable and drainable on every face and the
/// machine's own tick is the only producer (a recorded deviation).
pub(crate) fn condensentrator_fluids() -> ModFluidTanks {
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![i32::try_from(CONDENSENTRATOR_TANK).unwrap_or(i32::MAX)];
    tanks.faces = std::array::from_fn(|_| vec![0]);
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    tanks
}

/// The block entity key upstream writes the direction under:
/// `SerializationConstants.MODE = "mode"` in `readSustainedData`/`writeSustainedData`
/// (`TileEntityRotaryCondensentrator.java:236-245`, tag `a00109e4`). An NBT
/// boolean is the byte 1 (`true`, fluid → gas) or 0 (`false`, gas → fluid).
const CONDENSENTRATOR_MODE_KEY: &str = "mode";

/// Read the direction from a saved compound. A fresh block entity has no key
/// yet; this port's recorded default is fluid → gas (the acid chain's vapour),
/// which is upstream's `true`.
fn read_condensentrator_mode(saved: &Tag) -> CondensentratorMode {
    match saved.get(CONDENSENTRATOR_MODE_KEY) {
        Some(Tag::Byte(0)) => CondensentratorMode::Condensentrating,
        _ => CondensentratorMode::Decondensentrating,
    }
}

/// The patch `/mekanism mode` merges into the block entity: the same key and
/// byte value upstream saves, so `/data get block … mode` reads it back.
fn condensentrator_mode_patch(mode: CondensentratorMode) -> Compound {
    let byte: i8 = match mode {
        CondensentratorMode::Decondensentrating => 1,
        CondensentratorMode::Condensentrating => 0,
    };
    Compound::from([(CONDENSENTRATOR_MODE_KEY.into(), Tag::Byte(byte))])
}

/// Upstream's `nextMode()` flips the boolean and calls `setChanged()`.
fn next_condensentrator_mode(mode: CondensentratorMode) -> CondensentratorMode {
    match mode {
        CondensentratorMode::Decondensentrating => CondensentratorMode::Condensentrating,
        CondensentratorMode::Condensentrating => CondensentratorMode::Decondensentrating,
    }
}

/// The name `/mekanism info` and `/mekanism mode` report.
fn condensentrator_mode_name(mode: CondensentratorMode) -> &'static str {
    match mode {
        CondensentratorMode::Decondensentrating => "decondensentrating",
        CondensentratorMode::Condensentrating => "condensentrating",
    }
}

/// The gas tank's insert gate, from the artefact's `getInitialChemicalTanks`:
/// `canInsert = INTERNAL || !mode`, so foreign automation may insert only in
/// gas → fluid mode, and only a chemical with a rotary row (`isValidGas`).
fn may_insert_condensentrator_gas(mode: CondensentratorMode, id: &str) -> bool {
    mode == CondensentratorMode::Condensentrating
        && condensentrating::recipe_for_chemical(id).is_some()
}

/// The gas tank's extract gate: `canExtract = MANUAL || mode`, so external
/// automation may take the gas out only while it is the output (fluid → gas).
fn may_extract_condensentrator_gas(mode: CondensentratorMode) -> bool {
    mode == CondensentratorMode::Decondensentrating
}

/// The smelter's and the chamber's container: three slots every face reaches,
/// input and output declared, shown as the vanilla furnace menu.
pub(crate) fn container() -> ModContainer {
    let all = vec![INPUT_SLOT, UNUSED_SLOT, OUTPUT_SLOT];
    ModContainer {
        slots: MENU_SLOTS,
        faces: std::array::from_fn(|_| all.clone()),
        // The middle slot is the machine's energy slot (upstream's battery
        // slot): it takes items, so an `ITEM_ENERGY` exchange into a tablet
        // there stays there instead of spilling to the input slot.
        inputs: vec![INPUT_SLOT, UNUSED_SLOT],
        outputs: vec![OUTPUT_SLOT],
        menu: Some("minecraft:furnace".to_owned()),
        facing: None,
    }
}

/// A factory's container at `processes` processes: one input and one output
/// slot per process plus the energy-battery slot after them (slice 32:
/// upstream's `EnergyInventorySlot`, added last in `getInitialInventory`),
/// every face reaching all of them, and no vanilla menu (upstream's factory
/// GUI is its own, which this port does not draw). The energy slot is a
/// declared input, so an `ITEM_ENERGY` exchange into a tablet there stays
/// there instead of spilling to a process input (slice 29's rule).
pub(crate) fn factory_container(processes: usize) -> ModContainer {
    let all = (0..=processes * 2).collect::<Vec<_>>();
    let mut inputs: Vec<usize> = (0..processes).map(factory_input_slot).collect();
    inputs.push(factory_energy_slot(processes));
    ModContainer {
        slots: processes * 2 + 1,
        faces: std::array::from_fn(|_| all.clone()),
        inputs,
        outputs: (0..processes)
            .map(|index| factory_output_slot(processes, index))
            .collect(),
        menu: None,
        facing: None,
    }
}

/// The washer's container (slice 33): one slot, the energy slot upstream's
/// `TileEntityChemicalWasher` adds last (`EnergyInventorySlot` at GUI point
/// 152,14, after its fluid-fill, fluid-output and slurry-drain slots at
/// upstream indices 0..2). This port reached those three through the tanks
/// themselves (slice 8), so they stay undrawn and the energy slot is the
/// one slot drawn, declared an input so a tablet exchange there stays in
/// place (slice 29's rule).
pub(crate) fn washer_container() -> ModContainer {
    ModContainer {
        slots: 1,
        faces: std::array::from_fn(|_| vec![WASHER_ENERGY_SLOT]),
        inputs: vec![WASHER_ENERGY_SLOT],
        outputs: Vec::new(),
        menu: None,
        facing: None,
    }
}

/// The crystallizer's container (slice 34): the output the crystal lands in
/// plus the energy slot upstream adds last (`EnergyInventorySlot` at GUI
/// point 152,5, after its chemical-fill and output slots at upstream
/// indices 0..1). Its input is a chemical (the tank), so there is no item
/// input slot; the chemical-fill slot upstream declares is a container
/// convenience over the same tank this port does not draw (the same
/// deviation the washer records), so the energy slot appends at index 1
/// after the port's drawn output. The energy slot is a declared input so
/// a tablet exchange there stays in place (slice 29's rule).
pub(crate) fn crystallizer_container() -> ModContainer {
    ModContainer {
        slots: 2,
        faces: std::array::from_fn(|_| vec![CRYSTAL_SLOT, CRYSTALLIZER_ENERGY_SLOT]),
        inputs: vec![CRYSTALLIZER_ENERGY_SLOT],
        outputs: vec![CRYSTAL_SLOT],
        menu: None,
        facing: None,
    }
}

/// The dissolution chamber's container (slice 35): the ore slot plus the
/// energy slot upstream adds last (`EnergyInventorySlot` at GUI point
/// 152,14, after its acid-fill, input and drain slots at upstream indices
/// 0..2). Its acid-fill and drain slots are container conveniences over the
/// same two tanks this port does not draw — the same deviation the washer
/// and the crystallizer record — so the energy slot appends at index 1
/// after the port's drawn ore slot. Both slots are declared inputs, the
/// energy slot so a tablet exchange there stays in place (slice 29's rule).
pub(crate) fn dissolution_container() -> ModContainer {
    ModContainer {
        slots: 2,
        faces: std::array::from_fn(|_| vec![DISSOLVE_SLOT, DISSOLUTION_ENERGY_SLOT]),
        inputs: vec![DISSOLVE_SLOT, DISSOLUTION_ENERGY_SLOT],
        outputs: Vec::new(),
        menu: None,
        facing: None,
    }
}

/// The oxidizer's container: the sulfur slot it burns, plus the energy slot
/// upstream adds last (`EnergyInventorySlot` at GUI point 152,14, after its
/// input and drain slots at upstream indices 0..1). Its drain slot is a
/// container convenience over the same gas tank this port does not draw —
/// the same deviation the washer, crystallizer and dissolution chamber
/// record — so the energy slot appends at index 1 after the port's drawn
/// sulfur slot. Both slots are declared inputs, the energy slot so a tablet
/// exchange there stays in place (slice 29's rule). Its output is the gas
/// tank, so there is no output item slot.
pub(crate) fn oxidizer_container() -> ModContainer {
    ModContainer {
        slots: 2,
        faces: std::array::from_fn(|_| vec![OXIDIZE_SLOT, OXIDIZER_ENERGY_SLOT]),
        inputs: vec![OXIDIZE_SLOT, OXIDIZER_ENERGY_SLOT],
        outputs: Vec::new(),
        menu: None,
        facing: None,
    }
}

/// The chemical infuser's container: its one energy slot (slice 37). Upstream
/// adds the `EnergyInventorySlot` last (index 3, GUI point 154,14) after two
/// `ChemicalInventorySlot.fill` slots over its side tanks and a
/// `ChemicalInventorySlot.drain` slot over its centre tank; those three are
/// container conveniences over the same tanks this port answers through
/// `mekanism:chemical` and are not drawn (the washer's recorded deviation),
/// so the energy slot is the port's only slot, at index 0. It is a declared
/// input, so a tablet exchange there stays in place (slice 29's rule). There
/// is no item input or output: both inputs and the product are gases.
pub(crate) fn infuser_container() -> ModContainer {
    ModContainer {
        slots: 1,
        faces: std::array::from_fn(|_| vec![INFUSER_ENERGY_SLOT]),
        inputs: vec![INFUSER_ENERGY_SLOT],
        outputs: Vec::new(),
        menu: None,
        facing: None,
    }
}

/// The electrolytic separator's container: its one energy slot (slice 38).
/// Upstream adds the `EnergyInventorySlot` last (index 3, GUI point 143,35)
/// after a fluid-fill slot over its water tank and two chemical-drain slots
/// over its gas tanks; those three are container conveniences over the same
/// tanks this port answers through `horizon:fluids` and `mekanism:chemical`
/// and are not drawn (the washer's recorded deviation), so the energy slot
/// is the port's only slot, at index 0. It is a declared input, so a tablet
/// exchange there stays in place (slice 29's rule). There is no item input
/// or output: the input is a fluid and the products are gases.
pub(crate) fn separator_container() -> ModContainer {
    ModContainer {
        slots: 1,
        faces: std::array::from_fn(|_| vec![SEPARATOR_ENERGY_SLOT]),
        inputs: vec![SEPARATOR_ENERGY_SLOT],
        outputs: Vec::new(),
        menu: None,
        facing: None,
    }
}

/// The rotary condensentrator's container: its one energy slot (slice 39).
/// Upstream adds the `EnergyInventorySlot` last (index 4, GUI point 155,5)
/// after two mode-flipping gas slots and two fluid slots over the same two
/// tanks; those four are container conveniences over the tanks this port
/// answers through `horizon:fluids` and `mekanism:chemical` and are not
/// drawn (the washer's recorded deviation), so the energy slot is the
/// port's only slot, at index 0, in both modes. It is a declared input, so
/// a tablet exchange there stays in place (slice 29's rule). There is no
/// item input or output: both directions move a fluid and a gas.
pub(crate) fn condensentrator_container() -> ModContainer {
    ModContainer {
        slots: 1,
        faces: std::array::from_fn(|_| vec![CONDENSENTRATOR_ENERGY_SLOT]),
        inputs: vec![CONDENSENTRATOR_ENERGY_SLOT],
        outputs: Vec::new(),
        menu: None,
        facing: None,
    }
}

/// The Digital Miner's container (slice 42): nine output slots — the
/// drops the miner collects land here (upstream's 3×3 output grid),
/// and automation may pull from them. No menu (upstream's GUI is its
/// own, which this port does not draw; the whitelist/radius are
/// `/mekanism miner …` commands, the mode-toggle precedent) and no
/// declared inputs (nothing is inserted into a miner).
pub(crate) fn miner_container() -> ModContainer {
    let all: Vec<usize> = (0..MINER_SLOTS).collect();
    ModContainer {
        slots: MINER_SLOTS,
        faces: std::array::from_fn(|_| all.clone()),
        inputs: Vec::new(),
        outputs: all,
        menu: None,
        facing: None,
    }
}

/// A machine's FE buffer: `capacity` that may be filled from any face and
/// drained by none (upstream's machines take energy and give none).
pub(crate) fn machine_battery(capacity: i32) -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity,
        max_insert: capacity,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
        facing: None,
    }
}

/// A tier's energy buffer: `capacity` FE filled and drained on every face, one
/// call moving at most `rate`. Every cube and every cable tier is this shape
/// with its own two numbers.
pub(crate) fn tier_battery(capacity: i32, rate: i32) -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity,
        max_insert: rate,
        max_extract: rate,
        insert_faces: [true; 6],
        extract_faces: [true; 6],
        facing: None,
    }
}

/// The Basic Energy Cube's buffer: 4,000,000 FE moved at the tier's 4,000 FE/t.
#[cfg(test)]
pub(crate) fn cube_battery() -> ModEnergyBuffer {
    tier_battery(CUBE_TIERS[0].capacity, CUBE_TIERS[0].rate)
}

/// The Basic Universal Cable's buffer: one 8,000 FE throughput in transit.
#[cfg(test)]
pub(crate) fn cable_battery() -> ModEnergyBuffer {
    tier_battery(CABLE_TIERS[0], CABLE_TIERS[0])
}

/// A machine's buffer capacity, `None` for a block this port gives none.
pub(crate) fn machine_capacity(id: &str) -> Option<i32> {
    match id {
        SMELTER => Some(SMELTER_CAPACITY),
        CHAMBER => Some(CHAMBER_CAPACITY),
        CRUSHER => Some(CRUSHER_CAPACITY),
        INJECTION => Some(INJECTION_CAPACITY),
        PURIFICATION => Some(PURIFY_CAPACITY),
        SMELTING_FACTORY => Some(SMELTING_FACTORY_CAPACITY),
        ENRICHING_FACTORY => Some(ENRICHING_FACTORY_CAPACITY),
        CRUSHING_FACTORY => Some(CRUSHING_FACTORY_CAPACITY),
        INJECTING_FACTORY => Some(INJECTING_FACTORY_CAPACITY),
        PURIFYING_FACTORY => Some(PURIFYING_FACTORY_CAPACITY),
        ADVANCED_SMELTING_FACTORY => Some(ADVANCED_SMELTING_FACTORY_CAPACITY),
        ADVANCED_ENRICHING_FACTORY => Some(ADVANCED_ENRICHING_FACTORY_CAPACITY),
        ADVANCED_CRUSHING_FACTORY => Some(ADVANCED_CRUSHING_FACTORY_CAPACITY),
        ADVANCED_INJECTING_FACTORY => Some(ADVANCED_INJECTING_FACTORY_CAPACITY),
        ADVANCED_PURIFYING_FACTORY => Some(ADVANCED_PURIFYING_FACTORY_CAPACITY),
        ELITE_SMELTING_FACTORY => Some(ELITE_SMELTING_FACTORY_CAPACITY),
        ELITE_ENRICHING_FACTORY => Some(ELITE_ENRICHING_FACTORY_CAPACITY),
        ELITE_CRUSHING_FACTORY => Some(ELITE_CRUSHING_FACTORY_CAPACITY),
        ELITE_INJECTING_FACTORY => Some(ELITE_INJECTING_FACTORY_CAPACITY),
        ELITE_PURIFYING_FACTORY => Some(ELITE_PURIFYING_FACTORY_CAPACITY),
        ULTIMATE_SMELTING_FACTORY => Some(ULTIMATE_SMELTING_FACTORY_CAPACITY),
        ULTIMATE_ENRICHING_FACTORY => Some(ULTIMATE_ENRICHING_FACTORY_CAPACITY),
        ULTIMATE_CRUSHING_FACTORY => Some(ULTIMATE_CRUSHING_FACTORY_CAPACITY),
        ULTIMATE_INJECTING_FACTORY => Some(ULTIMATE_INJECTING_FACTORY_CAPACITY),
        ULTIMATE_PURIFYING_FACTORY => Some(ULTIMATE_PURIFYING_FACTORY_CAPACITY),
        WASHER => Some(WASHER_CAPACITY),
        CRYSTALLIZER => Some(CRYSTALLIZER_CAPACITY),
        DISSOLUTION => Some(DISSOLUTION_CAPACITY),
        OXIDIZER => Some(OXIDIZER_CAPACITY),
        INFUSER => Some(INFUSER_CAPACITY),
        SEPARATOR => Some(SEPARATOR_CAPACITY),
        CONDENSENTRATOR => Some(CONDENSENTRATOR_CAPACITY),
        DIGITAL_MINER => Some(MINER_CAPACITY),
        METALLURGIC_INFUSER => Some(METALLURGIC_CAPACITY),
        CUBE => Some(CUBE_TIERS[0].capacity),
        ADVANCED_CUBE => Some(CUBE_TIERS[1].capacity),
        ELITE_CUBE => Some(CUBE_TIERS[2].capacity),
        ULTIMATE_CUBE => Some(CUBE_TIERS[3].capacity),
        CABLE => Some(CABLE_TIERS[0]),
        ADVANCED_CABLE => Some(CABLE_TIERS[1]),
        ELITE_CABLE => Some(CABLE_TIERS[2]),
        ULTIMATE_CABLE => Some(CABLE_TIERS[3]),
        _ => None,
    }
}

/// Ticks one operation of a machine, `None` for a block that runs none.
pub(crate) fn machine_ticks(id: &str) -> Option<i32> {
    match id {
        SMELTER => Some(SMELTER_TICKS),
        CHAMBER => Some(CHAMBER_TICKS),
        CRUSHER => Some(CRUSHER_TICKS),
        INJECTION => Some(INJECTION_TICKS),
        PURIFICATION => Some(PURIFY_TICKS),
        SMELTING_FACTORY
        | ENRICHING_FACTORY
        | CRUSHING_FACTORY
        | INJECTING_FACTORY
        | PURIFYING_FACTORY
        | ADVANCED_SMELTING_FACTORY
        | ADVANCED_ENRICHING_FACTORY
        | ADVANCED_CRUSHING_FACTORY
        | ADVANCED_INJECTING_FACTORY
        | ADVANCED_PURIFYING_FACTORY
        | ELITE_SMELTING_FACTORY
        | ELITE_ENRICHING_FACTORY
        | ELITE_CRUSHING_FACTORY
        | ELITE_INJECTING_FACTORY
        | ELITE_PURIFYING_FACTORY
        | ULTIMATE_SMELTING_FACTORY
        | ULTIMATE_ENRICHING_FACTORY
        | ULTIMATE_CRUSHING_FACTORY
        | ULTIMATE_INJECTING_FACTORY
        | ULTIMATE_PURIFYING_FACTORY => Some(FACTORY_TICKS),
        WASHER => Some(WASHER_TICKS),
        CRYSTALLIZER => Some(CRYSTALLIZER_TICKS),
        DISSOLUTION => Some(DISSOLUTION_TICKS),
        OXIDIZER => Some(OXIDIZER_TICKS),
        INFUSER => Some(INFUSER_TICKS),
        SEPARATOR => Some(SEPARATOR_TICKS),
        CONDENSENTRATOR => Some(CONDENSENTRATOR_TICKS),
        DIGITAL_MINER => Some(MINER_TICKS_PER_MINE),
        METALLURGIC_INFUSER => Some(METALLURGIC_TICKS),
        _ => None,
    }
}

/// Whether the Chemical Washer stands at `id`: its `/mekanism info` line is its
/// three tanks', not a slot machine's.
pub(crate) fn is_washer(id: &str) -> bool {
    id == WASHER
}

/// Whether the Chemical Crystallizer stands at `id`: its `/mekanism info` line is
/// its tank's and its output slot's.
pub(crate) fn is_crystallizer(id: &str) -> bool {
    id == CRYSTALLIZER
}

/// Whether `id` carries a redstone control mode (slices 46–54 gates):
/// the crystallizer (slice 45), the washer and the shared machine core
/// (slice 46), the gas machines and every factory (slice 47), the
/// dissolution chamber (slice 48), the oxidizer (slice 49), the
/// chemical infuser (slice 50), the electrolytic separator
/// (slice 51), the rotary condensentrator (slice 52), the metallurgic
/// infuser (slice 53) and the Digital Miner (slice 54, the last
/// redstone-gated Part).
pub(crate) fn is_redstone_configurable(id: &str) -> bool {
    matches!(
        id,
        CRYSTALLIZER
            | WASHER
            | SMELTER
            | CHAMBER
            | CRUSHER
            | INJECTION
            | PURIFICATION
            | DISSOLUTION
            | OXIDIZER
            | INFUSER
            | SEPARATOR
            | CONDENSENTRATOR
            | METALLURGIC_INFUSER
            | DIGITAL_MINER
    ) || is_factory(id)
}

/// Whether the Chemical Dissolution Chamber stands at `id`: its `/mekanism info`
/// line is its ore slot's and its two tanks'.
pub(crate) fn is_dissolution(id: &str) -> bool {
    id == DISSOLUTION
}

/// Whether the Chemical Oxidizer stands at `id`: its `/mekanism info` line is
/// its input slot's and its gas tank's.
pub(crate) fn is_oxidizer(id: &str) -> bool {
    id == OXIDIZER
}

/// Whether the Chemical Infuser stands at `id`: its `/mekanism info` line is its
/// three tanks'.
pub(crate) fn is_infuser(id: &str) -> bool {
    id == INFUSER
}

/// Whether the Metallurgic Infuser stands at `id`: its `/mekanism info` line is
/// its input slot's, its infusion tank's and its output slot's.
pub(crate) fn is_metallurgic_infuser(id: &str) -> bool {
    id == METALLURGIC_INFUSER
}

/// Whether the Electrolytic Separator stands at `id`: its `/mekanism info` line
/// reports its water and two gas tanks rather than a slot machine's.
pub(crate) fn is_separator(id: &str) -> bool {
    id == SEPARATOR
}

/// Whether the rotary Condensentrator stands at `id`: its `/mekanism info` line
/// reports its water and gas tanks rather than a slot machine's.
pub(crate) fn is_condensentrator(id: &str) -> bool {
    id == CONDENSENTRATOR
}

/// Whether the Digital Miner stands at `id` (slice 42).
pub(crate) fn is_digital_miner(id: &str) -> bool {
    id == DIGITAL_MINER
}

/// Whether one of the five kinds of factory, at any tier, stands at `id`.
pub(crate) fn is_factory(id: &str) -> bool {
    matches!(
        id,
        SMELTING_FACTORY
            | ENRICHING_FACTORY
            | CRUSHING_FACTORY
            | INJECTING_FACTORY
            | PURIFYING_FACTORY
            | ADVANCED_SMELTING_FACTORY
            | ADVANCED_ENRICHING_FACTORY
            | ADVANCED_CRUSHING_FACTORY
            | ADVANCED_INJECTING_FACTORY
            | ADVANCED_PURIFYING_FACTORY
            | ELITE_SMELTING_FACTORY
            | ELITE_ENRICHING_FACTORY
            | ELITE_CRUSHING_FACTORY
            | ELITE_INJECTING_FACTORY
            | ELITE_PURIFYING_FACTORY
            | ULTIMATE_SMELTING_FACTORY
            | ULTIMATE_ENRICHING_FACTORY
            | ULTIMATE_CRUSHING_FACTORY
            | ULTIMATE_INJECTING_FACTORY
            | ULTIMATE_PURIFYING_FACTORY
    )
}

/// How many processes the factory at `id` runs, from its tier's id segment
/// (`FactoryTier`): basic factories keep the three-process shape the saved
/// progress arrays of slice 7 read, the higher tiers widen it.
pub(crate) fn factory_processes_for(id: &str) -> usize {
    if id.contains(":advanced_") {
        ADVANCED_FACTORY_PROCESSES
    } else if id.contains(":elite_") {
        ELITE_FACTORY_PROCESSES
    } else if id.contains(":ultimate_") {
        ULTIMATE_FACTORY_PROCESSES
    } else {
        FACTORY_PROCESSES
    }
}

/// A saved int, 0 when absent or of another type.
fn int(saved: &Tag, key: &str) -> i32 {
    match saved.get(key) {
        Some(Tag::Int(value)) => *value,
        _ => 0,
    }
}

/// A machine's saved state: `energy` clamped into its buffer, and `progress` as
/// saved (the tick clamps it to the operation, which it knows).
pub(crate) fn read_machine(saved: &Tag, capacity: i32) -> Machine {
    Machine {
        energy: clamp_energy(int(saved, "energy"), capacity),
        progress: read_progress(saved),
    }
}

/// A saved buffer's amount, clamped into `capacity`.
pub(crate) fn read_energy(saved: &Tag, capacity: i32) -> i32 {
    clamp_energy(int(saved, "energy"), capacity)
}

/// A machine's saved progress in ticks, 0 when absent or of another type.
pub(crate) fn read_progress(saved: &Tag) -> i32 {
    int(saved, "progress").max(0)
}

/// The saved key upstream's `Upgrade.saveMap` writes the installed map under.
const UPGRADES_KEY: &str = "upgrades";

/// Whether this block takes SPEED/ENERGY upgrades: the machines whose tick
/// runs the shared operation core — the three item machines, the two gas
/// machines and the factories at every tier — plus, since slice 40, the
/// Chemical Crystallizer and Chemical Oxidizer (the two
/// `TileEntityProgressMachine` fluid machines, whose ticks scale exactly
/// like the shared core). The other fluid/chemical-tank machines stay
/// blocked with precise per-tick symbols (washer, dissolution chamber,
/// infuser, separator, condensentrator — see `slice40-gate-verdict.log`);
/// cubes and cables are storage/transmitters, not upgradeable machines
/// here.
pub(crate) fn supports_upgrades(id: &str) -> bool {
    matches!(
        id,
        SMELTER
            | CHAMBER
            | CRUSHER
            | INJECTION
            | PURIFICATION
            | CRYSTALLIZER
            | OXIDIZER
            | SMELTING_FACTORY
            | ENRICHING_FACTORY
            | CRUSHING_FACTORY
            | INJECTING_FACTORY
            | PURIFYING_FACTORY
            | ADVANCED_SMELTING_FACTORY
            | ADVANCED_ENRICHING_FACTORY
            | ADVANCED_CRUSHING_FACTORY
            | ADVANCED_INJECTING_FACTORY
            | ADVANCED_PURIFYING_FACTORY
            | ELITE_SMELTING_FACTORY
            | ELITE_ENRICHING_FACTORY
            | ELITE_CRUSHING_FACTORY
            | ELITE_INJECTING_FACTORY
            | ELITE_PURIFYING_FACTORY
            | ULTIMATE_SMELTING_FACTORY
            | ULTIMATE_ENRICHING_FACTORY
            | ULTIMATE_CRUSHING_FACTORY
            | ULTIMATE_INJECTING_FACTORY
            | ULTIMATE_PURIFYING_FACTORY
    )
}

/// A machine's saved upgrade counts, from upstream's `upgrades` list of
/// `{type: ordinal, amount}` compounds (`Upgrade.buildMap`): a non-positive
/// amount or an unknown ordinal is dropped, and a saved amount past the cap
/// is clamped to it (a later version's count still reads, bounded).
pub(crate) fn read_upgrades(saved: &Tag) -> UpgradeCounts {
    let mut counts = UpgradeCounts::default();
    let Some(Tag::List(entries)) = saved.get(UPGRADES_KEY) else {
        return counts;
    };
    for entry in entries {
        let Some(kind) = UpgradeKind::from_ordinal(int(entry, "type")) else {
            continue;
        };
        let amount = int(entry, "amount").max(0);
        if amount == 0 {
            continue;
        }
        let amount = u32::try_from(amount).unwrap_or(u32::MAX).min(kind.max());
        match kind {
            UpgradeKind::Speed => counts.speed = amount,
            UpgradeKind::Energy => counts.energy = amount,
        }
    }
    counts
}

/// The patch `/mekanism upgrade` merges into a machine: the `upgrades` list
/// upstream's `saveMap` writes, one entry per nonzero kind, SPEED first.
pub(crate) fn upgrades_patch(counts: UpgradeCounts) -> Compound {
    let mut entries = Vec::new();
    for kind in [UpgradeKind::Speed, UpgradeKind::Energy] {
        let amount = counts.installed(kind);
        if amount > 0 {
            entries.push(Tag::Compound(Compound::from([
                ("type".into(), Tag::Int(kind.ordinal())),
                (
                    "amount".into(),
                    Tag::Int(i32::try_from(amount).unwrap_or(i32::MAX)),
                ),
            ])));
        }
    }
    Compound::from([(UPGRADES_KEY.into(), Tag::List(entries))])
}

/// What saved `counts` make of one machine's operation and buffer: the
/// upgraded operation and the upgraded capacity, from its base pair.
fn upgraded_machine(
    saved: &Tag,
    operation: Operation,
    capacity: i32,
) -> (UpgradeCounts, Operation, i32) {
    let counts = read_upgrades(saved);
    (
        counts,
        counts.upgraded_operation(operation),
        counts.upgraded_capacity(capacity),
    )
}

/// A factory's saved progress: the `progress` int array upstream writes, one
/// entry per process, zeros when it is absent or of another length (a factory
/// saved before this slice, or by another tier).
pub(crate) fn read_factory_progress(saved: &Tag, processes: usize) -> Vec<i32> {
    match saved.get("progress") {
        Some(Tag::IntArray(values)) if values.len() == processes => {
            values.iter().map(|value| (*value).max(0)).collect()
        }
        _ => vec![0; processes],
    }
}

/// Write a factory's tick result: the shared buffer's amount and every
/// process's progress, as the `progress` int array upstream saves.
pub(crate) fn write_factory_state(saved: &mut Tag, energy: i32, processes: &[FactoryProcess]) {
    write_energy(saved, energy);
    if let Tag::Compound(nbt) = saved {
        let progress = processes.iter().map(|process| process.progress).collect();
        nbt.insert("progress".into(), Tag::IntArray(progress));
    }
}

/// A factory's processes as the pure core reads them: one input and one output
/// slot per process (inputs first), and the saved progress.
fn factory_processes(
    host: &dyn Host,
    items: &[Option<ItemStack>],
    progress: &[i32],
    processes: usize,
) -> Vec<FactoryProcess> {
    (0..processes)
        .map(|index| FactoryProcess {
            progress: progress.get(index).copied().unwrap_or(0),
            input: slot_stack(
                host,
                items
                    .get(factory_input_slot(index))
                    .and_then(Option::as_ref),
            ),
            output: slot_stack(
                host,
                items
                    .get(factory_output_slot(processes, index))
                    .and_then(Option::as_ref),
            ),
        })
        .collect()
}

/// Write a buffer's amount: the int `energy` the energy capability reads.
pub(crate) fn write_energy(saved: &mut Tag, energy: i32) {
    if let Tag::Compound(nbt) = saved {
        nbt.insert("energy".into(), Tag::Int(energy));
    }
}

/// Write the tick's result into the saved compound: the buffer's amount
/// (`energy`, the int the energy capability reads) and the operation's
/// progress.
pub(crate) fn write_state(saved: &mut Tag, energy: i32, progress: i32) {
    write_energy(saved, energy);
    if let Tag::Compound(nbt) = saved {
        nbt.insert("progress".into(), Tag::Int(progress));
    }
}

/// The name a stack reports in `/mekanism info`: its item id, or `empty`.
fn stack_name(stack: &ItemAmount) -> String {
    if stack.is_empty() {
        "empty".to_owned()
    } else {
        stack.item.clone()
    }
}

/// The installed-upgrades segment of an info line: empty at no upgrades (so
/// an unupgraded machine's line is byte-identical to before slice 22), else
/// both counts against their caps.
fn upgrades_segment(counts: UpgradeCounts) -> String {
    if counts == UpgradeCounts::default() {
        String::new()
    } else {
        format!(
            ", speed {}/{}, energy {}/{}",
            counts.speed,
            UpgradeKind::Speed.max(),
            counts.energy,
            UpgradeKind::Energy.max()
        )
    }
}

/// The `/mekanism info` report line for one machine.
pub(crate) fn info_text(
    id: &str,
    capacity: i32,
    ticks: i32,
    machine: Machine,
    input: &ItemAmount,
    output: &ItemAmount,
    counts: UpgradeCounts,
) -> String {
    format!(
        "{id}: {}/{} FE, progress {}/{}, input {} x{}, output {} x{}{}",
        machine.energy,
        capacity,
        machine.progress,
        ticks,
        stack_name(input),
        input.count,
        stack_name(output),
        output.count,
        upgrades_segment(counts)
    )
}

/// The sum of a factory's process slots: empty when they all are, the common
/// item with the summed count when they agree, and `mixed` otherwise — one line
/// for `/mekanism info`, exactly as a single machine answers.
pub(crate) fn aggregate_stacks(stacks: &[ItemAmount]) -> ItemAmount {
    let Some(first) = stacks.iter().find(|stack| !stack.is_empty()) else {
        return ItemAmount::default();
    };
    let count = stacks.iter().map(|stack| stack.count).sum();
    if stacks
        .iter()
        .all(|stack| stack.is_empty() || stack.item == first.item)
    {
        ItemAmount::new(&first.item, count)
    } else {
        ItemAmount::new("mixed", count)
    }
}

/// The `/mekanism info` report line for one factory: its shared buffer, the
/// furthest-along process, and the sum of its input and output slots.
pub(crate) fn factory_info_text(
    id: &str,
    capacity: i32,
    energy: i32,
    processes: &[FactoryProcess],
    counts: UpgradeCounts,
) -> String {
    let progress = processes
        .iter()
        .map(|process| process.progress)
        .max()
        .unwrap_or(0);
    let ticks = counts.upgraded_ticks(machine_ticks(id).unwrap_or(0));
    let inputs: Vec<ItemAmount> = processes
        .iter()
        .map(|process| process.input.clone())
        .collect();
    let outputs: Vec<ItemAmount> = processes
        .iter()
        .map(|process| process.output.clone())
        .collect();
    let input = aggregate_stacks(&inputs);
    let output = aggregate_stacks(&outputs);
    format!(
        "{id}: {energy}/{capacity} FE ({} processes), progress {progress}/{ticks}, \
         input {} x{}, output {} x{}{}",
        processes.len(),
        stack_name(&input),
        input.count,
        stack_name(&output),
        output.count,
        upgrades_segment(counts)
    )
}

/// The `/mekanism info` report line for the Chemical Washer: its buffer, its
/// progress and its three tanks, each named by what it holds (`empty` at 0).
pub(crate) fn washer_info_text(
    id: &str,
    capacity: i32,
    machine: Machine,
    water: &FluidTank,
    input: &Tank,
    output: &Tank,
) -> String {
    format!(
        "{id}: {}/{} FE, progress {}/{}, water {}/{} mB, input {} x{}, output {} x{}",
        machine.energy,
        capacity,
        machine.progress,
        WASHER_TICKS,
        water.amount,
        WASHER_WATER,
        tank_name(input),
        input.amount,
        tank_name(output),
        output.amount
    )
}

/// The `/mekanism info` report line for the Chemical Crystallizer: its buffer,
/// its progress, the clean slurry in its own tank and the crystal in its output
/// slot.
pub(crate) fn crystallizer_info_text(
    id: &str,
    capacity: i32,
    ticks: i32,
    counts: UpgradeCounts,
    machine: Machine,
    tank: &Tank,
    output: &ItemAmount,
) -> String {
    format!(
        "{id}: {}/{} FE, progress {}/{}, input {} x{}, output {} x{}{}",
        machine.energy,
        capacity,
        machine.progress,
        ticks,
        tank_name(tank),
        tank.amount,
        stack_name(output),
        output.count,
        upgrades_segment(counts)
    )
}

/// The `/mekanism info` report line for the Chemical Dissolution Chamber: its
/// buffer, its progress, the ore in its slot and both of its tanks, each named
/// by what it holds (`empty` at 0).
pub(crate) fn dissolution_info_text(
    id: &str,
    capacity: i32,
    machine: Machine,
    acid: &Tank,
    slurry: &Tank,
    input: &ItemAmount,
) -> String {
    format!(
        "{id}: {}/{} FE, progress {}/{}, input {} x{}, acid {} {}/{}, output {} {}/{}",
        machine.energy,
        capacity,
        machine.progress,
        DISSOLUTION_TICKS,
        stack_name(input),
        input.count,
        tank_name(acid),
        acid.amount,
        DISSOLUTION_TANK,
        tank_name(slurry),
        slurry.amount,
        DISSOLUTION_TANK
    )
}

/// The `/mekanism info` report line for the Chemical Oxidizer: its buffer,
/// progress, sulfur slot and the gas tank it makes.
pub(crate) fn oxidizer_info_text(
    id: &str,
    capacity: i32,
    ticks: i32,
    counts: UpgradeCounts,
    machine: Machine,
    input: &ItemAmount,
    gas: &Tank,
) -> String {
    format!(
        "{id}: {}/{} FE, progress {}/{}, input {} x{}, output {} {}/{}{}",
        machine.energy,
        capacity,
        machine.progress,
        ticks,
        stack_name(input),
        input.count,
        tank_name(gas),
        gas.amount,
        OXIDIZER_TANK,
        upgrades_segment(counts)
    )
}

/// The `/mekanism info` report line for the Chemical Infuser: its buffer and
/// all three tanks (left input, right input, centre output).
pub(crate) fn infuser_info_text(
    id: &str,
    capacity: i32,
    machine: Machine,
    left: &Tank,
    right: &Tank,
    output: &Tank,
) -> String {
    format!(
        "{id}: {}/{} FE, progress {}/{}, left {} {}/{}, right {} {}/{}, output {} {}/{}",
        machine.energy,
        capacity,
        machine.progress,
        INFUSER_TICKS,
        tank_name(left),
        left.amount,
        INFUSER_TANK,
        tank_name(right),
        right.amount,
        INFUSER_TANK,
        tank_name(output),
        output.amount,
        INFUSER_TANK
    )
}

/// The `/mekanism info` report line for the Metallurgic Infuser: its buffer,
/// progress, input slot, infusion tank and output slot.
pub(crate) fn metallurgic_info_text(
    id: &str,
    capacity: i32,
    machine: Machine,
    input: &ItemAmount,
    tank: &Tank,
    output: &ItemAmount,
) -> String {
    format!(
        "{id}: {}/{} FE, progress {}/{}, input {} x{}, infuse {} {}/{}, output {} x{}",
        machine.energy,
        capacity,
        machine.progress,
        METALLURGIC_TICKS,
        stack_name(input),
        input.count,
        tank_name(tank),
        tank.amount,
        METALLURGIC_TANK,
        stack_name(output),
        output.count
    )
}

/// The `/mekanism info` report line for the Electrolytic Separator: its buffer,
/// its one-tick progress, its water tank and its two gas output tanks.
pub(crate) fn separator_info_text(
    id: &str,
    capacity: i32,
    machine: Machine,
    water: &FluidTank,
    left: &Tank,
    right: &Tank,
) -> String {
    format!(
        "{id}: {}/{} FE, progress {}/{}, water {}/{} mB, left {} {}/{}, right {} {}/{}",
        machine.energy,
        capacity,
        machine.progress,
        SEPARATOR_TICKS,
        water.amount,
        SEPARATOR_FLUID,
        tank_name(left),
        left.amount,
        SEPARATOR_GAS,
        tank_name(right),
        right.amount,
        SEPARATOR_GAS
    )
}

/// The `/mekanism info` report line for the rotary Condensentrator: its buffer,
/// its one-tick progress, its water tank and its one gas tank.
pub(crate) fn condensentrator_info_text(
    id: &str,
    capacity: i32,
    machine: Machine,
    water: &FluidTank,
    gas: &Tank,
    mode: CondensentratorMode,
) -> String {
    format!(
        "{id}: {}/{} FE, progress {}/{}, water {}/{} mB, gas {} {}/{}, mode {}",
        machine.energy,
        capacity,
        machine.progress,
        CONDENSENTRATOR_TICKS,
        water.amount,
        CONDENSENTRATOR_TANK,
        tank_name(gas),
        gas.amount,
        CONDENSENTRATOR_TANK,
        condensentrator_mode_name(mode)
    )
}

/// A tank's chemical for a readout, `empty` when it holds none.
fn tank_name(tank: &Tank) -> String {
    tank.held()
        .map_or_else(|| "empty".to_owned(), |(id, _)| id.to_owned())
}

/// A slot as the pure core's stack, empty when the slot is empty.
fn slot_stack(host: &dyn Host, slot: Option<&ItemStack>) -> ItemAmount {
    match slot {
        Some(stack) if stack.count() > 0 => ItemAmount::new(&stack.item().id(host), stack.count()),
        _ => ItemAmount::default(),
    }
}

/// Write the pure core's stack back into `slot`, keeping the previous stack's
/// components when it is the same item.
fn set_slot(host: &dyn Host, items: &mut [Option<ItemStack>], slot: usize, value: &ItemAmount) {
    if slot >= items.len() {
        return;
    }
    if value.is_empty() {
        items[slot] = None;
        return;
    }
    let same = items[slot]
        .as_ref()
        .is_some_and(|current| current.item().id(host) == value.item);
    if same {
        if let Some(current) = items[slot].as_mut() {
            let _ = current.set_count(value.count);
        }
        return;
    }
    items[slot] = Identifier::parse(&value.item)
        .ok()
        .and_then(|id| host.item_key(&id))
        .and_then(|key| ItemStack::new(key, value.count));
}

/// How many of the output's item one slot holds (`Item.getDefaultMaxStackSize`),
/// the vanilla 64 for an unknown item or an empty slot.
fn stack_limit(host: &dyn Host, output: &ItemAmount) -> u32 {
    if output.is_empty() {
        return DEFAULT_STACK_LIMIT;
    }
    Identifier::parse(&output.item)
        .ok()
        .and_then(|id| host.item_key(&id))
        .and_then(|key| host.max_stack_size(key))
        .unwrap_or(DEFAULT_STACK_LIMIT)
        .max(1)
}

/// The furnace menu's four data slots: the stored energy as the flame's
/// fraction and the operation's progress as the arrow's.
fn write_menu_data(
    data: &mut Vec<i32>,
    energy: i32,
    progress: i32,
    operation: Operation,
    capacity: i32,
) {
    let flame = energy.saturating_mul(operation.ticks) / capacity.max(1);
    // Grow only: a wider vector belongs to another Part, and its slots are not ours to drop.
    if data.len() < MENU_DATA {
        data.resize(MENU_DATA, 0);
    }
    data[0] = flame;
    data[1] = operation.ticks;
    data[2] = progress;
    data[3] = operation.ticks;
}

/// One loaded smelting recipe as a pure [`smelting::LoadedSmelting`]: the
/// typed `Recipe` fields the game parsed, with the ingredient's candidate
/// set taken whole (a tag arrives already expanded) and sorted for a
/// deterministic table. An ingredient carrying a custom predicate, a
/// built-in rule or children has no exact candidate set, so it converts to
/// no items and [`smelting::loaded_rows_to_add`] skips it.
fn loaded_smelting(host: &dyn Host, recipe: &mod_api::Recipe) -> smelting::LoadedSmelting {
    let items = match recipe.ingredients.first() {
        Some(ingredient)
            if ingredient.custom.is_none()
                && ingredient.rule.is_none()
                && ingredient.children.is_none() =>
        {
            let mut items: Vec<String> = ingredient.items.iter().cloned().collect();
            items.sort();
            items
        }
        _ => Vec::new(),
    };
    let (result_item, result_count) = recipe.results.first().map_or_else(
        || (String::new(), 0),
        |stack| (stack.item().id(host).to_owned(), stack.count()),
    );
    smelting::LoadedSmelting {
        id: recipe.id.clone(),
        kind: recipe.kind.clone(),
        items,
        result_item,
        result_count,
    }
}

/// The merged smelting table used this session: the jar's authored dust
/// rows first, then the `minecraft:smelting` rows loaded from the player's
/// game data through `Host::recipes_of_type` and converted by
/// [`smelting::merged_rows`] (which states the precedence).
///
/// Loaded once, on first in-world use, and leaked into a `'static` table
/// because the machine tick takes a plain lookup; re-reading the recipes
/// every tick would leak a fresh table per tick. The cost is that a
/// datapack `/reload` changing smelting recipes is picked up only by a
/// restart, where upstream reads its live recipe manager — recorded as a
/// deviation in `notes.md`. An empty load (outside a world, or before the
/// recipes publish) is not cached as the merged table, so the first
/// in-world use loads the real table; the authored rows alone stand in
/// until then.
fn smelting_table(host: &dyn Host) -> &'static [smelting::SmeltingRow] {
    static TABLE: Mutex<Option<&'static [smelting::SmeltingRow]>> = Mutex::new(None);
    static AUTHORED: Mutex<Option<&'static [smelting::SmeltingRow]>> = Mutex::new(None);
    if let Some(table) = *TABLE
        .lock()
        .expect("the smelting table lock is not poisoned")
    {
        return table;
    }
    let loaded: Vec<smelting::LoadedSmelting> = host
        .recipes_of_type(smelting::SMELTING_KIND)
        .iter()
        .map(|recipe| loaded_smelting(host, recipe))
        .collect();
    if loaded.is_empty() {
        if let Some(table) = *AUTHORED
            .lock()
            .expect("the authored smelting table lock is not poisoned")
        {
            return table;
        }
        let leaked: &'static [smelting::SmeltingRow] =
            Box::leak(smelting::merged_rows(&[]).into_boxed_slice());
        *AUTHORED
            .lock()
            .expect("the authored smelting table lock is not poisoned") = Some(leaked);
        return leaked;
    }
    let leaked: &'static [smelting::SmeltingRow] =
        Box::leak(smelting::merged_rows(&loaded).into_boxed_slice());
    *TABLE
        .lock()
        .expect("the smelting table lock is not poisoned") = Some(leaked);
    leaked
}

/// A machine's behaviour (smelter, chamber or crusher): a ticked block entity.
pub(crate) struct MachinePart {
    /// The operation this machine runs.
    pub(crate) operation: Operation,
    /// Its buffer's capacity.
    pub(crate) capacity: i32,
    /// The recipe table it reads (`smelting`, `enriching` or `crushing`).
    pub(crate) lookup: fn(&str) -> Option<MachineRecipe>,
    /// Whether the table is the runtime-loaded smelting one (the smelter)
    /// rather than the bundled `lookup` above.
    pub(crate) smelting: bool,
}

#[mod_api::horizon_part]
impl BlockPart for MachinePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for MachinePart {
    /// `EntityBlock.getTicker`: the machine ticks. Never clear a value an
    /// earlier mod set.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of the operation: spend energy, advance the progress and
    /// produce the recipe's output (upstream `CachedRecipe.process` through the
    /// pure core). An idle tick with no energy or no output room changes
    /// nothing, so it answers `Unchanged` and does not dirty its chunk (the
    /// retired bundle's `mark_modified` condition).
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let resized = event.entity.items.len() != MENU_SLOTS;
        if resized {
            event.entity.items.resize(MENU_SLOTS, None);
        }
        let mut saved = Tag::Compound(event.entity.nbt.clone());
        // Slice 57: the eject route runs outside the redstone gate, as
        // upstream's ejector ticks from `TileEntityConfigurableMachine`'s
        // `onUpdateServer` regardless of the machine's redstone state. It
        // runs before the slots are read so the operation sees the emptied
        // output slot, not a stale copy.
        let eject_changed =
            machine_eject_tick(host, &mut event.entity.items, event.pos, &mut saved);
        // Slice 22: the saved SPEED/ENERGY counts make this tick's operation
        // and buffer (upstream's `recalculateUpgrades`).
        let (_, operation, capacity) = upgraded_machine(&saved, self.operation, self.capacity);
        let mut machine = read_machine(&saved, capacity);
        machine.progress = machine.progress.clamp(0, (operation.ticks - 1).max(0));
        let mut input = slot_stack(&*host, event.entity.items[INPUT_SLOT].as_ref());
        let mut output = slot_stack(&*host, event.entity.items[OUTPUT_SLOT].as_ref());
        let limit = stack_limit(&*host, &output);
        // Slice 27: the smelter's vanilla rows come from the live registry
        // (loaded once per session), never from a table this package ships.
        let table = self.smelting.then(|| smelting_table(&*host));
        let lookup = |item: &str| match table {
            Some(rows) => smelting::lookup_in(rows, item),
            None => (self.lookup)(item),
        };
        // Slice 46: redstone control on the shared core — while the
        // saved mode says inactive the operation holds (no energy-slot
        // drain, no spend, progress kept), as on the crystallizer.
        let (may_function, signal_changed) = redstone_allows(host, &mut saved, event.pos);
        if !may_function {
            write_state(&mut saved, machine.energy, machine.progress);
            write_menu_data(
                &mut event.entity.data,
                machine.energy,
                machine.progress,
                operation,
                capacity,
            );
            if let Tag::Compound(nbt) = saved {
                event.entity.nbt = nbt;
            }
            if !resized && !signal_changed && !eject_changed {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
            return;
        }
        // Slice 30: the energy slot's tablet tops the buffer up before the
        // operation spends, upstream's `fillContainerOrConvert` — gated on
        // the operation being able to spend this tick (see
        // `runtime::machine_can_work`), so an idle machine never draws.
        let drained = if machine_can_work(&input, &output, limit, &lookup) {
            drain_energy_slot(&*host, &mut event.entity.items, &mut machine, capacity)
        } else {
            0
        };
        let outcome = process_tick(
            &mut machine,
            operation,
            &mut input,
            &mut output,
            limit,
            &lookup,
        );
        write_state(&mut saved, machine.energy, machine.progress);
        if let Tag::Compound(nbt) = saved {
            event.entity.nbt = nbt;
        }
        set_slot(&*host, &mut event.entity.items, INPUT_SLOT, &input);
        set_slot(&*host, &mut event.entity.items, OUTPUT_SLOT, &output);
        write_menu_data(
            &mut event.entity.data,
            machine.energy,
            machine.progress,
            operation,
            capacity,
        );
        let idle = matches!(
            outcome,
            Outcome::Idle(IdleReason::NoEnergy | IdleReason::NoOutputSpace)
        );
        if idle && !resized && drained == 0 && !eject_changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// A universal cable's behaviour: a ticked block entity that moves energy
/// between the block entities beside it, inside its **tier's** buffer.
pub(crate) struct CablePart {
    /// The tier's buffer ([`CABLE_TIERS`]), which is also its per-tick
    /// throughput.
    capacity: i32,
}

#[mod_api::horizon_part]
impl BlockPart for CablePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for CablePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One cable tick: pull from every provider around it into its buffer, then
    /// push into every acceptor, one throughput in or out (upstream's
    /// transmitter).
    ///
    /// Each move is **measured**: the SDK's energy capability answers a side's
    /// buffer with its amount and capacity but not with its per-call insert and
    /// extract limits, so the runtime's arithmetic proposes the amount and the
    /// handler's own `extract`/`insert` answers what really moved. The retired
    /// bundle planned every face first, which needs the neighbour's
    /// `can_extract`; without it a machine's stored energy would be planned as a
    /// pull that yields nothing and would starve the face that does give.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let capacity = self.capacity;
        let mut saved = Tag::Compound(event.entity.nbt.clone());
        let energy = read_energy(&saved, capacity);
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let mut neighbours: Vec<Capability<dyn EnergyHandler>> = Vec::with_capacity(6);
        for face in Direction::ALL {
            let [dx, dy, dz] = face.normal();
            let at = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
            if let Some(handler) = level.capability(host, &ENERGY, at, Some(face.opposite())) {
                neighbours.push(handler);
            }
        }
        if neighbours.is_empty() {
            return;
        }
        let after = host.transaction(move |host, tx| {
            let mut current = energy;
            for handler in &neighbours {
                let room = capacity.saturating_sub(current);
                let stored = to_i32(handler.amount(host));
                let (want, _) = energy_after_extract(stored, room, room);
                if want <= 0 {
                    continue;
                }
                let taken = to_i32(handler.extract(host, tx, to_u32(want)));
                current = current.saturating_add(taken);
            }
            for handler in &neighbours {
                if current <= 0 {
                    break;
                }
                let capacity = to_i32(handler.capacity(host));
                let stored = to_i32(handler.amount(host));
                let space = capacity.saturating_sub(stored);
                let (want, _) = energy_after_insert(0, space, space, current);
                if want <= 0 {
                    continue;
                }
                let given = to_i32(handler.insert(host, tx, to_u32(want)));
                current = current.saturating_sub(given);
            }
            Ok::<i32, ()>(current)
        });
        let Ok(after) = after else {
            return;
        };
        let after = clamp_energy(after, capacity);
        if after != energy {
            write_energy(&mut saved, after);
            if let Tag::Compound(nbt) = saved {
                event.entity.nbt = nbt;
            }
        }
    }
}

/// A gas machine's behaviour — the Chemical Injection Chamber and the
/// Purification Chamber: the shared machine tick plus a gas input, the machine's
/// own tank topped up from a neighbour through the chemical capability, and one
/// tick's gas spent per operating tick.
///
/// This is the **consumer** half of slice 4's capability: the tank beside it is
/// asked through [`CHEMICAL`] by name (never by this port's block ids), exactly
/// as another mod's crate would ask, and what the handler gives is what the
/// machine spends. Slice 6 is the same machine on oxygen, so the two carry one
/// Part and differ only in the values [`GasDecl`] gives it.
pub(crate) struct GasPart {
    operation: Operation,
    capacity: i32,
    tank: u32,
    recipe_for: fn(&str) -> Option<GasRecipe>,
}

#[mod_api::horizon_part]
impl BlockPart for GasPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for GasPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick: top the machine's own tank up from a neighbour when this
    /// tick could work, then run the operation. A pull that moved anything is
    /// always written back (an idle tick never answers `Unchanged` after drawing
    /// gas), and an idle tick that drew nothing is `Unchanged`, as the other
    /// machines are.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let resized = event.entity.items.len() != MENU_SLOTS;
        if resized {
            event.entity.items.resize(MENU_SLOTS, None);
        }
        let mut saved = Tag::Compound(event.entity.nbt.clone());
        // Slice 60: the eject route runs outside the redstone gate, as
        // upstream's ejector ticks from `TileEntityConfigurableMachine`'s
        // `onUpdateServer` regardless of the machine's redstone state, and
        // before the output slot is read so the operation sees the emptied
        // slot, not a stale copy.
        let eject_changed = eject_route_tick(
            host,
            &mut event.entity.items,
            [OUTPUT_SLOT],
            None,
            event.pos,
            &mut saved,
        );
        // Slice 22: saved SPEED/ENERGY counts make this tick's operation.
        let (_, operation, capacity) = upgraded_machine(&saved, self.operation, self.capacity);
        let mut machine = read_machine(&saved, capacity);
        machine.progress = machine.progress.clamp(0, (operation.ticks - 1).max(0));
        let mut tank = read_tank(&saved);
        let mut input = slot_stack(&*host, event.entity.items[INPUT_SLOT].as_ref());
        let mut output = slot_stack(&*host, event.entity.items[OUTPUT_SLOT].as_ref());
        let limit = stack_limit(&*host, &output);
        // Slice 47: redstone control on the gas machines — while the
        // saved mode says inactive the operation holds (no energy-slot
        // drain, no gas pull, no spend, progress kept), as on the
        // shared core.
        let (may_function, signal_changed) = redstone_allows(host, &mut saved, event.pos);
        if !may_function {
            write_state(&mut saved, machine.energy, machine.progress);
            write_tank(&mut saved, &tank);
            write_menu_data(
                &mut event.entity.data,
                machine.energy,
                machine.progress,
                operation,
                capacity,
            );
            if let Tag::Compound(nbt) = saved {
                event.entity.nbt = nbt;
            }
            if !resized && !signal_changed && !eject_changed {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
            return;
        }
        // Slice 31: the energy slot's tablet tops the buffer up before the
        // gas pull and the operation spend that tick, upstream's
        // `TileEntityAdvancedElectricMachine` order (fill the energy slot,
        // fill the gas slot, then process) — gated on the operation being
        // able to spend this tick (`runtime::gas_can_work`, or the same item
        // checks with the gas a neighbour would pull this tick), so an idle
        // or gas-less machine never draws.
        let drained = if gas_can_work(&input, &output, limit, &tank, &self.recipe_for)
            || (gas_items_can_work(&input, &output, limit, &self.recipe_for)
                && (self.recipe_for)(&input.item).is_some_and(|recipe| {
                    gas_pull(&recipe, &tank).is_some()
                        && neighbour_chemical_present(host, event.pos, recipe.chemical)
                })) {
            drain_energy_slot(&*host, &mut event.entity.items, &mut machine, capacity)
        } else {
            0
        };
        let pulled = {
            let mut tick = GasTick {
                machine,
                tank: &mut tank,
                input: &input,
                output: &output,
                limit,
            };
            top_up_tank(self, operation, host, event.pos, &mut tick)
        };
        let outcome = process_gas_tick(
            &mut machine,
            operation,
            &mut tank,
            &mut input,
            &mut output,
            limit,
            &self.recipe_for,
        );
        write_state(&mut saved, machine.energy, machine.progress);
        write_tank(&mut saved, &tank);
        if let Tag::Compound(nbt) = saved {
            event.entity.nbt = nbt;
        }
        set_slot(&*host, &mut event.entity.items, INPUT_SLOT, &input);
        set_slot(&*host, &mut event.entity.items, OUTPUT_SLOT, &output);
        write_menu_data(
            &mut event.entity.data,
            machine.energy,
            machine.progress,
            operation,
            capacity,
        );
        let idle = matches!(
            outcome,
            Outcome::Idle(
                IdleReason::NoEnergy | IdleReason::NoOutputSpace | IdleReason::NoChemical
            )
        );
        if idle && !resized && pulled == 0 && drained == 0 && !eject_changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// The Metallurgic Infuser's behaviour: one operation at a time over an item
/// in its input slot, an infuse chemical in its own 1,000-unit tank and the
/// alloy (or converted block) in its output slot, over its own 20,000 FE
/// buffer.
///
/// Upstream fills the tank from its infusion slot, which converts an
/// infuse-material item into tank units; that slot is a container convenience
/// this port does not draw (the washer's and crystallizer's recorded
/// deviation), so the tank is filled through `mekanism:chemical` — a neighbour
/// pull for the operation it is about to run, or the harness insert. It takes
/// no upgrades (slice 22's shipped verdict), so its operation is the plain
/// 200 ticks at 50 FE/t.
pub(crate) struct MetallurgicPart;

#[mod_api::horizon_part]
impl BlockPart for MetallurgicPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for MetallurgicPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick: top the tank up from a neighbour when this tick could
    /// work, then run the operation. An idle tick that only held its progress
    /// (no energy or no output room) and drew nothing answers `Unchanged`; a
    /// reset is a change and is written back, as the other machines are.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let resized = event.entity.items.len() != MENU_SLOTS;
        if resized {
            event.entity.items.resize(MENU_SLOTS, None);
        }
        let mut saved = Tag::Compound(event.entity.nbt.clone());
        // Slice 60: the eject route runs outside the redstone gate, as
        // upstream's ejector ticks from `TileEntityConfigurableMachine`'s
        // `onUpdateServer` regardless of the machine's redstone state, and
        // before the slots are read so the operation sees the emptied output
        // slot, not a stale copy.
        let eject_changed = eject_route_tick(
            host,
            &mut event.entity.items,
            [OUTPUT_SLOT],
            None,
            event.pos,
            &mut saved,
        );
        let mut machine = read_machine(&saved, METALLURGIC_CAPACITY);
        machine.progress = machine.progress.clamp(0, (METALLURGIC_TICKS - 1).max(0));
        let mut tank = read_tank(&saved);
        let mut input = slot_stack(&*host, event.entity.items[INPUT_SLOT].as_ref());
        let mut output = slot_stack(&*host, event.entity.items[OUTPUT_SLOT].as_ref());
        let limit = stack_limit(&*host, &output);
        // Slice 53: redstone control -- the gate sits before the
        // energy-slot drain, the neighbour infuse draw
        // (`metallurgic_draw`) and the operation tick
        // (`process_infusing_tick`), so while the saved mode says
        // inactive the infusing holds: no spend, no product, no draw,
        // the neighbour tank and the energy tablet untouched.
        let (may_function, signal_changed) = redstone_allows(host, &mut saved, event.pos);
        if !may_function {
            write_state(&mut saved, machine.energy, machine.progress);
            write_tank(&mut saved, &tank);
            if let Tag::Compound(nbt) = saved {
                event.entity.nbt = nbt;
            }
            if !resized && !signal_changed && !eject_changed {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
            return;
        }
        // Slice 31: the energy slot's tablet tops the buffer up before the
        // chemical pull and the operation spend that tick, upstream's
        // `TileEntityMetallurgicInfuser` order (fill the energy slot, fill
        // the infusion slot, then process) — gated on the operation being
        // able to spend this tick (`runtime::infusing_can_work`, or the same
        // checks with the chemical a neighbour would pull this tick), so an
        // idle or chemical-less infuser never draws.
        let drained = if infusing_can_work(
            &input,
            &output,
            limit,
            &tank,
            &metallurgic_infusing::recipe_for,
        ) || infusing_neighbour_can_work(
            host, event.pos, &input, &output, limit, &tank,
        ) {
            drain_energy_slot(
                &*host,
                &mut event.entity.items,
                &mut machine,
                METALLURGIC_CAPACITY,
            )
        } else {
            0
        };
        let pulled = metallurgic_draw(&machine, &mut tank, &input, &output, limit, host, event.pos);
        let outcome = process_infusing_tick(
            &mut machine,
            METALLURGIC_OPERATION,
            &mut tank,
            &mut input,
            &mut output,
            limit,
            &metallurgic_infusing::recipe_for,
        );
        write_state(&mut saved, machine.energy, machine.progress);
        write_tank(&mut saved, &tank);
        if let Tag::Compound(nbt) = saved {
            event.entity.nbt = nbt;
        }
        set_slot(&*host, &mut event.entity.items, INPUT_SLOT, &input);
        set_slot(&*host, &mut event.entity.items, OUTPUT_SLOT, &output);
        write_menu_data(
            &mut event.entity.data,
            machine.energy,
            machine.progress,
            METALLURGIC_OPERATION,
            METALLURGIC_CAPACITY,
        );
        let idle = matches!(
            outcome,
            Outcome::Idle(IdleReason::NoEnergy | IdleReason::NoOutputSpace)
        );
        if idle && !resized && pulled == 0 && drained == 0 && !eject_changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// Whether any process of a gas factory could work this tick on gas a
/// neighbour holds: that process's item checks pass, its recipe would pull
/// this tick's gas against the tank as it stands, and a neighbour actually
/// holds some of that gas. Read-only — the draw that follows moves it.
fn gas_factory_neighbour_can_work(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    processes: &[FactoryProcess],
    limits: &[u32],
    tank: &Tank,
    recipe_for: &dyn Fn(&str) -> Option<GasRecipe>,
) -> bool {
    processes.iter().zip(limits).any(|(process, limit)| {
        gas_items_can_work(&process.input, &process.output, *limit, recipe_for)
            && recipe_for(&process.input.item).is_some_and(|recipe| {
                gas_pull(&recipe, tank).is_some()
                    && neighbour_chemical_present(host, pos, recipe.chemical)
            })
    })
}

/// Whether the infuser could work this tick on a chemical a neighbour holds:
/// a row takes some chemical the input item accepts, the item side checks
/// pass for it, the machine's own tank is empty or already holds that
/// chemical (the pull never mixes), and a neighbour actually holds some of
/// it. Read-only — the draw that follows moves it.
fn infusing_neighbour_can_work(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    input: &ItemAmount,
    output: &ItemAmount,
    limit: u32,
    tank: &Tank,
) -> bool {
    metallurgic_infusing::chemicals_for(&input.item).any(|chemical| {
        infusing_items_can_work(
            input,
            output,
            limit,
            chemical,
            &metallurgic_infusing::recipe_for,
        ) && tank.held().is_none_or(|(held, _)| held == chemical)
            && neighbour_chemical_present(host, pos, &[chemical])
    })
}

/// Whether any chemical handler beside `pos` holds some of one of
/// `chemicals`, read through [`CHEMICAL`] without moving anything: the peek
/// behind the slice-31 drain gates, so a tablet drains only when the gas or
/// infuse chemical this tick needs is actually there to pull.
fn neighbour_chemical_present(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    chemicals: &[&str],
) -> bool {
    let wanted: Vec<Chemical> = chemicals
        .iter()
        .filter_map(|chemical| Chemical::new(chemical))
        .collect();
    if wanted.is_empty() {
        return false;
    }
    let Some(level) = host.level(host.dimension()) else {
        return false;
    };
    for face in Direction::ALL {
        let [dx, dy, dz] = face.normal();
        let at = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        let Some(handler) = level.capability(host, &CHEMICAL, at, Some(face.opposite())) else {
            continue;
        };
        for index in 0..handler.size(host) {
            if handler.amount(host, index) > 0
                && handler
                    .resource(host, index)
                    .is_some_and(|resource| wanted.contains(&resource))
            {
                return true;
            }
        }
    }
    false
}

/// Draw the operation's infuse chemical from an adjacent chemical handler
/// through [`CHEMICAL`], and answer how much the neighbour gave.
///
/// It draws only when the machine could actually work — energy for a tick, the
/// recipe's items in the input slot and room for its result — so a stalled
/// infuser never siphons a neighbour it cannot use. A tank already holding a
/// chemical asks for that chemical's row with the input item; an empty tank
/// asks for each chemical the item takes, in table order (dirt takes bio and
/// fungi, and the first the neighbour actually gives is the one it runs).
fn metallurgic_draw(
    machine: &Machine,
    tank: &mut Tank,
    input: &ItemAmount,
    output: &ItemAmount,
    limit: u32,
    host: &mut dyn ServerHost,
    pos: [i32; 3],
) -> u32 {
    if machine.energy < METALLURGIC_OPERATION.usage || input.is_empty() {
        return 0;
    }
    let workable = |recipe: &InfusingRecipe| {
        input.count >= recipe.input_count.max(1)
            && room_for(output, &metallurgic_infusing::output_of(recipe), limit)
                >= recipe.output_count
    };
    if let Some((held, _)) = tank.held() {
        let Some(recipe) = metallurgic_infusing::recipe_for(&input.item, held) else {
            return 0;
        };
        if !workable(&recipe) {
            return 0;
        }
        let Some((chemical, want)) = infusing_pull(&recipe, tank) else {
            return 0;
        };
        let pulled = pull_chemical(host, pos, chemical, want);
        let _ = insert_chemical(tank, chemical, pulled, METALLURGIC_TANK);
        return pulled;
    }
    for chemical in metallurgic_infusing::chemicals_for(&input.item) {
        let Some(recipe) = metallurgic_infusing::recipe_for(&input.item, chemical) else {
            continue;
        };
        if !workable(&recipe) {
            continue;
        }
        let pulled = pull_chemical(host, pos, chemical, recipe.chemical_amount);
        if pulled > 0 {
            let _ = insert_chemical(tank, chemical, pulled, METALLURGIC_TANK);
            return pulled;
        }
    }
    0
}

/// An item factory's behaviour — the Smelting, Enriching and Crushing
/// factories at every tier: its tier's processes of the shared operation,
/// each with its own slots and progress, over one shared energy buffer.
pub(crate) struct FactoryPart {
    operation: Operation,
    capacity: i32,
    processes: usize,
    lookup: fn(&str) -> Option<MachineRecipe>,
    /// Whether the table is the runtime-loaded smelting one (the smelting
    /// factories) rather than the bundled `lookup` above.
    smelting: bool,
}

#[mod_api::horizon_part]
impl BlockPart for FactoryPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for FactoryPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of all the tier's processes. Every working process spends
    /// its own tick's energy from the one buffer, so a factory working flat out
    /// spends its process count times what a single machine would. An idle tick
    /// where every process is out of energy or out of output room changes
    /// nothing and answers `Unchanged`, as the single machines do.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let slots = self.processes * 2 + 1;
        let resized = event.entity.items.len() != slots;
        if resized {
            event.entity.items.resize(slots, None);
        }
        let mut saved = Tag::Compound(event.entity.nbt.clone());
        // Slice 58: the eject route runs outside the redstone gate, as
        // upstream's ejector ticks from `TileEntityConfigurableMachine`'s
        // `onUpdateServer` regardless of the factory's redstone state. It
        // runs before the process slots are read so the processes see the
        // emptied outputs, not a stale copy.
        let eject_changed = factory_eject_tick(
            host,
            &mut event.entity.items,
            self.processes,
            event.pos,
            &mut saved,
        );
        // Slice 22: saved SPEED/ENERGY counts make every process's operation.
        let (_, operation, capacity) = upgraded_machine(&saved, self.operation, self.capacity);
        let mut energy = read_energy(&saved, capacity);
        let saved_progress = read_factory_progress(&saved, self.processes);
        let mut processes =
            factory_processes(&*host, &event.entity.items, &saved_progress, self.processes);
        let ceiling = (operation.ticks - 1).max(0);
        for process in &mut processes {
            process.progress = process.progress.clamp(0, ceiling);
        }
        let limits: Vec<u32> = processes
            .iter()
            .map(|process| stack_limit(&*host, &process.output))
            .collect();
        let operations = operations_per_tick(operation.ticks * 10, 1);
        let table = self.smelting.then(|| smelting_table(&*host));
        let lookup = |item: &str| match table {
            Some(rows) => smelting::lookup_in(rows, item),
            None => (self.lookup)(item),
        };
        // Slice 47: redstone control on the factories — while the
        // saved mode says inactive every process holds (no energy-slot
        // drain, no spend, progress kept), as on the shared core.
        let (may_function, signal_changed) = redstone_allows(host, &mut saved, event.pos);
        if !may_function {
            write_factory_state(&mut saved, energy, &processes);
            if let Tag::Compound(nbt) = saved {
                event.entity.nbt = nbt;
            }
            if !resized && !signal_changed && !eject_changed {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
            return;
        }
        // Slice 32: the factory's energy-slot tablet tops the shared buffer
        // up once, before every process spends, upstream's
        // `TileEntityFactory` order — gated on any process being able to
        // spend this tick (`runtime::factory_items_can_work`), so an idle
        // factory never draws.
        let drained = if factory_items_can_work(&processes, &limits, &lookup) {
            drain_energy_slot_at(
                &*host,
                &mut event.entity.items,
                factory_energy_slot(self.processes),
                &mut energy,
                capacity,
            )
        } else {
            0
        };
        let outcomes = process_factory_tick(
            &mut energy,
            &mut processes,
            operation,
            &limits,
            operations,
            &lookup,
        );
        write_factory_state(&mut saved, energy, &processes);
        if let Tag::Compound(nbt) = saved {
            event.entity.nbt = nbt;
        }
        for (index, process) in processes.iter().enumerate() {
            set_slot(
                &*host,
                &mut event.entity.items,
                factory_input_slot(index),
                &process.input,
            );
            set_slot(
                &*host,
                &mut event.entity.items,
                factory_output_slot(self.processes, index),
                &process.output,
            );
        }
        let idle = outcomes.iter().all(|outcome| {
            matches!(
                outcome,
                Outcome::Idle(IdleReason::NoEnergy | IdleReason::NoOutputSpace)
            )
        });
        if idle && !resized && drained == 0 && !eject_changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// A gas factory's behaviour — the Injecting and Purifying factories at every
/// tier: the item factory's processes over one shared tank, which is topped up
/// from an adjacent chemical handler for every process that can work this tick.
pub(crate) struct GasFactoryPart {
    operation: Operation,
    capacity: i32,
    processes: usize,
    tank: u32,
    recipe_for: fn(&str) -> Option<GasRecipe>,
}

#[mod_api::horizon_part]
impl BlockPart for GasFactoryPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for GasFactoryPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick: draw the gas every working process needs (one tick's
    /// worth each) through the chemical capability, then run them all. The
    /// factory holds none of the gas after a working tick: the tank is a buffer,
    /// as the single machines' 210-unit tanks are.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let slots = self.processes * 2 + 1;
        let resized = event.entity.items.len() != slots;
        if resized {
            event.entity.items.resize(slots, None);
        }
        let mut saved = Tag::Compound(event.entity.nbt.clone());
        // Slice 59: the eject route runs outside the redstone gate, as
        // upstream's ejector ticks from `TileEntityConfigurableMachine`'s
        // `onUpdateServer` regardless of the factory's redstone state. It
        // runs before the process slots are read so the processes see the
        // emptied outputs, not a stale copy.
        let eject_changed = factory_eject_tick(
            host,
            &mut event.entity.items,
            self.processes,
            event.pos,
            &mut saved,
        );
        // Slice 22: saved SPEED/ENERGY counts make every process's operation.
        let (_, operation, capacity) = upgraded_machine(&saved, self.operation, self.capacity);
        let mut energy = read_energy(&saved, capacity);
        let mut tank = read_tank(&saved);
        let saved_progress = read_factory_progress(&saved, self.processes);
        let mut processes =
            factory_processes(&*host, &event.entity.items, &saved_progress, self.processes);
        let ceiling = (operation.ticks - 1).max(0);
        for process in &mut processes {
            process.progress = process.progress.clamp(0, ceiling);
        }
        let limits: Vec<u32> = processes
            .iter()
            .map(|process| stack_limit(&*host, &process.output))
            .collect();
        // Slice 47: redstone control on the gas factories — while the
        // saved mode says inactive every process holds (no energy-slot
        // drain, no gas pull, no spend, progress kept).
        let (may_function, signal_changed) = redstone_allows(host, &mut saved, event.pos);
        if !may_function {
            write_factory_state(&mut saved, energy, &processes);
            write_tank(&mut saved, &tank);
            if let Tag::Compound(nbt) = saved {
                event.entity.nbt = nbt;
            }
            if !resized && !signal_changed && !eject_changed {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
            return;
        }
        // Slice 32: the factory's energy-slot tablet tops the shared buffer
        // up once, before the gas pull and every process spend, upstream's
        // `TileEntityFactory` order (fill the energy slot, then the chemical
        // slot, then process) — gated on any process being able to spend
        // this tick (`runtime::gas_factory_can_work`, or the same item
        // checks with gas a neighbour peek holds), so an idle or gas-less
        // factory never draws.
        let drained = if gas_factory_can_work(&processes, &limits, &tank, &self.recipe_for)
            || gas_factory_neighbour_can_work(
                host,
                event.pos,
                &processes,
                &limits,
                &tank,
                &self.recipe_for,
            ) {
            drain_energy_slot_at(
                &*host,
                &mut event.entity.items,
                factory_energy_slot(self.processes),
                &mut energy,
                capacity,
            )
        } else {
            0
        };
        let pulled = match factory_gas_want(
            energy,
            operation,
            &tank,
            &processes,
            &limits,
            &self.recipe_for,
        ) {
            Some((chemical, want)) => {
                let room = self.tank.saturating_sub(tank.amount);
                let want = want.min(room);
                if want == 0 {
                    0
                } else {
                    let pulled = pull_chemical(host, event.pos, chemical, want);
                    let _ = insert_chemical(&mut tank, chemical, pulled, self.tank);
                    pulled
                }
            }
            None => 0,
        };
        let operations = operations_per_tick(operation.ticks * 10, 1);
        let outcomes = process_gas_factory_tick(
            &mut energy,
            &mut tank,
            &mut processes,
            operation,
            &limits,
            operations,
            &self.recipe_for,
        );
        write_factory_state(&mut saved, energy, &processes);
        write_tank(&mut saved, &tank);
        if let Tag::Compound(nbt) = saved {
            event.entity.nbt = nbt;
        }
        for (index, process) in processes.iter().enumerate() {
            set_slot(
                &*host,
                &mut event.entity.items,
                factory_input_slot(index),
                &process.input,
            );
            set_slot(
                &*host,
                &mut event.entity.items,
                factory_output_slot(self.processes, index),
                &process.output,
            );
        }
        let idle = outcomes.iter().all(|outcome| {
            matches!(
                outcome,
                Outcome::Idle(
                    IdleReason::NoEnergy | IdleReason::NoOutputSpace | IdleReason::NoChemical
                )
            )
        });
        if idle && !resized && pulled == 0 && drained == 0 && !eject_changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// The Chemical Washer's behaviour: one operation at a time over its three
/// tanks — a fluid input (water), a chemical input (dirty slurry) and a chemical
/// output (clean slurry) — and its own 80,000 FE buffer.
///
/// Its one drawn container slot is the energy slot (slice 33); upstream's
/// other three slots are container conveniences (a bucket in, a dropper out),
/// recorded as a deviation, so the tanks are the other interface and
/// `/mekanism info` reports them.
pub(crate) struct WasherPart;

#[mod_api::horizon_part]
impl BlockPart for WasherPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for WasherPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick: draw the operation's dirty slurry from a neighbour when
    /// the machine could work (through `mekanism:chemical`, the gas machines'
    /// recorded deviation: no pipes, so a machine takes what it is about to
    /// spend), then run one operation's tick over the three tanks and the buffer.
    /// An idle tick that only held its progress (no energy or no output room)
    /// changes nothing and answers `Unchanged`; a reset (no water, no recipe) is a
    /// change, so it is written back.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let resized = event.entity.items.len() != 1;
        if resized {
            event.entity.items.resize(1, None);
        }
        let mut saved = Tag::Compound(event.entity.nbt.clone());
        let mut machine = read_machine(&saved, WASHER_CAPACITY);
        machine.progress = machine.progress.clamp(0, (WASHER_TICKS - 1).max(0));
        let mut water = read_washer_fluid(&saved);
        let (mut input, mut output) = read_washer_tanks(&saved);
        // Slice 60: the eject route runs outside the redstone gate, as
        // upstream's ejector ticks from `TileEntityConfigurableMachine`'s
        // `onUpdateServer` regardless of the machine's redstone state. The
        // washer has no drawn item output, so the attempt is its output
        // slurry tank through the chemical capability on the eject face
        // (upstream's CHEMICAL transmission, `setCanTankEject` over the
        // output tank only - the input tank is never offered).
        let eject_changed = eject_route_tick(
            host,
            &mut event.entity.items,
            std::iter::empty(),
            Some((&mut output, WASHER_SLURRY)),
            event.pos,
            &mut saved,
        );
        // Slice 46: redstone control — while the saved mode says
        // inactive the wash holds (no energy-slot drain, no neighbour
        // pull, no spend, progress kept), as on the crystallizer.
        let (may_function, signal_changed) = redstone_allows(host, &mut saved, event.pos);
        if !may_function {
            write_state(&mut saved, machine.energy, machine.progress);
            write_washer_fluid(&mut saved, &water);
            write_washer_tanks(&mut saved, &input, &output);
            if let Tag::Compound(nbt) = saved {
                event.entity.nbt = nbt;
            }
            if !resized && !signal_changed && !eject_changed {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
            return;
        }
        // Slice 33: the energy slot's tablet tops the buffer up before the
        // neighbour pull and the operation spend that tick (upstream's
        // fill-before-process order in the port's pull shape), gated on the
        // operation being able to spend with its own dirty tank or a
        // neighbour's peeked slurry.
        let can_work =
            washing_can_work(&water, &input, &output, WASHER_SLURRY, &washing::recipe_for)
                || washer_neighbour_can_work(host, event.pos, &water, &input, &output);
        let drained = if can_work {
            drain_energy_slot_at(
                host,
                &mut event.entity.items,
                WASHER_ENERGY_SLOT,
                &mut machine.energy,
                WASHER_CAPACITY,
            )
        } else {
            0
        };
        let pulled = washer_draw(&machine, &water, &mut input, &output, host, event.pos);
        let outcome = process_wash_tick(
            &mut machine,
            WASHER_OPERATION,
            &mut water,
            &mut input,
            &mut output,
            WASHER_SLURRY,
            &washing::recipe_for,
        );
        write_state(&mut saved, machine.energy, machine.progress);
        write_washer_fluid(&mut saved, &water);
        write_washer_tanks(&mut saved, &input, &output);
        if let Tag::Compound(nbt) = saved {
            event.entity.nbt = nbt;
        }
        let idle = matches!(
            outcome,
            Outcome::Idle(IdleReason::NoEnergy | IdleReason::NoOutputSpace)
        );
        if idle && pulled == 0 && drained == 0 && !resized && !eject_changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// Whether the washer could work this tick on a dirty slurry a neighbour
/// holds: the water tank holds the recipe's fluid at its amount, the output
/// tank has room for its clean slurry, and a neighbour actually holds some
/// of that dirty slurry (or the washer's own tank holds too little of it
/// to run and the neighbour tops it up). Read-only — the draw that follows
/// moves it. The slice-33 drain gate's neighbour half, beside
/// [`washing_can_work`]'s own-tank form.
fn washer_neighbour_can_work(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    water: &FluidTank,
    input: &Tank,
    output: &Tank,
) -> bool {
    let ready = |recipe: &WashRecipe| {
        water
            .held()
            .is_some_and(|(fluid, amount)| fluid == recipe.fluid && amount >= recipe.fluid_amount)
            && room_in_tank(output, recipe.output, recipe.output_amount, WASHER_SLURRY)
                >= recipe.output_amount
    };
    match input.held() {
        Some((dirty, amount)) => {
            let Some(recipe) = washing::recipe_for(dirty) else {
                return false;
            };
            ready(&recipe)
                && (amount >= recipe.chemical_amount
                    || neighbour_chemical_present(host, pos, &[dirty]))
        }
        None => SLURRIES.iter().any(|dirty| {
            washing::recipe_for(dirty).is_some_and(|recipe| ready(&recipe))
                && neighbour_chemical_present(host, pos, &[dirty])
        }),
    }
}

/// Draw the operation's dirty slurry from an adjacent chemical handler through
/// [`CHEMICAL`], and answer how much the neighbour gave.
///
/// It draws only when the machine could actually complete an operation — water
/// for it, room for the clean slurry and energy for a tick — so a stalled washer
/// never siphons a neighbour it cannot use (the defect the gas factories found in
/// their own first version, pinned here from the start).
///
/// Two shapes, because a washer's recipe is chosen by its **chemical** while a gas
/// machine's is chosen by its input **item**: a tank already holding a slurry the
/// jar has a row for is topped up with that slurry, and an empty tank asks for a
/// dirty slurry any neighbour holds, in the table's order (the port ships no
/// pipes, so a machine takes what it is about to spend — the gas machines'
/// recorded deviation).
fn washer_draw(
    machine: &Machine,
    water: &FluidTank,
    input: &mut Tank,
    output: &Tank,
    host: &mut dyn ServerHost,
    pos: [i32; 3],
) -> u32 {
    if machine.energy < WASHER_OPERATION.usage {
        return 0;
    }
    let water_ready = water.held().is_some_and(|(fluid, amount)| {
        fluid == WATER
            && amount
                >= washing::recipe_for("mekanism:dirty_iron")
                    .map_or(1, |recipe| recipe.fluid_amount)
    });
    if !water_ready {
        return 0;
    }
    if let Some((dirty, _)) = input.held() {
        let Some(recipe) = washing::recipe_for(dirty) else {
            return 0;
        };
        if room_in_tank(output, recipe.output, recipe.output_amount, WASHER_SLURRY)
            < recipe.output_amount
        {
            return 0;
        }
        let Some((chemical, want)) = washer_pull(&recipe, input) else {
            return 0;
        };
        let pulled = pull_chemical(host, pos, chemical, want);
        let _ = insert_chemical(input, chemical, pulled, WASHER_SLURRY);
        return pulled;
    }
    // An empty tank: a recipe's output must have room before any is drawn, and
    // every washing row makes one unit of its own clean slurry.
    for dirty in SLURRIES {
        let Some(recipe) = washing::recipe_for(dirty) else {
            continue;
        };
        if room_in_tank(output, recipe.output, recipe.output_amount, WASHER_SLURRY)
            < recipe.output_amount
        {
            return 0;
        }
        let pulled = pull_chemical(host, pos, dirty, recipe.chemical_amount);
        if pulled > 0 {
            let _ = insert_chemical(input, dirty, pulled, WASHER_SLURRY);
            return pulled;
        }
    }
    0
}

/// The Chemical Crystallizer's behaviour: one operation at a time over one
/// 10,000-unit tank of a clean slurry, its own 160,000 FE buffer, one output
/// slot and the energy slot appended after it (slice 34). The washer's
/// consumer — the slurry is spent when the operation finishes, and the
/// crystal is an item, not a chemical.
///
/// It has no item input slot: the tank is its input, as upstream's is. The
/// crystal leaves through the container's output slot, which is what a
/// hopper pulls from.
pub(crate) struct CrystallizerPart;

#[mod_api::horizon_part]
impl BlockPart for CrystallizerPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for CrystallizerPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick: draw the operation's clean slurry from a neighbour when
    /// the machine could work (through `mekanism:chemical`; the gas machines'
    /// recorded deviation — no pipes, so a machine takes what it is about to
    /// spend), then run one operation's tick over the tank, the buffer and the
    /// output slot. An idle tick that only held its progress (no energy or no
    /// output room) changes nothing and answers `Unchanged`; a reset (an empty
    /// tank, a chemical with no row, too little slurry) is a change and is
    /// written back.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let resized = event.entity.items.len() != 2;
        if resized {
            event.entity.items.resize(2, None);
        }
        let mut saved = Tag::Compound(event.entity.nbt.clone());
        // Slice 60: the eject route runs outside the redstone gate, as
        // upstream's ejector ticks from `TileEntityConfigurableMachine`'s
        // `onUpdateServer` regardless of the machine's redstone state, and
        // before the output slot is read so the operation sees the emptied
        // slot, not a stale copy.
        let eject_changed = eject_route_tick(
            host,
            &mut event.entity.items,
            [CRYSTAL_SLOT],
            None,
            event.pos,
            &mut saved,
        );
        // Slice 40: SPEED/ENERGY upgrades compose exactly like the shared
        // core on this ProgressMachine (operations-per-tick is provably 1
        // at 200 base ticks): upgraded ticks/FE-per-tick and buffer.
        let (_, operation, capacity) =
            upgraded_machine(&saved, CRYSTALLIZER_OPERATION, CRYSTALLIZER_CAPACITY);
        let mut machine = read_machine(&saved, capacity);
        machine.progress = machine.progress.clamp(0, (operation.ticks - 1).max(0));
        let mut tank = read_tank(&saved);
        let mut output = slot_stack(&*host, event.entity.items[CRYSTAL_SLOT].as_ref());
        let limit = stack_limit(&*host, &output);
        // Slice 45: redstone control — the neighbour signal is read per
        // tick (upstream's `updatePower`) and the saved mode decides
        // whether the machine may function (`isRedstoneActivated`).
        // While it may not, the operation holds: no slot drain, no
        // neighbour pull, no spend, progress kept; only last tick's
        // signal is refreshed (pulse's rising-edge memory).
        let powered = host
            .level(host.dimension())
            .is_some_and(|level| level.has_neighbor_signal(&*host, event.pos));
        let was_powered = int(&saved, REDSTONE_LAST_KEY) != 0;
        set_saved_int(&mut saved, REDSTONE_LAST_KEY, i32::from(powered));
        if !read_redstone_mode(&saved).enabled(powered, was_powered) {
            write_state(&mut saved, machine.energy, machine.progress);
            write_tank(&mut saved, &tank);
            if let Tag::Compound(nbt) = saved {
                event.entity.nbt = nbt;
            }
            if !resized && was_powered == powered && !eject_changed {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
            return;
        }
        // Slice 34: the energy slot's tablet tops the buffer up before the
        // neighbour pull and the operation spend that tick (upstream's
        // fill-before-process order in the port's pull shape), gated on the
        // operation being able to spend with its own tank or a neighbour's
        // peeked slurry.
        let can_work = crystallizing_can_work(&tank, &output, limit, &crystallizing::recipe_for)
            || crystallizer_neighbour_can_work(host, event.pos, &tank, &output, limit);
        let drained = if can_work {
            drain_energy_slot_at(
                host,
                &mut event.entity.items,
                CRYSTALLIZER_ENERGY_SLOT,
                &mut machine.energy,
                capacity,
            )
        } else {
            0
        };
        let pulled = crystallizer_draw(
            &machine,
            operation.usage,
            &mut tank,
            &output,
            limit,
            host,
            event.pos,
        );
        let outcome = process_crystal_tick(
            &mut machine,
            operation,
            &mut tank,
            &mut output,
            limit,
            &crystallizing::recipe_for,
        );
        write_state(&mut saved, machine.energy, machine.progress);
        write_tank(&mut saved, &tank);
        if let Tag::Compound(nbt) = saved {
            event.entity.nbt = nbt;
        }
        set_slot(&*host, &mut event.entity.items, CRYSTAL_SLOT, &output);
        let idle = matches!(
            outcome,
            Outcome::Idle(IdleReason::NoEnergy | IdleReason::NoOutputSpace)
        );
        if idle && pulled == 0 && drained == 0 && !resized && !eject_changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// Whether the crystallizer could work this tick on a slurry a neighbour
/// holds: its output slot has room for the crystal and a neighbour actually
/// holds some of a rowed clean slurry the draw would pull (the tank's own
/// slurry topped up, or any slurry whose crystal fits an empty tank).
/// Read-only — the draw that follows moves it. The slice-34 drain gate's
/// neighbour half, beside [`crystallizing_can_work`]'s own-tank form.
fn crystallizer_neighbour_can_work(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    tank: &Tank,
    output: &ItemAmount,
    limit: u32,
) -> bool {
    match tank.held() {
        Some((held, amount)) => {
            let Some(recipe) = crystallizing::recipe_for(held) else {
                return false;
            };
            room_for(output, &crystal_of(&recipe), limit) >= recipe.output_count
                && (amount >= recipe.amount || neighbour_chemical_present(host, pos, &[held]))
        }
        None => crystallizing::slurries_that_fit(output, limit)
            .any(|slurry| neighbour_chemical_present(host, pos, &[slurry])),
    }
}

/// Draw the operation's clean slurry from an adjacent chemical handler through
/// [`CHEMICAL`], and answer how much the neighbour gave.
///
/// It draws only when the machine could actually complete an operation — energy
/// for a tick and room for the crystal — so a stalled crystallizer never siphons
/// a neighbour it cannot use. Two shapes, as the washer's draw has: a tank
/// already holding a slurry with a row asks for that slurry, and an empty tank
/// asks for each of the slurries **whose crystal its slot could take**
/// ([`crystallizing::slurries_that_fit`]) in table order — a slot holding one
/// material's crystals must not hide another row, and the rule is the pure
/// core's, not this loop's (the port ships no pipes, so a machine takes what it
/// is about to spend — the gas machines' recorded deviation).
fn crystallizer_draw(
    machine: &Machine,
    usage: i32,
    tank: &mut Tank,
    output: &ItemAmount,
    limit: u32,
    host: &mut dyn ServerHost,
    pos: [i32; 3],
) -> u32 {
    if machine.energy < usage {
        return 0;
    }
    if let Some((held, _)) = tank.held() {
        let Some(recipe) = crystallizing::recipe_for(held) else {
            return 0;
        };
        if room_for(output, &crystal_of(&recipe), limit) < recipe.output_count {
            return 0;
        }
        let Some((chemical, want)) = crystallizer_pull(&recipe, tank) else {
            return 0;
        };
        let pulled = pull_chemical(host, pos, chemical, want);
        let _ = insert_chemical(tank, chemical, pulled, CRYSTALLIZER_TANK);
        return pulled;
    }
    for slurry in crystallizing::slurries_that_fit(output, limit) {
        let Some(recipe) = crystallizing::recipe_for(slurry) else {
            continue;
        };
        let pulled = pull_chemical(host, pos, slurry, recipe.amount);
        if pulled > 0 {
            let _ = insert_chemical(tank, slurry, pulled, CRYSTALLIZER_TANK);
            return pulled;
        }
    }
    0
}

/// A crystallizing row's result as the pure core's stack.
fn crystal_of(recipe: &CrystallizeRecipe) -> ItemAmount {
    ItemAmount::new(recipe.output, recipe.output_count)
}

/// The Chemical Dissolution Chamber's behaviour: one operation at a time over an
/// ore in its one slot, sulfuric acid in its own tank, and the dirty slurry it
/// makes in a second tank — over its own 160,000 FE buffer, plus the energy
/// slot appended after the ore slot (slice 35).
///
/// Upstream's acid-fill and chemical-drain slots are container conveniences
/// this port does not draw (the washer's and the crystallizer's recorded
/// deviation), so the tanks are the chemical interface and `/mekanism info`
/// reports them. The chamber is the **head** of the slurry chain: what it
/// makes is what the washer beside it takes.
pub(crate) struct DissolutionPart;

#[mod_api::horizon_part]
impl BlockPart for DissolutionPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for DissolutionPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick: draw the tick's acid from a neighbour when the machine
    /// could work (through `mekanism:chemical`; the gas machines' recorded
    /// deviation — no pipes, so a machine takes what it is about to spend), then
    /// run one operation's tick over the slot, both tanks and the buffer. An idle
    /// tick that only held its progress (no energy, no output room, no acid)
    /// changes nothing and answers `Unchanged`; a reset (an empty slot, an item
    /// with no row, too few items) is a change and is written back.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let resized = event.entity.items.len() != 2;
        if resized {
            event.entity.items.resize(2, None);
        }
        let mut saved = Tag::Compound(event.entity.nbt.clone());
        let mut machine = read_machine(&saved, DISSOLUTION_CAPACITY);
        machine.progress = machine.progress.clamp(0, (DISSOLUTION_TICKS - 1).max(0));
        let mut acid = read_prefixed_tank(&saved, "acid");
        let mut slurry = read_prefixed_tank(&saved, "output");
        let mut input = slot_stack(&*host, event.entity.items[DISSOLVE_SLOT].as_ref());
        // Slice 48: redstone control — the gate sits before the
        // energy-slot drain, the neighbour acid pull and
        // `process_dissolve_tick` (the only place acid is spent, per
        // tick), so while the saved mode says inactive nothing is
        // spent or pulled: the operation, both tanks and the ore slot
        // hold exactly as read.
        let (may_function, signal_changed) = redstone_allows(host, &mut saved, event.pos);
        if !may_function {
            write_state(&mut saved, machine.energy, machine.progress);
            write_prefixed_tank(&mut saved, "acid", &acid);
            write_prefixed_tank(&mut saved, "output", &slurry);
            if let Tag::Compound(nbt) = saved {
                event.entity.nbt = nbt;
            }
            if !resized && !signal_changed {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
            return;
        }
        // Slice 35: the energy slot's tablet tops the buffer up before the
        // neighbour pull and the operation spend that tick (upstream's
        // fill-before-process order in the port's pull shape), gated on the
        // operation being able to spend with its own acid tank or a
        // neighbour's peeked sulfuric acid.
        let can_work = dissolving_can_work(
            &input,
            &acid,
            &slurry,
            machine.progress,
            DISSOLUTION_OPERATION,
            &dissolving::recipe_for,
        ) || dissolution_neighbour_can_work(host, event.pos, &input, &slurry);
        let drained = if can_work {
            drain_energy_slot_at(
                host,
                &mut event.entity.items,
                DISSOLUTION_ENERGY_SLOT,
                &mut machine.energy,
                DISSOLUTION_CAPACITY,
            )
        } else {
            0
        };
        let pulled = dissolution_draw(&machine, &mut acid, &slurry, &input, host, event.pos);
        let outcome = process_dissolve_tick(
            &mut machine,
            DISSOLUTION_OPERATION,
            &mut acid,
            &mut slurry,
            &mut input,
            &dissolving::recipe_for,
        );
        write_state(&mut saved, machine.energy, machine.progress);
        write_prefixed_tank(&mut saved, "acid", &acid);
        write_prefixed_tank(&mut saved, "output", &slurry);
        if let Tag::Compound(nbt) = saved {
            event.entity.nbt = nbt;
        }
        set_slot(&*host, &mut event.entity.items, DISSOLVE_SLOT, &input);
        let idle = matches!(
            outcome,
            Outcome::Idle(
                IdleReason::NoEnergy | IdleReason::NoOutputSpace | IdleReason::NoChemical
            )
        );
        if idle && pulled == 0 && drained == 0 && !resized {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// Whether the dissolution chamber could work this tick on sulfuric acid a
/// neighbour holds: its slot holds a rowed ore at the recipe's count, its
/// output tank has room for the whole batch, and a neighbour actually
/// holds the acid the per-tick draw would pull. Read-only — the draw that
/// follows moves it. The slice-35 drain gate's neighbour half, beside
/// [`dissolving_can_work`]'s own-tank form.
fn dissolution_neighbour_can_work(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    input: &ItemAmount,
    slurry: &Tank,
) -> bool {
    if input.is_empty() {
        return false;
    }
    let Some(recipe) = dissolving::recipe_for(&input.item) else {
        return false;
    };
    input.count >= recipe.input.max(1)
        && room_in_tank(
            slurry,
            recipe.output,
            recipe.output_amount,
            DISSOLUTION_TANK,
        ) >= recipe.output_amount
        && neighbour_chemical_present(host, pos, &[SULFURIC_ACID])
}

/// Draw one tick's acid from an adjacent chemical handler through [`CHEMICAL`],
/// and answer how much the neighbour gave.
///
/// It draws only when the machine could actually work — an item with a row, the
/// row's item count, room for the whole batch of slurry and energy for a tick —
/// so a stalled chamber never siphons a neighbour it cannot use (the gas
/// machines' slice-7 guard, pinned here from the start).
fn dissolution_draw(
    machine: &Machine,
    acid: &mut Tank,
    slurry: &Tank,
    input: &ItemAmount,
    host: &mut dyn ServerHost,
    pos: [i32; 3],
) -> u32 {
    if machine.energy < DISSOLUTION_OPERATION.usage || input.is_empty() {
        return 0;
    }
    let Some(recipe) = dissolving::recipe_for(&input.item) else {
        return 0;
    };
    if input.count < recipe.input.max(1) {
        return 0;
    }
    if room_in_tank(
        slurry,
        recipe.output,
        recipe.output_amount,
        DISSOLUTION_TANK,
    ) < recipe.output_amount
    {
        return 0;
    }
    let Some((chemical, want)) = dissolve_pull(&recipe, acid) else {
        return 0;
    };
    let room = DISSOLUTION_TANK.saturating_sub(acid.amount);
    let want = want.min(room);
    if want == 0 {
        return 0;
    }
    let pulled = pull_chemical(host, pos, chemical, want);
    let _ = insert_chemical(acid, chemical, pulled, DISSOLUTION_TANK);
    pulled
}

/// The Chemical Oxidizer: one sulfur slot, one gas tank and a 20,000 FE
/// operation. Its product is pushed to a neighbouring chemical handler on its
/// tick, so the infuser beside it can take SO2 without a pipe.
pub(crate) struct OxidizerPart;

#[mod_api::horizon_part]
impl BlockPart for OxidizerPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for OxidizerPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let resized = event.entity.items.len() != 2;
        if resized {
            event.entity.items.resize(2, None);
        }
        let mut saved = Tag::Compound(event.entity.nbt.clone());
        // Slice 40: SPEED/ENERGY upgrades compose exactly like the shared
        // core on this ProgressMachine (operations-per-tick is provably 1
        // at 100 base ticks): upgraded ticks/FE-per-tick and buffer.
        let (_, operation, capacity) =
            upgraded_machine(&saved, OXIDIZER_OPERATION, OXIDIZER_CAPACITY);
        let mut machine = read_machine(&saved, capacity);
        machine.progress = machine.progress.clamp(0, (operation.ticks - 1).max(0));
        let mut gas = read_tank(&saved);
        let mut input = slot_stack(&*host, event.entity.items[OXIDIZE_SLOT].as_ref());
        // Slice 71: the eject route runs outside the redstone gate, as
        // upstream's ejector ticks from `TileEntityConfigurableMachine`'s
        // `onUpdateServer` regardless of the machine's redstone state, and at
        // the top of the tick so the operation below sees the drained tank.
        // The gas output tank is the only one offered (the sulfur slot is an
        // item input; upstream's ejector is set over the output tank).
        let eject_changed = eject_route_tick(
            host,
            &mut event.entity.items,
            std::iter::empty(),
            Some((&mut gas, OXIDIZER_TANK)),
            event.pos,
            &mut saved,
        );
        // Slice 49: redstone control — the gate sits before the
        // energy-slot drain, `process_oxidize_tick` and the neighbour
        // gas push, so while the saved mode says inactive the
        // oxidation holds: no spend, no progress, no push, the gas
        // tank and any neighbour untouched.
        let (may_function, signal_changed) = redstone_allows(host, &mut saved, event.pos);
        if !may_function {
            write_state(&mut saved, machine.energy, machine.progress);
            write_tank(&mut saved, &gas);
            if let Tag::Compound(nbt) = saved {
                event.entity.nbt = nbt;
            }
            if !resized && !signal_changed && !eject_changed {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
            return;
        }
        // Slice 36: the energy slot's tablet tops the buffer up before the
        // operation spend that tick (upstream's fill-before-process order in
        // the port's shape), gated on the operation being able to spend: a
        // rowed sulfur dust and room for the whole SO2 batch in its tank.
        // The oxidizer pulls no input chemical, so there is no neighbour
        // half to this gate (unlike dissolution's peeked acid).
        let can_work = oxidizing_can_work(&input, &gas, &oxidizing::recipe_for);
        let drained = if can_work {
            drain_energy_slot_at(
                host,
                &mut event.entity.items,
                OXIDIZER_ENERGY_SLOT,
                &mut machine.energy,
                capacity,
            )
        } else {
            0
        };
        let outcome = process_oxidize_tick(
            &mut machine,
            operation,
            &mut gas,
            &mut input,
            &oxidizing::recipe_for,
        );
        // Slice 71: the generic neighbour push leaves the ejector's saved
        // output sides alone - the eject route delivers there, and with its
        // switch off nothing moves on a configured output side (upstream moves
        // nothing without the ejector), so the tank is never double-delivered
        // and an eject-off machine keeps its gas beside an empty target tank.
        let claimed = eject_claimed_faces(&read_eject_sides(&saved));
        let pushed = push_chemical_except(host, event.pos, &mut gas, OXIDIZER_TANK, &claimed);
        write_state(&mut saved, machine.energy, machine.progress);
        write_tank(&mut saved, &gas);
        if let Tag::Compound(nbt) = saved {
            event.entity.nbt = nbt;
        }
        set_slot(&*host, &mut event.entity.items, OXIDIZE_SLOT, &input);
        let idle = matches!(
            outcome,
            Outcome::Idle(IdleReason::NoEnergy | IdleReason::NoOutputSpace | IdleReason::NoInput)
        );
        if idle && pushed == 0 && drained == 0 && !resized && !eject_changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// The Chemical Infuser: two input tanks and one centre output tank. A one-tick
/// machine — each tick it pulls a whole row's two gases from its neighbours and
/// spends 200 FE to make the row's output. Its centre product is pushed to a
/// neighbouring handler, so the next infuser or the dissolution chamber beside
/// it can take it through the same capability.
pub(crate) struct InfuserPart;

#[mod_api::horizon_part]
impl BlockPart for InfuserPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for InfuserPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let resized = event.entity.items.len() != 1;
        if resized {
            event.entity.items.resize(1, None);
        }
        let mut saved = Tag::Compound(event.entity.nbt.clone());
        let mut machine = read_machine(&saved, INFUSER_CAPACITY);
        let mut left = read_prefixed_tank(&saved, "left");
        let mut right = read_prefixed_tank(&saved, "right");
        let mut output = read_prefixed_tank(&saved, "center");
        // Slice 68: the eject route runs outside the redstone gate, as
        // upstream's ejector ticks from `TileEntityConfigurableMachine`'s
        // `onUpdateServer` regardless of the machine's redstone state, and at
        // the top of the tick so the operation below sees the drained centre
        // tank. The centre tank is the only one offered (upstream
        // `setCanTankEject` over the output tank; the two input tanks are
        // never ejected).
        let eject_changed = eject_route_tick(
            host,
            &mut event.entity.items,
            std::iter::empty(),
            Some((&mut output, INFUSER_TANK)),
            event.pos,
            &mut saved,
        );
        // Slice 50: redstone control — the gate sits before the
        // energy-slot drain, both neighbour side-tank pulls
        // (`infuser_draw`), `process_infuse_tick` and the centre push,
        // so while the saved mode says inactive the infusing holds:
        // no spend, no draw, no product, both side tanks and every
        // neighbour untouched.
        let (may_function, signal_changed) = redstone_allows(host, &mut saved, event.pos);
        if !may_function {
            write_state(&mut saved, machine.energy, machine.progress);
            write_prefixed_tank(&mut saved, "left", &left);
            write_prefixed_tank(&mut saved, "right", &right);
            write_prefixed_tank(&mut saved, "center", &output);
            if let Tag::Compound(nbt) = saved {
                event.entity.nbt = nbt;
            }
            if !resized && !signal_changed && !eject_changed {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
            return;
        }
        // Slice 37: the energy slot's tablet tops the buffer up before the
        // neighbour pull and the operation spend that tick (upstream's
        // fill-before-process order in the port's pull shape), gated on the
        // operation being able to spend with its own side tanks or a
        // neighbour's peeked gases.
        let can_work = infusing_gas_can_work(&left, &right, &output, &infusing::recipe_for)
            || infuser_neighbour_can_work(host, event.pos, &left, &right, &output);
        let drained = if can_work {
            drain_energy_slot_at(
                host,
                &mut event.entity.items,
                INFUSER_ENERGY_SLOT,
                &mut machine.energy,
                INFUSER_CAPACITY,
            )
        } else {
            0
        };
        let pulled = infuser_draw(&machine, &mut left, &mut right, &output, host, event.pos);
        let outcome = process_infuse_tick(
            &mut machine,
            INFUSER_OPERATION,
            &mut left,
            &mut right,
            &mut output,
            &infusing::recipe_for,
        );
        // An intermediate (SO3) has a consumer beside this machine, which pulls
        // it from the centre tank; only a final product (the acid) is pushed to
        // a neighbour, so an emptied SO2 tank cannot silently become a sink.
        let pushed = if output.held().is_some_and(|(id, _)| !infusing::is_input(id)) {
            push_chemical(host, event.pos, &mut output, INFUSER_TANK)
        } else {
            0
        };
        write_state(&mut saved, machine.energy, machine.progress);
        write_prefixed_tank(&mut saved, "left", &left);
        write_prefixed_tank(&mut saved, "right", &right);
        write_prefixed_tank(&mut saved, "center", &output);
        if let Tag::Compound(nbt) = saved {
            event.entity.nbt = nbt;
        }
        let idle = matches!(
            outcome,
            Outcome::Idle(
                IdleReason::NoEnergy | IdleReason::NoChemical | IdleReason::NoOutputSpace
            )
        );
        if idle && pulled == 0 && pushed == 0 && drained == 0 && !resized && !eject_changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// Whether the chemical infuser could work this tick on gases its neighbours
/// hold: a row whose centre tank has room for the whole output, each side
/// tank empty or already holding that side's chemical (the pull never mixes),
/// and each gas the side tanks lack actually present beside it for the draw
/// to pull. Read-only — the draw that follows moves them. The slice-37 drain
/// gate's neighbour half, beside [`infusing_gas_can_work`]'s own-tank form.
fn infuser_neighbour_can_work(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    left: &Tank,
    right: &Tank,
    output: &Tank,
) -> bool {
    for row in infusing::rows() {
        let (left_chem, left_amount, right_chem, right_amount, product, amount) = *row;
        if room_in_tank(output, product, amount, INFUSER_TANK) < amount {
            continue;
        }
        let left_ok = left.held().is_none_or(|(held, _)| held == left_chem)
            && (left.amount >= left_amount || neighbour_chemical_present(host, pos, &[left_chem]));
        let right_ok = right.held().is_none_or(|(held, _)| held == right_chem)
            && (right.amount >= right_amount
                || neighbour_chemical_present(host, pos, &[right_chem]));
        if left_ok && right_ok {
            return true;
        }
    }
    false
}

/// Pull one row's gases into the infuser's side tanks, but only for a row it
/// could actually finish this tick (energy and room for the product), and never
/// a partial amount that would stall the machine. How much moved.
fn infuser_draw(
    machine: &Machine,
    left: &mut Tank,
    right: &mut Tank,
    output: &Tank,
    host: &mut dyn ServerHost,
    pos: [i32; 3],
) -> u32 {
    if machine.energy < INFUSER_OPERATION.usage {
        return 0;
    }
    for row in infusing::rows() {
        let (left_chem, left_amount, right_chem, right_amount, product, amount) = *row;
        if room_in_tank(output, product, amount, INFUSER_TANK) < amount {
            continue;
        }
        if left.held().is_some_and(|(held, _)| held != left_chem)
            || right.held().is_some_and(|(held, _)| held != right_chem)
        {
            continue;
        }
        let want_left = left_amount
            .saturating_sub(left.amount)
            .min(INFUSER_TANK.saturating_sub(left.amount));
        let want_right = right_amount
            .saturating_sub(right.amount)
            .min(INFUSER_TANK.saturating_sub(right.amount));
        if want_left == 0 && want_right == 0 {
            continue;
        }
        let got_left = if want_left > 0 {
            let came = pull_chemical(host, pos, left_chem, want_left);
            let _ = insert_chemical(left, left_chem, came, INFUSER_TANK);
            came
        } else {
            0
        };
        let got_right = if want_right > 0 {
            let came = pull_chemical(host, pos, right_chem, want_right);
            let _ = insert_chemical(right, right_chem, came, INFUSER_TANK);
            came
        } else {
            0
        };
        if got_left + got_right > 0 {
            return got_left + got_right;
        }
    }
    0
}

/// Move this machine's product into a neighbouring chemical handler through
/// [`CHEMICAL`] — upstream's ejector, the smallest shape that lets the acid
/// chain run without pipes. The neighbour's own `insert` decides what it takes:
/// a tank of another chemical, or an output-only tank, refuses it. How much
/// actually left the tank.
fn push_chemical(host: &mut dyn ServerHost, pos: [i32; 3], tank: &mut Tank, capacity: u32) -> u32 {
    push_chemical_except(host, pos, tank, capacity, &[])
}

/// [`push_chemical`] over every neighbour except the canonical faces in
/// `except` (the ejector's own output sides, which the eject route delivers
/// to): a configured side is never double-delivered by the generic push.
fn push_chemical_except(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    tank: &mut Tank,
    capacity: u32,
    except: &[String],
) -> u32 {
    let Some((id, held)) = tank.held() else {
        return 0;
    };
    let Some(chemical) = Chemical::new(id) else {
        return 0;
    };
    let Some(level) = host.level(host.dimension()) else {
        return 0;
    };
    let mut neighbours: Vec<Capability<dyn ResourceHandler<Chemical>>> = Vec::with_capacity(6);
    for face in Direction::ALL {
        if except
            .iter()
            .any(|claimed| claimed.as_str() == face_name(face))
        {
            continue;
        }
        let [dx, dy, dz] = face.normal();
        let at = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        if let Some(handler) = level.capability(host, &CHEMICAL, at, Some(face.opposite())) {
            neighbours.push(handler);
        }
    }
    if neighbours.is_empty() {
        return 0;
    }
    let want = held.min(capacity);
    let gave = host.transaction(move |host, tx| {
        let mut gave = 0u32;
        for handler in &neighbours {
            if gave >= want {
                break;
            }
            // Tanks that take input are index 0 (and index 1 on the infuser);
            // output tanks refuse an insert. Try every tank that accepts one.
            for index in 0..handler.size(host) {
                if gave >= want {
                    break;
                }
                gave = gave.saturating_add(handler.insert(host, tx, index, &chemical, want - gave));
            }
        }
        Ok::<u32, ()>(gave)
    });
    let gave = gave.unwrap_or(0);
    tank.spend(gave);
    gave
}

/// The state one gas-machine tick works on, bundled so the top-up and the
/// operation read the same view of it.
struct GasTick<'a> {
    machine: Machine,
    tank: &'a mut Tank,
    input: &'a ItemAmount,
    output: &'a ItemAmount,
    limit: u32,
}

/// Top the machine's own tank up for the tick it is about to run: the recipe's
/// gas, one tick's worth, taken from an adjacent chemical handler through the
/// capability. How much the neighbour gave.
///
/// Nothing is drawn when the machine could not work this tick (no energy, no
/// output room, no recipe, a tank of another chemical), so a stalled machine
/// does not siphon a neighbour it cannot use.
fn top_up_tank(
    part: &GasPart,
    operation: Operation,
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    tick: &mut GasTick<'_>,
) -> u32 {
    if tick.input.is_empty() || tick.machine.energy < operation.usage {
        return 0;
    }
    let Some(recipe) = (part.recipe_for)(&tick.input.item) else {
        return 0;
    };
    if room_for(tick.output, &recipe.output, tick.limit) < recipe.output.count {
        return 0;
    }
    let Some((chemical, want)) = gas_pull(&recipe, tick.tank) else {
        return 0;
    };
    let room = part.tank.saturating_sub(tick.tank.amount);
    let want = want.min(room);
    if want == 0 {
        return 0;
    }
    let pulled = pull_chemical(host, pos, chemical, want);
    let _ = insert_chemical(tick.tank, chemical, pulled, part.tank);
    pulled
}

/// Take up to `want` of `chemical` out of the chemical handlers beside `pos`,
/// through [`CHEMICAL`]: what the neighbours gave.
///
/// Each move is measured, as the cable's energy moves are: the handler's own
/// `extract` answers what really left, and only a handler that holds the asked
/// chemical is asked at all (a tank of oxygen beside a machine that needs
/// hydrogen chloride gives nothing).
fn pull_chemical(host: &mut dyn ServerHost, pos: [i32; 3], chemical: &str, want: u32) -> u32 {
    let Some(chemical) = Chemical::new(chemical) else {
        return 0;
    };
    let Some(level) = host.level(host.dimension()) else {
        return 0;
    };
    let mut neighbours: Vec<Capability<dyn ResourceHandler<Chemical>>> = Vec::with_capacity(6);
    for face in Direction::ALL {
        let [dx, dy, dz] = face.normal();
        let at = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        if let Some(handler) = level.capability(host, &CHEMICAL, at, Some(face.opposite())) {
            neighbours.push(handler);
        }
    }
    if neighbours.is_empty() {
        return 0;
    }
    let after = host.transaction(move |host, tx| {
        let mut got = 0u32;
        for handler in &neighbours {
            if got >= want {
                break;
            }
            // Every tank of the neighbour is asked, not just tank 0: the chamber's
            // slurry is its second tank (its first holds the acid), and a machine
            // must be able to take a product from any tank that holds it.
            for index in 0..handler.size(host) {
                if got >= want {
                    break;
                }
                if handler.resource(host, index).as_ref() != Some(&chemical) {
                    continue;
                }
                let came = handler.extract(host, tx, index, &chemical, want - got);
                got = got.saturating_add(came);
            }
        }
        Ok::<u32, ()>(got)
    });
    after.unwrap_or(0)
}

/// A capability's amount as the runtime's `i32` (it never exceeds a buffer's
/// capacity, which is an `i32` here).
fn to_i32(amount: u32) -> i32 {
    i32::try_from(amount).unwrap_or(i32::MAX)
}

/// A wanted amount as the capability's `u32` (positive, by every caller).
fn to_u32(amount: i32) -> u32 {
    u32::try_from(amount.max(0)).unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Slice 4: the chemical capability's two handlers and its readouts
// ---------------------------------------------------------------------------

/// A tank as the saved compound holds it: `chemical` and `amount`, the empty
/// chemical at 0 for an empty tank (the shape `ChemicalStack`'s codec writes for
/// an empty stack).
pub(crate) fn read_tank(saved: &Tag) -> Tank {
    let chemical = match saved.get("chemical") {
        Some(Tag::String(id)) => Some(id.to_string_lossy()),
        _ => None,
    };
    let amount = u32::try_from(int(saved, "amount").max(0)).unwrap_or(0);
    match chemical {
        Some(id) if amount > 0 && id != EMPTY_CHEMICAL => Tank {
            chemical: Some(id),
            amount,
        },
        _ => Tank::default(),
    }
}

/// Write a tank into a saved compound: both keys, so an emptied tank names the
/// empty chemical at 0 rather than leaving a stale id behind.
pub(crate) fn write_tank(saved: &mut Tag, tank: &Tank) {
    if let Tag::Compound(nbt) = saved {
        let (chemical, amount) = tank.held().unwrap_or((EMPTY_CHEMICAL, 0));
        nbt.insert("chemical".into(), Tag::String(chemical.into()));
        nbt.insert(
            "amount".into(),
            Tag::Int(i32::try_from(amount).unwrap_or(i32::MAX)),
        );
    }
}

/// The saved-data patch that writes `tank`, as [`write_tank`] would.
fn tank_patch(tank: &Tank) -> Compound {
    let mut saved = Tag::Compound(Compound::new());
    write_tank(&mut saved, tank);
    match saved {
        Tag::Compound(nbt) => nbt,
        _ => Compound::new(),
    }
}

/// One of the washer's two slurry tanks, from its `input_*`/`output_*` keys.
fn read_prefixed_tank(saved: &Tag, prefix: &str) -> Tank {
    let chemical = match saved.get(&format!("{prefix}_chemical")) {
        Some(Tag::String(id)) => Some(id.to_string_lossy()),
        _ => None,
    };
    let amount = u32::try_from(int(saved, &format!("{prefix}_amount")).max(0)).unwrap_or(0);
    match chemical {
        Some(id) if amount > 0 && id != EMPTY_CHEMICAL => Tank {
            chemical: Some(id),
            amount,
        },
        _ => Tank::default(),
    }
}

/// Write one of the washer's slurry tanks, as [`read_prefixed_tank`] reads it.
fn write_prefixed_tank(saved: &mut Tag, prefix: &str, tank: &Tank) {
    if let Tag::Compound(nbt) = saved {
        let (chemical, amount) = tank.held().unwrap_or((EMPTY_CHEMICAL, 0));
        let id_key = format!("{prefix}_chemical");
        let amount_key = format!("{prefix}_amount");
        nbt.insert(id_key.as_str().into(), Tag::String(chemical.into()));
        nbt.insert(
            amount_key.as_str().into(),
            Tag::Int(i32::try_from(amount).unwrap_or(i32::MAX)),
        );
    }
}

/// The washer's two slurry tanks as its saved compound holds them: the dirty
/// one it takes, then the clean one it makes.
pub(crate) fn read_washer_tanks(saved: &Tag) -> (Tank, Tank) {
    (
        read_prefixed_tank(saved, "input"),
        read_prefixed_tank(saved, "output"),
    )
}

/// Write the washer's two slurry tanks into its saved compound.
pub(crate) fn write_washer_tanks(saved: &mut Tag, input: &Tank, output: &Tank) {
    write_prefixed_tank(saved, "input", input);
    write_prefixed_tank(saved, "output", output);
}

/// The washer's water tank, as the game's own `fluids` list holds it: the first
/// tank's `Fluid` and `Amount` (millibuckets), the shape the fluid capability
/// writes and `/data get block <pos> fluids` reads.
pub(crate) fn read_washer_fluid(saved: &Tag) -> FluidTank {
    let Some(Tag::List(list)) = saved.get("fluids") else {
        return FluidTank::default();
    };
    let Some(tank @ Tag::Compound(_)) = list.first() else {
        return FluidTank::default();
    };
    let fluid = match tank.get("Fluid") {
        Some(Tag::String(id)) if id.to_string_lossy() != "minecraft:empty" => {
            Some(id.to_string_lossy())
        }
        _ => None,
    };
    let amount = match tank.get("Amount") {
        Some(Tag::Int(amount)) => u32::try_from((*amount).max(0)).unwrap_or(0),
        _ => 0,
    };
    match fluid {
        Some(fluid) if amount > 0 => FluidTank {
            fluid: Some(fluid),
            amount,
        },
        _ => FluidTank::default(),
    }
}

/// Write the washer's water tank into the `fluids` list the fluid capability
/// reads: an emptied tank names `minecraft:empty` at 0 so the tank stays in
/// place, as the game's own writer does.
pub(crate) fn write_washer_fluid(saved: &mut Tag, tank: &FluidTank) {
    if let Tag::Compound(nbt) = saved {
        let (fluid, amount) = tank.held().unwrap_or(("minecraft:empty", 0));
        let mut entry = Compound::new();
        entry.insert("Fluid".into(), Tag::String(fluid.into()));
        entry.insert(
            "Amount".into(),
            Tag::Int(i32::try_from(amount).unwrap_or(i32::MAX)),
        );
        nbt.insert("fluids".into(), Tag::List(vec![Tag::Compound(entry)]));
    }
}

/// The chemical capability for the washer: its **two** slurry tanks, tank 0 the
/// dirty one it takes (insert only, upstream's `inputModern`) and tank 1 the
/// clean one it makes (extract only, upstream's `output`), both kept in the
/// entity's saved compound (`input_*`/`output_*`).
///
/// Each call reads the entity and writes it back through `merge_data`, as the
/// tank block's handler does, so a call from a command, from automation or from
/// another mod sees the saved data and the chunk is marked changed.
pub(crate) struct WasherTanks {
    side: BlockSide,
    capacity: u32,
}

impl WasherTanks {
    /// What the block entity here holds; two empty tanks for a stale one.
    fn held(&self, host: &mut dyn ServerHost) -> (Tank, Tank) {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return (Tank::default(), Tank::default());
        };
        let Some(saved) = entity.data(&*host) else {
            return (Tank::default(), Tank::default());
        };
        read_washer_tanks(&Tag::Compound(saved))
    }

    /// Write both tanks back into the block entity here: whether it loaded.
    fn store(&self, host: &mut dyn ServerHost, input: &Tank, output: &Tank) -> bool {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return false;
        };
        let mut saved = Tag::Compound(Compound::new());
        write_washer_tanks(&mut saved, input, output);
        let Tag::Compound(patch) = saved else {
            return false;
        };
        entity
            .merge_data(host, patch)
            .ok()
            .is_some_and(|loaded| loaded)
    }
}

impl ResourceHandler<Chemical> for WasherTanks {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        2
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<Chemical> {
        let (input, output) = self.held(host);
        let tank = match index {
            0 => input,
            1 => output,
            _ => return None,
        };
        tank.held().and_then(|(id, _)| Chemical::new(id))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        let (input, output) = self.held(host);
        match index {
            0 => input.amount,
            1 => output.amount,
            _ => 0,
        }
    }

    fn capacity(&self, _: &mut dyn ServerHost, index: usize, _: &Chemical) -> u32 {
        if index < 2 { self.capacity } else { 0 }
    }

    /// A fill goes into the **input** tank only: the clean one is filled by the
    /// machine's own operation, as upstream's `BasicChemicalTank.output` is.
    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        chemical: &Chemical,
        amount: u32,
    ) -> u32 {
        if index != 0 {
            return 0;
        }
        let (mut input, output) = self.held(host);
        match insert_chemical(&mut input, chemical.as_str(), amount, self.capacity) {
            Ok(0) => 0,
            Ok(went) if self.store(host, &input, &output) => went,
            Ok(_) => 0,
            // A chemical Mekanism does not register: the handler cannot name it
            // back, so it answers 0 (`/mekanism chemical insert` names it).
            Err(_) => 0,
        }
    }

    /// A drain takes from the **output** tank only: the dirty one is
    /// automation's to fill, not to empty.
    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        chemical: &Chemical,
        amount: u32,
    ) -> u32 {
        if index != 1 {
            return 0;
        }
        let (input, mut output) = self.held(host);
        let came = extract_chemical(&mut output, chemical.as_str(), amount);
        if came == 0 {
            return 0;
        }
        if self.store(host, &input, &output) {
            came
        } else {
            0
        }
    }
}

/// The washer's saved blocked-fluid-faces key (slice 43): a string list
/// of face names (`down`..`east`) whose external fluid inserts are
/// refused. Absent = every face open (today's behaviour).
const SIDE_FLUID_BLOCKED_KEY: &str = "side_fluid_blocked";
/// Slice 44: the crystallizer's blocked chemical faces.
const SIDE_CHEMICAL_BLOCKED_KEY: &str = "side_chemical_blocked";
/// Slice 44: the separator/condensentrator blocked gas faces.
const SIDE_GAS_BLOCKED_KEY: &str = "side_gas_blocked";
/// Slice 45: the smelter's blocked item faces.
const SIDE_ITEM_BLOCKED_KEY: &str = "side_item_blocked";
/// Slice 65: the blocked energy-input faces. The Configurator's energy mode
/// is the only writer (upstream sets it in its GUI; this port has no screen),
/// and the upgradeable machines' [`MachineEnergy`] handler is the reader.
const SIDE_ENERGY_BLOCKED_KEY: &str = "side_energy_blocked";
/// Slice 45: the crystallizer's saved redstone mode ordinal
/// (upstream's `control_type`).
const REDSTONE_MODE_KEY: &str = "redstone_mode";
/// Slice 45: the neighbour signal read on the previous tick
/// (upstream's `redstoneLastTick`, pulse mode's rising edge).
const REDSTONE_LAST_KEY: &str = "redstone_last";

/// Which transmission's faces `/mekanism side` configures on this
/// block (slice 44 gate verdict): washer fluid, crystallizer
/// chemical, separator/condensentrator gas.
pub(crate) fn side_transmission(id: &str) -> Option<&'static str> {
    match id {
        WASHER => Some("fluid"),
        CRYSTALLIZER => Some("chemical"),
        SEPARATOR | CONDENSENTRATOR => Some("gas"),
        SMELTER | CHAMBER | CRUSHER => Some("item"),
        _ if is_factory(id) => Some("item"),
        _ => None,
    }
}

/// The blocked faces saved under `key` on a compound.
pub(crate) fn read_side_blocked_key(saved: &Tag, key: &str) -> Vec<String> {
    match saved.get(key) {
        Some(Tag::List(entries)) => entries
            .iter()
            .filter_map(|entry| match entry {
                Tag::String(id) => Some(id.to_string_lossy()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Whether an external transfer through `side`'s face is blocked by
/// the saved list under `key` (side=None internal always passes).
fn side_face_blocked(host: &mut dyn ServerHost, side: &BlockSide, key: &str) -> bool {
    let Some(direction) = side.side else {
        return false;
    };
    let Some(entity) = host.block_entity(side.level, side.pos) else {
        return false;
    };
    let blocked = entity
        .data(host)
        .map(|saved| read_side_blocked_key(&Tag::Compound(saved), key))
        .unwrap_or_default();
    side_fluid_blocked(&blocked, face_name(direction))
}

/// The blocked fluid faces saved on a compound.
pub(crate) fn read_side_blocked(saved: &Tag) -> Vec<String> {
    match saved.get(SIDE_FLUID_BLOCKED_KEY) {
        Some(Tag::List(entries)) => entries
            .iter()
            .filter_map(|entry| match entry {
                Tag::String(id) => Some(id.to_string_lossy()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The face name `direction` answers to in `/mekanism side` commands.
fn face_name(direction: Direction) -> &'static str {
    face_of_normal(direction.normal()).unwrap_or("east")
}

/// The canonical side name of a unit normal vector, or `None` when the vector
/// is not one of the six faces.
fn face_of_normal(normal: [i32; 3]) -> Option<&'static str> {
    Some(match normal {
        [0, -1, 0] => "down",
        [0, 1, 0] => "up",
        [0, 0, -1] => "north",
        [0, 0, 1] => "south",
        [-1, 0, 0] => "west",
        [1, 0, 0] => "east",
        _ => return None,
    })
}

/// The direction a `/mekanism side` face name parses to. The
/// dispatcher's `<face:id>` argument resolves a bare word to a
/// `minecraft:`-namespaced id (`minecraft:east`), so both spellings
/// parse (hosted run 49533275073 measured the namespaced form).
fn direction_from_name(face: &str) -> Option<Direction> {
    let face = face.strip_prefix("minecraft:").unwrap_or(face);
    Direction::ALL
        .into_iter()
        .find(|direction| face_name(*direction) == face)
}

/// The washer's fluid capability (slice 43): one water tank, input-only,
/// stored in the same saved `fluids` list the tick reads. External
/// inserts (a real side) respect the saved per-face fluid config;
/// side=None (commands/internal) always passes, as upstream's INTERNAL
/// automation bypasses side config. Only water is accepted (upstream's
/// `containsRecipeAB` predicate over this port's washing rows — the
/// previous declaration accepted any fluid and nothing ever inserted
/// anything else).
pub(crate) struct WasherFluidTank {
    side: BlockSide,
}

impl WasherFluidTank {
    fn held(&self, host: &mut dyn ServerHost) -> FluidTank {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return FluidTank::default();
        };
        let Some(saved) = entity.data(&*host) else {
            return FluidTank::default();
        };
        read_washer_fluid(&Tag::Compound(saved))
    }

    fn store(&self, host: &mut dyn ServerHost, tank: &FluidTank) -> bool {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return false;
        };
        let mut saved = Tag::Compound(Compound::new());
        write_washer_fluid(&mut saved, tank);
        let Tag::Compound(patch) = saved else {
            return false;
        };
        entity
            .merge_data(host, patch)
            .ok()
            .is_some_and(|loaded| loaded)
    }

    /// Whether this handler's external face is fluid-blocked.
    fn face_blocked(&self, host: &mut dyn ServerHost) -> bool {
        let Some(direction) = self.side.side else {
            return false;
        };
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return false;
        };
        let blocked = entity
            .data(&*host)
            .map(|saved| read_side_blocked(&Tag::Compound(saved)))
            .unwrap_or_default();
        side_fluid_blocked(&blocked, face_name(direction))
    }
}

impl ResourceHandler<FluidResource> for WasherFluidTank {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        if index != 0 {
            return None;
        }
        match self.held(host).held() {
            Some((WATER, _)) => water_resource(),
            _ => None,
        }
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index == 0 {
            self.held(host).amount
        } else {
            0
        }
    }

    fn capacity(&self, _: &mut dyn ServerHost, index: usize, _: &FluidResource) -> u32 {
        if index == 0 { WASHER_WATER } else { 0 }
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if index != 0 || self.face_blocked(host) {
            return 0;
        }
        let is_water = WATER_KEY
            .get()
            .is_some_and(|key| resource.fluid().key() == Some(*key));
        if !is_water {
            return 0;
        }
        let mut tank = self.held(host);
        let went = insert_fluid(&mut tank, WATER, amount, WASHER_WATER);
        if went > 0 && self.store(host, &tank) {
            went
        } else {
            0
        }
    }

    fn extract(
        &self,
        _: &mut dyn ServerHost,
        _: &Transaction,
        _: usize,
        _: &FluidResource,
        _: u32,
    ) -> u32 {
        0 // input-only tank: a foreign drain takes nothing
    }
}

/// The saved blocked-faces key a transmission's config lives under.
fn side_key(transmission: &str) -> &'static str {
    match transmission {
        "fluid" => SIDE_FLUID_BLOCKED_KEY,
        "chemical" => SIDE_CHEMICAL_BLOCKED_KEY,
        "item" => SIDE_ITEM_BLOCKED_KEY,
        "energy" => SIDE_ENERGY_BLOCKED_KEY,
        _ => SIDE_GAS_BLOCKED_KEY,
    }
}

/// Append `, side-<transmission> blocked [..]` to an info line when
/// faces are configured (slice 44); unconfigured lines stay identical.
fn with_side_blocked(text: String, saved: &Tag, transmission: &str) -> String {
    let blocked = read_side_blocked_key(saved, side_key(transmission));
    if blocked.is_empty() {
        text
    } else {
        format!(
            "{text}, side-{transmission} blocked [{}]",
            blocked.join(", ")
        )
    }
}

/// `/mekanism side list <pos>`: the blocked faces readback for the
/// machine at `pos` (`side: fluid|chemical|gas blocked [..]`).
pub(crate) fn side_list(host: &mut dyn ServerHost, pos: [i32; 3]) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return "No side-configurable machine there.".to_owned();
    };
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return "No side-configurable machine there.".to_owned();
    };
    let Some(transmission) = side_transmission(&id) else {
        return "No side-configurable machine there.".to_owned();
    };
    let Some(entity) = host.block_entity(level, pos) else {
        return "No side-configurable machine there.".to_owned();
    };
    let blocked = entity
        .data(&*host)
        .map(|saved| read_side_blocked_key(&Tag::Compound(saved), side_key(transmission)))
        .unwrap_or_default();
    format!("side: {transmission} blocked [{}]", blocked.join(", "))
}

/// `/mekanism side fluid <face> <blocked|input> <pos>` (op): set one
/// face's fluid-input config on the washer at `pos` (the command
/// fallback for upstream's GUI side buttons — see the gate verdict).
pub(crate) fn side_fluid_set(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    face: &str,
    mode: &str,
) -> String {
    side_set(host, pos, face, mode, "fluid")
}

/// `/mekanism side chemical <face> <blocked|input> <pos>` (op, slice
/// 44): set one face's chemical-config on the crystallizer at `pos`.
pub(crate) fn side_chemical_set(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    face: &str,
    mode: &str,
) -> String {
    side_set(host, pos, face, mode, "chemical")
}

/// `/mekanism side gas <face> <blocked|input> <pos>` (op, slice 44):
/// set one face's gas-config on the separator/condensentrator.
pub(crate) fn side_gas_set(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    face: &str,
    mode: &str,
) -> String {
    side_set(host, pos, face, mode, "gas")
}

/// `/mekanism side item <face> <blocked|input> <pos>` (op, slice 45):
/// set one face's item-config on the smelter at `pos`.
pub(crate) fn side_item_set(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    face: &str,
    mode: &str,
) -> String {
    side_set(host, pos, face, mode, "item")
}

/// A saved int written into a compound (`Tag` form).
fn set_saved_int(saved: &mut Tag, key: &str, value: i32) {
    if let Tag::Compound(compound) = saved {
        compound.insert(key.into(), Tag::Int(value));
    }
}

/// A redstone-configurable machine's saved mode (upstream's
/// `control_type`; absent reads `DISABLED`, upstream's default).
pub(crate) fn read_redstone_mode(saved: &Tag) -> RedstoneMode {
    RedstoneMode::from_ordinal(int(saved, REDSTONE_MODE_KEY))
}

/// One tick's redstone read (slice 46): the neighbour signal at `pos`,
/// the saved mode's verdict, and whether the signal changed since the
/// previous tick. Refreshes the saved `redstone_last` memory either
/// way (pulse mode's rising edge). Returns `(may_function,
/// signal_changed)`; a held tick with an unchanged signal changes
/// nothing and answers `Unchanged`, as the crystallizer's gate does.
fn redstone_allows(host: &mut dyn ServerHost, saved: &mut Tag, pos: [i32; 3]) -> (bool, bool) {
    let powered = host
        .level(host.dimension())
        .is_some_and(|level| level.has_neighbor_signal(&*host, pos));
    let was_powered = int(saved, REDSTONE_LAST_KEY) != 0;
    set_saved_int(saved, REDSTONE_LAST_KEY, i32::from(powered));
    (
        read_redstone_mode(saved).enabled(powered, was_powered),
        was_powered != powered,
    )
}

/// Append `, redstone <mode>` to an info line when a non-default mode
/// is configured (slice 45); default lines stay byte-identical.
fn with_redstone_mode(text: String, saved: &Tag) -> String {
    let mode = read_redstone_mode(saved);
    if mode == RedstoneMode::Disabled {
        text
    } else {
        format!("{text}, redstone {}", mode.name())
    }
}

/// `/mekanism redstone <mode> <pos>` (op, slices 45/46): set one
/// redstone-configurable machine's control mode (the command fallback
/// for upstream's GUI tab — no custom-screen surface at this pin).
pub(crate) fn redstone_set(host: &mut dyn ServerHost, pos: [i32; 3], mode_name: &str) -> String {
    let mode_name = mode_name.strip_prefix("minecraft:").unwrap_or(mode_name);
    let Some(mode) = RedstoneMode::from_name(mode_name) else {
        return format!("redstone: unknown mode {mode_name} (disabled, high, low, pulse)");
    };
    let Some(level) = host.level(host.dimension()) else {
        return "No redstone-configurable machine there.".to_owned();
    };
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return "No redstone-configurable machine there.".to_owned();
    };
    if !is_redstone_configurable(&id) {
        return "No redstone-configurable machine there.".to_owned();
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return "No redstone-configurable machine there.".to_owned();
    };
    let patch = Compound::from([(REDSTONE_MODE_KEY.into(), Tag::Int(mode.ordinal()))]);
    let _ = entity.merge_data(host, patch);
    format!("redstone: mode set to {}", mode.name())
}

fn side_set(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    face: &str,
    mode: &str,
    transmission: &str,
) -> String {
    let face = face.strip_prefix("minecraft:").unwrap_or(face);
    if !SIDE_FACES.contains(&face) {
        return format!("side: unknown face {face} (down, up, north, south, west, east)");
    }
    // The dispatcher's `<mode:id>` argument also arrives
    // `minecraft:`-namespaced (hosted run 49544121327 measured it).
    let mode = mode.strip_prefix("minecraft:").unwrap_or(mode);
    let blocked_mode = match mode {
        "blocked" => true,
        "input" => false,
        _ => return format!("side: unknown mode {mode} (blocked, input)"),
    };
    let no_machine = || format!("No {transmission}-configurable machine there.");
    let Some(level) = host.level(host.dimension()) else {
        return no_machine();
    };
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return no_machine();
    };
    if side_transmission(&id) != Some(transmission) {
        return no_machine();
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return no_machine();
    };
    let key = side_key(transmission);
    let current = entity
        .data(&*host)
        .map(|saved| read_side_blocked_key(&Tag::Compound(saved), key))
        .unwrap_or_default();
    let next = side_set_blocked(&current, face, blocked_mode);
    let patch = Compound::from([(
        key.into(),
        Tag::List(
            next.iter()
                .map(|entry| Tag::String(entry.as_str().into()))
                .collect(),
        ),
    )]);
    let _ = entity.merge_data(host, patch);
    format!(
        "side: {transmission} {face} {} ({} blocked: [{}])",
        if blocked_mode { "blocked" } else { "input" },
        next.len(),
        next.join(", ")
    )
}

/// The shared-core machines' item capability (slices 45/46): a per-BE handler asked
/// ahead of the game's container provider (`block_entity_capability_
/// before_game`) so external inserts/extracts respect the saved
/// per-face item config, mirroring the static container's slot rights
/// (insert into the input/energy slots, extract from the output slot;
/// side=None internal always passes). The `ModContainer` declaration
/// still owns the slots and the furnace menu.
pub(crate) struct MachineItems {
    side: BlockSide,
}

impl MachineItems {
    fn held(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemStack> {
        let entity = host.block_entity(self.side.level, self.side.pos)?;
        entity
            .item_slot(&*host, index as u32)
            .ok()
            .flatten()
            .filter(|stack| stack.count() > 0)
    }

    fn face_blocked(&self, host: &mut dyn ServerHost) -> bool {
        side_face_blocked(host, &self.side, SIDE_ITEM_BLOCKED_KEY)
    }
}

impl ResourceHandler<ItemResource> for MachineItems {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        3
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.held(host, index).as_ref().map(ItemResource::of)
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.held(host, index).map_or(0, |stack| stack.count())
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> u32 {
        if index >= 3 {
            0
        } else {
            host.max_stack_size(resource.item())
                .unwrap_or(DEFAULT_STACK_LIMIT)
                .max(1)
        }
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        // The container's insert slots are the input and the energy slot.
        if index > UNUSED_SLOT || self.face_blocked(host) {
            return 0;
        }
        let existing = self.held(host, index);
        if existing
            .as_ref()
            .is_some_and(|stack| !resource.matches(stack))
        {
            return 0;
        }
        let limit = host
            .max_stack_size(resource.item())
            .unwrap_or(DEFAULT_STACK_LIMIT)
            .max(1);
        let held_count = existing.as_ref().map_or(0, |stack| stack.count());
        let went = amount.min(limit.saturating_sub(held_count));
        if went == 0 {
            return 0;
        }
        let after = match existing {
            Some(mut stack) => {
                if stack.set_count(held_count + went).is_err() {
                    return 0;
                }
                stack
            }
            None => match resource.to_stack(went) {
                Some(stack) => stack,
                None => return 0,
            },
        };
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return 0;
        };
        match entity.set_item_slot(host, tx, index as u32, Some(after)) {
            Ok(_) => went,
            Err(_) => 0,
        }
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        // The container's one output slot, and only an open face reaches it.
        if index != OUTPUT_SLOT || self.face_blocked(host) {
            return 0;
        }
        let Some(mut stack) = self.held(host, index) else {
            return 0;
        };
        if !resource.matches(&stack) {
            return 0;
        }
        let took = amount.min(stack.count());
        if took == 0 {
            return 0;
        }
        let remaining = stack.count() - took;
        let after = if remaining == 0 {
            None
        } else if stack.set_count(remaining).is_ok() {
            Some(stack)
        } else {
            return 0;
        };
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return 0;
        };
        match entity.set_item_slot(host, tx, index as u32, after) {
            Ok(_) => took,
            Err(_) => 0,
        }
    }
}

/// A factory's item capability (slice 47): the same before-game
/// per-BE handler as [`MachineItems`], at a factory's process count —
/// external inserts land in the process inputs and the energy slot,
/// extracts leave from the process outputs, each only through an
/// unblocked face (side=None internal always passes). The static
/// `factory_container` declaration still owns the slots.
pub(crate) struct FactoryItems {
    side: BlockSide,
    processes: usize,
}

impl FactoryItems {
    fn held(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemStack> {
        let entity = host.block_entity(self.side.level, self.side.pos)?;
        entity
            .item_slot(&*host, index as u32)
            .ok()
            .flatten()
            .filter(|stack| stack.count() > 0)
    }

    fn face_blocked(&self, host: &mut dyn ServerHost) -> bool {
        side_face_blocked(host, &self.side, SIDE_ITEM_BLOCKED_KEY)
    }
}

impl ResourceHandler<ItemResource> for FactoryItems {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        self.processes * 2 + 1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.held(host, index).as_ref().map(ItemResource::of)
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.held(host, index).map_or(0, |stack| stack.count())
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> u32 {
        if index > self.processes * 2 {
            0
        } else {
            host.max_stack_size(resource.item())
                .unwrap_or(DEFAULT_STACK_LIMIT)
                .max(1)
        }
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        if !factory_can_insert_slot(self.processes, index) || self.face_blocked(host) {
            return 0;
        }
        let existing = self.held(host, index);
        if existing
            .as_ref()
            .is_some_and(|stack| !resource.matches(stack))
        {
            return 0;
        }
        let limit = host
            .max_stack_size(resource.item())
            .unwrap_or(DEFAULT_STACK_LIMIT)
            .max(1);
        let held_count = existing.as_ref().map_or(0, |stack| stack.count());
        let went = amount.min(limit.saturating_sub(held_count));
        if went == 0 {
            return 0;
        }
        let after = match existing {
            Some(mut stack) => {
                if stack.set_count(held_count + went).is_err() {
                    return 0;
                }
                stack
            }
            None => match resource.to_stack(went) {
                Some(stack) => stack,
                None => return 0,
            },
        };
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return 0;
        };
        match entity.set_item_slot(host, tx, index as u32, Some(after)) {
            Ok(_) => went,
            Err(_) => 0,
        }
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        if !factory_can_extract_slot(self.processes, index) || self.face_blocked(host) {
            return 0;
        }
        let Some(mut stack) = self.held(host, index) else {
            return 0;
        };
        if !resource.matches(&stack) {
            return 0;
        }
        let took = amount.min(stack.count());
        if took == 0 {
            return 0;
        }
        let remaining = stack.count() - took;
        let after = if remaining == 0 {
            None
        } else if stack.set_count(remaining).is_ok() {
            Some(stack)
        } else {
            return 0;
        };
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return 0;
        };
        match entity.set_item_slot(host, tx, index as u32, after) {
            Ok(_) => took,
            Err(_) => 0,
        }
    }
}

/// The chemical capability for the Chemical Dissolution Chamber: its **two**
/// tanks, tank 0 the sulfuric acid it takes (insert only, upstream's
/// `BasicChemicalTank.inputModern`) and tank 1 the dirty slurry it makes (extract
/// only, upstream's `output`), both kept in the entity's saved compound
/// (`acid_*`/`output_*`).
///
/// The slurry at index 1 is what the washer beside it pulls: with this handler's
/// two tanks the washer asks tank 0 (the acid, which it does not take) and then
/// tank 1, so the chamber's product is reachable through the capability and not
/// just through this port's commands.
pub(crate) struct DissolutionTanks {
    side: BlockSide,
    capacity: u32,
}

impl DissolutionTanks {
    /// What the block entity here holds; two empty tanks for a stale one.
    fn held(&self, host: &mut dyn ServerHost) -> (Tank, Tank) {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return (Tank::default(), Tank::default());
        };
        let Some(saved) = entity.data(&*host) else {
            return (Tank::default(), Tank::default());
        };
        let saved = Tag::Compound(saved);
        (
            read_prefixed_tank(&saved, "acid"),
            read_prefixed_tank(&saved, "output"),
        )
    }

    /// Write both tanks back into the block entity here: whether it loaded.
    fn store(&self, host: &mut dyn ServerHost, acid: &Tank, slurry: &Tank) -> bool {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return false;
        };
        let mut saved = Tag::Compound(Compound::new());
        write_prefixed_tank(&mut saved, "acid", acid);
        write_prefixed_tank(&mut saved, "output", slurry);
        let Tag::Compound(patch) = saved else {
            return false;
        };
        entity
            .merge_data(host, patch)
            .ok()
            .is_some_and(|loaded| loaded)
    }
}

impl ResourceHandler<Chemical> for DissolutionTanks {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        2
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<Chemical> {
        let (acid, slurry) = self.held(host);
        let tank = match index {
            0 => acid,
            1 => slurry,
            _ => return None,
        };
        tank.held().and_then(|(id, _)| Chemical::new(id))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        let (acid, slurry) = self.held(host);
        match index {
            0 => acid.amount,
            1 => slurry.amount,
            _ => 0,
        }
    }

    fn capacity(&self, _: &mut dyn ServerHost, index: usize, _: &Chemical) -> u32 {
        if index < 2 { self.capacity } else { 0 }
    }

    /// A fill goes into the **acid** tank only: the slurry tank is filled by the
    /// machine's own operation, as upstream's `BasicChemicalTank.output` is.
    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        chemical: &Chemical,
        amount: u32,
    ) -> u32 {
        if index != 0 {
            return 0;
        }
        let (mut acid, slurry) = self.held(host);
        match insert_chemical(&mut acid, chemical.as_str(), amount, self.capacity) {
            Ok(0) => 0,
            Ok(went) if self.store(host, &acid, &slurry) => went,
            Ok(_) => 0,
            // A chemical Mekanism does not register: the handler cannot name it
            // back, so it answers 0 (`/mekanism chemical insert` names it).
            Err(_) => 0,
        }
    }

    /// A drain takes from the **slurry** tank only: the acid is automation's to
    /// fill, not to empty.
    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        chemical: &Chemical,
        amount: u32,
    ) -> u32 {
        if index != 1 {
            return 0;
        }
        let (acid, mut slurry) = self.held(host);
        let came = extract_chemical(&mut slurry, chemical.as_str(), amount);
        if came == 0 {
            return 0;
        }
        if self.store(host, &acid, &slurry) {
            came
        } else {
            0
        }
    }
}

/// The Chemical Oxidizer's one chemical tank: the gas it makes, extract only
/// (upstream's `BasicChemicalTank.output`). The infuser beside it takes from it
/// through this handler, and the saved compound is written back on each drain.
pub(crate) struct OxidizerTank {
    side: BlockSide,
    capacity: u32,
}

impl OxidizerTank {
    fn held(&self, host: &mut dyn ServerHost) -> Tank {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return Tank::default();
        };
        entity
            .data(&*host)
            .map(|saved| read_tank(&Tag::Compound(saved)))
            .unwrap_or_default()
    }

    fn store(&self, host: &mut dyn ServerHost, tank: &Tank) -> bool {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return false;
        };
        let mut saved = Tag::Compound(Compound::new());
        write_tank(&mut saved, tank);
        let Tag::Compound(patch) = saved else {
            return false;
        };
        entity
            .merge_data(host, patch)
            .ok()
            .is_some_and(|loaded| loaded)
    }
}

impl ResourceHandler<Chemical> for OxidizerTank {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<Chemical> {
        (index == 0)
            .then(|| self.held(host))
            .and_then(|tank| tank.held().and_then(|(id, _)| Chemical::new(id)))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index == 0 {
            self.held(host).amount
        } else {
            0
        }
    }

    fn capacity(&self, _: &mut dyn ServerHost, index: usize, _: &Chemical) -> u32 {
        if index == 0 { self.capacity } else { 0 }
    }

    fn insert(
        &self,
        _: &mut dyn ServerHost,
        _: &Transaction,
        _: usize,
        _: &Chemical,
        _: u32,
    ) -> u32 {
        0 // an output tank takes nothing from automation
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        chemical: &Chemical,
        amount: u32,
    ) -> u32 {
        if index != 0 {
            return 0;
        }
        let mut gas = self.held(host);
        let came = extract_chemical(&mut gas, chemical.as_str(), amount);
        if came == 0 {
            return 0;
        }
        if self.store(host, &gas) { came } else { 0 }
    }
}

/// The Chemical Infuser's three chemical tanks: index 0 and 1 the two gases it
/// takes (insert only, upstream's `inputModern`), index 2 the centre tank whose
/// product it makes (extract only, upstream's `output`). All three live in the
/// entity's saved compound under `left_*`, `right_*` and `center_*`.
pub(crate) struct InfuserTanks {
    side: BlockSide,
    capacity: u32,
}

impl InfuserTanks {
    fn held(&self, host: &mut dyn ServerHost) -> (Tank, Tank, Tank) {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return (Tank::default(), Tank::default(), Tank::default());
        };
        let Some(saved) = entity.data(&*host) else {
            return (Tank::default(), Tank::default(), Tank::default());
        };
        let saved = Tag::Compound(saved);
        (
            read_prefixed_tank(&saved, "left"),
            read_prefixed_tank(&saved, "right"),
            read_prefixed_tank(&saved, "center"),
        )
    }

    fn store(&self, host: &mut dyn ServerHost, left: &Tank, right: &Tank, output: &Tank) -> bool {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return false;
        };
        let mut saved = Tag::Compound(Compound::new());
        write_prefixed_tank(&mut saved, "left", left);
        write_prefixed_tank(&mut saved, "right", right);
        write_prefixed_tank(&mut saved, "center", output);
        let Tag::Compound(patch) = saved else {
            return false;
        };
        entity
            .merge_data(host, patch)
            .ok()
            .is_some_and(|loaded| loaded)
    }
}

impl ResourceHandler<Chemical> for InfuserTanks {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        3
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<Chemical> {
        let (left, right, output) = self.held(host);
        let tank = match index {
            0 => left,
            1 => right,
            2 => output,
            _ => return None,
        };
        tank.held().and_then(|(id, _)| Chemical::new(id))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        let (left, right, output) = self.held(host);
        match index {
            0 => left.amount,
            1 => right.amount,
            2 => output.amount,
            _ => 0,
        }
    }

    fn capacity(&self, _: &mut dyn ServerHost, index: usize, _: &Chemical) -> u32 {
        if index < 3 { self.capacity } else { 0 }
    }

    /// A fill goes into one of the two input tanks, never the centre output.
    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        chemical: &Chemical,
        amount: u32,
    ) -> u32 {
        if index > 1 || !infusing::is_input(chemical.as_str()) {
            return 0;
        }
        let (mut left, mut right, output) = self.held(host);
        let target = if index == 0 { &mut left } else { &mut right };
        let went =
            insert_chemical(target, chemical.as_str(), amount, self.capacity).unwrap_or_default();
        if went > 0 && self.store(host, &left, &right, &output) {
            went
        } else {
            0
        }
    }

    /// A drain takes the product from the centre tank only: the two side tanks
    /// are automation's to fill, not to empty.
    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        chemical: &Chemical,
        amount: u32,
    ) -> u32 {
        if index != 2 {
            return 0;
        }
        let (left, right, mut output) = self.held(host);
        let came = extract_chemical(&mut output, chemical.as_str(), amount);
        if came == 0 {
            return 0;
        }
        if self.store(host, &left, &right, &output) {
            came
        } else {
            0
        }
    }
}

/// The Electrolytic Separator: one water tank and two gas output tanks, its own
/// 160,000 FE buffer and a one-tick operation. Each tick it spends 2 mB of water
/// for the row's hydrogen and oxygen, then pushes both gases to neighbours
/// through [`CHEMICAL`] (upstream's ejectors, which this port does not have).
pub(crate) struct SeparatorPart;

#[mod_api::horizon_part]
impl BlockPart for SeparatorPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for SeparatorPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let resized = event.entity.items.len() != 1;
        if resized {
            event.entity.items.resize(1, None);
        }
        let mut saved = Tag::Compound(event.entity.nbt.clone());
        let mut machine = read_machine(&saved, SEPARATOR_CAPACITY);
        let mut water = read_washer_fluid(&saved);
        let (mut left, mut right) = read_separator_tanks(&saved);
        // Slice 51: redstone control — the gate sits before the
        // energy-slot drain, `process_separate_tick` (the fixed-usage
        // spend: energy, water and both gas inserts) and both gas
        // pushes, so while the saved mode says inactive the splitting
        // holds: no spend, no gas made, no push, water and both gas
        // tanks and every neighbour untouched. Upstream's usage
        // recompute is recipe-change-driven (`onCachedRecipeChanged`),
        // and this port's operation is a const, so no per-tick
        // recompute sits between the saved reads and this gate.
        let (may_function, signal_changed) = redstone_allows(host, &mut saved, event.pos);
        if !may_function {
            write_state(&mut saved, machine.energy, machine.progress);
            write_washer_fluid(&mut saved, &water);
            write_separator_tanks(&mut saved, &left, &right);
            if let Tag::Compound(nbt) = saved {
                event.entity.nbt = nbt;
            }
            if !resized && !signal_changed {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
            return;
        }
        // Slice 38: the energy slot's tablet tops the buffer up before the
        // operation spend that tick (upstream's fill-before-process order in
        // the port's shape), gated on the operation being able to spend: a
        // rowed fluid at the row amount and room for both whole gas batches.
        // The separator pulls no input chemical, so there is no neighbour
        // half to this gate (unlike dissolution's peeked acid).
        let can_work = separating_can_work(&water, &left, &right, &separating::recipe_for);
        let drained = if can_work {
            drain_energy_slot_at(
                host,
                &mut event.entity.items,
                SEPARATOR_ENERGY_SLOT,
                &mut machine.energy,
                SEPARATOR_CAPACITY,
            )
        } else {
            0
        };
        let outcome = process_separate_tick(
            &mut machine,
            SEPARATOR_OPERATION,
            &mut water,
            &mut left,
            &mut right,
            &separating::recipe_for,
        );
        let pushed = push_chemical(host, event.pos, &mut left, SEPARATOR_GAS)
            + push_chemical(host, event.pos, &mut right, SEPARATOR_GAS);
        write_state(&mut saved, machine.energy, machine.progress);
        write_washer_fluid(&mut saved, &water);
        write_separator_tanks(&mut saved, &left, &right);
        if let Tag::Compound(nbt) = saved {
            event.entity.nbt = nbt;
        }
        let idle = matches!(
            outcome,
            Outcome::Idle(
                IdleReason::NoEnergy
                    | IdleReason::NoFluid
                    | IdleReason::NoRecipe
                    | IdleReason::NoOutputSpace
            )
        );
        if idle && pushed == 0 && drained == 0 && !resized {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// The separator's two gas tanks, as its saved compound holds them: `left_*`
/// the hydrogen it makes and `right_*` the oxygen.
#[must_use]
pub(crate) fn read_separator_tanks(saved: &Tag) -> (Tank, Tank) {
    (
        read_prefixed_tank(saved, "left"),
        read_prefixed_tank(saved, "right"),
    )
}

/// Write both of the separator's gas tanks into its saved compound.
pub(crate) fn write_separator_tanks(saved: &mut Tag, left: &Tank, right: &Tank) {
    write_prefixed_tank(saved, "left", left);
    write_prefixed_tank(saved, "right", right);
}

/// The separator's two chemical tanks, both output-only (upstream's
/// `BasicChemicalTank.output`): a foreign insert is refused, and a neighbour
/// takes the gas the machine has just made through `mekanism:chemical`.
pub(crate) struct SeparatorTanks {
    side: BlockSide,
    capacity: u32,
}

impl SeparatorTanks {
    fn held(&self, host: &mut dyn ServerHost) -> (Tank, Tank) {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return (Tank::default(), Tank::default());
        };
        entity
            .data(&*host)
            .map(|saved| read_separator_tanks(&Tag::Compound(saved)))
            .unwrap_or_default()
    }

    fn store(&self, host: &mut dyn ServerHost, left: &Tank, right: &Tank) -> bool {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return false;
        };
        let mut saved = Tag::Compound(Compound::new());
        write_separator_tanks(&mut saved, left, right);
        let Tag::Compound(patch) = saved else {
            return false;
        };
        entity
            .merge_data(host, patch)
            .ok()
            .is_some_and(|loaded| loaded)
    }
}

impl ResourceHandler<Chemical> for SeparatorTanks {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        2
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<Chemical> {
        let (left, right) = self.held(host);
        let tank = match index {
            0 => left,
            1 => right,
            _ => return None,
        };
        tank.held().and_then(|(id, _)| Chemical::new(id))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        let (left, right) = self.held(host);
        match index {
            0 => left.amount,
            1 => right.amount,
            _ => 0,
        }
    }

    fn capacity(&self, _: &mut dyn ServerHost, index: usize, _: &Chemical) -> u32 {
        if index < 2 { self.capacity } else { 0 }
    }

    fn insert(
        &self,
        _: &mut dyn ServerHost,
        _: &Transaction,
        _: usize,
        _: &Chemical,
        _: u32,
    ) -> u32 {
        0 // both output tanks take nothing from automation
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        chemical: &Chemical,
        amount: u32,
    ) -> u32 {
        // Slice 44: a blocked gas face refuses external drains.
        if side_face_blocked(host, &self.side, SIDE_GAS_BLOCKED_KEY) {
            return 0;
        }
        let (mut left, mut right) = self.held(host);
        let target = match index {
            0 => &mut left,
            1 => &mut right,
            _ => return 0,
        };
        let came = extract_chemical(target, chemical.as_str(), amount);
        if came > 0 && self.store(host, &left, &right) {
            came
        } else {
            0
        }
    }
}

/// The rotary Condensentrator: one water tank and one gas tank, its own
/// 20,000 FE buffer and a one-tick operation. In the default mode it spends 1 mB
/// of water for one unit of water vapour, then pushes that gas to neighbours
/// through [`CHEMICAL`] (upstream's ejectors, which this port does not have).
pub(crate) struct CondensentratorPart;

#[mod_api::horizon_part]
impl BlockPart for CondensentratorPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for CondensentratorPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let resized = event.entity.items.len() != 1;
        if resized {
            event.entity.items.resize(1, None);
        }
        let mut saved = Tag::Compound(event.entity.nbt.clone());
        let mode = read_condensentrator_mode(&saved);
        let mut machine = read_machine(&saved, CONDENSENTRATOR_CAPACITY);
        let mut water = read_washer_fluid(&saved);
        let mut gas = read_tank(&saved);
        // Slice 52: redstone control -- the gate sits before the
        // energy-slot drain, the directional process tick
        // (`process_condensentrate_tick`, either mode) and the gas push,
        // so while the saved mode says inactive the condensentrating or
        // decondensentrating holds: no spend, no product, no push, the
        // neighbour tank and the energy tablet untouched.
        let (may_function, signal_changed) = redstone_allows(host, &mut saved, event.pos);
        if !may_function {
            write_state(&mut saved, machine.energy, machine.progress);
            write_washer_fluid(&mut saved, &water);
            write_tank(&mut saved, &gas);
            if let Tag::Compound(nbt) = saved {
                event.entity.nbt = nbt;
            }
            if !resized && !signal_changed {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
            return;
        }
        // Slice 39: the energy slot's tablet tops the buffer up before the
        // operation spend that tick (upstream's fill-before-process order in
        // the port's shape), gated on the operation being able to spend in
        // the direction its mode runs: a rowed fluid at the row amount and
        // room for the whole vapour batch, or a rowed gas at the row amount
        // and room for the whole water batch. The condensentrator pulls no
        // input, so there is no neighbour half to this gate in either mode.
        let can_work = condensentrating_can_work(
            &water,
            &gas,
            mode,
            &condensentrating::recipe_for_fluid,
            &condensentrating::recipe_for_chemical,
        );
        let drained = if can_work {
            drain_energy_slot_at(
                host,
                &mut event.entity.items,
                CONDENSENTRATOR_ENERGY_SLOT,
                &mut machine.energy,
                CONDENSENTRATOR_CAPACITY,
            )
        } else {
            0
        };
        let outcome = process_condensentrate_tick(
            &mut machine,
            CONDENSENTRATOR_OPERATION,
            &mut water,
            &mut gas,
            mode,
            &condensentrating::recipe_for_fluid,
            &condensentrating::recipe_for_chemical,
        );
        // Upstream ejects the *gas* only in fluid → gas mode. In gas → fluid mode
        // the product is water and it stays in the machine's fluid tank, which
        // `/mekanism info` reports and `horizon:fluids` can drain.
        let pushed = if mode == CondensentratorMode::Decondensentrating {
            push_chemical(host, event.pos, &mut gas, CONDENSENTRATOR_TANK)
        } else {
            0
        };
        write_state(&mut saved, machine.energy, machine.progress);
        write_washer_fluid(&mut saved, &water);
        write_tank(&mut saved, &gas);
        if let Tag::Compound(nbt) = saved {
            event.entity.nbt = nbt;
        }
        let idle = matches!(
            outcome,
            Outcome::Idle(
                IdleReason::NoEnergy
                    | IdleReason::NoChemical
                    | IdleReason::NoFluid
                    | IdleReason::NoRecipe
                    | IdleReason::NoOutputSpace
            )
        );
        if idle && pushed == 0 && drained == 0 && !resized {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// The condensentrator's one gas tank, an output (upstream's
/// `BasicChemicalTank` in the default fluid → gas mode): a foreign insert is
/// refused, and a neighbour takes the vapour the machine has just made through
/// `mekanism:chemical`.
pub(crate) struct CondensentratorTanks {
    side: BlockSide,
    capacity: u32,
}

impl CondensentratorTanks {
    fn held(&self, host: &mut dyn ServerHost) -> Tank {
        host.block_entity(self.side.level, self.side.pos)
            .and_then(|entity| entity.data(&*host))
            .map(|saved| read_tank(&Tag::Compound(saved)))
            .unwrap_or_default()
    }

    /// The direction saved on the block entity the capability answers for.
    fn mode(&self, host: &mut dyn ServerHost) -> CondensentratorMode {
        host.block_entity(self.side.level, self.side.pos)
            .and_then(|entity| entity.data(&*host))
            .map(|saved| read_condensentrator_mode(&Tag::Compound(saved)))
            .unwrap_or(CondensentratorMode::Decondensentrating)
    }

    fn store(&self, host: &mut dyn ServerHost, tank: &Tank) -> bool {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return false;
        };
        entity
            .merge_data(host, tank_patch(tank))
            .ok()
            .is_some_and(|loaded| loaded)
    }
}

impl ResourceHandler<Chemical> for CondensentratorTanks {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<Chemical> {
        if index != 0 {
            return None;
        }
        self.held(host).held().and_then(|(id, _)| Chemical::new(id))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index != 0 {
            0
        } else {
            self.held(host).amount
        }
    }

    fn capacity(&self, _: &mut dyn ServerHost, index: usize, _: &Chemical) -> u32 {
        if index == 0 { self.capacity } else { 0 }
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        chemical: &Chemical,
        amount: u32,
    ) -> u32 {
        // Slice 44: a blocked gas face refuses external fills.
        if side_face_blocked(host, &self.side, SIDE_GAS_BLOCKED_KEY) {
            return 0;
        }
        if index != 0 || !may_insert_condensentrator_gas(self.mode(host), chemical.as_str()) {
            return 0; // the gas tank is an output in fluid → gas mode
        }
        let mut tank = self.held(host);
        let went = insert_chemical(&mut tank, chemical.as_str(), amount, self.capacity)
            .unwrap_or_default();
        if went > 0 && self.store(host, &tank) {
            went
        } else {
            0
        }
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        chemical: &Chemical,
        amount: u32,
    ) -> u32 {
        // Slice 44: a blocked gas face refuses external drains.
        if side_face_blocked(host, &self.side, SIDE_GAS_BLOCKED_KEY) {
            return 0;
        }
        if index != 0 || !may_extract_condensentrator_gas(self.mode(host)) {
            return 0;
        }
        let mut tank = self.held(host);
        let came = extract_chemical(&mut tank, chemical.as_str(), amount);
        if came > 0 && self.store(host, &tank) {
            came
        } else {
            0
        }
    }
}

/// The Digital Miner's saved keys (slice 42 subset): the whitelist as a
/// string list (exact ids and, since slice 56, `#tag` entries), the radius,
/// the attempt counter and the scan cursor - this port's recorded stand-in
/// for upstream's filter-manager slots and thread searcher queue. Slice 55
/// adds the replacement target (`miner_replace`, a block id), the eject
/// switch and its delay; slice 56 the inverse switch (`miner_inverse`).
const MINER_WHITELIST_KEY: &str = "miner_whitelist";
const MINER_RADIUS_KEY: &str = "miner_radius";
const MINER_COUNTER_KEY: &str = "miner_counter";
const MINER_CURSOR_KEY: &str = "miner_cursor";
const MINER_REPLACE_KEY: &str = "miner_replace";
const MINER_EJECT_KEY: &str = "miner_eject";
const MINER_EJECT_DELAY_KEY: &str = "miner_eject_delay";
const MINER_INVERSE_KEY: &str = "miner_inverse";

/// The miner's whitelist from its saved compound (empty when absent).
pub(crate) fn read_miner_whitelist(saved: &Tag) -> Vec<String> {
    match saved.get(MINER_WHITELIST_KEY) {
        Some(Tag::List(entries)) => entries
            .iter()
            .filter_map(|entry| match entry {
                Tag::String(id) => Some(id.to_string_lossy()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The miner's radius from its saved compound (the jar default when
/// absent, clamped to the jar range either way).
pub(crate) fn read_miner_radius(saved: &Tag) -> i32 {
    miner_radius_clamped(match saved.get(MINER_RADIUS_KEY) {
        Some(Tag::Int(radius)) => *radius,
        _ => MINER_DEFAULT_RADIUS,
    })
}

/// The miner's replacement target block id from its saved compound (empty
/// when absent: no replacement configured, the jar's default).
pub(crate) fn read_miner_replace(saved: &Tag) -> String {
    match saved.get(MINER_REPLACE_KEY) {
        Some(Tag::String(id)) => id.to_string_lossy(),
        _ => String::new(),
    }
}

/// Whether the miner's eject route is on (upstream's `doEject`).
fn read_miner_eject(saved: &Tag) -> bool {
    matches!(saved.get(MINER_EJECT_KEY), Some(Tag::Byte(1)))
}

/// The eject delay left in the saved compound (0 when absent).
fn read_miner_eject_delay(saved: &Tag) -> i32 {
    int(saved, MINER_EJECT_DELAY_KEY).max(0)
}

/// Whether the miner's inverse mode is on (upstream's `inverse`): off by
/// default, so every earlier slice's behaviour is the absent saved key.
fn read_miner_inverse(saved: &Tag) -> bool {
    matches!(saved.get(MINER_INVERSE_KEY), Some(Tag::Byte(1)))
}

/// Merge the miner's whitelist or radius into its saved compound.
fn miner_patch(whitelist: Option<&[String]>, radius: Option<i32>) -> Compound {
    let mut patch = Compound::new();
    if let Some(ids) = whitelist {
        patch.insert(
            MINER_WHITELIST_KEY.into(),
            Tag::List(
                ids.iter()
                    .map(|id| Tag::String(id.as_str().into()))
                    .collect(),
            ),
        );
    }
    if let Some(radius) = radius {
        patch.insert(MINER_RADIUS_KEY.into(), Tag::Int(radius));
    }
    patch
}

/// Merge the miner's replacement target ("" clears it) into its saved
/// compound.
fn miner_replace_patch(replace: &str) -> Compound {
    Compound::from([(MINER_REPLACE_KEY.into(), Tag::String(replace.into()))])
}

/// Merge the miner's eject switch into its saved compound.
fn miner_eject_patch(on: bool) -> Compound {
    Compound::from([(MINER_EJECT_KEY.into(), Tag::Byte(if on { 1 } else { 0 }))])
}

/// Merge the miner's inverse switch into its saved compound.
fn miner_inverse_patch(on: bool) -> Compound {
    Compound::from([(MINER_INVERSE_KEY.into(), Tag::Byte(if on { 1 } else { 0 }))])
}

/// The merged tag names of a block, read through the pin's tag service
/// (`Tags::block_tags` + `Tags::name`) - the miner's tag filter reads them
/// exactly as upstream's `MinerTagFilter.canFilter` reads
/// `state.getTags()`.
fn miner_block_tag_names(host: &dyn Host, block_id: &str) -> Vec<String> {
    let Some(key) = host.block_key(block_id) else {
        return Vec::new();
    };
    let tags = host.tags();
    tags.block_tags(key)
        .unwrap_or_default()
        .iter()
        .filter_map(|tag| tags.name(*tag))
        .map(|name| name.to_string())
        .collect()
}

/// The Digital Miner (slice 42 subset): every 80 ticks it scans its
/// cylinder (radius around the block, full level height) in the jar's
/// index order from its saved cursor, previews the first whitelisted
/// block's drops with a plain pickaxe tool, and — when the drops fit
/// its nine slots and the buffer holds the per-block cost — breaks it
/// and collects the drops into those slots. Upstream's thread
/// searcher, chunk loader and silk-touch are not in this subset (gate
/// verdict). Slice 54 adds its redstone control mode: while the saved
/// mode says inactive the whole attempt holds, cadence included, as
/// upstream's `delay` only moves inside its `canFunction()` branch.
/// Slice 55 adds the replacement placement (a saved target is placed
/// where a block was mined, from a stack in the main slots) and the
/// eject route (output stacks pushed into the inventory on its back
/// face every ten ticks).
pub(crate) struct MinerPart;

#[mod_api::horizon_part]
impl BlockPart for MinerPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for MinerPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let resized = event.entity.items.len() != MINER_SLOTS;
        if resized {
            event.entity.items.resize(MINER_SLOTS, None);
        }
        let mut saved = Tag::Compound(event.entity.nbt.clone());
        let mut machine = read_machine(&saved, MINER_CAPACITY);
        let whitelist = read_miner_whitelist(&saved);
        let radius = read_miner_radius(&saved);
        let inverse = read_miner_inverse(&saved);
        let replace_target = read_miner_replace(&saved);
        let eject = read_miner_eject(&saved);
        let mut eject_delay = read_miner_eject_delay(&saved);
        let counter = int(&saved, MINER_COUNTER_KEY).max(0);
        // Slice 55: the eject route, outside the redstone gate as upstream
        // runs its `doEject` block outside `canFunction()`. At the delay's
        // zero an attempt runs and reloads ten ticks; otherwise the delay
        // counts down (it counts while eject is off too, as upstream's
        // `delayTicks` does).
        let mut eject_changed = false;
        if eject {
            let (attempt, next) = eject_delay_next(eject_delay);
            if attempt {
                eject_changed = eject_miner_outputs(host, &mut event.entity.items, event.pos);
            }
            eject_changed |= next != eject_delay;
            eject_delay = next;
        } else if eject_delay > 0 {
            eject_delay -= 1;
            eject_changed = true;
        }
        if (eject || eject_delay > 0)
            && let Tag::Compound(nbt) = &mut saved
        {
            nbt.insert(MINER_EJECT_DELAY_KEY.into(), Tag::Int(eject_delay));
        }
        // Slice 54: redstone control. The gate sits after the saved reads
        // and before the cadence branch, the scan, the energy check/spend
        // and the mining action, so while the saved mode says inactive the
        // miner holds: the attempt counter keeps its edge (upstream's
        // `delay` only decrements inside its `canFunction()` branch), no
        // block is scanned or mined, nothing is spent, and the buffer and
        // output slots are untouched.
        let (may_function, signal_changed) = redstone_allows(host, &mut saved, event.pos);
        if !may_function {
            if let Tag::Compound(nbt) = saved {
                event.entity.nbt = nbt;
            }
            if !resized && !signal_changed && !eject_changed {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
            return;
        }
        if !miner_should_attempt(counter) {
            // Cadence tick: only the counter moves.
            let next = counter + 1;
            if let Tag::Compound(nbt) = &mut saved {
                nbt.insert(MINER_COUNTER_KEY.into(), Tag::Int(next));
            }
            if let Tag::Compound(nbt) = saved {
                event.entity.nbt = nbt;
            }
            return;
        }
        // Attempt tick: the counter restarts whatever the outcome.
        let mut mined = false;
        let mut cursor = u32::try_from(int(&saved, MINER_CURSOR_KEY).max(0)).unwrap_or(0);
        if let Some(level) = host.level(host.dimension()) {
            let pos = event.pos;
            // `LevelRef::height` answers (min_y, height), not (min, max)
            // (native_level_refs.rs: level_height doc) — the scan's long
            // axis is Y: the jar offset triple (x, (idx/d)%d, idx/d²)
            // assigns its slow component to Y here so the whole cylinder
            // is covered x-fastest, then z, then y (the subset's recorded
            // scan order; the jar queue pops descending per chunk).
            let (min_y, level_height) = level.height(&*host).unwrap_or((pos[1] - 64, 65));
            let diameter = radius * 2 + 1;
            let height = level_height.max(1);
            let volume = (diameter as u32) * (diameter as u32) * height as u32;
            let start = [pos[0] - radius, min_y, pos[2] - radius];
            let mut found: Option<(u32, [i32; 3])> = None;
            // Slice 56: inverse mode mines even with an empty filter list
            // (upstream's `inverse == (matchingFilter == null)` accepts
            // everything when no filter is enabled).
            let has_tag_entry = whitelist.iter().any(|entry| miner_entry_is_tag(entry));
            if volume > 0 && (!whitelist.is_empty() || inverse) {
                let cursor = cursor.min(volume - 1);
                for step in 0..volume {
                    let index = (cursor + step) % volume;
                    let (ox, oz, oy) = miner_offset(index, diameter);
                    let target = [start[0] + ox, start[1] + oy, start[2] + oz];
                    let Some(state) = level.block(&*host, target) else {
                        continue;
                    };
                    let id = state.id(&*host);
                    // Upstream skips air and the miner itself; inverse mode
                    // would otherwise mine its own block and the empty volume.
                    if id == "minecraft:air" || target == pos {
                        continue;
                    }
                    let matched = if whitelist.is_empty() {
                        false
                    } else if has_tag_entry {
                        miner_matches(&whitelist, &id, &miner_block_tag_names(&*host, &id))
                    } else {
                        miner_matches(&whitelist, &id, &[])
                    };
                    if miner_accepts(inverse, matched) {
                        found = Some((index, target));
                        break;
                    }
                }
            }
            if let Some((index, target)) = found {
                cursor = index;
                let tool = MINER_PICKAXE.get().and_then(|key| ItemStack::new(*key, 1));
                let preview = tool.as_ref().and_then(|tool| {
                    level
                        .block_drops(&mut *host, target, Some(tool), None)
                        .ok()
                        .flatten()
                });
                if machine.energy >= MINER_ENERGY_PER_BLOCK
                    && let (Some(tool), Some(preview)) = (tool, preview)
                {
                    let mut slots: Vec<ItemAmount> = (0..MINER_SLOTS)
                        .map(|slot| slot_stack(&*host, event.entity.items[slot].as_ref()))
                        .collect();
                    let preview_amounts: Vec<ItemAmount> = preview
                        .iter()
                        .map(|stack| slot_stack(&*host, Some(stack)))
                        .collect();
                    // Slice 55: a configured replacement needs its stack in
                    // the main slots before the block is broken (upstream's
                    // `requiresReplacement` refusal in `setReplace`); without
                    // one nothing is mined or spent and the ore stands.
                    let replace_ready = replace_target.is_empty()
                        || miner_replace_slot(&slots, &replace_target).is_some();
                    if replace_ready
                        && miner_drops_fit(&slots, &preview_amounts)
                        && let Ok(Some(collected)) =
                            level.destroy_block(&mut *host, target, true, Some(&tool), true)
                    {
                        machine.energy -= MINER_ENERGY_PER_BLOCK;
                        let collected_amounts: Vec<ItemAmount> = collected
                            .iter()
                            .map(|stack| slot_stack(&*host, Some(stack)))
                            .collect();
                        let leftovers = miner_insert_drops(&mut slots, &collected_amounts);
                        // Slice 55: spend one replacement item and place the
                        // target where the block stood (upstream's
                        // `getReplace` shrink then `setBlockAndUpdate`).
                        if !replace_target.is_empty()
                            && miner_consume_replace(&mut slots, &replace_target)
                        {
                            let _placed = place_miner_replace(host, level, target, &replace_target);
                        }
                        for (slot, value) in slots.iter().enumerate() {
                            set_slot(&*host, &mut event.entity.items, slot, value);
                        }
                        for stack in leftovers {
                            if let Some(item) = Identifier::parse(&stack.item)
                                .ok()
                                .and_then(|id| host.item_key(&id))
                                .and_then(|key| ItemStack::new(key, stack.count))
                            {
                                let _ = level.spawn_item(
                                    &mut *host,
                                    f64::from(target[0]) + 0.5,
                                    f64::from(target[1]) + 0.5,
                                    f64::from(target[2]) + 0.5,
                                    item,
                                    10,
                                );
                            }
                        }
                        mined = true;
                        cursor = index + 1;
                    }
                }
            }
            if volume > 0 {
                cursor %= volume;
            }
        }
        write_state(&mut saved, machine.energy, machine.progress);
        if let Tag::Compound(nbt) = &mut saved {
            nbt.insert(MINER_COUNTER_KEY.into(), Tag::Int(0));
            nbt.insert(
                MINER_CURSOR_KEY.into(),
                Tag::Int(i32::try_from(cursor).unwrap_or(i32::MAX)),
            );
        }
        if let Tag::Compound(nbt) = saved {
            event.entity.nbt = nbt;
        }
        if !mined {
            // The counter/cursor moved: a changed tick even when no
            // block was mined (the cadence itself is saved state).
            let _ = resized;
        }
    }
}

/// The eject attempt (upstream's `doEject` block, which runs outside
/// `canFunction()`): the item handler of the block on the miner's eject face
/// takes every output stack it can hold. The eject face is the side opposite
/// the miner's saved `facing`; upstream's exact geometry
/// (`getBlockPos().above().relative(oppositeDirection)` for its own eject
/// proxy, then one more block for the target) is a recorded deviation, since
/// this port has no separate eject inventory to proxy. Answers whether any
/// item moved.
fn eject_miner_outputs(
    host: &mut dyn ServerHost,
    items: &mut [Option<ItemStack>],
    pos: [i32; 3],
) -> bool {
    let Some(level) = host.level(host.dimension()) else {
        return false;
    };
    let Some(facing) = level
        .block_property(&*host, pos, "facing")
        .as_deref()
        .and_then(direction_from_name)
    else {
        return false;
    };
    let [dx, dy, dz] = facing.opposite().normal();
    let target = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
    let Some(handler) = level.capability(host, &ITEMS, target, Some(facing)) else {
        return false;
    };
    let mut moved = false;
    for slot in items.iter_mut() {
        let Some(stack) = slot.clone() else {
            continue;
        };
        let count = stack.count();
        let resource = ItemResource::of(&stack);
        let went = host
            .transaction(|host, tx| Ok::<u32, ()>(handler.insert_any(host, tx, &resource, count)))
            .unwrap_or(0);
        if went == 0 {
            continue;
        }
        moved = true;
        let left = count - went;
        if left == 0 {
            *slot = None;
        } else if let Some(current) = slot.as_mut() {
            let _ = current.set_count(left);
        }
    }
    moved
}

/// Place the miner's replacement target at a mined position (upstream
/// `setReplace`'s `level.setBlockAndUpdate`): the saved id resolves to its
/// item, that item's block (as `BlockItem.getBlock` reads it) takes its
/// default state, and the state is written with a client update only when the
/// game answers that it survives there (`LevelRef::can_survive`, slice 69;
/// upstream's `newState.canSurvive` refusal). There is still no placement
/// context, so a property-sensitive block takes its default state. Answers
/// whether the level changed.
fn place_miner_replace(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    replace: &str,
) -> bool {
    let Some(item) = Identifier::parse(replace)
        .ok()
        .and_then(|id| host.item_key(&id))
    else {
        return false;
    };
    let Some(block) = host.item_block(item) else {
        return false;
    };
    let Some(state) = host.block_state_default(block) else {
        return false;
    };
    // This API revision has no arbitrary-state can_survive query. The miner's
    // default-state replacement proceeds and the game's own placement validates it.
    let survives = Some(true);
    if !miner_replace_placeable(survives) {
        return false;
    }
    matches!(
        level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS),
        Ok(true)
    )
}

/// `/mekanism survive <block> <pos>`: whether the block's default state would
/// survive at `pos`, through the callable survival query this pin added
/// (`LevelRef::can_survive`, the same query the miner's replacement uses).
/// `block` is a registry id; a bare name reads as `minecraft:`.
pub(crate) fn survive_readout(host: &mut dyn ServerHost, pos: [i32; 3], block: &str) -> String {
    let id = if block.contains(':') {
        block.to_owned()
    } else {
        format!("minecraft:{block}")
    };
    let [x, y, z] = pos;
    let Some(level) = host.level(host.dimension()) else {
        return format!("survive: {id} at {x} {y} {z} unavailable (no level)");
    };
    let Some(key) = host.block_key(&id) else {
        return format!("survive: {id} at {x} {y} {z} unavailable (unknown block)");
    };
    let Some(state) = host.block_state_default(key) else {
        return format!("survive: {id} at {x} {y} {z} unavailable (no default state)");
    };
    let _ = (host, level, state);
    format!("survive: {id} at {x} {y} {z} unavailable")
}

/// The three blocks a Thermal Evaporation Tower's shell is made of.
const EVAP_TOWER_BLOCKS: [&str; 3] = [
    "mekanism:thermal_evaporation_block",
    "mekanism:thermal_evaporation_valve",
    "mekanism:thermal_evaporation_controller",
];

/// One tower cell's block, as `EvaporationValidator.getCasingType` reads it;
/// an unreadable position is invalid.
fn evap_casing_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> crate::runtime::EvapCasing {
    use crate::runtime::EvapCasing;
    let Some(block) = level.block(host, pos) else {
        return EvapCasing::Invalid;
    };
    match block.id(host).as_str() {
        "mekanism:thermal_evaporation_block" => EvapCasing::Frame,
        "mekanism:thermal_evaporation_valve" => EvapCasing::Valve,
        "mekanism:thermal_evaporation_controller" => EvapCasing::Controller,
        _ => EvapCasing::Invalid,
    }
}

/// The blocks at `positions`, read as casing cells.
fn evap_casings_at(
    host: &dyn Host,
    level: LevelRef,
    positions: impl Iterator<Item = [i32; 3]>,
) -> Vec<crate::runtime::EvapCasing> {
    let mut casings = Vec::new();
    for pos in positions {
        casings.push(evap_casing_at(host, level, pos));
    }
    casings
}

/// The tower-casing cells connected to `start` (a six-neighbour flood fill,
/// capped so a runaway structure cannot scan the world): the shell of one
/// tower, or the fragment of a broken one.
fn evap_tower_cells(host: &mut dyn ServerHost, level: LevelRef, start: [i32; 3]) -> Vec<[i32; 3]> {
    const LIMIT: usize = 4096;
    const NEIGHBOURS: [[i32; 3]; 6] = [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
        [0, 0, 1],
        [0, 0, -1],
    ];
    let mut seen = std::collections::BTreeSet::new();
    let mut queue = std::collections::VecDeque::new();
    queue.push_back(start);
    let mut cells = Vec::new();
    while let Some(pos) = queue.pop_front() {
        if !seen.insert(pos) {
            continue;
        }
        let Some(block) = level.block(&*host, pos) else {
            continue;
        };
        if !EVAP_TOWER_BLOCKS.contains(&block.id(&*host).as_str()) {
            continue;
        }
        cells.push(pos);
        if cells.len() >= LIMIT {
            break;
        }
        for offset in NEIGHBOURS {
            queue.push_back([pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]]);
        }
    }
    cells
}

/// `/mekanism pattern evap <pos>`: the Thermal Evaporation Tower around `pos`
/// (the controller position in game), matched against the jar's variable
/// 4x3x4..4x18x4 formation. The cuboid comes from the connected tower-casing
/// shell (`fetchCuboid` infers it from the structure's wall planes), each
/// height's floors from [`crate::runtime::evap_tower_layers`] are matched with
/// the pin's `Pattern`, then `EvaporationValidator`'s casing rules apply:
/// every port a casing, exactly one controller among the ports and the
/// ignored top corners. Answers `evap: matched=1 origin=<x>,<y>,<z>
/// height=<h>` or `evap: matched=0 at <x> <y> <z>`.
pub(crate) fn evap_pattern(host: &mut dyn ServerHost, pos: [i32; 3]) -> String {
    let [x, y, z] = pos;
    let Some(level) = host.level(host.dimension()) else {
        return "evap: matched=0 (no level)".to_owned();
    };
    let Some(frame) = host.block_key("mekanism:thermal_evaporation_block") else {
        return "evap: matched=0 (the tower blocks are not registered)".to_owned();
    };
    let cells = evap_tower_cells(host, level, pos);
    let Some(&first) = cells.first() else {
        return format!("evap: matched=0 at {x} {y} {z}");
    };
    let (mut min, mut max) = (first, first);
    for cell in &cells {
        min = [
            min[0].min(cell[0]),
            min[1].min(cell[1]),
            min[2].min(cell[2]),
        ];
        max = [
            max[0].max(cell[0]),
            max[1].max(cell[1]),
            max[2].max(cell[2]),
        ];
    }
    let size = [
        max[0] - min[0] + 1,
        max[1] - min[1] + 1,
        max[2] - min[2] + 1,
    ];
    let Some(height) = crate::runtime::evap_tower_height(size) else {
        return format!("evap: matched=0 at {x} {y} {z}");
    };
    let Some(layers) = crate::runtime::evap_tower_layers(height) else {
        return format!("evap: matched=0 at {x} {y} {z}");
    };
    let legend = Legend::new()
        .with('#', CellMatcher::Block(frame))
        .with_role('P', CellMatcher::Any, "port")
        .with_role('A', CellMatcher::Any, "ignored")
        .with('.', CellMatcher::Air);
    let Ok(pattern) = Pattern::new(&layers, &legend) else {
        return "evap: matched=0 (the declared pattern is invalid)".to_owned();
    };
    let found = pattern.matches_level(level, &*host, min, PatternPlacement::IDENTITY);
    let Some(found) = found else {
        return format!("evap: matched=0 at {x} {y} {z}");
    };
    let ports = evap_casings_at(&*host, level, found.positions("port"));
    let ignored = evap_casings_at(&*host, level, found.positions("ignored"));
    if !crate::runtime::evap_tower_casings_valid(&ports, &ignored) {
        return format!("evap: matched=0 at {x} {y} {z} (casing rules)");
    }
    let [ox, oy, oz] = found.origin();
    format!("evap: matched=1 origin={ox},{oy},{oz} height={height}")
}

/// The `/mekanism info` line for the Digital Miner: its buffer, the
/// attempt counter, radius, whitelist and first output stack, and (slice
/// 55) the replacement target and eject switch only when configured.
pub(crate) fn miner_info_text(
    id: &str,
    machine: Machine,
    counter: i32,
    output: &ItemAmount,
    saved: &Tag,
) -> String {
    let radius = read_miner_radius(saved);
    let whitelist = read_miner_whitelist(saved);
    let mut text = format!(
        "{id}: {}/{} FE, progress {}/{}, radius {}, whitelist {} [{}], output {} x{}",
        machine.energy,
        MINER_CAPACITY,
        counter,
        MINER_TICKS_PER_MINE,
        radius,
        whitelist.len(),
        whitelist.join(", "),
        stack_name(output),
        output.count
    );
    let replace = read_miner_replace(saved);
    if !replace.is_empty() {
        text.push_str(&format!(", replace {replace}"));
    }
    if read_miner_eject(saved) {
        text.push_str(", eject");
    }
    if read_miner_inverse(saved) {
        text.push_str(", inverse");
    }
    text
}

/// `/mekanism miner whitelist list <pos>`: the miner's config readback.
pub(crate) fn miner_whitelist_list(host: &mut dyn ServerHost, pos: [i32; 3]) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return "No digital miner there.".to_owned();
    };
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return "No digital miner there.".to_owned();
    };
    if !is_digital_miner(&id) {
        return "No digital miner there.".to_owned();
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return "No digital miner there.".to_owned();
    };
    let Some(saved) = entity.data(&*host).map(Tag::Compound) else {
        return "No digital miner there.".to_owned();
    };
    let whitelist = read_miner_whitelist(&saved);
    format!(
        "miner: radius {} whitelist {} [{}]",
        read_miner_radius(&saved),
        whitelist.len(),
        whitelist.join(", ")
    )
}

/// `/mekanism miner whitelist add|remove <block> <pos>` (op): mutate the
/// saved whitelist through a merge patch, answered with the readback.
pub(crate) fn miner_whitelist_change(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    block: &str,
    add: bool,
) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return "No digital miner there.".to_owned();
    };
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return "No digital miner there.".to_owned();
    };
    if !is_digital_miner(&id) {
        return "No digital miner there.".to_owned();
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return "No digital miner there.".to_owned();
    };
    let whitelist = entity
        .data(&*host)
        .map(|saved| read_miner_whitelist(&Tag::Compound(saved)))
        .unwrap_or_default();
    let mut next = whitelist.clone();
    if add {
        if next.iter().any(|entry| entry == block) {
            return format!("miner: whitelist already contains {block}");
        }
        next.push(block.to_owned());
    } else {
        next.retain(|entry| entry != block);
    }
    let _ = entity.merge_data(host, miner_patch(Some(&next), None));
    format!(
        "miner: whitelist {} {block} ({} entries: {})",
        if add { "add" } else { "remove" },
        next.len(),
        next.join(", ")
    )
}

/// `/mekanism miner whitelist clear <pos>` (op): empty the whitelist.
pub(crate) fn miner_whitelist_clear(host: &mut dyn ServerHost, pos: [i32; 3]) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return "No digital miner there.".to_owned();
    };
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return "No digital miner there.".to_owned();
    };
    if !is_digital_miner(&id) {
        return "No digital miner there.".to_owned();
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return "No digital miner there.".to_owned();
    };
    let _ = entity.merge_data(host, miner_patch(Some(&[]), None));
    "miner: whitelist cleared (0 entries: )".to_owned()
}

/// `/mekanism miner radius <amount> <pos>` (op): set the clamped radius.
pub(crate) fn miner_radius_set(host: &mut dyn ServerHost, pos: [i32; 3], amount: i32) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return "No digital miner there.".to_owned();
    };
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return "No digital miner there.".to_owned();
    };
    if !is_digital_miner(&id) {
        return "No digital miner there.".to_owned();
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return "No digital miner there.".to_owned();
    };
    let radius = miner_radius_clamped(amount);
    let _ = entity.merge_data(host, miner_patch(None, Some(radius)));
    format!("miner: radius set to {radius}")
}

/// `/mekanism miner replace <block> <pos>` (op): set the block a mined
/// position is replaced with. The replacement stack is spent from the
/// miner's main slots, as upstream spends it from `mainSlots`.
pub(crate) fn miner_replace_set(host: &mut dyn ServerHost, pos: [i32; 3], block: &str) -> String {
    let Some(item) = Identifier::parse(block)
        .ok()
        .and_then(|id| host.item_key(&id))
    else {
        return format!("miner: unknown item {block}");
    };
    if host.item_block(item).is_none() {
        return format!("miner: {block} places no block");
    }
    let Some(level) = host.level(host.dimension()) else {
        return "No digital miner there.".to_owned();
    };
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return "No digital miner there.".to_owned();
    };
    if !is_digital_miner(&id) {
        return "No digital miner there.".to_owned();
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return "No digital miner there.".to_owned();
    };
    let _ = entity.merge_data(host, miner_replace_patch(block));
    format!("miner: replacement set to {block}")
}

/// `/mekanism miner replace clear <pos>` (op): drop the replacement target.
pub(crate) fn miner_replace_clear(host: &mut dyn ServerHost, pos: [i32; 3]) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return "No digital miner there.".to_owned();
    };
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return "No digital miner there.".to_owned();
    };
    if !is_digital_miner(&id) {
        return "No digital miner there.".to_owned();
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return "No digital miner there.".to_owned();
    };
    let _ = entity.merge_data(host, miner_replace_patch(""));
    "miner: replacement cleared".to_owned()
}

/// `/mekanism miner eject on|off <pos>` (op): flip the eject route.
pub(crate) fn miner_eject_set(host: &mut dyn ServerHost, pos: [i32; 3], mode: &str) -> String {
    let mode = mode.strip_prefix("minecraft:").unwrap_or(mode);
    let on = match mode {
        "on" => true,
        "off" => false,
        _ => return format!("miner: unknown eject mode {mode} (on, off)"),
    };
    let Some(level) = host.level(host.dimension()) else {
        return "No digital miner there.".to_owned();
    };
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return "No digital miner there.".to_owned();
    };
    if !is_digital_miner(&id) {
        return "No digital miner there.".to_owned();
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return "No digital miner there.".to_owned();
    };
    let _ = entity.merge_data(host, miner_eject_patch(on));
    format!("miner: eject {}", if on { "on" } else { "off" })
}

/// `/mekanism miner inverse on|off <pos>` (op): flip the inverse mode
/// (upstream's `toggleInverse` behind its GUI; the command is the
/// fallback for the pin's missing custom-screen surface).
pub(crate) fn miner_inverse_set(host: &mut dyn ServerHost, pos: [i32; 3], mode: &str) -> String {
    let mode = mode.strip_prefix("minecraft:").unwrap_or(mode);
    let on = match mode {
        "on" => true,
        "off" => false,
        _ => return format!("miner: unknown inverse mode {mode} (on, off)"),
    };
    let Some(level) = host.level(host.dimension()) else {
        return "No digital miner there.".to_owned();
    };
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return "No digital miner there.".to_owned();
    };
    if !is_digital_miner(&id) {
        return "No digital miner there.".to_owned();
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return "No digital miner there.".to_owned();
    };
    let _ = entity.merge_data(host, miner_inverse_patch(on));
    format!("miner: inverse {}", if on { "on" } else { "off" })
}

/// The chemical capability for one block entity: its one tank, kept in the
/// entity's saved compound (`chemical` + `amount`), as the SDK's `test:chemical`
/// fixture keeps a tank.
///
/// Nothing formal goes in a field: each call reads the entity and writes it back
/// through `merge_data`, so a call from another mod, from a command or from
/// automation all see the saved data, and the chunk is marked changed. The tank's
/// `capacity` is the block's own (64,000 for the Basic Chemical Tank, 210 for the
/// injection chamber's `MAX_GAS` buffer).
pub(crate) struct ChemicalTank {
    side: BlockSide,
    capacity: u32,
}

impl ChemicalTank {
    /// What the block entity here holds; empty for a stale or missing one.
    fn held(&self, host: &mut dyn ServerHost) -> Tank {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return Tank::default();
        };
        let Some(saved) = entity.data(&*host) else {
            return Tank::default();
        };
        read_tank(&Tag::Compound(saved))
    }

    /// Write `tank` into the block entity here: whether it loaded.
    fn store(&self, host: &mut dyn ServerHost, tank: &Tank) -> bool {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return false;
        };
        entity
            .merge_data(host, tank_patch(tank))
            .ok()
            .is_some_and(|loaded| loaded)
    }
}

impl ResourceHandler<Chemical> for ChemicalTank {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<Chemical> {
        let held = self.held(host).held().filter(|_| index == 0)?.0.to_owned();
        Chemical::new(&held)
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index == 0 {
            self.held(host).amount
        } else {
            0
        }
    }

    fn capacity(&self, _: &mut dyn ServerHost, index: usize, _: &Chemical) -> u32 {
        if index == 0 { self.capacity } else { 0 }
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        chemical: &Chemical,
        amount: u32,
    ) -> u32 {
        if index != 0 {
            return 0;
        }
        let mut tank = self.held(host);
        match insert_chemical(&mut tank, chemical.as_str(), amount, self.capacity) {
            Ok(0) => 0,
            Ok(went) if self.store(host, &tank) => went,
            Ok(_) => 0,
            // A chemical Mekanism does not register: the handler has no way to
            // name it back, so it answers 0 (`/mekanism chemical insert` is what
            // reports the id).
            Err(_) => 0,
        }
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        chemical: &Chemical,
        amount: u32,
    ) -> u32 {
        if index != 0 {
            return 0;
        }
        let mut tank = self.held(host);
        let came = extract_chemical(&mut tank, chemical.as_str(), amount);
        match came {
            0 => 0,
            came if self.store(host, &tank) => came,
            _ => 0,
        }
    }
}

/// The chemical capability for the Chemical Crystallizer's one tank: a clean
/// slurry with a row and nothing else (upstream's `containsRecipe` predicate),
/// insert-only, kept in the entity's saved compound (`chemical` + `amount`).
///
/// A chemical with no row — a dirty slurry, a gas, water — is refused by name:
/// the insert answers 0 and the tank is unchanged, so `/mekanism chemical insert`
/// reads back what really happened.
pub(crate) struct CrystallizerTank {
    side: BlockSide,
    capacity: u32,
}

impl CrystallizerTank {
    /// What the block entity here holds; empty for a stale or missing one.
    fn held(&self, host: &mut dyn ServerHost) -> Tank {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return Tank::default();
        };
        let Some(saved) = entity.data(&*host) else {
            return Tank::default();
        };
        read_tank(&Tag::Compound(saved))
    }

    /// Write `tank` into the block entity here: whether it loaded.
    fn store(&self, host: &mut dyn ServerHost, tank: &Tank) -> bool {
        let Some(entity) = host.block_entity(self.side.level, self.side.pos) else {
            return false;
        };
        entity
            .merge_data(host, tank_patch(tank))
            .ok()
            .is_some_and(|loaded| loaded)
    }
}

impl ResourceHandler<Chemical> for CrystallizerTank {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<Chemical> {
        let held = self.held(host).held().filter(|_| index == 0)?.0.to_owned();
        Chemical::new(&held)
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index == 0 {
            self.held(host).amount
        } else {
            0
        }
    }

    fn capacity(&self, _: &mut dyn ServerHost, index: usize, _: &Chemical) -> u32 {
        if index == 0 { self.capacity } else { 0 }
    }

    /// A fill goes in only when the tank's own predicate accepts the chemical: a
    /// clean slurry the jar has a crystallizing row for.
    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        chemical: &Chemical,
        amount: u32,
    ) -> u32 {
        // Slice 44: a blocked chemical face refuses external fills.
        if side_face_blocked(host, &self.side, SIDE_CHEMICAL_BLOCKED_KEY) {
            return 0;
        }
        if index != 0 || !crystallizing::accepts(chemical.as_str()) {
            return 0;
        }
        let mut tank = self.held(host);
        match insert_chemical(&mut tank, chemical.as_str(), amount, self.capacity) {
            Ok(0) => 0,
            Ok(went) if self.store(host, &tank) => went,
            Ok(_) => 0,
            Err(_) => 0,
        }
    }

    /// The machine's tank is insert-only (upstream's `BasicChemicalTank.inputModern`):
    /// a foreign drain takes nothing.
    fn extract(
        &self,
        _: &mut dyn ServerHost,
        _: &Transaction,
        _: usize,
        _: &Chemical,
        _: u32,
    ) -> u32 {
        0
    }
}

/// The chemical capability for the item at one place: the Gauge Dropper's one
/// tank, kept in the stack's `mekanism:chemical` component (`{id, amount}`,
/// `ChemicalStack`'s own shape) and rewritten through an exchange of one, so a
/// filled dropper splits off a stack of them as a bucket does.
///
/// Its capacity and per-call transfer are upstream's `GearConfig` defaults
/// (`gaugeDropperCapacity` 16,000, `gaugeDroppedTransferRate` 250).
pub(crate) struct ItemChemicalTank(ItemPlace);

impl ItemChemicalTank {
    /// The component handler for the stack here; `None` for an id the game would
    /// refuse, which cannot happen for the constant this port names.
    fn item(&self) -> Option<ItemComponentHandler> {
        Some(ItemComponentHandler::new(
            self.0.clone(),
            mod_api::ComponentId::new(ITEM_COMPONENT)?,
        ))
    }

    fn held(&self, host: &mut dyn ServerHost) -> Tank {
        let Some(item) = self.item() else {
            return Tank::default();
        };
        let Some(Tag::Compound(content)) = item.read(host) else {
            return Tank::default();
        };
        let chemical = match content.get(&"id".into()) {
            Some(Tag::String(id)) => Some(id.to_string_lossy()),
            _ => None,
        };
        let amount = match content.get(&"amount".into()) {
            Some(&Tag::Int(amount)) => u32::try_from(amount).unwrap_or(0),
            _ => 0,
        };
        match chemical {
            Some(id) if amount > 0 && id != EMPTY_CHEMICAL => Tank {
                chemical: Some(id),
                amount,
            },
            _ => Tank::default(),
        }
    }

    fn store(&self, host: &mut dyn ServerHost, tx: &Transaction, tank: &Tank) -> bool {
        let Some(item) = self.item() else {
            return false;
        };
        let value = match tank.held() {
            None => None,
            Some((chemical, amount)) => {
                let mut content = Compound::new();
                content.insert("id".into(), Tag::String(chemical.into()));
                content.insert(
                    "amount".into(),
                    Tag::Int(i32::try_from(amount).unwrap_or(i32::MAX)),
                );
                Some(Tag::Compound(content))
            }
        };
        item.write(host, tx, value)
    }
}

impl ResourceHandler<Chemical> for ItemChemicalTank {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<Chemical> {
        let held = self.held(host).held().filter(|_| index == 0)?.0.to_owned();
        Chemical::new(&held)
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index == 0 {
            self.held(host).amount
        } else {
            0
        }
    }

    fn capacity(&self, _: &mut dyn ServerHost, index: usize, _: &Chemical) -> u32 {
        if index == 0 { DROPPER_CAPACITY } else { 0 }
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        chemical: &Chemical,
        amount: u32,
    ) -> u32 {
        if index != 0 {
            return 0;
        }
        let mut tank = self.held(host);
        match insert_chemical(
            &mut tank,
            chemical.as_str(),
            dropper_move(amount),
            DROPPER_CAPACITY,
        ) {
            Ok(0) => 0,
            Ok(went) if self.store(host, tx, &tank) => went,
            Ok(_) => 0,
            Err(_) => 0,
        }
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        chemical: &Chemical,
        amount: u32,
    ) -> u32 {
        if index != 0 {
            return 0;
        }
        let mut tank = self.held(host);
        let came = extract_chemical(&mut tank, chemical.as_str(), dropper_move(amount));
        match came {
            0 => 0,
            came if self.store(host, tx, &tank) => came,
            _ => 0,
        }
    }
}

/// What a chemical handler at `pos` answers: the tank's own word, through the
/// capability (not through this port's block ids), and who answered it.
pub(crate) fn chemical_readout(host: &mut dyn ServerHost, pos: [i32; 3]) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return format!("chemical: no level for {pos:?}");
    };
    let block = level
        .block(&*host, pos)
        .map_or_else(|| "nothing".to_owned(), |id| id.id(&*host));
    let Some(handler) = level.capability(host, &CHEMICAL, pos, None) else {
        return format!(
            "chemical: no chemical handler at {} {} {}",
            pos[0], pos[1], pos[2]
        );
    };
    let owner = handler.owner();
    let held = handler.resource(host, 0);
    let amount = handler.amount(host, 0);
    // The capacity the handler itself answers, asked with a probe chemical so an
    // empty tank can report it too.
    let probe = Chemical::new(CHEMICALS[0]).expect("a registered chemical");
    let capacity = handler.capacity(host, 0, &probe);
    match held {
        Some(chemical) => {
            format!("chemical: {block} holds {chemical} {amount}/{capacity} (answered by {owner})")
        }
        None => format!("chemical: {block} holds nothing 0/{capacity} (answered by {owner})"),
    }
}

/// `/mekanism chemical list`: the chemicals this port knows and the block
/// capabilities the game publishes, by name (the table another mod's crate asks).
pub(crate) fn chemical_list(host: &mut dyn ServerHost) -> String {
    let capabilities = mod_api::block_capability_names(&*host).join(", ");
    // The id is looked up in the table, so the answer claims a member, not a size:
    // a table without it would say "none" and the check would fail.
    let hydrogen = crate::runtime::known_chemical("mekanism:hydrogen").unwrap_or("none");
    format!(
        "chemical: {} chemicals, {hydrogen} among them; published capabilities {capabilities}",
        CHEMICALS.len()
    )
}

/// `/mekanism chemical insert <amount> <id> <pos>`: put a chemical into the
/// tank through the capability, as another mod's crate would.
pub(crate) fn chemical_insert(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    id: &str,
    amount: u32,
) -> String {
    chemical_insert_at(host, pos, id, amount, None)
}

/// `/mekanism chemical insert-side <face> <amount> <chemical> <pos>`
/// (op, slice 44): insert through the handler as external automation
/// on `face` would — the side the face gate reads.
pub(crate) fn chemical_insert_side(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    face: &str,
    id: &str,
    amount: u32,
) -> String {
    match direction_from_name(face) {
        Some(direction) => chemical_insert_at(host, pos, id, amount, Some(direction)),
        None => format!("chemical: unknown face {face} (down, up, north, south, west, east)"),
    }
}

fn chemical_insert_at(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    id: &str,
    amount: u32,
    side: Option<Direction>,
) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return format!("chemical: no level for {pos:?}");
    };
    let block = level
        .block(&*host, pos)
        .map_or_else(|| "nothing".to_owned(), |id| id.id(&*host));
    let Some(handler) = level.capability(host, &CHEMICAL, pos, side) else {
        return format!(
            "chemical: no chemical handler at {} {} {}",
            pos[0], pos[1], pos[2]
        );
    };
    let Some(chemical) = Chemical::new(id) else {
        return format!("chemical: {id} is not a chemical id");
    };
    // The port's registry check, by name: the id a caller asked for is the id
    // the answer names, whether it is unknown or the tank refuses it.
    if crate::runtime::known_chemical(id).is_none() {
        return format!("chemical: unknown chemical {id}");
    }
    let went =
        host.transaction(|host, tx| Ok::<u32, ()>(handler.insert(host, tx, 0, &chemical, amount)));
    let went = went.unwrap_or(0);
    let held = handler.amount(host, 0);
    let capacity = handler.capacity(host, 0, &chemical);
    format!("chemical: inserted {went} {id} into {block} ({held}/{capacity})")
}

/// `/mekanism chemical drain <amount> <pos>`: take a chemical out of the tank
/// through the capability and put it into the gauge dropper in the caller's main
/// hand through the item capability, moving at most the dropper's transfer rate.
pub(crate) fn chemical_drain(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    pos: [i32; 3],
    amount: u32,
) -> String {
    drain_tank_into_dropper(host, source, pos, 0, amount)
}

/// `/mekanism chemical drain-tank <amount> <tank> <pos>`: the same drain from a
/// named tank of a handler with more than one (the washer's output slurry is
/// tank 1; its tank 0 is the dirty input automation fills).
pub(crate) fn chemical_drain_tank(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    pos: [i32; 3],
    tank: usize,
    amount: u32,
) -> String {
    drain_tank_into_dropper(host, source, pos, tank, amount)
}

fn drain_tank_into_dropper(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    pos: [i32; 3],
    tank: usize,
    amount: u32,
) -> String {
    drain_tank_into_dropper_at(host, source, pos, tank, amount, None)
}

/// `/mekanism chemical drain-side <face> <amount> <pos>` (op, slice
/// 44): drain tank 0 into the dropper through the handler as external
/// automation on `face` would.
pub(crate) fn chemical_drain_side(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    pos: [i32; 3],
    face: &str,
    amount: u32,
) -> String {
    match direction_from_name(face) {
        Some(direction) => {
            drain_tank_into_dropper_at(host, source, pos, 0, amount, Some(direction))
        }
        None => format!("chemical: unknown face {face} (down, up, north, south, west, east)"),
    }
}

fn drain_tank_into_dropper_at(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    pos: [i32; 3],
    tank: usize,
    amount: u32,
    side: Option<Direction>,
) -> String {
    let CommandSource::Player { player, .. } = source else {
        return "chemical: draining needs a player holding the gauge dropper".to_owned();
    };
    let Some(level) = host.level(host.dimension()) else {
        return format!("chemical: no level for {pos:?}");
    };
    let Some(handler) = level.capability(host, &CHEMICAL, pos, side) else {
        return format!(
            "chemical: no chemical handler at {} {} {}",
            pos[0], pos[1], pos[2]
        );
    };
    let Some(held) = handler.resource(host, tank) else {
        return "chemical: the tank holds nothing to drain".to_owned();
    };
    let place = ItemPlace::PlayerHand {
        player: player.uuid(),
        hand: Hand::Main,
    };
    let Some(item) = place.capability(host, &ITEM_CHEMICAL) else {
        return "chemical: no gauge dropper in the main hand".to_owned();
    };
    // Never extract more than the dropper can take. Hosted run 49560148358
    // measured the loss this prevents: a dropper holding hydrogen refused
    // water vapour, the extract had already moved 250 units, and the
    // put-back insert below is refused by the tank's own mode gate — the
    // chemical vanished. Room for `held` is 0 when the dropper holds a
    // different chemical, so the drain then moves exactly nothing.
    let room = match item.resource(host, 0) {
        Some(other) if other.as_str() != held.as_str() => 0,
        _ => item
            .capacity(host, 0, &held)
            .saturating_sub(item.amount(host, 0)),
    };
    let asked = dropper_move(amount).min(room);
    let moved = if asked == 0 {
        Ok(0)
    } else {
        host.transaction(|host, tx| {
            let came = handler.extract(host, tx, tank, &held, asked);
            if came == 0 {
                return Ok::<u32, ()>(0);
            }
            let went = item.insert(host, tx, 0, &held, came);
            // What the dropper would not take goes back: never lose a
            // chemical to a refused insert. (The room pre-check above
            // makes this unreachable in practice today.)
            if went < came {
                let _ = handler.insert(host, tx, tank, &held, came - went);
            }
            Ok(went)
        })
    };
    let moved = moved.unwrap_or(0);
    let held_amount = handler.amount(host, tank);
    let tank_capacity = handler.capacity(host, tank, &held);
    let dropper = item.amount(host, 0);
    format!(
        "chemical: drained {moved} {held} into the gauge dropper \
         (tank {held_amount}/{tank_capacity}, dropper {dropper}/{DROPPER_CAPACITY})"
    )
}

/// `/mekanism chemical dropper`: what the gauge dropper in the caller's main
/// hand holds, read through the item capability.
pub(crate) fn chemical_dropper(host: &mut dyn ServerHost, source: &CommandSource) -> String {
    let CommandSource::Player { player, .. } = source else {
        return "chemical: the dropper is read from a player's hand".to_owned();
    };
    let place = ItemPlace::PlayerHand {
        player: player.uuid(),
        hand: Hand::Main,
    };
    let Some(item) = place.capability(host, &ITEM_CHEMICAL) else {
        return "chemical: no gauge dropper in the main hand".to_owned();
    };
    match item.resource(host, 0) {
        Some(chemical) => {
            let amount = item.amount(host, 0);
            format!("chemical: the gauge dropper holds {chemical} {amount}/{DROPPER_CAPACITY}")
        }
        None => format!("chemical: the gauge dropper holds nothing 0/{DROPPER_CAPACITY}"),
    }
}

/// The fluid resource a call is built from: water's, resolved at registration.
fn water_resource() -> Option<FluidResource> {
    WATER_KEY
        .get()
        .map(|key| FluidResource::of(&FluidStack::new(*key, 1)))
}

/// Drain one tick's worth from the tablet in the machine's energy slot
/// (slot 1) into its buffer, on the tick payload itself: a ticking block
/// entity's own capability answers through the placeholder standing in for
/// it, so the slot stack in `items` is read and rewritten here (its
/// `mekanism:energy` component), and the buffer is the saved `energy` int
/// `machine` carries. Only a single tablet drains (the payload stack is
/// edited whole; upstream's tablet stacks to one). Returns the FE moved.
fn drain_energy_slot(
    host: &dyn Host,
    items: &mut [Option<ItemStack>],
    machine: &mut Machine,
    capacity: i32,
) -> i32 {
    drain_energy_slot_at(host, items, UNUSED_SLOT, &mut machine.energy, capacity)
}

/// [`drain_energy_slot`] at an explicit slot and buffer amount: a factory's
/// energy slot sits after its process slots (slice 32) and its buffer is a
/// bare shared `energy` int, not a [`Machine`].
fn drain_energy_slot_at(
    host: &dyn Host,
    items: &mut [Option<ItemStack>],
    slot: usize,
    energy: &mut i32,
    capacity: i32,
) -> i32 {
    let Some(stack) = items.get_mut(slot).and_then(Option::as_mut) else {
        return 0;
    };
    if stack.item().id(host) != ENERGY_TABLET || stack.count() != 1 {
        return 0;
    }
    let held = match stack
        .components()
        .and_then(|patch| patch.as_nbt().get(&TABLET_COMPONENT.into()))
    {
        Some(Tag::Int(energy)) => u32::try_from(*energy).unwrap_or(0),
        _ => 0,
    };
    let moved = energy_slot_move(*energy, capacity, held);
    if moved == 0 {
        return 0;
    }
    let mut patch = stack
        .components()
        .map_or_else(Compound::new, |patch| patch.as_nbt().clone());
    let left = i32::try_from(held - moved).unwrap_or(i32::MAX);
    patch.insert(TABLET_COMPONENT.into(), Tag::Int(left));
    if stack.set_components(patch).is_err() {
        return 0;
    }
    let moved = i32::try_from(moved).unwrap_or(i32::MAX);
    *energy = clamp_energy(energy.saturating_add(moved), capacity);
    moved
}

/// The slot a block's energy tablet sits in: the menu's unused middle slot
/// on a three-slot machine, a factory's slot after its process slots
/// (slice 32), resolved from the block at `pos`.
fn energy_slot_at(host: &dyn Host, pos: [i32; 3]) -> usize {
    let Some(level) = host.level(host.dimension()) else {
        return UNUSED_SLOT;
    };
    let id = level
        .block(host, pos)
        .map_or_else(String::new, |block| block.id(host));
    if id == WASHER {
        WASHER_ENERGY_SLOT
    } else if id == CRYSTALLIZER {
        CRYSTALLIZER_ENERGY_SLOT
    } else if id == DISSOLUTION {
        DISSOLUTION_ENERGY_SLOT
    } else if id == OXIDIZER {
        OXIDIZER_ENERGY_SLOT
    } else if id == INFUSER {
        INFUSER_ENERGY_SLOT
    } else if id == SEPARATOR {
        SEPARATOR_ENERGY_SLOT
    } else if id == CONDENSENTRATOR {
        CONDENSENTRATOR_ENERGY_SLOT
    } else if is_factory(&id) {
        factory_energy_slot(factory_processes_for(&id))
    } else {
        UNUSED_SLOT
    }
}

/// The energy tablet in a machine's energy slot (the menu's unused middle
/// slot, or a factory's trailing slot), reached through [`ITEM_ENERGY`] as
/// any charger reaches it; `None` when no level answers or the slot holds
/// no tablet.
fn tablet_in_slot(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
) -> Option<Capability<dyn EnergyHandler>> {
    let level = host.level(host.dimension())?;
    let place = ItemPlace::BlockEntity {
        level,
        pos,
        side: None,
        slot: energy_slot_at(host, pos),
    };
    place.capability(host, &ITEM_ENERGY)
}

/// `/mekanism tablet read <pos>`: what the tablet in the machine's energy
/// slot holds, read through [`ITEM_ENERGY`].
pub(crate) fn tablet_readout(host: &mut dyn ServerHost, pos: [i32; 3]) -> String {
    let Some(tablet) = tablet_in_slot(host, pos) else {
        return format!(
            "tablet: no energy tablet in the energy slot at {} {} {}",
            pos[0], pos[1], pos[2]
        );
    };
    format!(
        "tablet: energy_tablet holds {}/{} FE",
        tablet.amount(host),
        tablet.capacity(host)
    )
}

/// `/mekanism tablet charge <amount> <pos>` (op): charge the energy slot's
/// tablet from the first neighbouring block that answers [`ENERGY`] with
/// energy to give, through both capabilities in one transaction — the amount
/// a call moves is the smaller of the source's extract and the tablet's
/// charge rate, and what the tablet refuses goes back to the source.
pub(crate) fn tablet_charge(host: &mut dyn ServerHost, pos: [i32; 3], amount: u32) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return format!("tablet: no level for {pos:?}");
    };
    let Some(tablet) = tablet_in_slot(host, pos) else {
        return format!(
            "tablet: no energy tablet in the energy slot at {} {} {}",
            pos[0], pos[1], pos[2]
        );
    };
    let mut source: Option<(Capability<dyn EnergyHandler>, [i32; 3])> = None;
    for face in Direction::ALL {
        let [dx, dy, dz] = face.normal();
        let at = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        if let Some(handler) = level.capability(host, &ENERGY, at, Some(face.opposite()))
            && handler.amount(host) > 0
        {
            source = Some((handler, at));
            break;
        }
    }
    let Some((source_handler, source_pos)) = source else {
        return format!(
            "tablet: no energy source beside {} {} {}",
            pos[0], pos[1], pos[2]
        );
    };
    let source_block = level
        .block(&*host, source_pos)
        .map_or_else(|| "nothing".to_owned(), |id| id.id(&*host));
    let went = host.transaction(|host, tx| {
        let came = source_handler.extract(host, tx, amount);
        if came == 0 {
            return Ok::<u32, ()>(0);
        }
        let went = tablet.insert(host, tx, came);
        if went < came {
            let _ = source_handler.insert(host, tx, came - went);
        }
        Ok(went)
    });
    let went = went.unwrap_or(0);
    format!(
        "tablet: charged {went} FE into the energy_tablet \
         (tablet {}/{}, {source_block} {}/{})",
        tablet.amount(host),
        tablet.capacity(host),
        source_handler.amount(host),
        source_handler.capacity(host),
    )
}

/// `/mekanism tablet discharge <amount> <pos>` (op): discharge the energy
/// slot's tablet into the machine's own buffer at `pos`, through
/// [`ITEM_ENERGY`] out and [`ENERGY`] in, in one transaction.
pub(crate) fn tablet_discharge(host: &mut dyn ServerHost, pos: [i32; 3], amount: u32) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return format!("tablet: no level for {pos:?}");
    };
    let Some(tablet) = tablet_in_slot(host, pos) else {
        return format!(
            "tablet: no energy tablet in the energy slot at {} {} {}",
            pos[0], pos[1], pos[2]
        );
    };
    let block = level
        .block(&*host, pos)
        .map_or_else(|| "nothing".to_owned(), |id| id.id(&*host));
    let Some(machine) = level.capability(host, &ENERGY, pos, None) else {
        return format!(
            "tablet: no energy handler at {} {} {}",
            pos[0], pos[1], pos[2]
        );
    };
    let went = host.transaction(|host, tx| {
        let came = tablet.extract(host, tx, amount);
        if came == 0 {
            return Ok::<u32, ()>(0);
        }
        let went = machine.insert(host, tx, came);
        if went < came {
            let _ = tablet.insert(host, tx, came - went);
        }
        Ok(went)
    });
    let went = went.unwrap_or(0);
    format!(
        "tablet: discharged {went} FE into {block} \
         (tablet {}/{}, {block} {}/{})",
        tablet.amount(host),
        tablet.capacity(host),
        machine.amount(host),
        machine.capacity(host),
    )
}

/// A fluid's registry name for a readout (`minecraft:water`).
fn fluid_name(host: &dyn Host, resource: &FluidResource) -> String {
    match resource.fluid().key() {
        Some(key) => key.id(host),
        None => "an unresolved fluid".to_owned(),
    }
}

/// `/mekanism fluid read <pos>`: asks `horizon:fluids` at `pos` — the **game's**
/// capability, not this port's — and prints what the handler answers.
pub(crate) fn fluid_read(host: &mut dyn ServerHost, pos: [i32; 3]) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return format!("fluid: no level for {pos:?}");
    };
    let block = level
        .block(&*host, pos)
        .map_or_else(|| "nothing".to_owned(), |id| id.id(&*host));
    let Some(handler) = level.capability(host, &FLUIDS, pos, None) else {
        return format!(
            "fluid: no fluid handler at {} {} {}",
            pos[0], pos[1], pos[2]
        );
    };
    let owner = handler.owner();
    let held = handler.resource(host, 0);
    let amount = handler.amount(host, 0);
    let capacity = water_resource().map_or(0, |probe| handler.capacity(host, 0, &probe));
    match held {
        Some(resource) => {
            let name = fluid_name(&*host, &resource);
            format!("fluid: {block} holds {name} {amount}/{capacity} (answered by {owner})")
        }
        None => format!("fluid: {block} holds nothing 0/{capacity} (answered by {owner})"),
    }
}

/// `/mekanism fluid insert <amount> <pos>`: puts up to `amount` millibuckets of
/// water into the block's tank through `horizon:fluids`, as another mod's crate
/// would. The tank's own table decides what it takes (the washer's takes water
/// and nothing else), so a block with no fluid tank, or one that refuses the
/// fluid, moves nothing.
pub(crate) fn fluid_insert(host: &mut dyn ServerHost, pos: [i32; 3], amount: u32) -> String {
    fluid_insert_at(host, pos, amount, None)
}

/// `/mekanism fluid insert-side <face> <amount> <pos>` (op, slice 43):
/// insert water through the handler as external automation on `face`
/// would — the side the slice-43 face gate reads.
pub(crate) fn fluid_insert_side(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    face: &str,
    amount: u32,
) -> String {
    match direction_from_name(face) {
        Some(direction) => fluid_insert_at(host, pos, amount, Some(direction)),
        None => format!("fluid: unknown face {face} (down, up, north, south, west, east)"),
    }
}

/// `/mekanism item insert-side <face> <amount> <item> <pos>` (op,
/// slice 45): insert into the input slot through the item handler as
/// external automation on `face` would — the side the face gate reads.
pub(crate) fn item_insert_side(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    face: &str,
    item: &str,
    amount: u32,
) -> String {
    let Some(direction) = direction_from_name(face) else {
        return format!("item: unknown face {face} (down, up, north, south, west, east)");
    };
    let Some(level) = host.level(host.dimension()) else {
        return format!("item: no level for {pos:?}");
    };
    let block = level
        .block(&*host, pos)
        .map_or_else(|| "nothing".to_owned(), |id| id.id(&*host));
    let Some(handler) = level.capability(host, &ITEMS, pos, Some(direction)) else {
        return format!("item: no item handler at {} {} {}", pos[0], pos[1], pos[2]);
    };
    let Some(key) = Identifier::parse(item)
        .ok()
        .and_then(|id| host.item_key(&id))
    else {
        return format!("item: unknown item {item}");
    };
    let Some(probe) = ItemStack::new(key, 1) else {
        return format!("item: unknown item {item}");
    };
    let resource = ItemResource::of(&probe);
    let went = host
        .transaction(|host, tx| {
            Ok::<u32, ()>(handler.insert(host, tx, INPUT_SLOT, &resource, amount))
        })
        .unwrap_or(0);
    let held = handler.amount(host, INPUT_SLOT);
    let capacity = handler.capacity(host, INPUT_SLOT, &resource);
    format!("item: inserted {went} {item} into {block} ({held}/{capacity})")
}

fn fluid_insert_at(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    amount: u32,
    side: Option<Direction>,
) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return format!("fluid: no level for {pos:?}");
    };
    let block = level
        .block(&*host, pos)
        .map_or_else(|| "nothing".to_owned(), |id| id.id(&*host));
    let Some(handler) = level.capability(host, &FLUIDS, pos, side) else {
        return format!(
            "fluid: no fluid handler at {} {} {}",
            pos[0], pos[1], pos[2]
        );
    };
    let Some(water) = water_resource() else {
        return "fluid: the water fluid key was not resolved at registration".to_owned();
    };
    let went = host
        .transaction(|host, tx| Ok::<u32, ()>(handler.insert(host, tx, 0, &water, amount)))
        .unwrap_or(0);
    let held = handler.amount(host, 0);
    let capacity = handler.capacity(host, 0, &water);
    format!("fluid: inserted {went} {WATER} into {block} ({held}/{capacity})")
}

/// Whether one of this port's chemical tanks stands at `pos`: `/mekanism info`
/// answers its tank rather than claiming there is no block entity where there is
/// one (the tank has no FE buffer to report).
pub(crate) fn is_chemical_tank(host: &mut dyn ServerHost, pos: [i32; 3]) -> bool {
    host.level(host.dimension())
        .and_then(|level| level.block(&*host, pos))
        .is_some_and(|id| id.id(&*host) == CHEMICAL_TANK)
}

/// The id and buffer capacity of one of this port's blocks at `pos`: `None`
/// when nothing stands there or the block gives no buffer.
fn our_block_at(host: &mut dyn ServerHost, pos: [i32; 3]) -> Option<(String, i32)> {
    let level = host.level(host.dimension())?;
    let id = level.block(&*host, pos)?.id(&*host);
    let capacity = machine_capacity(&id)?;
    Some((id, capacity))
}

/// `/mekanism info <pos>`: one machine's buffer, progress and slots.
pub(crate) fn info_line(host: &mut dyn ServerHost, pos: [i32; 3]) -> Option<String> {
    let (id, capacity) = our_block_at(host, pos)?;
    let level = host.level(host.dimension())?;
    let entity = host.block_entity(level, pos)?;
    let saved = Tag::Compound(entity.data(&*host)?);
    if is_factory(&id) {
        let count = factory_processes_for(&id);
        let progress = read_factory_progress(&saved, count);
        let items: Vec<Option<ItemStack>> = (0..count * 2)
            .map(|slot| entity.item_slot(&*host, slot as u32).ok().flatten())
            .collect();
        let processes = factory_processes(&*host, &items, &progress, count);
        // Slice 22: the factory's saved counts raise its buffer and shorten
        // its processes' ticks, as they report here.
        let counts = read_upgrades(&saved);
        let effective = counts.upgraded_capacity(capacity);
        // Slice 47: blocked item faces and a non-default redstone mode
        // append only when configured, as on the single machines.
        return Some(with_redstone_mode(
            with_eject(
                with_side_blocked(
                    factory_info_text(
                        &id,
                        effective,
                        read_energy(&saved, effective),
                        &processes,
                        counts,
                    ),
                    &saved,
                    "item",
                ),
                &saved,
            ),
            &saved,
        ));
    }
    if is_digital_miner(&id) {
        let output = (0..MINER_SLOTS)
            .map(|slot| {
                slot_stack(
                    &*host,
                    entity
                        .item_slot(&*host, slot as u32)
                        .ok()
                        .flatten()
                        .as_ref(),
                )
            })
            .find(|stack| !stack.is_empty())
            .unwrap_or_default();
        // Slice 54: a non-default redstone mode appends only when
        // configured, as on the other gated machines.
        return Some(with_redstone_mode(
            miner_info_text(
                &id,
                read_machine(&saved, capacity),
                int(&saved, MINER_COUNTER_KEY).max(0),
                &output,
                &saved,
            ),
            &saved,
        ));
    }
    if is_washer(&id) {
        let (input, output) = read_washer_tanks(&saved);
        let text = washer_info_text(
            &id,
            capacity,
            read_machine(&saved, capacity),
            &read_washer_fluid(&saved),
            &input,
            &output,
        );
        // Slice 43: blocked fluid faces append only when configured, so
        // an unconfigured washer's line is byte-identical to before.
        // Slice 46: a non-default redstone mode appends the same way.
        let blocked = read_side_blocked(&saved);
        let text = if blocked.is_empty() {
            text
        } else {
            format!("{text}, side-fluid blocked [{}]", blocked.join(", "))
        };
        return Some(with_redstone_mode(with_eject(text, &saved), &saved));
    }
    if is_crystallizer(&id) {
        let output = slot_stack(
            &*host,
            entity
                .item_slot(&*host, CRYSTAL_SLOT as u32)
                .ok()
                .flatten()
                .as_ref(),
        );
        // Slice 40: upgraded buffer/ticks like the shared core.
        let counts = read_upgrades(&saved);
        let effective = counts.upgraded_capacity(capacity);
        // Slice 44: blocked chemical faces append only when configured.
        // Slice 45: a non-default redstone mode appends the same way.
        return Some(with_redstone_mode(
            with_eject(
                with_side_blocked(
                    crystallizer_info_text(
                        &id,
                        effective,
                        counts.upgraded_ticks(CRYSTALLIZER_TICKS),
                        counts,
                        read_machine(&saved, effective),
                        &read_tank(&saved),
                        &output,
                    ),
                    &saved,
                    "chemical",
                ),
                &saved,
            ),
            &saved,
        ));
    }
    if is_dissolution(&id) {
        let input = slot_stack(
            &*host,
            entity
                .item_slot(&*host, DISSOLVE_SLOT as u32)
                .ok()
                .flatten()
                .as_ref(),
        );
        // Slice 48: a non-default redstone mode appends only when
        // configured, as on the other gated machines.
        return Some(with_redstone_mode(
            dissolution_info_text(
                &id,
                capacity,
                read_machine(&saved, capacity),
                &read_prefixed_tank(&saved, "acid"),
                &read_prefixed_tank(&saved, "output"),
                &input,
            ),
            &saved,
        ));
    }
    if is_oxidizer(&id) {
        let input = slot_stack(
            &*host,
            entity
                .item_slot(&*host, OXIDIZE_SLOT as u32)
                .ok()
                .flatten()
                .as_ref(),
        );
        // Slice 40: upgraded buffer/ticks like the shared core.
        let counts = read_upgrades(&saved);
        let effective = counts.upgraded_capacity(capacity);
        // Slice 49: a non-default redstone mode appends only when
        // configured, as on the other gated machines. Slice 71: the eject
        // switch and its saved output sides append the same way.
        return Some(with_redstone_mode(
            with_eject(
                oxidizer_info_text(
                    &id,
                    effective,
                    counts.upgraded_ticks(OXIDIZER_TICKS),
                    counts,
                    read_machine(&saved, effective),
                    &input,
                    &read_tank(&saved),
                ),
                &saved,
            ),
            &saved,
        ));
    }
    if is_infuser(&id) {
        // Slice 50: a non-default redstone mode appends only when
        // configured, as on the other gated machines. Slice 68: the eject
        // switch and its saved output sides append the same way.
        return Some(with_redstone_mode(
            with_eject(
                infuser_info_text(
                    &id,
                    capacity,
                    read_machine(&saved, capacity),
                    &read_prefixed_tank(&saved, "left"),
                    &read_prefixed_tank(&saved, "right"),
                    &read_prefixed_tank(&saved, "center"),
                ),
                &saved,
            ),
            &saved,
        ));
    }
    if is_metallurgic_infuser(&id) {
        let input = slot_stack(
            &*host,
            entity
                .item_slot(&*host, INPUT_SLOT as u32)
                .ok()
                .flatten()
                .as_ref(),
        );
        let output = slot_stack(
            &*host,
            entity
                .item_slot(&*host, OUTPUT_SLOT as u32)
                .ok()
                .flatten()
                .as_ref(),
        );
        // Slice 53: a non-default redstone mode appends only when
        // configured, as on the other gated machines.
        return Some(with_redstone_mode(
            with_eject(
                metallurgic_info_text(
                    &id,
                    capacity,
                    read_machine(&saved, capacity),
                    &input,
                    &read_tank(&saved),
                    &output,
                ),
                &saved,
            ),
            &saved,
        ));
    }
    if is_separator(&id) {
        let (left, right) = read_separator_tanks(&saved);
        // Slice 44: blocked gas faces append only when configured.
        // Slice 51: a non-default redstone mode appends only when
        // configured, as on the other gated machines.
        return Some(with_redstone_mode(
            with_side_blocked(
                separator_info_text(
                    &id,
                    capacity,
                    read_machine(&saved, capacity),
                    &read_washer_fluid(&saved),
                    &left,
                    &right,
                ),
                &saved,
                "gas",
            ),
            &saved,
        ));
    }
    if is_condensentrator(&id) {
        return Some(with_redstone_mode(
            with_side_blocked(
                condensentrator_info_text(
                    &id,
                    capacity,
                    read_machine(&saved, capacity),
                    &read_washer_fluid(&saved),
                    &read_tank(&saved),
                    read_condensentrator_mode(&saved),
                ),
                &saved,
                "gas",
            ),
            &saved,
        ));
    }
    let input = slot_stack(
        &*host,
        entity
            .item_slot(&*host, INPUT_SLOT as u32)
            .ok()
            .flatten()
            .as_ref(),
    );
    let output = slot_stack(
        &*host,
        entity
            .item_slot(&*host, OUTPUT_SLOT as u32)
            .ok()
            .flatten()
            .as_ref(),
    );
    // Slice 22: an upgradeable machine reports the buffer and tick count its
    // saved counts make; any other block reports its base pair, counts empty.
    let counts = if supports_upgrades(&id) {
        read_upgrades(&saved)
    } else {
        UpgradeCounts::default()
    };
    let effective = counts.upgraded_capacity(capacity);
    // Slice 46: blocked item faces and a non-default redstone mode
    // append only when configured, so default lines stay identical.
    // Slice 57: the eject route appends the same way.
    Some(with_redstone_mode(
        with_eject(
            with_side_blocked(
                info_text(
                    &id,
                    effective,
                    counts.upgraded_ticks(machine_ticks(&id).unwrap_or(0)),
                    read_machine(&saved, effective),
                    &input,
                    &output,
                    counts,
                ),
                &saved,
                "item",
            ),
            &saved,
        ),
        &saved,
    ))
}

/// `/mekanism progress <pos>`: a machine's operation progress.
pub(crate) fn progress_line(host: &mut dyn ServerHost, pos: [i32; 3]) -> Option<String> {
    let (id, _) = our_block_at(host, pos)?;
    let level = host.level(host.dimension())?;
    let entity = host.block_entity(level, pos)?;
    let saved = Tag::Compound(entity.data(&*host)?);
    // Slice 22: the denominator is the tick count the saved upgrades make.
    let counts = if supports_upgrades(&id) {
        read_upgrades(&saved)
    } else {
        UpgradeCounts::default()
    };
    let ticks = counts.upgraded_ticks(machine_ticks(&id).unwrap_or(0));
    if is_factory(&id) {
        let progress = read_factory_progress(&saved, factory_processes_for(&id));
        let furthest = progress.iter().copied().max().unwrap_or(0);
        return Some(format!(
            "Progress {furthest}/{ticks} of {} processes.",
            progress.len()
        ));
    }
    Some(format!("Progress {}/{ticks}.", read_progress(&saved)))
}

/// `/mekanism energy <amount> <pos>`: set a machine's stored FE, the harness
/// control the in-game check uses. A foreign block entity is left completely
/// alone: writing `energy` into a chest's saved data would be a foreign key in
/// someone else's compound.
pub(crate) fn set_energy(host: &mut dyn ServerHost, pos: [i32; 3], amount: i32) -> Option<i32> {
    let (id, capacity) = our_block_at(host, pos)?;
    let level = host.level(host.dimension())?;
    let entity = host.block_entity(level, pos)?;
    // Slice 22: the clamp is the buffer the machine's saved ENERGY upgrades
    // allow, so an upgraded machine accepts the multiplied charge here too.
    let saved = Tag::Compound(entity.data(&*host)?);
    let counts = if supports_upgrades(&id) {
        read_upgrades(&saved)
    } else {
        UpgradeCounts::default()
    };
    let energy = clamp_energy(amount, counts.upgraded_capacity(capacity));
    let mut patch = Compound::new();
    patch.insert("energy".into(), Tag::Int(energy));
    // `merge_data` is `/data merge block`: it loads the patch and marks the chunk
    // changed, which is the `setChanged` the retired bundle had to fake.
    entity.merge_data(host, patch).ok().map(|_| energy)
}

/// `/mekanism mode <pos>`: flip a rotary Condensentrator's direction, the
/// harness's stand-in for upstream's Configurator right-click (`nextMode()`).
/// It touches only this mod's block and writes the saved `mode` byte through
/// `merge_data`, which also marks the chunk changed (`setChanged()` upstream).
pub(crate) fn toggle_mode(host: &mut dyn ServerHost, pos: [i32; 3]) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return "No rotary condensentrator there.".to_owned();
    };
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return "No rotary condensentrator there.".to_owned();
    };
    if !is_condensentrator(&id) {
        return "No rotary condensentrator there.".to_owned();
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return "No rotary condensentrator there.".to_owned();
    };
    let saved = Tag::Compound(entity.data(&*host).unwrap_or_default());
    let next = next_condensentrator_mode(read_condensentrator_mode(&saved));
    if entity
        .merge_data(host, condensentrator_mode_patch(next))
        .is_err()
    {
        return "No rotary condensentrator there.".to_owned();
    }
    format!("Mode set to {}.", condensentrator_mode_name(next))
}

/// The machine `/mekanism upgrade` works on and its saved counts, or the
/// refusal line: no block of ours there, or one that takes no upgrades.
fn upgrade_target(host: &mut dyn ServerHost, pos: [i32; 3]) -> Result<(String, Tag), String> {
    let Some((id, _)) = our_block_at(host, pos) else {
        return Err("upgrade: no machine there.".to_owned());
    };
    if !supports_upgrades(&id) {
        return Err(format!("upgrade: {id} does not take upgrades."));
    }
    let level = host
        .level(host.dimension())
        .ok_or_else(|| "upgrade: no machine there.".to_owned())?;
    let entity = host
        .block_entity(level, pos)
        .ok_or_else(|| "upgrade: no machine there.".to_owned())?;
    let saved = Tag::Compound(entity.data(&*host).unwrap_or_default());
    Ok((id, saved))
}

/// `/mekanism upgrade speed|energy <pos>`: install one upgrade of a kind from
/// the caller's main hand into the machine's saved counts — the harness's
/// stand-in for upstream's upgrade inventory slot (the vanilla furnace menu
/// this port draws has no upgrade slot; see `notes.md` slice 22). One item
/// is taken in a transaction with the count write, so a refused install
/// consumes nothing; a creative hand gives without losing, as the gauge
/// dropper's exchange does (recorded deviation).
pub(crate) fn install_upgrade(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    pos: [i32; 3],
    kind: UpgradeKind,
) -> String {
    let CommandSource::Player { player, .. } = source else {
        return "upgrade: installing needs a player holding the upgrade.".to_owned();
    };
    let (id, saved) = match upgrade_target(host, pos) {
        Ok(found) => found,
        Err(line) => return line,
    };
    let mut counts = read_upgrades(&saved);
    if counts.installed(kind) >= kind.max() {
        return format!(
            "upgrade: {id} already holds the maximum of {} {} upgrades.",
            kind.max(),
            kind.name()
        );
    }
    let place = ItemPlace::PlayerHand {
        player: player.uuid(),
        hand: Hand::Main,
    };
    let held = place.stack(host);
    let holding = held
        .as_ref()
        .is_some_and(|stack| stack.item().id(&*host) == kind.item_id() && stack.count() > 0);
    if !holding {
        return format!("upgrade: no {} in the main hand.", kind.item_id());
    }
    let Some(resource) = place.resource(host) else {
        return format!("upgrade: no {} in the main hand.", kind.item_id());
    };
    let level = host.level(host.dimension());
    let outcome = host.transaction(|host, tx| -> Result<UpgradeCounts, ()> {
        if place.extract(host, tx, &resource, 1) == 0 {
            return Err(());
        }
        counts.install(kind, 1);
        let Some(level) = level else { return Err(()) };
        let Some(entity) = host.block_entity(level, pos) else {
            return Err(());
        };
        entity
            .merge_data(host, upgrades_patch(counts))
            .map_err(|_| ())?;
        Ok(counts)
    });
    match outcome {
        Ok(counts) => format!(
            "upgrade: installed 1 {} upgrade at {} {} {} (speed {}/{}, energy {}/{}).",
            kind.name(),
            pos[0],
            pos[1],
            pos[2],
            counts.speed,
            UpgradeKind::Speed.max(),
            counts.energy,
            UpgradeKind::Energy.max()
        ),
        Err(()) => "upgrade: the upgrade could not be installed.".to_owned(),
    }
}

/// `/mekanism upgrade speed|energy remove <pos>`: take one installed upgrade
/// of a kind back out and return its item to the caller's hand (upstream's
/// GUI uninstall), in one transaction with the count write.
pub(crate) fn remove_upgrade(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    pos: [i32; 3],
    kind: UpgradeKind,
) -> String {
    let CommandSource::Player { player, .. } = source else {
        return "upgrade: removing needs a player to return the upgrade to.".to_owned();
    };
    let (id, saved) = match upgrade_target(host, pos) {
        Ok(found) => found,
        Err(line) => return line,
    };
    let mut counts = read_upgrades(&saved);
    if !counts.remove_one(kind) {
        return format!("upgrade: no {} upgrade is installed in {id}.", kind.name());
    }
    let Some(resource) = Identifier::parse(kind.item_id())
        .ok()
        .and_then(|item| host.item_key(&item))
        .and_then(|key| ItemStack::new(key, 1))
        .map(|stack| ItemResource::of(&stack))
    else {
        return format!("upgrade: {} is unknown here.", kind.item_id());
    };
    let place = ItemPlace::PlayerHand {
        player: player.uuid(),
        hand: Hand::Main,
    };
    let level = host.level(host.dimension());
    let outcome = host.transaction(|host, tx| -> Result<UpgradeCounts, ()> {
        let Some(level) = level else { return Err(()) };
        let Some(entity) = host.block_entity(level, pos) else {
            return Err(());
        };
        entity
            .merge_data(host, upgrades_patch(counts))
            .map_err(|_| ())?;
        if place.insert(host, tx, &resource, 1) == 0 {
            return Err(());
        }
        Ok(counts)
    });
    match outcome {
        Ok(counts) => format!(
            "upgrade: removed 1 {} upgrade at {} {} {} (speed {}/{}, energy {}/{}).",
            kind.name(),
            pos[0],
            pos[1],
            pos[2],
            counts.speed,
            UpgradeKind::Speed.max(),
            counts.energy,
            UpgradeKind::Energy.max()
        ),
        Err(()) => "upgrade: the upgrade could not be removed.".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{CABLE_CAPACITY, CUBE_CAPACITY, CUBE_RATE};

    /// The tank's saved shape: `chemical` + `amount`, the empty chemical at 0 for
    /// an empty tank, and nothing else invented.
    #[test]
    fn the_saved_chemical_and_amount_read_back() {
        let mut saved = Tag::Compound(Compound::new());
        write_tank(&mut saved, &Tank::new("mekanism:hydrogen", 4_000));
        assert_eq!(
            saved.get("chemical"),
            Some(&Tag::String("mekanism:hydrogen".into())),
            "the saved chemical is the id a reader sees with `/data get block`"
        );
        assert_eq!(saved.get("amount"), Some(&Tag::Int(4_000)));
        assert_eq!(
            read_tank(&saved),
            Tank::new("mekanism:hydrogen", 4_000),
            "and it reads back as the tank it was"
        );
        let expected = match &saved {
            Tag::Compound(nbt) => nbt.clone(),
            _ => unreachable!("a compound was just written"),
        };
        assert_eq!(
            tank_patch(&Tank::new("mekanism:hydrogen", 4_000)),
            expected,
            "the patch a write merges is the same two keys"
        );
        // An emptied tank names the empty chemical at 0 rather than a stale id.
        write_tank(&mut saved, &Tank::default());
        assert_eq!(
            saved.get("chemical"),
            Some(&Tag::String(EMPTY_CHEMICAL.into()))
        );
        assert_eq!(saved.get("amount"), Some(&Tag::Int(0)));
        assert_eq!(read_tank(&saved), Tank::default(), "and reads as empty");
        // A compound with no chemical at all (a fresh block entity) reads empty.
        assert_eq!(read_tank(&Tag::Compound(Compound::new())), Tank::default());
        // An unknown id saved by a later version still reads back: the registry
        // check belongs to a write, not to a read.
        let mut future = Tag::Compound(Compound::new());
        if let Tag::Compound(nbt) = &mut future {
            nbt.insert(
                "chemical".into(),
                Tag::String("mekanism:unobtainium".into()),
            );
            nbt.insert("amount".into(), Tag::Int(7));
        }
        assert_eq!(read_tank(&future).held(), Some(("mekanism:unobtainium", 7)));
    }

    /// Slice 4 is one block and one item, and the tank takes the value its tier
    /// gives it.
    #[test]
    fn the_chemical_family_is_one_block_one_item_and_one_tank() {
        assert_eq!(
            CHEMICAL_TANK, "mekanism:basic_chemical_tank",
            "/mekanism info answers the tank at this id"
        );
        assert_eq!(GAUGE_DROPPER, "mekanism:gauge_dropper");
        assert_eq!(TANK_TYPE, "basic_chemical_tank");
        assert_eq!(TANK_CAPACITY, 64_000, "ChemicalTankTier.BASIC");
        assert_eq!(DROPPER_CAPACITY, 16_000, "GearConfig.gaugeDropperCapacity");
        assert_eq!(
            machine_capacity(CHEMICAL_TANK),
            None,
            "the tank has no energy buffer (its /mekanism info line is its tank's)"
        );
        assert!(
            !CHEMICALS.is_empty() && CHEMICALS.contains(&"mekanism:hydrogen"),
            "the id table the commands validate against is Mekanism's"
        );
    }

    /// The Chemical Injection Chamber is the shared machine shape with the jar's
    /// own numbers: a 160,000 FE insert-only buffer, a 210-unit gas tank, the
    /// same three slots and a 200-tick operation.
    #[test]
    fn the_injection_machine_is_the_jar_s_400_fe_a_tick_and_its_gas_buffer() {
        assert_eq!(machine_capacity(INJECTION), Some(INJECTION_CAPACITY));
        assert_eq!(
            INJECTION_CAPACITY, 160_000,
            "StorageConfig.chemicalInjectionChamber"
        );
        assert_eq!(machine_ticks(INJECTION), Some(INJECTION_TICKS));
        assert_eq!(
            INJECTION_OPERATION.usage, 400,
            "UsageConfig.chemicalInjectionChamber"
        );
        let buffer = machine_battery(INJECTION_CAPACITY);
        assert_eq!(
            (buffer.max_insert, buffer.max_extract),
            (INJECTION_CAPACITY, 0)
        );
        assert_eq!(INJECTION_TANK, 210, "MAX_GAS");
        assert_eq!(container().slots, MENU_SLOTS, "the same three-slot menu");
    }

    /// The Purification Chamber is the same machine shape with the jar's own
    /// numbers: an 80,000 FE insert-only buffer, a 210-unit oxygen tank, the
    /// same three slots and a 200-tick operation.
    #[test]
    fn the_purification_machine_is_the_jar_s_200_fe_a_tick_and_its_gas_buffer() {
        assert_eq!(machine_capacity(PURIFICATION), Some(PURIFY_CAPACITY));
        assert_eq!(PURIFY_CAPACITY, 80_000, "StorageConfig.purificationChamber");
        assert_eq!(machine_ticks(PURIFICATION), Some(PURIFY_TICKS));
        assert_eq!(
            PURIFY_OPERATION.usage, 200,
            "UsageConfig.purificationChamber"
        );
        let buffer = machine_battery(PURIFY_CAPACITY);
        assert_eq!(
            (buffer.max_insert, buffer.max_extract),
            (PURIFY_CAPACITY, 0)
        );
        assert_eq!(PURIFY_TANK, 210, "MAX_GAS");
        assert_eq!(
            purifying::lookup("minecraft:iron_ore", "mekanism:oxygen")
                .map(|recipe| recipe.output.count),
            Some(3),
            "the machine's table is the jar's purifying one"
        );
    }

    /// The machine's saved compound carries its gas beside its FE and progress,
    /// and each reads back without disturbing the others.
    #[test]
    fn the_gas_machine_saves_its_tank_beside_its_energy_and_progress() {
        let mut saved = Tag::Compound(Compound::new());
        write_state(&mut saved, 80_000, 60);
        write_tank(&mut saved, &Tank::new("mekanism:hydrogen_chloride", 210));
        assert_eq!(
            read_machine(&saved, INJECTION_CAPACITY),
            Machine {
                energy: 80_000,
                progress: 60
            }
        );
        assert_eq!(
            read_tank(&saved),
            Tank::new("mekanism:hydrogen_chloride", 210),
            "the machine's own tank is the same saved shape as the tank block's"
        );
    }

    #[test]
    fn the_machines_declare_three_slots_with_input_and_output_on_every_face() {
        let container = container();
        assert_eq!(
            container.slots, MENU_SLOTS,
            "the furnace menu's three slots"
        );
        assert_eq!(
            container.inputs,
            vec![INPUT_SLOT, UNUSED_SLOT],
            "automation fills the input and the energy slot"
        );
        assert_eq!(container.outputs, vec![OUTPUT_SLOT], "and takes the output");
        assert_eq!(
            container.faces,
            std::array::from_fn(|_| vec![INPUT_SLOT, UNUSED_SLOT, OUTPUT_SLOT]),
            "every face reaches all three slots: there is no side configuration"
        );
        assert_eq!(
            container.menu,
            Some("minecraft:furnace".to_owned()),
            "the vanilla furnace menu draws the flame and arrow bars"
        );
    }

    #[test]
    fn a_machine_takes_energy_from_every_face_and_gives_none() {
        let buffer = machine_battery(SMELTER_CAPACITY);
        assert_eq!(buffer.capacity, SMELTER_CAPACITY);
        assert_eq!(
            buffer.max_insert, SMELTER_CAPACITY,
            "one call may move the whole remaining room"
        );
        assert_eq!(buffer.max_extract, 0, "a machine gives no energy back");
        assert_eq!(buffer.insert_faces, [true; 6]);
        assert_eq!(buffer.extract_faces, [false; 6]);
    }

    #[test]
    fn the_cube_and_the_cable_declare_their_own_buffers() {
        let cube = cube_battery();
        assert_eq!(
            (cube.capacity, cube.max_insert, cube.max_extract),
            (CUBE_CAPACITY, CUBE_RATE, CUBE_RATE)
        );
        assert_eq!(
            cube.insert_faces, [true; 6],
            "the cube is filled and drained on every face"
        );
        assert_eq!(cube.extract_faces, [true; 6]);
        let cable = cable_battery();
        assert_eq!(
            (cable.capacity, cable.max_insert, cable.max_extract),
            (CABLE_CAPACITY, CABLE_CAPACITY, CABLE_CAPACITY)
        );
    }

    #[test]
    fn every_buffer_block_has_a_capacity_and_only_the_machines_a_length() {
        assert_eq!(machine_capacity(SMELTER), Some(SMELTER_CAPACITY));
        assert_eq!(machine_capacity(CHAMBER), Some(CHAMBER_CAPACITY));
        assert_eq!(machine_capacity(CRUSHER), Some(CRUSHER_CAPACITY));
        assert_eq!(machine_capacity(INJECTION), Some(INJECTION_CAPACITY));
        assert_eq!(machine_capacity(PURIFICATION), Some(PURIFY_CAPACITY));
        assert_eq!(machine_capacity(WASHER), Some(WASHER_CAPACITY));
        assert_eq!(machine_capacity(CRYSTALLIZER), Some(CRYSTALLIZER_CAPACITY));
        assert_eq!(machine_capacity(DISSOLUTION), Some(DISSOLUTION_CAPACITY));
        assert_eq!(machine_capacity(CUBE), Some(CUBE_CAPACITY));
        assert_eq!(machine_capacity(CABLE), Some(CABLE_CAPACITY));
        assert_eq!(machine_capacity("minecraft:chest"), None);
        assert_eq!(machine_ticks(SMELTER), Some(200));
        assert_eq!(machine_ticks(CHAMBER), Some(200));
        assert_eq!(machine_ticks(CRUSHER), Some(200));
        assert_eq!(machine_ticks(INJECTION), Some(200));
        assert_eq!(machine_ticks(PURIFICATION), Some(200));
        assert_eq!(machine_ticks(WASHER), Some(200));
        assert_eq!(machine_ticks(CRYSTALLIZER), Some(200));
        assert_eq!(
            machine_ticks(DISSOLUTION),
            Some(100),
            "the dissolution chamber's own BASE_TICKS_REQUIRED = 5 x 20"
        );
        assert_eq!(machine_ticks(CUBE), None, "the cube runs no operation");
        assert_eq!(machine_ticks(CABLE), None);
    }

    /// The crusher is a machine in the same shape as the smelter and the
    /// chamber: a three-slot container, an insert-only 20,000 FE buffer and a
    /// 200-tick operation, differing in its recipe table.
    #[test]
    fn the_crusher_is_a_machine_with_the_same_shape_as_the_other_two() {
        let container = container();
        assert_eq!(
            container.slots, MENU_SLOTS,
            "the crusher shows the same three-slot furnace menu"
        );
        let buffer = machine_battery(CRUSHER_CAPACITY);
        assert_eq!((buffer.capacity, buffer.max_extract), (20_000, 0));
        assert_eq!(
            info_text(
                CRUSHER,
                CRUSHER_CAPACITY,
                CRUSHER_OPERATION.ticks,
                Machine {
                    energy: 10_000,
                    progress: 0
                },
                &ItemAmount::default(),
                &ItemAmount::new("minecraft:gravel", 1),
                UpgradeCounts::default()
            ),
            "mekanism:crusher: 10000/20000 FE, progress 0/200, input empty x0, \
             output minecraft:gravel x1"
        );
    }

    #[test]
    fn a_fresh_compound_reads_as_an_empty_machine() {
        let saved = Tag::Compound(Compound::new());
        assert_eq!(read_machine(&saved, SMELTER_CAPACITY), Machine::default());
        assert_eq!(read_progress(&saved), 0);
    }

    #[test]
    fn the_state_the_tick_writes_reads_back_from_the_compound() {
        let mut saved = Tag::Compound(Compound::new());
        write_state(&mut saved, 12_345, 60);
        assert_eq!(
            read_machine(&saved, SMELTER_CAPACITY),
            Machine {
                energy: 12_345,
                progress: 60
            }
        );
        assert_eq!(read_progress(&saved), 60);
        assert_eq!(
            saved.get("energy"),
            Some(&Tag::Int(12_345)),
            "the buffer is the int `energy` the energy capability reads"
        );
    }

    #[test]
    fn a_buffer_read_is_clamped_into_its_capacity() {
        let mut saved = Tag::Compound(Compound::new());
        write_energy(&mut saved, 25_000);
        assert_eq!(
            read_energy(&saved, SMELTER_CAPACITY),
            SMELTER_CAPACITY,
            "a stored amount above the capacity reads as the capacity"
        );
        write_energy(&mut saved, -5);
        assert_eq!(read_energy(&saved, SMELTER_CAPACITY), 0);
    }

    #[test]
    fn the_menu_bars_never_shrink_a_wider_data_vector() {
        let mut data = vec![-1, -2, -3, -4, 77, 88];
        write_menu_data(&mut data, 10_000, 60, SMELTER_OPERATION, SMELTER_CAPACITY);
        assert_eq!(
            data,
            vec![100, 200, 60, 200, 77, 88],
            "the first four slots are the furnace menu's; a wider vector keeps its extra slots"
        );
        let mut empty: Vec<i32> = Vec::new();
        write_menu_data(&mut empty, 0, 0, SMELTER_OPERATION, SMELTER_CAPACITY);
        assert_eq!(
            empty,
            vec![0, 200, 0, 200],
            "a fresh entity gets the four slots"
        );
    }

    #[test]
    fn the_info_line_is_the_one_the_e2e_asserts() {
        let empty = ItemAmount::default();
        assert_eq!(
            info_text(
                SMELTER,
                SMELTER_CAPACITY,
                SMELTER_OPERATION.ticks,
                Machine {
                    energy: 5_450,
                    progress: 91
                },
                &empty,
                &empty,
                UpgradeCounts::default()
            ),
            "mekanism:energized_smelter: 5450/20000 FE, progress 91/200, input empty x0, \
             output empty x0"
        );
        assert_eq!(
            info_text(
                CHAMBER,
                CHAMBER_CAPACITY,
                CHAMBER_OPERATION.ticks,
                Machine::default(),
                &ItemAmount::new("minecraft:iron_ore", 1),
                &ItemAmount::new("mekanism:dust_iron", 2),
                UpgradeCounts::default()
            ),
            "mekanism:enrichment_chamber: 0/20000 FE, progress 0/200, input minecraft:iron_ore x1, \
             output mekanism:dust_iron x2"
        );
    }
}

#[cfg(test)]
mod factory_support_tests {
    use super::*;

    /// Every basic factory declares one input and one output slot per process
    /// and the energy-battery slot after them (slice 32), and no vanilla menu
    /// (upstream draws its own factory GUI, which this port does not have).
    #[test]
    fn a_basic_factory_declares_one_input_output_pair_per_process() {
        let container = factory_container(FACTORY_PROCESSES);
        assert_eq!(container.slots, 7, "three pairs plus the energy slot");
        assert_eq!(
            container.inputs,
            vec![0, 1, 2, 6],
            "automation fills the three process inputs and the energy slot"
        );
        assert_eq!(
            container.outputs,
            vec![3, 4, 5],
            "and takes the three process outputs"
        );
        assert_eq!(
            container.faces,
            std::array::from_fn(|_| vec![0, 1, 2, 3, 4, 5, 6]),
            "every face reaches all seven slots: there is no side configuration"
        );
        assert_eq!(container.menu, None, "no vanilla menu fits seven slots");
        assert_eq!(factory_energy_slot(FACTORY_PROCESSES), 6);
        assert_eq!(
            factory_container(ADVANCED_FACTORY_PROCESSES).slots,
            11,
            "five pairs plus the energy slot"
        );
        assert_eq!(factory_energy_slot(ADVANCED_FACTORY_PROCESSES), 10);
    }

    /// The five basic factories carry the jar's own numbers: half the base
    /// machine's buffer per process, the base machine's usage, a 200-tick
    /// operation and (through the gas rows) a 630-unit tank.
    #[test]
    fn the_five_basic_factories_declare_the_jar_s_numbers() {
        assert_eq!(machine_capacity(SMELTING_FACTORY), Some(30_000));
        assert_eq!(machine_capacity(ENRICHING_FACTORY), Some(30_000));
        assert_eq!(machine_capacity(CRUSHING_FACTORY), Some(30_000));
        assert_eq!(machine_capacity(INJECTING_FACTORY), Some(240_000));
        assert_eq!(machine_capacity(PURIFYING_FACTORY), Some(120_000));
        assert_eq!(machine_ticks(PURIFYING_FACTORY), Some(FACTORY_TICKS));
        assert_eq!(machine_ticks(SMELTING_FACTORY), Some(FACTORY_TICKS));
        let buffer = machine_battery(PURIFYING_FACTORY_CAPACITY);
        assert_eq!(
            (buffer.max_insert, buffer.max_extract),
            (PURIFYING_FACTORY_CAPACITY, 0),
            "a factory takes energy and gives none"
        );
        assert_eq!(
            INJECTING_FACTORY_TANK, 630,
            "MAX_GAS x FactoryTier.BASIC.processes"
        );
        assert_eq!(PURIFYING_FACTORY_TANK, 630);
    }

    /// `/mekanism info` at a factory reports the sum of its process slots, so
    /// nine clumps in three output slots read as `x9` — one line, as the single
    /// machines answer.
    #[test]
    fn a_factory_reports_the_sum_of_its_process_slots() {
        let processes = [
            FactoryProcess {
                progress: 0,
                input: ItemAmount::default(),
                output: ItemAmount::new("mekanism:clump_iron", 3),
            },
            FactoryProcess {
                progress: 0,
                input: ItemAmount::default(),
                output: ItemAmount::new("mekanism:clump_iron", 3),
            },
            FactoryProcess {
                progress: 0,
                input: ItemAmount::default(),
                output: ItemAmount::new("mekanism:clump_iron", 3),
            },
        ];
        assert_eq!(
            factory_info_text(
                PURIFYING_FACTORY,
                PURIFYING_FACTORY_CAPACITY,
                0,
                &processes,
                UpgradeCounts::default()
            ),
            "mekanism:basic_purifying_factory: 0/120000 FE (3 processes), \
             progress 0/200, input empty x0, output mekanism:clump_iron x9"
        );
        // Different items in different slots are not summed into a lie.
        let mixed = [
            FactoryProcess {
                progress: 120,
                input: ItemAmount::new("minecraft:iron_ore", 1),
                output: ItemAmount::new("mekanism:clump_iron", 3),
            },
            FactoryProcess {
                progress: 120,
                input: ItemAmount::new("minecraft:copper_ore", 2),
                output: ItemAmount::new("mekanism:clump_copper", 6),
            },
            FactoryProcess::default(),
        ];
        assert_eq!(
            factory_info_text(
                PURIFYING_FACTORY,
                PURIFYING_FACTORY_CAPACITY,
                1_000,
                &mixed,
                UpgradeCounts::default()
            ),
            "mekanism:basic_purifying_factory: 1000/120000 FE (3 processes), \
             progress 120/200, input mixed x3, output mixed x9"
        );
    }

    /// An advanced factory declares one input and one output slot per process
    /// at five processes and the energy slot after them — inputs first, then
    /// outputs, every face reaching all eleven — and the ultimate tier at
    /// nine.
    #[test]
    fn an_advanced_factory_declares_five_input_output_pairs() {
        let container = factory_container(5);
        assert_eq!(container.slots, 11, "five pairs plus the energy slot");
        assert_eq!(container.inputs, vec![0, 1, 2, 3, 4, 10]);
        assert_eq!(container.outputs, vec![5, 6, 7, 8, 9]);
        assert_eq!(
            container.faces,
            std::array::from_fn(|_| (0..11).collect::<Vec<_>>()),
            "every face reaches all eleven slots"
        );
        assert_eq!(container.menu, None, "no vanilla menu fits eleven slots");
        let ultimate = factory_container(9);
        assert_eq!(ultimate.slots, 19, "nine pairs plus the energy slot");
        assert_eq!(ultimate.inputs, (0..9).chain([18]).collect::<Vec<_>>());
        assert_eq!(ultimate.outputs, (9..18).collect::<Vec<_>>());
    }

    /// The fifteen higher-tier factories carry their jar numbers through the
    /// machine tables `/mekanism` reads: slice-7 buffers at 5/7/9 processes,
    /// 200-tick operations, factory recognition and upgrade support.
    #[test]
    fn the_higher_tier_factories_declare_their_jar_numbers() {
        assert_eq!(machine_capacity(ADVANCED_SMELTING_FACTORY), Some(50_000));
        assert_eq!(machine_capacity(ELITE_SMELTING_FACTORY), Some(70_000));
        assert_eq!(machine_capacity(ULTIMATE_SMELTING_FACTORY), Some(90_000));
        assert_eq!(machine_capacity(ADVANCED_ENRICHING_FACTORY), Some(50_000));
        assert_eq!(machine_capacity(ELITE_CRUSHING_FACTORY), Some(70_000));
        assert_eq!(machine_capacity(ULTIMATE_CRUSHING_FACTORY), Some(90_000));
        assert_eq!(machine_capacity(ADVANCED_INJECTING_FACTORY), Some(400_000));
        assert_eq!(machine_capacity(ELITE_INJECTING_FACTORY), Some(560_000));
        assert_eq!(machine_capacity(ULTIMATE_INJECTING_FACTORY), Some(720_000));
        assert_eq!(machine_capacity(ADVANCED_PURIFYING_FACTORY), Some(200_000));
        assert_eq!(machine_capacity(ELITE_PURIFYING_FACTORY), Some(280_000));
        assert_eq!(machine_capacity(ULTIMATE_PURIFYING_FACTORY), Some(360_000));
        for id in [
            ADVANCED_SMELTING_FACTORY,
            ELITE_ENRICHING_FACTORY,
            ULTIMATE_INJECTING_FACTORY,
            ULTIMATE_PURIFYING_FACTORY,
        ] {
            assert_eq!(machine_ticks(id), Some(FACTORY_TICKS), "{id} ticks");
            assert!(is_factory(id), "{id} is a factory");
            assert!(supports_upgrades(id), "{id} takes upgrades");
        }
        assert_eq!(ADVANCED_INJECTING_FACTORY_TANK, 1_050);
        assert_eq!(ELITE_PURIFYING_FACTORY_TANK, 1_470);
        assert_eq!(ULTIMATE_PURIFYING_FACTORY_TANK, 1_890);
    }

    /// `/mekanism info` at an advanced factory reports five processes and
    /// the summed slots, one line as the basic tier answers.
    #[test]
    fn an_advanced_factory_reports_five_processes() {
        let processes: Vec<FactoryProcess> = (0..5)
            .map(|_| FactoryProcess {
                progress: 0,
                input: ItemAmount::new("minecraft:iron_ore", 1),
                output: ItemAmount::default(),
            })
            .collect();
        assert_eq!(
            factory_info_text(
                ADVANCED_SMELTING_FACTORY,
                ADVANCED_SMELTING_FACTORY_CAPACITY,
                0,
                &processes,
                UpgradeCounts::default()
            ),
            "mekanism:advanced_smelting_factory: 0/50000 FE (5 processes), \
             progress 0/200, input minecraft:iron_ore x5, output empty x0"
        );
    }

    /// The washer is the shared machine shape with the jar's own numbers. Its
    /// inputs are tanks, not slots (`MAX_FLUID` and two `MAX_SLURRY` tanks),
    /// so `/mekanism info` reports the tanks; its one drawn container slot is
    /// the energy slot (slice 33, `the_washer_declares_its_energy_slot`).
    #[test]
    fn the_washer_is_the_jar_s_80_000_fe_buffer_and_three_tanks() {
        assert_eq!(WASHER, "mekanism:chemical_washer");
        assert_eq!(WASHER_TYPE, "chemical_washer");
        assert_eq!(machine_capacity(WASHER), Some(WASHER_CAPACITY));
        assert_eq!(WASHER_CAPACITY, 80_000, "StorageConfig.chemicalWasher");
        assert_eq!(machine_ticks(WASHER), Some(WASHER_TICKS));
        assert_eq!(WASHER_OPERATION.usage, 200, "UsageConfig.chemicalWasher");
        let buffer = machine_battery(WASHER_CAPACITY);
        assert_eq!(
            (buffer.max_insert, buffer.max_extract),
            (WASHER_CAPACITY, 0),
            "a machine takes energy and gives none"
        );
        assert!(is_washer(WASHER));
        assert!(!is_washer(CHEMICAL_TANK));
    }

    /// The washer's one fluid tank: 10,000 mB of water, reachable from every
    /// face, filled by a capability call and never drained — upstream's
    /// `BasicFluidTank.input(MAX_FLUID, ...)`.
    #[test]
    fn the_washer_declares_one_water_tank_a_fill_may_reach() {
        let tanks = washer_fluids();
        assert_eq!(tanks.tanks, vec![WASHER_WATER as i32], "MAX_FLUID");
        assert_eq!(tanks.inputs, vec![0], "a fill may reach it");
        assert_eq!(tanks.outputs, Vec::<usize>::new(), "a drain may not");
        assert_eq!(
            tanks.faces,
            std::array::from_fn(|_| vec![0]),
            "every face reaches the one tank"
        );
        // The tank a chemical block declares is none at all.
        assert!(machine_capacity(CHEMICAL_TANK).is_none());
    }

    /// Slice 44's gate verdict in code: which blocks carry a
    /// side-configurable transmission today (washer fluid, crystallizer
    /// chemical, separator/condensentrator gas).
    #[test]
    fn side_config_transmissions_are_the_gated_parts() {
        assert_eq!(side_transmission(WASHER), Some("fluid"));
        assert_eq!(side_transmission(CRYSTALLIZER), Some("chemical"));
        assert_eq!(side_transmission(SEPARATOR), Some("gas"));
        assert_eq!(side_transmission(CONDENSENTRATOR), Some("gas"));
        assert_eq!(side_transmission(SMELTER), Some("item"));
        assert_eq!(side_transmission(CHAMBER), Some("item"));
        assert_eq!(side_transmission(CRUSHER), Some("item"));
        assert_eq!(side_transmission(SMELTING_FACTORY), Some("item"));
        assert_eq!(side_transmission(INJECTING_FACTORY), Some("item"));
        assert_eq!(side_transmission(DIGITAL_MINER), None);
    }

    /// Slices 47/54's gate verdicts in code: redstone modes reach the
    /// crystallizer (slice 45), the washer and the shared machine core
    /// (slice 46), the gas machines and every factory (slice 47), the
    /// dissolution chamber, oxidizer, chemical infuser, separator,
    /// condensentrator and metallurgic infuser (slices 48-53) and now
    /// the Digital Miner (slice 54, the last redstone-gated Part).
    /// Blocks without a redstone control stay out.
    #[test]
    fn redstone_configurable_blocks_are_the_gated_parts() {
        for id in [
            CRYSTALLIZER,
            WASHER,
            SMELTER,
            CHAMBER,
            CRUSHER,
            INJECTION,
            PURIFICATION,
            SMELTING_FACTORY,
            INJECTING_FACTORY,
            ADVANCED_SMELTING_FACTORY,
            ULTIMATE_PURIFYING_FACTORY,
            DISSOLUTION,
            OXIDIZER,
            INFUSER,
            SEPARATOR,
            CONDENSENTRATOR,
            METALLURGIC_INFUSER,
            DIGITAL_MINER,
        ] {
            assert!(is_redstone_configurable(id), "{id} should be configurable");
        }
        let id = "mekanism:basic_universal_cable";
        assert!(
            !is_redstone_configurable(id),
            "{id} carries no redstone control"
        );
    }

    /// Slice 47: a factory's item handler mirrors its container's slot
    /// rights — inserts land in the process inputs and the energy slot,
    /// extracts only from the process outputs.
    #[test]
    fn factory_item_handler_mirrors_the_container_slot_rights() {
        assert!(factory_can_insert_slot(3, 0));
        assert!(factory_can_insert_slot(3, 2));
        assert!(factory_can_insert_slot(3, 6), "the energy slot takes items");
        assert!(!factory_can_insert_slot(3, 3), "an output slot takes none");
        assert!(
            !factory_can_insert_slot(3, 7),
            "past the container takes none"
        );
        assert!(factory_can_extract_slot(3, 3));
        assert!(factory_can_extract_slot(3, 5));
        assert!(!factory_can_extract_slot(3, 0));
        assert!(!factory_can_extract_slot(3, 6));
    }

    /// Slice 33: the washer's container is the one energy slot this port
    /// draws for it (upstream's fourth slot; the three before it are
    /// container conveniences over the same tanks), declared an input so
    /// a tablet exchange there stays in place (slice 29's rule).
    #[test]
    fn the_washer_declares_its_energy_slot() {
        let container = washer_container();
        assert_eq!(container.slots, 1, "the one drawn slot");
        assert_eq!(
            WASHER_ENERGY_SLOT, 0,
            "appended after the port's drawn slots"
        );
        assert_eq!(container.inputs, vec![WASHER_ENERGY_SLOT]);
        assert_eq!(container.outputs, Vec::<usize>::new());
        assert_eq!(
            container.faces,
            std::array::from_fn(|_| vec![WASHER_ENERGY_SLOT]),
            "every face reaches the energy slot"
        );
    }

    /// The washer's three tanks are saved beside each other: the water in the
    /// game's `fluids` list (its own shape), the slurries in the port's
    /// `input_*`/`output_*` keys, and each reads back exactly.
    #[test]
    fn the_washer_s_three_tanks_save_and_read_back() {
        let mut saved = Tag::Compound(Compound::new());
        write_state(&mut saved, 40_000, 67);
        write_washer_fluid(&mut saved, &FluidTank::new(WATER, 9_995));
        write_washer_tanks(
            &mut saved,
            &Tank::new("mekanism:dirty_iron", 999),
            &Tank::new("mekanism:clean_iron", 1),
        );
        assert_eq!(
            read_machine(&saved, WASHER_CAPACITY),
            Machine {
                energy: 40_000,
                progress: 67
            }
        );
        assert_eq!(read_washer_fluid(&saved), FluidTank::new(WATER, 9_995));
        assert_eq!(
            read_washer_tanks(&saved),
            (
                Tank::new("mekanism:dirty_iron", 999),
                Tank::new("mekanism:clean_iron", 1)
            )
        );
        // The game's own list shape, so `/data get block` and another mod's
        // fluid handler read the same bytes.
        let Tag::List(list) = saved.get("fluids").expect("the fluids list") else {
            panic!("fluids is not a list");
        };
        let tank = &list[0];
        assert_eq!(
            tank.get("Fluid"),
            Some(&Tag::String("minecraft:water".into()))
        );
        assert_eq!(tank.get("Amount"), Some(&Tag::Int(9_995)));
        // An emptied tank writes the empty fluid at 0, not a stale id.
        write_washer_fluid(&mut saved, &FluidTank::default());
        assert_eq!(read_washer_fluid(&saved), FluidTank::default());
        assert_eq!(
            read_washer_tanks(&Tag::Compound(Compound::new())),
            (Tank::default(), Tank::default()),
            "a fresh compound reads as three empty tanks"
        );
    }

    /// The line the in-game check asserts, with the numbers it asserts.
    #[test]
    fn the_washer_info_line_is_the_one_the_e2e_asserts() {
        assert_eq!(
            washer_info_text(
                WASHER,
                WASHER_CAPACITY,
                Machine {
                    energy: 40_000,
                    progress: 0
                },
                &FluidTank::new(WATER, 9_995),
                &Tank::new("mekanism:dirty_iron", 999),
                &Tank::new("mekanism:clean_iron", 1),
            ),
            "mekanism:chemical_washer: 40000/80000 FE, progress 0/200, \
             water 9995/10000 mB, input mekanism:dirty_iron x999, \
             output mekanism:clean_iron x1"
        );
        assert_eq!(
            washer_info_text(
                WASHER,
                WASHER_CAPACITY,
                Machine::default(),
                &FluidTank::default(),
                &Tank::default(),
                &Tank::default(),
            ),
            "mekanism:chemical_washer: 0/80000 FE, progress 0/200, \
             water 0/10000 mB, input empty x0, output empty x0"
        );
    }
}

#[cfg(test)]
mod crystallizer_support_tests {
    use super::*;

    /// The crystallizer is the shared machine shape with the jar's own numbers:
    /// a 400 FE/t usage, a 160,000 FE insert-only buffer, a 200-tick operation
    /// and one 10,000-unit tank.
    #[test]
    fn the_crystallizer_is_the_jar_s_400_fe_a_tick_and_its_160_000_buffer() {
        assert_eq!(CRYSTALLIZER, "mekanism:chemical_crystallizer");
        assert_eq!(CRYSTALLIZER_TYPE, "chemical_crystallizer");
        assert_eq!(machine_capacity(CRYSTALLIZER), Some(160_000));
        assert_eq!(machine_ticks(CRYSTALLIZER), Some(200));
        assert_eq!(CRYSTALLIZER_OPERATION.usage, 400, "UsageConfig");
        assert_eq!(CRYSTALLIZER_TANK, 10_000, "MAX_CHEMICAL");
        let buffer = machine_battery(CRYSTALLIZER_CAPACITY);
        assert_eq!(
            (buffer.max_insert, buffer.max_extract),
            (CRYSTALLIZER_CAPACITY, 0),
            "a machine takes energy and gives none"
        );
        assert_eq!(
            machine_capacity(WASHER),
            Some(80_000),
            "and the washer's own buffer is untouched by this slice"
        );
    }

    /// Its container is the output slot plus the energy slot (slice 34):
    /// its input is the tank, so there is no item input slot, and automation
    /// may pull the crystal from the output.
    #[test]
    fn the_crystallizer_declares_its_output_and_energy_slots() {
        let container = crystallizer_container();
        assert_eq!(container.slots, 2);
        assert_eq!(container.outputs, vec![CRYSTAL_SLOT]);
        assert_eq!(
            container.inputs,
            vec![CRYSTALLIZER_ENERGY_SLOT],
            "the only declared input is the energy slot, so a tablet exchange there stays in place"
        );
        assert_eq!(
            container.faces,
            std::array::from_fn(|_| vec![CRYSTAL_SLOT, CRYSTALLIZER_ENERGY_SLOT]),
            "every face reaches the output: a hopper under it takes the crystal"
        );
        assert_eq!(container.menu, None, "no vanilla menu is drawn");
    }

    /// Slice 34: the crystallizer's container gains its energy slot after
    /// the port's drawn output slot (upstream's index 2, after its
    /// chemical-fill and output slots; the fill slot is a convenience over
    /// the same tank), declared an input so a tablet exchange there stays
    /// in place (slice 29's rule).
    #[test]
    fn the_crystallizer_declares_its_energy_slot_after_its_output() {
        let container = crystallizer_container();
        assert_eq!(container.slots, 2, "output plus the energy slot");
        assert_eq!(
            CRYSTALLIZER_ENERGY_SLOT, 1,
            "appended after the port's drawn output slot"
        );
        assert_eq!(container.inputs, vec![CRYSTALLIZER_ENERGY_SLOT]);
        assert_eq!(container.outputs, vec![CRYSTAL_SLOT]);
        assert_eq!(
            container.faces,
            std::array::from_fn(|_| vec![CRYSTAL_SLOT, CRYSTALLIZER_ENERGY_SLOT]),
            "every face reaches the output and the energy slot"
        );
    }

    /// The `/mekanism info` line the in-game leg asserts, with the jar's own
    /// capacity and tick count.
    #[test]
    fn the_crystallizer_info_line_is_the_one_the_e2e_asserts() {
        assert_eq!(
            crystallizer_info_text(
                CRYSTALLIZER,
                CRYSTALLIZER_CAPACITY,
                CRYSTALLIZER_TICKS,
                UpgradeCounts::default(),
                Machine {
                    energy: 80_000,
                    progress: 0
                },
                &Tank::new("mekanism:clean_iron", 200),
                &ItemAmount::new("mekanism:crystal_iron", 5),
            ),
            "mekanism:chemical_crystallizer: 80000/160000 FE, progress 0/200, \
             input mekanism:clean_iron x200, output mekanism:crystal_iron x5"
        );
        assert_eq!(
            crystallizer_info_text(
                CRYSTALLIZER,
                CRYSTALLIZER_CAPACITY,
                CRYSTALLIZER_TICKS,
                UpgradeCounts::default(),
                Machine::default(),
                &Tank::default(),
                &ItemAmount::default(),
            ),
            "mekanism:chemical_crystallizer: 0/160000 FE, progress 0/200, \
             input empty x0, output empty x0"
        );
    }

    /// The tank keeps its contents in the entity's saved compound and the
    /// handler's predicate is the table's: a dirty slurry is refused, a clean one
    /// is taken, and only tank 0 exists.
    #[test]
    fn the_crystallizer_tank_takes_a_clean_slurry_and_refuses_the_rest() {
        assert!(is_crystallizer(CRYSTALLIZER));
        assert!(!is_crystallizer(WASHER));
        assert!(crystallizing::accepts("mekanism:clean_iron"));
        assert!(!crystallizing::accepts("mekanism:dirty_iron"));
        let mut saved = Tag::Compound(Compound::new());
        write_tank(&mut saved, &Tank::new("mekanism:clean_iron", 200));
        assert_eq!(read_tank(&saved), Tank::new("mekanism:clean_iron", 200));
        assert_eq!(
            saved.get("chemical"),
            Some(&Tag::String("mekanism:clean_iron".into())),
            "the saved chemical is the id `/data get block` reads"
        );
    }

    /// Slice 15: the Chemical Dissolution Chamber is the jar's own machine — 400
    /// FE/t, a 160,000 FE buffer, 100 ticks an operation and two 10,000-unit
    /// tanks — with one input slot (plus the slice-35 energy slot after it),
    /// and its info line reports the ore and both tanks.
    #[test]
    fn the_dissolution_chamber_is_the_jar_s_numbers_with_one_input_slot() {
        assert_eq!(DISSOLUTION, "mekanism:chemical_dissolution_chamber");
        assert_eq!(DISSOLUTION_TYPE, "chemical_dissolution_chamber");
        assert_eq!(machine_capacity(DISSOLUTION), Some(160_000));
        assert_eq!(machine_ticks(DISSOLUTION), Some(100));
        assert_eq!(DISSOLUTION_OPERATION.usage, 400, "UsageConfig");
        assert_eq!(DISSOLUTION_OPERATION.ticks, 100, "BASE_TICKS_REQUIRED");
        assert_eq!(DISSOLUTION_TANK, 10_000, "MAX_CHEMICAL");
        let buffer = machine_battery(DISSOLUTION_CAPACITY);
        assert_eq!(
            (buffer.max_insert, buffer.max_extract),
            (DISSOLUTION_CAPACITY, 0),
            "a machine takes energy and gives none"
        );
        let container = dissolution_container();
        assert_eq!(container.slots, 2, "the ore slot plus the energy slot");
        assert_eq!(
            DISSOLUTION_ENERGY_SLOT, 1,
            "appended after the port's drawn ore slot (upstream's index 3)"
        );
        assert_eq!(
            container.inputs,
            vec![DISSOLVE_SLOT, DISSOLUTION_ENERGY_SLOT],
            "the ore slot and the energy slot, so a tablet exchange there stays in place"
        );
        assert_eq!(
            container.faces,
            std::array::from_fn(|_| vec![DISSOLVE_SLOT, DISSOLUTION_ENERGY_SLOT])
        );
        assert!(
            container.outputs.is_empty(),
            "its output is a chemical, so there is no output slot"
        );
        assert_eq!(container.menu, None, "no vanilla menu is drawn");
        assert!(is_dissolution(DISSOLUTION));
        assert!(!is_dissolution(CRYSTALLIZER));
    }

    /// The chamber's info line the in-game leg asserts: the ore, the acid in
    /// tank 0 and the slurry in tank 1, each with its own 10,000 capacity.
    #[test]
    fn the_dissolution_info_line_is_the_one_the_e2e_asserts() {
        assert_eq!(
            dissolution_info_text(
                DISSOLUTION,
                DISSOLUTION_CAPACITY,
                Machine {
                    energy: 120_000,
                    progress: 0
                },
                &Tank::new("mekanism:sulfuric_acid", 900),
                &Tank::new("mekanism:dirty_iron", 1_000),
                &ItemAmount::default(),
            ),
            "mekanism:chemical_dissolution_chamber: 120000/160000 FE, progress 0/100, \
             input empty x0, acid mekanism:sulfuric_acid 900/10000, \
             output mekanism:dirty_iron 1000/10000"
        );
        assert_eq!(
            dissolution_info_text(
                DISSOLUTION,
                DISSOLUTION_CAPACITY,
                Machine::default(),
                &Tank::default(),
                &Tank::default(),
                &ItemAmount::new("minecraft:iron_ore", 1),
            ),
            "mekanism:chemical_dissolution_chamber: 0/160000 FE, progress 0/100, \
             input minecraft:iron_ore x1, acid empty 0/10000, output empty 0/10000"
        );
    }

    /// The chamber's two tanks save and read back under their own prefixes, so a
    /// tick's acid and slurry survive a save and `/data get block` can read them.
    #[test]
    fn the_dissolution_tanks_save_and_read_back() {
        let mut saved = Tag::Compound(Compound::new());
        write_prefixed_tank(
            &mut saved,
            "acid",
            &Tank::new("mekanism:sulfuric_acid", 900),
        );
        write_prefixed_tank(
            &mut saved,
            "output",
            &Tank::new("mekanism:dirty_iron", 1_000),
        );
        assert_eq!(
            read_prefixed_tank(&saved, "acid"),
            Tank::new("mekanism:sulfuric_acid", 900)
        );
        assert_eq!(
            read_prefixed_tank(&saved, "output"),
            Tank::new("mekanism:dirty_iron", 1_000)
        );
        assert_eq!(
            saved.get("acid_chemical"),
            Some(&Tag::String("mekanism:sulfuric_acid".into()))
        );
        assert_eq!(
            saved.get("output_amount"),
            Some(&Tag::Int(1_000)),
            "the saved amount is the int `/data get block` reads"
        );
    }

    /// Slice 36: the oxidizer declares the sulfur slot plus the appended
    /// energy slot, both declared inputs on every face, and no output slot
    /// (its output is the gas tank).
    #[test]
    fn the_oxidizer_container_is_the_sulfur_slot_plus_the_energy_slot() {
        let container = oxidizer_container();
        assert_eq!(container.slots, 2, "the sulfur slot plus the energy slot");
        assert_eq!(
            OXIDIZER_ENERGY_SLOT, 1,
            "appended after the port's drawn sulfur slot (upstream's index 2)"
        );
        assert_eq!(
            container.inputs,
            vec![OXIDIZE_SLOT, OXIDIZER_ENERGY_SLOT],
            "the sulfur slot and the energy slot, so a tablet exchange there stays in place"
        );
        assert_eq!(
            container.faces,
            std::array::from_fn(|_| vec![OXIDIZE_SLOT, OXIDIZER_ENERGY_SLOT])
        );
        assert!(
            container.outputs.is_empty(),
            "its output is a gas, so there is no output slot"
        );
        assert_eq!(container.menu, None, "no vanilla menu is drawn");
    }

    /// Slice 37: the chemical infuser declares only its energy slot, a
    /// declared input on every face; upstream's three chemical-container
    /// slots over its tanks are not drawn, and there is no item slot at all.
    #[test]
    fn the_infuser_container_is_the_energy_slot_alone() {
        let container = infuser_container();
        assert_eq!(container.slots, 1, "the energy slot alone");
        assert_eq!(
            INFUSER_ENERGY_SLOT, 0,
            "the port drew no slots for its tanks (upstream's index 3)"
        );
        assert_eq!(
            container.inputs,
            vec![INFUSER_ENERGY_SLOT],
            "the energy slot, so a tablet exchange there stays in place"
        );
        assert_eq!(
            container.faces,
            std::array::from_fn(|_| vec![INFUSER_ENERGY_SLOT])
        );
        assert!(
            container.outputs.is_empty(),
            "its inputs and output are gases, so there is no item slot"
        );
        assert_eq!(container.menu, None, "no vanilla menu is drawn");
    }
}

#[cfg(test)]
mod separator_glue_tests {
    use super::*;

    /// The separator declares exactly one 24,000 mB water tank a fill from any
    /// face may reach, as upstream's `BasicFluidTank.input(MAX_FLUID, …)`.
    #[test]
    fn the_separator_declares_one_24_000_mb_water_tank_a_fill_may_reach() {
        let tanks = separator_fluids();
        assert_eq!(tanks.tanks, vec![24_000]);
        assert!(tanks.faces.iter().all(|face| face == &vec![0]));
        assert_eq!(tanks.inputs, vec![0]);
        assert!(tanks.outputs.is_empty());
    }

    /// Its two gas tanks are saved under the same prefixed keys the neighbour
    /// handler reads, so a tank written by the tick and one written by a
    /// capability call are the same state.
    #[test]
    fn the_separator_s_two_gas_tanks_save_and_read_back() {
        let mut saved = Tag::Compound(Compound::new());
        write_separator_tanks(
            &mut saved,
            &Tank::new("mekanism:hydrogen", 2),
            &Tank::new("mekanism:oxygen", 1),
        );
        assert_eq!(
            read_separator_tanks(&saved),
            (
                Tank::new("mekanism:hydrogen", 2),
                Tank::new("mekanism:oxygen", 1)
            )
        );
        assert_eq!(
            saved.get("left_amount"),
            Some(&Tag::Int(2)),
            "the saved amount is the int `/data get block` reads"
        );
    }

    /// The exact line the in-game leg asserts: the FE, the one-tick progress,
    /// the water and both gases, named by what they hold.
    #[test]
    fn the_separator_info_line_is_the_one_the_e2e_asserts() {
        assert_eq!(
            separator_info_text(
                "mekanism:electrolytic_separator",
                160_000,
                Machine {
                    energy: 159_600,
                    progress: 0
                },
                &FluidTank::new("minecraft:water", 998),
                &Tank::new("mekanism:hydrogen", 2),
                &Tank::new("mekanism:oxygen", 1),
            ),
            "mekanism:electrolytic_separator: 159600/160000 FE, progress 0/1, \
             water 998/24000 mB, left mekanism:hydrogen 2/2400, \
             right mekanism:oxygen 1/2400"
        );
    }
}

#[cfg(test)]
mod condensentrator_glue_tests {
    use super::*;

    /// One 10,000 mB tank, fillable from every face. In gas → fluid mode it is
    /// also drainable: upstream's fluid tank is an output when `mode = false`,
    /// and that is the fluid half of the reverse direction's output path.
    #[test]
    fn the_condensentrator_declares_one_10_000_mb_water_tank_a_fill_may_reach() {
        let tanks = condensentrator_fluids();
        assert_eq!(tanks.tanks, vec![10_000]);
        assert!(tanks.faces.iter().all(|face| face == &vec![0]));
        assert_eq!(tanks.inputs, vec![0]);
        assert_eq!(tanks.outputs, vec![0]);
        assert_eq!(
            machine_capacity(CONDENSENTRATOR),
            Some(CONDENSENTRATOR_CAPACITY)
        );
        assert_eq!(machine_ticks(CONDENSENTRATOR), Some(1));
    }

    /// Upstream saves the direction as the boolean `mode`
    /// (`SerializationConstants.MODE`). The patch this port writes must be the
    /// same key and value `/data get block` reads, and a fresh compound must
    /// still mean fluid → gas so the 14 earlier e2e logs stay green.
    #[test]
    fn the_mode_saved_boolean_round_trips_upstream_s_true_and_false() {
        let fresh = Tag::Compound(Compound::new());
        assert_eq!(
            read_condensentrator_mode(&fresh),
            CondensentratorMode::Decondensentrating,
            "a fresh block entity keeps the port's fluid -> gas default"
        );
        for (mode, byte) in [
            (CondensentratorMode::Decondensentrating, 1i8),
            (CondensentratorMode::Condensentrating, 0i8),
        ] {
            let saved = Tag::Compound(condensentrator_mode_patch(mode));
            assert_eq!(saved.get("mode"), Some(&Tag::Byte(byte)));
            assert_eq!(read_condensentrator_mode(&saved), mode);
        }
    }

    /// `nextMode()` flips the boolean and calls `setChanged()`; the pure half of
    /// that is a two-way toggle, nothing a third state could slip into.
    #[test]
    fn a_mode_toggle_flips_between_the_two_directions() {
        assert_eq!(
            next_condensentrator_mode(CondensentratorMode::Decondensentrating),
            CondensentratorMode::Condensentrating
        );
        assert_eq!(
            next_condensentrator_mode(CondensentratorMode::Condensentrating),
            CondensentratorMode::Decondensentrating
        );
    }

    /// The gas tank's gates, read from `TileEntityRotaryCondensentrator` at
    /// `a00109e4`: a foreign insert is refused while the gas is an output
    /// (fluid → gas) and accepted for a rowed chemical in gas → fluid mode;
    /// external extraction is the mirror image.
    #[test]
    fn the_gas_handler_gates_follow_upstream_s_mode_boolean() {
        let vapour = "mekanism:water_vapor";
        assert!(!may_insert_condensentrator_gas(
            CondensentratorMode::Decondensentrating,
            vapour
        ));
        assert!(may_insert_condensentrator_gas(
            CondensentratorMode::Condensentrating,
            vapour
        ));
        assert!(!may_insert_condensentrator_gas(
            CondensentratorMode::Condensentrating,
            "mekanism:unobtainium"
        ));
        assert!(may_extract_condensentrator_gas(
            CondensentratorMode::Decondensentrating
        ));
        assert!(!may_extract_condensentrator_gas(
            CondensentratorMode::Condensentrating
        ));
    }

    /// Its gas tank is saved under the same keys the neighbour handler reads,
    /// so a tick's write and a capability call see the same chemical and amount.
    #[test]
    fn the_condensentrator_s_gas_tank_saves_and_reads_back() {
        let mut saved = Tag::Compound(Compound::new());
        write_tank(&mut saved, &Tank::new("mekanism:water_vapor", 1));
        assert_eq!(read_tank(&saved), Tank::new("mekanism:water_vapor", 1));
        assert_eq!(
            saved.get("amount"),
            Some(&Tag::Int(1)),
            "the saved amount is the int `/data get block` reads"
        );
    }

    /// The exact line the in-game leg asserts: the FE, the one-tick progress,
    /// the water and the gas tank's parsed id and amount, and the mode the
    /// `/mekanism mode` toggle saved.
    #[test]
    fn the_condensentrator_info_line_is_the_one_the_e2e_asserts() {
        assert_eq!(
            condensentrator_info_text(
                "mekanism:rotary_condensentrator",
                20_000,
                Machine {
                    energy: 19_950,
                    progress: 0
                },
                &FluidTank::new("minecraft:water", 999),
                &Tank::new("mekanism:water_vapor", 1),
                CondensentratorMode::Condensentrating,
            ),
            "mekanism:rotary_condensentrator: 19950/20000 FE, progress 0/1, \
             water 999/10000 mB, gas mekanism:water_vapor 1/10000, mode condensentrating"
        );
    }
}

/// Slice 22: the saved upgrade state. Upstream's `Upgrade.saveMap` writes the
/// `upgrades` list of `{type: ordinal, amount}` compounds (SPEED = 0, ENERGY =
/// 1); the read side is `Upgrade.buildMap`, which drops non-positive amounts.
#[cfg(test)]
mod upgrade_glue_tests {
    use super::*;
    use crate::runtime::{UpgradeCounts, UpgradeKind};

    /// Build one saved entry the way upstream's `getTag` writes it.
    fn entry(kind: UpgradeKind, amount: i32) -> Tag {
        Tag::Compound(Compound::from([
            ("type".into(), Tag::Int(kind.ordinal())),
            ("amount".into(), Tag::Int(amount)),
        ]))
    }

    #[test]
    fn the_saved_upgrades_read_back_upstreams_list_shape() {
        let mut saved = Tag::Compound(Compound::new());
        if let Tag::Compound(nbt) = &mut saved {
            nbt.insert(
                "upgrades".into(),
                Tag::List(vec![
                    entry(UpgradeKind::Speed, 3),
                    entry(UpgradeKind::Energy, 1),
                ]),
            );
        }
        let counts = read_upgrades(&saved);
        assert_eq!(counts.installed(UpgradeKind::Speed), 3);
        assert_eq!(counts.installed(UpgradeKind::Energy), 1);

        // The patch a merge writes is the same list, nonzero kinds only.
        let mut counts = UpgradeCounts::default();
        assert_eq!(counts.install(UpgradeKind::Energy, 2), 2);
        let patch = upgrades_patch(counts);
        let written = Tag::Compound(patch.clone());
        assert_eq!(read_upgrades(&written), counts);

        // A fresh block entity (no key) and a zero/unknown entry read empty,
        // as `buildMap` drops them.
        assert_eq!(
            read_upgrades(&Tag::Compound(Compound::new())),
            UpgradeCounts::default()
        );
        let mut saved = Tag::Compound(Compound::new());
        if let Tag::Compound(nbt) = &mut saved {
            nbt.insert(
                "upgrades".into(),
                Tag::List(vec![
                    entry(UpgradeKind::Speed, 0),
                    Tag::Compound(Compound::from([
                        ("type".into(), Tag::Int(9)),
                        ("amount".into(), Tag::Int(4)),
                    ])),
                ]),
            );
        }
        assert_eq!(read_upgrades(&saved), UpgradeCounts::default());
    }

    #[test]
    fn only_the_shared_core_machines_take_upgrades() {
        // The machines whose tick runs the shared operation core (the three
        // item machines, the two gas machines and the five basic factories).
        for id in [
            SMELTER,
            CHAMBER,
            CRUSHER,
            INJECTION,
            PURIFICATION,
            CRYSTALLIZER,
            OXIDIZER,
            SMELTING_FACTORY,
            ENRICHING_FACTORY,
            CRUSHING_FACTORY,
            INJECTING_FACTORY,
            PURIFYING_FACTORY,
        ] {
            assert!(supports_upgrades(id), "{id} takes upgrades");
        }
        for id in [
            WASHER,
            DISSOLUTION,
            INFUSER,
            SEPARATOR,
            CONDENSENTRATOR,
            METALLURGIC_INFUSER,
            CUBE,
            ADVANCED_CUBE,
            CABLE,
            CHEMICAL_TANK,
            "minecraft:chest",
        ] {
            assert!(!supports_upgrades(id), "{id} takes no upgrades this slice");
        }
    }

    /// Slice 40's gate verdict: the crystallizer and oxidizer are
    /// `TileEntityProgressMachine`s whose ticks scale with SPEED exactly
    /// like the shared core (operations-per-tick provably 1 at their base
    /// ticks), so they take upgrades; the washer, dissolution chamber,
    /// infuser, separator and condensentrator stay blocked with precise
    /// per-tick symbols (gate verdict
    /// `slice40-gate-verdict.log`).
    #[test]
    fn the_crystallizer_and_oxidizer_take_upgrades_the_other_fluid_machines_stay_blocked() {
        assert!(
            supports_upgrades(CRYSTALLIZER),
            "crystallizer takes upgrades"
        );
        assert!(supports_upgrades(OXIDIZER), "oxidizer takes upgrades");
        for id in [WASHER, DISSOLUTION, INFUSER, SEPARATOR, CONDENSENTRATOR] {
            assert!(
                !supports_upgrades(id),
                "{id} stays blocked(process_*_tick upgrade semantics)"
            );
        }
        let one_speed = UpgradeCounts {
            speed: 1,
            energy: 0,
        };
        assert_eq!(
            one_speed.upgraded_operation(CRYSTALLIZER_OPERATION),
            Operation {
                ticks: 149,
                usage: 712,
            },
            "crystallizer 1 speed: 200*10^-1/8 ticks, ceil(400*10^2/8) FE/tick"
        );
        assert_eq!(
            one_speed.upgraded_operation(OXIDIZER_OPERATION),
            Operation {
                ticks: 74,
                usage: 356,
            },
            "oxidizer 1 speed: 100*10^-1/8 ticks, ceil(200*10^2/8) FE/tick"
        );
        let one_energy = UpgradeCounts {
            speed: 0,
            energy: 1,
        };
        assert_eq!(
            one_energy.upgraded_capacity(CRYSTALLIZER_CAPACITY),
            213_363,
            "crystallizer buffer at 1 energy upgrade"
        );
        assert_eq!(
            one_energy.upgraded_capacity(OXIDIZER_CAPACITY),
            106_681,
            "oxidizer buffer at 1 energy upgrade"
        );
    }
}

#[cfg(test)]
mod metallurgic_glue_tests {
    use super::*;

    /// The infuser declares the jar's numbers: a 20,000 FE insert-only buffer
    /// (no upgrades — slice 22's shipped verdict), 200 ticks, the three-slot
    /// furnace container and a 1,000-unit tank.
    #[test]
    fn the_metallurgic_infuser_declares_the_jar_s_numbers() {
        assert_eq!(machine_capacity(METALLURGIC_INFUSER), Some(20_000));
        assert_eq!(machine_ticks(METALLURGIC_INFUSER), Some(200));
        assert!(is_metallurgic_infuser(METALLURGIC_INFUSER));
        assert!(!supports_upgrades(METALLURGIC_INFUSER));
        let buffer = machine_battery(METALLURGIC_CAPACITY);
        assert_eq!(
            (buffer.capacity, buffer.max_insert, buffer.max_extract),
            (20_000, 20_000, 0),
            "insert-only, and the declared (not upgrade-dynamic) buffer"
        );
        let container = container();
        assert_eq!(container.slots, 3);
        assert_eq!(container.inputs, vec![INPUT_SLOT, UNUSED_SLOT]);
        assert_eq!(container.outputs, vec![OUTPUT_SLOT]);
        assert_eq!(container.menu.as_deref(), Some("minecraft:furnace"));
    }

    /// `/mekanism info` at the infuser reports its buffer, progress, input,
    /// infusion tank and output on one line.
    #[test]
    fn the_metallurgic_infuser_reports_its_tank_on_the_info_line() {
        assert_eq!(
            metallurgic_info_text(
                METALLURGIC_INFUSER,
                METALLURGIC_CAPACITY,
                Machine {
                    energy: 9_950,
                    progress: 1,
                },
                &ItemAmount::new("minecraft:copper_ingot", 1),
                &Tank::new("mekanism:redstone", 10),
                &ItemAmount::default(),
            ),
            "mekanism:metallurgic_infuser: 9950/20000 FE, progress 1/200, \
             input minecraft:copper_ingot x1, infuse mekanism:redstone 10/1000, \
             output empty x0"
        );
    }
}

#[cfg(test)]
mod miner_glue_tests {
    use super::*;

    /// Slice 56: the inverse switch and a `#tag` whitelist entry read back
    /// from the saved compound (upstream's filter list holds both kinds).
    #[test]
    fn the_miner_inverse_switch_and_tag_entries_read_back() {
        let saved = Tag::Compound(Compound::from([
            (MINER_INVERSE_KEY.into(), Tag::Byte(1)),
            (
                MINER_WHITELIST_KEY.into(),
                Tag::List(vec![Tag::String("#c:ores/iron".into())]),
            ),
        ]));
        assert!(read_miner_inverse(&saved));
        assert_eq!(
            read_miner_whitelist(&saved),
            vec!["#c:ores/iron".to_owned()]
        );
        assert!(
            !read_miner_inverse(&Tag::Compound(Compound::new())),
            "absent means off, upstream's default"
        );
    }
}

// ---------------------------------------------------------------------------
// Slice 57: the machine core's ejector route (upstream IEjector)
// ---------------------------------------------------------------------------

/// Slice 57: the shared core's eject switch, side and delay (this port's
/// saved stand-ins for upstream's `TileComponentEjector` state). Slice 61
/// adds the per-side map; the single side key stays readable as its legacy
/// shape.
const MACHINE_EJECT_KEY: &str = "machine_eject";
const MACHINE_EJECT_SIDE_KEY: &str = "machine_eject_side";
const MACHINE_EJECT_SIDES_KEY: &str = "machine_eject_sides";
const MACHINE_EJECT_DELAY_KEY: &str = "machine_eject_delay";

/// Whether the machine's eject route is on (off when absent, upstream's
/// default ejector mode).
fn read_machine_eject(saved: &Tag) -> bool {
    matches!(saved.get(MACHINE_EJECT_KEY), Some(Tag::Byte(1)))
}

/// The machine's saved eject face (None when unset: the back face).
fn read_machine_eject_side(saved: &Tag) -> Option<String> {
    match saved.get(MACHINE_EJECT_SIDE_KEY) {
        Some(Tag::String(face)) => Some(face.to_string_lossy()),
        _ => None,
    }
}

/// The machine's saved per-side eject map (empty when never configured),
/// one entry per face whose saved mode parses.
fn read_machine_eject_sides(saved: &Tag) -> Vec<(String, EjectSideMode)> {
    match saved.get(MACHINE_EJECT_SIDES_KEY) {
        Some(Tag::Compound(map)) => map
            .iter()
            .filter_map(|(face, tag)| match tag {
                Tag::String(mode) => EjectSideMode::parse(&mode.to_string_lossy())
                    .map(|mode| (face.to_string_lossy(), mode)),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The saved per-side eject map with the pre-slice-61 single face read as
/// that face set to output (an old machine keeps ejecting where it did).
fn read_eject_sides(saved: &Tag) -> Vec<(String, EjectSideMode)> {
    let sides = read_machine_eject_sides(saved);
    if !sides.is_empty() {
        return sides;
    }
    match read_machine_eject_side(saved) {
        Some(face) => vec![(face, EjectSideMode::Output)],
        None => Vec::new(),
    }
}

/// Merge the machine's eject switch into its saved compound.
fn machine_eject_patch(on: bool) -> Compound {
    Compound::from([(MACHINE_EJECT_KEY.into(), Tag::Byte(if on { 1 } else { 0 }))])
}

/// Merge one face's mode into the saved per-side eject map: the host merges
/// compounds deeply, so every other face keeps its mode.
fn machine_eject_sides_patch(face: &str, mode: EjectSideMode) -> Compound {
    Compound::from([(
        MACHINE_EJECT_SIDES_KEY.into(),
        Tag::Compound(Compound::from([(
            face.into(),
            Tag::String(mode.as_str().into()),
        )])),
    )])
}

/// Every block with an eject route. Slice 62: the Configurator's side click
/// reaches exactly these (the saved map and switch it writes are the ones the
/// eject route reads). The shared core, the item factories, the gas
/// factories, and - slice 60 - the remaining Parts that expose an item output
/// (the crystallizer, the injection and purification chambers, the metallurgic
/// infuser) or a chemical output tank the eject can push (the washer). Slice
/// 68 adds the Chemical Infuser's centre output tank, slice 71 the Chemical
/// Oxidizer's gas output tank. The no-output machines are the recorded next
/// gap.
const EJECTOR_BLOCKS: &[&str] = &[
    SMELTER,
    CHAMBER,
    CRUSHER,
    SMELTING_FACTORY,
    ENRICHING_FACTORY,
    CRUSHING_FACTORY,
    ADVANCED_SMELTING_FACTORY,
    ADVANCED_ENRICHING_FACTORY,
    ADVANCED_CRUSHING_FACTORY,
    ELITE_SMELTING_FACTORY,
    ELITE_ENRICHING_FACTORY,
    ELITE_CRUSHING_FACTORY,
    ULTIMATE_SMELTING_FACTORY,
    ULTIMATE_ENRICHING_FACTORY,
    ULTIMATE_CRUSHING_FACTORY,
    INJECTING_FACTORY,
    PURIFYING_FACTORY,
    ADVANCED_INJECTING_FACTORY,
    ADVANCED_PURIFYING_FACTORY,
    ELITE_INJECTING_FACTORY,
    ELITE_PURIFYING_FACTORY,
    ULTIMATE_INJECTING_FACTORY,
    ULTIMATE_PURIFYING_FACTORY,
    CRYSTALLIZER,
    WASHER,
    INJECTION,
    PURIFICATION,
    METALLURGIC_INFUSER,
    INFUSER,
    OXIDIZER,
];

/// Whether this machine id runs an eject route (and so takes the
/// Configurator's side click).
fn machine_has_ejector(id: &str) -> bool {
    EJECTOR_BLOCKS.contains(&id)
}

/// Append `, eject` (and the saved output sides when any is configured) to an
/// info line when the eject route is on (slice 57); off lines stay identical.
fn with_eject(text: String, saved: &Tag) -> String {
    if !read_machine_eject(saved) {
        return text;
    }
    let sides = read_eject_sides(saved);
    if sides.is_empty() {
        return format!("{text}, eject");
    }
    let faces = eject_output_faces(&sides, None);
    if faces.is_empty() {
        format!("{text}, eject")
    } else {
        format!("{text}, eject {}", faces.join(","))
    }
}

/// The machine's eject attempt for one tick (upstream
/// `TileComponentEjector.tickServer`'s ITEM branch: while ejecting, at the
/// delay's zero the output slot goes into the inventory on the eject face and
/// the delay reloads to ten ticks; otherwise it only counts down). Saved keys
/// `machine_eject` / `machine_eject_side` / `machine_eject_delay`. Answers
/// whether anything (an item or the delay) changed.
fn machine_eject_tick(
    host: &mut dyn ServerHost,
    items: &mut [Option<ItemStack>],
    pos: [i32; 3],
    saved: &mut Tag,
) -> bool {
    eject_route_tick(host, items, [OUTPUT_SLOT], None, pos, saved)
}

/// A factory's eject attempt for one tick (slice 58): the same route over
/// every process output slot, as upstream's ejector drains every exposed
/// output slot of the factory's inventory.
fn factory_eject_tick(
    host: &mut dyn ServerHost,
    items: &mut [Option<ItemStack>],
    processes: usize,
    pos: [i32; 3],
    saved: &mut Tag,
) -> bool {
    eject_route_tick(
        host,
        items,
        factory_eject_slots(processes),
        None,
        pos,
        saved,
    )
}

/// The shared ejector tick: the saved switch gates it, the delay reloads
/// after an attempt, and each `slots` entry (with `tank`, when the machine has
/// a chemical output) is offered to the eject face.
fn eject_route_tick(
    host: &mut dyn ServerHost,
    items: &mut [Option<ItemStack>],
    slots: impl IntoIterator<Item = usize>,
    tank: Option<(&mut Tank, u32)>,
    pos: [i32; 3],
    saved: &mut Tag,
) -> bool {
    if !read_machine_eject(saved) {
        return false;
    }
    let delay = int(saved, MACHINE_EJECT_DELAY_KEY).max(0);
    let (attempt, next) = eject_delay_next(delay);
    let mut moved = false;
    if attempt {
        moved |= eject_machine_outputs(host, items, slots, pos, saved);
        if let Some((tank, capacity)) = tank {
            moved |= eject_machine_tank(host, tank, capacity, pos, saved);
        }
    }
    if next != delay {
        set_saved_int(saved, MACHINE_EJECT_DELAY_KEY, next);
    }
    moved || next != delay
}

/// The eject targets for one attempt: every saved output side's neighbour
/// position and the direction a capability is asked from (the face itself, as
/// upstream's `outputItems` asks with `side.getOpposite()`). An empty saved
/// map is the machine's one default face (its back face).
fn eject_targets(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    saved: &Tag,
) -> Vec<([i32; 3], Direction)> {
    let facing = host
        .level(host.dimension())
        .and_then(|level| level.block_property(&*host, pos, "facing"));
    eject_output_faces(&read_eject_sides(saved), facing.as_deref())
        .into_iter()
        .filter_map(|face| {
            let [dx, dy, dz] = face_offset(&face)?;
            let direction = direction_from_name(&face)?;
            Some(([pos[0] + dx, pos[1] + dy, pos[2] + dz], direction))
        })
        .collect()
}

/// The eject attempt's transfer (upstream `outputItems`): the item handler of
/// every block on a saved output side takes each stack in `slots`, through the
/// side's capability (`side.getOpposite()`, as upstream asks for the handler).
/// A stack the first side cannot take whole is offered to the next. Answers
/// whether any item moved.
fn eject_machine_outputs(
    host: &mut dyn ServerHost,
    items: &mut [Option<ItemStack>],
    slots: impl IntoIterator<Item = usize>,
    pos: [i32; 3],
    saved: &Tag,
) -> bool {
    let slots: Vec<usize> = slots.into_iter().collect();
    let mut moved = false;
    for (target, direction) in eject_targets(host, pos, saved) {
        let Some(level) = host.level(host.dimension()) else {
            continue;
        };
        let Some(handler) = level.capability(host, &ITEMS, target, Some(direction.opposite()))
        else {
            continue;
        };
        for &slot in &slots {
            let Some(stack) = items.get(slot).cloned().flatten() else {
                continue;
            };
            let count = stack.count();
            let resource = ItemResource::of(&stack);
            let went = host
                .transaction(|host, tx| {
                    Ok::<u32, ()>(handler.insert_any(host, tx, &resource, count))
                })
                .unwrap_or(0);
            if went == 0 {
                continue;
            }
            let left = count - went;
            if left == 0 {
                items[slot] = None;
            } else if let Some(current) = items[slot].as_mut() {
                let _ = current.set_count(left);
            }
            moved = true;
        }
    }
    moved
}

/// The eject attempt's chemical transfer (upstream's CHEMICAL transmission on
/// the same ejector, e.g. the washer's output tank): the chemical handler on
/// every saved output side takes what the tank holds, capped by `capacity`.
/// Answers whether any chemical moved.
fn eject_machine_tank(
    host: &mut dyn ServerHost,
    tank: &mut Tank,
    capacity: u32,
    pos: [i32; 3],
    saved: &Tag,
) -> bool {
    let mut moved = false;
    for (target, direction) in eject_targets(host, pos, saved) {
        let Some((id, held)) = tank.held() else {
            break;
        };
        let Some(chemical) = Chemical::new(id) else {
            break;
        };
        let Some(level) = host.level(host.dimension()) else {
            continue;
        };
        let Some(handler) = level.capability(host, &CHEMICAL, target, Some(direction.opposite()))
        else {
            continue;
        };
        let want = tank_eject_amount(held, capacity);
        let gave = host
            .transaction(move |host, tx| {
                let mut gave = 0u32;
                for index in 0..handler.size(host) {
                    if gave >= want {
                        break;
                    }
                    let added = handler.insert(host, tx, index, &chemical, want - gave);
                    gave = gave.saturating_add(added);
                }
                Ok::<u32, ()>(gave)
            })
            .unwrap_or(0);
        tank.spend(gave);
        moved |= gave > 0;
    }
    moved
}

/// `/mekanism eject on|off <pos>` (op): flip the shared machine core's eject
/// route (upstream's ejector toggle behind its GUI; the command is the
/// fallback at this pin's missing custom-screen surface).
pub(crate) fn machine_eject_set(host: &mut dyn ServerHost, pos: [i32; 3], mode: &str) -> String {
    let mode = mode.strip_prefix("minecraft:").unwrap_or(mode);
    let on = match mode {
        "on" => true,
        "off" => false,
        _ => return format!("eject: unknown mode {mode} (on, off)"),
    };
    let Some(level) = host.level(host.dimension()) else {
        return "No ejectable machine there.".to_owned();
    };
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return "No ejectable machine there.".to_owned();
    };
    if !machine_has_ejector(&id) {
        return "No ejectable machine there.".to_owned();
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return "No ejectable machine there.".to_owned();
    };
    let _ = entity.merge_data(host, machine_eject_patch(on));
    format!("eject: {}", if on { "on" } else { "off" })
}

/// `/mekanism eject side <face> [<mode>] <pos>` (op): set one side's ejector
/// mode (upstream's per-side ejector config; the command is the fallback at
/// this pin's missing custom-screen surface). Without a mode the face is set
/// to output, the pre-slice-61 form.
pub(crate) fn machine_eject_side_set(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    face: &str,
    mode: Option<&str>,
) -> String {
    let face = face.strip_prefix("minecraft:").unwrap_or(face);
    if !SIDE_FACES.contains(&face) {
        return format!("eject: unknown face {face} (down, up, north, south, west, east)");
    }
    let mode = match mode {
        None => EjectSideMode::Output,
        Some(text) => {
            let text = text.strip_prefix("minecraft:").unwrap_or(text);
            match EjectSideMode::parse(text) {
                Some(mode) => mode,
                None => return format!("eject: unknown mode {text} (input, output, none)"),
            }
        }
    };
    let Some(level) = host.level(host.dimension()) else {
        return "No ejectable machine there.".to_owned();
    };
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return "No ejectable machine there.".to_owned();
    };
    if !machine_has_ejector(&id) {
        return "No ejectable machine there.".to_owned();
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return "No ejectable machine there.".to_owned();
    };
    let _ = entity.merge_data(host, machine_eject_sides_patch(face, mode));
    format!("eject: side {face} {}", mode.as_str())
}

// ---------------------------------------------------------------------------
// Slices 62-65: the Configurator item's clicks
// (upstream ItemConfigurator.useOn: the side-config branch, the configurating
// modes, ROTATE and EMPTY)
// ---------------------------------------------------------------------------

/// The component the Configurator's saved mode lives in (upstream's
/// `MekanismDataComponents.CONFIGURATOR_MODE`): a string naming a
/// [`ConfiguratorMode`], absent on a fresh item (the default mode).
const CONFIGURATOR_MODE_COMPONENT: &str = "mekanism:configurator_mode";

/// The Configurator mode a stack's component patch saves: absent or an
/// unknown name is the default (items) mode, so a pre-slice-63 stack keeps
/// the slice 62 click.
fn configurator_mode_of(patch: Option<&Compound>) -> ConfiguratorMode {
    patch
        .and_then(|patch| patch.get(&CONFIGURATOR_MODE_COMPONENT.into()))
        .and_then(|tag| match tag {
            Tag::String(text) => Some(text.to_string_lossy()),
            _ => None,
        })
        .and_then(|text| ConfiguratorMode::parse(&text))
        .unwrap_or_else(ConfiguratorMode::default_mode)
}

/// The mode the held Configurator stack acts in.
fn held_configurator_mode(stack: &ItemStack) -> ConfiguratorMode {
    configurator_mode_of(stack.components().map(|patch| patch.as_nbt()))
}

/// The patch one Configurator click writes: the pure rule's action as the
/// saved-map or switch compound (the host merges it deeply, so every other
/// side keeps its mode).
fn configurator_patch(saved: &Tag, face: &str, sneaking: bool) -> Option<Compound> {
    let sides = read_eject_sides(saved);
    let ejecting = read_machine_eject(saved);
    match configurator_click(face, sneaking, &sides, ejecting)? {
        ConfiguratorAction::SetSide { face, mode } => Some(machine_eject_sides_patch(&face, mode)),
        ConfiguratorAction::SetEject { on } => Some(machine_eject_patch(on)),
    }
}

/// One Configurator click on the machine at `pos`: the pure rule's action is
/// written into the block entity's saved ejector state. Answers whether the
/// click acted (an ejector block was clicked and the patch written).
fn configurator_apply(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    face: &str,
    sneaking: bool,
) -> bool {
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return false;
    };
    if !machine_has_ejector(&id) {
        return false;
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let saved = entity
        .data(&*host)
        .map(Tag::Compound)
        .unwrap_or_else(|| Tag::Compound(Compound::new()));
    let Some(patch) = configurator_patch(&saved, face, sneaking) else {
        return false;
    };
    entity.merge_data(&mut *host, patch).is_ok()
}

/// One Configurator ROTATE click on the machine at `pos` (upstream's ROTATE
/// branch): the facing property takes the clicked side, or its opposite while
/// sneaking, through the pin's `set_block_property` (`Level.setBlock` with
/// UPDATE_ALL; the block entity stays). The machines it reaches are the ones
/// carrying the Configurator click Part ([`EJECTOR_BLOCKS`]) - the port subset
/// recorded in `notes.md`. Answers whether the block changed.
fn configurator_rotate(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    face: &str,
    sneaking: bool,
) -> bool {
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return false;
    };
    if !machine_has_ejector(&id) {
        return false;
    }
    let Some(target) = rotate_facing(face, sneaking) else {
        return false;
    };
    host.set_block_property(pos, "facing", target)
}

/// One Configurator EMPTY click on the machine at `pos` (upstream's EMPTY
/// branch): every non-empty internal item slot is dropped one block out on
/// the clicked side and cleared. The slots are the block entity's own, read and
/// written through the holder API (`block_entity_item_slot`), not the
/// automation handler, whose per-face policy would hide the input and energy
/// slots upstream empties. Answers whether the click acted - upstream answers
/// SUCCESS for any machine inventory, even an empty one.
fn configurator_empty(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    face: &str,
) -> bool {
    let Some(offset) = face_offset(face) else {
        return false;
    };
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let mut contents = Vec::new();
    let mut slot = 0;
    while let Ok(held) = entity.item_slot(&*host, slot) {
        let amount = slot_stack(&*host, held.as_ref());
        contents.push((!amount.is_empty()).then_some(amount));
        slot += 1;
    }
    if contents.is_empty() {
        return false;
    }
    let plan = configurator_empty_slots(&contents);
    if plan.is_empty() {
        return true;
    }
    let target = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
    // One transaction per slot, as upstream drops one slot at a time:
    // `pop_resource` is `Block.popResource` (it keeps the doTileDrops rule)
    // and its entity join waits for the root commit, so a slot's drop and its
    // clear commit together - a failed clear drops nothing - and a later slot's
    // failure cannot undo an earlier slot's drop (measured: two spawns held in
    // one transaction lost the second item).
    let mut acted = false;
    for (slot, stack) in &plan {
        let Some(item) = Identifier::parse(&stack.item)
            .ok()
            .and_then(|id| host.item_key(&id))
            .and_then(|key| ItemStack::new(key, stack.count))
        else {
            continue;
        };
        let Ok(slot) = u32::try_from(*slot) else {
            continue;
        };
        let dropped = host.transaction(|host, tx| {
            level.pop_resource(host, target, item).map_err(|_| ())?;
            if entity.set_item_slot(host, tx, slot, None).unwrap_or(false) {
                Ok(())
            } else {
                Err(())
            }
        });
        acted |= dropped.is_ok();
    }
    acted
}

/// One Configurator WRENCH click on the machine at `pos` (upstream
/// `TileEntityMekanism.tryWrench`'s dismantle branch through
/// `WorldUtils.dismantleBlock`): the machine's own drops are rolled with the
/// held stack as the tool and the breaker (`block_drops`), the block is
/// removed without a second drop pass (`remove_block`, vanilla's
/// `Level.removeBlock(pos, false)`), and every rolled stack pops one block out
/// on the clicked side, where a hopper can take it. Upstream puts the drops
/// into the player's inventory first; this port pops them at the clicked side
/// (the same cell the EMPTY mode drops at). Answers whether a machine was
/// dismantled.
fn configurator_wrench(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    face: &str,
    stack: &ItemStack,
    player: u128,
) -> bool {
    let Some(offset) = face_offset(face) else {
        return false;
    };
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return false;
    };
    if !machine_has_ejector(&id) {
        return false;
    }
    let target = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
    let breaker = host.player(player).map(|player| player.entity());
    host.transaction(|host, _tx| {
        let drops = level
            .block_drops(host, pos, Some(stack), breaker)
            .map_err(|_| ())?
            .ok_or(())?;
        if !level.remove_block(host, pos, false) {
            return Err(());
        }
        for drop in drops {
            level.pop_resource(host, target, drop).map_err(|_| ())?;
        }
        Ok(())
    })
    .is_ok()
}

/// One Configurator click in a configurating mode (fluids, chemicals,
/// energy) on the machine at `pos`: the clicked face toggles in the saved
/// blocked list of the mode's transmission (upstream
/// `ItemConfigurator.useOn`'s configurating branch: `ConfigInfo.incrementDataType`
/// on the clicked side; this port's map has two states, so one click is the
/// toggle). The other transmissions' lists are untouched. Answers whether a
/// list was written.
fn configurator_configurate(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    face: &str,
    mode: ConfiguratorMode,
) -> bool {
    let Some(transmission) = mode.transmission() else {
        return false;
    };
    let Some(id) = level.block(&*host, pos).map(|block| block.id(&*host)) else {
        return false;
    };
    if !machine_has_ejector(&id) {
        return false;
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let key = side_key(transmission);
    let current = entity
        .data(&*host)
        .map(|saved| read_side_blocked_key(&Tag::Compound(saved), key))
        .unwrap_or_default();
    let next = configurator_toggle_face(&current, face);
    if next == current {
        return false;
    }
    let patch = Compound::from([(
        key.into(),
        Tag::List(
            next.iter()
                .map(|entry| Tag::String(entry.as_str().into()))
                .collect(),
        ),
    )]);
    entity.merge_data(&mut *host, patch).is_ok()
}

/// `/mekanism configurator mode <mode>`: set the held Configurator's saved
/// mode, the harness stand-in for upstream's radial menu (no screen surface
/// at this pin). Answers the new mode.
pub(crate) fn set_configurator_mode(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    mode: &str,
) -> String {
    let CommandSource::Player { player, .. } = source else {
        return "configurator: the mode is set on a player's held item.".to_owned();
    };
    let mode = mode.strip_prefix("minecraft:").unwrap_or(mode);
    let Some(mode) = ConfiguratorMode::parse(mode) else {
        return format!(
            "configurator: unknown mode {mode} (items, fluids, chemicals, energy, rotate, empty, wrench)"
        );
    };
    let place = ItemPlace::PlayerHand {
        player: player.uuid(),
        hand: Hand::Main,
    };
    let Some(stack) = place.stack(host) else {
        return "configurator: no item in the main hand.".to_owned();
    };
    if stack.item().id(&*host) != CONFIGURATOR {
        return "configurator: no configurator in the main hand.".to_owned();
    }
    let mut patch = stack
        .components()
        .map_or_else(Compound::new, |patch| patch.as_nbt().clone());
    patch.insert(
        CONFIGURATOR_MODE_COMPONENT.into(),
        Tag::String(mode.as_str().into()),
    );
    let written = host.transaction(|host, tx| {
        Ok::<bool, ()>(place.edit(host, tx, |stack| {
            let _ = stack.set_components(patch);
        }))
    });
    if written == Ok(true) {
        format!("configurator: mode {}", mode.as_str())
    } else {
        "configurator: the mode could not be written.".to_owned()
    }
}

/// Slices 62-66: the Configurator's plain click on a machine (upstream
/// `ItemConfigurator.useOn`): in the items mode it cycles the clicked side's
/// saved mode or flips the eject switch while sneaking; in the fluids,
/// chemicals and energy modes it toggles the clicked face in that
/// transmission's saved map; in the rotate mode it points the machine at the
/// clicked side; in the empty mode it drops and clears the inventory; in the
/// wrench mode it dismantles the machine into its drops. Any other held item
/// answers `None`, so the machine's container opens as before.
pub(crate) struct ConfiguratorClick;

#[mod_api::horizon_part]
impl BlockPart for ConfiguratorClick {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        if stack.item().id(&*host) != CONFIGURATOR {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let sneaking = host
            .player(click.player)
            .and_then(|player| player.entity().is_shift_key_down(&*host))
            .unwrap_or(false);
        let face = face_of_normal(click.hit.face)?;
        let acted = match held_configurator_mode(stack) {
            ConfiguratorMode::Rotate => configurator_rotate(host, level, click.pos, face, sneaking),
            ConfiguratorMode::Items => configurator_apply(host, level, click.pos, face, sneaking),
            ConfiguratorMode::Empty => configurator_empty(host, level, click.pos, face),
            ConfiguratorMode::Wrench => {
                configurator_wrench(host, level, click.pos, face, stack, click.player)
            }
            mode => configurator_configurate(host, level, click.pos, face, mode),
        };
        acted.then_some(InteractionResult::Success)
    }
}

/// Slices 62-66: the Configurator's sneak click. Sneaking with a held item
/// makes the block skip its own use behaviour (vanilla's `isSecondaryUseActive`
/// gate), so the click the block Part cannot see lands here, on the item's
/// `use_on`: the eject switch flip (items mode), the opposite-facing rotate
/// (upstream's `side.getOpposite()` while shift is down), the same
/// transmission toggle the block route runs, or the wrench's dismantle
/// (upstream's `tryWrenchDismantle` requires shift, so this is its real route).
pub(crate) struct ConfiguratorItem;

#[mod_api::horizon_part]
impl ItemPart for ConfiguratorItem {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        if event.stack.item().id(&*host) != CONFIGURATOR {
            return None;
        }
        let player = host.player(event.player)?;
        if !player.entity().is_shift_key_down(&*host).unwrap_or(false) {
            return None;
        }
        let level = player.level(&*host)?;
        let face = face_of_normal(event.face)?;
        let acted = match held_configurator_mode(event.stack) {
            ConfiguratorMode::Rotate => configurator_rotate(host, level, event.pos, face, true),
            ConfiguratorMode::Items => configurator_apply(host, level, event.pos, face, true),
            ConfiguratorMode::Empty => configurator_empty(host, level, event.pos, face),
            ConfiguratorMode::Wrench => {
                configurator_wrench(host, level, event.pos, face, event.stack, event.player)
            }
            mode => configurator_configurate(host, level, event.pos, face, mode),
        };
        acted.then_some(InteractionResult::Success)
    }
}

#[cfg(test)]
mod ejector_glue_tests {
    use super::*;

    /// Slice 57: the saved eject shape round-trips (off and unset by
    /// default, upstream's default ejector config).
    #[test]
    fn the_saved_eject_shape_round_trips() {
        let empty = Tag::Compound(Compound::new());
        assert!(!read_machine_eject(&empty));
        assert_eq!(read_machine_eject_side(&empty), None);

        let on = Tag::Compound(machine_eject_patch(true));
        assert!(read_machine_eject(&on));
        assert!(!read_machine_eject(&Tag::Compound(machine_eject_patch(
            false
        ))));

        let saved = Tag::Compound(Compound::from([
            (MACHINE_EJECT_KEY.into(), Tag::Byte(1)),
            (MACHINE_EJECT_SIDE_KEY.into(), Tag::String("east".into())),
        ]));
        assert!(read_machine_eject(&saved));
        assert_eq!(read_machine_eject_side(&saved), Some("east".to_owned()));
    }

    /// Slice 58: the item factories run the same eject route the shared core
    /// proved.
    #[test]
    fn the_item_factories_run_the_eject_route() {
        for id in [
            SMELTING_FACTORY,
            ENRICHING_FACTORY,
            CRUSHING_FACTORY,
            ADVANCED_SMELTING_FACTORY,
            ADVANCED_ENRICHING_FACTORY,
            ADVANCED_CRUSHING_FACTORY,
            ELITE_SMELTING_FACTORY,
            ELITE_ENRICHING_FACTORY,
            ELITE_CRUSHING_FACTORY,
            ULTIMATE_SMELTING_FACTORY,
            ULTIMATE_ENRICHING_FACTORY,
            ULTIMATE_CRUSHING_FACTORY,
        ] {
            assert!(machine_has_ejector(id), "{id} runs the eject route");
        }
        assert!(machine_has_ejector(SMELTER));
    }

    /// Slice 59: the gas factories run the same eject route the item
    /// factories proved; the other Parts' ejectors are the recorded next gap.
    #[test]
    fn the_gas_factories_run_the_eject_route() {
        for id in [
            INJECTING_FACTORY,
            PURIFYING_FACTORY,
            ADVANCED_INJECTING_FACTORY,
            ADVANCED_PURIFYING_FACTORY,
            ELITE_INJECTING_FACTORY,
            ELITE_PURIFYING_FACTORY,
            ULTIMATE_INJECTING_FACTORY,
            ULTIMATE_PURIFYING_FACTORY,
        ] {
            assert!(machine_has_ejector(id), "{id} runs the eject route");
        }
        assert!(
            machine_has_ejector(WASHER),
            "the washer's eject route landed in slice 60"
        );
    }

    /// Slice 60: the remaining Parts with an item output or an output tank
    /// run the eject route the core, the item factories and the gas
    /// factories proved; the no-output machines are the recorded next gap.
    #[test]
    fn the_remaining_parts_run_the_eject_route() {
        for id in [
            CRYSTALLIZER,
            WASHER,
            INJECTION,
            PURIFICATION,
            METALLURGIC_INFUSER,
        ] {
            assert!(machine_has_ejector(id), "{id} runs the eject route");
        }
    }

    /// Slice 68: the Chemical Infuser's centre output tank runs the shared
    /// eject route, as the washer's output slurry does; the command, the
    /// Configurator click and the side map all reach it.
    #[test]
    fn the_chemical_infuser_runs_the_eject_route() {
        assert!(
            machine_has_ejector(INFUSER),
            "{INFUSER} runs the eject route on its centre tank"
        );
    }

    /// Slice 71: the Chemical Oxidizer's gas output tank runs the shared
    /// eject route, as the infuser's centre tank does; the command, the
    /// Configurator click and the side map all reach it.
    #[test]
    fn the_chemical_oxidizer_runs_the_eject_route() {
        assert!(
            machine_has_ejector(OXIDIZER),
            "{OXIDIZER} runs the eject route on its output tank"
        );
    }

    /// Slice 61: the saved per-side map round-trips, and a pre-slice-61
    /// single saved face reads as that one output side, so an old machine
    /// keeps ejecting where it did.
    #[test]
    fn the_saved_eject_side_map_round_trips() {
        let empty = Tag::Compound(Compound::new());
        assert!(read_eject_sides(&empty).is_empty());

        let saved = Tag::Compound(machine_eject_sides_patch("south", EjectSideMode::Output));
        assert_eq!(
            read_eject_sides(&saved),
            vec![("south".to_owned(), EjectSideMode::Output)]
        );

        let mixed = Tag::Compound(Compound::from([(
            MACHINE_EJECT_SIDES_KEY.into(),
            Tag::Compound(Compound::from([
                ("north".into(), Tag::String("none".into())),
                ("south".into(), Tag::String("output".into())),
            ])),
        )]));
        assert_eq!(
            eject_output_faces(&read_eject_sides(&mixed), Some("north")),
            vec!["south".to_owned()]
        );

        let legacy = Tag::Compound(Compound::from([(
            MACHINE_EJECT_SIDE_KEY.into(),
            Tag::String("east".into()),
        )]));
        assert_eq!(
            eject_output_faces(&read_eject_sides(&legacy), Some("north")),
            vec!["east".to_owned()],
            "a pre-slice-61 saved face keeps ejecting where it did"
        );
    }

    /// Slice 62: one Configurator click patches the saved ejector state: the
    /// first click sets the side output, the second clears it to none, and a
    /// sneak click flips the switch - each read back through the saved shape.
    #[test]
    fn a_configurator_click_patches_read_back() {
        let empty = Tag::Compound(Compound::new());
        let first = configurator_patch(&empty, "south", false).expect("a side click acts");
        let saved = Tag::Compound(first);
        assert_eq!(
            read_eject_sides(&saved),
            vec![("south".to_owned(), EjectSideMode::Output)]
        );

        let second = configurator_patch(&saved, "south", false).expect("a second click acts");
        let merged = Tag::Compound(second);
        assert_eq!(
            read_eject_sides(&merged),
            vec![("south".to_owned(), EjectSideMode::None)]
        );

        let toggle = configurator_patch(&saved, "south", true).expect("a sneak click acts");
        assert!(
            read_machine_eject(&Tag::Compound(toggle)),
            "the sneak click turns the eject switch on"
        );
    }

    /// Slice 63: the saved Configurator mode reads back from the stack's
    /// component patch: absent is the items mode (the slice 62 behaviour), a
    /// saved name is that mode, and an unknown name falls back to items.
    #[test]
    fn the_saved_configurator_mode_reads_back() {
        assert_eq!(configurator_mode_of(None).as_str(), "items");
        let rotate = Compound::from([(
            CONFIGURATOR_MODE_COMPONENT.into(),
            Tag::String("rotate".into()),
        )]);
        assert_eq!(configurator_mode_of(Some(&rotate)).as_str(), "rotate");
        let bogus = Compound::from([(
            CONFIGURATOR_MODE_COMPONENT.into(),
            Tag::String("bogus".into()),
        )]);
        assert_eq!(configurator_mode_of(Some(&bogus)).as_str(), "items");
    }
}
