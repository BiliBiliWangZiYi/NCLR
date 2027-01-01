//! The package's glue: the block entity types and their declarations, the machine and tube
//! ticks, the neighbouring air handlers and the `/pneumaticcraft` harness commands.
//!
//! Every rule lives in [`crate::runtime`] (slice 1's FE/air pair, byte-identical to the retired
//! bundle's file) or [`crate::tubes`] (slice 2's network); this file reads the game, calls them
//! and writes the result back. Its tests pin what it *declares* (the two 100,000 FE buffers, the
//! tube block entity type over its three blocks), the saved compound's keys and types, the facing
//! rule that joins two machines, the `active` cadence, and the exact line `/pneumaticcraft info`
//! prints (the e2e parses it field by field).
//!
//! The retired `.hnmod` bundle read the game through `Game` and wrote a neighbour's compound
//! directly with `native_with_mod_block_entity`. Here a block entity's saved data is the
//! checked view the tick is handed (`event.entity.nbt`) for its **own** block, and a handle
//! (`host.block_entity(level, pos)` + `merge_data`) for a neighbour's: a ticked block entity is
//! out of the world for its own tick, so its own payload can only be written through the event.
use crate::assembly;
use crate::charging;
use crate::flow;
use crate::fluid_mixer;
use crate::gauge;
use crate::heat::{self, Exchanger};
use crate::junction::{self, Axis, Channel};
use crate::manometer;
use crate::overpressure::{self, Overpressure};
use crate::refinery;
use crate::regulator;
use crate::runtime::{
    AMBIENT_TEMPERATURE, CRITICAL_PRESSURE, ENERGY_CAPACITY, FluxCompressor, PneumaticDynamo,
    VOLUME_FLUX_COMPRESSOR, VOLUME_PNEUMATIC_DYNAMO, disperse, harness_ceiling, heat_efficiency,
    leak, pressure,
};
use crate::safety_valve;
use crate::thermal;
use crate::thermopneumatic;
use crate::tubes::{
    Handler, Side, Sides, Tube, disperse_to_lower, tube_leak, tube_leaks, visual_sides,
};
use crate::vortex;
use crate::wrench::rotated;
use mod_api::{
    self, BlockClick, BlockEntityEvent, BlockEntityPart, BlockEntityRef, BlockEntityTickEvent,
    BlockEntityTickReply, BlockEntityTicksEvent, BlockPart, BlockSignalEvent, BlockState,
    BlockUpdateFlags, Command, CommandArgumentValue, Compound, Direction, ENERGY,
    ExplosionInteraction, ExplosionSettings, FLUIDS, Flow, FluidResource, FluidStack, GameMode,
    Hand, Host, HostBlockStates, HostSide, HostTransaction, Identifier, InteractionResult,
    InventoryTickEvent, IsSignalSourceEvent, ItemPart, ItemStack, LevelHost, LevelRef, LevelSide,
    LevelTicksHost, LevelWriteHost, ModEnergyBuffer, ModFluidTanks, NeighborChangedEvent, NeighbourUpdate,
    OnItemUseFirstEvent, PlayerRef, RandomSource, Registrar, RegistrationContext,
    RunModCommandEvent, ServerHost, StateForPlacementEvent, Tag, Text, UseItemEvent,
    UseItemOnEvent,
};
// Slice 12's names: the station's container and slot, and the held stack's in-place edit.
use mod_api::{
    ComponentId, ItemEntityRef, ItemPlace, ItemResource, ModContainer, UseWithoutItemEvent,
};

/// The flux compressor block and its item (`ModBlocks.FLUX_COMPRESSOR`).
pub(crate) const FLUX: &str = "pneumaticcraft:flux_compressor";
/// The pneumatic dynamo block and its item (`ModBlocks.PNEUMATIC_DYNAMO`).
pub(crate) const DYNAMO: &str = "pneumaticcraft:pneumatic_dynamo";

/// The flux compressor's block entity type, in this mod's namespace.
const FLUX_TYPE: &str = "flux_compressor";
/// The pneumatic dynamo's block entity type.
const DYNAMO_TYPE: &str = "pneumatic_dynamo";
/// The three tubes share one block entity type: the volume and the tier come from the block id,
/// which the type's tick reads at its own position.
const TUBE_TYPE: &str = "pressure_tube";
/// The block ids that type covers (`ModBlocks.PRESSURE_TUBE` and its two upgrades).
const TUBE_BLOCKS: [&str; 3] = [
    "pressure_tube",
    "reinforced_pressure_tube",
    "advanced_pressure_tube",
];
/// The tube junction block and item (`ModBlocks.TUBE_JUNCTION`): two independent crossing
/// air handlers in one block entity.
pub(crate) const JUNCTION: &str = "pneumaticcraft:tube_junction";
/// The junction's block entity type (`ModBlockEntityTypes.TUBE_JUNCTION`).
const JUNCTION_TYPE: &str = "tube_junction";
/// The heat pipe block and item (`ModBlocks.HEAT_PIPE`): a heat exchanger
/// connected to every adjacent heat handler.
pub(crate) const HEAT_PIPE: &str = "pneumaticcraft:heat_pipe";
/// The heat sink block and item (`ModBlocks.HEAT_SINK`): a heat exchanger
/// attached to the block it faces, venting to the air.
pub(crate) const HEAT_SINK: &str = "pneumaticcraft:heat_sink";
/// The heat pipe's block entity type.
const HEAT_PIPE_TYPE: &str = "heat_pipe";
/// The heat sink's block entity type.
const HEAT_SINK_TYPE: &str = "heat_sink";
/// The vortex tube block and item (`ModBlocks.VORTEX_TUBE`): the air handler that splits
/// its air into a hot and a cold side.
pub(crate) const VORTEX: &str = "pneumaticcraft:vortex_tube";
/// The vortex tube's block entity type.
const VORTEX_TYPE: &str = "vortex_tube";
/// The thermal compressor block and item (`ModBlocks.THERMAL_COMPRESSOR`): the heat
/// system's other machine, turning a temperature difference into air.
pub(crate) const THERMAL: &str = "pneumaticcraft:thermal_compressor";
/// The thermal compressor's block entity type.
const THERMAL_TYPE: &str = "thermal_compressor";
/// The refinery controller block and item (`ModBlocks.REFINERY`): the input tank, the heat
/// exchanger and the work timer.
pub(crate) const REFINERY: &str = "pneumaticcraft:refinery";
/// The refinery output block and item (`ModBlocks.REFINERY_OUTPUT`): one output tank each,
/// stacked above the controller.
pub(crate) const REFINERY_OUTPUT: &str = "pneumaticcraft:refinery_output";
/// The controller's block entity type.
const REFINERY_TYPE: &str = "refinery";
/// The output's block entity type.
const REFINERY_OUTPUT_TYPE: &str = "refinery_output";
/// The controller's work timer (`RefineryControllerBlockEntity.workTimer`).
const KEY_WORK_TIMER: &str = "work_timer";
/// The output count of the previous tick (`prevOutputCount`): a change redistributes the
/// output tanks.
const KEY_PREV_OUTPUTS: &str = "prev_outputs";
/// The thermopneumatic processing plant block and item
/// (`ModBlocks.THERMOPNEUMATIC_PROCESSING_PLANT`).
pub(crate) const THERMO_PLANT: &str = "pneumaticcraft:thermopneumatic_processing_plant";
/// The plant's block entity type (`ModBlockEntityTypes.THERMOPNEUMATIC_PROCESSING_PLANT`).
const THERMO_PLANT_TYPE: &str = "thermopneumatic_processing_plant";
/// The plant's crafting progress (`craftingProgress`, a Java float).
const KEY_PROGRESS: &str = "crafting_progress";
/// The plant's fractional air (`airUsage`, a Java float).
const KEY_AIR_USAGE: &str = "air_usage";
/// The plant's input slot (`ThermoPlantBlockEntity.inputItemHandler`).
const PLANT_INPUT_SLOT: u32 = 0;
/// The plant's output slot (`outputItemHandler`).
const PLANT_OUTPUT_SLOT: u32 = 1;
/// The fluid mixer block and item (`ModBlocks.FLUID_MIXER`), slice 21.
pub(crate) const FLUID_MIXER: &str = "pneumaticcraft:fluid_mixer";
/// The mixer's block entity type (`ModBlockEntityTypes.FLUID_MIXER`).
const FLUID_MIXER_TYPE: &str = "fluid_mixer";
/// The mixer's one output slot (`FluidMixerBlockEntity.outputInv`).
const MIXER_OUTPUT_SLOT: u32 = 0;
/// The most items one slot holds (the pin validates the real maximum on writes).
const SLOT_LIMIT: u32 = 64;
/// The assembly controller block and item (`ModBlocks.ASSEMBLY_CONTROLLER`), slice 22.
pub(crate) const ASSEMBLY_CONTROLLER: &str = "pneumaticcraft:assembly_controller";
/// The assembly platform block and item (`ModBlocks.ASSEMBLY_PLATFORM`): the held stack.
pub(crate) const ASSEMBLY_PLATFORM: &str = "pneumaticcraft:assembly_platform";
/// The assembly drill block and item (`ModBlocks.ASSEMBLY_DRILL`).
pub(crate) const ASSEMBLY_DRILL: &str = "pneumaticcraft:assembly_drill";
/// The assembly laser block and item (`ModBlocks.ASSEMBLY_LASER`).
pub(crate) const ASSEMBLY_LASER: &str = "pneumaticcraft:assembly_laser";
/// The controller's block entity type.
const ASSEMBLY_CONTROLLER_TYPE: &str = "assembly_controller";
/// The platform's block entity type.
const ASSEMBLY_PLATFORM_TYPE: &str = "assembly_platform";
/// The drill's block entity type.
const ASSEMBLY_DRILL_TYPE: &str = "assembly_drill";
/// The laser's block entity type.
const ASSEMBLY_LASER_TYPE: &str = "assembly_laser";
/// The controller's one program slot (`AssemblyControllerBlockEntity.PROGRAM_SLOT`).
const PROGRAM_SLOT: u32 = 0;
/// The platform's one held-stack slot (`BaseItemStackHandler(this, 1)`).
const PLATFORM_SLOT: u32 = 0;
/// The controller's display text (`displayedText`, saved by upstream).
const KEY_ASSEMBLY_STATUS: &str = "assembly_status";
/// The drill's step (`drillStep`), its head speed and its on flag.
const KEY_DRILL_STEP: &str = "drill_step";
/// The drill head's saved speed.
const KEY_DRILL_SPEED: &str = "drill_speed";
/// Whether the drill head is on.
const KEY_DRILL_ON: &str = "drill_on";
/// The laser's step (`laserStep`) and its on flag.
const KEY_LASER_STEP: &str = "laser_step";
/// Whether the laser is firing.
const KEY_LASER_ON: &str = "laser_on";
/// The five saved arm angles (`angle0`..`angle4`, upstream's `EnumAngles` order).
const KEY_ANGLES: [&str; assembly::JOINTS] = ["angle0", "angle1", "angle2", "angle3", "angle4"];
/// The five saved arm targets (`targetAngle0`..`targetAngle4`).
const KEY_TARGET_ANGLES: [&str; assembly::JOINTS] = [
    "targetAngle0",
    "targetAngle1",
    "targetAngle2",
    "targetAngle3",
    "targetAngle4",
];
/// The saved `slowMode` flag.
const KEY_SLOW_MODE: &str = "slow_mode";

/// The air handler's saved amount (`AirHandler.Air` upstream).
const KEY_AIR: &str = "air";
/// The junction's second air handler's saved amount (`TubeJunctionBlockEntity` saves
/// `tube2Handler` under `tube2`; this port's flat shape keeps it beside `air`).
const KEY_AIR2: &str = "air2";
/// The FE buffer's amount: the int the engine's energy capability reads for a mod block.
const KEY_ENERGY: &str = "energy";
/// The heat exchanger's saved temperature, kelvin.
const KEY_TEMPERATURE: &str = "temperature";
/// The vortex tube's cold hull exchanger's saved temperature (`coldHeatExchanger`; the hot
/// one is the block's default, under [`KEY_TEMPERATURE`]).
const KEY_COLD_TEMPERATURE: &str = "cold_temperature";
/// The vortex tube's connecting exchanger's saved temperature (`connectingExchanger`).
const KEY_CONNECTOR_TEMPERATURE: &str = "connector_temperature";
/// The thermal compressor's four hull exchanger temperatures, one per side, in
/// upstream's array order (`side0`..`side3` are saved in `get2DDataValue` order:
/// south, west, north, east).
const KEY_HULL_TEMPERATURES: [&str; 4] = [
    "temperature_south",
    "temperature_west",
    "temperature_north",
    "temperature_east",
];
/// The thermal compressor's north/south connector's saved temperature (`connector1`).
const KEY_CONNECTOR_NS: &str = "connector_ns";
/// The thermal compressor's east/west connector's saved temperature (`connector2`).
const KEY_CONNECTOR_EW: &str = "connector_ew";
/// The X pair's air accumulator (`airGenerated[0]`, carried between ticks).
const KEY_AIR_GENERATED_X: &str = "air_generated_x";
/// The Z pair's air accumulator (`airGenerated[1]`).
const KEY_AIR_GENERATED_Z: &str = "air_generated_z";
/// The flux compressor's last 5-tick air rate (upstream's transient `airPerTick` field, kept so
/// the rate survives between ticks); the dynamo's last 20-tick one, as an int.
const KEY_AIR_RATE: &str = "air_rate";
/// The machine's last rate in FE a tick (`rfPerTick`).
const KEY_FE_RATE: &str = "fe_rate";
/// The whole-millibucket carry (upstream's transient `airBuffer`).
const KEY_AIR_BUFFER: &str = "air_buffer";
/// The tubes' wrench-closed sides, as a bitmask int (`PressureTubeBlockEntity.sidesClosed`
/// upstream; this port's flat shape keeps the same bits, [`Sides::to_bits`]).
const KEY_CLOSED_SIDES: &str = "closed_sides";
/// The air at the end of the previous handler tick (upstream's transient `prevAir` field): the
/// overpressure check fires only when the handler gained air since then. Upstream keeps it in
/// memory; this port rebuilds its block entity from the compound every tick, so it saves it
/// (the same reason `air_rate` is saved).
const KEY_PREV_AIR: &str = "prev_air";
/// The junction's second handler's previous air (each `MachineAirHandler` keeps its own
/// `prevAir`).
const KEY_PREV_AIR2: &str = "prev_air2";
/// The saved block entity data component: vanilla's `TypedEntityData` on an item, applied
/// when the item is placed (`BlockItem.updateCustomBlockEntityTag`).
const BLOCK_ENTITY_DATA: &str = "minecraft:block_entity_data";
/// The safety-valve tube module item (`ModItems.SAFETY_TUBE_MODULE`).
pub(crate) const SAFETY_VALVE: &str = "pneumaticcraft:safety_tube_module";
/// The pressure-gauge tube module item (`ModItems.PRESSURE_GAUGE_MODULE`).
pub(crate) const PRESSURE_GAUGE: &str = "pneumaticcraft:pressure_gauge_module";
/// The regulator tube module item (`ModItems.REGULATOR_TUBE_MODULE`).
pub(crate) const REGULATOR: &str = "pneumaticcraft:regulator_tube_module";
/// The flow-detector tube module item (`ModItems.FLOW_DETECTOR_MODULE`).
pub(crate) const FLOW_DETECTOR: &str = "pneumaticcraft:flow_detector_module";
/// The manometer item (`ModItems.MANOMETER`): the handheld gauge that reads a block's pressure.
pub(crate) const MANOMETER: &str = "pneumaticcraft:manometer";
/// The charging station block and item (`ModBlocks.CHARGING_STATION`): the first machine that
/// charges another item from its own air.
pub(crate) const CHARGING_STATION: &str = "pneumaticcraft:charging_station";
/// The charging station's block entity type.
const CHARGING_STATION_TYPE: &str = "charging_station";
/// The air canister item (`ModItems.AIR_CANISTER`): a portable air handler.
pub(crate) const AIR_CANISTER: &str = "pneumaticcraft:air_canister";
/// Upstream's registered item component (`ModDataComponents.AIR`). This port cannot register
/// a component of its own, so the value rides vanilla's [`CUSTOM_DATA`] under the same id.
const ITEM_AIR: &str = "pneumaticcraft:air";
/// Upstream's `ModDataComponents.CHARGING_MODE`, likewise on [`CUSTOM_DATA`].
const ITEM_CHARGE_MODE: &str = "pneumaticcraft:charging_mode";
/// The vanilla component a mod's own item data rides when it has no registered component.
const CUSTOM_DATA: &str = "minecraft:custom_data";
/// The charging station's one charge slot (`CHARGE_INVENTORY_INDEX`).
const CHARGE_SLOT: u32 = 0;
/// The first of the station's four upgrade slots: upstream's upgrade handler sits beside
/// the charge slot, and this port keeps both in the one container.
const UPGRADE_SLOT_START: u32 = 1;
/// The station's upgrade slot count (`ChargingStationBlockEntity`'s constructor passes 4).
const UPGRADE_SLOTS: u32 = 4;
/// The speed upgrade item (`ModUpgrades.SPEED`): each one multiplies a machine's speed.
pub(crate) const SPEED_UPGRADE: &str = "pneumaticcraft:speed_upgrade";
/// The dispenser upgrade item (`ModUpgrades.DISPENSER`): with one in an upgrade slot the
/// charging station charges the air items on the block above it.
pub(crate) const DISPENSER_UPGRADE: &str = "pneumaticcraft:dispenser_upgrade";
/// The tube sides carrying a safety valve, as a bitmask int (`PressureTubeBlockEntity`'s
/// module map, one module per side; this port has one set per module type).
const KEY_SAFETY_VALVE_SIDES: &str = "safety_valve_sides";
/// The tube sides carrying a pressure gauge, as a bitmask int.
const KEY_GAUGE_SIDES: &str = "pressure_gauge_sides";
/// The tube sides carrying a regulator, as a bitmask int (upstream allows one inline module).
const KEY_REGULATOR_SIDES: &str = "regulator_sides";
/// The tube sides carrying a flow detector, as a bitmask int (inline too: one per tube).
const KEY_FLOW_DETECTOR_SIDES: &str = "flow_detector_sides";
/// Whether the safety valve vented at the end of the previous tick (upstream's in-memory
/// `safetyLeaking`; saved for the same reason as `prev_air`).
const KEY_SAFETY_LEAKING: &str = "safety_leaking";
/// The pneumatic wrench item (`ModItems.PNEUMATIC_WRENCH`): right-clicking a tube with it
/// toggles the clicked side open/closed, as upstream's tooltip spells out; sneak-clicking
/// any PneumaticCraft block dismantles it.
pub(crate) const WRENCH: &str = "pneumaticcraft:pneumatic_wrench";
/// Upstream's block state (`PNCBlockStateProperties.ACTIVE`).
const PROP_ACTIVE: &str = "active";
/// Upstream's `directionProperty()`.
const PROP_FACING: &str = "facing";
/// The charging station's charge pad (`ChargingStationBlock.CHARGE_PAD`): true while a
/// dispenser upgrade is installed.
const PROP_CHARGE_PAD: &str = "charge_pad";
/// The junction's block state axis (`BlockStateProperties.AXIS`): the one axis no side
/// connects through.
const PROP_AXIS: &str = "axis";

/// Which slice-1 machine a block or a part belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Flux,
    Dynamo,
}

impl Kind {
    /// The machine a block id is, or `None` for anything else.
    pub(crate) fn of(id: &str) -> Option<Self> {
        match id {
            FLUX => Some(Self::Flux),
            DYNAMO => Some(Self::Dynamo),
            _ => None,
        }
    }

    /// The air handler's volume (`PneumaticValues.VOLUME_*`).
    pub(crate) fn volume(self) -> i32 {
        match self {
            Self::Flux => VOLUME_FLUX_COMPRESSOR,
            Self::Dynamo => VOLUME_PNEUMATIC_DYNAMO,
        }
    }

    /// The facing a machine has before anything sets the property: the block's default state.
    /// Both blocks declare `facing` with `north` as the default; a dynamo's coil is placed
    /// against the clicked face, and `north` is where 0.1.0's harness always saw it start.
    pub(crate) fn default_facing(self) -> Direction {
        match self {
            Self::Flux => Direction::North,
            Self::Dynamo => Direction::Up,
        }
    }

    /// Upstream's `ACTIVE` refresh cadence: `& 0x7` and `& 0xf`.
    pub(crate) fn active_mask(self) -> u64 {
        match self {
            Self::Flux => 0x7,
            Self::Dynamo => 0xf,
        }
    }

    /// The machine's heat exchanger thermal capacity (`FluxCompressorBlockEntity`
    /// sets 100; the dynamo keeps the registry default 1).
    pub(crate) fn heat_capacity(self) -> f64 {
        match self {
            Self::Flux => crate::runtime::COMPRESSOR_HEAT_CAPACITY,
            Self::Dynamo => crate::runtime::DYNAMO_HEAT_CAPACITY,
        }
    }
}

use std::sync::Mutex;

/// One write to a handler, held until the level's block entities have ticked.
///
/// A block entity's tick is handed the compound it started the tick with and writes it back when
/// the tick ends, so a write to it made *during* a tick is overwritten by that write-back:
/// upstream never has the problem because its handlers are live objects. Everything this mod
/// writes to another handler — a dispersion send, and the harness's `air`/`energy` setters — is
/// therefore queued here and applied in [`apply_pending`], after the tick pass, as a delta on the
/// handler's *current* air (which also makes two senders to one handler additive).
enum Pending {
    /// Add `air` mL to the handler at `pos`, under `key` (the junction has two handlers
    /// saved under different keys): the sender already took it out of its own.
    Send {
        level: LevelRef,
        pos: [i32; 3],
        key: &'static str,
        air: i32,
    },
    /// Set the handler's air (the harness's `/pneumaticcraft air`, already clamped).
    SetAir {
        level: LevelRef,
        pos: [i32; 3],
        air: i32,
    },
    /// Set the machine's FE buffer (the harness's `/pneumaticcraft energy`, already clamped).
    SetEnergy {
        level: LevelRef,
        pos: [i32; 3],
        energy: i32,
    },
    /// Add `delta` kelvin to the heat exchanger saved under `key` at `pos` (a heat
    /// exchange's other half; the sender already took it out of its own temperature).
    Heat {
        level: LevelRef,
        pos: [i32; 3],
        key: &'static str,
        delta: f64,
    },
    /// Set the fluid tank at `pos` (the refinery's output fill: the output's own tick
    /// would overwrite a direct write with the compound it started from).
    Tank {
        level: LevelRef,
        pos: [i32; 3],
        tank: refinery::Tank,
    },
    /// Merge `patch` into the saved compound at `pos` (the assembly controller
    /// starting a robot's step: a write to another block entity inside a tick is
    /// lost otherwise).
    Data {
        level: LevelRef,
        pos: [i32; 3],
        patch: Compound,
    },
    /// Set an item slot at `pos` (the assembly platform's held stack, written by the
    /// drill or the laser: the platform's own tick would overwrite a direct write).
    Slot {
        level: LevelRef,
        pos: [i32; 3],
        slot: u32,
        stack: Option<ItemStack>,
    },
}

static PENDING: Mutex<Vec<Pending>> = Mutex::new(Vec::new());

fn queue(pending: Pending) {
    if let Ok(mut queue) = PENDING.lock() {
        queue.push(pending);
    }
}

/// Queue `air` mL for the handler at `pos`, under its saved `key`.
fn send_air(level: LevelRef, pos: [i32; 3], key: &'static str, air: i32) {
    if air > 0 {
        queue(Pending::Send {
            level,
            pos,
            key,
            air,
        });
    }
}

/// Queue `delta` kelvin for the heat exchanger saved under `key` at `pos`.
fn send_heat(level: LevelRef, pos: [i32; 3], key: &'static str, delta: f64) {
    if delta != 0.0 {
        queue(Pending::Heat {
            level,
            pos,
            key,
            delta,
        });
    }
}

/// `level_tick_post`: apply this level's queued writes, in the order they were made.
///
/// Entries for another level stay queued for that level's own post-tick; entries whose level is
/// no longer open are dropped (their handlers are unreachable, as they are upstream when a level
/// unloads mid-tick).
pub(crate) fn apply_pending(side: mod_api::HostSide<'_>, level: LevelRef) {
    let mod_api::HostSide::Server(host) = side else {
        return;
    };
    let Ok(mut queue) = PENDING.lock() else {
        return;
    };
    let pending = std::mem::take(&mut *queue);
    let open = host.levels().list_levels();
    for entry in pending {
        let at = match &entry {
            Pending::Send { level, pos, .. }
            | Pending::SetAir { level, pos, .. }
            | Pending::SetEnergy { level, pos, .. }
            | Pending::Heat { level, pos, .. }
            | Pending::Tank { level, pos, .. }
            | Pending::Data { level, pos, .. }
            | Pending::Slot { level, pos, .. } => (*level, *pos),
        };
        if at.0 != level {
            if open.contains(&at.0) {
                queue.push(entry);
            }
            continue;
        }
        let Some(entity) = host.block_entity(level, at.1) else {
            continue;
        };
        let mut patch = Compound::new();
        match entry {
            Pending::Send { key, air, .. } => {
                let current = read_int(&entity.data(&*host).unwrap_or_default(), key);
                write_int(&mut patch, key, current.saturating_add(air));
            }
            Pending::SetAir { air, .. } => write_int(&mut patch, KEY_AIR, air),
            Pending::SetEnergy { energy, .. } => write_int(&mut patch, KEY_ENERGY, energy),
            Pending::Heat { key, delta, .. } => {
                let current = read_double(&entity.data(&*host).unwrap_or_default(), key)
                    .unwrap_or(AMBIENT_TEMPERATURE);
                write_double(
                    &mut patch,
                    key,
                    (current + delta).clamp(0.0, heat::MAX_TEMPERATURE),
                );
            }
            Pending::Tank { tank, .. } => set_tank(&mut patch, &tank),
            Pending::Data { patch: data, .. } => patch = data,
            Pending::Slot { slot, stack, .. } => {
                // Item slots are not part of the saved compound: the write is a
                // transaction on the entity's container, not a merge.
                let _ = host.transaction(|host, tx| -> Result<bool, ()> {
                    Ok(entity
                        .set_item_slot(host, tx, slot, stack.clone())
                        .unwrap_or(false))
                });
                continue;
            }
        }
        let _ = entity.merge_data(host, patch);
    }
}

/// The two tube module types this port carries: one item, one saved side set and one behaviour
/// each (upstream keeps whichever module was installed per side in one map).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Module {
    SafetyValve,
    PressureGauge,
    Regulator,
    FlowDetector,
}

impl Module {
    /// Every module type, in the order the detach search and the readout walk them.
    const ALL: [Self; 4] = [
        Self::SafetyValve,
        Self::PressureGauge,
        Self::Regulator,
        Self::FlowDetector,
    ];

    /// The module an item id is, or `None` for another item.
    fn of(item: &str) -> Option<Self> {
        match item {
            SAFETY_VALVE => Some(Self::SafetyValve),
            PRESSURE_GAUGE => Some(Self::PressureGauge),
            REGULATOR => Some(Self::Regulator),
            FLOW_DETECTOR => Some(Self::FlowDetector),
            _ => None,
        }
    }

    /// Its item id.
    fn item(self) -> &'static str {
        match self {
            Self::SafetyValve => SAFETY_VALVE,
            Self::PressureGauge => PRESSURE_GAUGE,
            Self::Regulator => REGULATOR,
            Self::FlowDetector => FLOW_DETECTOR,
        }
    }

    /// The compound key its sides are saved under.
    fn key(self) -> &'static str {
        match self {
            Self::SafetyValve => KEY_SAFETY_VALVE_SIDES,
            Self::PressureGauge => KEY_GAUGE_SIDES,
            Self::Regulator => KEY_REGULATOR_SIDES,
            Self::FlowDetector => KEY_FLOW_DETECTOR_SIDES,
        }
    }

    /// The name its feedback lines use.
    fn name(self) -> &'static str {
        match self {
            Self::SafetyValve => "safety valve",
            Self::PressureGauge => "pressure gauge",
            Self::Regulator => "regulator",
            Self::FlowDetector => "flow detector",
        }
    }

    /// Whether it sits in the tube's line (`AbstractTubeModule.isInline`): the regulator and
    /// the flow detector do, the safety valve and the gauge do not.
    fn is_inline(self) -> bool {
        matches!(self, Self::Regulator | Self::FlowDetector)
    }
}

/// One module family's published redstone: the sides carrying it and the level it emits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ModuleReading {
    sides: u8,
    level: i32,
}

/// What a tube's emitting modules last published, one reading per family (the gauge is a
/// stub module, the flow detector inline; upstream keeps one level per installed module).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ModuleReadings {
    gauge: ModuleReading,
    flow: ModuleReading,
}

/// The published table's key: the dimension id and the tube's position.
type ModuleKey = (String, [i32; 3]);

/// What the tube ticks last computed for `block_signal`, which is handed no level handle and
/// no block entity: `(dimension id, pos)` -> the emitting modules' readings. The tube's own
/// tick publishes it, the way `morered` publishes its wire power, and the signal hooks read
/// it back from a `&dyn LevelHost`.
static MODULE_SIGNALS: Mutex<Vec<(ModuleKey, ModuleReadings)>> = Mutex::new(Vec::new());

/// Publish a tube's module readings; true when what a side reads changed (or is new).
fn publish_signals(dimension: &str, pos: [i32; 3], readings: ModuleReadings) -> bool {
    let Ok(mut table) = MODULE_SIGNALS.lock() else {
        return false;
    };
    if let Some((_, entry)) = table
        .iter_mut()
        .find(|(at, _)| at.0 == dimension && at.1 == pos)
    {
        let changed = *entry != readings;
        *entry = readings;
        changed
    } else {
        table.push(((dimension.to_owned(), pos), readings));
        true
    }
}

/// Drop one module family's published reading (its module was detached).
fn forget_module(dimension: &str, pos: [i32; 3], module: Module) {
    let Ok(mut table) = MODULE_SIGNALS.lock() else {
        return;
    };
    let Some((_, readings)) = table
        .iter_mut()
        .find(|(at, _)| at.0 == dimension && at.1 == pos)
    else {
        return;
    };
    match module {
        Module::PressureGauge => readings.gauge = ModuleReading::default(),
        Module::FlowDetector => readings.flow = ModuleReading::default(),
        Module::SafetyValve | Module::Regulator => {}
    }
}

/// Drop a tube's published readings (the tube was dismantled).
fn forget_signals(dimension: &str, pos: [i32; 3]) {
    if let Ok(mut table) = MODULE_SIGNALS.lock() {
        table.retain(|(at, _)| !(at.0 == dimension && at.1 == pos));
    }
}

/// The readings a tube last published.
fn signals_at(dimension: &str, pos: [i32; 3]) -> ModuleReadings {
    MODULE_SIGNALS
        .lock()
        .ok()
        .and_then(|table| {
            table
                .iter()
                .find(|(at, _)| at.0 == dimension && at.1 == pos)
                .map(|(_, readings)| *readings)
        })
        .unwrap_or_default()
}

/// The published redstone table's key: the dimension id and the tube's position.
type RedstoneKey = (String, [i32; 3]);

/// The best redstone signal each tube last received: key -> 0..15.
///
/// The regulator's threshold reads it, and only a `neighbor_changed` hook is handed a
/// host with the signal reads (`LevelWriteHost`), so that hook publishes here and the
/// tube's own tick reads it back. Same pattern as [`MODULE_SIGNALS`], the other direction.
static REDSTONE_LEVELS: Mutex<Vec<(RedstoneKey, i32)>> = Mutex::new(Vec::new());

/// Record the signal a tube receives now, clamped to 0..15.
fn publish_redstone(dimension: &str, pos: [i32; 3], level: i32) {
    let Ok(mut table) = REDSTONE_LEVELS.lock() else {
        return;
    };
    let level = level.clamp(0, 15);
    if let Some((_, entry)) = table
        .iter_mut()
        .find(|(at, _)| at.0 == dimension && at.1 == pos)
    {
        *entry = level;
    } else {
        table.push(((dimension.to_owned(), pos), level));
    }
}

/// The signal a tube last received, 0 when its neighbours never changed since it loaded.
fn redstone_at(dimension: &str, pos: [i32; 3]) -> i32 {
    REDSTONE_LEVELS
        .lock()
        .ok()
        .and_then(|table| {
            table
                .iter()
                .find(|(at, _)| at.0 == dimension && at.1 == pos)
                .map(|(_, level)| *level)
        })
        .unwrap_or(0)
}

/// Drop a tube's published redstone level (it was dismantled).
fn forget_redstone(dimension: &str, pos: [i32; 3]) {
    if let Ok(mut table) = REDSTONE_LEVELS.lock() {
        table.retain(|(at, _)| !(at.0 == dimension && at.1 == pos));
    }
}

/// Which assembly machine a block is (upstream's `IAssemblyMachine` types plus the
/// controller, which is the system's seeker).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AssemblyKind {
    Controller,
    Platform,
    Drill,
    Laser,
}

impl AssemblyKind {
    /// The assembly machine a block id is, or `None` for anything else.
    fn of(id: &str) -> Option<Self> {
        match id {
            ASSEMBLY_CONTROLLER => Some(Self::Controller),
            ASSEMBLY_PLATFORM => Some(Self::Platform),
            ASSEMBLY_DRILL => Some(Self::Drill),
            ASSEMBLY_LASER => Some(Self::Laser),
            _ => None,
        }
    }

    /// The air handler's volume: only the controller has one.
    fn volume(self) -> i32 {
        match self {
            Self::Controller => assembly::CONTROLLER_VOLUME,
            Self::Platform | Self::Drill | Self::Laser => 0,
        }
    }
}

/// What stands at a position, as a pressure connection sees it: one of slice 1's machines, one
/// of slice 2's tubes, slice 10's tube junction (two handlers in one block entity), slice
/// 12's charging station or slice 17's vortex tube.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HandlerKind {
    Machine(Kind),
    Tube(Tube),
    Junction,
    Station,
    Vortex,
    Thermal,
    Refinery,
    RefineryOutput,
    ThermoPlant,
    FluidMixer,
    Assembly(AssemblyKind),
}

impl HandlerKind {
    /// The handler a block id is, or `None` for anything else.
    fn of(id: &str) -> Option<Self> {
        Kind::of(id)
            .map(Self::Machine)
            .or_else(|| Tube::of(id).map(Self::Tube))
            .or_else(|| (id == JUNCTION).then_some(Self::Junction))
            .or_else(|| (id == CHARGING_STATION).then_some(Self::Station))
            .or_else(|| (id == VORTEX).then_some(Self::Vortex))
            .or_else(|| (id == THERMAL).then_some(Self::Thermal))
            .or_else(|| (id == REFINERY).then_some(Self::Refinery))
            .or_else(|| (id == REFINERY_OUTPUT).then_some(Self::RefineryOutput))
            .or_else(|| (id == THERMO_PLANT).then_some(Self::ThermoPlant))
            .or_else(|| (id == FLUID_MIXER).then_some(Self::FluidMixer))
            .or_else(|| AssemblyKind::of(id).map(Self::Assembly))
    }

    /// The air handler's volume (`PneumaticValues.VOLUME_*`); the refinery blocks hold
    /// fluid, not air, so they have none.
    fn volume(self) -> i32 {
        match self {
            Self::Machine(kind) => kind.volume(),
            Self::Tube(tube) => tube.volume(),
            Self::Junction => junction::VOLUME,
            Self::Station => charging::CHARGING_STATION_VOLUME,
            Self::Vortex => vortex::VOLUME,
            Self::Thermal => thermal::VOLUME,
            Self::Refinery | Self::RefineryOutput => 0,
            Self::ThermoPlant => thermopneumatic::VOLUME,
            Self::FluidMixer => fluid_mixer::VOLUME,
            Self::Assembly(kind) => kind.volume(),
        }
    }
}

// ---------------------------------------------------------------------------
// Declarations (registration phase)
// ---------------------------------------------------------------------------

/// Declare the block families: a block entity type each, the machines' FE buffers, and the Parts
/// that tick them.
///
/// A declaration is keyed by the block, not written into a shared output, so the retired
/// `block_entity_energy` hook's "leave a foreign block's entry alone" hazard cannot recur.
pub(crate) fn declare(registrar: &mut dyn Registrar, context: &RegistrationContext) {
    let flux = registrar.block_key(FLUX);
    registrar.block_energy(&flux, battery());
    let dynamo = registrar.block_key(DYNAMO);
    registrar.block_energy(&dynamo, battery());

    let flux_type = registrar
        .block_entity_type(FLUX_TYPE)
        .blocks(&[FLUX_TYPE])
        .build();
    let dynamo_type = registrar
        .block_entity_type(DYNAMO_TYPE)
        .blocks(&[DYNAMO_TYPE])
        .build();
    // One type for the three tubes: their volume and tier are the block's, not the entity's.
    let tube_type = registrar
        .block_entity_type(TUBE_TYPE)
        .blocks(&TUBE_BLOCKS)
        .build();
    // The junction is its own type: one block, one block entity holding two handlers.
    let junction_type = registrar
        .block_entity_type(JUNCTION_TYPE)
        .blocks(&[JUNCTION_TYPE])
        .build();
    let junction_key = registrar.block_key(JUNCTION);
    registrar.block_part(junction_key, JunctionBlockPart);
    // The heat network's two blocks: a heat pipe (six connecting sides) and a
    // heat sink (a facing side plus its air exchanger).
    let heat_pipe_type = registrar
        .block_entity_type(HEAT_PIPE_TYPE)
        .blocks(&[HEAT_PIPE_TYPE])
        .build();
    let heat_sink_type = registrar
        .block_entity_type(HEAT_SINK_TYPE)
        .blocks(&[HEAT_SINK_TYPE])
        .build();
    let sink_key = registrar.block_key(HEAT_SINK);
    registrar.block_part(sink_key, HeatSinkBlockPart);
    if let Err(error) = registrar.block_entity_part(&heat_pipe_type, HeatPipePart) {
        context.refuse(&error.to_string());
    }
    if let Err(error) = registrar.block_entity_part(&heat_sink_type, HeatSinkPart) {
        context.refuse(&error.to_string());
    }
    // The vortex tube: one air handler and three heat exchangers in one block entity.
    let vortex_type = registrar
        .block_entity_type(VORTEX_TYPE)
        .blocks(&[VORTEX_TYPE])
        .build();
    if let Err(error) = registrar.block_entity_part(&vortex_type, VortexPart) {
        context.refuse(&error.to_string());
    }
    // The thermal compressor: an air handler and six heat exchangers (four hull sides
    // plus two connectors) in one block entity.
    let thermal_type = registrar
        .block_entity_type(THERMAL_TYPE)
        .blocks(&[THERMAL_TYPE])
        .build();
    if let Err(error) = registrar.block_entity_part(&thermal_type, ThermalPart) {
        context.refuse(&error.to_string());
    }
    // The refinery: a controller holding the input tank, and the output blocks stacked
    // above it. Both are fluid blocks (one 16,000 mB tank each) and heat exchangers.
    let refinery_type = registrar
        .block_entity_type(REFINERY_TYPE)
        .blocks(&[REFINERY_TYPE])
        .build();
    let refinery_output_type = registrar
        .block_entity_type(REFINERY_OUTPUT_TYPE)
        .blocks(&[REFINERY_OUTPUT_TYPE])
        .build();
    let refinery_key = registrar.block_key(REFINERY);
    registrar.block_fluids(&refinery_key, refinery_tanks());
    let refinery_output_key = registrar.block_key(REFINERY_OUTPUT);
    registrar.block_fluids(&refinery_output_key, refinery_tanks());
    if let Err(error) = registrar.block_entity_part(&refinery_type, RefineryPart) {
        context.refuse(&error.to_string());
    }
    if let Err(error) = registrar.block_entity_part(&refinery_output_type, RefineryOutputPart) {
        context.refuse(&error.to_string());
    }
    // The thermopneumatic processing plant: two 16,000 mB tanks (a fill reaches the
    // input tank, a drain leaves the output one), an input and an output item slot,
    // and one block entity carrying the heat exchanger and the air handler.
    let thermo_type = registrar
        .block_entity_type(THERMO_PLANT_TYPE)
        .blocks(&[THERMO_PLANT_TYPE])
        .build();
    let thermo_key = registrar.block_key(THERMO_PLANT);
    registrar.block_fluids(&thermo_key, plant_tanks());
    registrar.block_container(
        &thermo_key,
        ModContainer {
            // Upstream's wrapper: slot 0 takes items, slot 1 gives them.
            slots: 2,
            faces: std::array::from_fn(|_| {
                vec![PLANT_INPUT_SLOT as usize, PLANT_OUTPUT_SLOT as usize]
            }),
            inputs: vec![PLANT_INPUT_SLOT as usize],
            outputs: vec![PLANT_OUTPUT_SLOT as usize],
            menu: None,
            facing: None,
        },
    );
    if let Err(error) = registrar.block_entity_part(&thermo_type, ThermoPlantPart) {
        context.refuse(&error.to_string());
    }
    // The fluid mixer: three 16,000 mB tanks (two inputs a fill routes between, one
    // output a drain leaves), one output item slot, and one block entity holding the
    // air handler.
    let mixer_type = registrar
        .block_entity_type(FLUID_MIXER_TYPE)
        .blocks(&[FLUID_MIXER_TYPE])
        .build();
    let mixer_key = registrar.block_key(FLUID_MIXER);
    registrar.block_fluids(&mixer_key, fluid_mixer_tanks());
    registrar.block_container(
        &mixer_key,
        ModContainer {
            // Upstream's wrapper: the one output slot gives items, takes none.
            slots: (MIXER_OUTPUT_SLOT + 1) as usize,
            faces: std::array::from_fn(|_| vec![MIXER_OUTPUT_SLOT as usize]),
            inputs: Vec::new(),
            outputs: vec![MIXER_OUTPUT_SLOT as usize],
            menu: None,
            facing: None,
        },
    );
    if let Err(error) = registrar.block_entity_part(&mixer_type, FluidMixerPart) {
        context.refuse(&error.to_string());
    }
    // The assembly system: a controller (its air handler and program slot), a platform
    // (the held slot the robots work on) and the drill and laser (their arm cycles).
    let assembly_controller_type = registrar
        .block_entity_type(ASSEMBLY_CONTROLLER_TYPE)
        .blocks(&[ASSEMBLY_CONTROLLER_TYPE])
        .build();
    let assembly_platform_type = registrar
        .block_entity_type(ASSEMBLY_PLATFORM_TYPE)
        .blocks(&[ASSEMBLY_PLATFORM_TYPE])
        .build();
    let assembly_drill_type = registrar
        .block_entity_type(ASSEMBLY_DRILL_TYPE)
        .blocks(&[ASSEMBLY_DRILL_TYPE])
        .build();
    let assembly_laser_type = registrar
        .block_entity_type(ASSEMBLY_LASER_TYPE)
        .blocks(&[ASSEMBLY_LASER_TYPE])
        .build();
    let controller_key = registrar.block_key(ASSEMBLY_CONTROLLER);
    registrar.block_container(
        &controller_key,
        ModContainer {
            // One program slot; a program goes in and comes out here.
            slots: (PROGRAM_SLOT + 1) as usize,
            faces: std::array::from_fn(|_| vec![PROGRAM_SLOT as usize]),
            inputs: vec![PROGRAM_SLOT as usize],
            outputs: vec![PROGRAM_SLOT as usize],
            menu: None,
            facing: None,
        },
    );
    let platform_key = registrar.block_key(ASSEMBLY_PLATFORM);
    registrar.block_container(
        &platform_key,
        ModContainer {
            // Upstream exposes the platform's held slot through `getItemHandler` (but
            // answers no capability); here the slot is declared so the harness and
            // automation can feed and empty it.
            slots: (PLATFORM_SLOT + 1) as usize,
            faces: std::array::from_fn(|_| vec![PLATFORM_SLOT as usize]),
            inputs: vec![PLATFORM_SLOT as usize],
            outputs: vec![PLATFORM_SLOT as usize],
            menu: None,
            facing: None,
        },
    );
    let drill_key = registrar.block_key(ASSEMBLY_DRILL);
    registrar.block_part(drill_key, DrillBlockPart);
    let laser_key = registrar.block_key(ASSEMBLY_LASER);
    registrar.block_part(laser_key, LaserBlockPart);
    if let Err(error) = registrar.block_entity_part(&assembly_controller_type, ControllerPart) {
        context.refuse(&error.to_string());
    }
    if let Err(error) = registrar.block_entity_part(&assembly_platform_type, PlatformPart) {
        context.refuse(&error.to_string());
    }
    if let Err(error) = registrar.block_entity_part(&assembly_drill_type, DrillPart) {
        context.refuse(&error.to_string());
    }
    if let Err(error) = registrar.block_entity_part(&assembly_laser_type, LaserPart) {
        context.refuse(&error.to_string());
    }
    // The mod's own tank-only fluids: the refinery's crude oil and its outputs, and
    // every fluid the plant's carried recipes name. No world form is ported, so they
    // are fluids in tanks only.
    for fluid in [
        "oil",
        "diesel",
        "kerosene",
        "gasoline",
        "lpg",
        "plastic",
        "lubricant",
        "biodiesel",
        "vegetable_oil",
        "ethanol",
        "yeast_culture",
        "memory_essence",
    ] {
        let _ = registrar.declare_fluid(fluid);
    }
    // The charging station: one block entity with its own handler and one item slot
    // (`ChargingStationHandler`, a one-slot container in upstream's menu).
    let station_type = registrar
        .block_entity_type(CHARGING_STATION_TYPE)
        .blocks(&[CHARGING_STATION_TYPE])
        .build();
    let station_key = registrar.block_key(CHARGING_STATION);
    registrar.block_container(
        &station_key,
        ModContainer {
            // The charge slot plus upstream's four upgrade slots.
            slots: (UPGRADE_SLOT_START + UPGRADE_SLOTS) as usize,
            faces: std::array::from_fn(|_| vec![CHARGE_SLOT as usize]),
            inputs: vec![CHARGE_SLOT as usize],
            outputs: vec![CHARGE_SLOT as usize],
            menu: None,
            facing: None,
        },
    );
    registrar.block_part(station_key, StationBlockPart);
    if let Err(error) = registrar.block_entity_part(&station_type, StationPart) {
        context.refuse(&error.to_string());
    }
    if let Err(error) = registrar.block_entity_part(&flux_type, FluxPart) {
        context.refuse(&error.to_string());
    }
    if let Err(error) = registrar.block_entity_part(&dynamo_type, DynamoPart) {
        context.refuse(&error.to_string());
    }
    if let Err(error) = registrar.block_entity_part(&tube_type, TubePart) {
        context.refuse(&error.to_string());
    }
    if let Err(error) = registrar.block_entity_part(&junction_type, JunctionPart) {
        context.refuse(&error.to_string());
    }
    // The wrench click is a block use, dispatched only from `block_part`
    // registrations (`dispatch_use_item_on` reads the block-keys table; a
    // block-entity-kind attachment never reaches it), so it needs its own
    // part type: attaching the same type twice is refused at launch
    // ("TubePart is attached to pneumaticcraft:pressure_tube twice", hosted
    // run 49642869580), and attaching it only as a block-entity part leaves
    // `use_item_on` unfired (run 49644217356: links stayed 2 through phase I).
    for block in TUBE_BLOCKS {
        let key = registrar.block_key(&format!("pneumaticcraft:{block}"));
        registrar.block_part(key, TubeBlockPart);
    }
    // The wrench's own click, upstream's `PneumaticWrenchItem.onItemUseFirst`: it runs on the
    // item, ahead of the block, so it is the only path a **sneak** click reaches (a sneak use
    // with a held item skips the block's `useItemOn`); a plain click on a tube still falls
    // through to `TubeBlockPart` above.
    let wrench = registrar.item_key(WRENCH);
    registrar.item_part(wrench, WrenchPart);
    // The manometer's click, upstream's `ManometerItem.onItemUseFirst`: also on the item,
    // ahead of the block, so measuring a tube neither toggles a side nor installs anything.
    let manometer = registrar.item_key(MANOMETER);
    registrar.item_part(manometer, ManometerPart);
    // The canister's own click (the charging mode cycle) and inventory tick (the mode's
    // distribution), upstream's `AirCanisterItem`.
    let canister = registrar.item_key(AIR_CANISTER);
    registrar.item_part(canister, AirCanisterPart);
}

/// Both machines' FE buffer (`native_block_entity_energy`, API 142): 100,000 FE, filled and
/// drained from any face.
///
/// Upstream reaches the buffer only through `getEnergyHandler(dir)` — the flux compressor on
/// every face but its `facing`, the dynamo on `facing` alone. A declaration is keyed by the
/// block id, not by a block state, so it cannot express the two machines' face sets; both take
/// all six, which is only wider than upstream. Recorded in `notes.md`.
pub(crate) fn battery() -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: ENERGY_CAPACITY,
        max_insert: ENERGY_CAPACITY,
        max_extract: ENERGY_CAPACITY,
        insert_faces: [true; 6],
        extract_faces: [true; 6],
        facing: None,
    }
}

/// One 16,000 mB tank reached from every face, for the controller's input and each
/// output's tank (`RefineryControllerBlockEntity.getFluidHandler` hands its input tank to
/// every side; an output's wrapped tank drains on every side but below, and a per-block
/// declaration cannot say sides - so a fill reaches every face, recorded as a deviation).
pub(crate) fn refinery_tanks() -> ModFluidTanks {
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![refinery::TANK_CAPACITY];
    tanks.faces = std::array::from_fn(|_| vec![0]);
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    tanks
}

/// The plant's two 16,000 mB tanks (`ThermoPlantBlockEntity`'s input and output
/// tanks): a fill reaches the input tank from every face and a drain leaves the
/// output one, which is upstream's `ThermopneumaticFluidHandler` exactly (its
/// `fill` goes to `inputTank`, its `drain` to `outputTank`, on every side).
pub(crate) fn plant_tanks() -> ModFluidTanks {
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![thermopneumatic::TANK_CAPACITY; 2];
    tanks.faces = std::array::from_fn(|_| vec![0, 1]);
    tanks.inputs = vec![0];
    tanks.outputs = vec![1];
    tanks
}

/// The mixer's three 16,000 mB tanks (`FluidMixerBlockEntity`'s two input tanks and its
/// output tank): the two inputs take a fill, the output one gives it, on every face
/// (`MixerFluidHandler` answers all three on every side). Which input a fill reaches is
/// the handler's routing, applied by `/pneumaticcraft fluid`.
pub(crate) fn fluid_mixer_tanks() -> ModFluidTanks {
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![fluid_mixer::TANK_CAPACITY; 3];
    tanks.faces = std::array::from_fn(|_| vec![0, 1, 2]);
    tanks.inputs = vec![0, 1];
    tanks.outputs = vec![2];
    tanks
}

// ---------------------------------------------------------------------------
// The Parts
// ---------------------------------------------------------------------------

/// The flux compressor's behaviour.
pub(crate) struct FluxPart;

#[mod_api::horizon_part]
impl BlockPart for FluxPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for FluxPart {
    /// `EntityBlock.newBlockEntity`: a fresh machine starts empty. The declared type gives the
    /// same empty compound; this states it, as the retired `block_entity` hook did.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: it ticks. Never clear a value an earlier mod set.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of a flux compressor.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        tick(host, event, Kind::Flux);
    }
}

/// The pneumatic dynamo's behaviour.
pub(crate) struct DynamoPart;

#[mod_api::horizon_part]
impl BlockPart for DynamoPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for DynamoPart {
    /// `EntityBlock.newBlockEntity`: a fresh machine starts empty.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: it ticks on the server.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of a pneumatic dynamo.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        tick(host, event, Kind::Dynamo);
    }
}

/// The three pressure tubes' behaviour (`PressureTubeBlockEntity`).
pub(crate) struct TubePart;

/// The tubes as blocks: the wrench click (`use_item_on`) lives here, attached
/// per block id, because that hook dispatches only from `block_part`
/// registrations — a distinct type from the block-entity part, which the game
/// refuses to attach to the same blocks twice.
pub(crate) struct TubeBlockPart;

#[mod_api::horizon_part]
impl BlockPart for TubeBlockPart {
    /// A tube module (safety valve, pressure gauge, regulator) or the pneumatic wrench on a
    /// tube: install the module on the focused side (`PressureTubeBlock.tryPlaceModule`), or
    /// toggle the side closed/open (`PressureTubeBlock.useItemOn`). Other items keep the
    /// game's own behaviour.
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        if let Some(result) = install_module(host, event.click) {
            return Some(result);
        }
        wrench_toggle(host, event.click)
    }

    /// `PressureTubeBlock.getSignal`: a module passes its redstone level to the block on its
    /// own side (`event.face` is this block's side touching the reader). Non-inline modules
    /// only, and `getDirectSignal` is not overridden upstream, so a `direct` query keeps
    /// vanilla's answer.
    ///
    /// The part is registered per tube block, so the dispatch already scoped `state` to this
    /// mod's tubes.
    fn block_signal(&self, _level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        if event.direct {
            return;
        }
        let Some(face) = side_of_direction(event.face) else {
            return;
        };
        let readings = signals_at(
            event.dimension.key().id(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        let gauge = gauge::signal(
            Sides::from_bits(readings.gauge.sides),
            face,
            readings.gauge.level,
        );
        let flow = flow::signal(
            Sides::from_bits(readings.flow.sides),
            face,
            readings.flow.level,
        );
        // Upstream takes the strongest level over every module on the tube.
        event.signal = gauge.max(flow);
    }

    /// `PressureTubeBlock.isSignalSource`: every tube is one, as upstream answers, so
    /// redstone wire beside a tube connects to it.
    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    /// Record the best redstone signal this tube receives, for the regulator's threshold
    /// (`AbstractRedstoneReceivingModule.onNeighborBlockUpdate`): only this hook is handed a
    /// host with the signal reads (`LevelWriteHost`), so it publishes and the tube's own tick
    /// reads it back.
    fn neighbor_changed(&self, level: &mut dyn LevelTicksHost, event: &mut NeighborChangedEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let signal = level.best_neighbor_signal(pos);
        publish_redstone(event.dimension.key().id(), pos, signal);
    }
}

#[mod_api::horizon_part]
impl BlockPart for TubePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for TubePart {
    /// `EntityBlock.newBlockEntity`: a fresh tube starts empty.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: a tube ticks on the server.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of a pressure tube of whichever tier stands here.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        tube_tick(host, event);
    }
}

/// The tube junction as a block: its placement state (`getStateForPlacement`), attached per
/// block id in [`declare`].
pub(crate) struct JunctionBlockPart;

#[mod_api::horizon_part]
impl BlockPart for JunctionBlockPart {
    /// `TubeJunctionBlock.getStateForPlacement`: the `axis` is the clicked face's axis, so a
    /// junction placed on a wall crosses in that wall's plane. The part is registered per
    /// block, so the dispatch already scoped `state` to this mod's junction.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let axis = Axis::of_side(side_of_direction(event.context.face)?);
        let state = level.state_with_property(event.state, PROP_AXIS, axis.name())?;
        Some(Some(state))
    }
}

/// The tube junction's behaviour (`TubeJunctionBlockEntity`): two air handlers in one block
/// entity, one per crossing channel.
pub(crate) struct JunctionPart;

#[mod_api::horizon_part]
impl BlockPart for JunctionPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for JunctionPart {
    /// `EntityBlock.newBlockEntity`: a fresh junction starts empty.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: the junction ticks on the server.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of the junction: each crossing channel dispersed on its own.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        junction_tick(host, event);
    }
}

/// The heat pipe's behaviour (`HeatPipeBlockEntity`): one hull exchanger over six
/// sides, insulated from the air.
pub(crate) struct HeatPipePart;

#[mod_api::horizon_part]
impl BlockPart for HeatPipePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for HeatPipePart {
    /// `EntityBlock.newBlockEntity`: a fresh pipe starts empty (its exchanger at
    /// ambient until it first ticks).
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: the pipe ticks on the server.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of a heat pipe.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        heat_pipe_tick(host, event);
    }
}

/// The heat sink as a block: its placement state (`HeatSinkBlock.getStateForPlacement`).
pub(crate) struct HeatSinkBlockPart;

#[mod_api::horizon_part]
impl BlockPart for HeatSinkBlockPart {
    /// The sink attaches to the block it was clicked on: `facing` is the clicked
    /// face's opposite, and its exchanger answers only on that side.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let facing = event.context.face.opposite();
        let value = side_of_direction(facing)?.name();
        let state = level.state_with_property(event.state, PROP_FACING, value)?;
        Some(Some(state))
    }
}

/// The heat sink's behaviour (`HeatSinkBlockEntity`): a hull exchanger of capacity
/// 5 with its own air exchanger.
pub(crate) struct HeatSinkPart;

#[mod_api::horizon_part]
impl BlockPart for HeatSinkPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for HeatSinkPart {
    /// `EntityBlock.newBlockEntity`: a fresh sink starts empty.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: the sink ticks on the server.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of the heat sink.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        heat_sink_tick(host, event);
    }
}

/// The vortex tube's behaviour (`VortexTubeBlockEntity`): an air handler plus three
/// coupled heat exchangers (hot, cold and the connector between them).
pub(crate) struct VortexPart;

#[mod_api::horizon_part]
impl BlockPart for VortexPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for VortexPart {
    /// `EntityBlock.newBlockEntity`: a fresh vortex starts empty; its exchangers settle
    /// at the ambient temperature.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: the vortex ticks on the server.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of the vortex tube.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        vortex_tick(host, event);
    }
}

/// The thermal compressor's behaviour (`ThermalCompressorBlockEntity`): an air handler
/// on the Y axis plus four hull exchangers and two connectors.
pub(crate) struct ThermalPart;

#[mod_api::horizon_part]
impl BlockPart for ThermalPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for ThermalPart {
    /// `EntityBlock.newBlockEntity`: a fresh compressor starts empty; its exchangers
    /// settle at the ambient temperature.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: the thermal compressor ticks on the server.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of the thermal compressor.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        thermal_tick(host, event);
    }
}

/// The refinery controller's behaviour (`RefineryControllerBlockEntity`): the input tank,
/// the heat exchanger, the output stack and the work timer.
pub(crate) struct RefineryPart;

#[mod_api::horizon_part]
impl BlockPart for RefineryPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for RefineryPart {
    /// `EntityBlock.newBlockEntity`: a fresh controller starts empty.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: the controller ticks on the server.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of the refinery controller.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        refinery_tick(host, event);
    }
}

/// The refinery output's behaviour (`RefineryOutputBlockEntity`): one output tank and its
/// heat exchanger.
pub(crate) struct RefineryOutputPart;

#[mod_api::horizon_part]
impl BlockPart for RefineryOutputPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for RefineryOutputPart {
    /// `EntityBlock.newBlockEntity`: a fresh output starts empty.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: the output ticks on the server.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of a refinery output.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        refinery_output_tick(host, event);
    }
}

/// The thermopneumatic processing plant's behaviour (`ThermoPlantBlockEntity`): two
/// fluid tanks, an input and an output item slot, one heat exchanger and one air
/// handler in a single block entity.
pub(crate) struct ThermoPlantPart;

#[mod_api::horizon_part]
impl BlockPart for ThermoPlantPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for ThermoPlantPart {
    /// `EntityBlock.newBlockEntity`: a fresh plant starts empty.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: the plant ticks on the server.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of the plant.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        thermo_plant_tick(host, event);
    }
}

/// The fluid mixer's behaviour (`FluidMixerBlockEntity`): two input tanks, one output
/// tank, one output item slot and one air handler in a single block entity.
pub(crate) struct FluidMixerPart;

#[mod_api::horizon_part]
impl BlockPart for FluidMixerPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for FluidMixerPart {
    /// `EntityBlock.newBlockEntity`: a fresh mixer starts empty.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: the mixer ticks on the server.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of the mixer.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        fluid_mixer_tick(host, event);
    }
}

/// The assembly controller's behaviour (`AssemblyControllerBlockEntity`): the air
/// handler, the program slot and the machine discovery that drives the robots.
pub(crate) struct ControllerPart;

/// The assembly platform's behaviour (`AssemblyPlatformBlockEntity`): the one held slot
/// the robots work on.
pub(crate) struct PlatformPart;

/// The assembly drill's behaviour (`AssemblyDrillBlockEntity`): the arm, the head and the
/// six-step cycle.
pub(crate) struct DrillPart;

/// The assembly laser's behaviour (`AssemblyLaserBlockEntity`): the arm and the 105-step
/// cycle.
pub(crate) struct LaserPart;

/// The drill as a block: its placement facing (`getStateForPlacement`), a distinct type
/// from the tick's (attaching one type twice is refused).
pub(crate) struct DrillBlockPart;

/// The laser as a block: its placement facing.
pub(crate) struct LaserBlockPart;

#[mod_api::horizon_part]
impl BlockPart for ControllerPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for ControllerPart {
    /// `EntityBlock.newBlockEntity`: a fresh controller starts empty.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: the controller ticks on the server.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of the controller: the air handler, the program and the system.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        assembly_controller_tick(host, event);
    }
}

#[mod_api::horizon_part]
impl BlockPart for PlatformPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for PlatformPart {
    /// `EntityBlock.newBlockEntity`: a fresh platform holds nothing.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }
}

#[mod_api::horizon_part]
impl BlockPart for DrillBlockPart {
    /// `AbstractPneumaticCraftBlock.getStateForPlacement`: a rotatable block faces the
    /// player. The pin's placement context carries the clicked face, not the player's
    /// look direction, so the clicked face's opposite stands in (they agree when the
    /// player clicks the block's near face).
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let facing = event.context.face.opposite();
        let value = side_of_direction(facing)?.name();
        let state = level.state_with_property(event.state, PROP_FACING, value)?;
        Some(Some(state))
    }
}

#[mod_api::horizon_part]
impl BlockPart for LaserBlockPart {
    /// As the drill's: the clicked face's opposite is the placement facing.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let facing = event.context.face.opposite();
        let value = side_of_direction(facing)?.name();
        let state = level.state_with_property(event.state, PROP_FACING, value)?;
        Some(Some(state))
    }
}

#[mod_api::horizon_part]
impl BlockPart for DrillPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for DrillPart {
    /// `EntityBlock.newBlockEntity`: a fresh drill starts at home.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: the drill ticks on the server.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of the drill.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        assembly_drill_tick(host, event);
    }
}

#[mod_api::horizon_part]
impl BlockPart for LaserPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for LaserPart {
    /// `EntityBlock.newBlockEntity`: a fresh laser starts at home.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: the laser ticks on the server.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of the laser.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        assembly_laser_tick(host, event);
    }
}

/// The charging station as a block: its slot click (`use_item_on` / `use_without_item`) is
/// dispatched only from a `block_part` registration, so it is a type distinct from the tick's
/// (attaching one type twice is refused at launch).
pub(crate) struct StationBlockPart;

/// The charging station's behaviour (`ChargingStationBlockEntity`): one air handler and one
/// charge slot.
pub(crate) struct StationPart;

#[mod_api::horizon_part]
impl BlockPart for StationBlockPart {
    /// Right-click with an air item or a speed upgrade: put it in the charge slot or the
    /// first free upgrade slot. Upstream does this through its menu; this port has no
    /// screen, so the click is the slot's door (a recorded deviation).
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        station_insert(host, event.click)
    }

    /// Right-click with an empty hand: take the slot's item back.
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        station_extract(host, event.click)
    }
}

#[mod_api::horizon_part]
impl BlockPart for StationPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for StationPart {
    /// `EntityBlock.newBlockEntity`: a fresh station starts empty.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: the station ticks on the server.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of the charging station.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        station_tick(host, event);
    }
}

// ---------------------------------------------------------------------------
// The pneumatic wrench
// ---------------------------------------------------------------------------

/// The pneumatic wrench as an item (`PneumaticWrenchItem`): its click runs before the
/// block's, which is the only path a **sneak** use reaches. Attached to the wrench item
/// in [`declare`].
pub(crate) struct WrenchPart;

#[mod_api::horizon_part]
impl ItemPart for WrenchPart {
    /// `IItemExtension.onItemUseFirst`, server side: dismantle on a sneak click, rotate a
    /// machine on a plain one, and leave everything else (a tube's plain toggle included)
    /// to the block.
    fn on_item_use_first(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnItemUseFirstEvent<'_>,
    ) -> Option<InteractionResult> {
        wrench_click(host, event.click)
    }
}

/// The wrench's click on a block this port ships: upstream's `AbstractPneumaticCraftBlock`
/// `onWrenched` split by sneak. Anything else returns `None` (the game keeps its own use).
fn wrench_click(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let stack = click.stack?;
    if stack.item().id(&*host) != WRENCH {
        return None;
    }
    let player = host.player(click.player)?;
    let level = player.level(&*host)?;
    let id = level.block(&*host, click.pos)?.id(&*host);
    let kind = HandlerKind::of(&id)?;
    // `PneumaticWrenchItem.onItemUseFirst`: the mod action needs more than 0.1 bar.
    // Below it upstream falls back to a vanilla rotation of the block state; this port
    // refuses the click instead (recorded in notes.md).
    let creative = player.game_mode(&*host) == Some(GameMode::Creative);
    let spend = match charging::wrench_use(item_air(stack), creative) {
        charging::WrenchUse::Refused => return Some(InteractionResult::Fail),
        charging::WrenchUse::Allowed { spend } => spend,
    };
    // The shift flag lives on the entity handle; the click names the player both ways.
    let sneaking = host
        .entity(click.player_entity_id as u32)
        .and_then(|entity| entity.is_shift_key_down(&*host))
        .unwrap_or(false);
    if sneaking {
        // A tube with a module on the focused side detaches the module first
        // (`PressureTubeBlock.onWrenched`); otherwise the block itself is dismantled.
        if let HandlerKind::Tube(_) = kind
            && let Some(result) = detach_module(host, level, click, player)
        {
            spend_held_air(host, click, spend);
            return Some(result);
        }
        if let HandlerKind::Tube(_) = kind {
            // The block goes: its published state must not outlive it.
            forget_signals(click.dimension.key().id(), click.pos);
            forget_redstone(click.dimension.key().id(), click.pos);
        }
        dismantle(host, level, click.pos, &id, player);
        spend_held_air(host, click, spend);
        Some(InteractionResult::SuccessServer)
    } else {
        let result = match kind {
            HandlerKind::Machine(machine) => {
                rotate(
                    host,
                    level,
                    click.pos,
                    &id,
                    machine == Kind::Dynamo,
                    click.hit.face,
                );
                Some(InteractionResult::SuccessServer)
            }
            // The vortex tube is six-way rotatable too (`canRotateToTopOrBottom`).
            HandlerKind::Vortex => {
                rotate(host, level, click.pos, &id, true, click.hit.face);
                Some(InteractionResult::SuccessServer)
            }
            // The charging station is a horizontal-only block: like the flux compressor,
            // a click on the top or bottom turns it around Y.
            HandlerKind::Station => {
                rotate(host, level, click.pos, &id, false, click.hit.face);
                Some(InteractionResult::SuccessServer)
            }
            // `TubeJunctionBlock.onWrenched`: a plain click rotates the axis.
            HandlerKind::Junction => {
                rotate_junction(host, level, click.pos);
                Some(InteractionResult::SuccessServer)
            }
            // A tube's plain click is the block's own (`TubeBlockPart` toggles a side);
            // that path spends the wrench's air after its toggle.
            HandlerKind::Tube(_) => None,
            // `ThermalCompressorBlock` is not rotatable (upstream's `isRotatable` is
            // false): the wrench does nothing to it.
            HandlerKind::Thermal => None,
            // Both refinery blocks, the plant and the mixer are rotatable around the
            // facing axis.
            HandlerKind::Refinery
            | HandlerKind::RefineryOutput
            | HandlerKind::ThermoPlant
            | HandlerKind::FluidMixer => {
                rotate(host, level, click.pos, &id, false, click.hit.face);
                Some(InteractionResult::SuccessServer)
            }
            // The drill and the laser are rotatable (`isRotatable`); the controller
            // and the platform are not.
            HandlerKind::Assembly(AssemblyKind::Drill | AssemblyKind::Laser) => {
                rotate(host, level, click.pos, &id, false, click.hit.face);
                Some(InteractionResult::SuccessServer)
            }
            HandlerKind::Assembly(_) => None,
        };
        if result.is_some() {
            spend_held_air(host, click, spend);
        }
        result
    }
}

/// Upstream's rotate branch: the facing turns one quarter around the clicked face's axis
/// (forced to `up` for a horizontal-only block, the flux compressor), and a click on the
/// facing's own axis changes nothing. The rule is [`rotated`].
fn rotate(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    id: &str,
    vertical_ok: bool,
    clicked: [i32; 3],
) {
    let Some(state) = level.block_state(&*host, pos) else {
        return;
    };
    let Some(facing) = property(&*host, state, PROP_FACING)
        .and_then(|value| parse_direction(&value))
        .and_then(side_of_direction)
    else {
        return;
    };
    let Some(clicked) = crate::wrench::side_of(clicked) else {
        return;
    };
    let turned = rotated(facing, clicked, vertical_ok);
    let wrote = host.set_block_property(pos, PROP_FACING, turned.name());
    say(
        host,
        format!(
            "PCW rotated {id} facing {} -> {} (wrote {wrote})",
            facing.name(),
            turned.name()
        ),
    );
}

/// `TubeJunctionBlock.onWrenched` on a plain click: the axis rotates to the next one
/// (`Axis.values()[(ordinal + 1) % 3]`) and both handlers keep their air - they only serve
/// different faces afterwards (upstream's `onBlockRotated` re-maps the faces).
fn rotate_junction(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(axis) = junction_axis(&*host, level, pos) else {
        return;
    };
    let next = axis.next();
    let wrote = host.set_block_property(pos, PROP_AXIS, next.name());
    say(
        host,
        format!(
            "PCW rotated the junction axis {} -> {} (wrote {wrote})",
            axis.name(),
            next.name()
        ),
    );
}

/// Upstream's sneak dismantle: drop the block as an item and remove it. The item carries
/// the block entity's saved data as vanilla's `minecraft:block_entity_data` (upstream keeps
/// the TE on break, `setPreserveStateOnBreak`), so a machine's air or FE survives the round
/// trip. A machine drops in creative too (upstream's `preserve` is true for every PNC block
/// entity); a tube drops only outside creative, as `PressureTubeBlock.onWrenched` overrides.
fn dismantle(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    id: &str,
    player: PlayerRef,
) {
    let creative = player.game_mode(&*host) == Some(GameMode::Creative);
    // Upstream: a PneumaticCraft block entity is preserved in creative (`preserve = te is
    // PNC BE`), so a machine or the junction drops always; `PressureTubeBlock.onWrenched`
    // overrides to drop only outside creative.
    let drop = match HandlerKind::of(id) {
        Some(HandlerKind::Tube(_)) => !creative,
        _ => true,
    };
    let saved = host
        .block_entity(level, pos)
        .and_then(|entity| entity.data(&*host));
    let type_id = block_entity_type_id(id);
    let removed = level.remove_block(host, pos, false);
    let mut dropped = false;
    if drop
        && let Ok(item_id) = Identifier::parse(id)
        && let Some(item) = host.item_key(&item_id)
    {
        let mut stack = ItemStack::of(item);
        if let (Some(saved), Some(type_id)) = (saved, type_id) {
            let mut payload = saved;
            payload.insert("id".into(), Tag::String(type_id.into()));
            let mut patch = Compound::new();
            patch.insert(BLOCK_ENTITY_DATA.into(), Tag::Compound(payload));
            let _ = stack.apply_components(&patch);
        }
        let [x, y, z] = pos;
        dropped = level
            .spawn_item(
                host,
                f64::from(x) + 0.5,
                f64::from(y) + 0.5,
                f64::from(z) + 0.5,
                stack,
                10,
            )
            .ok()
            .flatten()
            .is_some();
    }
    say(
        host,
        format!("PCW dismantled {id} dropped={dropped} removed={removed}"),
    );
}

/// The block entity type id a dismantled block's saved data is tagged with:
/// `TypedEntityData.loadInto` loads a payload only when its `id` names the entity it is
/// placed as.
fn block_entity_type_id(id: &str) -> Option<&'static str> {
    match id {
        FLUX => Some("pneumaticcraft:flux_compressor"),
        DYNAMO => Some("pneumaticcraft:pneumatic_dynamo"),
        JUNCTION => Some("pneumaticcraft:tube_junction"),
        CHARGING_STATION => Some("pneumaticcraft:charging_station"),
        VORTEX => Some("pneumaticcraft:vortex_tube"),
        THERMAL => Some("pneumaticcraft:thermal_compressor"),
        REFINERY => Some("pneumaticcraft:refinery"),
        REFINERY_OUTPUT => Some("pneumaticcraft:refinery_output"),
        THERMO_PLANT => Some("pneumaticcraft:thermopneumatic_processing_plant"),
        FLUID_MIXER => Some("pneumaticcraft:fluid_mixer"),
        ASSEMBLY_CONTROLLER => Some("pneumaticcraft:assembly_controller"),
        ASSEMBLY_PLATFORM => Some("pneumaticcraft:assembly_platform"),
        ASSEMBLY_DRILL => Some("pneumaticcraft:assembly_drill"),
        ASSEMBLY_LASER => Some("pneumaticcraft:assembly_laser"),
        _ if Tube::of(id).is_some() => Some("pneumaticcraft:pressure_tube"),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The manometer
// ---------------------------------------------------------------------------

/// The manometer as an item (`ManometerItem`): its click runs before the block's
/// (`onItemUseFirst`), so it measures a tube or a machine even though both consume clicks.
/// Attached to the manometer item in [`declare`].
pub(crate) struct ManometerPart;

#[mod_api::horizon_part]
impl ItemPart for ManometerPart {
    fn on_item_use_first(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnItemUseFirstEvent<'_>,
    ) -> Option<InteractionResult> {
        manometer_click(host, event.click)
    }
}

/// The manometer's click on any block: upstream prints the block's name first, then the air
/// handler's pressure when the block has one (`MachineAirHandler.printManometerMessage`), and
/// spends 30 mL of the item's own air outside creative. Anything but the manometer returns
/// `None` (the game keeps its own use).
///
/// The tube's focused-module info lines and the temperature lines are not modelled (see
/// `notes.md`); for the junction the main channel answers, as upstream's unsided
/// `getAirHandler(te)` does.
fn manometer_click(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let stack = click.stack?;
    if stack.item().id(&*host) != MANOMETER {
        return None;
    }
    let player = host.player(click.player)?;
    let creative = player.game_mode(&*host) == Some(GameMode::Creative);
    let spend = match charging::measure(item_air(stack), creative) {
        charging::Measure::OutOfAir => {
            // `ManometerItem`: the out-of-air message with the item's hover name, then FAIL.
            let name = Text::translate("item.pneumaticcraft.manometer", Vec::new());
            tell(
                host,
                Text::translate("pneumaticcraft.message.misc.outOfAir", vec![name]),
            );
            return Some(InteractionResult::Fail);
        }
        charging::Measure::Allowed { spend } => spend,
    };
    let level = player.level(&*host)?;
    let id = level.block(&*host, click.pos)?.id(&*host);
    // The block's own name, as upstream's `getDescriptionId` (no block entity here is
    // `Nameable`): a translatable component, so the client localizes it as upstream's does.
    // A description id is `block.<namespace>.<path>`, not the registry id's colon form.
    tell(
        host,
        Text::translate(format!("block.{}", id.replace(':', ".")), Vec::new()),
    );
    if let Some(kind) = HandlerKind::of(&id)
        && kind.volume() > 0
    {
        // The pressure line is for a block with an air handler; a fluid machine such
        // as the refinery has none (its temperature lines are a recorded gap).
        let data = host
            .block_entity(level, click.pos)
            .and_then(|entity| entity.data(&*host))
            .unwrap_or_default();
        let bar = pressure(read_int(&data, KEY_AIR), kind.volume());
        tell(
            host,
            Text::translate(
                "pneumaticcraft.gui.tooltip.pressure",
                vec![Text::literal(manometer::round_1(bar))],
            ),
        );
    }
    if spend > 0 {
        spend_held_air(host, click, spend);
    }
    Some(InteractionResult::SuccessServer)
}

// ---------------------------------------------------------------------------
// The air canister's charging modes
// ---------------------------------------------------------------------------

/// The air canister as an item (`AirCanisterItem`): a right-click in air cycles its
/// charging mode, and its inventory tick charges the mode's stacks from its own air.
/// Attached to the canister item in [`declare`].
pub(crate) struct AirCanisterPart;

#[mod_api::horizon_part]
impl ItemPart for AirCanisterPart {
    /// `Item.use` in air: `ChargeMode.nextMode` written to the held stack, and the mode's
    /// name on the action bar (upstream's `displayClientMessage`).
    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let mode = charge_mode(event.stack).next();
        let place = ItemPlace::PlayerHand {
            player: event.player,
            hand: event.hand,
        };
        let _ = host.transaction(|host, tx| -> Result<bool, ()> {
            Ok(place.edit(host, tx, |stack| set_charge_mode(stack, mode)))
        });
        if let Some(player) = host.player(event.player) {
            let line = Text::translate(
                format!(
                    "pneumaticcraft.gui.air_canister.charging.{}",
                    mode.serialized()
                ),
                Vec::new(),
            );
            let _ = player.action_bar(&mut *host, line);
        }
        Some(InteractionResult::SuccessServer)
    }

    /// `AirCanisterItem.inventoryTick`: every `ARMOR_CHARGER_INTERVAL` ticks at phase 15,
    /// charge the mode's stacks from this canister's air.
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        canister_tick(host, event);
    }
}

/// The off-hand slot number `InventoryTickEvent.slot` uses (`ItemAccess.forPlayerSlot`).
const OFF_HAND_SLOT: i32 = -106;

/// The mode's target places, in upstream's order (`ChargeMode.getStacksToCharge`), minus
/// the canister's own stack.
fn canister_targets(
    mode: charging::ChargeMode,
    player: PlayerRef,
    own_slot: i32,
    host: &dyn Host,
) -> Vec<ItemPlace> {
    let uuid = player.uuid();
    let selected = player.selected_slot(host).map(|slot| slot as i32);
    let mut targets = Vec::new();
    if mode.charges_armor() {
        // Head, legs and feet: upstream skips the chest slot.
        for slot in [103, 101, 100] {
            push_slot(&mut targets, uuid, slot, own_slot);
        }
    }
    if mode.charges_held() {
        if selected != Some(own_slot) {
            targets.push(ItemPlace::PlayerHand {
                player: uuid,
                hand: Hand::Main,
            });
        }
        if own_slot != OFF_HAND_SLOT {
            targets.push(ItemPlace::PlayerHand {
                player: uuid,
                hand: Hand::Off,
            });
        }
    }
    if mode.charges_all() {
        for slot in 0..36 {
            push_slot(&mut targets, uuid, slot, own_slot);
        }
    }
    targets
}

/// Add one inventory slot to a canister's targets, unless it holds the canister itself.
fn push_slot(targets: &mut Vec<ItemPlace>, uuid: u128, slot: i32, own_slot: i32) {
    if slot != own_slot {
        targets.push(ItemPlace::PlayerSlot { player: uuid, slot });
    }
}

/// One `inventory_tick` of the canister: distribute its air over the mode's stacks.
fn canister_tick(host: &mut dyn ServerHost, event: &InventoryTickEvent<'_>) {
    let mode = charge_mode(event.stack);
    if mode == charging::ChargeMode::None {
        return;
    }
    let Some(player) = host.players().acting_player() else {
        return;
    };
    let Some(level) = player.level(&*host) else {
        return;
    };
    let Some(now) = level.game_time(&*host) else {
        return;
    };
    if now % charging::CHARGE_INTERVAL != charging::CHARGE_PHASE {
        return;
    }
    let mut src_air = item_air(event.stack);
    for place in canister_targets(mode, player, event.slot, &*host) {
        if pressure(src_air, charging::AIR_CANISTER.volume) < 0.1 {
            break;
        }
        let Some(stack) = place.stack(&mut *host) else {
            continue;
        };
        if stack.count() != 1 {
            continue;
        }
        let id = stack.item().id(&*host).to_owned();
        let Some(dest) = air_item(&id) else {
            continue;
        };
        if id == AIR_CANISTER && charge_mode(&stack) != charging::ChargeMode::None {
            continue;
        }
        let dest_air = item_air(&stack);
        let (src_after, dest_after) = charging::try_charge(
            src_air,
            charging::AIR_CANISTER,
            dest_air,
            dest,
            charging::CANISTER_MAX_TRANSFER,
        );
        if dest_after == dest_air {
            continue;
        }
        let Some(updated) = with_item_air(&stack, dest_after) else {
            continue;
        };
        let wrote = host
            .transaction(|host, tx| -> Result<bool, ()> {
                Ok(place.edit(host, tx, |stack| *stack = updated))
            })
            .unwrap_or(false);
        if wrote {
            src_air = src_after;
        }
    }
    if src_air != item_air(event.stack) {
        let place = ItemPlace::PlayerSlot {
            player: player.uuid(),
            slot: event.slot,
        };
        let _ = host.transaction(|host, tx| -> Result<bool, ()> {
            Ok(place.edit(host, tx, |stack| {
                if let Some(updated) = with_item_air(stack, src_air) {
                    *stack = updated;
                }
            }))
        });
    }
}

/// The `pneumaticcraft:charging_mode` entry of a stack's custom data (upstream's
/// `ModDataComponents.CHARGING_MODE`): absent or unknown reads as
/// [`charging::ChargeMode::None`].
fn charge_mode(stack: &ItemStack) -> charging::ChargeMode {
    let Some(id) = ComponentId::new(CUSTOM_DATA) else {
        return charging::ChargeMode::None;
    };
    match ItemResource::of(stack).component(&id) {
        Some(Tag::Compound(data)) => match data.get(&ITEM_CHARGE_MODE.into()) {
            Some(Tag::String(name)) => name
                .to_string()
                .ok()
                .and_then(|name| charging::ChargeMode::from_serialized(&name))
                .unwrap_or_default(),
            _ => charging::ChargeMode::None,
        },
        _ => charging::ChargeMode::None,
    }
}

/// A copy of `stack` carrying the charging mode, keeping every other custom-data key.
fn with_charge_mode(stack: &ItemStack, mode: charging::ChargeMode) -> Option<ItemStack> {
    let id = ComponentId::new(CUSTOM_DATA)?;
    let mut data = match ItemResource::of(stack).component(&id) {
        Some(Tag::Compound(data)) => data,
        _ => Compound::new(),
    };
    data.insert(
        ITEM_CHARGE_MODE.into(),
        Tag::String(mode.serialized().into()),
    );
    let mut patch = Compound::new();
    patch.insert(CUSTOM_DATA.into(), Tag::Compound(data));
    let mut updated = stack.clone();
    updated.apply_components(&patch).ok()?;
    Some(updated)
}

/// Write the mode onto a live stack in place.
fn set_charge_mode(stack: &mut ItemStack, mode: charging::ChargeMode) {
    if let Some(updated) = with_charge_mode(stack, mode) {
        *stack = updated;
    }
}

// ---------------------------------------------------------------------------
// The charging station
// ---------------------------------------------------------------------------

/// The air handler of a carried item, if this port models it: the manometer, the basic air
/// canister and the pneumatic wrench are `PressurizableItem`s.
fn air_item(item: &str) -> Option<charging::AirItem> {
    match item {
        MANOMETER => Some(charging::MANOMETER),
        AIR_CANISTER => Some(charging::AIR_CANISTER),
        WRENCH => Some(charging::WRENCH),
        _ => None,
    }
}

/// The air a stack carries in its `pneumaticcraft:air` entry of `minecraft:custom_data`
/// (upstream's registered `ModDataComponents.AIR`): absent reads as 0.
fn item_air(stack: &ItemStack) -> i32 {
    let Some(id) = ComponentId::new(CUSTOM_DATA) else {
        return 0;
    };
    match ItemResource::of(stack).component(&id) {
        Some(Tag::Compound(data)) => read_int(&data, ITEM_AIR),
        _ => 0,
    }
}

/// A copy of `stack` carrying `air`, keeping every other custom-data key.
fn with_item_air(stack: &ItemStack, air: i32) -> Option<ItemStack> {
    let id = ComponentId::new(CUSTOM_DATA)?;
    let mut data = match ItemResource::of(stack).component(&id) {
        Some(Tag::Compound(data)) => data,
        _ => Compound::new(),
    };
    write_int(&mut data, ITEM_AIR, air);
    let mut patch = Compound::new();
    patch.insert(CUSTOM_DATA.into(), Tag::Compound(data));
    let mut updated = stack.clone();
    updated.apply_components(&patch).ok()?;
    Some(updated)
}

/// Spend `amount` mL of the held item's air in place (`PressurizableItem.addAir(-30)`): the
/// live hand stack is edited through the pin's item access, never re-equipped.
fn spend_held_air(host: &mut dyn ServerHost, click: &BlockClick<'_>, amount: i32) {
    let Some(stack) = click.stack else {
        return;
    };
    let Some(updated) = with_item_air(stack, item_air(stack) - amount) else {
        return;
    };
    let place = ItemPlace::PlayerHand {
        player: click.player,
        hand: click.hand,
    };
    let _ = host.transaction(|host, tx| -> Result<bool, ()> {
        Ok(place.edit(host, tx, |stack| *stack = updated.clone()))
    });
}

/// One server tick of the charging station (`ChargingStationBlockEntity.tickServer`): the air
/// handler's tick (disperse, overpressure, vent), then the charge of the item in its slot.
fn station_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let mut saved = std::mem::take(&mut event.entity.nbt);
    let before = saved.clone();
    let Some(level) = level_in_place(host) else {
        event.entity.nbt = saved;
        return;
    };
    let pos = event.pos;
    let state = level.block_state(&*host, pos);
    let facing = state
        .and_then(|state| property(&*host, state, PROP_FACING))
        .and_then(|value| parse_direction(&value))
        .unwrap_or(Direction::North);
    let mut air = read_int(&saved, KEY_AIR);

    // 1. The connected sides (upstream: the rotation side and DOWN) and the network's
    //    dispersion to every strictly lower-pressure one.
    let mut links: Vec<Link> = Vec::new();
    for dir in [facing, Direction::Down] {
        if let Some(link) = connected_handler(&*host, level, pos, dir, OwnRules::Station(facing))
            && !links.iter().any(|other| other.pos == link.pos)
        {
            links.push(link);
        }
    }
    let theirs: Vec<Handler> = links.iter().map(|link| link.handler).collect();
    let (left, moved) = disperse_to_lower(
        Handler::new(air, charging::CHARGING_STATION_VOLUME),
        &theirs,
    );
    air = left;
    for (link, send) in links.iter().zip(moved) {
        send_air(level, link.pos, link.key, send);
    }

    // 2. The overpressure check (a tier-two handler, as every other machine).
    let prev_air = read_int(&saved, KEY_PREV_AIR);
    if overpressure_check(
        host,
        level,
        pos,
        OverpressureInput {
            air,
            volume: charging::CHARGING_STATION_VOLUME,
            danger: overpressure::DANGER_PRESSURE,
            critical: CRITICAL_PRESSURE,
            prev_air,
        },
    ) {
        event.entity.nbt = saved;
        return;
    }
    write_int(&mut saved, KEY_PREV_AIR, air);
    // 3. The vent: upstream gives the station a leaking side when nothing is connected.
    if links.is_empty() {
        air -= leak(air, charging::CHARGING_STATION_VOLUME);
    }
    write_int(&mut saved, KEY_AIR, air);

    // 4. The charge of the item in the slot (upstream's `findChargeable` and its loop).
    let mut item_changed = false;
    // `airToTransfer = (int)(CHARGING_STATION_CHARGE_RATE * speed multiplier)`.
    let rate = charging::charge_rate(upgrade_count(&*host, &event.entity.items, SPEED_UPGRADE));
    let mut station_air = air;
    let slot = event.entity.items.first().cloned().flatten();
    let spec = slot
        .as_ref()
        .filter(|stack| stack.count() == 1)
        .and_then(|stack| air_item(&stack.item().id(&*host)));
    if let (Some(stack), Some(spec)) = (slot, spec) {
        let tick = charging::charge(station_air, item_air(&stack), spec, rate);
        item_changed = tick.item_air != item_air(&stack);
        if item_changed && let Some(updated) = with_item_air(&stack, tick.item_air) {
            event.entity.items[0] = Some(updated);
        }
        station_air = tick.station_air;
    }
    // 5. The pad: its block state follows the dispenser upgrade in an upgrade slot
    //    (upstream's `onUpgradesChanged`, also for one a command put there), and with the
    //    upgrade the station charges everything on the block above it.
    let dispenser = upgrade_count(&*host, &event.entity.items, DISPENSER_UPGRADE);
    let pad_wanted = if dispenser > 0 { "true" } else { "false" };
    let pad_now = state.and_then(|state| property(&*host, state, PROP_CHARGE_PAD));
    let mut pad_changed = false;
    if pad_now.as_deref() != Some(pad_wanted) {
        pad_changed = host.set_block_property(pos, PROP_CHARGE_PAD, pad_wanted);
    }
    if dispenser > 0 {
        let (left, charged) = charge_pad(host, level, pos, station_air, rate);
        station_air = left;
        pad_changed |= charged;
    }
    if station_air != air {
        write_int(&mut saved, KEY_AIR, station_air);
    }
    let changed = saved != before || item_changed || pad_changed;
    event.entity.nbt = saved;
    if !changed {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

/// The stack in one of the station's container slots, if any.
fn station_slot(host: &dyn Host, entity: BlockEntityRef, slot: u32) -> Option<ItemStack> {
    entity.item_slot(host, slot).ok().flatten()
}

/// How many of one upgrade item sit in a station's four upgrade slots
/// (`getUpgrades(ModUpgrades.SPEED)` and the other upgrade kinds count them).
fn upgrade_count(host: &dyn Host, items: &[Option<ItemStack>], upgrade: &str) -> u32 {
    items
        .iter()
        .skip(UPGRADE_SLOT_START as usize)
        .take(UPGRADE_SLOTS as usize)
        .flatten()
        .filter(|stack| stack.item().id(host) == upgrade)
        .count() as u32
}

/// Every slot of the station's container, read through its block entity handle.
fn station_items(host: &dyn Host, entity: BlockEntityRef) -> Vec<Option<ItemStack>> {
    (0..UPGRADE_SLOT_START + UPGRADE_SLOTS)
        .map(|slot| station_slot(host, entity, slot))
        .collect()
}

/// Put the held item into the station's container: an air item into the charge slot, an
/// upgrade (speed, dispenser) into the first free upgrade slot (upstream's menu slots,
/// without a screen).
fn station_insert(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let stack = click.stack?;
    let id = stack.item().id(&*host);
    let is_air_item = air_item(&id).is_some();
    let is_upgrade = [SPEED_UPGRADE, DISPENSER_UPGRADE].contains(&id.as_str());
    if !is_air_item && !is_upgrade {
        return None;
    }
    let level = level_in_place(host)?;
    let entity = host.block_entity(level, click.pos)?;
    let slot = if is_air_item {
        if station_slot(&*host, entity, CHARGE_SLOT).is_some() {
            return None;
        }
        CHARGE_SLOT
    } else {
        (UPGRADE_SLOT_START..UPGRADE_SLOT_START + UPGRADE_SLOTS)
            .find(|slot| station_slot(&*host, entity, *slot).is_none())?
    };
    let place = ItemPlace::PlayerHand {
        player: click.player,
        hand: click.hand,
    };
    let resource = ItemResource::of(stack);
    let inserted = host
        .transaction(|host, tx| -> Result<bool, ()> {
            if place.extract(host, tx, &resource, 1) == 0 {
                return Ok(false);
            }
            Ok(entity
                .set_item_slot(host, tx, slot, Some(stack.clone()))
                .unwrap_or(false))
        })
        .unwrap_or(false);
    inserted.then_some(InteractionResult::SuccessServer)
}

/// Take a stack back into an empty hand: the charge slot first, then the upgrade slots.
fn station_extract(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let level = level_in_place(host)?;
    let entity = host.block_entity(level, click.pos)?;
    let slot = if station_slot(&*host, entity, CHARGE_SLOT).is_some() {
        CHARGE_SLOT
    } else {
        (UPGRADE_SLOT_START..UPGRADE_SLOT_START + UPGRADE_SLOTS)
            .rev()
            .find(|slot| station_slot(&*host, entity, *slot).is_some())?
    };
    let current = station_slot(&*host, entity, slot)?;
    let place = ItemPlace::PlayerHand {
        player: click.player,
        hand: click.hand,
    };
    let resource = ItemResource::of(&current);
    let took = host
        .transaction(|host, tx| -> Result<bool, ()> {
            if place.insert(host, tx, &resource, 1) == 0 {
                return Ok(false);
            }
            Ok(entity.set_item_slot(host, tx, slot, None).unwrap_or(false))
        })
        .unwrap_or(false);
    took.then_some(InteractionResult::SuccessServer)
}

/// Where one pad-charged stack lives: a dropped item entity, or a player's inventory slot.
enum PadTarget {
    Item(ItemEntityRef),
    Slot(ItemPlace),
}

/// The player inventory slots a pad charge visits, as `ItemPlace::PlayerSlot` numbers them:
/// upstream iterates the whole `Inventory` (main, armour, off hand).
fn pad_player_slots() -> impl Iterator<Item = i32> {
    (0..36).chain(100..=103).chain([OFF_HAND_SLOT])
}

/// The pad's charge (`ChargingStationBlockEntity.findChargeable`'s dispenser branch): every
/// air item on the block above the station - a dropped item's stack, or a player's single
/// inventory stacks - is charged from the station's air after the slot's item. A player's
/// stack counts only when it is exactly one item, as upstream's `getCount() == 1`.
/// Returns the station's air and whether anything moved.
fn charge_pad(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    station_air: i32,
    transfer: i32,
) -> (i32, bool) {
    let [min, max] = charging::pad_box(pos);
    let Some(entities) = level.entities_in(&*host, min, max) else {
        return (station_air, false);
    };
    let mut handlers: Vec<(PadTarget, charging::AirItem, i32)> = Vec::new();
    for entity in entities {
        // The engine already narrows the query to the box; the pure rule re-checks the exact
        // AABB intersection upstream's getEntitiesOfClass does.
        let Some(bounds) = entity.bounding_box(&*host) else {
            continue;
        };
        if !charging::on_pad(pos, bounds) {
            continue;
        }
        if let Some(item) = host.item_entity(entity) {
            let Some(stack) = item.stack(&*host) else {
                continue;
            };
            if let Some(spec) = air_item(&stack.item().id(&*host)) {
                handlers.push((PadTarget::Item(item), spec, item_air(&stack)));
            }
        } else if let Some(uuid) = entity.known_uuid(&*host)
            && host.player(uuid).is_some()
        {
            for slot in pad_player_slots() {
                let place = ItemPlace::PlayerSlot { player: uuid, slot };
                let Some(stack) = place.stack(&mut *host) else {
                    continue;
                };
                if stack.count() != 1 {
                    continue;
                }
                if let Some(spec) = air_item(&stack.item().id(&*host)) {
                    handlers.push((PadTarget::Slot(place), spec, item_air(&stack)));
                }
            }
        }
        // Any other entity: this port models no air handler on entities (drones are not
        // ported), so upstream's capability query has nothing to charge here.
    }
    if handlers.is_empty() {
        return (station_air, false);
    }
    let specs: Vec<(i32, charging::AirItem)> = handlers
        .iter()
        .map(|(_, spec, air)| (*air, *spec))
        .collect();
    let (mut left, airs) = charging::charge_all(station_air, &specs, transfer);
    let mut changed = false;
    for ((target, _, before), after) in handlers.into_iter().zip(airs) {
        if after == before {
            continue;
        }
        let wrote = match target {
            PadTarget::Item(item) => item
                .stack(&*host)
                .and_then(|stack| with_item_air(&stack, after))
                .is_some_and(|updated| matches!(item.set_stack(&mut *host, updated), Ok(true))),
            PadTarget::Slot(place) => host
                .transaction(|host, tx| -> Result<bool, ()> {
                    Ok(place.edit(host, tx, |stack| {
                        if let Some(updated) = with_item_air(stack, after) {
                            *stack = updated;
                        }
                    }))
                })
                .unwrap_or(false),
        };
        if wrote {
            changed = true;
        } else {
            // The move did not happen: the air stays in the station (never lost).
            left += after - before;
        }
    }
    (left, changed)
}

// ---------------------------------------------------------------------------
// The machine tick
// ---------------------------------------------------------------------------

/// One server tick (`native_block_entity_tick`, API 17) of the machine `kind`.
///
/// The order is upstream's: the air handler's tick (disperse to a lower-pressure connected
/// machine, then vent what a lone handler cannot keep), the machine itself, the dynamo's push
/// into the block its coil faces, then the block state.
pub(crate) fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>, kind: Kind) {
    let mut saved = std::mem::take(&mut event.entity.nbt);
    let before = saved.clone();
    let Some(level) = level_in_place(host) else {
        event.entity.nbt = saved;
        return;
    };
    let pos = event.pos;
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let state = level.block_state(&*host, pos);
    let facing = state
        .and_then(|state| property(&*host, state, PROP_FACING))
        .and_then(|value| parse_direction(&value))
        .unwrap_or_else(|| kind.default_facing());
    let active_now = state.and_then(|state| property(&*host, state, PROP_ACTIVE));
    let air_face = facing.opposite();

    let mut air = read_int(&saved, KEY_AIR);
    let mut energy = read_int(&saved, KEY_ENERGY).clamp(0, ENERGY_CAPACITY);
    let temperature = read_double(&saved, KEY_TEMPERATURE).unwrap_or(AMBIENT_TEMPERATURE);
    // The hull exchanger's tick comes before the machine's own (`defaultServerTick`):
    // exchange with the heat handlers around it, then run the machine on the result.
    let heat_links = heat_connections(&*host, level, pos, OwnHeat::Machine);
    let temperature = if heat_links.is_empty() {
        temperature
    } else {
        let own = Exchanger::new(kind.heat_capacity(), heat::DEFAULT_RESISTANCE, temperature);
        run_heat_tick(level, own, &heat_links).temperature
    };

    // 1. The air handler's tick: disperse to a lower-pressure connected handler, then (below)
    //    vent what a lone handler cannot keep.
    let mut connected = false;
    if let Some(seen) = air_neighbour(&*host, level, pos, air_face) {
        connected = true;
        let (mine, theirs) = disperse((air, kind.volume()), (seen.air, seen.volume));
        air = mine;
        send_air(level, seen.pos, seen.key, theirs - seen.air);
    }

    // 1b. Upstream's `MachineAirHandler.doOverpressureChecks`, between the dispersion and the
    //     leak: a handler that gained air above its danger pressure may explode.
    let prev_air = read_int(&saved, KEY_PREV_AIR);
    if overpressure_check(
        host,
        level,
        pos,
        OverpressureInput {
            air,
            volume: kind.volume(),
            danger: overpressure::DANGER_PRESSURE,
            critical: CRITICAL_PRESSURE,
            prev_air,
        },
    ) {
        // The blasting handler is gone; nothing else this tick could write to it.
        event.entity.nbt = saved;
        return;
    }
    write_int(&mut saved, KEY_PREV_AIR, air);
    if !connected && kind == Kind::Flux {
        air -= leak(air, kind.volume());
    }

    // 2. The machine itself, from the pure runtime.
    let run = match kind {
        Kind::Flux => {
            let mut machine = FluxCompressor::with_rates(
                energy,
                air,
                temperature,
                read_double(&saved, KEY_AIR_RATE).unwrap_or(0.0),
                read_int(&saved, KEY_FE_RATE),
            );
            machine.set_air_buffer(read_double(&saved, KEY_AIR_BUFFER).unwrap_or(0.0));
            let run = machine.tick(now);
            air = machine.air;
            energy = machine.energy;
            write_double(&mut saved, KEY_TEMPERATURE, machine.heat.temperature);
            write_double(&mut saved, KEY_AIR_RATE, machine.air_per_tick());
            write_int(&mut saved, KEY_FE_RATE, machine.rf_per_tick());
            write_double(&mut saved, KEY_AIR_BUFFER, machine.air_buffer());
            run
        }
        Kind::Dynamo => {
            let mut machine = PneumaticDynamo::with_rates(
                energy,
                air,
                temperature,
                read_int(&saved, KEY_AIR_RATE),
                read_int(&saved, KEY_FE_RATE),
            );
            let run = machine.tick(now);
            air = machine.air;
            energy = machine.energy;
            write_double(&mut saved, KEY_TEMPERATURE, machine.heat.temperature);
            write_int(&mut saved, KEY_AIR_RATE, machine.air_per_tick());
            write_int(&mut saved, KEY_FE_RATE, machine.rf_per_tick());
            run
        }
    };

    // 3. The dynamo pushes up to twice its rate into the block the coil faces, through the
    //    engine's own energy capability on that block (upstream's `Capabilities.Energy.BLOCK`
    //    both ways). Its own buffer is written here: a block entity out of the world for its
    //    tick answers no capability, so it cannot take its FE back through one.
    if kind == Kind::Dynamo && run.fe_made > 0 {
        let out = offset(pos, facing);
        let offered = energy.min(run.fe_made.saturating_mul(2));
        if offered > 0
            && let Some(target) = level.capability(host, &ENERGY, out, Some(facing.opposite()))
        {
            let asked = offered as u32;
            let moved = host
                .transaction(|host, tx| Ok::<u32, ()>(target.insert(host, tx, asked)))
                .unwrap_or(0)
                .min(asked);
            if moved > 0 {
                energy -= moved as i32;
            }
        }
    }

    write_int(&mut saved, KEY_AIR, air);
    write_int(&mut saved, KEY_ENERGY, energy);

    // 4. `active` changes on the machine's own cadence, as upstream writes it.
    let wanted = if run.ran { "true" } else { "false" };
    let mut touched = saved != before;
    if active_now.as_deref() != Some(wanted) && now & kind.active_mask() == 0 {
        host.set_block_property(pos, PROP_ACTIVE, wanted);
        touched = true;
    }
    event.entity.nbt = saved;
    // An idle machine leaves the chunk alone: the retired bundle marked it changed every tick.
    if !touched {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

// ---------------------------------------------------------------------------
// The heat network
// ---------------------------------------------------------------------------

/// Which heat block stands at a position (`ModBlocks.HEAT_PIPE`, `HEAT_SINK`).
/// The compressed iron block is the same family upstream and is not ported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeatKind {
    Pipe,
    Sink,
}

impl HeatKind {
    /// The heat block a block id is, or `None` for anything else.
    fn of(id: &str) -> Option<Self> {
        match id {
            HEAT_PIPE => Some(Self::Pipe),
            HEAT_SINK => Some(Self::Sink),
            _ => None,
        }
    }

    /// The hull exchanger's thermal capacity (`HeatSinkBlockEntity` sets 5 on
    /// its own; the pipe keeps the registry default 1).
    fn capacity(self) -> f64 {
        match self {
            Self::Pipe => heat::PIPE_CAPACITY,
            Self::Sink => heat::SINK_CAPACITY,
        }
    }
}

/// A connected heat exchanger, read from its own saved compound.
struct HeatLink {
    pos: [i32; 3],
    /// The side of the node this connection leaves through (the pipe shows it in
    /// its block state).
    side: Side,
    /// The compound key the exchanger's temperature is saved under (the vortex tube
    /// saves its cold hull exchanger apart from the hot default one).
    key: &'static str,
    exchanger: Exchanger,
}

/// What a block's own heat exchanger accepts, upstream's `getHeatExchanger(side)`:
/// a machine or a pipe answers every side; a heat sink only the side it faces; the
/// vortex tube one side per exchanger.
#[derive(Clone, Copy)]
enum OwnHeat {
    Machine,
    Pipe,
    Sink(Direction),
    /// One exchanger on one side only (a vortex tube's hot or cold hull).
    Side(Direction),
}

impl OwnHeat {
    fn accepts(self, side: Direction) -> bool {
        match self {
            Self::Sink(facing) => facing == side,
            Self::Side(only) => only == side,
            Self::Machine | Self::Pipe => true,
        }
    }
}

/// The heat exchanger a block at `pos` reaches on `dir`, if the neighbour there has
/// one and accepts the face pointing back (`getHeatExchanger` on both ends).
///
/// A machine takes every side, a heat pipe every side, a heat sink only the block it
/// was placed on. Blocks without a heat exchanger (air, stone, tubes) answer nothing:
/// upstream's block heat properties (lava, ice, furnaces) are not modelled.
fn heat_link(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    dir: Direction,
) -> Option<HeatLink> {
    let at = offset(pos, dir);
    let block = level.block(host, at)?;
    let id = block.id(host);
    let (capacity, resistance, key) = if let Some(kind) = HeatKind::of(&id) {
        if kind == HeatKind::Sink && !sink_attached(host, level, at, dir) {
            return None;
        }
        (kind.capacity(), heat::DEFAULT_RESISTANCE, KEY_TEMPERATURE)
    } else if id == VORTEX {
        // The vortex tube answers one hull exchanger per end: the hot default one on
        // the side opposite its facing, the cold one on the facing side, nothing on
        // the four sides it connects air through (`getHeatExchanger`).
        let facing = level
            .block_state(host, at)
            .and_then(|state| property(host, state, PROP_FACING))
            .and_then(|value| parse_direction(&value))
            .and_then(side_of_direction)?;
        let queried = side_of_direction(dir)?.opposite();
        let key = match vortex::hull(facing, queried)? {
            vortex::Hull::Hot => KEY_TEMPERATURE,
            vortex::Hull::Cold => KEY_COLD_TEMPERATURE,
        };
        (
            vortex::EXCHANGER_CAPACITY,
            vortex::EXCHANGER_RESISTANCE,
            key,
        )
    } else if id == THERMAL {
        // Four capacity-2 hull exchangers, one per horizontal side (`getHeatExchanger`):
        // the side queried is the one facing back at this node.
        let queried = side_of_direction(dir)?.opposite();
        let index = thermal::HULL_SIDES
            .iter()
            .position(|hull| *hull == queried)?;
        (
            thermal::EXCHANGER_CAPACITY,
            heat::DEFAULT_RESISTANCE,
            KEY_HULL_TEMPERATURES[index],
        )
    } else if id == REFINERY || id == REFINERY_OUTPUT {
        // `IHeatExchangingTE.getHeatExchanger(dir)` on both refinery blocks: the one
        // exchanger answers every side, at the registry default capacity.
        (1.0, heat::DEFAULT_RESISTANCE, KEY_TEMPERATURE)
    } else if id == THERMO_PLANT {
        // `ThermoPlantBlockEntity` sets its one exchanger's thermal resistance to 10;
        // it answers every side.
        (1.0, thermopneumatic::EXCHANGER_RESISTANCE, KEY_TEMPERATURE)
    } else {
        (
            Kind::of(&id)?.heat_capacity(),
            heat::DEFAULT_RESISTANCE,
            KEY_TEMPERATURE,
        )
    };
    let entity = host.block_entity(level, at)?;
    let data = entity.data(host).unwrap_or_default();
    Some(HeatLink {
        pos: at,
        side: side_of_direction(dir)?,
        key,
        exchanger: Exchanger::new(
            capacity,
            resistance,
            read_double(&data, key).unwrap_or(AMBIENT_TEMPERATURE),
        ),
    })
}

/// `HeatSinkBlockEntity.getHeatExchanger(dir)`: the sink answers only on the side it
/// faces (the block it was placed on).
fn sink_attached(host: &dyn Host, level: LevelRef, sink: [i32; 3], dir: Direction) -> bool {
    level
        .block_state(host, sink)
        .and_then(|state| property(host, state, PROP_FACING))
        .and_then(|value| parse_direction(&value))
        == Some(dir.opposite())
}

/// Every heat exchanger connected to the block at `pos` through `own`.
fn heat_connections(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    own: OwnHeat,
) -> Vec<HeatLink> {
    Side::ALL
        .into_iter()
        .filter_map(|side| {
            let dir = direction(side);
            if !own.accepts(dir) {
                return None;
            }
            heat_link(host, level, pos, dir)
        })
        .collect()
}

/// One node's exchanger tick: exchange with every connected neighbour, queue the
/// other half to each, and answer the node's new temperature.
///
/// A write made inside a block entity's tick is overwritten by that tick's
/// write-back, so the neighbour's half goes through `apply_pending`, like the air
/// network's sends.
fn run_heat_tick(level: LevelRef, own: Exchanger, links: &[HeatLink]) -> Exchanger {
    let mut node = own;
    let neighbours: Vec<Exchanger> = links.iter().map(|link| link.exchanger).collect();
    let received = heat::node_tick(&mut node, &neighbours);
    for (link, delta) in links.iter().zip(received) {
        send_heat(level, link.pos, link.key, delta);
    }
    node
}

/// One server tick of a heat pipe: exchange with every adjacent heat handler and
/// show the connections on its six block-state booleans (`HeatPipeBlock.recalculateState`).
fn heat_pipe_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let mut saved = std::mem::take(&mut event.entity.nbt);
    let before = saved.clone();
    let Some(level) = level_in_place(host) else {
        event.entity.nbt = saved;
        return;
    };
    let pos = event.pos;
    let links = heat_connections(&*host, level, pos, OwnHeat::Pipe);
    let own = Exchanger::new(
        heat::PIPE_CAPACITY,
        heat::DEFAULT_RESISTANCE,
        read_double(&saved, KEY_TEMPERATURE).unwrap_or(AMBIENT_TEMPERATURE),
    );
    let node = run_heat_tick(level, own, &links);
    write_double(&mut saved, KEY_TEMPERATURE, node.temperature);
    if let Some(state) = level.block_state(&*host, pos) {
        for side in Side::ALL {
            let wanted = if links.iter().any(|link| link.side == side) {
                "true"
            } else {
                "false"
            };
            if property(&*host, state, side.name()).as_deref() != Some(wanted) {
                host.set_block_property(pos, side.name(), wanted);
            }
        }
    }
    let changed = saved != before;
    event.entity.nbt = saved;
    if !changed {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

/// One server tick of a heat sink (`HeatSinkBlockEntity.tickServer`): its hull
/// exchanger ticks, then its air exchanger ticks and resets to ambient.
fn heat_sink_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let mut saved = std::mem::take(&mut event.entity.nbt);
    let before = saved.clone();
    let Some(level) = level_in_place(host) else {
        event.entity.nbt = saved;
        return;
    };
    let pos = event.pos;
    let facing = level
        .block_state(&*host, pos)
        .and_then(|state| property(&*host, state, PROP_FACING))
        .and_then(|value| parse_direction(&value))
        .unwrap_or(Direction::North);
    let links = heat_connections(&*host, level, pos, OwnHeat::Sink(facing));
    let own = Exchanger::new(
        heat::SINK_CAPACITY,
        heat::DEFAULT_RESISTANCE,
        read_double(&saved, KEY_TEMPERATURE).unwrap_or(AMBIENT_TEMPERATURE),
    );
    let mut node = run_heat_tick(level, own, &links);
    // The air exchanger is a second, non-ticking node: the hull exchange above,
    // then its own tick (which exchanges back) and its reset to 300 K.
    let mut air = heat::sink_air();
    let delta = heat::exchange(&air, &node, heat::divider(links.len()));
    node.add_heat(delta);
    air.add_heat(-delta);
    let back = heat::exchange(&node, &air, heat::divider(1));
    node.add_heat(-back);
    write_double(&mut saved, KEY_TEMPERATURE, node.temperature);
    let changed = saved != before;
    event.entity.nbt = saved;
    if !changed {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

/// One server tick of the vortex tube (`VortexTubeBlockEntity.tickServer` plus its air
/// handler's tick).
///
/// The order is upstream's: the air handler (disperse through the four connecting sides,
/// then the overpressure check - the vortex never vents, its block entity sets no leak
/// side), then the three exchangers (the hot default one, the connector, the cold one),
/// then the air use that heats the hot side and cools the cold one.
fn vortex_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let mut saved = std::mem::take(&mut event.entity.nbt);
    let before = saved.clone();
    let Some(level) = level_in_place(host) else {
        event.entity.nbt = saved;
        return;
    };
    let pos = event.pos;
    let Some(facing) = level
        .block_state(&*host, pos)
        .and_then(|state| property(&*host, state, PROP_FACING))
        .and_then(|value| parse_direction(&value))
        .and_then(side_of_direction)
    else {
        event.entity.nbt = saved;
        return;
    };
    let mut air = read_int(&saved, KEY_AIR);

    // 1. The air handler: disperse through every connecting side, then the overpressure
    //    check. No leak branch: `VortexTubeBlockEntity` never calls `setSideLeaking`.
    let mut connected = Sides::NONE;
    let mut links: Vec<Link> = Vec::new();
    for side in Side::ALL {
        if !vortex::connects(facing, side) {
            continue;
        }
        if let Some(link) = connected_handler(
            &*host,
            level,
            pos,
            direction(side),
            OwnRules::Vortex(facing),
        ) {
            connected.insert(side);
            links.push(link);
        }
    }
    let theirs: Vec<Handler> = links.iter().map(|link| link.handler).collect();
    let (left, moved) = disperse_to_lower(Handler::new(air, vortex::VOLUME), &theirs);
    air = left;
    for (link, send) in links.iter().zip(moved) {
        send_air(level, link.pos, link.key, send);
    }
    let prev_air = read_int(&saved, KEY_PREV_AIR);
    if overpressure_check(
        host,
        level,
        pos,
        OverpressureInput {
            air,
            volume: vortex::VOLUME,
            danger: vortex::DANGER_PRESSURE,
            critical: CRITICAL_PRESSURE,
            prev_air,
        },
    ) {
        event.entity.nbt = saved;
        return;
    }
    write_int(&mut saved, KEY_PREV_AIR, air);

    // 2. The three exchangers: the hot hull (the back side), the connector, the cold hull
    //    (the front side). Each hull side reaches at most one neighbour.
    let hot_links = heat_connections(
        &*host,
        level,
        pos,
        OwnHeat::Side(direction(facing).opposite()),
    );
    let cold_links = heat_connections(&*host, level, pos, OwnHeat::Side(direction(facing)));
    let mut exchangers = vortex::Exchangers {
        hot: Exchanger::new(
            vortex::EXCHANGER_CAPACITY,
            vortex::EXCHANGER_RESISTANCE,
            read_double(&saved, KEY_TEMPERATURE).unwrap_or(AMBIENT_TEMPERATURE),
        ),
        cold: Exchanger::new(
            vortex::EXCHANGER_CAPACITY,
            vortex::EXCHANGER_RESISTANCE,
            read_double(&saved, KEY_COLD_TEMPERATURE).unwrap_or(AMBIENT_TEMPERATURE),
        ),
        connector: Exchanger::new(
            vortex::EXCHANGER_CAPACITY,
            vortex::CONNECTING_RESISTANCE,
            read_double(&saved, KEY_CONNECTOR_TEMPERATURE).unwrap_or(AMBIENT_TEMPERATURE),
        ),
    };
    let hot_exchangers: Vec<Exchanger> = hot_links.iter().map(|link| link.exchanger).collect();
    let cold_exchangers: Vec<Exchanger> = cold_links.iter().map(|link| link.exchanger).collect();
    let exchanged = exchangers.exchange(&hot_exchangers, &cold_exchangers);
    for (link, delta) in hot_links.iter().zip(exchanged.hot_links) {
        send_heat(level, link.pos, link.key, delta);
    }
    for (link, delta) in cold_links.iter().zip(exchanged.cold_links) {
        send_heat(level, link.pos, link.key, delta);
    }

    // 3. The air use: spend `(int)(pressure * 10)` mL and move a tenth of that, in kelvin,
    //    from the cold side to the hot one.
    let used = vortex::used_air(air);
    if used > 0 {
        air -= used;
        let generated = vortex::generated_heat(used);
        exchangers.cold.add_heat(-generated);
        exchangers.hot.add_heat(generated);
    }
    write_int(&mut saved, KEY_AIR, air);
    write_double(&mut saved, KEY_TEMPERATURE, exchangers.hot.temperature);
    write_double(
        &mut saved,
        KEY_COLD_TEMPERATURE,
        exchangers.cold.temperature,
    );
    write_double(
        &mut saved,
        KEY_CONNECTOR_TEMPERATURE,
        exchangers.connector.temperature,
    );

    // 4. The six connection booleans the blockstate draws (upstream's model data).
    let mut touched = saved != before;
    if let Some(state) = level.block_state(&*host, pos) {
        let flags = (BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE).bits();
        for side in Side::ALL {
            let wanted = if connected.has(side) { "true" } else { "false" };
            if property(&*host, state, side.name()).as_deref() != Some(wanted) {
                host.set_block_property_with(pos, side.name(), wanted, flags);
                touched = true;
            }
        }
    }
    event.entity.nbt = saved;
    if !touched {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

/// The thermal compressor's four hull temperatures, in [`thermal::HULL_SIDES`] order.
fn hull_temperatures(nbt: &Compound) -> [f64; 4] {
    std::array::from_fn(|index| {
        read_double(nbt, KEY_HULL_TEMPERATURES[index]).unwrap_or(AMBIENT_TEMPERATURE)
    })
}

/// One server tick of the thermal compressor (`ThermalCompressorBlockEntity.tickServer`
/// plus its air handler's tick).
///
/// The order is upstream's: the air handler (disperse through the two Y-axis sides,
/// then the overpressure check - the compressor never vents, its block entity sets no
/// leak side), then the four hull exchangers, the two connectors, and each pair's air
/// generation and heat equalisation.
fn thermal_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let mut saved = std::mem::take(&mut event.entity.nbt);
    let before = saved.clone();
    let Some(level) = level_in_place(host) else {
        event.entity.nbt = saved;
        return;
    };
    let pos = event.pos;
    let mut air = read_int(&saved, KEY_AIR);

    // 1. The air handler: connect on the Y axis only, disperse, then the overpressure
    //    check. No leak branch: `ThermalCompressorBlockEntity` never calls
    //    `setSideLeaking`.
    let mut links: Vec<Link> = Vec::new();
    for side in [Side::Up, Side::Down] {
        if let Some(link) =
            connected_handler(&*host, level, pos, direction(side), OwnRules::Thermal)
        {
            links.push(link);
        }
    }
    let theirs: Vec<Handler> = links.iter().map(|link| link.handler).collect();
    let (left, moved) = disperse_to_lower(Handler::new(air, thermal::VOLUME), &theirs);
    air = left;
    for (link, send) in links.iter().zip(moved) {
        send_air(level, link.pos, link.key, send);
    }
    let prev_air = read_int(&saved, KEY_PREV_AIR);
    if overpressure_check(
        host,
        level,
        pos,
        OverpressureInput {
            air,
            volume: thermal::VOLUME,
            danger: thermal::DANGER_PRESSURE,
            critical: thermal::CRITICAL_PRESSURE,
            prev_air,
        },
    ) {
        event.entity.nbt = saved;
        return;
    }
    write_int(&mut saved, KEY_PREV_AIR, air);

    // 2. The heat: what stands beside each hull side, then the whole exchange.
    let mut hull_links: [Vec<HeatLink>; 4] = Default::default();
    let mut hull_exchangers: [Vec<Exchanger>; 4] = Default::default();
    for (index, side) in thermal::HULL_SIDES.into_iter().enumerate() {
        let connected = heat_connections(&*host, level, pos, OwnHeat::Side(direction(side)));
        hull_exchangers[index] = connected.iter().map(|link| link.exchanger).collect();
        hull_links[index] = connected;
    }
    let saved_hull = hull_temperatures(&saved);
    let mut exchangers = thermal::Exchangers {
        hull: std::array::from_fn(|index| {
            Exchanger::new(
                thermal::EXCHANGER_CAPACITY,
                heat::DEFAULT_RESISTANCE,
                saved_hull[index],
            )
        }),
        connector_ns: Exchanger::new(
            1.0,
            thermal::CONNECTOR_RESISTANCE,
            read_double(&saved, KEY_CONNECTOR_NS).unwrap_or(AMBIENT_TEMPERATURE),
        ),
        connector_ew: Exchanger::new(
            1.0,
            thermal::CONNECTOR_RESISTANCE,
            read_double(&saved, KEY_CONNECTOR_EW).unwrap_or(AMBIENT_TEMPERATURE),
        ),
    };
    let mut generated = thermal::AirGenerated::from_parts(
        read_double(&saved, KEY_AIR_GENERATED_X).unwrap_or(0.0),
        read_double(&saved, KEY_AIR_GENERATED_Z).unwrap_or(0.0),
    );
    let exchange = exchangers.exchange(&hull_exchangers, &mut generated);
    for (links, deltas) in hull_links.iter().zip(exchange.links) {
        for (link, delta) in links.iter().zip(deltas) {
            send_heat(level, link.pos, link.key, delta);
        }
    }
    air += exchange.air;
    write_int(&mut saved, KEY_AIR, air);
    for (index, key) in KEY_HULL_TEMPERATURES.into_iter().enumerate() {
        write_double(&mut saved, key, exchangers.hull[index].temperature);
    }
    write_double(
        &mut saved,
        KEY_CONNECTOR_NS,
        exchangers.connector_ns.temperature,
    );
    write_double(
        &mut saved,
        KEY_CONNECTOR_EW,
        exchangers.connector_ew.temperature,
    );
    let [generated_x, generated_z] = generated.parts();
    write_double(&mut saved, KEY_AIR_GENERATED_X, generated_x);
    write_double(&mut saved, KEY_AIR_GENERATED_Z, generated_z);

    let changed = saved != before;
    event.entity.nbt = saved;
    if !changed {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

// ---------------------------------------------------------------------------
// The refinery
// ---------------------------------------------------------------------------

/// The tank stored at index 0 of a block entity's `fluids` list - the pin's shape for a
/// mod tank (`{Fluid, Amount}` entries under `fluids`, as the capability reads them).
fn tank_of(nbt: &Compound) -> refinery::Tank {
    let Some(Tag::List(entries)) = nbt.get(&"fluids".into()) else {
        return refinery::Tank::new(refinery::TANK_CAPACITY);
    };
    let Some(Tag::Compound(entry)) = entries.first() else {
        return refinery::Tank::new(refinery::TANK_CAPACITY);
    };
    let fluid = match entry.get(&"Fluid".into()) {
        Some(Tag::String(fluid)) if fluid.to_string_lossy() != "minecraft:empty" => {
            Some(fluid.to_string_lossy())
        }
        _ => None,
    };
    let amount = match entry.get(&"Amount".into()) {
        Some(Tag::Int(amount)) => *amount,
        _ => 0,
    };
    refinery::Tank::of(fluid, amount, refinery::TANK_CAPACITY)
}

/// One tank back in the pin's shape: the `fluids` list with one `{Fluid, Amount}` entry.
fn set_tank(nbt: &mut Compound, tank: &refinery::Tank) {
    let mut entry = Compound::new();
    let fluid = match &tank.fluid {
        Some(fluid) if tank.amount > 0 => fluid.as_str(),
        _ => "minecraft:empty",
    };
    entry.insert("Fluid".into(), Tag::String(fluid.into()));
    entry.insert(
        "Amount".into(),
        Tag::Int(tank.amount.clamp(0, tank.capacity)),
    );
    nbt.insert("fluids".into(), Tag::List(vec![Tag::Compound(entry)]));
}

/// Whether the block at `pos` is `id`.
fn block_is(host: &dyn Host, level: LevelRef, pos: [i32; 3], id: &str) -> bool {
    level
        .block(host, pos)
        .is_some_and(|block| block.id(host) == id)
}

/// The order `RefineryControllerBlockEntity.findAdjacentOutput` scans: every direction
/// but DOWN (`DirectionUtil.VALUES`).
const REFINERY_AROUND: [Direction; 5] = [
    Direction::Up,
    Direction::North,
    Direction::South,
    Direction::West,
    Direction::East,
];

/// The output stack a controller drives (`getOutputCache`): the first `refinery_output`
/// block entity beside it (never below), then every one stacked above that, at most
/// `MAX_OUTPUTS` (the recipe cap; upstream's list is unbounded).
fn refinery_outputs(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<[i32; 3]> {
    let mut outputs = Vec::new();
    let mut at = None;
    for dir in REFINERY_AROUND {
        let candidate = offset(pos, dir);
        let found = block_is(host, level, candidate, REFINERY_OUTPUT)
            && host.block_entity(level, candidate).is_some();
        if found {
            at = Some(candidate);
            break;
        }
    }
    while let Some(here) = at {
        if outputs.len() >= refinery::MAX_OUTPUTS {
            break;
        }
        outputs.push(here);
        let above = [here[0], here[1] + 1, here[2]];
        let stacked = block_is(host, level, above, REFINERY_OUTPUT)
            && host.block_entity(level, above).is_some();
        at = stacked.then_some(above);
    }
    outputs
}

/// One server tick of the refinery controller (`RefineryControllerBlockEntity.tickServer`).
///
/// The order is upstream's: the heat exchanger ticks (as a machine's), the output stack is
/// discovered, the richest recipe the stack can run is picked, a changed output count
/// redistributes the tanks, and the work timer turns the exchanger's progress into
/// refining steps.
fn refinery_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let mut saved = std::mem::take(&mut event.entity.nbt);
    let before = saved.clone();
    let Some(level) = level_in_place(host) else {
        event.entity.nbt = saved;
        return;
    };
    let pos = event.pos;

    // 1. The controller's heat exchanger ticks like a machine's.
    let links = heat_connections(&*host, level, pos, OwnHeat::Machine);
    let mut exchanger = Exchanger::new(
        1.0,
        heat::DEFAULT_RESISTANCE,
        read_double(&saved, KEY_TEMPERATURE).unwrap_or(AMBIENT_TEMPERATURE),
    );
    if !links.is_empty() {
        exchanger = run_heat_tick(level, exchanger, &links);
    }

    // 2. The output stack, and its tanks read once. The controller writes them back through
    //    the pending queue at the end: an output's own tick would overwrite a direct write.
    let outputs = refinery_outputs(&*host, level, pos);
    let count = outputs.len();
    let mut tanks: [refinery::Tank; refinery::MAX_OUTPUTS] =
        std::array::from_fn(|_| refinery::Tank::new(refinery::TANK_CAPACITY));
    for (index, at) in outputs.iter().enumerate() {
        let Some(entity) = host.block_entity(level, *at) else {
            continue;
        };
        let data = entity.data(&*host).unwrap_or_default();
        tanks[index] = tank_of(&data);
    }
    let stored = tanks.clone();

    // 3. The recipe: the richest the stack can run on what the input tank holds.
    let mut input = tank_of(&saved);
    let recipe = refinery::find_recipe(input.fluid.as_deref().unwrap_or(""), input.amount, count);

    // 4. A changed output count shuffles the tanks to match the recipe (`redistributeFluids`).
    let previous = read_int(&saved, KEY_PREV_OUTPUTS);
    if previous != count as i32
        && count > 1
        && let Some(recipe) = recipe
    {
        refinery::redistribute(&mut tanks, recipe.outputs, count);
    }

    // 5. The work: progress from the exchanger's temperature, one batch every 20 ticks.
    let mut work_timer = read_int(&saved, KEY_WORK_TIMER);
    if let Some(recipe) = recipe {
        let outcome = refinery::refine(
            &mut input,
            &mut tanks,
            count,
            recipe,
            exchanger.temperature,
            work_timer,
        );
        exchanger.add_heat(-f64::from(outcome.progress));
        work_timer = outcome.work_timer;
    }

    // 6. The writes: the output tanks (queued), then the controller's own compound.
    for (index, at) in outputs.iter().enumerate() {
        if tanks[index] != stored[index] {
            queue(Pending::Tank {
                level,
                pos: *at,
                tank: tanks[index].clone(),
            });
        }
    }
    set_tank(&mut saved, &input);
    write_double(&mut saved, KEY_TEMPERATURE, exchanger.temperature);
    write_int(&mut saved, KEY_WORK_TIMER, work_timer);
    write_int(&mut saved, KEY_PREV_OUTPUTS, count as i32);
    let changed = saved != before;
    event.entity.nbt = saved;
    if !changed {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

/// One server tick of a refinery output (`RefineryOutputBlockEntity`): its heat exchanger
/// ticks; the tank is the controller's to fill and the fluid capability's to drain.
fn refinery_output_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let mut saved = std::mem::take(&mut event.entity.nbt);
    let before = saved.clone();
    let Some(level) = level_in_place(host) else {
        event.entity.nbt = saved;
        return;
    };
    let pos = event.pos;
    let links = heat_connections(&*host, level, pos, OwnHeat::Machine);
    let own = Exchanger::new(
        1.0,
        heat::DEFAULT_RESISTANCE,
        read_double(&saved, KEY_TEMPERATURE).unwrap_or(AMBIENT_TEMPERATURE),
    );
    let node = if links.is_empty() {
        own
    } else {
        run_heat_tick(level, own, &links)
    };
    write_double(&mut saved, KEY_TEMPERATURE, node.temperature);
    let changed = saved != before;
    event.entity.nbt = saved;
    if !changed {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

// ---------------------------------------------------------------------------
// The thermopneumatic processing plant
// ---------------------------------------------------------------------------

/// The tank at `index` of a block entity's `fluids` list, with `capacity`.
fn tank_at(nbt: &Compound, index: usize, capacity: i32) -> refinery::Tank {
    let Some(Tag::List(entries)) = nbt.get(&"fluids".into()) else {
        return refinery::Tank::new(capacity);
    };
    let Some(Tag::Compound(entry)) = entries.get(index) else {
        return refinery::Tank::new(capacity);
    };
    let fluid = match entry.get(&"Fluid".into()) {
        Some(Tag::String(fluid)) if fluid.to_string_lossy() != "minecraft:empty" => {
            Some(fluid.to_string_lossy())
        }
        _ => None,
    };
    let amount = match entry.get(&"Amount".into()) {
        Some(Tag::Int(amount)) => *amount,
        _ => 0,
    };
    refinery::Tank::of(fluid, amount, capacity)
}

/// Write the tank at `index` of a block entity's `fluids` list, padding the list to
/// `count` entries so every tank has its own `{Fluid, Amount}` entry.
fn set_tank_at(nbt: &mut Compound, index: usize, tank: &refinery::Tank, count: usize) {
    let mut entries = match nbt.get(&"fluids".into()) {
        Some(Tag::List(entries)) => entries.clone(),
        _ => Vec::new(),
    };
    while entries.len() < count {
        let mut entry = Compound::new();
        entry.insert("Fluid".into(), Tag::String("minecraft:empty".into()));
        entry.insert("Amount".into(), Tag::Int(0));
        entries.push(Tag::Compound(entry));
    }
    let mut entry = Compound::new();
    let fluid = match &tank.fluid {
        Some(fluid) if tank.amount > 0 => fluid.as_str(),
        _ => "minecraft:empty",
    };
    entry.insert("Fluid".into(), Tag::String(fluid.into()));
    entry.insert(
        "Amount".into(),
        Tag::Int(tank.amount.clamp(0, tank.capacity)),
    );
    entries[index] = Tag::Compound(entry);
    nbt.insert("fluids".into(), Tag::List(entries));
}

/// The plant's pressure gate (`hasEnoughPressure`): a positive requirement needs at
/// least that pressure, a negative one at most it, and zero always passes.
fn has_enough_pressure(air: i32, volume: i32, required: f32) -> bool {
    if required == 0.0 {
        true
    } else if required > 0.0 {
        pressure(air, volume) >= required
    } else {
        pressure(air, volume) <= required
    }
}

/// Whether an output slot can take a whole recipe output: empty, or the same item
/// with room for the count.
fn slot_fits(host: &dyn Host, slot: Option<&ItemStack>, output: Option<(&str, i32)>) -> bool {
    let Some((id, count)) = output else {
        return true;
    };
    match slot {
        None => true,
        Some(stack) => stack.item().id(host) == id && stack.count() + count as u32 <= SLOT_LIMIT,
    }
}

/// Put a whole recipe output into the output slot, merging with what is there.
fn merge_output(host: &dyn Host, slot: &mut Option<ItemStack>, output: (&str, i32)) {
    let (id, count) = output;
    *slot = match slot.take() {
        Some(mut stack) => {
            let _ = stack.grow(count as u32);
            Some(stack)
        }
        None => Identifier::parse(id)
            .ok()
            .and_then(|id| host.item_key(&id))
            .and_then(|key| ItemStack::new(key, count as u32)),
    };
}

/// One server tick of the plant (`ThermoPlantBlockEntity.tickServer` plus its air
/// handler's and heat exchanger's ticks).
///
/// The order is upstream's: the air handler (dispersion through the accepted sides,
/// the overpressure check, the dead-end vent), the heat exchange, then the recipe's
/// problem checks and one work cycle.
fn thermo_plant_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let mut saved = std::mem::take(&mut event.entity.nbt);
    let before = saved.clone();
    let Some(level) = level_in_place(host) else {
        event.entity.nbt = saved;
        return;
    };
    let pos = event.pos;
    let facing = level
        .block_state(&*host, pos)
        .and_then(|state| property(&*host, state, PROP_FACING))
        .and_then(|value| parse_direction(&value))
        .unwrap_or(Direction::North);

    // 1. The air handler: the plant's own accepted sides, the dispersion, the
    //    overpressure check, and the vent when nothing is connected.
    let mut air = read_int(&saved, KEY_AIR);
    let mut links: Vec<Link> = Vec::new();
    for side in Side::ALL {
        if !OwnRules::ThermoPlant(facing).accepts(side) {
            continue;
        }
        if let Some(link) = connected_handler(
            &*host,
            level,
            pos,
            direction(side),
            OwnRules::ThermoPlant(facing),
        ) {
            links.push(link);
        }
    }
    let theirs: Vec<Handler> = links.iter().map(|link| link.handler).collect();
    let (left, moved) = disperse_to_lower(Handler::new(air, thermopneumatic::VOLUME), &theirs);
    air = left;
    for (link, send) in links.iter().zip(moved) {
        send_air(level, link.pos, link.key, send);
    }
    let prev_air = read_int(&saved, KEY_PREV_AIR);
    if overpressure_check(
        host,
        level,
        pos,
        OverpressureInput {
            air,
            volume: thermopneumatic::VOLUME,
            danger: thermopneumatic::DANGER_PRESSURE,
            critical: thermopneumatic::CRITICAL_PRESSURE,
            prev_air,
        },
    ) {
        event.entity.nbt = saved;
        return;
    }
    write_int(&mut saved, KEY_PREV_AIR, air);
    if links.is_empty() {
        air -= leak(air, thermopneumatic::VOLUME);
    }

    // 2. The heat exchanger (thermal resistance 10): exchange with its neighbours.
    let heat_links = heat_connections(&*host, level, pos, OwnHeat::Machine);
    let mut exchanger = Exchanger::new(
        1.0,
        thermopneumatic::EXCHANGER_RESISTANCE,
        read_double(&saved, KEY_TEMPERATURE).unwrap_or(AMBIENT_TEMPERATURE),
    );
    if !heat_links.is_empty() {
        exchanger = run_heat_tick(level, exchanger, &heat_links);
    }

    // 3. The inputs and the matching recipe: the tank's fluid (amount ignored) and
    //    the slot's item, as upstream's `findApplicableRecipe` tests them.
    let mut input = tank_at(&saved, 0, thermopneumatic::TANK_CAPACITY);
    let mut output = tank_at(&saved, 1, thermopneumatic::TANK_CAPACITY);
    let stored_input = input.clone();
    let stored_output = output.clone();
    let mut input_item = event.entity.items.first().cloned().flatten();
    let mut output_item = event
        .entity
        .items
        .get(PLANT_OUTPUT_SLOT as usize)
        .cloned()
        .flatten();
    let stored_item = input_item.clone();
    let stored_out_item = output_item.clone();
    let input_id = input_item
        .as_ref()
        .map(|stack| stack.item().id(&*host).to_owned());
    let recipe =
        thermopneumatic::find_recipe(input.fluid.as_deref().unwrap_or(""), input_id.as_deref());

    // 4. The cycle: the problem checks, the progress and the completed batch.
    let state = thermopneumatic::State {
        progress: read_float(&saved, KEY_PROGRESS),
        air_usage: read_float(&saved, KEY_AIR_USAGE),
    };
    if let Some(recipe) = recipe {
        let pressure_ok = has_enough_pressure(air, thermopneumatic::VOLUME, recipe.pressure);
        let output_fits = match recipe.output_fluid {
            Some((fluid, amount)) => output.can_accept(fluid, amount),
            None => true,
        } && slot_fits(&*host, output_item.as_ref(), recipe.output_item);
        let tick = thermopneumatic::tick(
            recipe,
            state,
            exchanger.temperature,
            pressure_ok,
            input.amount,
            output_fits,
        );
        if tick.completed {
            if let Some((fluid, amount)) = recipe.output_fluid {
                output.fill(fluid, amount);
            }
            if let Some(item) = recipe.output_item {
                merge_output(&*host, &mut output_item, item);
            }
            input.drain(recipe.fluid_amount);
            input_item = input_item.and_then(|stack| stack.shrink(recipe.item_count as u32));
        }
        exchanger.add_heat(tick.heat);
        air = (air + tick.air).max(0);
        write_float(&mut saved, KEY_PROGRESS, tick.progress);
        write_float(&mut saved, KEY_AIR_USAGE, tick.air_usage);
    }
    write_int(&mut saved, KEY_AIR, air);
    write_double(&mut saved, KEY_TEMPERATURE, exchanger.temperature);
    if input != stored_input {
        set_tank_at(&mut saved, 0, &input, 2);
    }
    if output != stored_output {
        set_tank_at(&mut saved, 1, &output, 2);
    }
    let items_changed = input_item != stored_item || output_item != stored_out_item;
    if items_changed {
        event.entity.items[PLANT_INPUT_SLOT as usize] = input_item;
        event.entity.items[PLANT_OUTPUT_SLOT as usize] = output_item;
    }

    let changed = saved != before || items_changed;
    event.entity.nbt = saved;
    if !changed {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

/// One server tick of the fluid mixer (`FluidMixerBlockEntity.tickServer` plus its air
/// handler's tick).
///
/// The order is upstream's: the air handler (dispersion through the accepted sides,
/// the overpressure check, the dead-end vent), then the recipe's progress and the
/// completed batch. The mixer has no heat exchanger.
fn fluid_mixer_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let mut saved = std::mem::take(&mut event.entity.nbt);
    let before = saved.clone();
    let Some(level) = level_in_place(host) else {
        event.entity.nbt = saved;
        return;
    };
    let pos = event.pos;
    let facing = level
        .block_state(&*host, pos)
        .and_then(|state| property(&*host, state, PROP_FACING))
        .and_then(|value| parse_direction(&value))
        .unwrap_or(Direction::North);

    // 1. The air handler: the mixer's own accepted sides, the dispersion, the
    //    overpressure check, and the vent when nothing is connected.
    let mut air = read_int(&saved, KEY_AIR);
    let mut links: Vec<Link> = Vec::new();
    for side in Side::ALL {
        if !OwnRules::FluidMixer(facing).accepts(side) {
            continue;
        }
        if let Some(link) = connected_handler(
            &*host,
            level,
            pos,
            direction(side),
            OwnRules::FluidMixer(facing),
        ) {
            links.push(link);
        }
    }
    let theirs: Vec<Handler> = links.iter().map(|link| link.handler).collect();
    let (left, moved) = disperse_to_lower(Handler::new(air, fluid_mixer::VOLUME), &theirs);
    air = left;
    for (link, send) in links.iter().zip(moved) {
        send_air(level, link.pos, link.key, send);
    }
    let prev_air = read_int(&saved, KEY_PREV_AIR);
    if overpressure_check(
        host,
        level,
        pos,
        OverpressureInput {
            air,
            volume: fluid_mixer::VOLUME,
            danger: fluid_mixer::DANGER_PRESSURE,
            critical: fluid_mixer::CRITICAL_PRESSURE,
            prev_air,
        },
    ) {
        event.entity.nbt = saved;
        return;
    }
    write_int(&mut saved, KEY_PREV_AIR, air);
    if links.is_empty() {
        air -= leak(air, fluid_mixer::VOLUME);
    }

    // 2. The three tanks, the output slot and the matching recipe (the fluids only:
    //    the amounts are checked with the batch, as upstream's `takeInputIngredients`).
    let mut input1 = tank_at(&saved, 0, fluid_mixer::TANK_CAPACITY);
    let mut input2 = tank_at(&saved, 1, fluid_mixer::TANK_CAPACITY);
    let mut output = tank_at(&saved, 2, fluid_mixer::TANK_CAPACITY);
    let stored_input1 = input1.clone();
    let stored_input2 = input2.clone();
    let stored_output = output.clone();
    let mut output_item = event.entity.items.first().cloned().flatten();
    let stored_out_item = output_item.clone();
    let recipe = fluid_mixer::find_recipe(
        input1.fluid.as_deref().unwrap_or(""),
        input2.fluid.as_deref().unwrap_or(""),
    );

    // 3. The cycle: the progress and the completed batch.
    let state = fluid_mixer::State {
        progress: read_float(&saved, KEY_PROGRESS),
        air_usage: read_float(&saved, KEY_AIR_USAGE),
    };
    if let Some(recipe) = recipe {
        let amounts = recipe.input_amounts(
            input1.fluid.as_deref().unwrap_or(""),
            input2.fluid.as_deref().unwrap_or(""),
        );
        let mut inputs_ok = false;
        if let Some((amount1, amount2)) = amounts {
            inputs_ok = input1.amount >= amount1 && input2.amount >= amount2;
        }
        let output_fits = match recipe.output_fluid {
            Some((fluid, amount)) => output.can_accept(fluid, amount),
            None => true,
        } && slot_fits(&*host, output_item.as_ref(), recipe.output_item);
        let tick = fluid_mixer::tick(
            recipe,
            state,
            pressure(air, fluid_mixer::VOLUME),
            inputs_ok,
            output_fits,
        );
        if tick.completed {
            if let Some((fluid, amount)) = recipe.output_fluid {
                output.fill(fluid, amount);
            }
            if let Some(item) = recipe.output_item {
                merge_output(&*host, &mut output_item, item);
            }
            if let Some((amount1, amount2)) = amounts {
                input1.drain(amount1);
                input2.drain(amount2);
            }
        }
        air = (air + tick.air).max(0);
        write_float(&mut saved, KEY_PROGRESS, tick.progress);
        write_float(&mut saved, KEY_AIR_USAGE, tick.air_usage);
    }
    write_int(&mut saved, KEY_AIR, air);
    if input1 != stored_input1 {
        set_tank_at(&mut saved, 0, &input1, 3);
    }
    if input2 != stored_input2 {
        set_tank_at(&mut saved, 1, &input2, 3);
    }
    if output != stored_output {
        set_tank_at(&mut saved, 2, &output, 3);
    }
    if output_item != stored_out_item {
        event.entity.items[MIXER_OUTPUT_SLOT as usize] = output_item;
    }

    let changed = saved != before;
    event.entity.nbt = saved;
    if !changed {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

// ---------------------------------------------------------------------------
// The assembly system (slice 22)
// ---------------------------------------------------------------------------

/// The horizontal directions, upstream's `Direction.Plane.HORIZONTAL` order.
const HORIZONTAL: [Direction; 4] = [
    Direction::South,
    Direction::West,
    Direction::North,
    Direction::East,
];

/// The pure module's side for a game direction.
fn assembly_side(dir: Direction) -> Option<assembly::Side> {
    match dir {
        Direction::Down => Some(assembly::Side::Down),
        Direction::Up => Some(assembly::Side::Up),
        Direction::North => Some(assembly::Side::North),
        Direction::South => Some(assembly::Side::South),
        Direction::West => Some(assembly::Side::West),
        Direction::East => Some(assembly::Side::East),
    }
}

/// The assembly machines around a controller, upstream's `findMachines` plus its
/// `AssemblySystem`: a horizontal walk from the controller, bounded by twice the
/// program's required machine count, noticing a second machine of one type.
struct FoundSystem {
    /// The pure view the rules take.
    pure: assembly::System,
    /// The platform's position.
    platform: Option<[i32; 3]>,
    /// The drill's position.
    drill: Option<[i32; 3]>,
    /// The laser's position.
    laser: Option<[i32; 3]>,
    /// A machine type found twice (`isMachineDuplicate`).
    duplicate: bool,
}

/// Discover the system beside a controller.
fn assembly_system(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    program: Option<assembly::Program>,
) -> FoundSystem {
    let max = program.map_or(8, |program| program.required().len() * 2);
    let mut found: Vec<(AssemblyKind, [i32; 3])> = Vec::new();
    let mut visited: Vec<[i32; 3]> = vec![pos];
    let mut queue: Vec<[i32; 3]> = vec![pos];
    while let Some(at) = queue.pop() {
        for dir in HORIZONTAL {
            let next = offset(at, dir);
            if visited.contains(&next) || found.len() >= max {
                continue;
            }
            let Some(id) = level.block(host, next).map(|block| block.id(host)) else {
                continue;
            };
            let Some(kind) = AssemblyKind::of(&id) else {
                continue;
            };
            visited.push(next);
            found.push((kind, next));
            queue.push(next);
        }
    }
    let position = |kind: AssemblyKind| {
        found
            .iter()
            .find(|(found_kind, _)| *found_kind == kind)
            .map(|(_, pos)| *pos)
    };
    let pure = assembly::System {
        platform: position(AssemblyKind::Platform).is_some(),
        drill: position(AssemblyKind::Drill).is_some(),
        laser: position(AssemblyKind::Laser).is_some(),
    };
    let duplicate = {
        let mut duplicate = false;
        for (index, (kind, _)) in found.iter().enumerate() {
            if found[..index].iter().any(|(seen, _)| seen == kind) {
                duplicate = true;
            }
        }
        duplicate
    };
    FoundSystem {
        pure,
        platform: position(AssemblyKind::Platform),
        drill: position(AssemblyKind::Drill),
        laser: position(AssemblyKind::Laser),
        duplicate,
    }
}

/// The platform beside a robot, upstream's `getPlatformDirection`: the first horizontal
/// neighbour that is an assembly platform, with the side and the held stack.
fn platform_beside(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<([i32; 3], assembly::Side, Option<ItemStack>)> {
    for dir in HORIZONTAL {
        let next = offset(pos, dir);
        if !block_is(host, level, next, ASSEMBLY_PLATFORM) {
            continue;
        }
        let held = host
            .block_entity(level, next)
            .and_then(|entity| entity.item_slot(host, PLATFORM_SLOT).ok().flatten());
        let Some(side) = assembly_side(dir) else {
            continue;
        };
        return Some((next, side, held));
    }
    None
}

/// The arm saved in a robot's compound (`angle0..4`, `targetAngle0..4`, `slowMode`); a
/// fresh robot starts at its home pose.
fn robot_of(nbt: &Compound, facing: assembly::Side) -> assembly::Robot {
    let mut robot = assembly::Robot::new(facing);
    for joint in 0..assembly::JOINTS {
        if matches!(nbt.get(&KEY_ANGLES[joint].into()), Some(Tag::Float(_))) {
            robot.angles.0[joint] = read_float(nbt, KEY_ANGLES[joint]);
        }
        if matches!(
            nbt.get(&KEY_TARGET_ANGLES[joint].into()),
            Some(Tag::Float(_))
        ) {
            robot.target.0[joint] = read_float(nbt, KEY_TARGET_ANGLES[joint]);
        }
    }
    robot.slow = read_bool(nbt, KEY_SLOW_MODE);
    robot
}

/// Save the arm back (`AbstractAssemblyRobotBlockEntity.saveAdditional`).
fn write_robot(nbt: &mut Compound, robot: &assembly::Robot) {
    for joint in 0..assembly::JOINTS {
        write_float(nbt, KEY_ANGLES[joint], robot.angles.0[joint]);
        write_float(nbt, KEY_TARGET_ANGLES[joint], robot.target.0[joint]);
    }
    write_bool(nbt, KEY_SLOW_MODE, robot.slow);
}

/// The facing a block state carries.
fn block_facing(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Direction> {
    level
        .block_state(host, pos)
        .and_then(|state| property(host, state, PROP_FACING))
        .and_then(|value| parse_direction(&value))
}

/// The step a robot's compound holds for its program.
fn robot_step(
    host: &dyn Host,
    level: LevelRef,
    robot: [i32; 3],
    program: assembly::Program,
) -> i32 {
    let key = match program {
        assembly::Program::Drill => KEY_DRILL_STEP,
        assembly::Program::Laser => KEY_LASER_STEP,
    };
    host.block_entity(level, robot)
        .and_then(|entity| entity.data(host))
        .map(|data| read_int(&data, key))
        .unwrap_or(0)
}

/// One controller step of an installed program, upstream's `executeStep` with the IO
/// units absent: start the robot's cycle while the platform holds a stack the program's
/// recipes match. Answers whether the tick counts as executing (the controller then
/// spends air).
fn execute_program(
    host: &dyn Host,
    level: LevelRef,
    program: assembly::Program,
    system: &FoundSystem,
) -> bool {
    let Some(platform) = system.platform else {
        return false;
    };
    let robot = match program {
        assembly::Program::Drill => system.drill,
        assembly::Program::Laser => system.laser,
    };
    let Some(robot) = robot else {
        return false;
    };
    let held = host
        .block_entity(level, platform)
        .and_then(|entity| entity.item_slot(host, PLATFORM_SLOT).ok().flatten());
    let Some(stack) = held else {
        // The import IO unit would feed the platform; not carried.
        return false;
    };
    if assembly::find_recipe(program, &stack.item().id(host), stack.count()).is_none() {
        // The export IO unit would take the finished stack; not carried.
        return false;
    }
    // Upstream calls `goDrilling`/`startLasering` on the live block entity; a write to
    // another block entity inside a tick is lost, so it is queued for the post pass.
    if robot_step(host, level, robot, program) == 0 {
        let mut patch = Compound::new();
        let key = match program {
            assembly::Program::Drill => KEY_DRILL_STEP,
            assembly::Program::Laser => KEY_LASER_STEP,
        };
        write_int(&mut patch, key, 1);
        queue(Pending::Data {
            level,
            pos: robot,
            patch,
        });
    }
    true
}

/// Replace a platform's held stack with a recipe's output (the drill's step 5, the
/// laser's step 104). Queued: the platform's own tick would overwrite a direct write.
fn transform_platform(
    host: &mut dyn ServerHost,
    level: LevelRef,
    platform: [i32; 3],
    input: &ItemStack,
    program: assembly::Program,
) {
    let id = input.item().id(&*host);
    let Some(recipe) = assembly::find_recipe(program, &id, input.count()) else {
        return;
    };
    let (item, count) = recipe.output;
    let Some(key) = Identifier::parse(item)
        .ok()
        .and_then(|id| host.item_key(&id))
    else {
        return;
    };
    queue(Pending::Slot {
        level,
        pos: platform,
        slot: PLATFORM_SLOT,
        stack: ItemStack::new(key, count),
    });
}

/// The assembly controller's tick: the air handler, the program slot, the system and
/// the air the program spends (`AssemblyControllerBlockEntity.tickServer`).
fn assembly_controller_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let mut saved = std::mem::take(&mut event.entity.nbt);
    let before = saved.clone();
    let Some(level) = level_in_place(host) else {
        event.entity.nbt = saved;
        return;
    };
    let pos = event.pos;
    // 1. The air handler: every side but UP connects, then dispersion, overpressure
    //    and the dead-end vent.
    let mut air = read_int(&saved, KEY_AIR);
    let mut links: Vec<Link> = Vec::new();
    for side in Side::ALL {
        if !OwnRules::AssemblyController.accepts(side) {
            continue;
        }
        if let Some(link) = connected_handler(
            &*host,
            level,
            pos,
            direction(side),
            OwnRules::AssemblyController,
        ) {
            links.push(link);
        }
    }
    let theirs: Vec<Handler> = links.iter().map(|link| link.handler).collect();
    let (left, moved) = disperse_to_lower(Handler::new(air, assembly::CONTROLLER_VOLUME), &theirs);
    air = left;
    for (link, send) in links.iter().zip(moved) {
        send_air(level, link.pos, link.key, send);
    }
    let prev_air = read_int(&saved, KEY_PREV_AIR);
    if overpressure_check(
        host,
        level,
        pos,
        OverpressureInput {
            air,
            volume: assembly::CONTROLLER_VOLUME,
            danger: assembly::DANGER_PRESSURE,
            critical: assembly::CRITICAL_PRESSURE,
            prev_air,
        },
    ) {
        event.entity.nbt = saved;
        return;
    }
    write_int(&mut saved, KEY_PREV_AIR, air);
    if links.is_empty() {
        air -= leak(air, assembly::CONTROLLER_VOLUME);
    }
    // 2. The program in the slot, and the machines beside the controller.
    let program = event
        .entity
        .items
        .first()
        .cloned()
        .flatten()
        .map(|stack| stack.item().id(&*host))
        .and_then(|id| assembly::Program::of_item(&id));
    let system = assembly_system(&*host, level, pos, program);
    // 3. The program's step (the IO units upstream feeds the platform with are not
    //    carried, so an empty or finished platform does nothing). Upstream reaches
    //    `executeStep` only inside the pressure gate.
    let bar = pressure(air, assembly::CONTROLLER_VOLUME);
    let running = bar >= assembly::MIN_PRESSURE
        && program.is_some_and(|program| execute_program(&*host, level, program, &system));
    // 4. The tick's decision, then the air it spends (`addAir(-USAGE_ASSEMBLING)`).
    let tick = assembly::controller_tick(bar, program, system.pure, system.duplicate, running);
    if tick.uses_air {
        air = (air - assembly::USAGE).max(0);
    }
    write_int(&mut saved, KEY_AIR, air);
    saved.insert(
        KEY_ASSEMBLY_STATUS.into(),
        Tag::String(tick.status.name().into()),
    );
    let changed = saved != before;
    event.entity.nbt = saved;
    if !changed {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

/// The assembly drill's tick: the arm, the spinning head and the six-step cycle
/// (`AssemblyDrillBlockEntity.tickServer`).
fn assembly_drill_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let mut saved = std::mem::take(&mut event.entity.nbt);
    let before = saved.clone();
    let Some(level) = level_in_place(host) else {
        event.entity.nbt = saved;
        return;
    };
    let pos = event.pos;
    let facing = block_facing(&*host, level, pos)
        .and_then(assembly_side)
        .unwrap_or(assembly::Side::North);
    let mut drill = assembly::Drill {
        robot: robot_of(&saved, facing),
        facing,
        step: read_int(&saved, KEY_DRILL_STEP) as u8,
        speed: read_float(&saved, KEY_DRILL_SPEED),
        spinning: read_bool(&saved, KEY_DRILL_ON),
    };
    let beside = platform_beside(&*host, level, pos);
    let side = beside
        .as_ref()
        .map_or(assembly::Side::South, |(_, side, _)| *side);
    let held = beside.as_ref().and_then(|(_, _, stack)| stack.clone());
    let item = held
        .as_ref()
        .map(|stack| (stack.item().id(&*host), stack.count()));
    let outcome = drill.tick(side, item.as_ref().map(|(id, count)| (id.as_str(), *count)));
    if outcome != assembly::DrillOutcome::Nothing
        && let Some((platform, _, Some(input))) = &beside
    {
        transform_platform(host, level, *platform, input, assembly::Program::Drill);
    }
    write_robot(&mut saved, &drill.robot);
    write_int(&mut saved, KEY_DRILL_STEP, i32::from(drill.step));
    write_float(&mut saved, KEY_DRILL_SPEED, drill.speed);
    write_bool(&mut saved, KEY_DRILL_ON, drill.spinning);
    let changed = saved != before;
    event.entity.nbt = saved;
    if !changed {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

/// The assembly laser's tick: the arm and the 105-step cycle
/// (`AssemblyLaserBlockEntity.tickServer`).
fn assembly_laser_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let mut saved = std::mem::take(&mut event.entity.nbt);
    let before = saved.clone();
    let Some(level) = level_in_place(host) else {
        event.entity.nbt = saved;
        return;
    };
    let pos = event.pos;
    let facing = block_facing(&*host, level, pos)
        .and_then(assembly_side)
        .unwrap_or(assembly::Side::North);
    let mut laser = assembly::Laser {
        robot: robot_of(&saved, facing),
        facing,
        step: read_int(&saved, KEY_LASER_STEP) as u8,
        firing: read_bool(&saved, KEY_LASER_ON),
    };
    let beside = platform_beside(&*host, level, pos);
    let side = beside
        .as_ref()
        .map_or(assembly::Side::South, |(_, side, _)| *side);
    let held = beside.as_ref().and_then(|(_, _, stack)| stack.clone());
    let item = held
        .as_ref()
        .map(|stack| (stack.item().id(&*host), stack.count()));
    let outcome = laser.tick(side, item.as_ref().map(|(id, count)| (id.as_str(), *count)));
    if outcome != assembly::LaserOutcome::Nothing
        && let Some((platform, _, Some(input))) = &beside
    {
        transform_platform(host, level, *platform, input, assembly::Program::Laser);
    }
    write_robot(&mut saved, &laser.robot);
    write_int(&mut saved, KEY_LASER_STEP, i32::from(laser.step));
    write_bool(&mut saved, KEY_LASER_ON, laser.firing);
    let changed = saved != before;
    event.entity.nbt = saved;
    if !changed {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

/// `/pneumaticcraft info` on an assembly block: the controller's program and status,
/// the platform's held stack, a robot's step.
fn assembly_readout(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    id: &str,
    data: &Compound,
    entity: BlockEntityRef,
) -> String {
    let Some(kind) = AssemblyKind::of(id) else {
        return format!("{pos:?} is a {id} not a PneumaticCraft machine.");
    };
    let sight = Sight {
        id,
        pos,
        air: read_int(data, KEY_AIR),
        volume: kind.volume(),
        energy: 0,
        temperature: AMBIENT_TEMPERATURE,
        active: "false",
        links: None,
        closed: None,
        modules: None,
        air2: None,
        slot: None,
        speed: None,
        cold: None,
        now: level.game_time(host).unwrap_or(0),
    };
    let mut line = sight.line();
    match kind {
        AssemblyKind::Controller => {
            let program = entity
                .item_slot(host, PROGRAM_SLOT)
                .ok()
                .flatten()
                .and_then(|stack| assembly::Program::of_item(&stack.item().id(host)));
            let system = assembly_system(host, level, pos, program);
            let missing = program
                .and_then(|program| assembly::missing(program, system.pure))
                .map_or("none", assembly::Machine::name);
            let status =
                read_string(data, KEY_ASSEMBLY_STATUS).unwrap_or_else(|| "Standby".to_owned());
            line.push_str(&format!(
                " program={} status={status} machines={} missing={missing} duplicate={}",
                program.map_or("none", assembly::Program::name),
                system.pure.count(),
                system.duplicate,
            ));
        }
        AssemblyKind::Platform => {
            let held = entity.item_slot(host, PLATFORM_SLOT).ok().flatten();
            let (item, count) = held.map_or(("empty".to_owned(), 0), |stack| {
                (stack.item().id(host).to_owned(), stack.count())
            });
            line.push_str(&format!(" held={item} x{count}"));
        }
        AssemblyKind::Drill => {
            line.push_str(&format!(" step={}", read_int(data, KEY_DRILL_STEP)));
        }
        AssemblyKind::Laser => {
            line.push_str(&format!(" step={}", read_int(data, KEY_LASER_STEP)));
        }
    }
    line
}

/// One handler's overpressure inputs: its air and volume, its tier's two pressures, and the
/// air at the end of its previous handler tick.
struct OverpressureInput {
    air: i32,
    volume: i32,
    danger: f32,
    critical: f32,
    prev_air: i32,
}

/// Upstream's `MachineAirHandler.doOverpressureChecks`: a handler that gained air since its
/// previous handler tick and stands above its tier's danger pressure draws the level's random
/// and may explode or creak. Answers true when the block was destroyed.
///
/// The draw comes from the level's own stream, as upstream's `world.random` does, and only
/// when the check runs, so a skipped check moves no later vanilla draw.
fn overpressure_check(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    input: OverpressureInput,
) -> bool {
    let OverpressureInput {
        air,
        volume,
        danger,
        critical,
        prev_air,
    } = input;
    let p = pressure(air, volume);
    if air <= prev_air || p <= danger {
        return false;
    }
    let draw = level
        .with_random(host, |random| random.next_float())
        .unwrap_or(0.0);
    match overpressure::check(p, danger, critical, true, draw) {
        Overpressure::Explode => {
            explode(host, level, pos);
            true
        }
        Overpressure::Creak => {
            // Upstream plays `ModSounds.CREAK`; the SDK exports no sound path for a block
            // tick, so the creak is a readout line only (recorded deviation).
            say(host, format!("PCC creak at {pos:?} bar={p:.3}"));
            false
        }
        Overpressure::Nothing => false,
    }
}

/// Upstream's blast and removal: `world.explode(null, x+0.5, y+0.5, z+0.5, 1.0F, BLOCK)` then
/// `world.destroyBlock(pos, false)` (no drops from the block itself; the blast's own blocks
/// drop by vanilla's rule).
///
/// At this port's blocks (explosion resistance 10) a radius-1 blast destroys nothing around
/// it: a ray spends its whole power entering the source block's own cell. The blast is still
/// upstream's call, and its result is printed for the harness log.
fn explode(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let [x, y, z] = pos;
    let center = [f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5];
    let blast = level.explode(
        host,
        None,
        center,
        1.0,
        false,
        ExplosionInteraction::Block,
        ExplosionSettings::default(),
    );
    let removed = level.remove_block(host, pos, false);
    let blast = match blast {
        Ok(()) => "ok".to_owned(),
        Err(error) => format!("{error:?}"),
    };
    say(
        host,
        format!("PCE overpressure at {pos:?} blast={blast} removed={removed}"),
    );
}

/// The facing property of a block, the charging station's connection side.
fn station_facing(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Direction {
    level
        .block_state(host, pos)
        .and_then(|state| property(host, state, PROP_FACING))
        .and_then(|value| parse_direction(&value))
        .unwrap_or(Direction::North)
}

/// The machine's air handler on `dir`, if a slice-1 machine, one of the tubes or the junction
/// connects back.
///
/// The pneumatic face of both machines is `facing.opposite`, as
/// `canConnectPneumatic(side) { side == getRotation().getOpposite() }` says: a neighbour at
/// `dir` reaches us only through its own pneumatic face, so its `facing` must be `dir`. A tube
/// (`PressureTubeBlockEntity.canConnectPneumatic`) accepts every side but the closed or
/// module-blocked ones; the junction accepts every side off its axis.
fn air_neighbour(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    dir: Direction,
) -> Option<Neighbour> {
    // A machine accepts whatever side reaches it: its own face set is the one `dir` already is.
    let link = connected_handler(host, level, pos, dir, OwnRules::Machine)?;
    Some(Neighbour {
        pos: link.pos,
        key: link.key,
        air: link.handler.air,
        volume: link.handler.volume,
    })
}

/// A connected neighbour, read from its own saved compound.
struct Neighbour {
    pos: [i32; 3],
    /// The saved key a send to it must write.
    key: &'static str,
    air: i32,
    volume: i32,
}

/// Which handler stands at `pos`, if one does.
fn handler_kind_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<HandlerKind> {
    let block = level.block(host, pos)?;
    HandlerKind::of(&block.id(host))
}

// ---------------------------------------------------------------------------
// The tube tick
// ---------------------------------------------------------------------------

/// One server tick of a pressure tube (`PressureTubeBlockEntity.tickServer` plus its air
/// handler's `MachineAirHandler.disperseAir`).
///
/// The order is upstream's: find what is connected, disperse to the lower-pressure neighbours,
/// vent if the tube is a dead end, then show the connections on the block state.
fn tube_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let mut saved = std::mem::take(&mut event.entity.nbt);
    let before = saved.clone();
    let Some(level) = level_in_place(host) else {
        event.entity.nbt = saved;
        return;
    };
    let pos = event.pos;
    let Some(tube) = level
        .block(&*host, pos)
        .and_then(|block| Tube::of(&block.id(&*host)))
    else {
        event.entity.nbt = saved;
        return;
    };
    let volume = tube.volume();
    let air = read_int(&saved, KEY_AIR);
    let closed = closed_sides(&saved);
    let rules = TubeRules::of(&saved);

    // 1. The connected sides: every face that reaches an air handler and whose rules accept
    //    it (`canConnectPneumatic`: closed sides, modules and an inline module's axis).
    let mut connected = Sides::NONE;
    let mut links: Vec<Link> = Vec::new();
    for side in Side::ALL {
        if let Some(link) =
            connected_handler(&*host, level, pos, direction(side), OwnRules::Tube(rules))
        {
            connected.insert(side);
            links.push(link);
        }
    }

    // 2. The network's dispersion: each strictly lower-pressure neighbour takes its share of
    //    the air by volume, and the tube keeps the rest (never backwards). A regulator on a
    //    side caps what leaves through it, so that neighbour stops at the threshold
    //    (`RegulatorModule.getMaxDispersion`). The air leaves this tube now and reaches the
    //    neighbour at `level_tick_post` (`apply_pending`).
    let mine = Handler::new(air, volume);
    let theirs: Vec<Handler> = links.iter().map(|link| link.handler).collect();
    let (left, moved) = disperse_to_lower(mine, &theirs);
    let mut air = left;
    let regulators = regulator_sides(&saved);
    let flows = flow_sides(&saved);
    // What the flow detectors on this tube counted this tick: the air it actually sent
    // through their sides (`FlowDetectorModule.onAirDispersion`), reset every tick.
    let mut flow = 0;
    let threshold = regulator::threshold(
        level
            .dimension()
            .id(&*host)
            .as_deref()
            .map_or(0, |dimension| redstone_at(dimension, pos)),
    );
    for (link, send) in links.iter().zip(moved) {
        let allowed = if regulators.has(link.side) {
            send.min(regulator::max_dispersion(
                threshold,
                link.handler.pressure(),
                link.handler.volume,
            ))
        } else {
            send
        };
        // What the regulator held back stays in this tube: upstream subtracts only the air it
        // actually disperses (`addAir(-air)` after the cap), never the whole share.
        air += send - allowed;
        if flows.has(link.side) {
            flow += allowed;
        }
        send_air(level, link.pos, link.key, allowed);
    }

    // 2b. The overpressure check - or, with a safety valve on the tube, its branch
    //     (`MachineAirHandler.tick`'s `safetyLeakDir`): the valve replaces the check, caps
    //     the pressure at the tube's critical one and vents from its side above its threshold.
    let prev_air = read_int(&saved, KEY_PREV_AIR);
    let valve_venting = if valve_sides(&saved).is_empty() {
        if overpressure_check(
            host,
            level,
            pos,
            OverpressureInput {
                air,
                volume,
                danger: tube.danger_pressure(),
                critical: tube.critical_pressure(),
                prev_air,
            },
        ) {
            event.entity.nbt = saved;
            return;
        }
        false
    } else {
        let threshold = safety_valve::threshold(tube.danger_pressure());
        let was_venting = read_int(&saved, KEY_SAFETY_LEAKING) != 0;
        let venting = safety_valve::venting(pressure(air, volume), threshold, was_venting);
        write_int(&mut saved, KEY_SAFETY_LEAKING, i32::from(venting));
        air = safety_valve::capped_air(air, volume, tube.critical_pressure());
        venting
    };
    write_int(&mut saved, KEY_PREV_AIR, air);

    // 3. The leak: the safety valve's vent while it is venting, else a dead end vents what
    //    it cannot keep (a closed side stops the dead-end vent). A module also stops it:
    //    upstream's `couldLeak` is false as soon as any module sits on the tube.
    if valve_venting {
        air -= leak(air, volume);
    } else if module_sides(&saved).is_empty() && tube_leaks(connected, closed) {
        air -= tube_leak(air, volume);
    }
    write_int(&mut saved, KEY_AIR, air);

    // 3b. The modules' redstone levels, published for `block_signal` (it gets no level handle
    //     and no block entity), and the neighbours re-notified when a level changed, as
    //     `AbstractRedstoneEmittingModule.setRedstone` calls `updateNeighbors` only then.
    let gauges = gauge_sides(&saved);
    if (!gauges.is_empty() || !flows.is_empty())
        && let Some(dimension) = level.dimension().id(&*host)
    {
        let readings = ModuleReadings {
            gauge: ModuleReading {
                sides: gauges.to_bits(),
                level: gauge::redstone(pressure(air, volume)),
            },
            flow: ModuleReading {
                sides: flows.to_bits(),
                level: flow::redstone(flow),
            },
        };
        if publish_signals(&dimension, pos, readings)
            && let Some(state) = level.block_state(&*host, pos)
        {
            let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::Neighbours);
        }
    }
    // 4. The six connection booleans the blockstate draws (upstream's model data).
    let shown = visual_sides(connected, closed);
    let mut touched = saved != before;
    if let Some(state) = level.block_state(&*host, pos) {
        // `KNOWN_SHAPE`: these writes must not trigger neighbour shape updates.
        // The tubes stand on the chorus-plant `PipeBlock` template, whose
        // neighbour update recomputes every side from adjacency alone
        // (`pipe_connects`: same block or the `connects_to` tag) — it would
        // flip a wrench-closed side straight back to true whenever a
        // neighbour's own write triggered it (hosted runs 49658851343 /
        // 49660578351: tick read back east=false, rest state east=true).
        // Clients are still told (`CLIENTS`).
        let flags = (BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE).bits();
        for side in Side::ALL {
            let wanted = if shown.has(side) { "true" } else { "false" };
            if property(&*host, state, side.name()).as_deref() != Some(wanted) {
                host.set_block_property_with(pos, side.name(), wanted, flags);
                touched = true;
            }
        }
    }
    event.entity.nbt = saved;
    if !touched {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

/// The junction's `axis` block state: the one axis no side connects through
/// (`BlockStateProperties.AXIS`, default `y`).
fn junction_axis(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Axis> {
    let state = level.block_state(host, pos)?;
    property(host, state, PROP_AXIS).and_then(|value| Axis::of_name(&value))
}

/// One server tick of the tube junction (`TubeJunctionBlockEntity`): each of its two air
/// handlers ticks on its own - dispersion among the neighbours of its crossing axis, then its
/// own overpressure check - and neither vents: upstream never gives a junction handler a leak
/// direction (`PressureTubeBlockEntity.tickServer` is what calls `setSideLeaking`, and the
/// junction is not a pressure tube).
fn junction_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let mut saved = std::mem::take(&mut event.entity.nbt);
    let before = saved.clone();
    let Some(level) = level_in_place(host) else {
        event.entity.nbt = saved;
        return;
    };
    let pos = event.pos;
    let Some(axis) = junction_axis(&*host, level, pos) else {
        event.entity.nbt = saved;
        return;
    };
    // [main, second], upstream's `airHandler` and `tube2Handler`.
    let mut airs = [read_int(&saved, KEY_AIR), read_int(&saved, KEY_AIR2)];
    // Each handler keeps its own `prevAir` for its own overpressure check.
    let mut prev = [
        read_int(&saved, KEY_PREV_AIR),
        read_int(&saved, KEY_PREV_AIR2),
    ];
    // One tick per handler, upstream's `airHandlerMap.keySet().forEach(h -> h.tick(this))`.
    for channel in Channel::ALL {
        let index = channel.index();
        let mut links: Vec<Link> = Vec::new();
        for side in Side::ALL {
            if junction::channel(axis, side) != Some(channel) {
                continue;
            }
            if let Some(link) = connected_handler(
                &*host,
                level,
                pos,
                direction(side),
                OwnRules::Junction(axis),
            ) {
                links.push(link);
            }
        }
        let theirs: Vec<Handler> = links.iter().map(|link| link.handler).collect();
        let (left, moved) = disperse_to_lower(Handler::new(airs[index], junction::VOLUME), &theirs);
        airs[index] = left;
        for (link, send) in links.iter().zip(moved) {
            send_air(level, link.pos, link.key, send);
        }
        if overpressure_check(
            host,
            level,
            pos,
            OverpressureInput {
                air: airs[index],
                volume: junction::VOLUME,
                danger: junction::DANGER_PRESSURE,
                critical: CRITICAL_PRESSURE,
                prev_air: prev[index],
            },
        ) {
            event.entity.nbt = saved;
            return;
        }
        prev[index] = airs[index];
    }
    write_int(&mut saved, KEY_AIR, airs[0]);
    write_int(&mut saved, KEY_AIR2, airs[1]);
    write_int(&mut saved, KEY_PREV_AIR, prev[0]);
    write_int(&mut saved, KEY_PREV_AIR2, prev[1]);
    let changed = saved != before;
    event.entity.nbt = saved;
    if !changed {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

/// A connected air handler as a tube sees it.
struct Link {
    pos: [i32; 3],
    /// The tube's own side the connection leaves through (the regulator caps by it).
    side: Side,
    /// The saved key a send to that handler must write (the junction has two handlers).
    key: &'static str,
    handler: Handler,
}

/// The compound key one of a junction's channels is saved under.
fn channel_key(channel: Channel) -> &'static str {
    match channel {
        Channel::Main => KEY_AIR,
        Channel::Second => KEY_AIR2,
    }
}

/// The handler a tube reaches on `dir`, if the neighbour accepts a connection on the face
/// pointing back: a machine on its pneumatic face, another tube on any side its rules accept,
/// or the junction on any side off its axis. Both ends' saved rules apply
/// (`canConnectPneumatic` on each).
fn connected_handler(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    dir: Direction,
    own: OwnRules,
) -> Option<Link> {
    let side = side_of_direction(dir)?;
    if !own.accepts(side) {
        return None;
    }
    let at = offset(pos, dir);
    let kind = handler_kind_at(host, level, at)?;
    let back = side.opposite();
    match kind {
        HandlerKind::Machine(_) => {
            let state = level.block_state(host, at)?;
            let facing =
                property(host, state, PROP_FACING).and_then(|value| parse_direction(&value))?;
            if facing != dir {
                return None;
            }
        }
        HandlerKind::Vortex => {
            // The vortex tube connects air on every side off its facing axis; its two
            // ends are the hot and cold heat exchangers (`canConnectPneumatic`).
            let state = level.block_state(host, at)?;
            let facing = property(host, state, PROP_FACING)
                .and_then(|value| parse_direction(&value))
                .and_then(side_of_direction)?;
            if !vortex::connects(facing, back) {
                return None;
            }
        }
        HandlerKind::Station => {
            // The station accepts a connection on its facing side or DOWN.
            let state = level.block_state(host, at)?;
            let facing = property(host, state, PROP_FACING)
                .and_then(|value| parse_direction(&value))
                .unwrap_or(Direction::North);
            if !OwnRules::Station(facing).accepts(back) {
                return None;
            }
        }
        // The thermal compressor connects air on the Y axis only.
        HandlerKind::Thermal if !thermal::connects(back) => return None,
        // The plant accepts every side but the one behind its facing, never UP.
        HandlerKind::ThermoPlant => {
            let state = level.block_state(host, at)?;
            let facing = property(host, state, PROP_FACING)
                .and_then(|value| parse_direction(&value))
                .unwrap_or(Direction::North);
            if !OwnRules::ThermoPlant(facing).accepts(back) {
                return None;
            }
        }
        // The mixer accepts every side but its facing, never UP.
        HandlerKind::FluidMixer => {
            let state = level.block_state(host, at)?;
            let facing = property(host, state, PROP_FACING)
                .and_then(|value| parse_direction(&value))
                .unwrap_or(Direction::North);
            if !OwnRules::FluidMixer(facing).accepts(back) {
                return None;
            }
        }
        // The refinery blocks have no air handler (fluid and heat only).
        HandlerKind::Refinery | HandlerKind::RefineryOutput => return None,
        _ => {}
    }
    let entity = host.block_entity(level, at)?;
    let data = entity.data(host).unwrap_or_default();
    let (handler, key) = match kind {
        HandlerKind::Machine(_) => (
            Handler::new(read_int(&data, KEY_AIR), kind.volume()),
            KEY_AIR,
        ),
        HandlerKind::Tube(_) => {
            // The tube's own rules on the face pointing back: a closed side, a module, or an
            // inline module on another axis refuses the connection.
            if !TubeRules::of(&data).accepts(back) {
                return None;
            }
            (
                Handler::new(read_int(&data, KEY_AIR), kind.volume()),
                KEY_AIR,
            )
        }
        HandlerKind::Junction => {
            // The junction connects off its axis only, and the face reaches the handler
            // whose crossing axis it lies on (`getAirHandler`).
            let axis = junction_axis(host, level, at)?;
            let (channel, air) = junction::handler_air(
                axis,
                back,
                read_int(&data, KEY_AIR),
                read_int(&data, KEY_AIR2),
            )?;
            (Handler::new(air, kind.volume()), channel_key(channel))
        }
        HandlerKind::Station => (
            Handler::new(read_int(&data, KEY_AIR), kind.volume()),
            KEY_AIR,
        ),
        HandlerKind::Vortex => (
            Handler::new(read_int(&data, KEY_AIR), kind.volume()),
            KEY_AIR,
        ),
        HandlerKind::Thermal => (
            Handler::new(read_int(&data, KEY_AIR), kind.volume()),
            KEY_AIR,
        ),
        HandlerKind::ThermoPlant => (
            Handler::new(read_int(&data, KEY_AIR), kind.volume()),
            KEY_AIR,
        ),
        HandlerKind::FluidMixer => (
            Handler::new(read_int(&data, KEY_AIR), kind.volume()),
            KEY_AIR,
        ),
        // The controller is the assembly system's only air handler; the platform and
        // the two robots are not.
        HandlerKind::Assembly(kind) => {
            if kind != AssemblyKind::Controller {
                return None;
            }
            (
                Handler::new(read_int(&data, KEY_AIR), kind.volume()),
                KEY_AIR,
            )
        }
        // Answered above: the refinery blocks are not air handlers.
        HandlerKind::Refinery | HandlerKind::RefineryOutput => return None,
    };
    Some(Link {
        pos: at,
        side,
        key,
        handler,
    })
}

/// What a handler's own sides accept (`canConnectPneumatic`): a machine accepts every side
/// reaching its pneumatic face, a tube its saved rules, the junction every side off its axis,
/// the charging station its facing side and `down`, the vortex tube every side off its facing
/// axis.
#[derive(Clone, Copy, Debug)]
enum OwnRules {
    Machine,
    Tube(TubeRules),
    Junction(Axis),
    Station(Direction),
    Vortex(Side),
    Thermal,
    ThermoPlant(Direction),
    FluidMixer(Direction),
    AssemblyController,
}

impl OwnRules {
    /// Whether this handler accepts a connection on `side`.
    fn accepts(self, side: Side) -> bool {
        match self {
            Self::Machine => true,
            Self::Tube(rules) => rules.accepts(side),
            Self::Junction(axis) => junction::connects(axis, side),
            // `ChargingStationBlockEntity.canConnectPneumatic`: getRotation() or DOWN.
            Self::Station(facing) => side_of_direction(facing) == Some(side) || side == Side::Down,
            Self::Vortex(facing) => vortex::connects(facing, side),
            // `ThermalCompressorBlockEntity.canConnectPneumatic`: the Y axis only.
            Self::Thermal => thermal::connects(side),
            // `ThermoPlantBlockEntity.canConnectPneumatic`: every side but the one
            // behind the facing, and never UP.
            Self::ThermoPlant(facing) => {
                side_of_direction(facing.opposite()) != Some(side) && side != Side::Up
            }
            Self::FluidMixer(facing) => fluid_mixer_connects(facing, side),
            // `AssemblyControllerBlockEntity.canConnectPneumatic`: every side but UP.
            Self::AssemblyController => side != Side::Up,
        }
    }
}

/// `FluidMixerBlockEntity.canConnectPneumatic`: every side but the facing itself, never UP.
fn fluid_mixer_connects(facing: Direction, side: Side) -> bool {
    side != Side::Up && side_of_direction(facing) != Some(side)
}

/// The wrench-closed sides saved on a tube's compound.
fn closed_sides(nbt: &Compound) -> Sides {
    Sides::from_bits((read_int(nbt, KEY_CLOSED_SIDES) & 0b11_1111) as u8)
}

/// The safety-valve module sides saved on a tube's compound.
fn valve_sides(nbt: &Compound) -> Sides {
    module_sides_of(nbt, Module::SafetyValve)
}

/// The pressure-gauge module sides saved on a tube's compound.
fn gauge_sides(nbt: &Compound) -> Sides {
    module_sides_of(nbt, Module::PressureGauge)
}

/// The regulator module sides saved on a tube's compound (upstream allows one inline module).
fn regulator_sides(nbt: &Compound) -> Sides {
    module_sides_of(nbt, Module::Regulator)
}

/// The flow-detector module sides saved on a tube's compound (inline too).
fn flow_sides(nbt: &Compound) -> Sides {
    module_sides_of(nbt, Module::FlowDetector)
}

/// One module type's sides saved on a tube's compound.
fn module_sides_of(nbt: &Compound, module: Module) -> Sides {
    Sides::from_bits((read_int(nbt, module.key()) & 0b11_1111) as u8)
}

/// Every module side: one module fits a side upstream (`mayPlaceModule`), so the union is the
/// "a module sits here" test and what the readout prints.
fn module_sides(nbt: &Compound) -> Sides {
    Module::ALL.into_iter().fold(Sides::NONE, |all, module| {
        all.union(module_sides_of(nbt, module))
    })
}

/// What a tube's connections consult (`PressureTubeBlockEntity.canConnectPneumatic`): its
/// wrench-closed sides, its module sides, and the one inline module's side, if any.
#[derive(Clone, Copy, Debug, Default)]
struct TubeRules {
    closed: Sides,
    modules: Sides,
    inline: Option<Side>,
}

impl TubeRules {
    /// The rules saved in a tube's compound.
    fn of(nbt: &Compound) -> Self {
        Self {
            closed: closed_sides(nbt),
            modules: module_sides(nbt),
            inline: regulator_sides(nbt).union(flow_sides(nbt)).the_only(),
        }
    }

    /// Whether this tube accepts a connection on `side`.
    fn accepts(self, side: Side) -> bool {
        regulator::accepts_connection(self.closed, self.modules, self.inline, side)
    }
}

/// The [`Side`] a game [`Direction`] names (the inverse of [`direction`]).
fn side_of_direction(dir: Direction) -> Option<Side> {
    Side::ALL.into_iter().find(|side| direction(*side) == dir)
}

/// The [`Side`] a wrench click focuses, from the hit point's offset from the block centre:
/// upstream's `getFocusedTubeSide` — a hit on a connected arm names that arm's side, a hit on
/// the core names the face hit; both are the dominant axis of the offset.
fn side_of_hit_point(offset: [f64; 3]) -> Side {
    let axis = (0..3)
        .max_by(|&a, &b| {
            offset[a]
                .abs()
                .partial_cmp(&offset[b].abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(0);
    let positive = offset[axis] >= 0.0;
    match (axis, positive) {
        (0, true) => Side::East,
        (0, false) => Side::West,
        (1, true) => Side::Up,
        (1, false) => Side::Down,
        (_, true) => Side::South,
        (_, false) => Side::North,
    }
}

/// Whether two sides share an axis (upstream's neighbour auto-close test).
fn same_axis(a: Side, b: Side) -> bool {
    a.opposite() == b || a == b
}

/// A feedback line: the harness's only window into the wrench hooks (the SDK exports no
/// logger), read back by `PCW …` greps in `tools/e2e.sh`.
fn say(host: &mut dyn ServerHost, text: String) {
    tell(host, Text::literal(text));
}

/// A feedback line carrying a component: the manometer's lines stay translatable, so the
/// client localizes them as upstream's `displayClientMessage` does.
fn tell(host: &mut dyn ServerHost, text: Text) {
    let _ = host.commands().feedback(text);
}

/// The tube side a click focuses, from the hit point's offset from the block centre
/// (upstream's `getFocusedTubeSide`).
fn focused_side(click: &BlockClick<'_>) -> Side {
    side_of_hit_point([
        click.hit.point[0] - f64::from(click.pos[0]) - 0.5,
        click.hit.point[1] - f64::from(click.pos[1]) - 0.5,
        click.hit.point[2] - f64::from(click.pos[2]) - 0.5,
    ])
}

/// Right-clicking a tube with a tube module: install it on the focused side
/// (`PressureTubeBlock.tryPlaceModule` and `PressureTubeBlockEntity.mayPlaceModule` - no
/// module there yet, the side not wrench-closed). Any other item returns `None`.
///
/// The item is not consumed: the pin hands the clicked stack to the hook read-only
/// ([`BlockClick::stack`]) and exposes no inventory write, so upstream's
/// `heldStack.shrink(1)` outside creative has no route here (recorded deviation).
fn install_module(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let stack = click.stack?;
    let held = stack.item().id(&*host).to_owned();
    let module = Module::of(&held)?;
    let dimension = click.dimension.key().id();
    let Some(level) = host.level(dimension) else {
        say(host, format!("PCV no level for dimension {dimension}"));
        return None;
    };
    let side = focused_side(click);
    let Some(entity) = host.block_entity(level, click.pos) else {
        say(host, "PCV no block entity at the tube".into());
        return None;
    };
    let data = entity.data(&*host).unwrap_or_default();
    let rules = TubeRules::of(&data);
    if rules.closed.has(side) {
        say(
            host,
            format!("PCV module refused: side {} is closed", side.name()),
        );
        return None;
    }
    if rules.modules.has(side) {
        say(
            host,
            format!("PCV module refused: side {} already has one", side.name()),
        );
        return None;
    }
    if module.is_inline() {
        // PressureTubeBlockEntity.mayPlaceModule: one inline module per tube, and it may not
        // go on a side that already reaches a neighbour (it is placed in line, not on a stub).
        if rules.inline.is_some() {
            say(
                host,
                "PCV module refused: the tube already has an inline module".into(),
            );
            return None;
        }
        if connected_handler(
            &*host,
            level,
            click.pos,
            direction(side),
            OwnRules::Tube(rules),
        )
        .is_some()
        {
            say(
                host,
                format!("PCV module refused: side {} is connected", side.name()),
            );
            return None;
        }
    }
    let mut sides = module_sides_of(&data, module);
    sides.insert(side);
    let mut patch = Compound::new();
    write_int(&mut patch, module.key(), i32::from(sides.to_bits()));
    if entity.merge_data(&mut *host, patch).is_err() {
        say(host, "PCV merge_data refused".into());
        return None;
    }
    say(
        host,
        format!("PCV installed {} side={}", module.name(), side.name()),
    );
    Some(InteractionResult::SuccessServer)
}

/// Sneak-right-clicking a tube with a module on the focused side: detach it
/// (`PressureTubeBlock.onWrenched`), dropping the module item outside creative, and leave
/// the tube standing. Answers `None` when no module sits there (the tube is dismantled).
fn detach_module(
    host: &mut dyn ServerHost,
    level: LevelRef,
    click: &BlockClick<'_>,
    player: PlayerRef,
) -> Option<InteractionResult> {
    let side = focused_side(click);
    let entity = host.block_entity(level, click.pos)?;
    let data = entity.data(&*host).unwrap_or_default();
    let module = Module::ALL
        .into_iter()
        .find(|module| module_sides_of(&data, *module).has(side))?;
    let mut sides = module_sides_of(&data, module);
    sides.remove(side);
    let mut patch = Compound::new();
    write_int(&mut patch, module.key(), i32::from(sides.to_bits()));
    if module == Module::SafetyValve {
        // SafetyValveModule.onRemoved disables the venting and clears the leak side.
        write_int(&mut patch, KEY_SAFETY_LEAKING, 0);
    } else {
        forget_module(click.dimension.key().id(), click.pos, module);
    }
    if entity.merge_data(&mut *host, patch).is_err() {
        say(host, "PCV merge_data refused".into());
        return None;
    }
    let creative = player.game_mode(&*host) == Some(GameMode::Creative);
    let mut dropped = false;
    if !creative
        && let Ok(item_id) = Identifier::parse(module.item())
        && let Some(item) = host.item_key(&item_id)
    {
        let [x, y, z] = click.pos;
        dropped = level
            .spawn_item(
                host,
                f64::from(x) + 0.5,
                f64::from(y) + 0.5,
                f64::from(z) + 0.5,
                ItemStack::of(item),
                10,
            )
            .ok()
            .flatten()
            .is_some();
    }
    say(
        host,
        format!(
            "PCV removed {} side={} dropped={dropped}",
            module.name(),
            side.name()
        ),
    );
    Some(InteractionResult::SuccessServer)
}

/// Right-clicking a tube with the pneumatic wrench: toggle the clicked side closed/open
/// (`PressureTubeBlock.useItemOn`), including upstream's neighbour rule — closing a side
/// also closes the facing side of an adjacent tube whose every connection lies along that
/// axis, so the dead end it would strand does not vent. The sneak half (dismantle) is the
/// wrench item's own click, [`WrenchPart`].
fn wrench_toggle(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let Some(stack) = click.stack else {
        say(host, "PCW no held stack".into());
        return None;
    };
    let held = stack.item().id(&*host).to_owned();
    if held != WRENCH {
        say(host, format!("PCW held item is {held}, not the wrench"));
        return None;
    }
    let side = focused_side(click);
    say(
        host,
        format!(
            "PCW wrench hit face={:?} point={:?} side={}",
            click.hit.face,
            click.hit.point,
            side.name()
        ),
    );
    let dimension = click.dimension.key().id();
    let Some(level) = host.level(dimension) else {
        say(host, format!("PCW no level for dimension {dimension}"));
        return None;
    };
    if !matches!(
        handler_kind_at(&*host, level, click.pos),
        Some(HandlerKind::Tube(_))
    ) {
        say(host, "PCW clicked block is not a tube".into());
        return None;
    }
    let Some(entity) = host.block_entity(level, click.pos) else {
        say(host, "PCW no block entity at the tube".into());
        return None;
    };
    let data = entity.data(&*host).unwrap_or_default();
    let mut closed = closed_sides(&data);

    // Upstream's neighbour rule, read from the state before this click lands.
    let neighbour_to_close = if closed.has(side) {
        None
    } else {
        let at = offset(click.pos, direction(side));
        match handler_kind_at(&*host, level, at) {
            Some(HandlerKind::Tube(_)) => {
                let theirs = host
                    .block_entity(level, at)
                    .and_then(|entity| entity.data(&*host))
                    .unwrap_or_default();
                let rules = TubeRules::of(&theirs);
                let theirs_links: Vec<Side> = Side::ALL
                    .into_iter()
                    .filter(|other| {
                        connected_handler(
                            &*host,
                            level,
                            at,
                            direction(*other),
                            OwnRules::Tube(rules),
                        )
                        .is_some()
                    })
                    .collect();
                (!theirs_links.is_empty()
                    && theirs_links.iter().all(|other| same_axis(*other, side)))
                .then_some(at)
            }
            _ => None,
        }
    };

    closed.toggle(side);
    let mut patch = Compound::new();
    write_int(&mut patch, KEY_CLOSED_SIDES, i32::from(closed.to_bits()));
    if entity.merge_data(&mut *host, patch).is_err() {
        say(host, "PCW merge_data refused".into());
        return None;
    }
    say(
        host,
        format!("PCW toggled {} closed={}", side.name(), closed.to_bits()),
    );

    if let Some(at) = neighbour_to_close
        && let Some(other) = host.block_entity(level, at)
    {
        let mut theirs = closed_sides(&other.data(&*host).unwrap_or_default());
        theirs.toggle(side.opposite());
        let mut patch = Compound::new();
        write_int(&mut patch, KEY_CLOSED_SIDES, i32::from(theirs.to_bits()));
        let _ = other.merge_data(&mut *host, patch);
    }
    // `PneumaticWrenchItem` spends its 50 mL on a successful `onWrenched`, not in creative.
    let creative = host
        .player(click.player)
        .and_then(|player| player.game_mode(&*host))
        == Some(GameMode::Creative);
    if let charging::WrenchUse::Allowed { spend } = charging::wrench_use(item_air(stack), creative)
    {
        spend_held_air(host, click, spend);
    }
    Some(InteractionResult::SuccessServer)
}

/// A [`Side`] as the game's direction.
fn direction(side: Side) -> Direction {
    match side {
        Side::Down => Direction::Down,
        Side::Up => Direction::Up,
        Side::North => Direction::North,
        Side::South => Direction::South,
        Side::West => Direction::West,
        Side::East => Direction::East,
    }
}

/// The level the server is ticking now: the one a block-entity tick runs in.
fn level_in_place(host: &dyn ServerHost) -> Option<LevelRef> {
    host.levels()
        .list_levels()
        .into_iter()
        .find(|&level| level.in_place(host))
}

/// A block state property's value, as `/setblock` writes it.
fn property(host: &dyn Host, state: mod_api::BlockState, name: &str) -> Option<String> {
    let facts = host.block_states();
    state
        .property(&facts, name)
        .ok()
        .flatten()
        .map(str::to_owned)
}

/// A block state's `facing` value as a [`Direction`].
fn parse_direction(value: &str) -> Option<Direction> {
    match value {
        "down" => Some(Direction::Down),
        "up" => Some(Direction::Up),
        "north" => Some(Direction::North),
        "south" => Some(Direction::South),
        "west" => Some(Direction::West),
        "east" => Some(Direction::East),
        _ => None,
    }
}

fn offset(pos: [i32; 3], dir: Direction) -> [i32; 3] {
    let [dx, dy, dz] = dir.normal();
    [pos[0] + dx, pos[1] + dy, pos[2] + dz]
}

// ---------------------------------------------------------------------------
// The `/pneumaticcraft` harness controls
// ---------------------------------------------------------------------------

/// The commands (`native_register_commands`, API 8). Upstream has none: they exist so the
/// harness can read and set a machine without a GUI or a pressure network (precedent
/// `/powah info|set`, `/charginggadgets energy`).
pub(crate) fn declare_commands(commands: &mut Vec<Command>) {
    commands.push(Command::new("pneumaticcraft info <pos:block_pos>"));
    commands.push(Command::op(
        "pneumaticcraft air <pos:block_pos> <amount:integer>",
        2,
    ));
    commands.push(Command::op(
        "pneumaticcraft energy <pos:block_pos> <amount:integer>",
        2,
    ));
    // The refinery's harness controls: seed its input tank through the real fluid
    // capability, and set a heat exchanger's temperature (a refinery needs 373 K and has
    // no fuel of its own in this port).
    commands.push(Command::op(
        "pneumaticcraft fluid <pos:block_pos> <fluid:id> <amount:integer>",
        2,
    ));
    commands.push(Command::op(
        "pneumaticcraft heat <pos:block_pos> <kelvin:integer>",
        2,
    ));
    // The plant's harness slot control: set its input slot through the real container
    // (upstream's GUI is the only door and it is not ported).
    commands.push(Command::op(
        "pneumaticcraft item <pos:block_pos> <item:id> <amount:integer>",
        2,
    ));
    // The mirror of `fluid` for an output tank: take fluid back out through the real
    // capability, as a pipe or a bucket would.
    commands.push(Command::op(
        "pneumaticcraft drain <pos:block_pos> <amount:integer>",
        2,
    ));
}

/// `/pneumaticcraft info|air|energy` (`native_perform_command`, API 8).
pub(crate) fn run_command(host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
    let literals: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
    let pos = block_pos(event.command.argument("pos"));
    let amount = match event.command.argument("amount") {
        Some(CommandArgumentValue::Integer(amount)) => Some(*amount),
        _ => None,
    };
    let fluid = match event.command.argument("fluid") {
        Some(CommandArgumentValue::String(fluid)) => Some(fluid.as_str()),
        _ => None,
    };
    let kelvin = match event.command.argument("kelvin") {
        Some(CommandArgumentValue::Integer(kelvin)) => Some(*kelvin),
        _ => None,
    };
    let item = match event.command.argument("item") {
        Some(CommandArgumentValue::String(item)) => Some(item.as_str()),
        _ => None,
    };
    let line = match (literals.as_slice(), pos, amount) {
        (["pneumaticcraft", "info"], Some(pos), _) => readout(host, pos),
        (["pneumaticcraft", "air"], Some(pos), Some(amount)) => match set_air(host, pos, amount) {
            // The machine clamps at the critical pressure, so the reply states what it stored,
            // not what was asked for (the 0.1.0 line repeated the request).
            Some(stored) => format!("PneumaticCraft at {pos:?}: air set to {stored} mL."),
            None => format!("{pos:?} is not a PneumaticCraft machine."),
        },
        (["pneumaticcraft", "energy"], Some(pos), Some(amount)) => {
            match set_energy(host, pos, amount) {
                Some(stored) => format!("PneumaticCraft at {pos:?}: FE set to {stored}."),
                None => format!("{pos:?} is not a PneumaticCraft machine."),
            }
        }
        (["pneumaticcraft", "fluid"], Some(pos), Some(amount)) => {
            let Some(fluid) = fluid else {
                return Flow::Continue;
            };
            fill_fluid(host, pos, fluid, amount)
        }
        (["pneumaticcraft", "heat"], Some(pos), _) => {
            let Some(kelvin) = kelvin else {
                return Flow::Continue;
            };
            match set_heat(host, pos, kelvin) {
                Some(stored) => format!("PneumaticCraft at {pos:?}: heat set to {stored} K."),
                None => format!("{pos:?} is not a heat machine."),
            }
        }
        (["pneumaticcraft", "item"], Some(pos), Some(amount)) => {
            let Some(item) = item else {
                return Flow::Continue;
            };
            set_item(host, pos, item, amount)
        }
        (["pneumaticcraft", "drain"], Some(pos), Some(amount)) => drain_fluid(host, pos, amount),
        _ => return Flow::Continue,
    };
    let _ = host.commands().feedback(Text::literal(line));
    Flow::Cancel
}

/// The command's `<pos:block_pos>` argument.
fn block_pos(argument: Option<&CommandArgumentValue>) -> Option<[i32; 3]> {
    match argument? {
        CommandArgumentValue::BlockPos(pos) => Some(*pos),
        _ => None,
    }
}

/// What `/pneumaticcraft info` prints about one machine.
pub(crate) struct Sight<'a> {
    pub(crate) id: &'a str,
    pub(crate) pos: [i32; 3],
    pub(crate) air: i32,
    pub(crate) volume: i32,
    pub(crate) energy: i32,
    pub(crate) temperature: f64,
    pub(crate) active: &'a str,
    /// A tube's real connections; `None` for a machine, which has one pneumatic face.
    pub(crate) links: Option<usize>,
    /// A tube's wrench-closed sides as bits; `None` for a machine.
    pub(crate) closed: Option<u8>,
    /// A tube's safety-valve module sides as bits; `None` for a machine.
    pub(crate) modules: Option<u8>,
    /// A junction's second handler's air (`tube2` upstream); `None` for a one-handler block.
    pub(crate) air2: Option<i32>,
    /// The charging station's slot item and the air it carries; `None` for every other block.
    pub(crate) slot: Option<(String, i32)>,
    /// A charging station's speed upgrades; `None` for every other block.
    pub(crate) speed: Option<u32>,
    /// The vortex tube's cold hull exchanger temperature; `None` for every other block.
    pub(crate) cold: Option<f64>,
    pub(crate) now: i64,
}

impl Sight<'_> {
    /// The report line, one field per number the model owns: the 0.1.0 e2e parses every one.
    pub(crate) fn line(&self) -> String {
        // A heat block has no air handler: its volume is 0, and pressure(0, 0) is NaN.
        let bar = if self.volume > 0 {
            pressure(self.air, self.volume)
        } else {
            0.0
        };
        let line = format!(
            "PC {} {:?} air={} volume={} bar={:.3} fe={} temp={:.1} eff={} active={} t={}",
            self.id,
            self.pos,
            self.air,
            self.volume,
            bar,
            self.energy,
            self.temperature,
            heat_efficiency(self.temperature),
            self.active,
            self.now
        );
        let line = match self.links {
            Some(links) => format!("{line} links={links}"),
            None => line,
        };
        let line = match self.closed {
            Some(closed) => format!("{line} closed={closed}"),
            None => line,
        };
        let line = match self.modules {
            Some(modules) => format!("{line} modules={modules}"),
            None => line,
        };
        let line = match self.air2 {
            Some(air2) => format!("{line} air2={air2} bar2={:.3}", pressure(air2, self.volume)),
            None => line,
        };
        let line = match &self.slot {
            Some((item, air)) => format!("{line} slot={item} slot_air={air}"),
            None => line,
        };
        let line = match self.speed {
            Some(speed) => format!("{line} speed={speed}"),
            None => line,
        };
        match self.cold {
            Some(cold) => format!("{line} cold={cold:.1}"),
            None => line,
        }
    }
}

/// `/pneumaticcraft info <pos>`: one line the harness parses.
fn readout(host: &mut dyn ServerHost, pos: [i32; 3]) -> String {
    let Some(level) = level_in_place(host) else {
        return format!("{pos:?} is not a mod block entity.");
    };
    let Some(entity) = host.block_entity(level, pos) else {
        return format!("{pos:?} is not a mod block entity.");
    };
    let Some(block) = level.block(&*host, pos) else {
        return format!("{pos:?} is not a mod block entity.");
    };
    let id = block.id(&*host);
    let data = entity.data(&*host).unwrap_or_default();
    let state = level.block_state(&*host, pos);
    // A heat block answers the same line: no air handler, its saved temperature, and its
    // heat connections in the `links` field.
    if let Some(kind) = HeatKind::of(&id) {
        let facing = state
            .and_then(|state| property(&*host, state, PROP_FACING))
            .and_then(|value| parse_direction(&value))
            .unwrap_or(Direction::North);
        let own = match kind {
            HeatKind::Pipe => OwnHeat::Pipe,
            HeatKind::Sink => OwnHeat::Sink(facing),
        };
        let sight = Sight {
            id: &id,
            pos,
            air: 0,
            volume: 0,
            energy: 0,
            temperature: read_double(&data, KEY_TEMPERATURE).unwrap_or(AMBIENT_TEMPERATURE),
            active: "false",
            links: Some(heat_connections(&*host, level, pos, own).len()),
            closed: None,
            modules: None,
            air2: None,
            slot: None,
            speed: None,
            cold: None,
            now: level.game_time(&*host).unwrap_or(0),
        };
        return sight.line();
    }
    // The refinery blocks: the controller's input tank and refining state, an output's tank.
    if id == REFINERY || id == REFINERY_OUTPUT {
        return refinery_readout(&*host, level, pos, &id, &data);
    }
    // The plant: both tanks, both slots, its progress and its matched recipe.
    if id == THERMO_PLANT {
        return thermopneumatic_readout(&*host, level, pos, &id, &data, entity);
    }
    // The mixer: its three tanks, its output slot, its progress and its matched recipe.
    if id == FLUID_MIXER {
        return fluid_mixer_readout(&*host, level, pos, &id, &data, entity);
    }
    // The assembly blocks: the controller's program and status, the platform's held
    // stack, a robot's step.
    if AssemblyKind::of(&id).is_some() {
        return assembly_readout(&*host, level, pos, &id, &data, entity);
    }
    let Some(kind) = HandlerKind::of(&id) else {
        return format!("{pos:?} is a {id} not a PneumaticCraft machine.");
    };
    let active = state
        .and_then(|state| property(&*host, state, PROP_ACTIVE))
        .unwrap_or_else(|| "false".to_owned());
    // A tube, the junction and the station hold air and nothing else: no FE buffer, no heat
    // exchanger. The vortex's hot exchanger is its default saved temperature.
    let (energy, temperature) = match kind {
        HandlerKind::Machine(_) | HandlerKind::Vortex => (
            read_int(&data, KEY_ENERGY).clamp(0, ENERGY_CAPACITY),
            read_double(&data, KEY_TEMPERATURE).unwrap_or(AMBIENT_TEMPERATURE),
        ),
        // The thermal compressor has four hull exchangers and no single one: its
        // line's temperature is their mean (the harness reads one number).
        HandlerKind::Thermal => {
            let hull = hull_temperatures(&data);
            (0, hull.iter().sum::<f64>() / 4.0)
        }
        _ => (0, AMBIENT_TEMPERATURE),
    };
    // The vortex's second hull exchanger; no other block has a second temperature.
    let cold = match kind {
        HandlerKind::Vortex => {
            Some(read_double(&data, KEY_COLD_TEMPERATURE).unwrap_or(AMBIENT_TEMPERATURE))
        }
        _ => None,
    };
    let own = match kind {
        HandlerKind::Machine(_) => None,
        HandlerKind::Tube(_) => Some(OwnRules::Tube(TubeRules::of(&data))),
        HandlerKind::Junction => junction_axis(&*host, level, pos).map(OwnRules::Junction),
        HandlerKind::Station => Some(OwnRules::Station(station_facing(&*host, level, pos))),
        HandlerKind::Vortex => level
            .block_state(&*host, pos)
            .and_then(|state| property(&*host, state, PROP_FACING))
            .and_then(|value| parse_direction(&value))
            .and_then(side_of_direction)
            .map(OwnRules::Vortex),
        HandlerKind::Thermal => Some(OwnRules::Thermal),
        // Handled before this match: the refinery blocks, the plant, the mixer and
        // the assembly blocks print their own line.
        HandlerKind::Refinery
        | HandlerKind::RefineryOutput
        | HandlerKind::ThermoPlant
        | HandlerKind::FluidMixer
        | HandlerKind::Assembly(_) => None,
    };
    let sight = Sight {
        id: &id,
        pos,
        air: read_int(&data, KEY_AIR),
        volume: kind.volume(),
        energy,
        temperature,
        active: &active,
        links: own.map(|rules| {
            // A handler's *real* connections, which the block state cannot tell from the
            // opposite side a tube shows for a single one.
            Side::ALL
                .into_iter()
                .filter(|side| {
                    connected_handler(&*host, level, pos, direction(*side), rules).is_some()
                })
                .count()
        }),
        closed: match kind {
            HandlerKind::Tube(_) => Some(closed_sides(&data).to_bits()),
            _ => None,
        },
        modules: match kind {
            HandlerKind::Tube(_) => Some(module_sides(&data).to_bits()),
            _ => None,
        },
        air2: match kind {
            HandlerKind::Junction => Some(read_int(&data, KEY_AIR2)),
            _ => None,
        },
        slot: match kind {
            HandlerKind::Station => entity
                .item_slot(&*host, CHARGE_SLOT)
                .ok()
                .flatten()
                .map(|stack| (stack.item().id(&*host).to_owned(), item_air(&stack))),
            _ => None,
        },
        speed: match kind {
            HandlerKind::Station => Some(upgrade_count(
                &*host,
                &station_items(&*host, entity),
                SPEED_UPGRADE,
            )),
            _ => None,
        },
        cold,
        now: level.game_time(&*host).unwrap_or(0),
    };
    sight.line()
}

/// `/pneumaticcraft info` on a refinery block: the controller's input tank, output count,
/// matched recipe and work timer (plus its exchanger temperature), or an output's own tank.
fn refinery_readout(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    id: &str,
    data: &Compound,
) -> String {
    let tank = tank_of(data);
    let sight = Sight {
        id,
        pos,
        air: 0,
        volume: 0,
        energy: 0,
        temperature: read_double(data, KEY_TEMPERATURE).unwrap_or(AMBIENT_TEMPERATURE),
        active: "false",
        links: None,
        closed: None,
        modules: None,
        air2: None,
        slot: None,
        speed: None,
        cold: None,
        now: level.game_time(host).unwrap_or(0),
    };
    let mut line = sight.line();
    line.push_str(&format!(
        " tank={} x{}/{}",
        tank.fluid.as_deref().unwrap_or("empty"),
        tank.amount,
        tank.capacity
    ));
    if id == REFINERY {
        let outputs = refinery_outputs(host, level, pos);
        let recipe = refinery::find_recipe(
            tank.fluid.as_deref().unwrap_or(""),
            tank.amount,
            outputs.len(),
        );
        line.push_str(&format!(" outputs={}", outputs.len()));
        if let Some(recipe) = recipe {
            line.push_str(&format!(" recipe={}", recipe.id));
        }
        line.push_str(&format!(" work={}", read_int(data, KEY_WORK_TIMER)));
    }
    line
}

/// `/pneumaticcraft info` on a plant: both tanks, both item slots, the crafting
/// progress and the matched recipe, over the usual air/temperature line.
fn thermopneumatic_readout(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    id: &str,
    data: &Compound,
    entity: BlockEntityRef,
) -> String {
    let input = tank_at(data, 0, thermopneumatic::TANK_CAPACITY);
    let output = tank_at(data, 1, thermopneumatic::TANK_CAPACITY);
    let input_item = entity.item_slot(host, PLANT_INPUT_SLOT).ok().flatten();
    let output_item = entity.item_slot(host, PLANT_OUTPUT_SLOT).ok().flatten();
    let facing = level
        .block_state(host, pos)
        .and_then(|state| property(host, state, PROP_FACING))
        .and_then(|value| parse_direction(&value))
        .unwrap_or(Direction::North);
    let links = Side::ALL
        .into_iter()
        .filter(|side| {
            connected_handler(
                host,
                level,
                pos,
                direction(*side),
                OwnRules::ThermoPlant(facing),
            )
            .is_some()
        })
        .count();
    let sight = Sight {
        id,
        pos,
        air: read_int(data, KEY_AIR),
        volume: thermopneumatic::VOLUME,
        energy: 0,
        temperature: read_double(data, KEY_TEMPERATURE).unwrap_or(AMBIENT_TEMPERATURE),
        active: "false",
        links: Some(links),
        closed: None,
        modules: None,
        air2: None,
        slot: None,
        speed: None,
        cold: None,
        now: level.game_time(host).unwrap_or(0),
    };
    let input_id = input_item
        .as_ref()
        .map(|stack| stack.item().id(host).to_owned());
    let recipe =
        thermopneumatic::find_recipe(input.fluid.as_deref().unwrap_or(""), input_id.as_deref());
    let item = |stack: &Option<ItemStack>| match stack {
        Some(stack) => format!("{} x{}", stack.item().id(host), stack.count()),
        None => "empty x0".to_owned(),
    };
    let mut line = sight.line();
    line.push_str(&format!(
        " tank={} x{}/{} out={} x{}/{} item={} out_item={} progress={} recipe={}",
        input.fluid.as_deref().unwrap_or("empty"),
        input.amount,
        input.capacity,
        output.fluid.as_deref().unwrap_or("empty"),
        output.amount,
        output.capacity,
        item(&input_item),
        item(&output_item),
        read_float(data, KEY_PROGRESS) as i32,
        recipe.map_or("none", |recipe| recipe.id),
    ));
    line
}

/// `/pneumaticcraft info` on the mixer: its three tanks, its output slot, the progress and
/// the matched recipe, over the usual air line.
fn fluid_mixer_readout(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    id: &str,
    data: &Compound,
    entity: BlockEntityRef,
) -> String {
    let input1 = tank_at(data, 0, fluid_mixer::TANK_CAPACITY);
    let input2 = tank_at(data, 1, fluid_mixer::TANK_CAPACITY);
    let output = tank_at(data, 2, fluid_mixer::TANK_CAPACITY);
    let output_item = entity.item_slot(host, MIXER_OUTPUT_SLOT).ok().flatten();
    let facing = level
        .block_state(host, pos)
        .and_then(|state| property(host, state, PROP_FACING))
        .and_then(|value| parse_direction(&value))
        .unwrap_or(Direction::North);
    let rules = OwnRules::FluidMixer(facing);
    let links = Side::ALL
        .into_iter()
        .filter(|side| connected_handler(host, level, pos, direction(*side), rules).is_some())
        .count();
    let sight = Sight {
        id,
        pos,
        air: read_int(data, KEY_AIR),
        volume: fluid_mixer::VOLUME,
        energy: 0,
        temperature: AMBIENT_TEMPERATURE,
        active: "false",
        links: Some(links),
        closed: None,
        modules: None,
        air2: None,
        slot: None,
        speed: None,
        cold: None,
        now: level.game_time(host).unwrap_or(0),
    };
    let recipe = fluid_mixer::find_recipe(
        input1.fluid.as_deref().unwrap_or(""),
        input2.fluid.as_deref().unwrap_or(""),
    );
    let item = match &output_item {
        Some(stack) => format!("{} x{}", stack.item().id(host), stack.count()),
        None => "empty x0".to_owned(),
    };
    let mut line = sight.line();
    line.push_str(&format!(
        " tank={} x{}/{} in2={} x{}/{} out={} x{}/{} out_item={} progress={} recipe={}",
        input1.fluid.as_deref().unwrap_or("empty"),
        input1.amount,
        input1.capacity,
        input2.fluid.as_deref().unwrap_or("empty"),
        input2.amount,
        input2.capacity,
        output.fluid.as_deref().unwrap_or("empty"),
        output.amount,
        output.capacity,
        item,
        read_float(data, KEY_PROGRESS) as i32,
        recipe.map_or("none", |recipe| recipe.id),
    ));
    line
}

/// `/pneumaticcraft air <pos> <mL>`: set the handler's amount through the same clamp the model
/// owns (never above the critical pressure). Answers what the block will store.
fn set_air(host: &mut dyn ServerHost, pos: [i32; 3], amount: i32) -> Option<i32> {
    let level = level_in_place(host)?;
    let kind = handler_kind_at(&*host, level, pos)?;
    let data = host
        .block_entity(level, pos)
        .and_then(|entity| entity.data(&*host))
        .unwrap_or_default();
    let temperature = read_double(&data, KEY_TEMPERATURE).unwrap_or(AMBIENT_TEMPERATURE);
    let clamped = match kind {
        HandlerKind::Machine(Kind::Flux) => {
            let mut machine = FluxCompressor::new(0, 0, temperature);
            machine.set_air(amount);
            machine.air
        }
        HandlerKind::Machine(Kind::Dynamo) => {
            let mut machine = PneumaticDynamo::new(0, 0, temperature);
            machine.set_air(amount);
            machine.air
        }
        HandlerKind::Tube(tube) => tube.clamped_air(amount),
        // The junction's two handlers both take TIER_TWO's ceiling. The command has no side
        // argument, so it sets the main channel only; the readout prints both.
        HandlerKind::Junction => {
            amount.clamp(0, harness_ceiling(CRITICAL_PRESSURE, junction::VOLUME))
        }
        // The station is a tier-two handler of 1,000 mL, like a machine.
        HandlerKind::Station => amount.clamp(
            0,
            harness_ceiling(CRITICAL_PRESSURE, charging::CHARGING_STATION_VOLUME),
        ),
        // The vortex tube is a 2,000 mL tier-two handler.
        HandlerKind::Vortex => amount.clamp(0, harness_ceiling(CRITICAL_PRESSURE, vortex::VOLUME)),
        // The thermal compressor is a 5,000 mL tier-one-half handler (critical 12 bar).
        HandlerKind::Thermal => amount.clamp(
            0,
            harness_ceiling(thermal::CRITICAL_PRESSURE, thermal::VOLUME),
        ),
        // The plant is a 3,000 mL tier-one-half handler (critical 12 bar).
        HandlerKind::ThermoPlant => amount.clamp(
            0,
            harness_ceiling(thermopneumatic::CRITICAL_PRESSURE, thermopneumatic::VOLUME),
        ),
        // The mixer is a 3,000 mL tier-one handler (critical 7 bar).
        HandlerKind::FluidMixer => amount.clamp(
            0,
            harness_ceiling(fluid_mixer::CRITICAL_PRESSURE, fluid_mixer::VOLUME),
        ),
        // The assembly controller is a 2,000 mL tier-one handler (critical 7 bar); the
        // platform and the two robots have no air handler.
        HandlerKind::Assembly(AssemblyKind::Controller) => amount.clamp(
            0,
            harness_ceiling(assembly::CRITICAL_PRESSURE, assembly::CONTROLLER_VOLUME),
        ),
        HandlerKind::Assembly(_) => return None,
        // The refinery blocks hold fluid, not air: no air command reaches them.
        HandlerKind::Refinery | HandlerKind::RefineryOutput => return None,
    };
    // Queued, not merged now: a write made inside the level tick is lost when the handler's own
    // tick writes its starting compound back (`Pending`).
    queue(Pending::SetAir {
        level,
        pos,
        air: clamped,
    });
    Some(clamped)
}

/// `/pneumaticcraft energy <pos> <FE>`: set the buffer's amount, clamped to its capacity. A tube
/// has no buffer, so it is refused.
fn set_energy(host: &mut dyn ServerHost, pos: [i32; 3], amount: i32) -> Option<i32> {
    let level = level_in_place(host)?;
    if !matches!(
        handler_kind_at(&*host, level, pos)?,
        HandlerKind::Machine(_)
    ) {
        return None;
    }
    host.block_entity(level, pos)?;
    let stored = amount.clamp(0, ENERGY_CAPACITY);
    queue(Pending::SetEnergy {
        level,
        pos,
        energy: stored,
    });
    Some(stored)
}

/// `/pneumaticcraft fluid <pos> <fluid> <mB>`: insert into the block's first fluid tank
/// through its real `horizon:fluids` capability, as a bucket or a neighbour would (never a
/// direct NBT write). Answers the line the harness parses.
fn fill_fluid(host: &mut dyn ServerHost, pos: [i32; 3], fluid: &str, amount: i32) -> String {
    let Some(level) = level_in_place(host) else {
        return "no level".to_owned();
    };
    let Some(key) = host.fluid_key(fluid) else {
        return format!("unknown fluid {fluid}");
    };
    let resource = FluidResource::of(&FluidStack::new(key, 1));
    let want = u32::try_from(amount.max(0)).unwrap_or(0);
    // A fluid mixer routes a fill between its two input tanks
    // (`FluidMixerBlockEntity.MixerFluidHandler.fill`); every other block takes it in its
    // first tank.
    let order: &[usize] = if matches!(
        handler_kind_at(&*host, level, pos),
        Some(HandlerKind::FluidMixer)
    ) {
        let saved = host
            .block_entity(level, pos)
            .and_then(|entity| entity.data(&*host))
            .unwrap_or_default();
        let held1 = tank_at(&saved, 0, fluid_mixer::TANK_CAPACITY).fluid;
        let held2 = tank_at(&saved, 1, fluid_mixer::TANK_CAPACITY).fluid;
        fluid_mixer::fill_order(held1.as_deref(), held2.as_deref(), fluid)
    } else {
        &[0]
    };
    let mut inserted = 0u32;
    let mut received = order.first().copied().unwrap_or(0);
    for index in order {
        for _ in 0..16 {
            if inserted >= want {
                break;
            }
            let took = host
                .transaction(|host, tx| -> Result<u32, ()> {
                    let Some(tanks) = level.capability(host, &FLUIDS, pos, None) else {
                        return Ok(0);
                    };
                    Ok(tanks.insert(host, tx, *index, &resource, want - inserted))
                })
                .unwrap_or(0);
            if took == 0 {
                break;
            }
            inserted += took;
            received = *index;
        }
        if inserted >= want {
            break;
        }
    }
    let tank = host
        .block_entity(level, pos)
        .and_then(|entity| entity.data(&*host))
        .map(|data| tank_at(&data, received, fluid_mixer::TANK_CAPACITY))
        .unwrap_or_else(|| refinery::Tank::new(refinery::TANK_CAPACITY));
    format!(
        "filled {pos:?}: inserted {inserted} mB of {fluid}; tank {} x{}/{}",
        tank.fluid.as_deref().unwrap_or("empty"),
        tank.amount,
        tank.capacity
    )
}

/// `/pneumaticcraft item <pos> <item> <count>`: set the plant's input slot through the
/// real container, as a hopper or a menu would (never a direct NBT write). Answers the
/// line the harness parses.
fn set_item(host: &mut dyn ServerHost, pos: [i32; 3], item: &str, count: i32) -> String {
    let Some(level) = level_in_place(host) else {
        return "no level".to_owned();
    };
    let slot = match handler_kind_at(&*host, level, pos) {
        Some(HandlerKind::ThermoPlant) => PLANT_INPUT_SLOT,
        // The assembly controller's program slot and the platform's held slot.
        Some(HandlerKind::Assembly(AssemblyKind::Controller)) => PROGRAM_SLOT,
        Some(HandlerKind::Assembly(AssemblyKind::Platform)) => PLATFORM_SLOT,
        _ => return format!("{pos:?} is not a PneumaticCraft machine."),
    };
    let Some(entity) = host.block_entity(level, pos) else {
        return format!("{pos:?} is not a mod block entity.");
    };
    let stack = if count <= 0 {
        None
    } else {
        let key = Identifier::parse(item)
            .ok()
            .and_then(|id| host.item_key(&id));
        match key.and_then(|key| ItemStack::new(key, count as u32)) {
            Some(stack) => Some(stack),
            None => return format!("unknown item {item}"),
        }
    };
    let stored = host
        .transaction(|host, tx| -> Result<bool, ()> {
            Ok(entity
                .set_item_slot(host, tx, slot, stack.clone())
                .unwrap_or(false))
        })
        .unwrap_or(false);
    let slot_text = entity
        .item_slot(&*host, slot)
        .ok()
        .flatten()
        .map(|stack| format!("{} x{}", stack.item().id(&*host), stack.count()))
        .unwrap_or_else(|| "empty x0".to_owned());
    format!("PneumaticCraft at {pos:?}: item set={stored} slot {slot_text}.")
}

/// `/pneumaticcraft drain <pos> <mB>`: take fluid out of the block's second (output)
/// tank through the real `horizon:fluids` capability, as a pipe or a bucket would
/// (never a direct NBT write). Answers the line the harness parses.
fn drain_fluid(host: &mut dyn ServerHost, pos: [i32; 3], amount: i32) -> String {
    let Some(level) = level_in_place(host) else {
        return "no level".to_owned();
    };
    let want = u32::try_from(amount.max(0)).unwrap_or(0);
    // The plant's output is its second tank; the mixer's is its third.
    let index = if matches!(
        handler_kind_at(&*host, level, pos),
        Some(HandlerKind::FluidMixer)
    ) {
        2
    } else {
        1
    };
    let took = host
        .transaction(|host, tx| -> Result<u32, ()> {
            let Some(tanks) = level.capability(host, &FLUIDS, pos, None) else {
                return Ok(0);
            };
            let Some(resource) = tanks.resource(host, index) else {
                return Ok(0);
            };
            Ok(tanks.extract(host, tx, index, &resource, want))
        })
        .unwrap_or(0);
    let output = host
        .block_entity(level, pos)
        .and_then(|entity| entity.data(&*host))
        .map(|data| tank_at(&data, index, fluid_mixer::TANK_CAPACITY))
        .unwrap_or_else(|| refinery::Tank::new(fluid_mixer::TANK_CAPACITY));
    format!(
        "drained {pos:?}: took {took} mB; output {} x{}/{}",
        output.fluid.as_deref().unwrap_or("empty"),
        output.amount,
        output.capacity
    )
}

/// `/pneumaticcraft heat <pos> <kelvin>`: set a refinery block's or the plant's
/// heat-exchanger temperature, clamped to upstream's 0..2273 range. Answers the stored
/// temperature.
fn set_heat(host: &mut dyn ServerHost, pos: [i32; 3], kelvin: i32) -> Option<i32> {
    let level = level_in_place(host)?;
    if !matches!(
        handler_kind_at(&*host, level, pos),
        Some(HandlerKind::Refinery | HandlerKind::RefineryOutput | HandlerKind::ThermoPlant)
    ) {
        return None;
    }
    let entity = host.block_entity(level, pos)?;
    let stored = kelvin.clamp(0, heat::MAX_TEMPERATURE as i32);
    let mut patch = Compound::new();
    write_double(&mut patch, KEY_TEMPERATURE, f64::from(stored));
    entity.merge_data(&mut *host, patch).ok()?;
    Some(stored)
}

// ---------------------------------------------------------------------------
// Saved-compound reads
// ---------------------------------------------------------------------------

fn read_int(nbt: &Compound, key: &str) -> i32 {
    match nbt.get(&key.into()) {
        Some(Tag::Int(value)) => *value,
        _ => 0,
    }
}

fn write_int(nbt: &mut Compound, key: &str, value: i32) {
    nbt.insert(key.into(), Tag::Int(value));
}

/// A saved double, kept as its IEEE bits (`Tag::Double`); `None` when absent or another type.
fn read_double(nbt: &Compound, key: &str) -> Option<f64> {
    match nbt.get(&key.into()) {
        Some(Tag::Double(bits)) => Some(f64::from_bits(*bits)),
        _ => None,
    }
}

fn write_double(nbt: &mut Compound, key: &str, value: f64) {
    nbt.insert(key.into(), Tag::Double(value.to_bits()));
}

/// A saved float, kept as its IEEE bits (`Tag::Float`); 0.0 when absent or another type.
fn read_float(nbt: &Compound, key: &str) -> f32 {
    match nbt.get(&key.into()) {
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        _ => 0.0,
    }
}

fn write_float(nbt: &mut Compound, key: &str, value: f32) {
    nbt.insert(key.into(), Tag::Float(value.to_bits()));
}

/// A saved boolean (`Tag::Byte`, as NBT writes a Java boolean); false when absent.
fn read_bool(nbt: &Compound, key: &str) -> bool {
    matches!(nbt.get(&key.into()), Some(Tag::Byte(1)))
}

fn write_bool(nbt: &mut Compound, key: &str, value: bool) {
    nbt.insert(key.into(), Tag::Byte(if value { 1 } else { 0 }));
}

/// A saved string; `None` when absent or another type.
fn read_string(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(value)) => Some(value.to_string_lossy()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{VOLUME_FLUX_COMPRESSOR, VOLUME_PNEUMATIC_DYNAMO};

    #[test]
    fn the_two_machines_declare_the_same_hundred_thousand_fe_buffer() {
        let buffer = battery();
        assert_eq!(buffer.capacity, ENERGY_CAPACITY, "100,000 FE each");
        assert_eq!(buffer.max_insert, ENERGY_CAPACITY);
        assert_eq!(buffer.max_extract, ENERGY_CAPACITY);
        assert_eq!(
            buffer.insert_faces, [true; 6],
            "a declaration is keyed by the block, not the state, so all six faces"
        );
        assert_eq!(buffer.extract_faces, [true; 6]);
    }

    #[test]
    fn the_two_machines_have_their_own_volumes() {
        assert_eq!(Kind::Flux.volume(), VOLUME_FLUX_COMPRESSOR);
        assert_eq!(Kind::Dynamo.volume(), VOLUME_PNEUMATIC_DYNAMO);
        assert_eq!(Kind::of(FLUX), Some(Kind::Flux));
        assert_eq!(Kind::of(DYNAMO), Some(Kind::Dynamo));
        assert_eq!(Kind::of("minecraft:stone"), None);
    }

    #[test]
    fn the_pneumatic_face_is_behind_the_coil() {
        assert_eq!(Kind::Flux.default_facing(), Direction::North);
        assert_eq!(Kind::Dynamo.default_facing(), Direction::Up);
        assert_eq!(Direction::East.opposite(), Direction::West);
        assert_eq!(Direction::Up.opposite(), Direction::Down);
        for (value, direction) in [
            ("down", Direction::Down),
            ("up", Direction::Up),
            ("north", Direction::North),
            ("south", Direction::South),
            ("west", Direction::West),
            ("east", Direction::East),
        ] {
            assert_eq!(parse_direction(value), Some(direction), "{value}");
        }
        assert_eq!(parse_direction("sideways"), None);
    }

    #[test]
    fn the_active_cadence_is_upstreams() {
        assert_eq!(Kind::Flux.active_mask(), 0x7, "FluxCompressorBlockEntity");
        assert_eq!(
            Kind::Dynamo.active_mask(),
            0xf,
            "PneumaticDynamoBlockEntity"
        );
    }

    #[test]
    fn the_three_tubes_are_one_block_entity_type_over_three_blocks() {
        assert_eq!(TUBE_TYPE, "pressure_tube");
        assert_eq!(
            TUBE_BLOCKS,
            [
                "pressure_tube",
                "reinforced_pressure_tube",
                "advanced_pressure_tube"
            ],
            "the type's blocks, as ModBlocks declares them"
        );
        for tube in [Tube::Pressure, Tube::Reinforced, Tube::Advanced] {
            assert_eq!(
                HandlerKind::of(tube.id()),
                Some(HandlerKind::Tube(tube)),
                "{} is a tube handler",
                tube.id()
            );
            assert_eq!(HandlerKind::Tube(tube).volume(), tube.volume());
        }
        assert_eq!(
            HandlerKind::of(FLUX),
            Some(HandlerKind::Machine(Kind::Flux)),
            "a machine stays a machine handler"
        );
        assert_eq!(HandlerKind::of("minecraft:stone"), None);
    }

    #[test]
    fn the_tubes_have_no_energy_buffer() {
        // `set_energy` refuses a tube: only a machine answers the FE harness command.
        for tube in [Tube::Pressure, Tube::Reinforced, Tube::Advanced] {
            assert!(
                !matches!(HandlerKind::of(tube.id()), Some(HandlerKind::Machine(_))),
                "{} must not take FE",
                tube.id()
            );
        }
    }

    #[test]
    fn the_saved_compound_round_trips_its_keys_and_types() {
        let mut nbt = Compound::new();
        assert_eq!(read_int(&nbt, KEY_AIR), 0, "an absent key reads 0");
        assert_eq!(read_double(&nbt, KEY_TEMPERATURE), None);
        write_int(&mut nbt, KEY_AIR, 1_600);
        write_double(&mut nbt, KEY_TEMPERATURE, 300.875);
        assert_eq!(read_int(&nbt, KEY_AIR), 1_600);
        assert_eq!(read_double(&nbt, KEY_TEMPERATURE), Some(300.875));
        assert_eq!(
            nbt.get(&KEY_AIR.into()),
            Some(&Tag::Int(1_600)),
            "the energy capability and the air amount are ints, as 0.1.0 wrote them"
        );
        assert_eq!(
            nbt.get(&KEY_TEMPERATURE.into()),
            Some(&Tag::Double(300.875f64.to_bits())),
            "the heat exchanger is a double"
        );
        assert_eq!(
            read_int(&nbt, KEY_TEMPERATURE),
            0,
            "a double read as an int is 0, never a wrong number"
        );
    }

    #[test]
    fn a_fresh_machine_reads_empty_at_ambient() {
        let nbt = Compound::new();
        assert_eq!(read_int(&nbt, KEY_AIR), 0);
        assert_eq!(read_int(&nbt, KEY_ENERGY), 0);
        assert_eq!(
            read_double(&nbt, KEY_TEMPERATURE).unwrap_or(AMBIENT_TEMPERATURE),
            AMBIENT_TEMPERATURE
        );
    }

    #[test]
    fn the_info_line_is_byte_identical_to_the_one_the_e2e_parses() {
        let sight = Sight {
            id: FLUX,
            pos: [302, 101, 0],
            air: 1_600,
            volume: VOLUME_FLUX_COMPRESSOR,
            energy: 96_000,
            temperature: 297.2,
            active: "true",
            links: None,
            closed: None,
            modules: None,
            air2: None,
            slot: None,
            speed: None,
            cold: None,
            now: 1_240,
        };
        assert_eq!(
            sight.line(),
            "PC pneumaticcraft:flux_compressor [302, 101, 0] air=1600 volume=10000 bar=0.160 \
             fe=96000 temp=297.2 eff=100 active=true t=1240"
        );
        let idle = Sight {
            id: DYNAMO,
            pos: [-8, 64, 12],
            air: 0,
            volume: VOLUME_PNEUMATIC_DYNAMO,
            energy: 0,
            temperature: 300.0,
            active: "false",
            links: None,
            closed: None,
            modules: None,
            air2: None,
            slot: None,
            speed: None,
            cold: None,
            now: 0,
        };
        assert_eq!(
            idle.line(),
            "PC pneumaticcraft:pneumatic_dynamo [-8, 64, 12] air=0 volume=10000 bar=0.000 \
             fe=0 temp=300.0 eff=100 active=false t=0"
        );
    }

    #[test]
    fn the_closed_sides_round_trip_the_saved_compound() {
        let mut nbt = Compound::new();
        assert_eq!(
            closed_sides(&nbt),
            Sides::NONE,
            "a fresh tube has no closed side"
        );
        write_int(
            &mut nbt,
            KEY_CLOSED_SIDES,
            i32::from(Sides::of([Side::East, Side::Up]).to_bits()),
        );
        assert_eq!(
            closed_sides(&nbt),
            Sides::of([Side::East, Side::Up]),
            "the wrench's bits survive the flat compound"
        );
        assert_eq!(
            nbt.get(&KEY_CLOSED_SIDES.into()),
            Some(&Tag::Int(0b100_010)),
            "east (32) and up (2) in Minecraft's side order"
        );
    }

    #[test]
    fn the_module_sides_round_trip_the_saved_compound() {
        let mut nbt = Compound::new();
        assert!(module_sides(&nbt).is_empty(), "a fresh tube has no module");
        write_int(
            &mut nbt,
            KEY_SAFETY_VALVE_SIDES,
            i32::from(Sides::of([Side::South]).to_bits()),
        );
        assert_eq!(
            module_sides(&nbt),
            Sides::of([Side::South]),
            "the installed module survives the flat compound"
        );
        assert_eq!(
            nbt.get(&KEY_SAFETY_VALVE_SIDES.into()),
            Some(&Tag::Int(0b001_000)),
            "south (8) in Minecraft's side order"
        );
        // The second module type is its own saved set; the readout's view is the union.
        write_int(
            &mut nbt,
            KEY_GAUGE_SIDES,
            i32::from(Sides::of([Side::East]).to_bits()),
        );
        assert_eq!(valve_sides(&nbt), Sides::of([Side::South]));
        assert_eq!(gauge_sides(&nbt), Sides::of([Side::East]));
        assert_eq!(
            module_sides(&nbt),
            Sides::of([Side::South, Side::East]),
            "one module per side, so the union is the whole map"
        );
        // The third module type: the inline regulator.
        write_int(
            &mut nbt,
            KEY_REGULATOR_SIDES,
            i32::from(Sides::of([Side::North]).to_bits()),
        );
        assert_eq!(regulator_sides(&nbt), Sides::of([Side::North]));
        let rules = TubeRules::of(&nbt);
        assert_eq!(rules.inline, Some(Side::North), "the regulator is inline");
        assert!(
            rules.accepts(Side::North),
            "the inline module's own side passes"
        );
        assert!(!rules.accepts(Side::West), "another axis is refused");
        assert!(
            !rules.accepts(Side::South),
            "a non-inline module refuses its side"
        );
        // The fourth module type: the inline flow detector, its own saved set.
        let mut detector = Compound::new();
        write_int(
            &mut detector,
            KEY_FLOW_DETECTOR_SIDES,
            i32::from(Sides::of([Side::West]).to_bits()),
        );
        assert_eq!(flow_sides(&detector), Sides::of([Side::West]));
        assert_eq!(
            module_sides(&detector),
            Sides::of([Side::West]),
            "the readout's union covers the flow detector too"
        );
        let detector_rules = TubeRules::of(&detector);
        assert_eq!(
            detector_rules.inline,
            Some(Side::West),
            "the flow detector is inline"
        );
        assert!(detector_rules.accepts(Side::West));
        assert!(!detector_rules.accepts(Side::Up), "another axis is refused");
        // The junction's two handlers are saved under two keys: a send must name the one
        // its channel is stored under.
        assert_eq!(channel_key(Channel::Main), KEY_AIR);
        assert_eq!(channel_key(Channel::Second), KEY_AIR2);
        assert_ne!(KEY_AIR, KEY_AIR2);
    }

    #[test]
    fn the_published_redstone_level_reads_back_and_forgets() {
        let dimension = "test:pneumaticcraft_redstone";
        let pos = [4, 5, 6];
        assert_eq!(redstone_at(dimension, pos), 0, "nothing published yet");
        publish_redstone(dimension, pos, 15);
        assert_eq!(redstone_at(dimension, pos), 15);
        publish_redstone(dimension, pos, 99);
        assert_eq!(redstone_at(dimension, pos), 15, "a level clamps to 15");
        publish_redstone(dimension, pos, 7);
        assert_eq!(
            redstone_at(dimension, pos),
            7,
            "the entry is updated in place"
        );
        forget_redstone(dimension, pos);
        assert_eq!(redstone_at(dimension, pos), 0, "a dismantled tube forgets");
    }

    #[test]
    fn the_published_module_readings_read_back_and_forget() {
        let dimension = "test:pneumaticcraft_signals";
        let pos = [1, 2, 3];
        assert_eq!(
            signals_at(dimension, pos),
            ModuleReadings::default(),
            "nothing published yet"
        );
        let gauge = ModuleReading {
            sides: Sides::of([Side::South]).to_bits(),
            level: 7,
        };
        let readings = ModuleReadings {
            gauge,
            flow: ModuleReading::default(),
        };
        assert!(
            publish_signals(dimension, pos, readings),
            "a new entry is a change"
        );
        assert_eq!(signals_at(dimension, pos), readings);
        assert!(
            !publish_signals(dimension, pos, readings),
            "the same value is not a change"
        );
        let flow = ModuleReading {
            sides: Sides::of([Side::East]).to_bits(),
            level: 3,
        };
        let both = ModuleReadings { gauge, flow };
        assert!(publish_signals(dimension, pos, both), "a new flow level is");
        assert_eq!(signals_at(dimension, pos), both);
        forget_module(dimension, pos, Module::PressureGauge);
        assert_eq!(
            signals_at(dimension, pos),
            ModuleReadings {
                gauge: ModuleReading::default(),
                flow,
            },
            "only the detached family is dropped"
        );
        forget_module(dimension, pos, Module::FlowDetector);
        assert_eq!(signals_at(dimension, pos), ModuleReadings::default());
        publish_signals(dimension, pos, both);
        forget_signals(dimension, pos);
        assert_eq!(
            signals_at(dimension, pos),
            ModuleReadings::default(),
            "a dismantled tube forgets everything"
        );
    }

    #[test]
    fn a_wrench_hit_focuses_its_dominant_axis() {
        // A core hit names the face hit; an arm hit (offset along the arm) names the arm.
        for (offset, side) in [
            ([0.0, -0.125, 0.0], Side::Down),
            ([0.0, 0.125, 0.0], Side::Up),
            ([0.0, 0.0, -0.125], Side::North),
            ([0.0, 0.0, 0.125], Side::South),
            ([-0.125, 0.0, 0.0], Side::West),
            ([0.125, 0.0, 0.0], Side::East),
            ([0.375, 0.0, 0.125], Side::East),
            ([-0.375, 0.05, -0.125], Side::West),
            ([0.05, 0.375, 0.1], Side::Up),
        ] {
            assert_eq!(side_of_hit_point(offset), side, "{offset:?}");
            assert_eq!(side_of_direction(direction(side)), Some(side), "{side:?}");
        }
    }

    #[test]
    fn a_tube_s_line_ends_with_its_real_connections() {
        let tube = Sight {
            id: "pneumaticcraft:pressure_tube",
            pos: [303, 101, 0],
            air: 500,
            volume: 1_000,
            energy: 0,
            temperature: 300.0,
            active: "false",
            links: Some(2),
            closed: Some(0),
            modules: Some(8),
            air2: None,
            slot: None,
            speed: None,
            cold: None,
            now: 1_240,
        };
        assert_eq!(
            tube.line(),
            "PC pneumaticcraft:pressure_tube [303, 101, 0] air=500 volume=1000 bar=0.500 \
             fe=0 temp=300.0 eff=100 active=false t=1240 links=2 closed=0 modules=8",
            "a tube's real connections, not the opposite side it shows, and its module sides"
        );
    }

    #[test]
    fn a_station_s_line_ends_with_its_slot_and_speed_upgrades() {
        let station = Sight {
            id: CHARGING_STATION,
            pos: [308, 101, -14],
            air: 19_000,
            volume: charging::CHARGING_STATION_VOLUME,
            energy: 0,
            temperature: 300.0,
            active: "false",
            links: Some(2),
            closed: None,
            modules: None,
            air2: None,
            slot: Some(("pneumaticcraft:manometer".to_owned(), 1_234)),
            speed: Some(2),
            cold: None,
            now: 4_200,
        };
        assert_eq!(
            station.line(),
            "PC pneumaticcraft:charging_station [308, 101, -14] air=19000 volume=1000 \
             bar=19.000 fe=0 temp=300.0 eff=100 active=false t=4200 links=2 \
             slot=pneumaticcraft:manometer slot_air=1234 speed=2"
        );
    }

    #[test]
    fn the_pad_visits_the_whole_player_inventory() {
        // Upstream iterates `Inventory.getContainerSize()` (41): main 0..36, the armour
        // 100..=103, the off hand -106, in this pin's `ItemPlace::PlayerSlot` numbering.
        let slots: Vec<i32> = pad_player_slots().collect();
        assert_eq!(slots.len(), 41);
        assert_eq!(slots.first(), Some(&0));
        assert_eq!(slots.get(35), Some(&35));
        assert_eq!(slots.get(36..40), Some(&[100, 101, 102, 103][..]));
        assert_eq!(slots.last(), Some(&OFF_HAND_SLOT));
    }

    #[test]
    fn the_heat_blocks_are_their_own_kinds_with_upstreams_capacities() {
        assert_eq!(HeatKind::of(HEAT_PIPE), Some(HeatKind::Pipe));
        assert_eq!(HeatKind::of(HEAT_SINK), Some(HeatKind::Sink));
        assert_eq!(HeatKind::of(FLUX), None, "a machine is not a heat block");
        assert_eq!(HeatKind::Pipe.capacity(), heat::PIPE_CAPACITY);
        assert_eq!(HeatKind::Sink.capacity(), heat::SINK_CAPACITY);
        assert_eq!(
            HeatKind::Sink.capacity(),
            5.0,
            "HeatSinkBlockEntity sets its hull exchanger to 5"
        );
    }

    #[test]
    fn a_heat_pipe_s_line_has_no_air_and_no_nan_bar() {
        let pipe = Sight {
            id: HEAT_PIPE,
            pos: [303, 101, 16],
            air: 0,
            volume: 0,
            energy: 0,
            temperature: 320.0,
            active: "false",
            links: Some(2),
            closed: None,
            modules: None,
            air2: None,
            slot: None,
            speed: None,
            cold: None,
            now: 42,
        };
        assert_eq!(
            pipe.line(),
            "PC pneumaticcraft:heat_pipe [303, 101, 16] air=0 volume=0 bar=0.000 fe=0 \
             temp=320.0 eff=100 active=false t=42 links=2",
            "a heat block has no air handler: its bar is 0, never NaN"
        );
    }

    #[test]
    fn the_vortex_s_three_temperatures_round_trip_the_saved_compound() {
        let mut nbt = Compound::new();
        assert_eq!(
            read_double(&nbt, KEY_TEMPERATURE),
            None,
            "a fresh vortex has no saved temperature"
        );
        write_double(&mut nbt, KEY_TEMPERATURE, 340.5);
        write_double(&mut nbt, KEY_COLD_TEMPERATURE, 259.5);
        write_double(&mut nbt, KEY_CONNECTOR_TEMPERATURE, 300.0);
        assert_eq!(read_double(&nbt, KEY_TEMPERATURE), Some(340.5));
        assert_eq!(read_double(&nbt, KEY_COLD_TEMPERATURE), Some(259.5));
        assert_eq!(read_double(&nbt, KEY_CONNECTOR_TEMPERATURE), Some(300.0));
        assert_ne!(
            KEY_TEMPERATURE, KEY_COLD_TEMPERATURE,
            "the hot and the cold side are separate keys"
        );
        assert_eq!(HandlerKind::of(VORTEX), Some(HandlerKind::Vortex));
        assert_eq!(HandlerKind::Vortex.volume(), vortex::VOLUME);
        assert_eq!(HandlerKind::Vortex.volume(), 2_000);
    }

    #[test]
    fn a_vortex_s_line_carries_both_sides() {
        let vortex = Sight {
            id: VORTEX,
            pos: [304, 101, 10],
            air: 20_000,
            volume: vortex::VOLUME,
            energy: 0,
            temperature: 340.5,
            active: "false",
            links: Some(2),
            closed: None,
            modules: None,
            air2: None,
            slot: None,
            speed: None,
            cold: Some(259.5),
            now: 900,
        };
        assert_eq!(
            vortex.line(),
            "PC pneumaticcraft:vortex_tube [304, 101, 10] air=20000 volume=2000 bar=10.000 \
             fe=0 temp=340.5 eff=95 active=false t=900 links=2 cold=259.5"
        );
    }

    #[test]
    fn the_thermal_compressor_s_six_temperatures_round_trip_the_saved_compound() {
        let mut nbt = Compound::new();
        for (index, key) in KEY_HULL_TEMPERATURES.into_iter().enumerate() {
            assert_eq!(read_double(&nbt, key), None, "a fresh compressor is empty");
            write_double(&mut nbt, key, 300.0 + index as f64);
        }
        write_double(&mut nbt, KEY_CONNECTOR_NS, 310.0);
        write_double(&mut nbt, KEY_CONNECTOR_EW, 320.0);
        assert_eq!(hull_temperatures(&nbt), [300.0, 301.0, 302.0, 303.0]);
        assert_eq!(read_double(&nbt, KEY_CONNECTOR_NS), Some(310.0));
        assert_eq!(read_double(&nbt, KEY_CONNECTOR_EW), Some(320.0));
        assert_eq!(
            KEY_HULL_TEMPERATURES,
            [
                "temperature_south",
                "temperature_west",
                "temperature_north",
                "temperature_east"
            ],
            "upstream's side0..side3 are get2DDataValue order"
        );
        assert_eq!(HandlerKind::of(THERMAL), Some(HandlerKind::Thermal));
        assert_eq!(HandlerKind::Thermal.volume(), thermal::VOLUME);
        assert_eq!(HandlerKind::Thermal.volume(), 5_000);
        assert!(
            !OwnRules::Thermal.accepts(Side::North),
            "the air handler connects on the Y axis only"
        );
        assert!(OwnRules::Thermal.accepts(Side::Up));
    }

    #[test]
    fn the_refinery_blocks_declare_one_tank_reached_from_every_face() {
        let tanks = refinery_tanks();
        assert_eq!(
            tanks.tanks,
            vec![refinery::TANK_CAPACITY],
            "one tank, upstream's NORMAL_TANK_CAPACITY"
        );
        assert_eq!(tanks.tanks, vec![16_000]);
        assert_eq!(
            tanks.faces,
            std::array::from_fn(|_| vec![0]),
            "every face reaches the tank"
        );
        assert_eq!(tanks.inputs, vec![0]);
        assert_eq!(tanks.outputs, vec![0]);
    }

    #[test]
    fn the_refinery_tank_round_trips_the_pin_shape() {
        let mut nbt = Compound::new();
        assert_eq!(
            tank_of(&nbt),
            refinery::Tank::new(refinery::TANK_CAPACITY),
            "an absent tank is empty"
        );
        let held = refinery::Tank::of(
            Some("pneumaticcraft:oil".to_owned()),
            200,
            refinery::TANK_CAPACITY,
        );
        set_tank(&mut nbt, &held);
        assert_eq!(tank_of(&nbt), held, "the tank survives the compound");
        let Some(Tag::List(entries)) = nbt.get(&"fluids".into()) else {
            panic!("the tank is not a fluids list");
        };
        assert_eq!(entries.len(), 1);
        let Some(Tag::Compound(entry)) = entries.first() else {
            panic!("the tank entry is not a compound");
        };
        assert_eq!(
            entry.get(&"Fluid".into()),
            Some(&Tag::String("pneumaticcraft:oil".into())),
            "the capability's Fluid name"
        );
        assert_eq!(entry.get(&"Amount".into()), Some(&Tag::Int(200)));
        // An empty tank writes the engine's empty fluid, as a drained capability does.
        set_tank(&mut nbt, &refinery::Tank::new(refinery::TANK_CAPACITY));
        let Some(Tag::List(entries)) = nbt.get(&"fluids".into()) else {
            panic!("the emptied tank is not a fluids list");
        };
        let Some(Tag::Compound(entry)) = entries.first() else {
            panic!("the emptied tank entry is not a compound");
        };
        assert_eq!(
            entry.get(&"Fluid".into()),
            Some(&Tag::String("minecraft:empty".into()))
        );
        assert_eq!(entry.get(&"Amount".into()), Some(&Tag::Int(0)));
    }

    #[test]
    fn the_refinery_blocks_hold_fluid_but_no_air() {
        assert_eq!(HandlerKind::of(REFINERY), Some(HandlerKind::Refinery));
        assert_eq!(
            HandlerKind::of(REFINERY_OUTPUT),
            Some(HandlerKind::RefineryOutput)
        );
        assert_eq!(HandlerKind::Refinery.volume(), 0, "no air handler");
        assert_eq!(HandlerKind::RefineryOutput.volume(), 0);
        assert_eq!(
            block_entity_type_id(REFINERY),
            Some("pneumaticcraft:refinery"),
            "a dismantled controller keeps its saved data"
        );
        assert_eq!(
            block_entity_type_id(REFINERY_OUTPUT),
            Some("pneumaticcraft:refinery_output")
        );
    }

    #[test]
    fn the_assembly_blocks_are_handlers_with_one_air_handler() {
        let blocks = [
            (ASSEMBLY_CONTROLLER, AssemblyKind::Controller),
            (ASSEMBLY_PLATFORM, AssemblyKind::Platform),
            (ASSEMBLY_DRILL, AssemblyKind::Drill),
            (ASSEMBLY_LASER, AssemblyKind::Laser),
        ];
        for (id, kind) in blocks {
            assert_eq!(
                HandlerKind::of(id),
                Some(HandlerKind::Assembly(kind)),
                "{id}"
            );
            assert_eq!(HandlerKind::Assembly(kind).volume(), kind.volume());
        }
        assert_eq!(
            AssemblyKind::Controller.volume(),
            assembly::CONTROLLER_VOLUME,
            "the controller is the system's air handler"
        );
        assert_eq!(
            AssemblyKind::Platform.volume(),
            0,
            "the platform holds items, not air"
        );
        assert_eq!(AssemblyKind::Drill.volume(), 0);
        assert_eq!(AssemblyKind::Laser.volume(), 0);
        assert_eq!(
            block_entity_type_id(ASSEMBLY_CONTROLLER),
            Some("pneumaticcraft:assembly_controller"),
            "a dismantled controller keeps its saved data"
        );
        assert_eq!(
            block_entity_type_id(ASSEMBLY_PLATFORM),
            Some("pneumaticcraft:assembly_platform")
        );
    }

    #[test]
    fn a_robot_round_trips_its_saved_compound() {
        let mut robot = assembly::Robot::new(assembly::Side::East);
        // A fresh robot's compound is empty and still reads back home.
        assert_eq!(robot_of(&Compound::new(), assembly::Side::East), robot);
        robot.target = assembly::Angles::hover(assembly::Side::South);
        robot.slow = true;
        let mut nbt = Compound::new();
        write_robot(&mut nbt, &robot);
        assert_eq!(
            robot_of(&nbt, assembly::Side::East),
            robot,
            "angles, target and slow mode"
        );
        assert_eq!(
            nbt.get(&KEY_SLOW_MODE.into()),
            Some(&Tag::Byte(1)),
            "a boolean is saved as NBT's byte"
        );
        assert!(read_bool(&nbt, KEY_SLOW_MODE));
        assert!(
            !read_bool(&Compound::new(), KEY_SLOW_MODE),
            "absent is false"
        );
    }
}
