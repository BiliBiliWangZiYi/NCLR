//! Game-side glue for Theurgy's calcination slice.
//!
//! [`crate::runtime`] is the pure truth — the jar's 86 recipes, the oven's progress rule and
//! the brazier's burn rule, and its own tests. This module is the only place that reads the
//! game and writes it back: the two block entities' saved compounds and item slots, the heat
//! sample, the clicks, the readouts.
//!
//! The 0.2.0 package replaced the retired `.hnmod` bundle; the mapping from the old hook
//! helpers to this module and to the Parts is in `notes.md` under
//! `## Migration to the SDK format`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};

use mod_api::{
    BlockClick, BlockEntityRef, BlockEntityTickEvent, BlockSide, BlockState, BreakBlockEvent,
    CanSurviveEvent, CapabilityKey, Command, CommandArgument, CommandArgumentValue, CommandSource,
    Compound, Direction, FLUIDS, Flow, FluidIdentity, FluidResource, FluidStack, Hand, Host,
    HostTransaction, ITEMS, Identifier, InteractionResult, ItemCraftedEvent, ItemKey, ItemPlace,
    ItemResource, ItemStack, LevelHost, LevelRef, LevelTicksHost, LivingEntityUseItemFinishEvent,
    MenuClickedEvent, MenuClosedEvent, MenuRef, MenuReplace, ModBlockEntityView, ModContainer,
    ModFluidTanks, PlayerRef, Registrar, ReleaseUsingEvent, RunModCommandEvent, ServerHost,
    StateForPlacementEvent, Tag, Text, UpdateShapeEvent, UseDurationEvent, UseItemEvent,
    UseItemOnEvent, UseOnEvent, UseWithoutItemEvent, WorldFluid, fluid_util,
};

use crate::accumulation::{self, AccBucketMove, AccStep, Accumulator};
use crate::caloric;
use crate::digestion::{self, DigestionBucketMove, DigestionStep, DigestionVat};
use crate::distillation::{self, Distiller};
use crate::fermentation::{self, Vat, VatBucketMove, VatStep};
use crate::filters::AttributeKind;
use crate::filters::{self, AppliedFilter, AttributeMode, AttributeTest, FilterEntry};
use crate::heat;
use crate::incubation::{self, IncubationStep, Incubator, VesselKind};
use crate::liquefaction::{self, BucketMove, Cauldron, CauldronStep};
use crate::logistics::{self, Facing};
use crate::reformation::{self, Catalyst, CatalystStep, Emitter, PedestalKind, ReformationStep};
use crate::runtime::{
    self, Brazier, Ingredient, LEVEL_ADMINS, Oven, Step, heat_sample_due, may_inspect,
};
use crate::wand::{self, LeafConfig, WandMode, WandState};

/// The four blocks (upstream `BlockRegistry`).
pub const OVEN: &str = "theurgy:calcination_oven";
pub const BRAZIER: &str = "theurgy:pyromantic_brazier";
pub const DISTILLER: &str = "theurgy:distiller";
pub const CAULDRON: &str = "theurgy:liquefaction_cauldron";
pub const VAT: &str = "theurgy:fermentation_vat";
pub const DIGESTION_VAT: &str = "theurgy:digestion_vat";
/// The block entity types, one per block (upstream's `BlockEntityRegistry`).
pub const OVEN_TYPE: &str = "calcination_oven";
pub const BRAZIER_TYPE: &str = "pyromantic_brazier";
pub const DISTILLER_TYPE: &str = "distiller";
pub const CAULDRON_TYPE: &str = "liquefaction_cauldron";
pub const VAT_TYPE: &str = "fermentation_vat";
pub const DIGESTION_VAT_TYPE: &str = "digestion_vat";
pub const INCUBATOR: &str = "theurgy:incubator";
pub const MERCURY_VESSEL: &str = "theurgy:incubator_mercury_vessel";
pub const SALT_VESSEL: &str = "theurgy:incubator_salt_vessel";
pub const SULFUR_VESSEL: &str = "theurgy:incubator_sulfur_vessel";
pub const INCUBATOR_TYPE: &str = "incubator";
pub const MERCURY_VESSEL_TYPE: &str = "incubator_mercury_vessel";
pub const SALT_VESSEL_TYPE: &str = "incubator_salt_vessel";
pub const SULFUR_VESSEL_TYPE: &str = "incubator_sulfur_vessel";
pub const SOURCE_PEDESTAL: &str = "theurgy:reformation_source_pedestal";
pub const TARGET_PEDESTAL: &str = "theurgy:reformation_target_pedestal";
pub const RESULT_PEDESTAL: &str = "theurgy:reformation_result_pedestal";
pub const EMITTER: &str = "theurgy:sulfuric_flux_emitter";
pub const CATALYST: &str = "theurgy:mercury_catalyst";
pub const SOURCE_PEDESTAL_TYPE: &str = "reformation_source_pedestal";
pub const TARGET_PEDESTAL_TYPE: &str = "reformation_target_pedestal";
pub const RESULT_PEDESTAL_TYPE: &str = "reformation_result_pedestal";
pub const EMITTER_TYPE: &str = "sulfuric_flux_emitter";
pub const CATALYST_TYPE: &str = "mercury_catalyst";
pub const ACCUMULATOR: &str = "theurgy:sal_ammoniac_accumulator";
pub const ACCUMULATOR_TYPE: &str = "sal_ammoniac_accumulator";
pub const SAL_TANK: &str = "theurgy:sal_ammoniac_tank";
pub const SAL_TANK_TYPE: &str = "sal_ammoniac_tank";
pub const CALORIC_EMITTER: &str = "theurgy:caloric_flux_emitter";
pub const CALORIC_TYPE: &str = "caloric_flux_emitter";
pub const CONNECTOR_NODE: &str = "theurgy:logistics_connector_node";
pub const ITEM_EXTRACTOR: &str = "theurgy:logistics_item_extractor";
pub const ITEM_INSERTER: &str = "theurgy:logistics_item_inserter";
pub const FLUID_EXTRACTOR: &str = "theurgy:logistics_fluid_extractor";
pub const FLUID_INSERTER: &str = "theurgy:logistics_fluid_inserter";
pub const CONNECTOR_NODE_TYPE: &str = "logistics_connector_node";
pub const ITEM_EXTRACTOR_TYPE: &str = "logistics_item_extractor";
pub const ITEM_INSERTER_TYPE: &str = "logistics_item_inserter";
pub const FLUID_EXTRACTOR_TYPE: &str = "logistics_fluid_extractor";
pub const FLUID_INSERTER_TYPE: &str = "logistics_fluid_inserter";
/// The wire item (`ItemRegistry.COPPER_WIRE`): one piece per wire.
pub const COPPER_WIRE: &str = "theurgy:copper_wire";
/// The sal ammoniac ores (0.2.15): content blocks whose only code is the
/// `exp_drop` Part (the jar's `DropExperienceBlock` 2–5 XP).
pub const SAL_ORE: &str = crate::ores::ORE;
pub const DEEPSLATE_SAL_ORE: &str = crate::ores::DEEPSLATE_ORE;
/// Every block a copper wire may join (`HasWireEndPoint` upstream).
const LOGISTICS_KINDS: [&str; 5] = [
    CONNECTOR_NODE,
    ITEM_EXTRACTOR,
    ITEM_INSERTER,
    FLUID_EXTRACTOR,
    FLUID_INSERTER,
];
/// A node's wire neighbours in its saved compound: `wireCount` plus
/// `wire{i}X/Y/Z` per neighbour (one entry per wire touching the node).
const KEY_WIRE_COUNT: &str = "wireCount";
/// The extractor's round-robin distributor index (`-1` before the first pick).
const KEY_DISTRIBUTOR: &str = "distributorIndex";
/// A leaf node's applied filter in its saved compound (`FilterBehaviour`
/// upstream): kind (0 none, 1 list, 2 attribute), the list flags, and
/// `filter{i}Item`/`filter{i}Data` per ghost entry.
const KEY_FILTER_KIND: &str = "filterKind";
const KEY_FILTER_DENY: &str = "filterDeny";
const KEY_FILTER_RESPECT: &str = "filterRespect";
const KEY_FILTER_COUNT: &str = "filterCount";
/// An applied attribute filter's mode and `InTag` tests in the same
/// compound (`FILTER_MODE` + `MatchedAttributes` upstream).
const KEY_FILTER_ATTR_MODE: &str = "filterAttrMode";
const KEY_FILTER_ATTR_COUNT: &str = "filterAttrCount";
/// A leaf node's wand-configurable state in its saved compound
/// (`LeafNodeBehaviour` frequency/enabled + direction override):
/// frequency int, enabled int (absent = true, upstream default),
/// direction override int (-1/absent = none).
const KEY_NODE_FREQ: &str = "nodeFrequency";
const KEY_NODE_ENABLED: &str = "nodeEnabled";
const KEY_NODE_DIR: &str = "nodeDir";
/// The first wire endpoint a copper-wire click stored, awaiting its second
/// click (upstream keeps it on the wire item's stack; this port's only
/// session-wide stand-in, recorded in `notes.md`).
static PENDING_WIRE: Mutex<Option<[i32; 3]>> = Mutex::new(None);
/// The last wire click's game tick and position, so the second use a
/// programmatic click can deliver in the same tick does not act twice.
static LAST_WIRE_CLICK: Mutex<Option<(i64, [i32; 3])>> = Mutex::new(None);
/// `TwoSlotItemHandlerBehaviour`: input 0, output 1.
const INPUT: usize = 0;
const OUTPUT: usize = 1;
const SLOTS: usize = 2;
/// The oven gives its output first and its input second on an empty hand; the brazier has
/// one slot, so the same list is its fuel slot.
const OVEN_TAKE: [usize; 2] = [OUTPUT, INPUT];
/// The vat's combined inventory (`CombinedInvWrapper(input(3), outputTakeOnly)`):
/// inputs 0..2, output 3, taken output first then the inputs.
const VAT_SLOTS: usize = 4;
const VAT_OUTPUT: usize = 3;
const VAT_TAKE: [usize; 4] = [VAT_OUTPUT, 0, 1, 2];
/// The accumulator's one solute slot is also its take slot.
const ACC_TAKE: [usize; 1] = [0];
const BRAZIER_TAKE: [usize; 1] = [0];
/// The oven's and the brazier's saved keys, as upstream's `writeNBT` spells them.
const KEY_PROGRESS: &str = "progress";
const KEY_TOTAL: &str = "totalTime";
const KEY_REMAINING: &str = "remainingLitTime";
const KEY_HEAT: &str = "heatCache";
/// The input slot's item the oven last started over on (`onContentTypeChanged`).
const KEY_INPUT_ITEM: &str = "inputItem";
/// The incubator's three vessel items at the last start-over
/// (`onInputItemChanged` on any vessel's content change).
const KEY_INCUBATOR_INPUT: &str = "incubatorInput";
/// The incubator's one output slot is also its take slot.
const INCUBATOR_TAKE: [usize; 1] = [0];
/// The emitter's and the catalyst's mercury-flux stores (saved as ints,
/// upstream's `mercuryFluxStorage` int tag under this port's shorter key).
const KEY_FLUX: &str = "mercuryFlux";
/// The catalyst's queued conversion batch (`mercuryFluxToConvert`).
const KEY_TO_CONVERT: &str = "mercuryFluxToConvert";
/// The catalyst batch's per-tick rate (`currentMercuryFluxPerTick`).
const KEY_PER_TICK: &str = "currentMercuryFluxPerTick";
/// The array's pedestal items at the last start-over (`onInputItemChanged`
/// on any pedestal's content change).
const KEY_ARRAY_INPUT: &str = "arrayInput";
/// The emitter's linked pedestal positions: `targetX/Y/Z`, `resultX/Y/Z`,
/// `hasTarget`/`hasResult` flags, `sourceCount` and `source{i}X/Y/Z`.
const KEY_LINK_COUNT: &str = "sourceCount";
/// A heat consumer's emitter-set hot-until game tick
/// (`DefaultHeatReceiver.isHotUntil`, a long tag upstream).
const KEY_HOT_UNTIL: &str = "hotUntil";
/// The caloric emitter's one linked target (`selectedPoints`, max one
/// upstream): `hasCaloricTarget` plus `caloricTargetX/Y/Z`.
const KEY_HAS_CALORIC_TARGET: &str = "hasCaloricTarget";

/// The game tick an insertion last happened in, so the second use a programmatic click can
/// deliver in that same tick does not take the item straight back out (`ctl interact`'s press
/// and release can both start a use; vanilla's 4-tick use delay makes that impossible for a
/// player). Recorded as a deviation in `notes.md`.
static LAST_INSERT_TICK: AtomicI64 = AtomicI64::new(i64::MIN);

// ---------------------------------------------------------------------------
// Declarations
// ---------------------------------------------------------------------------

/// Declare the two block entity types, their Parts, and the item slots the world reaches.
///
/// The same Part answers both what the game asks the *block* (the click) and what it asks the
/// *block entity type* (each server tick), so one type does the whole block.
pub fn declare(r: &mut dyn Registrar) {
    // The mod's first fluid (0.2.6): sal ammoniac is a world fluid upstream —
    // a liquid block, a filled bucket (`theurgy:sal_ammoniac_bucket`), flowing
    // states — so it is declared as one, with the engine's water values; the
    // bucket is the player's container path into the cauldron's solvent tank.
    let _ = r.declare_world_fluid("sal_ammoniac", WorldFluid::default());
    let oven = r.block_key(OVEN);
    let brazier = r.block_key(BRAZIER);
    let distiller = r.block_key(DISTILLER);
    let cauldron = r.block_key(CAULDRON);
    let vat = r.block_key(VAT);
    let digestion_vat = r.block_key(DIGESTION_VAT);
    let incubator = r.block_key(INCUBATOR);
    let mercury_vessel = r.block_key(MERCURY_VESSEL);
    let salt_vessel = r.block_key(SALT_VESSEL);
    let sulfur_vessel = r.block_key(SULFUR_VESSEL);
    let oven_type = r
        .block_entity_type(OVEN_TYPE)
        .blocks(&["calcination_oven"])
        .build();
    let brazier_type = r
        .block_entity_type(BRAZIER_TYPE)
        .blocks(&["pyromantic_brazier"])
        .build();
    let distiller_type = r
        .block_entity_type(DISTILLER_TYPE)
        .blocks(&["distiller"])
        .build();
    let cauldron_type = r
        .block_entity_type(CAULDRON_TYPE)
        .blocks(&["liquefaction_cauldron"])
        .build();
    let vat_type = r
        .block_entity_type(VAT_TYPE)
        .blocks(&["fermentation_vat"])
        .build();
    let digestion_vat_type = r
        .block_entity_type(DIGESTION_VAT_TYPE)
        .blocks(&["digestion_vat"])
        .build();
    let incubator_type = r
        .block_entity_type(INCUBATOR_TYPE)
        .blocks(&["incubator"])
        .build();
    let mercury_vessel_type = r
        .block_entity_type(MERCURY_VESSEL_TYPE)
        .blocks(&["incubator_mercury_vessel"])
        .build();
    let salt_vessel_type = r
        .block_entity_type(SALT_VESSEL_TYPE)
        .blocks(&["incubator_salt_vessel"])
        .build();
    let sulfur_vessel_type = r
        .block_entity_type(SULFUR_VESSEL_TYPE)
        .blocks(&["incubator_sulfur_vessel"])
        .build();
    let source_pedestal = r.block_key(SOURCE_PEDESTAL);
    let target_pedestal = r.block_key(TARGET_PEDESTAL);
    let result_pedestal = r.block_key(RESULT_PEDESTAL);
    let emitter = r.block_key(EMITTER);
    let catalyst = r.block_key(CATALYST);
    let source_pedestal_type = r
        .block_entity_type(SOURCE_PEDESTAL_TYPE)
        .blocks(&["reformation_source_pedestal"])
        .build();
    let target_pedestal_type = r
        .block_entity_type(TARGET_PEDESTAL_TYPE)
        .blocks(&["reformation_target_pedestal"])
        .build();
    let result_pedestal_type = r
        .block_entity_type(RESULT_PEDESTAL_TYPE)
        .blocks(&["reformation_result_pedestal"])
        .build();
    let emitter_type = r
        .block_entity_type(EMITTER_TYPE)
        .blocks(&["sulfuric_flux_emitter"])
        .build();
    let catalyst_type = r
        .block_entity_type(CATALYST_TYPE)
        .blocks(&["mercury_catalyst"])
        .build();
    let accumulator = r.block_key(ACCUMULATOR);
    let accumulator_type = r
        .block_entity_type(ACCUMULATOR_TYPE)
        .blocks(&["sal_ammoniac_accumulator"])
        .build();
    let sal_tank = r.block_key(SAL_TANK);
    let sal_tank_type = r
        .block_entity_type(SAL_TANK_TYPE)
        .blocks(&["sal_ammoniac_tank"])
        .build();
    let caloric_emitter = r.block_key(CALORIC_EMITTER);
    let caloric_type = r
        .block_entity_type(CALORIC_TYPE)
        .blocks(&["caloric_flux_emitter"])
        .build();
    let connector_type = r
        .block_entity_type(CONNECTOR_NODE_TYPE)
        .blocks(&["logistics_connector_node"])
        .build();
    let item_extractor_type = r
        .block_entity_type(ITEM_EXTRACTOR_TYPE)
        .blocks(&["logistics_item_extractor"])
        .build();
    let item_inserter_type = r
        .block_entity_type(ITEM_INSERTER_TYPE)
        .blocks(&["logistics_item_inserter"])
        .build();
    let fluid_extractor_type = r
        .block_entity_type(FLUID_EXTRACTOR_TYPE)
        .blocks(&["logistics_fluid_extractor"])
        .build();
    let fluid_inserter_type = r
        .block_entity_type(FLUID_INSERTER_TYPE)
        .blocks(&["logistics_fluid_inserter"])
        .build();
    // A block-entity Part is also the block's Part (the same type answers both),
    // so it is attached once, to the type; attaching it with `block_part` too
    // is refused as "attached twice" at this pin.
    // Each type was declared on the lines above; a refusal is a programming error.
    r.block_entity_part(&oven_type, crate::Oven)
        .expect("the oven's Part attaches to the type this mod just declared");
    r.block_entity_part(&brazier_type, crate::Brazier)
        .expect("the brazier's Part attaches to the type this mod just declared");
    r.block_entity_part(&distiller_type, crate::DistillerPart)
        .expect("the distiller's Part attaches to the type this mod just declared");
    r.block_entity_part(&cauldron_type, crate::CauldronPart)
        .expect("the cauldron's Part attaches to the type this mod just declared");
    r.block_entity_part(&vat_type, crate::VatPart)
        .expect("the vat's Part attaches to the type this mod just declared");
    r.block_entity_part(&digestion_vat_type, crate::DigestionVatPart)
        .expect("the digestion vat's Part attaches to the type this mod just declared");
    r.block_entity_part(&incubator_type, crate::IncubatorPart)
        .expect("the incubator's Part attaches to the type this mod just declared");
    r.block_entity_part(&mercury_vessel_type, crate::MercuryVesselPart)
        .expect("the mercury vessel's Part attaches to the type this mod just declared");
    r.block_entity_part(&salt_vessel_type, crate::SaltVesselPart)
        .expect("the salt vessel's Part attaches to the type this mod just declared");
    r.block_entity_part(&sulfur_vessel_type, crate::SulfurVesselPart)
        .expect("the sulfur vessel's Part attaches to the type this mod just declared");
    r.block_entity_part(&source_pedestal_type, crate::SourcePedestalPart)
        .expect("the source pedestal's Part attaches to the type this mod just declared");
    r.block_entity_part(&target_pedestal_type, crate::TargetPedestalPart)
        .expect("the target pedestal's Part attaches to the type this mod just declared");
    r.block_entity_part(&result_pedestal_type, crate::ResultPedestalPart)
        .expect("the result pedestal's Part attaches to the type this mod just declared");
    r.block_entity_part(&emitter_type, crate::EmitterPart)
        .expect("the emitter's Part attaches to the type this mod just declared");
    r.block_entity_part(&catalyst_type, crate::CatalystPart)
        .expect("the catalyst's Part attaches to the type this mod just declared");
    r.block_entity_part(&accumulator_type, crate::AccumulatorPart)
        .expect("the accumulator's Part attaches to the type this mod just declared");
    r.block_entity_part(&sal_tank_type, crate::SalAmmoniacTankPart)
        .expect("the tank's Part attaches to the type this mod just declared");
    r.block_entity_part(&caloric_type, crate::CaloricEmitterPart)
        .expect("the caloric emitter's Part attaches to the type this mod just declared");
    let _ = caloric_emitter;
    r.block_entity_part(&connector_type, crate::ConnectorNodePart)
        .expect("the connector node's Part attaches to the type this mod just declared");
    r.block_entity_part(&item_extractor_type, crate::ItemExtractorPart)
        .expect("the item extractor's Part attaches to the type this mod just declared");
    r.block_entity_part(&item_inserter_type, crate::ItemInserterPart)
        .expect("the item inserter's Part attaches to the type this mod just declared");
    r.block_entity_part(&fluid_extractor_type, crate::FluidExtractorPart)
        .expect("the fluid extractor's Part attaches to the type this mod just declared");
    r.block_entity_part(&fluid_inserter_type, crate::FluidInserterPart)
        .expect("the fluid inserter's Part attaches to the type this mod just declared");
    // The ores are plain content blocks (no entity); their Part only
    // answers `exp_drop`, attached once per block.
    let sal_ore = r.block_key(SAL_ORE);
    r.block_part(sal_ore, crate::SalAmmoniacOrePart);
    let deepslate_sal_ore = r.block_key(DEEPSLATE_SAL_ORE);
    r.block_part(deepslate_sal_ore, crate::SalAmmoniacOrePart);
    // The divination rods (0.2.16): one stateless ItemPart on each rod item.
    declare_rods(r);
    // The attribute filter's right click opens its menu (0.2.32).
    let attribute_filter = r.item_key(filters::ATTRIBUTE_FILTER);
    r.item_part(attribute_filter, crate::AttributeFilterPart);
    // The list filter's right click opens its ghost-inventory menu (0.2.35).
    let list_filter = r.item_key(filters::LIST_FILTER);
    r.item_part(list_filter, crate::ListFilterPart);
    r.block_container(&oven, oven_container());
    r.block_container(&brazier, brazier_container());
    // The distiller's combined wrapper is the oven's shape: fill the input,
    // drain the input or the output.
    r.block_container(&distiller, oven_container());
    // The cauldron's item wrapper is the same combined shape (upstream's
    // `CombinedInvWrapper(input, outputTakeOnly)`), plus its solvent tank.
    r.block_container(&cauldron, oven_container());
    r.block_fluids(&cauldron, cauldron_fluids());
    // The vat's combined wrapper (`CombinedInvWrapper(input, outputExtractOnly)`
    // over 3 inputs + 1 output), plus its 10-bucket tank. The container
    // declaration is static here, so it cannot honour upstream's
    // open/closed select wrapper; the click paths below enforce it.
    r.block_container(&vat, vat_container());
    r.block_fluids(&vat, vat_fluids());
    // The digestion vat's combined wrapper and tank are the fermentation
    // vat's shape (3 inputs + 1 output, `BUCKET_VOLUME * 10`), with the
    // same open/closed click enforcement below.
    r.block_container(&digestion_vat, vat_container());
    r.block_fluids(&digestion_vat, digestion_fluids());
    // The incubator's own inventory is its one output slot, take-only
    // (`PreventInsertWrapper` upstream); the inputs live in the vessels.
    r.block_container(&incubator, incubator_container());
    // Each vessel is a plain one-slot handler both ways, like the brazier's.
    r.block_container(&mercury_vessel, brazier_container());
    r.block_container(&salt_vessel, brazier_container());
    r.block_container(&sulfur_vessel, brazier_container());
    // The pedestals: source and target are plain one-slot handlers both
    // ways; the result is take-only (`PreventInsertWrapper` upstream), like
    // the incubator's output. The emitter holds no items of its own; the
    // catalyst is a plain one-slot handler.
    r.block_container(&source_pedestal, brazier_container());
    r.block_container(&target_pedestal, brazier_container());
    r.block_container(&result_pedestal, incubator_container());
    let _ = emitter;
    r.block_container(&catalyst, brazier_container());
    // The accumulator: one solute slot (a plain one-slot handler upstream,
    // its insert validated by the tick here as the oven's input is) and its
    // own 10-bucket evaporant tank.
    r.block_container(&accumulator, brazier_container());
    r.block_fluids(&accumulator, accumulator_fluids());
    // The tank: no item container upstream (only its fluid handler is
    // registered); its 2-bucket tank takes any fluid.
    r.block_fluids(&sal_tank, tank_fluids());
    // The heat capabilities (upstream's HEAT_PROVIDER on the brazier and
    // HEAT_RECEIVER on the four heat consumers): this mod declares both
    // itself, since the pin's capability list has no heat entry.
    r.block_capability(&HEAT_PROVIDER, &brazier, |_host, at, _state, _entity| {
        Some(Box::new(BrazierHeat { at }))
    });
    for block in [oven, distiller, cauldron, incubator] {
        r.block_capability(&HEAT_RECEIVER, &block, |_host, at, _state, _entity| {
            Some(Box::new(ConsumerHeat { at }))
        });
    }
}

/// The tank below the accumulator: upstream's `Tank(BUCKET_VOLUME * 2)`
/// with a validator that accepts any fluid, one fluid at a time.
fn tank_fluids() -> ModFluidTanks {
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![
        i32::try_from(accumulation::SAL_AMMONIAC_TANK_CAPACITY_MB)
            .expect("the tank capacity fits an i32"),
    ];
    tanks.faces = std::array::from_fn(|_| vec![0]);
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    tanks
}

/// The accumulator's tank: upstream's `WaterTank(BUCKET_VOLUME * 10)`, one
/// fluid at a time (the evaporant the tank validates).
fn accumulator_fluids() -> ModFluidTanks {
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![
        i32::try_from(accumulation::ACCUMULATOR_TANK_CAPACITY_MB)
            .expect("the accumulator tank capacity fits an i32"),
    ];
    tanks.faces = std::array::from_fn(|_| vec![0]);
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    tanks
}

/// The incubator's output-only wrapper: one slot, drained but never filled.
fn incubator_container() -> ModContainer {
    ModContainer { facing: None,
        slots: 1,
        faces: std::array::from_fn(|_| vec![0]),
        inputs: vec![],
        outputs: vec![0],
        menu: None,
    }
}

/// The digestion vat's tank: upstream's `WaterTank(BUCKET_VOLUME * 10)`,
/// one fluid (sal ammoniac, or water for purified gold) at a time.
fn digestion_fluids() -> ModFluidTanks {
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![
        i32::try_from(digestion::DIGESTION_TANK_CAPACITY_MB)
            .expect("the digestion tank capacity fits an i32"),
    ];
    tanks.faces = std::array::from_fn(|_| vec![0]);
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    tanks
}

fn vat_container() -> ModContainer {
    ModContainer { facing: None,
        slots: VAT_SLOTS,
        faces: std::array::from_fn(|_| vec![0, 1, 2, VAT_OUTPUT]),
        inputs: vec![0, 1, 2],
        outputs: vec![0, 1, 2, VAT_OUTPUT],
        menu: None,
    }
}

/// The vat's tank: upstream's `WaterTank(BUCKET_VOLUME * 10)`, one fluid
/// (water, or sal ammoniac for starter batches) at a time.
fn vat_fluids() -> ModFluidTanks {
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![
        i32::try_from(fermentation::VAT_TANK_CAPACITY_MB)
            .expect("the vat tank capacity fits an i32"),
    ];
    tanks.faces = std::array::from_fn(|_| vec![0]);
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    tanks
}

/// The cauldron's solvent tank: upstream's `SolventTank(BUCKET_VOLUME * 2)`,
/// reachable to fill and drain from every face (a bucket click or a pipe).
fn cauldron_fluids() -> ModFluidTanks {
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![
        i32::try_from(liquefaction::SOLVENT_TANK_CAPACITY_MB)
            .expect("the solvent capacity fits an i32"),
    ];
    tanks.faces = std::array::from_fn(|_| vec![0]);
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    tanks
}

/// The oven is upstream's `CombinedInvWrapper(inputInventory, outputInventoryExtractOnly)`:
/// a fill reaches the input, a drain takes the input or the output.
fn oven_container() -> ModContainer {
    ModContainer { facing: None,
        slots: SLOTS,
        faces: std::array::from_fn(|_| vec![INPUT, OUTPUT]),
        inputs: vec![INPUT],
        outputs: vec![INPUT, OUTPUT],
        menu: None,
    }
}

/// The brazier's plain `ItemStackHandler(1)` is reachable both ways from every side.
fn brazier_container() -> ModContainer {
    ModContainer { facing: None,
        slots: 1,
        faces: std::array::from_fn(|_| vec![0]),
        inputs: vec![0],
        outputs: vec![0],
        menu: None,
    }
}

/// `/theurgy info|recipe|recipes` — the readouts players and the harness use.
pub fn declare_commands(commands: &mut Vec<Command>) {
    commands.push(Command::new("theurgy info <pos:block_pos>"));
    commands.push(Command::new("theurgy recipe <item:item>"));
    commands.push(Command::new("theurgy recipes"));
    commands.push(Command::new("theurgy rod"));
    commands.push(Command::new("theurgy filter"));
    commands.push(Command::new("theurgy filter show"));
    commands.push(Command::new("theurgy filter add <item:item>"));
    commands.push(Command::new("theurgy filter remove <item:item>"));
    commands.push(Command::new("theurgy filter allow"));
    commands.push(Command::new("theurgy filter deny"));
    commands.push(Command::new("theurgy filter respect"));
    commands.push(Command::new("theurgy filter ignore"));
    commands.push(Command::new("theurgy filter tagadd <tag:text>"));
    commands.push(Command::new("theurgy filter tagaddinv <tag:text>"));
    commands.push(Command::new("theurgy filter tagremove <tag:text>"));
    commands.push(Command::new("theurgy filter traitadd <trait:word>"));
    commands.push(Command::new("theurgy filter traitaddinv <trait:word>"));
    commands.push(Command::new("theurgy filter traitremove <trait:word>"));
    commands.push(Command::new("theurgy filter enchantadd <enchantment:text>"));
    commands.push(Command::new(
        "theurgy filter enchantaddinv <enchantment:text>",
    ));
    commands.push(Command::new(
        "theurgy filter enchantremove <enchantment:text>",
    ));
    commands.push(Command::new("theurgy filter nameadd <name:text>"));
    commands.push(Command::new("theurgy filter nameaddinv <name:text>"));
    commands.push(Command::new("theurgy filter nameremove <name:text>"));
    commands.push(Command::new("theurgy filter addedby <mod:text>"));
    commands.push(Command::new("theurgy filter addedbyinv <mod:text>"));
    commands.push(Command::new("theurgy filter addedbyremove <mod:text>"));
    commands.push(Command::new("theurgy filter attror"));
    commands.push(Command::new("theurgy filter attrand"));
    commands.push(Command::new("theurgy filter attrdeny"));
    commands.push(Command::new("theurgy wand"));
    commands.push(Command::new("theurgy wand show"));
    commands.push(Command::new("theurgy wand mode <mode:word>"));
    commands.push(Command::new("theurgy wand freq <freq:integer>"));
    commands.push(Command::new("theurgy wand freqadd"));
    commands.push(Command::new("theurgy wand freqsub"));
}

// ---------------------------------------------------------------------------
// The server tick
// ---------------------------------------------------------------------------

/// `CalcinationOvenBlockEntity.tickServer`: sample the heat below every 20 ticks, then advance
/// the recipe by one.
pub fn oven_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = level_in_place(host) else {
        return;
    };
    let pos = event.pos;
    if event.entity.items.len() < SLOTS {
        event.entity.items.resize(SLOTS, None);
    }
    let now = level.game_time(&*host).unwrap_or(0).max(0).unsigned_abs();
    if heat_sample_due(now) {
        // `HeatConsumerBehaviour.isHeated`: a heat provider on any side
        // first, else this consumer's own receiver hot-until (the caloric
        // emitter's push, `caloric::is_hot`).
        let hot_until = read_long(&event.entity.nbt, KEY_HOT_UNTIL);
        let heated = sampled_heat(host, level, pos, hot_until, now);
        write_int(&mut event.entity.nbt, KEY_HEAT, i32::from(heated));
        set_lit(host, level, pos, heated);
    }
    let heated = read_int(&event.entity.nbt, KEY_HEAT) != 0;
    let mut oven = Oven {
        progress: read_int(&event.entity.nbt, KEY_PROGRESS).clamp(0, i32::from(u16::MAX)) as u16,
        total: read_int(&event.entity.nbt, KEY_TOTAL).clamp(0, i32::from(u16::MAX)) as u16,
    };
    if oven.total == 0 {
        oven = Oven::new();
    }
    // `InputInventory.onContentTypeChanged`: a new item sets the recipe's time and starts the
    // progress over.
    let input_id = event.entity.items[INPUT]
        .as_ref()
        .map(|stack| stack.item().id(&*host));
    let stored = read_str(&event.entity.nbt, KEY_INPUT_ITEM);
    let current = input_id.as_deref().unwrap_or("");
    if stored != current {
        write_str(&mut event.entity.nbt, KEY_INPUT_ITEM, current);
        match input_id.as_deref() {
            Some(item) => {
                let host_ref: &dyn Host = &*host;
                oven.input_changed(item, &|item: &str, tag: &str| {
                    in_item_tag(host_ref, item, tag)
                });
            }
            None => oven.progress = 0,
        }
    }
    let input_count = event.entity.items[INPUT]
        .as_ref()
        .map_or(0, ItemStack::count);
    let output_id = event.entity.items[OUTPUT]
        .as_ref()
        .map(|stack| stack.item().id(&*host));
    let output_count = event.entity.items[OUTPUT]
        .as_ref()
        .map_or(0, ItemStack::count);
    let step = {
        let host_ref: &dyn Host = &*host;
        let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
        oven.tick(
            heated,
            input_id.as_deref().map(|id| (id, input_count)),
            output_id.as_deref().map(|id| (id, output_count)),
            &in_tag,
        )
    };
    if let Step::Craft(recipe) = step {
        let left = input_count.saturating_sub(recipe.count);
        if left == 0 {
            event.entity.items[INPUT] = None;
        } else if let Some(stack) = event.entity.items[INPUT].as_mut() {
            let _ = stack.set_count(left);
        }
        match event.entity.items[OUTPUT].as_mut() {
            Some(stack) => {
                let total = stack.count().saturating_add(recipe.output_count);
                let _ = stack.set_count(total);
            }
            None => {
                event.entity.items[OUTPUT] = item_key(&*host, recipe.output)
                    .and_then(|key| ItemStack::new(key, recipe.output_count));
            }
        }
    }
    write_int(
        &mut event.entity.nbt,
        KEY_PROGRESS,
        i32::from(oven.progress),
    );
    write_int(&mut event.entity.nbt, KEY_TOTAL, i32::from(oven.total));
}

/// `DistillerBlockEntity.tickServer`: the oven's shape with the distillation
/// table — sample the heat below every 20 ticks, then advance the recipe by
/// one sized ingredient toward one mercury shard.
pub fn distiller_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = level_in_place(host) else {
        return;
    };
    let pos = event.pos;
    if event.entity.items.len() < SLOTS {
        event.entity.items.resize(SLOTS, None);
    }
    let now = level.game_time(&*host).unwrap_or(0).max(0).unsigned_abs();
    if heat_sample_due(now) {
        // `HeatConsumerBehaviour.isHeated`: a heat provider on any side
        // first, else this consumer's own receiver hot-until (the caloric
        // emitter's push, `caloric::is_hot`).
        let hot_until = read_long(&event.entity.nbt, KEY_HOT_UNTIL);
        let heated = sampled_heat(host, level, pos, hot_until, now);
        write_int(&mut event.entity.nbt, KEY_HEAT, i32::from(heated));
        set_lit(host, level, pos, heated);
    }
    let heated = read_int(&event.entity.nbt, KEY_HEAT) != 0;
    let mut distiller = Distiller {
        progress: read_int(&event.entity.nbt, KEY_PROGRESS).clamp(0, i32::from(u16::MAX)) as u16,
        total: read_int(&event.entity.nbt, KEY_TOTAL).clamp(0, i32::from(u16::MAX)) as u16,
    };
    if distiller.total == 0 {
        distiller = Distiller::new();
    }
    let input_id = event.entity.items[INPUT]
        .as_ref()
        .map(|stack| stack.item().id(&*host));
    let stored = read_str(&event.entity.nbt, KEY_INPUT_ITEM);
    let current = input_id.as_deref().unwrap_or("");
    if stored != current {
        write_str(&mut event.entity.nbt, KEY_INPUT_ITEM, current);
        match input_id.as_deref() {
            Some(item) => {
                let host_ref: &dyn Host = &*host;
                distiller.input_changed(item, &|item: &str, tag: &str| {
                    in_item_tag(host_ref, item, tag)
                });
            }
            None => distiller.progress = 0,
        }
    }
    let input_count = event.entity.items[INPUT]
        .as_ref()
        .map_or(0, ItemStack::count);
    let output_id = event.entity.items[OUTPUT]
        .as_ref()
        .map(|stack| stack.item().id(&*host));
    let output_count = event.entity.items[OUTPUT]
        .as_ref()
        .map_or(0, ItemStack::count);
    let step = {
        let host_ref: &dyn Host = &*host;
        let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
        distiller.tick(
            heated,
            input_id.as_deref().map(|id| (id, input_count)),
            output_id.as_deref().map(|id| (id, output_count)),
            &in_tag,
        )
    };
    if let Step::Craft(recipe) = step {
        let left = input_count.saturating_sub(recipe.count);
        if left == 0 {
            event.entity.items[INPUT] = None;
        } else if let Some(stack) = event.entity.items[INPUT].as_mut() {
            let _ = stack.set_count(left);
        }
        match event.entity.items[OUTPUT].as_mut() {
            Some(stack) => {
                let total = stack.count().saturating_add(recipe.output_count);
                let _ = stack.set_count(total);
            }
            None => {
                event.entity.items[OUTPUT] = item_key(&*host, recipe.output)
                    .and_then(|key| ItemStack::new(key, recipe.output_count));
            }
        }
    }
    write_int(
        &mut event.entity.nbt,
        KEY_PROGRESS,
        i32::from(distiller.progress),
    );
    write_int(&mut event.entity.nbt, KEY_TOTAL, i32::from(distiller.total));
}

/// `LiquefactionCauldronBlockEntity.tickServer`: the distiller's shape plus
/// the solvent tank — sample the heat below every 20 ticks, advance only
/// while the tank covers the recipe's solvent, and drain it on the craft.
pub fn cauldron_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = level_in_place(host) else {
        return;
    };
    let pos = event.pos;
    if event.entity.items.len() < SLOTS {
        event.entity.items.resize(SLOTS, None);
    }
    let now = level.game_time(&*host).unwrap_or(0).max(0).unsigned_abs();
    if heat_sample_due(now) {
        // `HeatConsumerBehaviour.isHeated`: a heat provider on any side
        // first, else this consumer's own receiver hot-until (the caloric
        // emitter's push, `caloric::is_hot`).
        let hot_until = read_long(&event.entity.nbt, KEY_HOT_UNTIL);
        let heated = sampled_heat(host, level, pos, hot_until, now);
        write_int(&mut event.entity.nbt, KEY_HEAT, i32::from(heated));
        set_lit(host, level, pos, heated);
    }
    let heated = read_int(&event.entity.nbt, KEY_HEAT) != 0;
    let mut cauldron = Cauldron {
        progress: read_int(&event.entity.nbt, KEY_PROGRESS).clamp(0, i32::from(u16::MAX)) as u16,
        total: read_int(&event.entity.nbt, KEY_TOTAL).clamp(0, i32::from(u16::MAX)) as u16,
    };
    if cauldron.total == 0 {
        cauldron = Cauldron::new();
    }
    let input_id = event.entity.items[INPUT]
        .as_ref()
        .map(|stack| stack.item().id(&*host));
    let stored = read_str(&event.entity.nbt, KEY_INPUT_ITEM);
    let current = input_id.as_deref().unwrap_or("");
    if stored != current {
        write_str(&mut event.entity.nbt, KEY_INPUT_ITEM, current);
        match input_id.as_deref() {
            Some(item) => {
                let host_ref: &dyn Host = &*host;
                cauldron.input_changed(item, &|item: &str, tag: &str| {
                    in_item_tag(host_ref, item, tag)
                });
            }
            None => cauldron.progress = 0,
        }
    }
    let input_count = event.entity.items[INPUT]
        .as_ref()
        .map_or(0, ItemStack::count);
    let output_id = event.entity.items[OUTPUT]
        .as_ref()
        .map(|stack| stack.item().id(&*host));
    let output_count = event.entity.items[OUTPUT]
        .as_ref()
        .map_or(0, ItemStack::count);
    let solvent = read_solvent(&event.entity.nbt);
    let step = {
        let host_ref: &dyn Host = &*host;
        let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
        cauldron.tick(
            heated,
            input_id.as_deref().map(|id| (id, input_count)),
            solvent.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
            output_id.as_deref().map(|id| (id, output_count)),
            &in_tag,
        )
    };
    if let CauldronStep::Craft(recipe) = step {
        let left = input_count.saturating_sub(1);
        if left == 0 {
            event.entity.items[INPUT] = None;
        } else if let Some(stack) = event.entity.items[INPUT].as_mut() {
            let _ = stack.set_count(left);
        }
        match event.entity.items[OUTPUT].as_mut() {
            Some(stack) => {
                let total = stack.count().saturating_add(recipe.output_count);
                let _ = stack.set_count(total);
            }
            None => {
                event.entity.items[OUTPUT] = item_key(&*host, recipe.output)
                    .and_then(|key| ItemStack::new(key, recipe.output_count));
            }
        }
        // `LiquefactionCraftingBehaviour.craft`: drain the solvent after the
        // item is consumed.
        let drained = solvent.as_ref().and_then(|(fluid, mb)| {
            let left = mb.saturating_sub(recipe.solvent_mb);
            (left > 0).then(|| (fluid.clone(), left))
        });
        match drained.as_ref() {
            Some((fluid, mb)) => write_solvent(&mut event.entity.nbt, Some((fluid, *mb))),
            None => write_solvent(&mut event.entity.nbt, None),
        }
    }
    write_int(
        &mut event.entity.nbt,
        KEY_PROGRESS,
        i32::from(cauldron.progress),
    );
    write_int(&mut event.entity.nbt, KEY_TOTAL, i32::from(cauldron.total));
}

/// `FermentationVatBlockEntity.tickServer`: no heat — the vat processes
/// only while closed, and reopens when processing stops (no craftable
/// recipe), as its block entity does after `stopProcessing`.
pub fn vat_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = level_in_place(host) else {
        return;
    };
    let pos = event.pos;
    if event.entity.items.len() < VAT_SLOTS {
        event.entity.items.resize(VAT_SLOTS, None);
    }
    let is_open = vat_is_open(&*host, level, pos);
    let mut vat = Vat {
        progress: read_int(&event.entity.nbt, KEY_PROGRESS).clamp(0, i32::from(u16::MAX)) as u16,
        total: read_int(&event.entity.nbt, KEY_TOTAL).clamp(0, i32::from(u16::MAX)) as u16,
    };
    if vat.total == 0 {
        vat = Vat::new();
    }
    let solvent = read_solvent(&event.entity.nbt);
    let step = {
        let (inputs, output) = vat_inputs(host, &event.entity.items);
        let input_refs = input_refs(&inputs);
        let host_ref: &dyn Host = &*host;
        let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
        vat.tick(
            !is_open,
            &input_refs,
            solvent.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
            output.as_ref().map(|(id, count)| (id.as_str(), *count)),
            &in_tag,
        )
    };
    if let VatStep::Craft { recipe, slots } = step {
        for slot in slots {
            decrement_slot(&mut event.entity.items[slot]);
        }
        match event.entity.items[VAT_OUTPUT].as_mut() {
            Some(stack) => {
                let total = stack.count().saturating_add(recipe.output_count);
                let _ = stack.set_count(total);
            }
            None => {
                event.entity.items[VAT_OUTPUT] = item_key(&*host, recipe.output)
                    .and_then(|key| ItemStack::new(key, recipe.output_count));
            }
        }
        // `FermentationCraftingBehaviour.craft`: drain the fluid last.
        let drained = solvent.as_ref().and_then(|(fluid, mb)| {
            let left = mb.saturating_sub(recipe.fluid_mb);
            (left > 0).then(|| (fluid.clone(), left))
        });
        match drained.as_ref() {
            Some((fluid, mb)) => write_solvent(&mut event.entity.nbt, Some((fluid, *mb))),
            None => write_solvent(&mut event.entity.nbt, None),
        }
    }
    write_int(&mut event.entity.nbt, KEY_PROGRESS, i32::from(vat.progress));
    write_int(&mut event.entity.nbt, KEY_TOTAL, i32::from(vat.total));
    if !is_open {
        // `FermentationVatBlockEntity.tickServer`: a closed vat that is no
        // longer processing opens itself.
        let solvent = read_solvent(&event.entity.nbt);
        let (inputs, output) = vat_inputs(host, &event.entity.items);
        let input_refs = input_refs(&inputs);
        let host_ref: &dyn Host = &*host;
        let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
        let craftable = fermentation::matching_recipe(
            &input_refs,
            solvent.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
            &in_tag,
        )
        .is_some_and(|recipe| {
            fermentation::result_fits(
                recipe,
                output.as_ref().map(|(id, count)| (id.as_str(), *count)),
            )
        });
        if !craftable {
            set_open(host, level, pos, true);
            write_int(&mut event.entity.nbt, KEY_PROGRESS, 0);
        }
    }
}

/// `DigestionVatBlockEntity.tickServer`: no heat either — the digestion
/// vat processes only while closed, consumes each sized ingredient's
/// count, and reopens when processing stops.
pub fn digestion_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = level_in_place(host) else {
        return;
    };
    let pos = event.pos;
    if event.entity.items.len() < VAT_SLOTS {
        event.entity.items.resize(VAT_SLOTS, None);
    }
    let is_open = vat_is_open(&*host, level, pos);
    let mut vat = DigestionVat {
        progress: read_int(&event.entity.nbt, KEY_PROGRESS).clamp(0, i32::from(u16::MAX)) as u16,
        total: read_int(&event.entity.nbt, KEY_TOTAL).clamp(0, i32::from(u16::MAX)) as u16,
    };
    if vat.total == 0 {
        vat = DigestionVat::new();
    }
    let solvent = read_solvent(&event.entity.nbt);
    let step = {
        let (inputs, output) = vat_inputs(host, &event.entity.items);
        let input_refs = input_refs(&inputs);
        let host_ref: &dyn Host = &*host;
        let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
        vat.tick(
            !is_open,
            &input_refs,
            solvent.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
            output.as_ref().map(|(id, count)| (id.as_str(), *count)),
            &in_tag,
        )
    };
    if let DigestionStep::Craft { recipe, taken } = step {
        for (slot, count) in taken.into_iter().flatten() {
            decrement_slot_by(&mut event.entity.items[slot], count);
        }
        match event.entity.items[VAT_OUTPUT].as_mut() {
            Some(stack) => {
                let total = stack.count().saturating_add(recipe.output_count);
                let _ = stack.set_count(total);
            }
            None => {
                event.entity.items[VAT_OUTPUT] = item_key(&*host, recipe.output)
                    .and_then(|key| ItemStack::new(key, recipe.output_count));
            }
        }
        // `DigestionCraftingBehaviour.craft`: drain the fluid last.
        let drained = solvent.as_ref().and_then(|(fluid, mb)| {
            let left = mb.saturating_sub(recipe.fluid_mb);
            (left > 0).then(|| (fluid.clone(), left))
        });
        match drained.as_ref() {
            Some((fluid, mb)) => write_solvent(&mut event.entity.nbt, Some((fluid, *mb))),
            None => write_solvent(&mut event.entity.nbt, None),
        }
    }
    write_int(&mut event.entity.nbt, KEY_PROGRESS, i32::from(vat.progress));
    write_int(&mut event.entity.nbt, KEY_TOTAL, i32::from(vat.total));
    if !is_open {
        let solvent = read_solvent(&event.entity.nbt);
        let (inputs, output) = vat_inputs(host, &event.entity.items);
        let input_refs = input_refs(&inputs);
        let host_ref: &dyn Host = &*host;
        let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
        let craftable = digestion::matching_recipe(
            &input_refs,
            solvent.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
            &in_tag,
        )
        .is_some_and(|recipe| {
            digestion::result_fits(
                recipe,
                output.as_ref().map(|(id, count)| (id.as_str(), *count)),
            )
        });
        if !craftable {
            set_open(host, level, pos, true);
            write_int(&mut event.entity.nbt, KEY_PROGRESS, 0);
        }
    }
}

/// `SalAmmoniacAccumulatorBlockEntity.tickServer`: no heat, but no tick
/// at all without a fluid handler below (`getOutputTank` asks the block
/// below; upstream's null context). The result pushes whole into that
/// output (`canCraft` simulates the fill every tick; `craft` fills,
/// extracts one solute when named, drains the evaporant, in that order).
/// The output is read at its first tank, the only tank every tank this
/// port declares (and the Sal Ammoniac Tank upstream) has.
pub fn accumulator_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = level_in_place(host) else {
        return;
    };
    let pos = event.pos;
    if event.entity.items.is_empty() {
        event.entity.items.resize(1, None);
    }
    let mut acc = Accumulator {
        progress: read_int(&event.entity.nbt, KEY_PROGRESS).clamp(0, i32::from(u16::MAX)) as u16,
        total: read_int(&event.entity.nbt, KEY_TOTAL).clamp(0, i32::from(u16::MAX)) as u16,
    };
    if acc.total == 0 {
        acc = Accumulator::new();
    }
    let fluid = read_solvent(&event.entity.nbt);
    let solute_id = event.entity.items[0]
        .as_ref()
        .map(|stack| stack.item().id(&*host));
    // The output tank below, as the pure tick sees it. Its capacity is
    // asked for the matched recipe's result fluid (a handler may refuse
    // fluids outright); with no recipe there is nothing to accept.
    let below = [pos[0], pos[1] - 1, pos[2]];
    let probe_result = {
        let host_ref: &dyn Host = &*host;
        let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
        accumulation::matching_recipe(
            fluid.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
            solute_id.as_deref(),
            &in_tag,
        )
        .map(|recipe| recipe.result)
    };
    let mut contents: Option<(String, u32)> = None;
    let output = match level.capability(host, &FLUIDS, below, Some(Direction::Up)) {
        None => accumulation::OutputTank::Missing,
        Some(handler) => {
            let amount = handler.amount(&mut *host, 0);
            if amount > 0
                && let Some(resource) = handler.resource(host, 0)
            {
                let held = match resource.fluid() {
                    FluidIdentity::Resolved(key) => Some(key.id(&*host)),
                    FluidIdentity::Unresolved(fluid) => Some(fluid.id(&*host)),
                    _ => None,
                };
                contents = held.map(|held| (held, amount));
            }
            let capacity_mb = probe_result
                .and_then(|result| host.fluid_key(result))
                .map_or(0, |key| {
                    let resource = FluidResource::of(&FluidStack::new(key, 1));
                    handler.capacity(host, 0, &resource)
                });
            accumulation::OutputTank::Present {
                contents: contents.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
                capacity_mb,
            }
        }
    };
    let step = {
        let host_ref: &dyn Host = &*host;
        let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
        acc.tick(
            fluid.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
            solute_id.as_deref(),
            &in_tag,
            output,
        )
    };
    if let AccStep::Craft { recipe } = step {
        // `craft`, upstream's order: fill the output whole, then the
        // solute, then the evaporant. A short push rolls back in its
        // transaction and nothing is spent (upstream fills EXECUTE
        // after simulating the same tank this tick; the transaction is
        // this port's way of keeping that atomic).
        let pushed = host.transaction(|host, tx| {
            let handler = level
                .capability(host, &FLUIDS, below, Some(Direction::Up))
                .ok_or(())?;
            let key = host.fluid_key(recipe.result).ok_or(())?;
            let resource = FluidResource::of(&FluidStack::new(key, 1));
            if handler.insert(host, tx, 0, &resource, recipe.result_mb) < recipe.result_mb {
                return Err(());
            }
            Ok::<(), ()>(())
        });
        if pushed.is_ok() {
            if recipe.solute.is_some() {
                decrement_slot(&mut event.entity.items[0]);
            }
            let drained = accumulation::drained_evaporant(
                recipe,
                fluid.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
            );
            write_solvent(&mut event.entity.nbt, drained);
        }
    }
    write_int(&mut event.entity.nbt, KEY_PROGRESS, i32::from(acc.progress));
    write_int(&mut event.entity.nbt, KEY_TOTAL, i32::from(acc.total));
}

/// One vessel beside an incubator, as its tick and readout see it.
struct VesselView {
    pos: [i32; 3],
    item: Option<(String, u32)>,
}

/// The vessel (if any) of each kind standing horizontally beside `pos`,
/// freshly read (`validateMultiblock` upstream re-checks its four horizontal
/// neighbours; this port re-checks every tick instead of caching).
fn scan_vessels(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
) -> [Option<VesselView>; 3] {
    let mut found: [Option<VesselView>; 3] = [None, None, None];
    for [dx, dz] in [[0, -1], [1, 0], [0, 1], [-1, 0]] {
        let at = [pos[0] + dx, pos[1], pos[2] + dz];
        let Some(entity) = host.block_entity(level, at) else {
            continue;
        };
        let kind = match entity.kind(&*host).map(|kind| kind.id(&*host)).as_deref() {
            Some(MERCURY_VESSEL) => VesselKind::Mercury,
            Some(SALT_VESSEL) => VesselKind::Salt,
            Some(SULFUR_VESSEL) => VesselKind::Sulfur,
            _ => continue,
        };
        let item = entity
            .item_slot(&*host, 0)
            .ok()
            .flatten()
            .map(|stack| (stack.item().id(&*host), stack.count()));
        let slot = match kind {
            VesselKind::Mercury => 0,
            VesselKind::Salt => 1,
            VesselKind::Sulfur => 2,
        };
        if found[slot].is_none() {
            found[slot] = Some(VesselView { pos: at, item });
        }
    }
    found
}

/// A vessel's held stack as the pure incubation rules see it, when filled.
fn vessel_item(view: &Option<VesselView>) -> Option<(&str, u32)> {
    view.as_ref()
        .and_then(|view| view.item.as_ref())
        .filter(|(_, count)| *count > 0)
        .map(|(id, count)| (id.as_str(), *count))
}

/// Take one item from the vessel at `at`, in its own transaction
/// (`IncubatorCraftingBehaviour.craft` extracts one per vessel).
fn consume_vessel(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3]) {
    let Some(entity) = host.block_entity(level, at) else {
        return;
    };
    let consumed = host.transaction(|host, tx| -> Result<(), ()> {
        let entity = host.block_entity(level, at).ok_or(())?;
        let stack = entity.item_slot(host, 0).map_err(|_| ())?.ok_or(())?;
        let after = stack.shrink(1);
        entity.set_item_slot(host, tx, 0, after).map_err(|_| ())?;
        Ok(())
    });
    if consumed.is_ok() {
        let _ = entity.set_changed(host);
    }
}

/// `IncubatorBlockEntity.tickServer`: sample the heat below every 20 ticks,
/// then advance only heated, with all three vessel kinds beside it filled —
/// consuming one from each vessel on the craft.
pub fn incubator_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = level_in_place(host) else {
        return;
    };
    let pos = event.pos;
    if event.entity.items.is_empty() {
        event.entity.items.push(None);
    }
    let now = level.game_time(&*host).unwrap_or(0).max(0).unsigned_abs();
    if heat_sample_due(now) {
        // `HeatConsumerBehaviour.isHeated`: a heat provider on any side
        // first, else this consumer's own receiver hot-until (the caloric
        // emitter's push, `caloric::is_hot`).
        let hot_until = read_long(&event.entity.nbt, KEY_HOT_UNTIL);
        let heated = sampled_heat(host, level, pos, hot_until, now);
        write_int(&mut event.entity.nbt, KEY_HEAT, i32::from(heated));
        // `HeatConsumerBehaviour` writes `lit` only where the block has the
        // property; the incubator declares none.
        if level.block_property(&*host, pos, "lit").is_some() {
            set_lit(host, level, pos, heated);
        }
    }
    let heated = read_int(&event.entity.nbt, KEY_HEAT) != 0;
    let mut incubator = Incubator {
        progress: read_int(&event.entity.nbt, KEY_PROGRESS).clamp(0, i32::from(u16::MAX)) as u16,
        total: read_int(&event.entity.nbt, KEY_TOTAL).clamp(0, i32::from(u16::MAX)) as u16,
    };
    if incubator.total == 0 {
        incubator = Incubator::new();
    }
    let vessels = scan_vessels(host, level, pos);
    let views: [&Option<VesselView>; 3] = [&vessels[0], &vessels[1], &vessels[2]];
    // `onInputItemChanged` on any vessel: a changed trio starts over.
    let signature = views
        .iter()
        .map(|view| {
            view.as_ref()
                .and_then(|view| view.item.as_ref())
                .map_or("", |(id, _)| id.as_str())
        })
        .collect::<Vec<_>>()
        .join("|");
    if read_str(&event.entity.nbt, KEY_INCUBATOR_INPUT) != signature {
        write_str(&mut event.entity.nbt, KEY_INCUBATOR_INPUT, &signature);
        incubator.progress = 0;
        incubator.total = incubation::INCUBATION_DEFAULT_TIME;
    }
    let output_id = event.entity.items[0]
        .as_ref()
        .map(|stack| stack.item().id(&*host));
    let output_count = event.entity.items[0].as_ref().map_or(0, ItemStack::count);
    let step = {
        let host_ref: &dyn Host = &*host;
        let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
        incubator.tick(
            heated,
            vessel_item(views[0]),
            vessel_item(views[1]),
            vessel_item(views[2]),
            output_id.as_deref().map(|id| (id, output_count)),
            &in_tag,
        )
    };
    if let IncubationStep::Craft(recipe) = step {
        for view in views.iter().filter_map(|view| view.as_ref()) {
            consume_vessel(host, level, view.pos);
        }
        match event.entity.items[0].as_mut() {
            Some(stack) => {
                let total = stack.count().saturating_add(recipe.output_count);
                let _ = stack.set_count(total);
            }
            None => {
                event.entity.items[0] = item_key(&*host, recipe.output)
                    .and_then(|key| ItemStack::new(key, recipe.output_count));
            }
        }
    }
    write_int(
        &mut event.entity.nbt,
        KEY_PROGRESS,
        i32::from(incubator.progress),
    );
    write_int(&mut event.entity.nbt, KEY_TOTAL, i32::from(incubator.total));
}

/// One pedestal beside an array, as the emitter's tick and readout see it.
struct PedestalView {
    pos: [i32; 3],
    item: Option<(String, u32)>,
}

/// The emitter's linked pedestal positions, as its saved compound holds them
/// (`setSelectedPoints` upstream, written by this port's link clicks).
#[derive(Default)]
struct LinkState {
    sources: Vec<[i32; 3]>,
    target: Option<[i32; 3]>,
    result: Option<[i32; 3]>,
}

fn read_links(data: &Compound) -> LinkState {
    let at = |prefix: &str| {
        [
            read_int(data, &format!("{prefix}X")),
            read_int(data, &format!("{prefix}Y")),
            read_int(data, &format!("{prefix}Z")),
        ]
    };
    let count = read_int(data, KEY_LINK_COUNT).clamp(0, 64) as usize;
    LinkState {
        sources: (0..count).map(|i| at(&format!("source{i}"))).collect(),
        target: (read_int(data, "hasTarget") != 0).then(|| at("target")),
        result: (read_int(data, "hasResult") != 0).then(|| at("result")),
    }
}

fn links_patch(links: &LinkState) -> Compound {
    let mut patch = Compound::new();
    let put = |patch: &mut Compound, prefix: &str, at: [i32; 3]| {
        write_int(patch, &format!("{prefix}X"), at[0]);
        write_int(patch, &format!("{prefix}Y"), at[1]);
        write_int(patch, &format!("{prefix}Z"), at[2]);
    };
    write_int(&mut patch, "hasTarget", i32::from(links.target.is_some()));
    write_int(&mut patch, "hasResult", i32::from(links.result.is_some()));
    if let Some(at) = links.target {
        put(&mut patch, "target", at);
    }
    if let Some(at) = links.result {
        put(&mut patch, "result", at);
    }
    write_int(
        &mut patch,
        KEY_LINK_COUNT,
        i32::try_from(links.sources.len()).unwrap_or(i32::MAX),
    );
    for (index, at) in links.sources.iter().enumerate() {
        put(&mut patch, &format!("source{index}"), *at);
    }
    patch
}

/// The pedestal of the wanted kind at `at`, freshly read (the emitter
/// re-validates its linked positions every tick, as upstream's
/// `validateMultiblock` re-checks its selected points).
fn pedestal_view(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: [i32; 3],
    kind: &str,
) -> Option<PedestalView> {
    let entity = host.block_entity(level, at)?;
    if !is_kind(&*host, entity, kind) {
        return None;
    }
    let item = entity
        .item_slot(&*host, 0)
        .ok()
        .flatten()
        .map(|stack| (stack.item().id(&*host), stack.count()));
    Some(PedestalView { pos: at, item })
}

/// A pedestal's held stack as the pure reformation rules see it, when filled.
fn pedestal_item(view: &PedestalView) -> Option<(&str, u32)> {
    view.item
        .as_ref()
        .filter(|(_, count)| *count > 0)
        .map(|(id, count)| (id.as_str(), *count))
}

/// Take `count` items from the pedestal at `at`, in its own transaction
/// (`ReformationArrayCraftingBehaviour.craft` extracts each source entry's
/// count from its assigned pedestal).
fn consume_pedestal(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3], count: u32) {
    let Some(entity) = host.block_entity(level, at) else {
        return;
    };
    let consumed = host.transaction(|host, tx| -> Result<(), ()> {
        let entity = host.block_entity(level, at).ok_or(())?;
        let stack = entity.item_slot(host, 0).map_err(|_| ())?.ok_or(())?;
        let after = stack.shrink(count);
        entity.set_item_slot(host, tx, 0, after).map_err(|_| ())?;
        Ok(())
    });
    if consumed.is_ok() {
        let _ = entity.set_changed(host);
    }
}

/// Insert the craft's result into the result pedestal at `at`, onto a stack
/// of the same item.
fn insert_result(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: [i32; 3],
    output: &str,
    count: u32,
) {
    let Some(entity) = host.block_entity(level, at) else {
        return;
    };
    let inserted = host.transaction(|host, tx| -> Result<(), ()> {
        let entity = host.block_entity(level, at).ok_or(())?;
        let total = match entity.item_slot(host, 0).map_err(|_| ())? {
            Some(stack) => {
                if stack.item().id(host) != output {
                    return Err(());
                }
                stack.count().saturating_add(count)
            }
            None => count,
        };
        let key = item_key(host, output).ok_or(())?;
        let stack = ItemStack::new(key, total).ok_or(())?;
        entity
            .set_item_slot(host, tx, 0, Some(stack))
            .map_err(|_| ())?;
        Ok(())
    });
    if inserted.is_ok() {
        let _ = entity.set_changed(host);
    }
}

/// `SulfuricFluxEmitterBlockEntity.tickServer`: with a valid linked array
/// (target, result and at least one source pedestal standing where linked),
/// advance toward the matched recipe — draining its mercury flux on the
/// craft and consuming each source entry from its pedestal.
pub fn emitter_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = level_in_place(host) else {
        return;
    };
    let pos = event.pos;
    let links = read_links(&event.entity.nbt);
    let target_view = links
        .target
        .and_then(|at| pedestal_view(host, level, at, TARGET_PEDESTAL));
    let result_view = links
        .result
        .and_then(|at| pedestal_view(host, level, at, RESULT_PEDESTAL));
    let sources: Vec<PedestalView> = links
        .sources
        .iter()
        .filter_map(|&at| pedestal_view(host, level, at, SOURCE_PEDESTAL))
        .collect();
    let linked = target_view.is_some() && result_view.is_some() && !sources.is_empty();
    let mut emitter = Emitter {
        progress: read_int(&event.entity.nbt, KEY_PROGRESS).clamp(0, i32::from(u16::MAX)) as u16,
        total: read_int(&event.entity.nbt, KEY_TOTAL).clamp(0, i32::from(u16::MAX)) as u16,
    };
    if emitter.total == 0 {
        emitter = Emitter::new();
    }
    // `onInputItemChanged` on any pedestal: a changed array starts over.
    let signature = std::iter::once(
        target_view
            .as_ref()
            .and_then(|view| view.item.as_ref())
            .map_or("", |(id, _)| id.as_str()),
    )
    .chain(
        sources
            .iter()
            .map(|view| view.item.as_ref().map_or("", |(id, _)| id.as_str())),
    )
    .collect::<Vec<_>>()
    .join("|");
    if read_str(&event.entity.nbt, KEY_ARRAY_INPUT) != signature {
        write_str(&mut event.entity.nbt, KEY_ARRAY_INPUT, &signature);
        emitter.progress = 0;
        emitter.total = reformation::REFORMATION_DEFAULT_TIME;
    }
    let source_stacks: Vec<Option<(&str, u32)>> = sources.iter().map(pedestal_item).collect();
    let target_item = target_view.as_ref().and_then(pedestal_item);
    let output = result_view.as_ref().and_then(pedestal_item);
    let mut flux = read_int(&event.entity.nbt, KEY_FLUX).clamp(
        0,
        i32::try_from(reformation::EMITTER_CAPACITY).unwrap_or(i32::MAX),
    ) as u32;
    let step = {
        let host_ref: &dyn Host = &*host;
        let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
        emitter.tick(linked, &source_stacks, target_item, flux, output, &in_tag)
    };
    if let ReformationStep::Craft(recipe, assignment) = step {
        flux = flux.saturating_sub(recipe.mercury_flux);
        for (entry, &pedestal) in assignment.iter().enumerate() {
            consume_pedestal(
                host,
                level,
                sources[pedestal].pos,
                recipe.sources[entry].count,
            );
        }
        if let Some(result) = &result_view {
            insert_result(host, level, result.pos, recipe.output, recipe.output_count);
        }
    }
    write_int(
        &mut event.entity.nbt,
        KEY_PROGRESS,
        i32::from(emitter.progress),
    );
    write_int(&mut event.entity.nbt, KEY_TOTAL, i32::from(emitter.total));
    write_int(
        &mut event.entity.nbt,
        KEY_FLUX,
        i32::try_from(flux).unwrap_or(i32::MAX),
    );
    let _ = pos;
}

/// `MercuryCatalystBlockEntity.tickServer`: convert queued mercury batches
/// at 20 flux a tick, and every 20 ticks push what fits into neighbouring
/// emitters. (Upstream shuffles its push directions and stops pushing at a
/// redstone signal; this port pushes in a fixed order, always — recorded
/// deviations in `notes.md`.)
pub fn catalyst_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = level_in_place(host) else {
        return;
    };
    let pos = event.pos;
    if event.entity.items.is_empty() {
        event.entity.items.push(None);
    }
    let input = event.entity.items[0]
        .as_ref()
        .map(|stack| (stack.item().id(&*host), stack.count()));
    let mut catalyst = Catalyst {
        stored: read_int(&event.entity.nbt, KEY_FLUX).clamp(
            0,
            i32::try_from(reformation::CATALYST_CAPACITY).unwrap_or(i32::MAX),
        ) as u32,
        to_convert: read_int(&event.entity.nbt, KEY_TO_CONVERT).max(0) as u32,
        per_tick: read_int(&event.entity.nbt, KEY_PER_TICK).max(0) as u32,
    };
    if let CatalystStep::Consumed(_) =
        catalyst.tick(input.as_ref().map(|(id, n)| (id.as_str(), *n)))
    {
        decrement_slot(&mut event.entity.items[0]);
    }
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u32;
    if now.is_multiple_of(reformation::CATALYST_PUSH_INTERVAL) {
        for [dx, dy, dz] in [
            [0, 1, 0],
            [0, -1, 0],
            [0, 0, -1],
            [1, 0, 0],
            [0, 0, 1],
            [-1, 0, 0],
        ] {
            if catalyst.stored == 0 {
                break;
            }
            let at = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
            let Some(entity) = host.block_entity(level, at) else {
                continue;
            };
            // Upstream pushes into any `MERCURY_FLUX_HANDLER` neighbour:
            // the sulfuric emitter here, and the caloric emitter (both
            // 1000-capacity stores).
            let capacity = if is_kind(&*host, entity, EMITTER) {
                reformation::EMITTER_CAPACITY
            } else if is_kind(&*host, entity, CALORIC_EMITTER) {
                caloric::FLUX_CAPACITY
            } else {
                continue;
            };
            let Some(saved) = entity.data(&*host) else {
                continue;
            };
            let held = read_int(&saved, KEY_FLUX)
                .clamp(0, i32::try_from(capacity).unwrap_or(i32::MAX))
                as u32;
            let amount = reformation::push_amount(catalyst.stored, held, capacity);
            if amount == 0 {
                continue;
            }
            let mut patch = Compound::new();
            write_int(
                &mut patch,
                KEY_FLUX,
                i32::try_from(held.saturating_add(amount)).unwrap_or(i32::MAX),
            );
            if entity.merge_data(host, patch).is_ok() {
                catalyst.stored -= amount;
            }
        }
    }
    write_int(
        &mut event.entity.nbt,
        KEY_FLUX,
        i32::try_from(catalyst.stored).unwrap_or(i32::MAX),
    );
    write_int(
        &mut event.entity.nbt,
        KEY_TO_CONVERT,
        i32::try_from(catalyst.to_convert).unwrap_or(i32::MAX),
    );
    write_int(
        &mut event.entity.nbt,
        KEY_PER_TICK,
        i32::try_from(catalyst.per_tick).unwrap_or(i32::MAX),
    );
}

/// The caloric emitter's linked target from its saved compound, or `None`
/// (`selectedPoints` upstream, written by this port's link clicks).
fn read_caloric_target(data: &Compound) -> Option<[i32; 3]> {
    (read_int(data, KEY_HAS_CALORIC_TARGET) != 0).then(|| {
        [
            read_int(data, "caloricTargetX"),
            read_int(data, "caloricTargetY"),
            read_int(data, "caloricTargetZ"),
        ]
    })
}

/// `CaloricFluxEmitterBlockEntity.tickServer`: every 20 ticks, while
/// enabled (no neighbour redstone signal), spend 100 stored flux to keep
/// the linked consumer hot for 120 ticks — only when that consumer could
/// craft and is not already hot past the next slow tick. The consumer is
/// reached through the mod's `HEAT_RECEIVER` capability (upstream's
/// `getCapability(HEAT_RECEIVER, …)`), and the push lands in its saved
/// `hotUntil` through `HeatReceiver::set_hot_until` (`setHotUntil`).
pub fn caloric_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = level_in_place(host) else {
        return;
    };
    let pos = event.pos;
    let now_u64 = level.game_time(&*host).unwrap_or(0).max(0).unsigned_abs();
    if !caloric::heat_due(now_u64) {
        return;
    }
    let now = i64::try_from(now_u64).unwrap_or(i64::MAX);
    let enabled = !level.has_neighbor_signal(&*host, pos);
    let flux = read_int(&event.entity.nbt, KEY_FLUX)
        .clamp(0, i32::try_from(caloric::FLUX_CAPACITY).unwrap_or(i32::MAX)) as u32;
    let Some(target) =
        read_caloric_target(&event.entity.nbt).filter(|at| caloric::in_range(pos, *at))
    else {
        return;
    };
    let Some(receiver) = level.capability(&mut *host, &HEAT_RECEIVER, target, None) else {
        return;
    };
    let ready = receiver.ready_to_receive(&mut *host);
    let hot_until = receiver.hot_until(&mut *host);
    let Some((left, until)) = caloric::push(now, enabled, flux, ready, hot_until) else {
        return;
    };
    if receiver.set_hot_until(&mut *host, until) {
        write_int(
            &mut event.entity.nbt,
            KEY_FLUX,
            i32::try_from(left).unwrap_or(i32::MAX),
        );
    }
}

/// Whether the heat consumer at `pos` (of block id `kind`) could craft
/// right now — upstream's `CraftingHeatReceiver.readyToReceive`
/// (`couldCraftLastTick`): a matching recipe with its sized input, covering
/// solvent where the cauldron needs it, the incubator's three vessels
/// filled, and room for the whole result. Recomputed here from the live
/// slots, as the consumer's own tick decides it each tick.
fn consumer_ready(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], kind: &str) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    if !is_kind(&*host, entity, kind) {
        return false;
    }
    let slot = |index: u32| {
        entity
            .item_slot(&*host, index)
            .ok()
            .flatten()
            .map(|stack| (stack.item().id(&*host), stack.count()))
            .filter(|(_, count)| *count > 0)
    };
    match kind {
        OVEN => {
            let Some((item, held)) = slot(INPUT as u32) else {
                return false;
            };
            let host_ref: &dyn Host = &*host;
            let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
            let Some(recipe) = runtime::recipe_for(&item, &in_tag) else {
                return false;
            };
            held >= recipe.count
                && runtime::output_fits(
                    recipe,
                    slot(OUTPUT as u32)
                        .as_ref()
                        .map(|(id, n)| (id.as_str(), *n)),
                )
        }
        DISTILLER => {
            let Some((item, held)) = slot(INPUT as u32) else {
                return false;
            };
            let host_ref: &dyn Host = &*host;
            let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
            let Some(recipe) = distillation::recipe_for_distillation(&item, &in_tag) else {
                return false;
            };
            held >= recipe.count
                && runtime::output_fits(
                    recipe,
                    slot(OUTPUT as u32)
                        .as_ref()
                        .map(|(id, n)| (id.as_str(), *n)),
                )
        }
        CAULDRON => {
            let Some((item, _)) = slot(INPUT as u32) else {
                return false;
            };
            let host_ref: &dyn Host = &*host;
            let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
            let Some(recipe) = liquefaction::recipe_for_liquefaction(&item, &in_tag) else {
                return false;
            };
            let solvent = read_solvent(&entity.data(&*host).unwrap_or_default());
            liquefaction::solvent_covers(
                recipe,
                solvent.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
            ) && liquefaction::result_fits(
                recipe,
                slot(OUTPUT as u32)
                    .as_ref()
                    .map(|(id, n)| (id.as_str(), *n)),
            )
        }
        INCUBATOR => {
            let output = slot(0);
            let vessels = scan_vessels(host, level, pos);
            let host_ref: &dyn Host = &*host;
            let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
            incubation::matching_recipe(
                vessel_item(&vessels[0]),
                vessel_item(&vessels[1]),
                vessel_item(&vessels[2]),
                output.as_ref().map(|(id, n)| (id.as_str(), *n)),
                &in_tag,
            )
            .is_some()
        }
        _ => false,
    }
}

/// The nearest placed caloric emitter within [`caloric::RANGE`] of `pos`,
/// by squared distance (this port's server-side stand-in for upstream's
/// client selection, as the sulfuric emitter's link clicks are).
fn nearest_caloric_emitter(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<[i32; 3]> {
    let range = caloric::RANGE;
    let mut best: Option<(i64, [i32; 3])> = None;
    for dx in -range..=range {
        for dy in -range..=range {
            for dz in -range..=range {
                let at = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                if !caloric::in_range(pos, at) {
                    continue;
                }
                let Some(entity) = host.block_entity(level, at) else {
                    continue;
                };
                if !is_kind(&*host, entity, CALORIC_EMITTER) {
                    continue;
                }
                let distance = i64::from(dx) * i64::from(dx)
                    + i64::from(dy) * i64::from(dy)
                    + i64::from(dz) * i64::from(dz);
                if best.is_none_or(|(held, _)| distance < held) {
                    best = Some((distance, at));
                }
            }
        }
    }
    best.map(|(_, at)| at)
}

/// A heat consumer clicked with the caloric emitter in hand: link it as
/// the target of the nearest placed caloric emitter in range (replacing
/// any previous target — upstream keeps one selected point), and swallow
/// the click so the emitter item never inserts.
fn link_caloric(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    if let Some(at) = nearest_caloric_emitter(host, level, pos)
        && let Some(entity) = host.block_entity(level, at)
    {
        let mut patch = Compound::new();
        write_int(&mut patch, KEY_HAS_CALORIC_TARGET, 1);
        write_int(&mut patch, "caloricTargetX", pos[0]);
        write_int(&mut patch, "caloricTargetY", pos[1]);
        write_int(&mut patch, "caloricTargetZ", pos[2]);
        let _ = entity.merge_data(host, patch);
    }
    Some(InteractionResult::Success)
}

/// Whether the click's held stack is the caloric flux emitter (the link
/// click's item, upstream's selection item).
fn held_is_caloric(host: &dyn Host, event: &UseItemOnEvent<'_>) -> bool {
    event
        .click
        .stack
        .is_some_and(|stack| stack.count() > 0 && stack.item().id(host) == CALORIC_EMITTER)
}

/// The caloric emitter with an item in hand does nothing here (upstream
/// shows its status on a placed-emitter right-click; the link clicks live
/// on the heat consumers).
pub fn caloric_use_item_on(
    _host: &mut dyn ServerHost,
    _event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    None
}

/// The caloric emitter on an empty hand: its status, as text (upstream's
/// outline popup has no port-side stand-in; `/theurgy info` reads more).
pub fn caloric_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    if event.click.stack.is_some_and(|stack| stack.count() > 0) {
        return None;
    }
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    let entity = host.block_entity(level, pos)?;
    if !is_kind(&*host, entity, CALORIC_EMITTER) {
        return None;
    }
    let data = entity.data(&*host).unwrap_or_default();
    let target = match read_caloric_target(&data) {
        Some(at) => format!("{at:?}"),
        None => "none".to_owned(),
    };
    let enabled = !level.has_neighbor_signal(&*host, pos);
    feedback(
        host,
        format!(
            "Caloric Flux Emitter at {pos:?}: flux {}, target {target}, enabled {enabled}",
            read_int(&data, KEY_FLUX).max(0),
        ),
    );
    Some(InteractionResult::Success)
}

/// The nearest placed emitter within `LINK_RANGE` of `pos`, by squared
/// distance (the selection upstream records client-side while the emitter
/// item is held; this port links against an already-placed emitter).
fn nearest_emitter(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
    let range = reformation::LINK_RANGE;
    let mut best: Option<(i64, [i32; 3])> = None;
    for dx in -range..=range {
        for dy in -range..=range {
            for dz in -range..=range {
                let at = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                let Some(entity) = host.block_entity(level, at) else {
                    continue;
                };
                if !is_kind(&*host, entity, EMITTER) {
                    continue;
                }
                let distance = i64::from(dx) * i64::from(dx)
                    + i64::from(dy) * i64::from(dy)
                    + i64::from(dz) * i64::from(dz);
                if best.is_none_or(|(held, _)| distance < held) {
                    best = Some((distance, at));
                }
            }
        }
    }
    best.map(|(_, at)| at)
}

/// A pedestal click with the emitter in hand: link (or, for a source already
/// linked, unlink) this pedestal on the nearest placed emitter in range —
/// this port's server-side stand-in for upstream's client selection
/// (`SulfuricFluxEmitterSelectionBehaviour`), recorded in `notes.md`. The
/// click is swallowed either way, so the emitter item never inserts.
fn link_pedestal(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
    kind: PedestalKind,
) -> Option<InteractionResult> {
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    let Some(at) = nearest_emitter(host, level, pos) else {
        return Some(InteractionResult::Success);
    };
    let Some(entity) = host.block_entity(level, at) else {
        return Some(InteractionResult::Success);
    };
    let mut links = read_links(&entity.data(&*host).unwrap_or_default());
    match kind {
        PedestalKind::Source => {
            if let Some(index) = links.sources.iter().position(|&held| held == pos) {
                links.sources.remove(index);
            } else {
                links.sources.push(pos);
            }
        }
        PedestalKind::Target => links.target = Some(pos),
        PedestalKind::Result => links.result = Some(pos),
    }
    let _ = entity.merge_data(host, links_patch(&links));
    Some(InteractionResult::Success)
}

/// Whether the click's held stack is the sulfuric flux emitter (the link
/// click's item, upstream's selection item).
fn held_is_emitter(host: &dyn Host, event: &UseItemOnEvent<'_>) -> bool {
    event
        .click
        .stack
        .is_some_and(|stack| stack.count() > 0 && stack.item().id(host) == EMITTER)
}

/// One stack as the pure fermentation rules see it: `(item id, count)`.
type StackView = Option<(String, u32)>;

/// Owned views of the vat's three input stacks and its output.
fn vat_inputs(host: &dyn Host, items: &[Option<ItemStack>]) -> ([StackView; 3], StackView) {
    let read = |slot: usize| {
        items
            .get(slot)
            .and_then(|stack| stack.as_ref())
            .map(|stack| (stack.item().id(host), stack.count()))
    };
    ([read(0), read(1), read(2)], read(VAT_OUTPUT))
}

/// The borrowed slice the pure tick matches against.
fn input_refs(inputs: &[StackView; 3]) -> [Option<(&str, u32)>; 3] {
    [
        inputs[0].as_ref().map(|(id, n)| (id.as_str(), *n)),
        inputs[1].as_ref().map(|(id, n)| (id.as_str(), *n)),
        inputs[2].as_ref().map(|(id, n)| (id.as_str(), *n)),
    ]
}

fn decrement_slot(slot: &mut Option<ItemStack>) {
    match slot.as_mut() {
        Some(stack) if stack.count() > 1 => {
            let left = stack.count() - 1;
            let _ = stack.set_count(left);
        }
        _ => *slot = None,
    }
}

/// Take a sized ingredient's count from a digestion input slot.
fn decrement_slot_by(slot: &mut Option<ItemStack>, count: u32) {
    match slot.as_mut() {
        Some(stack) if stack.count() > count => {
            let left = stack.count() - count;
            let _ = stack.set_count(left);
        }
        _ => *slot = None,
    }
}

/// Whether the vat at `pos` is open (its declared default state).
fn vat_is_open(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block_property(host, pos, "open").as_deref() != Some("false")
}

/// Write the vat's `open` state, keeping its block entity.
fn set_open(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], open: bool) {
    let wanted = if open { "true" } else { "false" };
    if level.block_property(&*host, pos, "open").as_deref() != Some(wanted) {
        let _ = host.set_block_property(pos, "open", wanted);
    }
}

/// `PyromanticBrazierBlockEntity.tickServer`: burn down, then load the next fuel item, and
/// publish `lit`.
pub fn brazier_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = level_in_place(host) else {
        return;
    };
    let pos = event.pos;
    if event.entity.items.is_empty() {
        event.entity.items.push(None);
    }
    let fuel = event.entity.items[0]
        .as_ref()
        .map(|stack| burn_time(&*host, stack));
    let mut brazier = Brazier {
        remaining: read_int(&event.entity.nbt, KEY_REMAINING).clamp(0, i32::from(u16::MAX)) as u16,
    };
    let burn = brazier.tick(fuel);
    if burn.consumed {
        take_one_fuel(host, &mut event.entity);
    }
    write_int(
        &mut event.entity.nbt,
        KEY_REMAINING,
        i32::from(brazier.remaining),
    );
    if burn.changed {
        set_lit(host, level, pos, burn.lit);
    }
}

// ---------------------------------------------------------------------------
// Mercurial logistics: copper wires, connector nodes, leaf extractors.
// ---------------------------------------------------------------------------

/// A logistics node's wire neighbours from its saved compound.
fn read_wires(data: &Compound) -> Vec<[i32; 3]> {
    let count = read_int(data, KEY_WIRE_COUNT).max(0) as usize;
    (0..count)
        .map(|index| {
            [
                read_int(data, &format!("wire{index}X")),
                read_int(data, &format!("wire{index}Y")),
                read_int(data, &format!("wire{index}Z")),
            ]
        })
        .collect()
}

/// Write a node's wire neighbours back in the shape [`read_wires`] reads.
fn write_wires(data: &mut Compound, wires: &[[i32; 3]]) {
    write_int(
        data,
        KEY_WIRE_COUNT,
        i32::try_from(wires.len()).unwrap_or(i32::MAX),
    );
    for (index, at) in wires.iter().enumerate() {
        write_int(data, &format!("wire{index}X"), at[0]);
        write_int(data, &format!("wire{index}Y"), at[1]);
        write_int(data, &format!("wire{index}Z"), at[2]);
    }
}

/// Whether `pos` carries a logistics block entity (a wire endpoint).
fn is_logistics(host: &dyn Host, entity: BlockEntityRef) -> bool {
    entity
        .kind(host)
        .is_some_and(|kind| LOGISTICS_KINDS.contains(&kind.id(host).as_str()))
}

/// The wire neighbours of the logistics node at `pos`, freshly read.
fn wire_neighbours(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Vec<[i32; 3]> {
    let Some(entity) = host.block_entity(level, pos) else {
        return Vec::new();
    };
    if !is_logistics(host, entity) {
        return Vec::new();
    }
    read_wires(&entity.data(host).unwrap_or_default())
}

/// Add or remove the wire `at`–`other` on `at`'s saved compound (the other
/// end is updated by the caller, as upstream's graph edge is one edge).
fn set_wire(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3], other: [i32; 3], add: bool) {
    let Some(entity) = host.block_entity(level, at) else {
        return;
    };
    let mut wires = read_wires(&entity.data(&*host).unwrap_or_default());
    if add {
        if !wires.contains(&other) {
            wires.push(other);
        }
    } else {
        wires = logistics::wires_after_removal(&wires, other);
    }
    let mut patch = Compound::new();
    write_wires(&mut patch, &wires);
    let _ = entity.merge_data(host, patch);
}

/// Upstream `LogisticsItemConnectorBlock.onRemove` (the fluid connector and
/// the connection node classes run the same removal): a broken logistics node
/// refunds one copper wire per stored wire edge and the filter item it
/// carries, and every surviving node forgets it
/// (`Wires.get(level).removeWiresFor(pos)`).
///
/// The pin gives this moment no writable hook of its own: `block_drops` and
/// `affect_neighbors_after_removal` run on a read-only `LevelHost` (the first
/// cannot even build an `ItemStack` - `LevelHost` has no `item_key` - and the
/// second only collects neighbour updates). `break_block` is the removal hook
/// that carries a `ServerHost`, so the player-break path is ported here; a
/// piston or `/setblock` removal keeps upstream's refund unimplemented
/// (recorded in `notes.md`).
pub fn logistics_break_block(host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) {
    if event.cancelled {
        return;
    }
    let pos = event.pos;
    let Some(level) = level_in_place(&*host) else {
        return;
    };
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    if !is_logistics(&*host, entity) {
        return;
    }
    let data = entity.data(&*host).unwrap_or_default();
    let wires = read_wires(&data);
    let applied = applied_filter_of(&data);
    // One copper-wire stack for every edge, as upstream pops
    // `new ItemStack(COPPER_WIRE, removedWires)`.
    let refund = logistics::wire_refund(&wires);
    if refund > 0
        && let Some(key) = item_key(&*host, COPPER_WIRE)
        && let Some(stack) = ItemStack::new(key, refund)
    {
        let _ = level.pop_resource(&mut *host, pos, stack);
    }
    // The filter's own `onRemove` drops the configured filter item.
    if !applied.is_empty()
        && let Some(stack) = build_filter_stack(&*host, &applied)
    {
        let _ = level.pop_resource(&mut *host, pos, stack);
    }
    // Every survivor drops the edge to the removed node.
    for other in wires {
        if let Some(neighbour) = host.block_entity(level, other)
            && is_logistics(&*host, neighbour)
        {
            set_wire(host, level, other, pos, false);
        }
    }
}

/// Every logistics block of kind `want` reachable from `start` through
/// wires (connector nodes included as graph hops), in breadth-first order.
fn reachable_nodes(host: &dyn Host, level: LevelRef, start: [i32; 3], want: &str) -> Vec<[i32; 3]> {
    let seed = wire_neighbours(host, level, start);
    reachable_nodes_seeded(host, level, start, &seed, want)
}

/// [`reachable_nodes`] with the start node's wires already read — the tick
/// path: a block entity is out of the world during its own tick, so
/// `block_entity(self)` answers nothing there and the tick event's saved
/// compound is the only read of the start node's wires.
fn reachable_nodes_seeded(
    host: &dyn Host,
    level: LevelRef,
    start: [i32; 3],
    seed: &[[i32; 3]],
    want: &str,
) -> Vec<[i32; 3]> {
    let mut seen = vec![start];
    let mut found = Vec::new();
    let mut frontier = 0;
    while frontier < seen.len() {
        let at = seen[frontier];
        frontier += 1;
        let neighbours: Vec<[i32; 3]> = if at == start {
            seed.to_vec()
        } else {
            wire_neighbours(host, level, at)
        };
        for next in neighbours {
            if seen.contains(&next) {
                continue;
            }
            seen.push(next);
            if let Some(entity) = host.block_entity(level, next)
                && is_kind(host, entity, want)
            {
                found.push(next);
            }
        }
    }
    found
}

/// The node's declared facing at `pos` (the content `facing` property);
/// UP when the state read does not answer, upstream's default state.
fn node_facing(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Facing {
    level
        .block_property(host, pos, "facing")
        .and_then(|name| Facing::from_name(&name))
        .unwrap_or_default()
}

/// The `mod_api::Direction` of a facing (the capability context's type).
fn direction_of(facing: Facing) -> Direction {
    match facing {
        Facing::Down => Direction::Down,
        Facing::Up => Direction::Up,
        Facing::North => Direction::North,
        Facing::South => Direction::South,
        Facing::West => Direction::West,
        Facing::East => Direction::East,
    }
}

/// The facing of a `mod_api::Direction`.
fn facing_of(direction: Direction) -> Facing {
    match direction {
        Direction::Down => Facing::Down,
        Direction::Up => Facing::Up,
        Direction::North => Facing::North,
        Direction::South => Facing::South,
        Direction::West => Facing::West,
        Direction::East => Facing::East,
    }
}

/// The block a leaf targets and the face it asks it through:
/// the block behind its facing, seen through the wand override or the facing
/// (`LeafNodeBehaviour.getTargetContext`).
fn leaf_target(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    direction_override: Option<i32>,
) -> ([i32; 3], Direction) {
    let facing = node_facing(host, level, pos);
    (
        logistics::target_of(pos, facing),
        direction_of(logistics::target_context(facing, direction_override)),
    )
}

/// The fluid handler beside a leaf node, as `(position, face)`: the block
/// behind the node's facing, where upstream's `BlockItem` records its target
/// at placement, asked through the wand override or the facing.
fn fluid_target(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    direction_override: Option<i32>,
) -> Option<([i32; 3], Direction)> {
    let (at, face) = leaf_target(&*host, level, pos, direction_override);
    level
        .capability(host, &FLUIDS, at, Some(face))
        .map(|_| (at, face))
}

/// The item handler beside a leaf node, as [`fluid_target`] is for fluids.
fn item_target(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    direction_override: Option<i32>,
) -> Option<([i32; 3], Direction)> {
    let (at, face) = leaf_target(&*host, level, pos, direction_override);
    level
        .capability(host, &ITEMS, at, Some(face))
        .filter(|handler| handler.size(&mut *host) > 0)
        .map(|_| (at, face))
}

/// `DirectionalBlock.getStateForPlacement` for the five logistics nodes: the
/// clicked face becomes `facing`, flipped when the clicked block is another
/// node already facing that way (two nodes placed back to back point apart).
pub fn logistics_state_for_placement(
    level: &dyn LevelHost,
    event: &mut StateForPlacementEvent<'_>,
) -> Option<Option<BlockState>> {
    let clicked = facing_of(event.context.face);
    let hit = event.context.hit_pos;
    let behind = level.block_state([hit.x, hit.y, hit.z]);
    let behind_block = behind.and_then(|state| level.state_block(state));
    let same = behind_block.is_some() && behind_block == level.state_block(event.state);
    let behind_facing = behind
        .and_then(|state| level.state_property(state, "facing"))
        .and_then(Facing::from_name);
    let behind = match (same, behind_facing) {
        (true, Some(facing)) => Some((true, facing)),
        _ => None,
    };
    let facing = logistics::placement_facing(clicked, behind);
    Some(level.state_with_property(event.state, "facing", facing.as_str()))
}

/// Upstream `LogisticsConnectionNodeBlock.canSurvive`: the block behind the
/// node's facing (its recorded target) must not be air. Replaces vanilla's
/// rule for the five logistics nodes; an unreadable neighbour reads as air.
pub fn logistics_can_survive(level: &dyn LevelHost, event: &mut CanSurviveEvent) -> Option<bool> {
    let facing = level
        .state_property(event.state, "facing")
        .and_then(Facing::from_name)
        .unwrap_or_default();
    let behind = logistics::target_of([event.pos.x, event.pos.y, event.pos.z], facing);
    let behind = level
        .block_state(behind)
        .and_then(|state| level.state_block(state));
    Some(logistics::survives_behind(behind))
}

/// Upstream `LogisticsConnectionNodeBlock.updateShape`: the node drops to air
/// when the neighbour on the side behind its facing is gone; any other
/// neighbour keeps its state.
pub fn logistics_update_shape(
    level: &mut dyn LevelTicksHost,
    event: &mut UpdateShapeEvent,
) -> Option<BlockState> {
    let facing = level
        .state_property(event.state, "facing")
        .and_then(Facing::from_name)
        .unwrap_or_default();
    let neighbour_is_air = !logistics::survives_behind(level.state_block(event.neighbour));
    if logistics::drops_on_update(facing, facing_of(event.direction), neighbour_is_air) {
        level.block_state_id("minecraft:air")
    } else {
        None
    }
}

/// The readout's fluid target: the handler's position and first tank,
/// `empty` when nothing stands behind the facing.
fn fluid_target_text(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    config: LeafConfig,
) -> String {
    let Some((at, face)) = fluid_target(host, level, pos, config.direction_override) else {
        return "empty".to_owned();
    };
    let contents = level
        .capability(&mut *host, &FLUIDS, at, Some(face))
        .and_then(|handler| tank_contents(&mut *host, &handler));
    match contents {
        Some((fluid, mb)) => format!("{at:?} {fluid} x{mb}"),
        None => format!("{at:?} empty"),
    }
}

/// The readout's item target: the handler's position and first non-empty
/// slot, `empty` when nothing stands behind the facing.
fn item_target_text(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    config: LeafConfig,
) -> String {
    let Some((at, face)) = item_target(host, level, pos, config.direction_override) else {
        return "empty".to_owned();
    };
    let contents = level
        .capability(&mut *host, &ITEMS, at, Some(face))
        .and_then(|handler| {
            (0..handler.size(&mut *host)).find_map(|slot| {
                let resource = handler.resource(&mut *host, slot)?;
                let amount = handler.amount(&mut *host, slot);
                (amount > 0).then(|| (resource.item().id(&*host), amount))
            })
        });
    match contents {
        Some((item, count)) => format!("{at:?} {item} x{count}"),
        None => format!("{at:?} empty"),
    }
}

/// A fluid handler's first tank as `(fluid id, mB)`, empty as `None`.
fn tank_contents(
    host: &mut dyn ServerHost,
    handler: &mod_api::Capability<dyn mod_api::ResourceHandler<FluidResource>>,
) -> Option<(String, u32)> {
    let amount = handler.amount(&mut *host, 0);
    if amount == 0 {
        return None;
    }
    let resource = handler.resource(&mut *host, 0)?;
    let fluid = match resource.fluid() {
        FluidIdentity::Resolved(key) => key.id(host),
        FluidIdentity::Unresolved(fluid) => fluid.id(host),
        _ => return None,
    };
    Some((fluid, amount))
}

/// `LogisticsFluidExtractorBehaviour.tickServer`: every 20 ticks, move up
/// to 5,000 mB from the tank beside this node into the tank beside the
/// round-robin inserter reachable through the wire graph — simulate
/// (here: the pure [`logistics::fluid_extraction`] on the read contents),
/// then fill and drain in one transaction.
pub fn fluid_extractor_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = level_in_place(host) else {
        return;
    };
    let pos = event.pos;
    let now = level.game_time(&*host).unwrap_or(0).max(0).unsigned_abs();
    if !logistics::extraction_due(now) {
        return;
    }
    // Wand-enabled/frequency state (upstream tickServer early-returns
    // when disabled; inserters on another frequency are other
    // sub-networks and never candidates).
    let own_config = leaf_config_of(&event.entity.nbt);
    if !own_config.enabled {
        return;
    }
    let Some((source_at, source_face)) =
        fluid_target(host, level, pos, own_config.direction_override)
    else {
        return;
    };
    let seed_wires = read_wires(&event.entity.nbt);
    let inserters: Vec<_> = reachable_nodes_seeded(&*host, level, pos, &seed_wires, FLUID_INSERTER)
        .into_iter()
        .filter(|at| own_config.interacts_with(node_config(&*host, level, *at)))
        .collect();
    if inserters.is_empty() {
        return;
    }
    let current = read_int(&event.entity.nbt, KEY_DISTRIBUTOR);
    let current = if current < 0 {
        None
    } else {
        usize::try_from(current).ok()
    };
    let Some(pick) = logistics::round_robin_next(current, inserters.len()) else {
        return;
    };
    let dest_at = inserters[pick];
    let dest_config = node_config(&*host, level, dest_at);
    let Some((dest_at, dest_face)) =
        fluid_target(host, level, dest_at, dest_config.direction_override)
    else {
        return;
    };
    let Some(source_handler) = level.capability(host, &FLUIDS, source_at, Some(source_face)) else {
        return;
    };
    let Some((source_fluid, source_mb)) = tank_contents(&mut *host, &source_handler) else {
        return;
    };
    let Some(dest_handler) = level.capability(host, &FLUIDS, dest_at, Some(dest_face)) else {
        return;
    };
    let dest_contents = tank_contents(&mut *host, &dest_handler);
    let capacity_mb = match host.fluid_key(&source_fluid) {
        Some(key) => {
            let resource = FluidResource::of(&FluidStack::new(key, 1));
            dest_handler.capacity(&mut *host, 0, &resource)
        }
        None => 0,
    };
    // Both ends' filters must pass the fluid (`LogisticsFluidExtractorBehaviour`).
    let own_filter = applied_filter_of(&event.entity.nbt);
    let dest_filter = node_filter(&*host, level, dest_at);
    if !own_filter.test_fluid(&source_fluid) || !dest_filter.test_fluid(&source_fluid) {
        return;
    }
    let moved = logistics::fluid_extraction(
        Some((source_fluid.as_str(), source_mb)),
        dest_contents.as_ref().map(|(fluid, _)| fluid.as_str()),
        dest_contents.as_ref().map_or(0, |(_, mb)| *mb),
        capacity_mb,
        true,
        true,
        true,
    );
    if moved == 0 {
        return;
    }
    write_int(
        &mut event.entity.nbt,
        KEY_DISTRIBUTOR,
        i32::try_from(pick).unwrap_or(i32::MAX),
    );
    let key = match host.fluid_key(&source_fluid) {
        Some(key) => key,
        None => return,
    };
    let resource = FluidResource::of(&FluidStack::new(key, 1));
    let done = host.transaction(|host, tx| {
        let dest = level
            .capability(host, &FLUIDS, dest_at, Some(dest_face))
            .ok_or(())?;
        if dest.insert(host, tx, 0, &resource, moved) < moved {
            return Err(());
        }
        let source = level
            .capability(host, &FLUIDS, source_at, Some(source_face))
            .ok_or(())?;
        if source.extract(host, tx, 0, &resource, moved) < moved {
            return Err(());
        }
        Ok::<(), ()>(())
    });
    let _ = done;
}

/// `LogisticsItemExtractorBehaviour.tickServer`: every 20 ticks, move up
/// to one 64 stack, taken from the first non-empty slot beside this node,
/// into the round-robin item inserter reachable through the wire graph.
pub fn item_extractor_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = level_in_place(host) else {
        return;
    };
    let pos = event.pos;
    let now = level.game_time(&*host).unwrap_or(0).max(0).unsigned_abs();
    if !logistics::extraction_due(now) {
        return;
    }
    let own_config = leaf_config_of(&event.entity.nbt);
    if !own_config.enabled {
        return;
    }
    let Some((source_at, source_face)) =
        item_target(host, level, pos, own_config.direction_override)
    else {
        return;
    };
    let seed_wires = read_wires(&event.entity.nbt);
    let inserters: Vec<_> = reachable_nodes_seeded(&*host, level, pos, &seed_wires, ITEM_INSERTER)
        .into_iter()
        .filter(|at| own_config.interacts_with(node_config(&*host, level, *at)))
        .collect();
    if inserters.is_empty() {
        return;
    }
    let current = read_int(&event.entity.nbt, KEY_DISTRIBUTOR);
    let current = if current < 0 {
        None
    } else {
        usize::try_from(current).ok()
    };
    let Some(pick) = logistics::round_robin_next(current, inserters.len()) else {
        return;
    };
    let dest_at = inserters[pick];
    let dest_config = node_config(&*host, level, dest_at);
    let Some((dest_at, dest_face)) =
        item_target(host, level, dest_at, dest_config.direction_override)
    else {
        return;
    };
    let Some(source_handler) = level.capability(host, &ITEMS, source_at, Some(source_face)) else {
        return;
    };
    // The first slot passing BOTH filters moves (`LogisticsItemExtractorBehaviour`).
    let own_filter = applied_filter_of(&event.entity.nbt);
    let dest_filter = node_filter(&*host, level, dest_at);
    let mut source_slot = None;
    let mut source_resource = None;
    for slot in 0..source_handler.size(&mut *host) {
        if source_handler.amount(&mut *host, slot) > 0
            && let Some(resource) = source_handler.resource(&mut *host, slot)
        {
            let stack = resource.as_stack();
            let facts = stack_facts(&*host, level, stack);
            let in_tag = |item: &str, tag: &str| in_item_tag(&*host, item, tag);
            if own_filter.test_item_facts(&facts, &in_tag)
                && dest_filter.test_item_facts(&facts, &in_tag)
            {
                source_slot = Some(slot);
                source_resource = Some(resource);
                break;
            }
        }
    }
    let (Some(slot), Some(resource)) = (source_slot, source_resource) else {
        return;
    };
    let held = source_handler.amount(&mut *host, slot);
    let Some(dest_handler) = level.capability(host, &ITEMS, dest_at, Some(dest_face)) else {
        return;
    };
    let mut dest_space = 0u32;
    for dest_slot in 0..dest_handler.size(&mut *host) {
        let capacity = dest_handler.capacity(&mut *host, dest_slot, &resource);
        let space = match dest_handler.resource(&mut *host, dest_slot) {
            None => capacity,
            Some(held_resource) if held_resource.matches(resource.as_stack()) => {
                capacity.saturating_sub(dest_handler.amount(&mut *host, dest_slot))
            }
            Some(_) => 0,
        };
        dest_space = dest_space.saturating_add(space);
    }
    let want = logistics::item_extraction(Some(("", held)), dest_space, true, true, true);
    if want == 0 {
        return;
    }
    write_int(
        &mut event.entity.nbt,
        KEY_DISTRIBUTOR,
        i32::try_from(pick).unwrap_or(i32::MAX),
    );
    let done = host.transaction(|host, tx| {
        let dest = level
            .capability(host, &ITEMS, dest_at, Some(dest_face))
            .ok_or(())?;
        let inserted = dest.insert_any(host, tx, &resource, want);
        if inserted == 0 {
            return Err(());
        }
        let source = level
            .capability(host, &ITEMS, source_at, Some(source_face))
            .ok_or(())?;
        if source.extract(host, tx, slot, &resource, inserted) < inserted {
            return Err(());
        }
        Ok::<(), ()>(())
    });
    let _ = done;
}

/// Whether the click holds the copper wire (the wire item's click stores
/// and joins endpoints, `WireItem.useOn`).
fn held_is_wire(host: &dyn Host, event: &UseItemOnEvent<'_>) -> bool {
    event
        .click
        .stack
        .is_some_and(|stack| stack.count() > 0 && stack.item().id(host) == COPPER_WIRE)
}

/// Spend or refund one copper wire in the clicking hand, in a transaction
/// with the wire change itself, as upstream spends/refunds the item
/// (creative players included here — a recorded deviation: the engine
/// gives this port no instabuild read, so the harness's creative wire is
/// spent like any other).
fn wire_hand(host: &mut dyn ServerHost, event: &UseItemOnEvent<'_>, spend: bool) -> bool {
    let Some(key) = item_key(&*host, COPPER_WIRE) else {
        return false;
    };
    let Some(stack) = ItemStack::new(key, 1) else {
        return false;
    };
    let resource = ItemResource::of(&stack);
    let hand = ItemPlace::PlayerHand {
        player: event.click.player,
        hand: event.click.hand,
    };
    let result = host.transaction(|host, tx| {
        let moved = if spend {
            hand.extract(host, tx, &resource, 1)
        } else {
            hand.insert(host, tx, &resource, 1)
        };
        if moved < 1 { Err(()) } else { Ok::<(), ()>(()) }
    });
    result.is_ok()
}

/// A logistics block clicked with the copper wire: the first click stores
/// the endpoint, the second joins (or, when the wire already exists,
/// removes) it — `WireItem.useOn`, with the endpoint kept in
/// [`PENDING_WIRE`] instead of on the item stack.
pub fn logistics_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    if held_is_wand(&*host, event) {
        return wand_apply(host, event);
    }
    if held_is_filter(&*host, event) {
        return filter_apply(host, event);
    }
    if !held_is_wire(&*host, event) {
        return None;
    }
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    let entity = host.block_entity(level, pos)?;
    if !is_logistics(&*host, entity) {
        return None;
    }
    let now = level.game_time(&*host).unwrap_or(0);
    {
        let mut last = LAST_WIRE_CLICK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if *last == Some((now, pos)) {
            return Some(InteractionResult::Success);
        }
        *last = Some((now, pos));
    }
    let pending = {
        let mut held = PENDING_WIRE
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let previous = *held;
        match previous {
            None => {
                *held = Some(pos);
                None
            }
            Some(at) if at == pos => Some(None),
            Some(at) => {
                *held = None;
                Some(Some(at))
            }
        }
    };
    match pending {
        None => {
            feedback(host, format!("wire endpoint stored at {pos:?}"));
            Some(InteractionResult::Success)
        }
        Some(None) => Some(InteractionResult::Success),
        Some(Some(other)) => {
            if !logistics::can_wire(other, pos) {
                feedback(
                    host,
                    format!(
                        "wire refused: {other:?} to {pos:?} is {}/{} blocks (manhattan)",
                        logistics::manhattan(other, pos),
                        logistics::WIRE_MAX_RANGE,
                    ),
                );
                return Some(InteractionResult::Success);
            }
            let exists = wire_neighbours(&*host, level, other).contains(&pos);
            if exists {
                set_wire(host, level, other, pos, false);
                set_wire(host, level, pos, other, false);
                if !wire_hand(host, event, false) {
                    feedback(host, "wire removed (the hand could not take the refund)");
                }
                feedback(host, format!("wire removed between {other:?} and {pos:?}"));
            } else {
                if !wire_hand(host, event, true) {
                    feedback(host, "wire refused: no copper wire to spend in the hand");
                    return Some(InteractionResult::Success);
                }
                set_wire(host, level, other, pos, true);
                set_wire(host, level, pos, other, true);
                feedback(host, format!("wire connected {other:?} and {pos:?}"));
            }
            Some(InteractionResult::Success)
        }
    }
}

/// A logistics block on an empty hand: its wire count and (for the leaf
/// nodes) the inserters or extractors its network reaches, as text —
/// upstream shows the same status as selection highlights.
pub fn logistics_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    if event.click.stack.is_some_and(|stack| stack.count() > 0) {
        return None;
    }
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    let entity = host.block_entity(level, pos)?;
    if !is_logistics(&*host, entity) {
        return None;
    }
    let data = entity.data(&*host).unwrap_or_default();
    let wires = read_wires(&data).len();
    // Sneak with an empty hand takes the applied filter back
    // (`FilterBehaviour.useItemOn`), ahead of the wire readout.
    let applied = applied_filter_of(&data);
    if !applied.is_empty() {
        let sneaking = host
            .player(event.click.player)
            .and_then(|player| player.is_secondary_use_active(&*host))
            .unwrap_or(false);
        if sneaking {
            set_node_filter(host, level, pos, &AppliedFilter::None);
            sync_has_filter(host, level, pos, &AppliedFilter::None);
            if let Some(stack) = build_filter_stack(&*host, &applied)
                && let Some(player) = host.player(event.click.player)
            {
                let _ = player.give_stack(host, stack);
            }
            feedback(host, format!("filter removed: {}", applied.summary()));
            return Some(InteractionResult::Success);
        }
    }
    let (fluid_in, item_in) = (
        reachable_nodes(&*host, level, pos, FLUID_INSERTER).len(),
        reachable_nodes(&*host, level, pos, ITEM_INSERTER).len(),
    );
    let (fluid_out, item_out) = (
        reachable_nodes(&*host, level, pos, FLUID_EXTRACTOR).len(),
        reachable_nodes(&*host, level, pos, ITEM_EXTRACTOR).len(),
    );
    feedback(
        host,
        format!(
            "Logistics node at {pos:?}: wires {wires}, fluid inserters {fluid_in}, item inserters {item_in}, fluid extractors {fluid_out}, item extractors {item_out}"
        ),
    );
    Some(InteractionResult::Success)
}

// ---------------------------------------------------------------------------
// Mercurial filters (0.2.17)
// ---------------------------------------------------------------------------

/// The filter configuration key inside `minecraft:custom_data` on a list
/// filter stack (upstream's typed components: `filter_items`,
/// `filter_is_deny_list`, `filter_respects_data_components`).
const FILTER_STACK_KEY: &str = "theurgy_filter";

/// Whether `id` is a logistics leaf an applied filter can live on (the
/// connector node is a graph hop with no filter upstream).
fn is_leaf_node(id: &str) -> bool {
    id == ITEM_EXTRACTOR || id == ITEM_INSERTER || id == FLUID_EXTRACTOR || id == FLUID_INSERTER
}

/// A saved attribute test's kind int and configured value (kind 0 is InTag
/// and also the absent-key default, so pre-0.2.29 saves read unchanged).
fn filter_test_fields(test: &AttributeTest) -> (i32, &str) {
    match &test.kind {
        AttributeKind::InTag(value) => (0, value),
        AttributeKind::Standard(trait_) => (1, trait_.as_str()),
        AttributeKind::Enchant(value) => (2, value),
        AttributeKind::Name(value) => (3, value),
        AttributeKind::AddedBy(value) => (4, value),
    }
}

/// The test for a saved kind int and value; a standard-trait word this port
/// does not ship reads back as the InTag form (the pre-0.2.29 shape).
fn test_from_fields(kind: i32, value: String, inverted: bool) -> AttributeTest {
    let kind = match kind {
        1 => match filters::StandardTrait::parse(&value) {
            Some(trait_) => AttributeKind::Standard(trait_),
            None => AttributeKind::InTag(value),
        },
        2 => AttributeKind::Enchant(value),
        3 => AttributeKind::Name(value),
        4 => AttributeKind::AddedBy(value),
        _ => AttributeKind::InTag(value),
    };
    AttributeTest { kind, inverted }
}

/// The filter applied to a node, from its saved compound.
fn applied_filter_of(data: &Compound) -> AppliedFilter {
    match read_int(data, KEY_FILTER_KIND) {
        1 => {
            let count = read_int(data, KEY_FILTER_COUNT).max(0) as usize;
            let entries = (0..count)
                .map(|index| FilterEntry {
                    item: read_str(data, &format!("filter{index}Item")),
                    data: read_str(data, &format!("filter{index}Data")),
                })
                .collect();
            AppliedFilter::List {
                entries,
                deny: read_int(data, KEY_FILTER_DENY) != 0,
                respect: read_int(data, KEY_FILTER_RESPECT) != 0,
            }
        }
        2 => {
            let count = read_int(data, KEY_FILTER_ATTR_COUNT).max(0) as usize;
            let tests = (0..count)
                .map(|index| {
                    test_from_fields(
                        read_int(data, &format!("filterAttr{index}Kind")),
                        read_str(data, &format!("filterAttr{index}Tag")),
                        read_int(data, &format!("filterAttr{index}Inv")) != 0,
                    )
                })
                .collect();
            AppliedFilter::Attribute {
                tests,
                mode: AttributeMode::from_int(read_int(data, KEY_FILTER_ATTR_MODE)),
            }
        }
        _ => AppliedFilter::None,
    }
}

/// Write `filter` into a saved-compound shape (stale entry keys past the
/// count are ignored by [`applied_filter_of`]).
fn write_applied_filter(data: &mut Compound, filter: &AppliedFilter) {
    match filter {
        AppliedFilter::None => {
            write_int(data, KEY_FILTER_KIND, 0);
            write_int(data, KEY_FILTER_COUNT, 0);
        }
        AppliedFilter::Attribute { tests, mode } => {
            write_int(data, KEY_FILTER_KIND, 2);
            write_int(data, KEY_FILTER_COUNT, 0);
            write_int(data, KEY_FILTER_ATTR_MODE, mode.to_int());
            write_int(
                data,
                KEY_FILTER_ATTR_COUNT,
                i32::try_from(tests.len()).unwrap_or(i32::MAX),
            );
            for (index, test) in tests.iter().enumerate() {
                let (kind, value) = filter_test_fields(test);
                write_int(data, &format!("filterAttr{index}Kind"), kind);
                write_str(data, &format!("filterAttr{index}Tag"), value);
                write_int(
                    data,
                    &format!("filterAttr{index}Inv"),
                    i32::from(test.inverted),
                );
            }
        }
        AppliedFilter::List {
            entries,
            deny,
            respect,
        } => {
            write_int(data, KEY_FILTER_KIND, 1);
            write_int(data, KEY_FILTER_DENY, i32::from(*deny));
            write_int(data, KEY_FILTER_RESPECT, i32::from(*respect));
            write_int(
                data,
                KEY_FILTER_COUNT,
                i32::try_from(entries.len()).unwrap_or(i32::MAX),
            );
            for (index, entry) in entries.iter().enumerate() {
                write_str(data, &format!("filter{index}Item"), &entry.item);
                write_str(data, &format!("filter{index}Data"), &entry.data);
            }
        }
    }
}

/// A leaf node's wand-configurable state from its saved compound
/// (upstream defaults: frequency 0, enabled true, no direction
/// override; an absent enabled key reads true so pre-wand saves stay
/// enabled).
fn leaf_config_of(data: &Compound) -> LeafConfig {
    let enabled = match data.get(&KEY_NODE_ENABLED.into()) {
        Some(Tag::Int(value)) => *value != 0,
        Some(Tag::Byte(value)) => *value != 0,
        _ => true,
    };
    // An absent key is no override: `read_int` would answer 0, which is
    // DOWN, so a fresh leaf used to read `dir down` (hosted e2e, run
    // 49564103436). -1 is the written form of none.
    let dir = match data.get(&KEY_NODE_DIR.into()) {
        Some(Tag::Int(value)) => Some(*value),
        Some(Tag::Byte(value)) => Some(i32::from(*value)),
        _ => None,
    };
    LeafConfig {
        frequency: read_int(data, KEY_NODE_FREQ),
        enabled,
        direction_override: dir.filter(|value| *value >= 0),
    }
}

/// Write `config` into a saved-compound shape.
fn write_leaf_config(data: &mut Compound, config: &LeafConfig) {
    write_int(data, KEY_NODE_FREQ, config.frequency);
    write_int(data, KEY_NODE_ENABLED, i32::from(config.enabled));
    write_int(data, KEY_NODE_DIR, config.direction_override.unwrap_or(-1));
}

/// The wand-configurable state of the node at `pos`, freshly read.
fn node_config(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> LeafConfig {
    host.block_entity(level, pos)
        .and_then(|entity| entity.data(host))
        .map(|data| leaf_config_of(&data))
        .unwrap_or_default()
}

/// Store `config` on the node at `pos` (the `set_node_filter` merge).
fn set_node_config(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3], config: &LeafConfig) {
    let Some(entity) = host.block_entity(level, at) else {
        return;
    };
    let mut patch = Compound::new();
    write_leaf_config(&mut patch, config);
    let _ = entity.merge_data(host, patch);
}

/// The filter on the node at `pos`, freshly read.
fn node_filter(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> AppliedFilter {
    host.block_entity(level, pos)
        .and_then(|entity| entity.data(host))
        .map(|data| applied_filter_of(&data))
        .unwrap_or_default()
}

/// Store `filter` on the node at `pos` (the `set_wire` merge pattern).
fn set_node_filter(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: [i32; 3],
    filter: &AppliedFilter,
) {
    let Some(entity) = host.block_entity(level, at) else {
        return;
    };
    let mut patch = Compound::new();
    write_applied_filter(&mut patch, filter);
    let _ = entity.merge_data(host, patch);
}

/// Write the node's `has_filter` block state to match the filter it carries
/// (`LogisticsItemConnectorBlockEntity.updateBlockStateToMatchFilter`): the
/// property is the filter's emptiness inverted, written only on a change
/// (each write is a block update; `set_block_property` keeps the block
/// entity, as the `lit` write).
fn sync_has_filter(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    filter: &AppliedFilter,
) {
    let carries = logistics::carries_filter(filter);
    let current = level.block_property(&*host, pos, "has_filter").as_deref() == Some("true");
    if let Some(want) = logistics::has_filter_update(current, carries) {
        let _ = host.set_block_property(pos, "has_filter", if want { "true" } else { "false" });
    }
}

/// A stack's data fingerprint for respect-data matching: its
/// `custom_data` compound as text (empty for a plain stack).
fn stack_data_text(stack: &ItemStack) -> String {
    format!("{:?}", rod_custom_data_of(stack))
}

/// The facts one stack offers the attribute tests: every stack-only read the
/// pin has, filled from the game (the pure rules combine them in `filters`).
fn stack_facts(host: &dyn ServerHost, level: LevelRef, stack: &ItemStack) -> filters::StackFacts {
    let as_host: &dyn Host = host;
    let key = stack.item();
    filters::StackFacts {
        item: key.id(as_host),
        data: stack_data_text(stack),
        damage: stack.damage(),
        damaged: stack.is_damaged(),
        max_damage: host.max_damage(key).unwrap_or(0),
        enchantments: stack_enchantments(stack),
        name: stack_item_name(as_host, stack),
        renamed: stack_has_custom_name(stack),
        burn_time: host.item_burn_time(key).unwrap_or(0),
        smeltable: has_recipe_for(as_host, level, stack, "minecraft:smelting"),
        smokable: has_recipe_for(as_host, level, stack, "minecraft:smoking"),
        blastable: has_recipe_for(as_host, level, stack, "minecraft:blasting"),
        max_stack_size: host.max_stack_size(key).unwrap_or(0),
        equippable: ItemResource::of(stack).equippable_slot(as_host).is_some(),
        compostable: host.item_compost_chance(key).is_some(),
        placeable: host.item_block(key).is_some(),
        consumable: item_has_component(as_host, stack, "minecraft:food"),
    }
}

/// Whether the level's recipe matcher takes `stack` for `kind`
/// (`LevelRef::recipe_for`, upstream's `getRecipeFor(type, input, level)`):
/// an unknown type, a refusal or no match reads false, as upstream's
/// `isPresent()` does.
fn has_recipe_for(host: &dyn Host, level: LevelRef, stack: &ItemStack, kind: &str) -> bool {
    let Ok(kind) = Identifier::parse(kind) else {
        return false;
    };
    matches!(
        level.recipe_for(host, &kind, &mod_api::RecipeInput::Single(stack.clone())),
        Ok(Some(_))
    )
}

/// The effective `minecraft:item_name` of a stack, as plain characters:
/// the stack's own override when present, else the item prototype's default.
/// Upstream's `ItemNameAttribute.extractCustomName` reads exactly this
/// component (not `minecraft:custom_name`), so the port keeps its semantics.
fn stack_item_name(host: &dyn Host, stack: &ItemStack) -> String {
    let own = stack.components().and_then(|components| {
        components
            .as_nbt()
            .get(&"minecraft:item_name".into())
            .cloned()
    });
    let tag = own.or_else(|| host.item_default_component(stack.item(), "minecraft:item_name"));
    match tag.and_then(|tag| host.text_from_nbt(&tag).ok().flatten()) {
        Some(text) => text.plain(),
        None => String::new(),
    }
}

/// Whether the stack carries its own `minecraft:custom_name` (upstream
/// `RENAMED`'s `stack.has(DataComponents.CUSTOM_NAME)`).
fn stack_has_custom_name(stack: &ItemStack) -> bool {
    let components = stack.components();
    let key = "minecraft:custom_name";
    components.is_some_and(|components| components.as_nbt().get(&key.into()).is_some())
}

/// The enchantments a stack carries, from its stored
/// `minecraft:enchantments` component (`{"levels": {id: level}}` at this
/// version; the flat map is accepted too): (id, level) with positive levels.
fn stack_enchantments(stack: &ItemStack) -> Vec<(String, u32)> {
    let Some(patch) = stack.components() else {
        return Vec::new();
    };
    let Some(Tag::Compound(outer)) = patch.as_nbt().get(&"minecraft:enchantments".into()) else {
        return Vec::new();
    };
    let levels = match outer.get(&"levels".into()) {
        Some(Tag::Compound(levels)) => levels,
        _ => outer,
    };
    levels
        .iter()
        .filter_map(|(id, level)| {
            let level = match level {
                Tag::Int(value) => u32::try_from(*value).ok()?,
                Tag::Byte(value) => u32::try_from(*value).ok()?,
                Tag::Short(value) => u32::try_from(*value).ok()?,
                _ => return None,
            };
            (level > 0).then(|| (id.to_string_lossy(), level))
        })
        .collect()
}

/// Whether the stack effectively carries component `id`: its own patch
/// entry, else the item's prototype default (a patch removal hides it).
fn item_has_component(host: &dyn Host, stack: &ItemStack, id: &str) -> bool {
    if let Some(patch) = stack.components().map(|components| components.as_nbt()) {
        let has = |wanted: &str| patch.iter().any(|(key, _)| key.to_string_lossy() == wanted);
        if has(&format!("!{id}")) {
            return false;
        }
        if has(id) {
            return true;
        }
    }
    host.item_default_component(stack.item(), id).is_some()
}

/// The list configuration carried by a list filter stack.
fn list_filter_of_stack(host: &dyn Host, stack: &ItemStack) -> Option<AppliedFilter> {
    if stack.item().id(host) != filters::LIST_FILTER {
        return None;
    }
    let outer = rod_custom_data_of(stack);
    let inner = match outer.get(&FILTER_STACK_KEY.into()) {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::new(),
    };
    let flag = |key: &str| matches!(inner.get(&key.into()), Some(Tag::Int(value)) if *value != 0);
    let entries = match inner.get(&"entries".into()) {
        Some(Tag::List(items)) => items
            .iter()
            .filter_map(|item| match item {
                Tag::Compound(entry) => Some(FilterEntry {
                    item: rod_data_string(entry, "item").unwrap_or_default(),
                    data: rod_data_string(entry, "data").unwrap_or_default(),
                }),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    Some(AppliedFilter::List {
        entries,
        deny: flag("deny"),
        respect: flag("respect"),
    })
}

/// The attribute configuration carried by an attribute filter stack
/// (`FILTER_ATTRIBUTES` + `FILTER_MODE` upstream; unconfigured stacks
/// read as the empty test list).
fn attribute_filter_of_stack(host: &dyn Host, stack: &ItemStack) -> Option<AppliedFilter> {
    if stack.item().id(host) != filters::ATTRIBUTE_FILTER {
        return None;
    }
    let outer = rod_custom_data_of(stack);
    let inner = match outer.get(&FILTER_STACK_KEY.into()) {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::new(),
    };
    let mode = match inner.get(&"attr_mode".into()) {
        Some(Tag::Int(value)) => AttributeMode::from_int(*value),
        _ => AttributeMode::AcceptOr,
    };
    let tests = match inner.get(&"attr_tests".into()) {
        Some(Tag::List(items)) => items
            .iter()
            .filter_map(|item| match item {
                Tag::Compound(test) => {
                    let kind = match test.get(&"kind".into()) {
                        Some(Tag::Int(value)) => *value,
                        _ => 0,
                    };
                    let value =
                        rod_data_string(test, "value").or_else(|| rod_data_string(test, "tag"))?;
                    let inverted =
                        matches!(test.get(&"inverted".into()), Some(Tag::Int(v)) if *v != 0);
                    Some(test_from_fields(kind, value, inverted))
                }
                _ => None,
            })
            .filter(|test| !filter_test_fields(test).1.is_empty())
            .collect(),
        _ => Vec::new(),
    };
    Some(AppliedFilter::Attribute { tests, mode })
}

/// The filter a held stack represents, by its item id.
fn filter_of_held(host: &dyn Host, stack: &ItemStack) -> Option<AppliedFilter> {
    let id = stack.item().id(host);
    if id == filters::ATTRIBUTE_FILTER {
        attribute_filter_of_stack(host, stack)
    } else {
        list_filter_of_stack(host, stack)
    }
}

/// The `theurgy_filter` custom-data compound for a held filter stack.
fn filter_inner_compound(filter: &AppliedFilter) -> Compound {
    let mut inner = Compound::new();
    if let AppliedFilter::Attribute { tests, mode } = filter {
        inner.insert("attr_mode".into(), Tag::Int(mode.to_int()));
        inner.insert(
            "attr_tests".into(),
            Tag::List(
                tests
                    .iter()
                    .map(|test| {
                        let (kind, value) = filter_test_fields(test);
                        let mut compound = Compound::new();
                        compound.insert("kind".into(), Tag::Int(kind));
                        compound.insert("value".into(), Tag::String(value.into()));
                        if let AttributeKind::InTag(tag) = &test.kind {
                            // The pre-0.2.29 key, kept so an older reader still
                            // sees its InTag tests.
                            compound.insert("tag".into(), Tag::String(tag.as_str().into()));
                        }
                        compound.insert("inverted".into(), Tag::Int(i32::from(test.inverted)));
                        Tag::Compound(compound)
                    })
                    .collect(),
            ),
        );
    }
    if let AppliedFilter::List {
        entries,
        deny,
        respect,
    } = filter
    {
        inner.insert("deny".into(), Tag::Int(i32::from(*deny)));
        inner.insert("respect".into(), Tag::Int(i32::from(*respect)));
        inner.insert(
            "entries".into(),
            Tag::List(
                entries
                    .iter()
                    .map(|entry| {
                        let mut compound = Compound::new();
                        compound.insert("item".into(), Tag::String(entry.item.as_str().into()));
                        compound.insert("data".into(), Tag::String(entry.data.as_str().into()));
                        Tag::Compound(compound)
                    })
                    .collect(),
            ),
        );
    }
    inner
}

/// Replace a list filter stack's configuration under its own key, keeping
/// every other component (the `write_rod_data` pattern).
fn write_filter_to_stack(stack: &mut ItemStack, filter: &AppliedFilter) {
    let mut outer = rod_custom_data_of(stack);
    outer.insert(
        FILTER_STACK_KEY.into(),
        Tag::Compound(filter_inner_compound(filter)),
    );
    let mut patch = Compound::new();
    patch.insert(ROD_CUSTOM_DATA.into(), Tag::Compound(outer));
    let _ = stack.apply_components(&patch);
}

/// A fresh filter item stack carrying `filter` (the removal give-back).
fn build_filter_stack(host: &dyn Host, filter: &AppliedFilter) -> Option<ItemStack> {
    let id = match filter {
        AppliedFilter::None => return None,
        AppliedFilter::List { .. } => filters::LIST_FILTER,
        AppliedFilter::Attribute { .. } => filters::ATTRIBUTE_FILTER,
    };
    let key = item_key(host, id)?;
    let mut stack = ItemStack::new(key, 1)?;
    if !matches!(filter, AppliedFilter::None) {
        write_filter_to_stack(&mut stack, filter);
    }
    Some(stack)
}

/// The wand state key inside `minecraft:custom_data` on a wand stack
/// (upstream's `MERCURIAL_WAND_ITEM_MODE` + `SELECTED_FREQUENCY`
/// components).
const WAND_STACK_KEY: &str = "theurgy_wand";

/// The wand state carried by a wand stack.
fn wand_of_stack(host: &dyn Host, stack: &ItemStack) -> Option<WandState> {
    if stack.item().id(host) != wand::MERCURIAL_WAND {
        return None;
    }
    let outer = rod_custom_data_of(stack);
    let inner = match outer.get(&WAND_STACK_KEY.into()) {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::new(),
    };
    let int_of = |key: &str| match inner.get(&key.into()) {
        Some(Tag::Int(value)) => *value,
        _ => 0,
    };
    Some(WandState {
        mode: WandMode::from_int(int_of("mode")),
        selected_frequency: int_of("selected_frequency"),
    })
}

/// Replace a wand stack's state under its own key (`write_filter_to_stack`).
fn write_wand_to_stack(stack: &mut ItemStack, state: &WandState) {
    let mut inner = Compound::new();
    inner.insert("mode".into(), Tag::Int(state.mode.to_int()));
    inner.insert(
        "selected_frequency".into(),
        Tag::Int(state.selected_frequency),
    );
    let mut outer = rod_custom_data_of(stack);
    outer.insert(WAND_STACK_KEY.into(), Tag::Compound(inner));
    let mut patch = Compound::new();
    patch.insert(ROD_CUSTOM_DATA.into(), Tag::Compound(outer));
    let _ = stack.apply_components(&patch);
}

/// Whether the click holds the mercurial wand.
fn held_is_wand(host: &dyn Host, event: &UseItemOnEvent<'_>) -> bool {
    event
        .click
        .stack
        .is_some_and(|stack| stack.count() > 0 && stack.item().id(host) == wand::MERCURIAL_WAND)
}

/// A leaf clicked with the wand in hand: the active mode acts
/// (`MercurialWandItemMode.onItemUseFirst` upstream — select-frequency
/// increments the stack itself; the other three configure the clicked
/// leaf and swallow the click). Connector hops are not leaves.
fn wand_apply(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    let entity = host.block_entity(level, pos)?;
    let kind = entity.kind(&*host)?;
    if !is_leaf_node(&kind.id(&*host)) {
        return None;
    }
    let held = event.click.stack?;
    let mut state = wand_of_stack(&*host, held)?;
    match state.mode {
        WandMode::SelectFrequency => {
            state.select_frequency(1);
            let mut next = held.clone();
            write_wand_to_stack(&mut next, &state);
            if let Some(player) = host.player(event.click.player) {
                let _ = write_held(host, player, event.click.hand, &next);
            }
            feedback(
                host,
                format!("wand selected frequency: {}", state.selected_frequency),
            );
        }
        WandMode::SetFrequency => {
            let mut config = node_config(&*host, level, pos);
            config.set_frequency(state.selected_frequency);
            set_node_config(host, level, pos, &config);
            feedback(host, format!("frequency set: {}", config.frequency));
        }
        WandMode::SwitchEnabled => {
            let mut config = node_config(&*host, level, pos);
            config.toggle_enabled();
            set_node_config(host, level, pos, &config);
            feedback(host, format!("logistics enabled: {}", config.enabled));
        }
        WandMode::CycleDirection => {
            let mut config = node_config(&*host, level, pos);
            let facing = node_facing(&*host, level, pos);
            config.cycle_direction(facing.data());
            set_node_config(host, level, pos, &config);
            let dir = config
                .direction_override
                .map_or("none", wand::direction_name);
            feedback(host, format!("target direction: {dir}"));
        }
    }
    Some(InteractionResult::Success)
}

/// `/theurgy wand ...`: configure the held wand by command — the
/// scroll mode-switch upstream (`ModeItem.onScroll`) has no
/// harness-readable port surface, so mode/frequency ride commands
/// (the filter GUI deviation pattern). Replies are exact.
fn wand_command_line(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    sub: &str,
    event: &RunModCommandEvent<'_>,
) -> String {
    let Some((_, held)) = held_main_stack(&*host, player) else {
        return "no wand held (hold the mercurial wand in the main hand)".to_owned();
    };
    let Some(mut state) = wand_of_stack(&*host, &held) else {
        return "no wand held (hold the mercurial wand in the main hand)".to_owned();
    };
    let store = |host: &mut dyn ServerHost, state: &WandState| {
        let mut next = held.clone();
        write_wand_to_stack(&mut next, state);
        write_held(host, player, Hand::Main, &next)
    };
    match sub {
        "show" | "" => format!("held wand: {}", state.summary()),
        "mode" => {
            let Some(CommandArgumentValue::String(name)) = event.command.argument("mode").cloned()
            else {
                return "usage: /theurgy wand mode <mode:word>".to_owned();
            };
            let mode = match name.as_str() {
                "cycle_direction" => WandMode::CycleDirection,
                "switch_logistics_enabled" => WandMode::SwitchEnabled,
                "select_frequency" => WandMode::SelectFrequency,
                "set_selected_frequency" => WandMode::SetFrequency,
                _ => {
                    return "usage: /theurgy wand mode cycle_direction|switch_logistics_enabled|select_frequency|set_selected_frequency"
                        .to_owned();
                }
            };
            state.mode = mode;
            let _ = store(host, &state);
            format!(
                "wand mode: {}; held wand: {}",
                mode.as_str(),
                state.summary()
            )
        }
        "freq" => {
            let Some(CommandArgumentValue::Integer(freq)) = event.command.argument("freq").cloned()
            else {
                return "usage: /theurgy wand freq <freq:integer>".to_owned();
            };
            state.selected_frequency = freq;
            let _ = store(host, &state);
            format!(
                "wand selected frequency: {}; held wand: {}",
                state.selected_frequency,
                state.summary()
            )
        }
        "freqadd" | "freqsub" => {
            state.select_frequency(if sub == "freqadd" { 1 } else { -1 });
            let _ = store(host, &state);
            format!(
                "wand selected frequency: {}; held wand: {}",
                state.selected_frequency,
                state.summary()
            )
        }
        _ => "usage: /theurgy wand show|mode|freq|freqadd|freqsub ...".to_owned(),
    }
}

/// Whether the click holds a filter item.
fn held_is_filter(host: &dyn Host, event: &UseItemOnEvent<'_>) -> bool {
    event.click.stack.is_some_and(|stack| {
        stack.count() > 0
            && (stack.item().id(host) == filters::LIST_FILTER
                || stack.item().id(host) == filters::ATTRIBUTE_FILTER)
    })
}

/// A leaf clicked with a filter in hand (`FilterBehaviour.useItemOn`): an
/// empty node takes a non-empty filter (consuming one), an unconfigured
/// list filter is refused without consuming, and a node already filtered
/// passes the click through.
fn filter_apply(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    let entity = host.block_entity(level, pos)?;
    let kind = entity.kind(&*host)?;
    if !is_leaf_node(&kind.id(&*host)) {
        return None;
    }
    let held = event.click.stack?;
    let applied = filter_of_held(&*host, held)?;
    let current = applied_filter_of(&entity.data(&*host).unwrap_or_default());
    if !current.is_empty() {
        return None;
    }
    if matches!(applied, AppliedFilter::List { .. }) && applied.is_empty() {
        feedback(
            host,
            "filter refused: the list filter in hand has no entries".to_string(),
        );
        return Some(InteractionResult::Success);
    }
    let mut one = held.clone();
    let _ = one.set_count(1);
    let resource = ItemResource::of(&one);
    let hand = ItemPlace::PlayerHand {
        player: event.click.player,
        hand: event.click.hand,
    };
    let consumed = host.transaction(|host, tx| {
        if hand.extract(host, tx, &resource, 1) < 1 {
            Err(())
        } else {
            Ok::<(), ()>(())
        }
    });
    if consumed.is_err() {
        feedback(
            host,
            "filter refused: no filter to spend in the hand".to_string(),
        );
        return Some(InteractionResult::Success);
    }
    set_node_filter(host, level, pos, &applied);
    sync_has_filter(host, level, pos, &applied);
    feedback(host, format!("filter applied: {}", applied.summary()));
    Some(InteractionResult::Success)
}

/// The stack in the player's main hand, with its inventory slot.
fn held_main_stack(host: &dyn Host, player: PlayerRef) -> Option<(u32, ItemStack)> {
    let selected = player.selected_slot(host)?;
    let slots = player.inventory_slots(host)?;
    slots
        .iter()
        .find(|(slot, _)| usize::try_from(*slot).ok() == Some(selected))
        .map(|(slot, stack)| (*slot, stack.clone()))
}

// ---------------------------------------------------------------------------
// The attribute filter's menu (0.2.32)
// ---------------------------------------------------------------------------

/// The per-kind state one open filter menu carries.
#[derive(Clone)]
enum FilterMenuKind {
    /// The attribute filter's menu: the derived-attribute row the Add
    /// buttons act on.
    Attribute { selected: usize },
    /// The list filter's menu: the 18 ghost entries and the two option flags
    /// (`ListFilterMenu.respectDataComponents` / `.isDenyList`). Boxed: 18
    /// entry slots would otherwise make this variant dwarf the attribute one
    /// (clippy `large_enum_variant`).
    List {
        ghost: Box<[Option<FilterEntry>; filters::MAX_ENTRIES]>,
        deny: bool,
        respect: bool,
    },
}

/// One open filter menu: whose it is, its window id, which hand opened it and
/// its per-kind state.
struct FilterMenu {
    uuid: u128,
    window: i32,
    hand: Hand,
    kind: FilterMenuKind,
}

/// The open filter menus. The pin's server menus move nothing on a click, so
/// the menu's whole state (ghost slots, rows) is the container's, rebuilt by
/// [`filter_menu_slots`] and written with `menu_set_items`; this registry only
/// remembers which window is a filter menu.
static FILTER_MENUS: Mutex<Vec<FilterMenu>> = Mutex::new(Vec::new());

/// The last block click, (player, game tick). A programmatic click delivers the
/// block press and an item release in one tick, so the release must not open
/// the filter menu ([`filters::use_item_opens_menu`]).
static LAST_BLOCK_USE: Mutex<Option<(u128, i64)>> = Mutex::new(None);

/// Record a block click for the filter menu's same-tick guard.
pub fn note_block_use(host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnBlockEvent<'_>) {
    let tick = host
        .level(event.click.dimension.key().id())
        .and_then(|level| level.game_time(&*host))
        .unwrap_or_default();
    if let Ok(mut last) = LAST_BLOCK_USE.lock() {
        *last = Some((event.click.player, tick));
    }
}

/// The item of a menu control, or `None` when the game does not know it.
fn menu_stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    let key = item_key(host, id)?;
    ItemStack::new(key, count)
}

/// The display stack of the selected-attributes slot: the filter item, its
/// count the number of configured tests (one when none, so the slot shows).
fn filter_display_stack(host: &dyn Host, tests: usize) -> Option<ItemStack> {
    let mut stack = menu_stack(host, filters::ATTRIBUTE_FILTER, 1)?;
    stack
        .set_count(u32::try_from(tests).unwrap_or(1).max(1))
        .ok()?;
    Some(stack)
}

/// The item tags of `stack`, named and sorted (`ItemStack.getTags()`).
fn stack_tags(host: &dyn Host, stack: &ItemStack) -> Vec<String> {
    let tags = host.tags();
    let mut names: Vec<String> = tags
        .item_tags(stack.item())
        .unwrap_or_default()
        .iter()
        .filter_map(|key| tags.name(*key))
        .map(|id| id.to_string())
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Every slot of the filter menu: the reference ghost slot, the selected
/// display, the derived-attribute rows (the reference item, its count the row
/// number so a row is identifiable), the three edit buttons and the three mode
/// buttons (the active mode's count two - upstream's indicator - the others
/// one).
fn filter_menu_slots(
    host: &dyn Host,
    reference: Option<&ItemStack>,
    tests: usize,
    derived: &[AttributeTest],
    mode: AttributeMode,
) -> Vec<Option<ItemStack>> {
    let mut slots: Vec<Option<ItemStack>> = vec![None; filters::MENU_SLOTS];
    slots[filters::MENU_REFERENCE_SLOT] = reference.cloned();
    slots[filters::MENU_SELECTED_SLOT] = filter_display_stack(host, tests);
    for (row, _) in derived
        .iter()
        .take(filters::MENU_ATTRIBUTE_ROWS)
        .enumerate()
    {
        let Some(mut stack) = reference.cloned() else {
            break;
        };
        // The row number as the count names the row.
        if stack.set_count(u32::try_from(row + 1).unwrap_or(1)).is_ok() {
            slots[filters::MENU_ATTRIBUTE_FIRST + row] = Some(stack);
        }
    }
    slots[filters::MENU_ADD_SLOT] = menu_stack(host, "minecraft:emerald", 1);
    slots[filters::MENU_ADD_INVERTED_SLOT] = menu_stack(host, "minecraft:redstone", 1);
    slots[filters::MENU_CLEAR_SLOT] = menu_stack(host, "minecraft:barrier", 1);
    let counts = filters::mode_button_counts(mode);
    for (index, button) in filters::MENU_MODE_SLOTS.into_iter().enumerate() {
        let Some(button_mode) = filters::mode_click(button) else {
            continue;
        };
        slots[button] = menu_stack(host, mode_button_item(button_mode), counts[index]);
    }
    slots
}

/// The item a mode button shows: green for accept-or, yellow for accept-and,
/// red for deny-list (upstream draws three icon buttons; the pin has no mod
/// screen, so the menu maps them to chest slots).
fn mode_button_item(mode: AttributeMode) -> &'static str {
    match mode {
        AttributeMode::AcceptOr => "minecraft:lime_dye",
        AttributeMode::AcceptAnd => "minecraft:yellow_dye",
        AttributeMode::DenyList => "minecraft:red_dye",
    }
}

/// A stack's menu facts: the item id and count ([`filters::MenuStack`]).
fn menu_stack_of(host: &dyn Host, stack: &ItemStack) -> filters::MenuStack {
    filters::MenuStack {
        item: stack.item().id(host),
        count: stack.count(),
    }
}

/// The filter menu's open: a filter's main-hand right click (upstream
/// `FilterItem.use` opens `AttributeFilterMenu` or `ListFilterMenu`; sneak
/// passes). The pin's item-keyed menu form is the server chest menu
/// `open_menu`, shown by a stock client as a chest.
pub fn filter_use_item(
    host: &mut dyn ServerHost,
    event: &mut UseItemEvent<'_>,
) -> Option<InteractionResult> {
    if event.hand != Hand::Main {
        return None;
    }
    let id = event.stack.item().id(&*host);
    if id != filters::ATTRIBUTE_FILTER && id != filters::LIST_FILTER {
        return None;
    }
    // A ctl click delivers the block press and an item release in one tick:
    // do not open the menu for the release of a click that hit a block.
    let tick = host
        .level(host.dimension())
        .and_then(|level| level.game_time(&*host))
        .unwrap_or_default();
    let last = LAST_BLOCK_USE.lock().ok().and_then(|last| *last);
    if !filters::use_item_opens_menu(last, event.player, tick) {
        return None;
    }
    if id == filters::LIST_FILTER {
        return open_list_filter_menu(host, event);
    }
    open_attribute_filter_menu(host, event)
}

/// The attribute filter's menu: two ghost slots, the derived-attribute rows
/// and the Add / Add-inverted / Clear / mode buttons.
fn open_attribute_filter_menu(
    host: &mut dyn ServerHost,
    event: &mut UseItemEvent<'_>,
) -> Option<InteractionResult> {
    let filter = attribute_filter_of_stack(&*host, event.stack)?;
    let (tests, mode) = match &filter {
        AppliedFilter::Attribute { tests, mode } => (tests.len(), *mode),
        _ => (0, AttributeMode::AcceptOr),
    };
    let slots = filter_menu_slots(&*host, None, tests, &[], mode);
    match host.open_menu(
        event.player,
        filters::MENU_ROWS,
        Text::literal("Attribute Filter"),
        slots,
        MenuReplace::CloseFirst,
    ) {
        Ok(Some(window)) => {
            if let Ok(mut menus) = FILTER_MENUS.lock() {
                menus.retain(|menu| !(menu.uuid == event.player && menu.window == window));
                menus.push(FilterMenu {
                    uuid: event.player,
                    window,
                    hand: event.hand,
                    kind: FilterMenuKind::Attribute { selected: 0 },
                });
            }
            Some(InteractionResult::Success)
        }
        _ => None,
    }
}

/// The list filter's menu (`ListFilterMenu`): the 18-slot ghost inventory read
/// from the held filter and the four option buttons.
fn open_list_filter_menu(
    host: &mut dyn ServerHost,
    event: &mut UseItemEvent<'_>,
) -> Option<InteractionResult> {
    let Some(AppliedFilter::List {
        entries,
        deny,
        respect,
    }) = list_filter_of_stack(&*host, event.stack)
    else {
        return None;
    };
    let mut ghost: [Option<FilterEntry>; filters::MAX_ENTRIES] = std::array::from_fn(|_| None);
    for (index, entry) in entries.into_iter().take(filters::MAX_ENTRIES).enumerate() {
        ghost[index] = Some(entry);
    }
    let slots = list_filter_menu_slots(&*host, &ghost, deny, respect);
    match host.open_menu(
        event.player,
        filters::LIST_MENU_ROWS,
        Text::literal("List Filter"),
        slots,
        MenuReplace::CloseFirst,
    ) {
        Ok(Some(window)) => {
            if let Ok(mut menus) = FILTER_MENUS.lock() {
                menus.retain(|menu| !(menu.uuid == event.player && menu.window == window));
                menus.push(FilterMenu {
                    uuid: event.player,
                    window,
                    hand: event.hand,
                    kind: FilterMenuKind::List {
                        ghost: Box::new(ghost),
                        deny,
                        respect,
                    },
                });
            }
            Some(InteractionResult::Success)
        }
        _ => None,
    }
}

/// A click in the filter menu (`menu_clicked`): the pin's server menus move
/// nothing, so every rule is here. Ghost slots copy the cursor (upstream
/// `GhostItemMenu.clicked`), a shift-click from the inventory copies into the
/// reference slot (its `quickMoveStack`), the rows select, Add appends the
/// selected attribute to the held filter, Clear empties it, and the player's
/// own slots exchange with the cursor as vanilla plans a pickup.
pub fn filter_menu_clicked(host: &mut dyn ServerHost, event: &mut MenuClickedEvent) {
    let (hand, kind) = {
        let Ok(menus) = FILTER_MENUS.lock() else {
            return;
        };
        let Some(menu) = menus
            .iter()
            .find(|menu| menu.uuid == event.uuid && menu.window == event.window)
        else {
            return;
        };
        (menu.hand, menu.kind.clone())
    };
    match kind {
        FilterMenuKind::Attribute { selected } => {
            attribute_menu_clicked(host, event, hand, selected);
        }
        FilterMenuKind::List {
            ghost,
            deny,
            respect,
        } => list_menu_clicked(host, event, hand, &ghost[..], deny, respect),
    }
}

/// One click in the attribute filter's menu: the pin's server menus move
/// nothing, so every rule is here. Ghost slots copy the cursor (upstream
/// `GhostItemMenu.clicked`), a shift-click from the inventory copies into the
/// reference slot (its `quickMoveStack`), the rows select, Add appends the
/// selected attribute to the held filter, Clear empties it, and the player's
/// own slots exchange with the cursor as vanilla plans a pickup.
fn attribute_menu_clicked(
    host: &mut dyn ServerHost,
    event: &mut MenuClickedEvent,
    hand: Hand,
    selected: usize,
) {
    let Ok(slot) = usize::try_from(event.slot) else {
        return;
    };
    let Some(player) = host.player(event.uuid) else {
        return;
    };
    let Some(menu) = host.menu(event.uuid, event.window) else {
        return;
    };
    if slot >= filters::MENU_SLOTS {
        // The player's inventory below the menu: a shift-click copies one
        // into the reference ghost slot, a pickup exchanges with the cursor.
        if event.mode == 1 {
            let Some(stack) = menu.slot(&*host, slot).flatten() else {
                return;
            };
            if menu
                .slot(&*host, filters::MENU_REFERENCE_SLOT)
                .flatten()
                .is_none()
            {
                let mut one = stack;
                let _ = one.set_count(1);
                refresh_filter_menu(host, event.uuid, event.window, Some(one));
            }
            return;
        }
        // Only a plain pickup is planned: a swap, throw or drag click moves
        // nothing here (the menu's own mode buttons are the slots above).
        if event.mode == 0 {
            filter_menu_pickup(host, menu, slot);
        }
        return;
    }
    let mut new_selected = selected;
    match slot {
        filters::MENU_REFERENCE_SLOT => {
            let carried = menu.carried(&*host).flatten();
            let carried_facts = carried.as_ref().map(|stack| menu_stack_of(&*host, stack));
            let ghost = filters::ghost_click(carried_facts.as_ref());
            let placed = ghost.and_then(|ghost| menu_stack(&*host, &ghost.item, ghost.count));
            refresh_filter_menu(host, event.uuid, event.window, placed);
        }
        filters::MENU_ADD_SLOT | filters::MENU_ADD_INVERTED_SLOT => {
            let Some(reference) = menu.slot(&*host, filters::MENU_REFERENCE_SLOT).flatten() else {
                return;
            };
            let dimension = host.dimension();
            let Some(level) = host.level(dimension) else {
                return;
            };
            let facts = stack_facts(&*host, level, &reference);
            let tags = stack_tags(&*host, &reference);
            let derived = filters::derive_tests(&facts, &tags);
            let Some(row) = derived.get(selected).or_else(|| derived.first()) else {
                return;
            };
            let mut test = row.clone();
            test.inverted = slot == filters::MENU_ADD_INVERTED_SLOT;
            let Some((_, held)) = held_main_stack(&*host, player) else {
                return;
            };
            let Some(mut filter) = attribute_filter_of_stack(&*host, &held) else {
                return;
            };
            let AppliedFilter::Attribute { tests, .. } = &mut filter else {
                return;
            };
            let added = filters::add_test(tests, &test);
            let count = tests.len();
            if added {
                let mut next = held.clone();
                write_filter_to_stack(&mut next, &filter);
                write_held(host, player, hand, &next);
                let _ = player.tell(
                    host,
                    Text::literal(format!(
                        "attribute added: {}; held filter: {}",
                        filter_test_fields(&test).1,
                        filter.summary()
                    )),
                );
            }
            refresh_filter_menu(host, event.uuid, event.window, Some(reference));
            new_selected = selected.min(count.saturating_sub(1));
        }
        filters::MENU_CLEAR_SLOT => {
            let Some((_, held)) = held_main_stack(&*host, player) else {
                return;
            };
            let Some(mut filter) = attribute_filter_of_stack(&*host, &held) else {
                return;
            };
            let AppliedFilter::Attribute { tests, .. } = &mut filter else {
                return;
            };
            tests.clear();
            let mut next = held.clone();
            write_filter_to_stack(&mut next, &filter);
            write_held(host, player, hand, &next);
            let reference = menu.slot(&*host, filters::MENU_REFERENCE_SLOT).flatten();
            refresh_filter_menu(host, event.uuid, event.window, reference);
            new_selected = 0;
        }
        mode_slot if filters::mode_click(mode_slot).is_some() => {
            let Some(mode) = filters::mode_click(mode_slot) else {
                return;
            };
            let Some((_, held)) = held_main_stack(&*host, player) else {
                return;
            };
            let Some(mut filter) = attribute_filter_of_stack(&*host, &held) else {
                return;
            };
            let AppliedFilter::Attribute { mode: current, .. } = &mut filter else {
                return;
            };
            *current = mode;
            let mut next = held.clone();
            write_filter_to_stack(&mut next, &filter);
            write_held(host, player, hand, &next);
            let _ = player.tell(
                host,
                Text::literal(format!(
                    "filter mode: {}; held filter: {}",
                    mode.as_str(),
                    filter.summary()
                )),
            );
            let reference = menu.slot(&*host, filters::MENU_REFERENCE_SLOT).flatten();
            refresh_filter_menu(host, event.uuid, event.window, reference);
        }
        row if (filters::MENU_ATTRIBUTE_FIRST
            ..filters::MENU_ATTRIBUTE_FIRST + filters::MENU_ATTRIBUTE_ROWS)
            .contains(&row) =>
        {
            new_selected = row - filters::MENU_ATTRIBUTE_FIRST;
        }
        _ => {}
    }
    if let Ok(mut menus) = FILTER_MENUS.lock()
        && let Some(menu) = menus
            .iter_mut()
            .find(|menu| menu.uuid == event.uuid && menu.window == event.window)
        && let FilterMenuKind::Attribute { selected } = &mut menu.kind
    {
        *selected = new_selected;
    }
}

/// One click in the list filter's menu: the 18 ghost slots keep a one-count
/// copy of the cursor (upstream `GhostItemMenu.clicked`), a shift-click from
/// the inventory fills the first empty ghost slot (`quickMoveStack`), a
/// shift-click on a ghost slot takes it out, the four buttons set the
/// allow/deny and respect/ignore flags, and the player's own slots exchange
/// with the cursor as vanilla plans a pickup.
fn list_menu_clicked(
    host: &mut dyn ServerHost,
    event: &mut MenuClickedEvent,
    hand: Hand,
    ghost: &[Option<FilterEntry>],
    deny: bool,
    respect: bool,
) {
    let Ok(slot) = usize::try_from(event.slot) else {
        return;
    };
    let Some(player) = host.player(event.uuid) else {
        return;
    };
    let Some(menu) = host.menu(event.uuid, event.window) else {
        return;
    };
    let mut ghost: [Option<FilterEntry>; filters::MAX_ENTRIES] =
        std::array::from_fn(|index| ghost.get(index).cloned().flatten());
    let mut deny = deny;
    let mut respect = respect;
    let mut changed = false;
    if slot >= filters::LIST_MENU_SLOTS {
        // The player's inventory below the menu.
        if event.mode == 1 {
            let Some(stack) = menu.slot(&*host, slot).flatten() else {
                return;
            };
            let entry = FilterEntry {
                item: stack.item().id(&*host),
                data: stack_data_text(&stack),
            };
            if let Some(index) = filters::list_quick_insert(&ghost, &entry) {
                ghost[index] = Some(entry);
                changed = true;
            }
        } else if event.mode == 0 {
            filter_menu_pickup(host, menu, slot);
        }
    } else if (filters::LIST_GHOST_FIRST..filters::LIST_GHOST_FIRST + filters::MAX_ENTRIES)
        .contains(&slot)
    {
        if event.mode == 1 {
            // A shift-click on a ghost slot takes it out (upstream's
            // quickMoveStack extracts from the ghost inventory).
            ghost[slot] = None;
            changed = true;
        } else if event.mode == 0 {
            let carried = menu.carried(&*host).flatten();
            let entry = carried.as_ref().map(|stack| FilterEntry {
                item: stack.item().id(&*host),
                data: stack_data_text(stack),
            });
            ghost[slot] = filters::ghost_entry(entry.as_ref());
            changed = true;
        }
    } else if let Some(button) = filters::list_button_click(slot) {
        match button {
            filters::ListButton::Accept => deny = false,
            filters::ListButton::Deny => deny = true,
            filters::ListButton::Respect => respect = true,
            filters::ListButton::Ignore => respect = false,
        }
        changed = true;
    }
    if changed {
        // The ghost inventory saves like upstream's component handler; the
        // two flags save on close upstream, written here too so a reopen or
        // the apply straight after reads them.
        save_list_filter(host, player, hand, &ghost, deny, respect);
    }
    if let Ok(mut menus) = FILTER_MENUS.lock()
        && let Some(menu) = menus
            .iter_mut()
            .find(|menu| menu.uuid == event.uuid && menu.window == event.window)
        && let FilterMenuKind::List {
            ghost: saved,
            deny: saved_deny,
            respect: saved_respect,
        } = &mut menu.kind
    {
        **saved = ghost;
        *saved_deny = deny;
        *saved_respect = respect;
    }
    refresh_list_filter_menu(host, event.uuid, event.window);
}

/// Rewrite the menu's slots after a change: the reference ghost slot shows
/// `reference` exactly (a caller that keeps it passes the read-back stack),
/// the rows derive from it, the display counts the held filter's tests and the
/// mode buttons mark its mode.
fn refresh_filter_menu(
    host: &mut dyn ServerHost,
    uuid: u128,
    window: i32,
    reference: Option<ItemStack>,
) {
    let held_filter = host
        .player(uuid)
        .and_then(|player| held_main_stack(&*host, player))
        .and_then(|(_, held)| attribute_filter_of_stack(&*host, &held));
    let (tests, mode) = match held_filter {
        Some(AppliedFilter::Attribute { tests, mode }) => (tests.len(), mode),
        _ => (0, AttributeMode::AcceptOr),
    };
    let derived = match reference.as_ref() {
        Some(reference) => {
            let dimension = host.dimension();
            let Some(level) = host.level(dimension) else {
                return;
            };
            let facts = stack_facts(&*host, level, reference);
            let tags = stack_tags(&*host, reference);
            filters::derive_tests(&facts, &tags)
        }
        None => Vec::new(),
    };
    let slots = filter_menu_slots(&*host, reference.as_ref(), tests, &derived, mode);
    let _ = host.menu_set_items(uuid, window, slots);
}

/// Every slot of the list filter's menu: the 18 ghost entries (one-count
/// stacks of their items), then the four option buttons (the active one of
/// each pair counts two - upstream's indicator - the other one).
fn list_filter_menu_slots(
    host: &dyn Host,
    ghost: &[Option<FilterEntry>],
    deny: bool,
    respect: bool,
) -> Vec<Option<ItemStack>> {
    let mut slots: Vec<Option<ItemStack>> = vec![None; filters::LIST_MENU_SLOTS];
    for (index, entry) in ghost.iter().enumerate() {
        if let Some(entry) = entry {
            slots[filters::LIST_GHOST_FIRST + index] = menu_stack(host, &entry.item, 1);
        }
    }
    let counts = filters::list_button_counts(deny, respect);
    for (index, button) in filters::LIST_BUTTON_SLOTS.into_iter().enumerate() {
        if let Some(kind) = filters::list_button_click(button) {
            slots[button] = menu_stack(host, list_button_item(kind), counts[index]);
        }
    }
    slots
}

/// The item an option button shows. Upstream draws four custom icon textures;
/// the pin has no mod screen, so the menu maps them to chest slots with dye
/// colours (as the attribute menu's mode buttons) and the count as the
/// indicator: accept-list green, deny-list red, respect-data cyan,
/// ignore-data grey.
fn list_button_item(button: filters::ListButton) -> &'static str {
    match button {
        filters::ListButton::Accept => "minecraft:lime_dye",
        filters::ListButton::Deny => "minecraft:red_dye",
        filters::ListButton::Respect => "minecraft:cyan_dye",
        filters::ListButton::Ignore => "minecraft:gray_dye",
    }
}

/// Write the menu's ghost inventory and flags onto the held list filter
/// (upstream's component handler saves the slots, `saveData` the two flags).
fn save_list_filter(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    ghost: &[Option<FilterEntry>],
    deny: bool,
    respect: bool,
) {
    let Some((_, held)) = held_main_stack(&*host, player) else {
        return;
    };
    if held.item().id(&*host) != filters::LIST_FILTER {
        return;
    }
    let filter = AppliedFilter::List {
        entries: filters::list_saved(ghost),
        deny,
        respect,
    };
    let mut next = held.clone();
    write_filter_to_stack(&mut next, &filter);
    write_held(host, player, hand, &next);
}

/// Rewrite the list menu's slots from the menu's saved ghost inventory and
/// flags (the pin's server menus move nothing, so the registry is the state).
fn refresh_list_filter_menu(host: &mut dyn ServerHost, uuid: u128, window: i32) {
    let state = {
        let Ok(menus) = FILTER_MENUS.lock() else {
            return;
        };
        menus
            .iter()
            .find(|menu| menu.uuid == uuid && menu.window == window)
            .and_then(|menu| match &menu.kind {
                FilterMenuKind::List {
                    ghost,
                    deny,
                    respect,
                } => Some((ghost.clone(), *deny, *respect)),
                FilterMenuKind::Attribute { .. } => None,
            })
    };
    let Some((ghost, deny, respect)) = state else {
        return;
    };
    let slots = list_filter_menu_slots(&*host, &ghost[..], deny, respect);
    let _ = host.menu_set_items(uuid, window, slots);
}

/// One pickup click in the menu's player inventory (`Slot` pickup): the pure
/// [`filters::pickup_plan`] decides, this moves the stacks.
fn filter_menu_pickup(host: &mut dyn ServerHost, menu: MenuRef, slot: usize) {
    let cursor = menu.carried(&*host).flatten();
    let slot_stack = menu.slot(&*host, slot).flatten();
    let max = slot_stack
        .as_ref()
        .and_then(|stack| host.max_stack_size(stack.item()))
        .unwrap_or(64);
    let cursor_facts = cursor.as_ref().map(|stack| menu_stack_of(&*host, stack));
    let slot_facts = slot_stack
        .as_ref()
        .map(|stack| menu_stack_of(&*host, stack));
    let plan = filters::pickup_plan(cursor_facts.as_ref(), slot_facts.as_ref(), max);
    let cursor_place = ItemPlace::PlayerCursor { menu };
    let slot_place = ItemPlace::MenuSlot { menu, slot };
    let committed: Result<(), ()> = host.transaction(|host, tx| match plan {
        filters::PickupPlan::Nothing => Ok(()),
        filters::PickupPlan::MoveAll { from, .. } => {
            let (stack, source, dest) = match from {
                filters::PickupSide::Cursor => (cursor.as_ref(), &cursor_place, &slot_place),
                filters::PickupSide::Slot => (slot_stack.as_ref(), &slot_place, &cursor_place),
            };
            let stack = stack.ok_or(())?;
            move_place(host, tx, source, dest, stack, stack.count())
        }
        filters::PickupPlan::Merge { amount } => {
            let stack = slot_stack.as_ref().ok_or(())?;
            move_place(host, tx, &slot_place, &cursor_place, stack, amount)
        }
        filters::PickupPlan::Swap => {
            let cursor = cursor.as_ref().ok_or(())?;
            let slot_stack = slot_stack.as_ref().ok_or(())?;
            let a = ItemResource::of(cursor);
            let b = ItemResource::of(slot_stack);
            let (c, s) = (cursor.count(), slot_stack.count());
            if cursor_place.extract(host, tx, &a, c) != c {
                return Err(());
            }
            if slot_place.extract(host, tx, &b, s) != s {
                return Err(());
            }
            if cursor_place.insert(host, tx, &b, s) != s {
                return Err(());
            }
            if slot_place.insert(host, tx, &a, c) != c {
                return Err(());
            }
            Ok(())
        }
    });
    let _ = committed;
}

/// Move exactly `amount` of `stack` from one place to another in `tx`; a
/// short move aborts the transaction.
fn move_place(
    host: &mut dyn ServerHost,
    tx: &mod_api::Transaction,
    from: &ItemPlace,
    to: &ItemPlace,
    stack: &ItemStack,
    amount: u32,
) -> Result<(), ()> {
    if amount == 0 {
        return Ok(());
    }
    let resource = ItemResource::of(stack);
    if from.extract(host, tx, &resource, amount) != amount {
        return Err(());
    }
    if to.insert(host, tx, &resource, amount) != amount {
        return Err(());
    }
    Ok(())
}

/// The filter menu closed: a list menu saves its flags and ghost inventory one
/// last time (upstream `AbstractFilterMenu.saveData` runs on close), then the
/// window is forgotten (a later menu reusing the id is not this one).
pub fn filter_menu_closed(host: &mut dyn ServerHost, event: &mut MenuClosedEvent) {
    let state = {
        let Ok(menus) = FILTER_MENUS.lock() else {
            return;
        };
        menus
            .iter()
            .find(|menu| menu.uuid == event.uuid && menu.window == event.window)
            .map(|menu| (menu.hand, menu.kind.clone()))
    };
    if let Some((
        hand,
        FilterMenuKind::List {
            ghost,
            deny,
            respect,
        },
    )) = state
        && let Some(player) = host.player(event.uuid)
    {
        save_list_filter(host, player, hand, &ghost[..], deny, respect);
    }
    if let Ok(mut menus) = FILTER_MENUS.lock() {
        menus.retain(|menu| !(menu.uuid == event.uuid && menu.window == event.window));
    }
}

/// The test edit a `/theurgy filter` subcommand names: the kind and its
/// readout label, whether it inverts and whether it removes. `Err` carries
/// the usage/refusal line; `Ok(None)` is a subcommand of another family.
fn attribute_edit(
    event: &RunModCommandEvent<'_>,
    sub: &str,
) -> Result<Option<(AttributeKind, String, bool, bool)>, String> {
    let string_argument = |name: &str| match event.command.argument(name).cloned() {
        Some(CommandArgumentValue::String(raw)) => Some(raw),
        _ => None,
    };
    match sub {
        "traitadd" | "traitaddinv" | "traitremove" => {
            let usage = "usage: /theurgy filter traitadd|traitaddinv|traitremove <trait:word>";
            let Some(word) = string_argument("trait") else {
                return Err(usage.to_owned());
            };
            let Some(trait_) = filters::StandardTrait::parse(&word) else {
                let shipped = filters::StandardTrait::ALL
                    .iter()
                    .map(|trait_| trait_.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(format!(
                    "attribute refused: unknown standard trait '{word}' (shipped: {shipped})"
                ));
            };
            Ok(Some((
                AttributeKind::Standard(trait_),
                word,
                sub == "traitaddinv",
                sub == "traitremove",
            )))
        }
        "enchantadd" | "enchantaddinv" | "enchantremove" => {
            let usage =
                "usage: /theurgy filter enchantadd|enchantaddinv|enchantremove <enchantment:text>";
            let Some(raw) = string_argument("enchantment") else {
                return Err(usage.to_owned());
            };
            let id = if raw.contains(':') {
                raw
            } else {
                format!("minecraft:{raw}")
            };
            Ok(Some((
                AttributeKind::Enchant(id.clone()),
                id,
                sub == "enchantaddinv",
                sub == "enchantremove",
            )))
        }
        "nameadd" | "nameaddinv" | "nameremove" => {
            let usage = "usage: /theurgy filter nameadd|nameaddinv|nameremove <name:text>";
            let Some(raw) = string_argument("name") else {
                return Err(usage.to_owned());
            };
            let name = raw.trim().to_owned();
            if name.is_empty() {
                return Err(usage.to_owned());
            }
            Ok(Some((
                AttributeKind::Name(name.clone()),
                name,
                sub == "nameaddinv",
                sub == "nameremove",
            )))
        }
        "addedby" | "addedbyinv" | "addedbyremove" => {
            let usage = "usage: /theurgy filter addedby|addedbyinv|addedbyremove <mod:text>";
            let Some(raw) = string_argument("mod") else {
                return Err(usage.to_owned());
            };
            let mod_id = raw.trim().to_owned();
            if mod_id.is_empty() {
                return Err(usage.to_owned());
            }
            Ok(Some((
                AttributeKind::AddedBy(mod_id.clone()),
                format!("added_by[{mod_id}]"),
                sub == "addedbyinv",
                sub == "addedbyremove",
            )))
        }
        _ => Ok(None),
    }
}

/// `/theurgy filter ...`: configure the held list filter by command — the
/// GUI upstream opens (`FilterItem.use`) has no port surface a harness can
/// drive, so the same configuration rides commands (recorded deviation,
/// the akashictome fallback pattern). Replies are exact, one per outcome.
fn filter_command_line(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    sub: &str,
    event: &RunModCommandEvent<'_>,
) -> String {
    let Some((_, held)) = held_main_stack(&*host, player) else {
        return "no filter held (hold a filter in the main hand)".to_owned();
    };
    let held_id = held.item().id(&*host);
    if held_id == filters::ATTRIBUTE_FILTER {
        // Configure the held attribute filter by command, as the list
        // filter below rides commands for its GUI: `InTag` tests with an
        // inverted form and the three upstream modes. Fluids stay
        // hard-blocked upstream regardless of configuration.
        let Some(AppliedFilter::Attribute {
            mut tests,
            mut mode,
        }) = attribute_filter_of_stack(&*host, &held)
        else {
            return "no attribute filter held (hold an attribute filter in the main hand)"
                .to_owned();
        };
        let store = |host: &mut dyn ServerHost, tests: &[AttributeTest], mode: AttributeMode| {
            let filter = AppliedFilter::Attribute {
                tests: tests.to_vec(),
                mode,
            };
            let mut next = held.clone();
            write_filter_to_stack(&mut next, &filter);
            write_held(host, player, Hand::Main, &next)
        };
        let tag_argument = |event: &RunModCommandEvent<'_>| {
            let Some(CommandArgumentValue::String(raw)) = event.command.argument("tag").cloned()
            else {
                return None;
            };
            let tag = raw.strip_prefix('#').unwrap_or(&raw).trim();
            if tag.is_empty() {
                return None;
            }
            Some(if tag.contains(':') {
                tag.to_owned()
            } else {
                format!("minecraft:{tag}")
            })
        };
        match attribute_edit(event, sub) {
            Err(line) => return line,
            Ok(Some((kind, label, inverted, removing))) => {
                if removing {
                    let Some(index) = tests.iter().position(|test| test.kind == kind) else {
                        return format!("attribute refused: no {label} test in the held filter");
                    };
                    tests.remove(index);
                } else {
                    tests.push(AttributeTest { kind, inverted });
                }
                let _ = store(host, &tests, mode);
                let summary = AppliedFilter::Attribute {
                    tests: tests.clone(),
                    mode,
                }
                .summary();
                return if removing {
                    format!("attribute test removed: {label}; held filter: {summary}")
                } else {
                    format!(
                        "attribute test added: {}{label}; held filter: {summary}",
                        if inverted { "!" } else { "" }
                    )
                };
            }
            Ok(None) => {}
        }
        return match sub {
            "show" | "" => format!(
                "held filter: {}",
                AppliedFilter::Attribute {
                    tests: tests.clone(),
                    mode
                }
                .summary()
            ),
            "tagadd" | "tagaddinv" => {
                let Some(tag) = tag_argument(event) else {
                    return "usage: /theurgy filter tagadd|tagaddinv <tag:text>".to_owned();
                };
                let inverted = sub == "tagaddinv";
                tests.push(AttributeTest {
                    kind: AttributeKind::InTag(tag.clone()),
                    inverted,
                });
                let _ = store(host, &tests, mode);
                format!(
                    "attribute tag added: {}{tag}; held filter: {}",
                    if inverted { "!" } else { "" },
                    AppliedFilter::Attribute {
                        tests: tests.clone(),
                        mode
                    }
                    .summary()
                )
            }
            "tagremove" => {
                let Some(tag) = tag_argument(event) else {
                    return "usage: /theurgy filter tagremove <tag:text>".to_owned();
                };
                let Some(index) = tests
                    .iter()
                    .position(|test| matches!(&test.kind, AttributeKind::InTag(t) if t == &tag))
                else {
                    return format!("attribute refused: no tag test #{tag} in the held filter");
                };
                tests.remove(index);
                let _ = store(host, &tests, mode);
                format!(
                    "attribute tag removed: #{tag}; held filter: {}",
                    AppliedFilter::Attribute {
                        tests: tests.clone(),
                        mode
                    }
                    .summary()
                )
            }
            "attror" | "attrand" | "attrdeny" => {
                mode = match sub {
                    "attrand" => AttributeMode::AcceptAnd,
                    "attrdeny" => AttributeMode::DenyList,
                    _ => AttributeMode::AcceptOr,
                };
                let _ = store(host, &tests, mode);
                format!(
                    "filter mode: {}; held filter: {}",
                    mode.as_str(),
                    AppliedFilter::Attribute {
                        tests: tests.clone(),
                        mode
                    }
                    .summary()
                )
            }
            _ => "usage: /theurgy filter tagadd|tagaddinv|tagremove <tag:text>, traitadd|traitaddinv|traitremove <trait:word>, enchantadd|enchantaddinv|enchantremove <enchantment:text>, nameadd|nameaddinv|nameremove <name:text>, addedby|addedbyinv|addedbyremove <mod:text> or attror|attrand|attrdeny|show"
                .to_owned(),
        };
    }
    let Some(AppliedFilter::List {
        mut entries,
        mut deny,
        mut respect,
    }) = list_filter_of_stack(&*host, &held)
    else {
        return "no list filter held (hold a list filter in the main hand)".to_owned();
    };
    let summary = |entries: &[FilterEntry], deny: bool, respect: bool| {
        AppliedFilter::List {
            entries: entries.to_vec(),
            deny,
            respect,
        }
        .summary()
    };
    let store = |host: &mut dyn ServerHost, entries: &[FilterEntry], deny: bool, respect: bool| {
        let filter = AppliedFilter::List {
            entries: entries.to_vec(),
            deny,
            respect,
        };
        let mut next = held.clone();
        write_filter_to_stack(&mut next, &filter);
        write_held(host, player, Hand::Main, &next)
    };
    match sub {
        "add" => {
            let Some(CommandArgumentValue::Item(item_stack)) =
                event.command.argument("item").cloned()
            else {
                return "usage: /theurgy filter add <item>".to_owned();
            };
            let item = item_stack.item().id(&*host);
            let entry = FilterEntry {
                data: stack_data_text(&item_stack),
                item: item.clone(),
            };
            if filters::add_entry(&mut entries, entry) {
                let _ = store(host, &entries, deny, respect);
                format!(
                    "filter entry added: {item}; held filter: {}",
                    summary(&entries, deny, respect)
                )
            } else {
                format!(
                    "filter refused: the ghost inventory is full (18 entries); {item} not added"
                )
            }
        }
        "remove" => {
            let Some(CommandArgumentValue::Item(item_stack)) =
                event.command.argument("item").cloned()
            else {
                return "usage: /theurgy filter remove <item>".to_owned();
            };
            let item = item_stack.item().id(&*host);
            if filters::remove_entry(&mut entries, &item) {
                let _ = store(host, &entries, deny, respect);
                format!(
                    "filter entry removed: {item}; held filter: {}",
                    summary(&entries, deny, respect)
                )
            } else {
                format!("filter refused: no entry {item} in the held filter")
            }
        }
        "allow" | "deny" => {
            deny = sub == "deny";
            let _ = store(host, &entries, deny, respect);
            format!(
                "filter mode: {}; held filter: {}",
                if deny { "deny" } else { "allow" },
                summary(&entries, deny, respect)
            )
        }
        "respect" | "ignore" => {
            respect = sub == "respect";
            let _ = store(host, &entries, deny, respect);
            format!(
                "filter respect: {}; held filter: {}",
                if respect { "on" } else { "off" },
                summary(&entries, deny, respect)
            )
        }
        "show" | "" => format!("held filter: {}", summary(&entries, deny, respect)),
        _ => "usage: /theurgy filter add|remove|allow|deny|respect|ignore|show ...".to_owned(),
    }
}

// ---------------------------------------------------------------------------
// The player's click
// ---------------------------------------------------------------------------

/// `TwoSlotItemHandlerBehaviour.useItemOn` on the oven: a held item goes into the input, onto a
/// stack of the same item (a slot holds one item kind, as every `ItemStackHandler` does).
///
/// Upstream's `InputInventory.isItemValid` also refuses an item no recipe takes. The port lets
/// it in and lets the tick decide instead: a tag-gated insert would refuse every gem, ore and
/// log on a client, where the engine's item tags are not the server's.
pub fn oven_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    if held_is_caloric(&*host, event) {
        return link_caloric(host, event);
    }
    insert_into_input(host, event, OVEN)
}

/// The distiller's click with an item: the same two-slot insert as the oven's.
pub fn distiller_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    if held_is_caloric(&*host, event) {
        return link_caloric(host, event);
    }
    insert_into_input(host, event, DISTILLER)
}

fn insert_into_input(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
    id: &str,
) -> Option<InteractionResult> {
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    let stack = event.click.stack?;
    if stack.count() == 0 {
        return None;
    }
    let entity = host.block_entity(level, pos)?;
    if !is_kind(&*host, entity, id) {
        return None;
    }
    let held = stack.item().id(&*host);
    let stored = entity.item_slot(&*host, INPUT as u32).ok().flatten();
    if stored
        .as_ref()
        .is_some_and(|stored| stored.item().id(&*host) != held)
    {
        return None;
    }
    let filling = stored.as_ref().map_or(0, ItemStack::count);
    let room = runtime::SLOT_LIMIT.saturating_sub(filling);
    let want = stack.count().min(room);
    if want == 0 {
        return None;
    }
    let hand = ItemPlace::PlayerHand {
        player: event.click.player,
        hand: event.click.hand,
    };
    let resource = ItemResource::of(stack);
    let placed = host.transaction(|host, tx| {
        let moved = hand.extract(host, tx, &resource, want);
        if moved == 0 {
            return Err(());
        }
        let entity = host.block_entity(level, pos).ok_or(())?;
        let total = filling.saturating_add(moved);
        let placed = ItemStack::new(stack.item(), total).ok_or(())?;
        entity
            .set_item_slot(host, tx, INPUT as u32, Some(placed))
            .map_err(|_| ())?;
        Ok(())
    });
    if placed.is_err() {
        return None;
    }
    remember_insert(host, level);
    Some(InteractionResult::Success)
}

/// The oven on an empty hand: the output first, then the input
/// (`TwoSlotItemHandlerBehaviour.useItemOn`).
///
/// The retired pin ran this from `right_click_block` because API 13's `use_item_on` never runs
/// for an empty hand; the SDK splits the two hands into `use_item_on` and `use_without_item`,
/// so the take lives where upstream puts it.
pub fn oven_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    take_from(host, event.click, OVEN, &OVEN_TAKE)
}

/// The distiller on an empty hand: the output first, then the input, as the
/// oven's two-slot behaviour does.
pub fn distiller_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    take_from(host, event.click, DISTILLER, &OVEN_TAKE)
}

/// The filled sal ammoniac bucket items stack name (`theurgy:sal_ammoniac_bucket`).
const SAL_BUCKET: &str = "theurgy:sal_ammoniac_bucket";
/// The empty bucket a sal ammoniac bucket swaps to, and back.
const EMPTY_BUCKET: &str = "minecraft:bucket";

/// `LiquefactionCauldronBlock.useItemOn` with an item: a bucket is the solvent
/// path (upstream right-clicks a solvent bucket into the tank, and an empty
/// bucket draws one back out), any other fluid container goes through the
/// engine's `FluidUtil` interaction, and anything else goes into the input
/// slot. The generated bucket carries no item fluid handler at this pin
/// (measured in game in 0.2.6: `interact_with_fluid_handler` moved nothing),
/// so the bucket swap drives the tank's capability directly, in one
/// transaction with the hand exchange (`createFilledResult` semantics).
pub fn cauldron_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    let entity = host.block_entity(level, pos)?;
    if !is_kind(&*host, entity, CAULDRON) {
        return None;
    }
    if held_is_caloric(&*host, event) {
        return link_caloric(host, event);
    }
    if let Some(done) = cauldron_bucket_click(host, event, level, pos) {
        if done {
            remember_insert(host, level);
        }
        return Some(InteractionResult::Success);
    }
    if let Some(player) = host.player(event.click.player) {
        let side = Direction::ALL
            .into_iter()
            .find(|direction| direction.normal() == event.click.hit.face);
        if fluid_util::interact_with_fluid_handler(host, player, event.click.hand, level, pos, side)
        {
            remember_insert(host, level);
            return Some(InteractionResult::Success);
        }
    }
    insert_into_input(host, event, CAULDRON)
}

/// A bucket click on the cauldron: `Some(moved)` when the held stack is a
/// bucket (the click is the tank's either way, so nothing pours beside the
/// cauldron), `None` for any other held item. The fluid move and the hand
/// swap are one transaction: a refused swap rolls the fluid back.
fn cauldron_bucket_click(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<bool> {
    let stack = event.click.stack?;
    let held = stack.item().id(&*host);
    let sal_bucket = held == SAL_BUCKET;
    let empty_bucket = held == EMPTY_BUCKET;
    if !sal_bucket && !empty_bucket {
        return None;
    }
    let side = Direction::ALL
        .into_iter()
        .find(|direction| direction.normal() == event.click.hit.face);
    let tanks = level.capability(host, &FLUIDS, pos, side)?;
    let amount = tanks.amount(host, 0);
    let tank = if amount == 0 {
        None
    } else {
        let resource = tanks.resource(host, 0)?;
        let fluid = match resource.fluid() {
            FluidIdentity::Resolved(key) => key.id(&*host),
            FluidIdentity::Unresolved(fluid) => fluid.id(&*host),
            _ => return Some(false),
        };
        Some((fluid, amount))
    };
    let mov = liquefaction::bucket_move(
        sal_bucket,
        empty_bucket,
        tank.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
    );
    let BucketMove::Refused = mov else {
        let hand = ItemPlace::PlayerHand {
            player: event.click.player,
            hand: event.click.hand,
        };
        let swapped = host.transaction(|host, tx| {
            let key = host.fluid_key(liquefaction::SAL_AMMONIAC).ok_or(())?;
            let resource = FluidResource::of(&FluidStack::new(key, 1));
            let to = match mov {
                BucketMove::Fill => EMPTY_BUCKET,
                BucketMove::Drain => SAL_BUCKET,
                BucketMove::Refused => return Err(()),
            };
            let moved = match mov {
                BucketMove::Fill => tanks.insert(host, tx, 0, &resource, liquefaction::BUCKET_MB),
                BucketMove::Drain => tanks.extract(host, tx, 0, &resource, liquefaction::BUCKET_MB),
                BucketMove::Refused => 0,
            };
            if moved < liquefaction::BUCKET_MB {
                return Err(());
            }
            let to_key = item_key(host, to).ok_or(())?;
            let to_stack = ItemStack::new(to_key, 1).ok_or(())?;
            if hand.exchange(host, tx, &ItemResource::of(&to_stack), 1) < 1 {
                return Err(());
            }
            Ok::<(), ()>(())
        });
        return Some(swapped.is_ok());
    };
    Some(false)
}

/// The cauldron on an empty hand: the output first, then the input, as the
/// oven's two-slot behaviour does.
pub fn cauldron_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    take_from(host, event.click, CAULDRON, &OVEN_TAKE)
}

/// `FermentationVatBlock.useItemOn` with an item, through upstream's order
/// (`GenericVatInteractionBehaviour`, then the fluid handler, then the item
/// handler): a closed vat refuses every item and fluid click; an open one
/// takes a bucket into its tank, any other fluid container through the
/// engine's `FluidUtil` interaction, and anything else into its inputs.
pub fn vat_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    let entity = host.block_entity(level, pos)?;
    if !is_kind(&*host, entity, VAT) {
        return None;
    }
    if !vat_is_open(&*host, level, pos) {
        return Some(InteractionResult::Success);
    }
    if let Some(done) = vat_bucket_click(host, event, level, pos) {
        if done {
            remember_insert(host, level);
        }
        return Some(InteractionResult::Success);
    }
    if let Some(player) = host.player(event.click.player) {
        let side = Direction::ALL
            .into_iter()
            .find(|direction| direction.normal() == event.click.hit.face);
        if fluid_util::interact_with_fluid_handler(host, player, event.click.hand, level, pos, side)
        {
            remember_insert(host, level);
            return Some(InteractionResult::Success);
        }
    }
    insert_into_vat_inputs(host, event, level, pos)
}

/// A bucket click on the vat: `Some(moved)` when the held stack is a bucket
/// (the click is the tank's), `None` for any other held item. Water and sal
/// ammoniac buckets drive the tank capability directly and swap the hand,
/// as the cauldron's bucket click does (the generated sal bucket carries
/// no item fluid handler at this pin).
fn vat_bucket_click(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<bool> {
    let stack = event.click.stack?;
    let held = stack.item().id(&*host);
    if held != fermentation::WATER_BUCKET
        && held != fermentation::SAL_BUCKET
        && held != fermentation::EMPTY_BUCKET
    {
        return None;
    }
    let side = Direction::ALL
        .into_iter()
        .find(|direction| direction.normal() == event.click.hit.face);
    let tanks = level.capability(host, &FLUIDS, pos, side)?;
    let amount = tanks.amount(host, 0);
    let tank = if amount == 0 {
        None
    } else {
        let resource = tanks.resource(host, 0)?;
        let fluid = match resource.fluid() {
            FluidIdentity::Resolved(key) => key.id(&*host),
            FluidIdentity::Unresolved(fluid) => fluid.id(&*host),
            _ => return Some(false),
        };
        Some((fluid, amount))
    };
    let mov = fermentation::vat_bucket_move(
        &held,
        tank.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
    );
    let (fluid, fill, to) = match mov {
        VatBucketMove::Fill(fluid) => (fluid, true, fermentation::EMPTY_BUCKET),
        VatBucketMove::Drain(fluid) => (
            fluid,
            false,
            if fluid == fermentation::WATER {
                fermentation::WATER_BUCKET
            } else {
                fermentation::SAL_BUCKET
            },
        ),
        VatBucketMove::Refused => return Some(false),
    };
    let hand = ItemPlace::PlayerHand {
        player: event.click.player,
        hand: event.click.hand,
    };
    let swapped = host.transaction(|host, tx| {
        let key = host.fluid_key(fluid).ok_or(())?;
        let resource = FluidResource::of(&FluidStack::new(key, 1));
        let moved = if fill {
            tanks.insert(host, tx, 0, &resource, fermentation::BUCKET_MB)
        } else {
            tanks.extract(host, tx, 0, &resource, fermentation::BUCKET_MB)
        };
        if moved < fermentation::BUCKET_MB {
            return Err(());
        }
        let to_key = item_key(host, to).ok_or(())?;
        let to_stack = ItemStack::new(to_key, 1).ok_or(())?;
        if hand.exchange(host, tx, &ItemResource::of(&to_stack), 1) < 1 {
            return Err(());
        }
        Ok::<(), ()>(())
    });
    Some(swapped.is_ok())
}

/// Insert the held stack into the vat's inputs (`DynamicOneOutputSlot…`):
/// onto a stack of the same item, else into the first empty input slot —
/// upstream's one-item-type-per-slot rule, with the tick deciding recipes.
fn insert_into_vat_inputs(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<InteractionResult> {
    let stack = event.click.stack?;
    if stack.count() == 0 {
        return None;
    }
    let entity = host.block_entity(level, pos)?;
    let held = stack.item().id(&*host);
    let mut chosen: Option<(usize, Option<ItemStack>)> = None;
    let mut first_empty: Option<usize> = None;
    for slot in 0..fermentation::VAT_INPUT_SLOTS {
        let stored = entity.item_slot(&*host, slot as u32).ok().flatten();
        match stored.as_ref() {
            Some(stored) if stored.item().id(&*host) == held => {
                chosen = Some((slot, Some(stored.clone())));
                break;
            }
            Some(_) => {}
            None => {
                if first_empty.is_none() {
                    first_empty = Some(slot);
                }
            }
        }
    }
    let (slot, stored) = match chosen {
        Some(pair) => pair,
        None => (first_empty?, None),
    };
    let filling = stored.as_ref().map_or(0, ItemStack::count);
    let room = runtime::SLOT_LIMIT.saturating_sub(filling);
    let want = stack.count().min(room);
    if want == 0 {
        return None;
    }
    let hand = ItemPlace::PlayerHand {
        player: event.click.player,
        hand: event.click.hand,
    };
    let resource = ItemResource::of(stack);
    let total_want = filling.saturating_add(want);
    let placed = host.transaction(|host, tx| {
        let moved = hand.extract(host, tx, &resource, want);
        if moved == 0 {
            return Err(());
        }
        let entity = host.block_entity(level, pos).ok_or(())?;
        let mut placed = stored.clone().unwrap_or_else(|| stack.clone());
        placed.set_count(total_want).map_err(|_| ())?;
        entity
            .set_item_slot(host, tx, slot as u32, Some(placed))
            .map_err(|_| ())?;
        Ok::<(), ()>(())
    });
    if placed.is_err() {
        return None;
    }
    remember_insert(host, level);
    Some(InteractionResult::Success)
}

/// `GenericVatInteractionBehaviour.useItemOn` and the vat's empty-hand take
/// (`DynamicOneOutputSlotItemHandlerBehaviour`): shift+empty toggles the
/// vat — closing only for a craftable recipe, reopening otherwise — and a
/// plain empty hand takes the output first, then the inputs, while open.
pub fn vat_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    if event.click.stack.is_some_and(|stack| stack.count() > 0) {
        return None;
    }
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    let entity = host.block_entity(level, pos)?;
    if !is_kind(&*host, entity, VAT) {
        return None;
    }
    if LAST_INSERT_TICK.load(Ordering::Relaxed) == level.game_time(&*host).unwrap_or(0) {
        return None;
    }
    let sneaking = host
        .player(event.click.player)
        .and_then(|player| player.is_secondary_use_active(&*host))
        .unwrap_or(false);
    if sneaking {
        remember_insert(host, level);
        if vat_is_open(&*host, level, pos) {
            // Close only for a valid, craftable recipe (upstream's check);
            // a dry vat stays open and nothing progresses.
            let data = entity.data(&*host).unwrap_or_else(Compound::new);
            let solvent = read_solvent(&data);
            let items: Vec<Option<ItemStack>> = (0..VAT_SLOTS)
                .map(|slot| entity.item_slot(&*host, slot as u32).ok().flatten())
                .collect();
            let (inputs, output) = vat_inputs(&*host, &items);
            let input_refs = input_refs(&inputs);
            let host_ref: &dyn Host = &*host;
            let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
            let craftable = fermentation::matching_recipe(
                &input_refs,
                solvent.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
                &in_tag,
            )
            .is_some_and(|recipe| {
                fermentation::result_fits(
                    recipe,
                    output.as_ref().map(|(id, count)| (id.as_str(), *count)),
                )
            });
            if craftable {
                set_open(host, level, pos, false);
            }
        } else {
            set_open(host, level, pos, true);
        }
        return Some(InteractionResult::Success);
    }
    if !vat_is_open(&*host, level, pos) {
        return None;
    }
    take_from(host, event.click, VAT, &VAT_TAKE)
}

/// `DigestionVatBlock.useItemOn` with an item, through upstream's order
/// (`GenericVatInteractionBehaviour`, then the fluid handler, then the item
/// handler): a closed vat refuses every item and fluid click; an open one
/// takes a bucket into its tank, any other fluid container through the
/// engine's `FluidUtil` interaction, and anything else into its inputs.
pub fn digestion_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    let entity = host.block_entity(level, pos)?;
    if !is_kind(&*host, entity, DIGESTION_VAT) {
        return None;
    }
    if !vat_is_open(&*host, level, pos) {
        return Some(InteractionResult::Success);
    }
    if let Some(done) = digestion_bucket_click(host, event, level, pos) {
        if done {
            remember_insert(host, level);
        }
        return Some(InteractionResult::Success);
    }
    if let Some(player) = host.player(event.click.player) {
        let side = Direction::ALL
            .into_iter()
            .find(|direction| direction.normal() == event.click.hit.face);
        if fluid_util::interact_with_fluid_handler(host, player, event.click.hand, level, pos, side)
        {
            remember_insert(host, level);
            return Some(InteractionResult::Success);
        }
    }
    insert_into_vat_inputs(host, event, level, pos)
}

/// A bucket click on the digestion vat, as the fermentation vat's: water
/// and sal ammoniac buckets drive the tank capability directly.
fn digestion_bucket_click(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<bool> {
    let stack = event.click.stack?;
    let held = stack.item().id(&*host);
    if held != digestion::WATER_BUCKET
        && held != digestion::SAL_BUCKET
        && held != digestion::EMPTY_BUCKET
    {
        return None;
    }
    let side = Direction::ALL
        .into_iter()
        .find(|direction| direction.normal() == event.click.hit.face);
    let tanks = level.capability(host, &FLUIDS, pos, side)?;
    let amount = tanks.amount(host, 0);
    let tank = if amount == 0 {
        None
    } else {
        let resource = tanks.resource(host, 0)?;
        let fluid = match resource.fluid() {
            FluidIdentity::Resolved(key) => key.id(&*host),
            FluidIdentity::Unresolved(fluid) => fluid.id(&*host),
            _ => return Some(false),
        };
        Some((fluid, amount))
    };
    let mov = digestion::digestion_bucket_move(
        &held,
        tank.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
    );
    let (fluid, fill, to) = match mov {
        DigestionBucketMove::Fill(fluid) => (fluid, true, digestion::EMPTY_BUCKET),
        DigestionBucketMove::Drain(fluid) => (
            fluid,
            false,
            if fluid == digestion::WATER {
                digestion::WATER_BUCKET
            } else {
                digestion::SAL_BUCKET
            },
        ),
        DigestionBucketMove::Refused => return Some(false),
    };
    let hand = ItemPlace::PlayerHand {
        player: event.click.player,
        hand: event.click.hand,
    };
    let swapped = host.transaction(|host, tx| {
        let key = host.fluid_key(fluid).ok_or(())?;
        let resource = FluidResource::of(&FluidStack::new(key, 1));
        let moved = if fill {
            tanks.insert(host, tx, 0, &resource, digestion::BUCKET_MB)
        } else {
            tanks.extract(host, tx, 0, &resource, digestion::BUCKET_MB)
        };
        if moved < digestion::BUCKET_MB {
            return Err(());
        }
        let to_key = item_key(host, to).ok_or(())?;
        let to_stack = ItemStack::new(to_key, 1).ok_or(())?;
        if hand.exchange(host, tx, &ItemResource::of(&to_stack), 1) < 1 {
            return Err(());
        }
        Ok::<(), ()>(())
    });
    Some(swapped.is_ok())
}

/// The digestion vat on an empty hand: shift toggles it (closing only for
/// a craftable recipe), a plain empty hand takes output first, then
/// inputs, while open.
pub fn digestion_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    if event.click.stack.is_some_and(|stack| stack.count() > 0) {
        return None;
    }
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    let entity = host.block_entity(level, pos)?;
    if !is_kind(&*host, entity, DIGESTION_VAT) {
        return None;
    }
    if LAST_INSERT_TICK.load(Ordering::Relaxed) == level.game_time(&*host).unwrap_or(0) {
        return None;
    }
    let sneaking = host
        .player(event.click.player)
        .and_then(|player| player.is_secondary_use_active(&*host))
        .unwrap_or(false);
    if sneaking {
        remember_insert(host, level);
        if vat_is_open(&*host, level, pos) {
            let data = entity.data(&*host).unwrap_or_else(Compound::new);
            let solvent = read_solvent(&data);
            let items: Vec<Option<ItemStack>> = (0..VAT_SLOTS)
                .map(|slot| entity.item_slot(&*host, slot as u32).ok().flatten())
                .collect();
            let (inputs, output) = vat_inputs(&*host, &items);
            let input_refs = input_refs(&inputs);
            let host_ref: &dyn Host = &*host;
            let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
            let craftable = digestion::matching_recipe(
                &input_refs,
                solvent.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
                &in_tag,
            )
            .is_some_and(|recipe| {
                digestion::result_fits(
                    recipe,
                    output.as_ref().map(|(id, count)| (id.as_str(), *count)),
                )
            });
            if craftable {
                set_open(host, level, pos, false);
            }
        } else {
            set_open(host, level, pos, true);
        }
        return Some(InteractionResult::Success);
    }
    if !vat_is_open(&*host, level, pos) {
        return None;
    }
    take_from(host, event.click, DIGESTION_VAT, &VAT_TAKE)
}

/// `PyromanticBrazierBlock.useItemOn`: an empty hand, or a click on a slot that holds a
/// non-fuel, gives that item back; otherwise a fuel item goes in.
pub fn brazier_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    let entity = host.block_entity(level, pos)?;
    if !is_kind(&*host, entity, BRAZIER) {
        return None;
    }
    let stored = entity.item_slot(&*host, 0).ok().flatten();
    let stored_is_fuel = stored
        .as_ref()
        .is_some_and(|stored| burn_time(&*host, stored) > 0);
    let held = event.click.stack.filter(|stack| stack.count() > 0);
    if held.is_none() || (stored.is_some() && !stored_is_fuel) {
        let stored = stored?;
        return give_back(host, level, pos, 0, stored, event.click.player);
    }
    let held = held?;
    if burn_time(&*host, held) == 0 {
        return None;
    }
    // Only the same fuel merges: a different item already in the slot is not
    // converted into the held one, and different components are not equal
    // either (the review finding). The click then does nothing.
    if let Some(stored) = stored.as_ref()
        && (!runtime::fuel_merges(&stored.item().id(&*host), &held.item().id(&*host))
            || !stored.same_components(held))
    {
        return None;
    }
    let filling = stored.as_ref().map_or(0, ItemStack::count);
    let room = runtime::SLOT_LIMIT.saturating_sub(filling);
    let want = held.count().min(room);
    if want == 0 {
        return None;
    }
    let hand = ItemPlace::PlayerHand {
        player: event.click.player,
        hand: event.click.hand,
    };
    let resource = ItemResource::of(held);
    let placed = host.transaction(|host, tx| {
        let moved = hand.extract(host, tx, &resource, want);
        if moved == 0 {
            return Err(());
        }
        let entity = host.block_entity(level, pos).ok_or(())?;
        let total = filling.saturating_add(moved);
        // Start from the stored stack (its components included) when merging,
        // else from the held one; never rebuild the stack from the held item id
        // and the old count (that was the conversion bug).
        let mut placed = stored.clone().unwrap_or_else(|| held.clone());
        placed.set_count(total).map_err(|_| ())?;
        entity
            .set_item_slot(host, tx, 0, Some(placed))
            .map_err(|_| ())?;
        Ok(())
    });
    if placed.is_err() {
        return None;
    }
    remember_insert(host, level);
    Some(InteractionResult::Success)
}

/// The brazier on an empty hand gives its fuel slot back.
pub fn brazier_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    take_from(host, event.click, BRAZIER, &BRAZIER_TAKE)
}

/// `SalAmmoniacAccumulatorBlock.useItemOn` with an item, through upstream's
/// order (the fluid handler, then the item handler): a bucket goes into
/// the evaporant tank, any other fluid container through the engine's
/// `FluidUtil` interaction, and anything else into the solute slot.
pub fn accumulator_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    let entity = host.block_entity(level, pos)?;
    if !is_kind(&*host, entity, ACCUMULATOR) {
        return None;
    }
    if let Some(done) = accumulator_bucket_click(host, event, level, pos) {
        if done {
            remember_insert(host, level);
        }
        return Some(InteractionResult::Success);
    }
    if let Some(player) = host.player(event.click.player) {
        let side = Direction::ALL
            .into_iter()
            .find(|direction| direction.normal() == event.click.hit.face);
        if fluid_util::interact_with_fluid_handler(host, player, event.click.hand, level, pos, side)
        {
            remember_insert(host, level);
            return Some(InteractionResult::Success);
        }
    }
    insert_into_input(host, event, ACCUMULATOR)
}

/// A bucket click on the accumulator: `Some(moved)` when the held stack is
/// a bucket (the click is the tank's), `None` for any other held item.
/// Water, lava and sal ammoniac buckets drive the tank capability directly
/// and swap the hand, as the vat's bucket click does.
fn accumulator_bucket_click(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<bool> {
    let stack = event.click.stack?;
    let held = stack.item().id(&*host);
    if held != accumulation::WATER_BUCKET
        && held != accumulation::LAVA_BUCKET
        && held != accumulation::SAL_BUCKET
        && held != accumulation::EMPTY_BUCKET
    {
        return None;
    }
    let side = Direction::ALL
        .into_iter()
        .find(|direction| direction.normal() == event.click.hit.face);
    let tanks = level.capability(host, &FLUIDS, pos, side)?;
    let amount = tanks.amount(host, 0);
    let tank = if amount == 0 {
        None
    } else {
        let resource = tanks.resource(host, 0)?;
        let fluid = match resource.fluid() {
            FluidIdentity::Resolved(key) => key.id(&*host),
            FluidIdentity::Unresolved(fluid) => fluid.id(&*host),
            _ => return Some(false),
        };
        Some((fluid, amount))
    };
    let mov = accumulation::accumulator_bucket_move(
        &held,
        tank.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
    );
    let (fluid, fill, to) = match mov {
        AccBucketMove::Fill(fluid) => (fluid, true, accumulation::EMPTY_BUCKET),
        AccBucketMove::Drain(fluid) => (
            fluid,
            false,
            if fluid == accumulation::WATER {
                accumulation::WATER_BUCKET
            } else if fluid == accumulation::LAVA {
                accumulation::LAVA_BUCKET
            } else {
                accumulation::SAL_BUCKET
            },
        ),
        AccBucketMove::Refused => return Some(false),
    };
    let hand = ItemPlace::PlayerHand {
        player: event.click.player,
        hand: event.click.hand,
    };
    let swapped = host.transaction(|host, tx| {
        let key = host.fluid_key(fluid).ok_or(())?;
        let resource = FluidResource::of(&FluidStack::new(key, 1));
        let moved = if fill {
            tanks.insert(host, tx, 0, &resource, accumulation::BUCKET_MB)
        } else {
            tanks.extract(host, tx, 0, &resource, accumulation::BUCKET_MB)
        };
        if moved < accumulation::BUCKET_MB {
            return Err(());
        }
        let to_key = item_key(host, to).ok_or(())?;
        let to_stack = ItemStack::new(to_key, 1).ok_or(())?;
        if hand.exchange(host, tx, &ItemResource::of(&to_stack), 1) < 1 {
            return Err(());
        }
        Ok::<(), ()>(())
    });
    Some(swapped.is_ok())
}

/// The accumulator on an empty hand: sneak voids its evaporant tank
/// (upstream's shared `OneTankFluidHandlerBehaviour` runs before the item
/// handler), otherwise take the solute back
/// (`OneSlotItemHandlerBehaviour`).
pub fn accumulator_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    if event.click.stack.is_none_or(|stack| stack.count() == 0)
        && tank_void_claimed(host, event, ACCUMULATOR)
    {
        return Some(InteractionResult::Success);
    }
    take_from(host, event.click, ACCUMULATOR, &ACC_TAKE)
}

/// `SalAmmoniacTankBlock.useItemOn` with an item, through upstream's
/// fluid-only handler: a bucket goes into the tank (any fluid, whole
/// buckets), any other fluid container through the engine's `FluidUtil`
/// interaction, and anything else passes (the tank has no item handler).
pub fn tank_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    let entity = host.block_entity(level, pos)?;
    if !is_kind(&*host, entity, SAL_TANK) {
        return None;
    }
    if let Some(done) = tank_bucket_click(host, event, level, pos) {
        if done {
            remember_insert(host, level);
        }
        return Some(InteractionResult::Success);
    }
    if let Some(player) = host.player(event.click.player) {
        let side = Direction::ALL
            .into_iter()
            .find(|direction| direction.normal() == event.click.hit.face);
        if fluid_util::interact_with_fluid_handler(host, player, event.click.hand, level, pos, side)
        {
            remember_insert(host, level);
            return Some(InteractionResult::Success);
        }
    }
    None
}

/// A bucket click on the tank: `Some(moved)` when the held stack is a
/// bucket (the click is the tank's), `None` for any other held item.
fn tank_bucket_click(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<bool> {
    let stack = event.click.stack?;
    let held = stack.item().id(&*host);
    if held != accumulation::WATER_BUCKET
        && held != accumulation::LAVA_BUCKET
        && held != accumulation::SAL_BUCKET
        && held != accumulation::EMPTY_BUCKET
    {
        return None;
    }
    let side = Direction::ALL
        .into_iter()
        .find(|direction| direction.normal() == event.click.hit.face);
    let tanks = level.capability(host, &FLUIDS, pos, side)?;
    let amount = tanks.amount(host, 0);
    let tank = if amount == 0 {
        None
    } else {
        let resource = tanks.resource(host, 0)?;
        let fluid = match resource.fluid() {
            FluidIdentity::Resolved(key) => key.id(&*host),
            FluidIdentity::Unresolved(fluid) => fluid.id(&*host),
            _ => return Some(false),
        };
        Some((fluid, amount))
    };
    let mov = accumulation::tank_click_move(
        Some(&held),
        false,
        tank.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
    );
    let (fluid, fill, to) = match mov {
        accumulation::TankBucketMove::Fill(fluid) => (fluid, true, accumulation::EMPTY_BUCKET),
        accumulation::TankBucketMove::Drain(fluid) => (
            fluid,
            false,
            if fluid == accumulation::WATER {
                accumulation::WATER_BUCKET
            } else if fluid == accumulation::LAVA {
                accumulation::LAVA_BUCKET
            } else {
                accumulation::SAL_BUCKET
            },
        ),
        accumulation::TankBucketMove::VoidAll | accumulation::TankBucketMove::Refused => {
            return Some(false);
        }
    };
    let hand = ItemPlace::PlayerHand {
        player: event.click.player,
        hand: event.click.hand,
    };
    let swapped = host.transaction(|host, tx| {
        let key = host.fluid_key(fluid).ok_or(())?;
        let resource = FluidResource::of(&FluidStack::new(key, 1));
        let moved = if fill {
            tanks.insert(host, tx, 0, &resource, accumulation::BUCKET_MB)
        } else {
            tanks.extract(host, tx, 0, &resource, accumulation::BUCKET_MB)
        };
        if moved < accumulation::BUCKET_MB {
            return Err(());
        }
        let to_key = item_key(host, to).ok_or(())?;
        let to_stack = ItemStack::new(to_key, 1).ok_or(())?;
        if hand.exchange(host, tx, &ItemResource::of(&to_stack), 1) < 1 {
            return Err(());
        }
        Ok::<(), ()>(())
    });
    Some(swapped.is_ok())
}

/// The tank on an empty hand: sneak voids the tank (`OneTankFluidHandler
/// Behaviour`); a plain empty hand does nothing — the tank holds no items
/// to take back.
pub fn tank_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    if event.click.stack.is_some_and(|stack| stack.count() > 0) {
        return None;
    }
    if tank_void_claimed(host, event, SAL_TANK) {
        return Some(InteractionResult::Success);
    }
    None
}

/// Whether this empty-hand sneak click voids the tank at the click's
/// block: the block is `id`, the player is sneaking, and the shared pure
/// rule (`tank_click_move` on an empty hand) says void. On a claim the
/// tank drains whole in one transaction and the tick is remembered, so
/// a programmatic click's second use in the same tick does not void
/// again (the vat toggle's guard).
fn tank_void_claimed(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
    id: &str,
) -> bool {
    let Some(level) = host.level(event.click.dimension.key().id()) else {
        return false;
    };
    let pos = event.click.pos;
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    if !is_kind(&*host, entity, id) {
        return false;
    }
    if LAST_INSERT_TICK.load(Ordering::Relaxed) == level.game_time(&*host).unwrap_or(0) {
        return false;
    }
    let sneaking = host
        .player(event.click.player)
        .and_then(|player| player.is_secondary_use_active(&*host))
        .unwrap_or(false);
    if !sneaking {
        return false;
    }
    let data = entity.data(&*host).unwrap_or_else(Compound::new);
    let tank = read_solvent(&data);
    if accumulation::tank_click_move(
        None,
        true,
        tank.as_ref().map(|(fluid, mb)| (fluid.as_str(), *mb)),
    ) != accumulation::TankBucketMove::VoidAll
    {
        return false;
    }
    remember_insert(host, level);
    void_tank(host, level, pos)
}

/// Drain the whole first tank at `pos` (`drain(Integer.MAX_VALUE)`
/// upstream): whatever it holds goes, in one transaction.
fn void_tank(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(tanks) = level.capability(host, &FLUIDS, pos, None) else {
        return false;
    };
    let Some(resource) = tanks.resource(host, 0) else {
        return false;
    };
    let amount = tanks.amount(host, 0);
    if amount == 0 {
        return false;
    }
    host.transaction(|host, tx| Ok::<u32, ()>(tanks.extract(host, tx, 0, &resource, amount)))
        .is_ok_and(|moved| moved > 0)
}

/// The incubator with an item in hand: upstream's output is a take-only
/// wrapper (`PreventInsertWrapper`), so nothing inserts — the click passes.
pub fn incubator_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    if held_is_caloric(&*host, event) {
        return link_caloric(host, event);
    }
    None
}

/// The incubator on an empty hand: take the result
/// (`OneSlotItemHandlerBehaviour` on the output inventory).
pub fn incubator_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    take_from(host, event.click, INCUBATOR, &INCUBATOR_TAKE)
}

/// A vessel with an item in hand: into its one slot, onto a stack of the same
/// item (`OneSlotItemHandlerBehaviour`). Upstream's slot also refuses items
/// outside the vessel's tag; the port lets any item in and lets the tick
/// decide, as the oven's input does (deviation 3 in `notes.md`): the click
/// also runs where the engine's item tags do not answer, and a tag-gated
/// insert would refuse every valid fill there.
pub fn mercury_vessel_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    insert_into_input(host, event, MERCURY_VESSEL)
}

pub fn salt_vessel_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    insert_into_input(host, event, SALT_VESSEL)
}

pub fn sulfur_vessel_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    insert_into_input(host, event, SULFUR_VESSEL)
}

/// A vessel on an empty hand: take its held item back.
pub fn mercury_vessel_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    take_from(host, event.click, MERCURY_VESSEL, &BRAZIER_TAKE)
}

pub fn salt_vessel_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    take_from(host, event.click, SALT_VESSEL, &BRAZIER_TAKE)
}

pub fn sulfur_vessel_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    take_from(host, event.click, SULFUR_VESSEL, &BRAZIER_TAKE)
}

/// A source pedestal with an item in hand: the emitter item links it (see
/// [`link_pedestal`]); any other item goes into its one slot, onto a stack
/// of the same item. Upstream's slot also refuses items outside the
/// sulfurs-and-niters tag; the port lets any item in and lets the tick
/// decide, as the oven's input does (deviation 3 in `notes.md`).
pub fn source_pedestal_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    if held_is_emitter(&*host, event) {
        return link_pedestal(host, event, PedestalKind::Source);
    }
    insert_into_input(host, event, SOURCE_PEDESTAL)
}

pub fn target_pedestal_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    if held_is_emitter(&*host, event) {
        return link_pedestal(host, event, PedestalKind::Target);
    }
    insert_into_input(host, event, TARGET_PEDESTAL)
}

/// The result pedestal with an item in hand: the emitter item links it;
/// anything else refuses (upstream's take-only wrapper).
pub fn result_pedestal_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    if held_is_emitter(&*host, event) {
        return link_pedestal(host, event, PedestalKind::Result);
    }
    None
}

/// A pedestal on an empty hand: take its held item back.
pub fn source_pedestal_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    take_from(host, event.click, SOURCE_PEDESTAL, &BRAZIER_TAKE)
}

pub fn target_pedestal_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    take_from(host, event.click, TARGET_PEDESTAL, &BRAZIER_TAKE)
}

pub fn result_pedestal_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    take_from(host, event.click, RESULT_PEDESTAL, &INCUBATOR_TAKE)
}

/// The emitter with an item in hand does nothing (upstream shows its status
/// on a placed-emitter right-click; the link clicks live on the pedestals).
pub fn emitter_use_item_on(
    _host: &mut dyn ServerHost,
    _event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    None
}

/// The emitter on an empty hand: its link status, as text (upstream's
/// outline popup has no port-side stand-in; `/theurgy info` reads more).
pub fn emitter_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    if event.click.stack.is_some_and(|stack| stack.count() > 0) {
        return None;
    }
    let level = host.level(event.click.dimension.key().id())?;
    let pos = event.click.pos;
    let entity = host.block_entity(level, pos)?;
    if !is_kind(&*host, entity, EMITTER) {
        return None;
    }
    let data = entity.data(&*host).unwrap_or_default();
    let links = read_links(&data);
    feedback(
        host,
        format!(
            "Sulfuric Flux Emitter at {pos:?}: {} source pedestal(s), target {}, result {}, mercury flux {}, progress {}/{}",
            links.sources.len(),
            if links.target.is_some() {
                "linked"
            } else {
                "none"
            },
            if links.result.is_some() {
                "linked"
            } else {
                "none"
            },
            read_int(&data, KEY_FLUX).max(0),
            read_int(&data, KEY_PROGRESS),
            read_int(&data, KEY_TOTAL),
        ),
    );
    Some(InteractionResult::Success)
}

/// The catalyst with an item in hand: into its one slot (a mercury shard or
/// crystal converts; anything else waits, as the oven's input does).
pub fn catalyst_use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    insert_into_input(host, event, CATALYST)
}

/// The catalyst on an empty hand: take its held item back.
pub fn catalyst_use_without_item(
    host: &mut dyn ServerHost,
    event: &mut UseWithoutItemEvent<'_>,
) -> Option<InteractionResult> {
    take_from(host, event.click, CATALYST, &BRAZIER_TAKE)
}

// ---------------------------------------------------------------------------
// The readouts
// ---------------------------------------------------------------------------

/// The bodies of `/theurgy info|recipe|recipes` (`Hooks::run_mod_command`).
pub fn run_command(host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
    if event.cancelled || !is_theurgy(&event.command.literals) {
        return Flow::Continue;
    }
    match event.command.literals.get(1).map(String::as_str) {
        Some("info") => {
            let Some(pos) = info_position(&event.command.arguments) else {
                feedback(host, "usage: /theurgy info <x> <y> <z>");
                return Flow::Cancel;
            };
            let level = event
                .command
                .dimension
                .id(&*host)
                .and_then(|id| host.level(&id));
            // The readout names the apparatus's slots and counts: gate it like a
            // reach, so another player's apparatus is not read from afar.
            if let Some(level) = level
                && !may_read(&*host, event.source, level, pos)
            {
                feedback(
                    host,
                    format!(
                        "You must be an operator or within {:.0} blocks of the apparatus.",
                        runtime::INSPECT_RANGE
                    ),
                );
                return Flow::Cancel;
            }
            let line = match level {
                Some(level) => readout(host, level, pos),
                None => format!("{pos:?} is not a mod block entity."),
            };
            feedback(host, line);
            Flow::Cancel
        }
        Some("recipe") => {
            let Some(CommandArgumentValue::Item(stack)) = event.command.argument("item").cloned()
            else {
                feedback(host, "usage: /theurgy recipe <item>");
                return Flow::Cancel;
            };
            let item = stack.item().id(&*host);
            let recipe = {
                let host_ref: &dyn Host = &*host;
                let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
                runtime::recipe_for(&item, &in_tag)
            };
            let distillation = {
                let host_ref: &dyn Host = &*host;
                let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
                distillation::recipe_for_distillation(&item, &in_tag)
            };
            let liquefaction = {
                let host_ref: &dyn Host = &*host;
                let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
                liquefaction::recipe_for_liquefaction(&item, &in_tag)
            };
            let fermentation = {
                let host_ref: &dyn Host = &*host;
                let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
                fermentation::recipe_for_fermentation_item(&item, &in_tag)
            };
            let digestion = {
                let host_ref: &dyn Host = &*host;
                let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
                digestion::recipe_for_digestion_item(&item, &in_tag)
            };
            let incubation = {
                let host_ref: &dyn Host = &*host;
                let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
                incubation::recipe_for_incubation_item(&item, &in_tag)
            };
            let reformation = {
                let host_ref: &dyn Host = &*host;
                let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
                reformation::recipe_for_reformation_item(&item, &in_tag)
            };
            let accumulation = {
                let host_ref: &dyn Host = &*host;
                let in_tag = |item: &str, tag: &str| in_item_tag(host_ref, item, tag);
                accumulation::recipe_for_accumulation_item(&item, &in_tag)
            };
            feedback(
                host,
                match recipe {
                    Some(recipe) => format!(
                        "{item} calcines to {} x{} for {} of it in {} ticks.",
                        recipe.output, recipe.output_count, recipe.count, recipe.time
                    ),
                    None => match distillation {
                        Some(recipe) => format!(
                            "{item} distills to {} x{} for {} of it in {} ticks.",
                            recipe.output, recipe.output_count, recipe.count, recipe.time
                        ),
                        None => match liquefaction {
                            Some(recipe) => format!(
                                "{item} liquefies to {} x{} for 1 of it and {} mB of {} in {} ticks.",
                                recipe.output,
                                recipe.output_count,
                                recipe.solvent_mb,
                                liquefaction::SAL_AMMONIAC,
                                recipe.time
                            ),
                            None => match fermentation {
                                Some(recipe) => format!(
                                    "{item} ferments with {} and {} in {} mB of {} to {} x{} in {} ticks.",
                                    fermentation::ingredient_name(&recipe.first),
                                    fermentation::ingredient_name(&recipe.second),
                                    recipe.fluid_mb,
                                    recipe.fluid,
                                    recipe.output,
                                    recipe.output_count,
                                    recipe.time
                                ),
                                None => match digestion {
                                    Some(recipe) => {
                                        let ingredients = recipe
                                            .ingredients
                                            .iter()
                                            .map(|sized| {
                                                format!(
                                                    "{}x {}",
                                                    sized.count,
                                                    digestion::ingredient_name(&sized.ingredient)
                                                )
                                            })
                                            .collect::<Vec<_>>()
                                            .join(", ");
                                        format!(
                                            "{item} digests {ingredients} in {} mB of {} to {} x{} in {} ticks.",
                                            recipe.fluid_mb,
                                            recipe.fluid,
                                            recipe.output,
                                            recipe.output_count,
                                            recipe.time
                                        )
                                    }
                                    None => match incubation {
                                        Some(recipe) => format!(
                                            "{item} incubates {} with {} and {} to {} x{} in {} ticks.",
                                            incubation::ingredient_name(&recipe.mercury),
                                            incubation::ingredient_name(&recipe.salt),
                                            incubation::ingredient_name(&recipe.sulfur),
                                            recipe.output,
                                            recipe.output_count,
                                            recipe.time
                                        ),
                                        None => match reformation {
                                            Some(recipe) => {
                                                let sources = recipe
                                                    .sources
                                                    .iter()
                                                    .map(|sized| {
                                                        format!(
                                                            "{}x {}",
                                                            sized.count,
                                                            reformation::ingredient_name(
                                                                &sized.ingredient
                                                            )
                                                        )
                                                    })
                                                    .collect::<Vec<_>>()
                                                    .join(", ");
                                                format!(
                                                    "{item} reforms {sources} in the presence of {} to {} x{} for {} mercury flux in {} ticks.",
                                                    reformation::ingredient_name(&recipe.target),
                                                    recipe.output,
                                                    recipe.output_count,
                                                    recipe.mercury_flux,
                                                    recipe.time
                                                )
                                            }
                                            None => match accumulation {
                                                Some(recipe) => match recipe.evaporant {
                                                    Some((fluid, mb)) => format!(
                                                        "{item} accumulates {} mB of {} from {} mB of {} in {} ticks.",
                                                        recipe.result_mb,
                                                        recipe.result,
                                                        mb,
                                                        fluid,
                                                        recipe.time
                                                    ),
                                                    None => format!(
                                                        "{item} accumulates {} mB of {} in {} ticks.",
                                                        recipe.result_mb,
                                                        recipe.result,
                                                        recipe.time
                                                    ),
                                                },
                                                None => format!(
                                                    "{item} has no calcination, distillation, liquefaction, fermentation, digestion, incubation, reformation or accumulation recipe."
                                                ),
                                            },
                                        },
                                    },
                                },
                            },
                        },
                    },
                },
            );
            Flow::Cancel
        }
        Some("recipes") => {
            let total = runtime::RECIPES.len();
            let tags = runtime::RECIPES
                .iter()
                .filter(|recipe| matches!(recipe.input, Ingredient::Tag(_)))
                .count();
            let dist_total = distillation::DISTILLATION_RECIPES.len();
            let dist_tags = distillation::DISTILLATION_RECIPES
                .iter()
                .filter(|recipe| matches!(recipe.input, Ingredient::Tag(_)))
                .count();
            let liq_total = liquefaction::LIQUEFACTION_RECIPES.len();
            let liq_tags = liquefaction::LIQUEFACTION_RECIPES
                .iter()
                .filter(|recipe| matches!(recipe.input, Ingredient::Tag(_)))
                .count();
            let ferm_total = fermentation::FERMENTATION_RECIPES.len();
            let ferm_tags = fermentation::FERMENTATION_RECIPES
                .iter()
                .filter(|recipe| {
                    matches!(recipe.first, Ingredient::Tag(_))
                        || matches!(recipe.second, Ingredient::Tag(_))
                })
                .count();
            let dig_total = digestion::DIGESTION_RECIPES.len();
            let dig_tags = digestion::DIGESTION_RECIPES
                .iter()
                .filter(|recipe| {
                    recipe
                        .ingredients
                        .iter()
                        .any(|sized| matches!(sized.ingredient, Ingredient::Tag(_)))
                })
                .count();
            let inc_total = incubation::INCUBATION_RECIPES.len();
            let inc_live = incubation::INCUBATION_RECIPES
                .iter()
                .filter(|recipe| !recipe.output.is_empty())
                .count();
            let ref_total = reformation::REFORMATION_RECIPES.len();
            let acc_total = accumulation::ACCUMULATION_RECIPES.len();
            feedback(
                host,
                format!(
                    "{total} calcination recipes loaded, {tags} of them by tag; {dist_total} distillation recipes loaded, {dist_tags} of them by tag; {liq_total} liquefaction recipes loaded, {liq_tags} of them by tag; {ferm_total} fermentation recipes loaded, {ferm_tags} of them by tag pair; {dig_total} digestion recipes loaded, {dig_tags} of them by tag; {inc_total} incubation recipes loaded, {inc_live} of them live; {ref_total} reformation recipes loaded; {acc_total} accumulation recipes loaded."
                ),
            );
            Flow::Cancel
        }
        Some("rod") => {
            // The held rod's attunement and last search: upstream shows
            // these in the item's tooltip (linked_to / last_result), which
            // has no port surface a harness can read, so the readout is a
            // command like `/theurgy info` (recorded deviation).
            let line = match event.source {
                CommandSource::Player { player, .. } => rod_readout(host, *player),
                _ => "usage: /theurgy rod (held by a player)".to_string(),
            };
            feedback(host, line);
            Flow::Cancel
        }
        Some("filter") => {
            // Configure the held list filter by command (the GUI upstream
            // opens has no harness-readable port surface; recorded
            // deviation in the filters section above).
            let sub = event
                .command
                .literals
                .get(2)
                .map(String::as_str)
                .unwrap_or("");
            let line = match event.source {
                CommandSource::Player { player, .. } => {
                    filter_command_line(host, *player, sub, event)
                }
                _ => "usage: /theurgy filter ... (held by a player)".to_string(),
            };
            feedback(host, line);
            Flow::Cancel
        }
        Some("wand") => {
            // Configure the held wand by command (scroll mode-switching
            // has no harness-readable port surface; recorded deviation).
            let sub = event
                .command
                .literals
                .get(2)
                .map(String::as_str)
                .unwrap_or("");
            let line = match event.source {
                CommandSource::Player { player, .. } => {
                    wand_command_line(host, *player, sub, event)
                }
                _ => "usage: /theurgy wand ... (held by a player)".to_string(),
            };
            feedback(host, line);
            Flow::Cancel
        }
        _ => {
            feedback(host, "usage: /theurgy info|recipe|recipes|rod|wand ...");
            Flow::Cancel
        }
    }
}

/// Whether this command source may read the apparatus at `pos`: an operator,
/// or a player in the same level within [`runtime::INSPECT_RANGE`] of the block.
fn may_read(host: &dyn ServerHost, source: &CommandSource, level: LevelRef, pos: [i32; 3]) -> bool {
    let op = source.permission().level() >= LEVEL_ADMINS;
    match source {
        CommandSource::Player { player, .. } => {
            let same_level = player.level(host) == Some(level);
            let distance = player
                .entity()
                .position(host)
                .map(|at| {
                    let block = [
                        f64::from(pos[0]) + 0.5,
                        f64::from(pos[1]) + 0.5,
                        f64::from(pos[2]) + 0.5,
                    ];
                    (0..3)
                        .map(|axis| (at[axis] - block[axis]).powi(2))
                        .sum::<f64>()
                        .sqrt()
                })
                .unwrap_or(f64::MAX);
            may_inspect(op, same_level, distance)
        }
        _ => op,
    }
}

/// A block's state, as `/theurgy info` prints it.
fn readout(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> String {
    let Some(entity) = host.block_entity(level, pos) else {
        return format!("{pos:?} is not a mod block entity.");
    };
    let lit = level
        .block_property(&*host, pos, "lit")
        .unwrap_or_else(|| "?".to_owned());
    let kind = entity.kind(&*host).map(|kind| kind.id(&*host));
    let data = entity.data(&*host).unwrap_or_else(Compound::new);
    match kind.as_deref() {
        Some(OVEN) => {
            let input = entity.item_slot(&*host, INPUT as u32).ok().flatten();
            let output = entity.item_slot(&*host, OUTPUT as u32).ok().flatten();
            format!(
                "Calcination Oven at {pos:?}: lit={lit}, input {}, output {}, progress {}/{}, heatCache {}, t={}",
                slot_text(&*host, input.as_ref()),
                slot_text(&*host, output.as_ref()),
                read_int(&data, KEY_PROGRESS),
                read_int(&data, KEY_TOTAL),
                read_int(&data, KEY_HEAT),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(DISTILLER) => {
            let input = entity.item_slot(&*host, INPUT as u32).ok().flatten();
            let output = entity.item_slot(&*host, OUTPUT as u32).ok().flatten();
            format!(
                "Mercury Distiller at {pos:?}: lit={lit}, input {}, output {}, progress {}/{}, heatCache {}, t={}",
                slot_text(&*host, input.as_ref()),
                slot_text(&*host, output.as_ref()),
                read_int(&data, KEY_PROGRESS),
                read_int(&data, KEY_TOTAL),
                read_int(&data, KEY_HEAT),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(CAULDRON) => {
            let input = entity.item_slot(&*host, INPUT as u32).ok().flatten();
            let output = entity.item_slot(&*host, OUTPUT as u32).ok().flatten();
            let solvent = match read_solvent(&data) {
                Some((fluid, mb)) => format!("{fluid} x{mb}"),
                None => "empty".to_owned(),
            };
            format!(
                "Liquefaction Cauldron at {pos:?}: lit={lit}, input {}, output {}, solvent {}, progress {}/{}, heatCache {}, t={}",
                slot_text(&*host, input.as_ref()),
                slot_text(&*host, output.as_ref()),
                solvent,
                read_int(&data, KEY_PROGRESS),
                read_int(&data, KEY_TOTAL),
                read_int(&data, KEY_HEAT),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(VAT) => {
            let slot = |n: u32| entity.item_slot(&*host, n).ok().flatten();
            let solvent = match read_solvent(&data) {
                Some((fluid, mb)) => format!("{fluid} x{mb}"),
                None => "empty".to_owned(),
            };
            format!(
                "Fermentation Vat at {pos:?}: open={}, input {}, input2 {}, input3 {}, output {}, solvent {}, progress {}/{}, t={}",
                level
                    .block_property(&*host, pos, "open")
                    .unwrap_or_else(|| "?".to_owned()),
                slot_text(&*host, slot(0).as_ref()),
                slot_text(&*host, slot(1).as_ref()),
                slot_text(&*host, slot(2).as_ref()),
                slot_text(&*host, slot(VAT_OUTPUT as u32).as_ref()),
                solvent,
                read_int(&data, KEY_PROGRESS),
                read_int(&data, KEY_TOTAL),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(DIGESTION_VAT) => {
            let slot = |n: u32| entity.item_slot(&*host, n).ok().flatten();
            let solvent = match read_solvent(&data) {
                Some((fluid, mb)) => format!("{fluid} x{mb}"),
                None => "empty".to_owned(),
            };
            format!(
                "Digestion Vat at {pos:?}: open={}, input {}, input2 {}, input3 {}, output {}, solvent {}, progress {}/{}, t={}",
                level
                    .block_property(&*host, pos, "open")
                    .unwrap_or_else(|| "?".to_owned()),
                slot_text(&*host, slot(0).as_ref()),
                slot_text(&*host, slot(1).as_ref()),
                slot_text(&*host, slot(2).as_ref()),
                slot_text(&*host, slot(VAT_OUTPUT as u32).as_ref()),
                solvent,
                read_int(&data, KEY_PROGRESS),
                read_int(&data, KEY_TOTAL),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(INCUBATOR) => {
            let vessels = scan_vessels(host, level, pos);
            let vessel_text = |view: &Option<VesselView>| match view {
                Some(view) => match view.item.as_ref() {
                    Some((id, count)) => format!("{id} x{count}"),
                    None => "empty".to_owned(),
                },
                None => "none".to_owned(),
            };
            let output = entity.item_slot(&*host, 0).ok().flatten();
            format!(
                "Incubator at {pos:?}: mercury {}, salt {}, sulfur {}, output {}, progress {}/{}, heatCache {}, t={}",
                vessel_text(&vessels[0]),
                vessel_text(&vessels[1]),
                vessel_text(&vessels[2]),
                slot_text(&*host, output.as_ref()),
                read_int(&data, KEY_PROGRESS),
                read_int(&data, KEY_TOTAL),
                read_int(&data, KEY_HEAT),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(MERCURY_VESSEL) => {
            let input = entity.item_slot(&*host, 0).ok().flatten();
            format!(
                "Incubator Mercury Vessel at {pos:?}: input {}, t={}",
                slot_text(&*host, input.as_ref()),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(SALT_VESSEL) => {
            let input = entity.item_slot(&*host, 0).ok().flatten();
            format!(
                "Incubator Salt Vessel at {pos:?}: input {}, t={}",
                slot_text(&*host, input.as_ref()),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(SULFUR_VESSEL) => {
            let input = entity.item_slot(&*host, 0).ok().flatten();
            format!(
                "Incubator Sulfur Vessel at {pos:?}: input {}, t={}",
                slot_text(&*host, input.as_ref()),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(EMITTER) => {
            let links = read_links(&data);
            let mut held = |at: Option<[i32; 3]>, kind: &str| match at {
                Some(at) => match pedestal_view(host, level, at, kind) {
                    Some(view) => match view.item {
                        Some((id, count)) => format!("{id} x{count}"),
                        None => "empty".to_owned(),
                    },
                    None => "none".to_owned(),
                },
                None => "none".to_owned(),
            };
            format!(
                "Sulfuric Flux Emitter at {pos:?}: flux {}, sources {}, target {}, result {}, progress {}/{}, t={}",
                read_int(&data, KEY_FLUX).max(0),
                links.sources.len(),
                held(links.target, TARGET_PEDESTAL),
                held(links.result, RESULT_PEDESTAL),
                read_int(&data, KEY_PROGRESS),
                read_int(&data, KEY_TOTAL),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(CALORIC_EMITTER) => {
            let target = match read_caloric_target(&data) {
                Some(at) => format!("{at:?}"),
                None => "empty".to_owned(),
            };
            format!(
                "Caloric Flux Emitter at {pos:?}: flux {}, target {target}, enabled {}, t={}",
                read_int(&data, KEY_FLUX).max(0),
                !level.has_neighbor_signal(&*host, pos),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(CATALYST) => {
            let input = entity.item_slot(&*host, 0).ok().flatten();
            format!(
                "Mercury Catalyst at {pos:?}: input {}, flux {}, converting {}, t={}",
                slot_text(&*host, input.as_ref()),
                read_int(&data, KEY_FLUX).max(0),
                read_int(&data, KEY_TO_CONVERT).max(0),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(SOURCE_PEDESTAL) => {
            let input = entity.item_slot(&*host, 0).ok().flatten();
            format!(
                "Reformation Source Pedestal at {pos:?}: input {}, t={}",
                slot_text(&*host, input.as_ref()),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(TARGET_PEDESTAL) => {
            let input = entity.item_slot(&*host, 0).ok().flatten();
            format!(
                "Reformation Target Pedestal at {pos:?}: input {}, t={}",
                slot_text(&*host, input.as_ref()),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(RESULT_PEDESTAL) => {
            let output = entity.item_slot(&*host, 0).ok().flatten();
            format!(
                "Reformation Result Pedestal at {pos:?}: output {}, t={}",
                slot_text(&*host, output.as_ref()),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(ACCUMULATOR) => {
            let solute = entity.item_slot(&*host, 0).ok().flatten();
            let fluid = match read_solvent(&data) {
                Some((fluid, mb)) => format!("{fluid} x{mb}"),
                None => "empty".to_owned(),
            };
            format!(
                "Sal Ammoniac Accumulator at {pos:?}: solute {}, fluid {}, progress {}/{}, t={}",
                slot_text(&*host, solute.as_ref()),
                fluid,
                read_int(&data, KEY_PROGRESS),
                read_int(&data, KEY_TOTAL),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(SAL_TANK) => {
            let fluid = match read_solvent(&data) {
                Some((fluid, mb)) => format!("{fluid} x{mb}"),
                None => "empty".to_owned(),
            };
            format!(
                "Sal Ammoniac Tank at {pos:?}: fluid {}, t={}",
                fluid,
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(CONNECTOR_NODE) => {
            format!(
                "Mercurial Connection Node at {pos:?}: wires {}, facing {}, t={}",
                read_wires(&data).len(),
                node_facing(&*host, level, pos).as_str(),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(FLUID_EXTRACTOR) => {
            let config = leaf_config_of(&data);
            let target = fluid_target_text(host, level, pos, config);
            format!(
                "Mercurial Fluid Extractor at {pos:?}: target {target}, wires {}, inserters {}, filter {}, freq {}, enabled {}, dir {}, facing {}, t={}",
                read_wires(&data).len(),
                reachable_nodes(&*host, level, pos, FLUID_INSERTER).len(),
                applied_filter_of(&data).summary(),
                config.frequency,
                config.enabled,
                config
                    .direction_override
                    .map_or("none", wand::direction_name),
                node_facing(&*host, level, pos).as_str(),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(FLUID_INSERTER) => {
            let config = leaf_config_of(&data);
            let target = fluid_target_text(host, level, pos, config);
            format!(
                "Mercurial Fluid Inserter at {pos:?}: target {target}, wires {}, extractors {}, filter {}, freq {}, enabled {}, dir {}, facing {}, t={}",
                read_wires(&data).len(),
                reachable_nodes(&*host, level, pos, FLUID_EXTRACTOR).len(),
                applied_filter_of(&data).summary(),
                config.frequency,
                config.enabled,
                config
                    .direction_override
                    .map_or("none", wand::direction_name),
                node_facing(&*host, level, pos).as_str(),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(ITEM_EXTRACTOR) => {
            let config = leaf_config_of(&data);
            let target = item_target_text(host, level, pos, config);
            format!(
                "Mercurial Item Extractor at {pos:?}: target {target}, wires {}, inserters {}, filter {}, freq {}, enabled {}, dir {}, facing {}, t={}",
                read_wires(&data).len(),
                reachable_nodes(&*host, level, pos, ITEM_INSERTER).len(),
                applied_filter_of(&data).summary(),
                config.frequency,
                config.enabled,
                config
                    .direction_override
                    .map_or("none", wand::direction_name),
                node_facing(&*host, level, pos).as_str(),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(ITEM_INSERTER) => {
            let config = leaf_config_of(&data);
            let target = item_target_text(host, level, pos, config);
            format!(
                "Mercurial Item Inserter at {pos:?}: target {target}, wires {}, extractors {}, filter {}, freq {}, enabled {}, dir {}, facing {}, t={}",
                read_wires(&data).len(),
                reachable_nodes(&*host, level, pos, ITEM_EXTRACTOR).len(),
                applied_filter_of(&data).summary(),
                config.frequency,
                config.enabled,
                config
                    .direction_override
                    .map_or("none", wand::direction_name),
                node_facing(&*host, level, pos).as_str(),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(BRAZIER) => {
            let fuel = entity.item_slot(&*host, 0).ok().flatten();
            format!(
                "Pyromantic Brazier at {pos:?}: lit={lit}, fuel {}, remaining {} ticks, t={}",
                slot_text(&*host, fuel.as_ref()),
                read_int(&data, KEY_REMAINING),
                level.game_time(&*host).unwrap_or(0)
            )
        }
        Some(other) => format!("{pos:?} is a {other}, not a Theurgy apparatus."),
        None => format!("{pos:?} is not a mod block entity."),
    }
}

/// `"<item> x<count>"`, or `empty` for a slot that holds nothing.
fn slot_text(host: &dyn Host, stack: Option<&ItemStack>) -> String {
    match stack {
        Some(stack) => format!("{} x{}", stack.item().id(host), stack.count()),
        None => "empty".to_owned(),
    }
}

fn feedback(host: &mut dyn ServerHost, line: impl Into<String>) {
    let _ = host.commands().feedback(Text::literal(line.into()));
}

// ---------------------------------------------------------------------------
// Heat, fuel and the hand
// ---------------------------------------------------------------------------

/// Upstream `HeatProvider` (`HeatProvider.java`): a block that can heat a
/// neighbouring heat consumer, asked by the consumer through the face it
/// reaches the provider on.
pub trait HeatProvider {
    /// `HeatProvider.isHot`.
    fn is_hot(&self, host: &mut dyn ServerHost) -> bool;
}

/// Upstream `HeatReceiver` (`HeatReceiver.java`): a heat consumer a provider
/// pushes heat into (`setHotUntil`), gated by its readiness
/// (`CraftingHeatReceiver.readyToReceive`).
pub trait HeatReceiver {
    /// `HeatReceiver.getIsHotUntil`.
    fn hot_until(&self, host: &mut dyn ServerHost) -> i64;
    /// `HeatReceiver.setHotUntil`: whether the write landed.
    fn set_hot_until(&self, host: &mut dyn ServerHost, until: i64) -> bool;
    /// `CraftingHeatReceiver.readyToReceive`.
    fn ready_to_receive(&self, host: &mut dyn ServerHost) -> bool;
}

/// The mod's heat-provider capability (`CapabilityRegistry.HEAT_PROVIDER`).
pub const HEAT_PROVIDER: CapabilityKey<dyn HeatProvider> =
    CapabilityKey::new(heat::HEAT_PROVIDER_NAME);
/// The mod's heat-receiver capability (`CapabilityRegistry.HEAT_RECEIVER`).
pub const HEAT_RECEIVER: CapabilityKey<dyn HeatReceiver> =
    CapabilityKey::new(heat::HEAT_RECEIVER_NAME);

/// The brazier's `HeatProvider`: hot while its `lit` state is true
/// (`PyromanticBrazierBlockEntity`: `() -> getBlockState().getValue(LIT)`).
struct BrazierHeat {
    at: BlockSide,
}

impl HeatProvider for BrazierHeat {
    fn is_hot(&self, host: &mut dyn ServerHost) -> bool {
        self.at
            .level
            .block_property(&*host, self.at.pos, "lit")
            .as_deref()
            == Some("true")
    }
}

/// A heat consumer's `HeatReceiver`, answered over its saved compound (the
/// `hotUntil` key) and the live slots its readiness rule reads.
struct ConsumerHeat {
    at: BlockSide,
}

impl HeatReceiver for ConsumerHeat {
    fn hot_until(&self, host: &mut dyn ServerHost) -> i64 {
        host.block_entity(self.at.level, self.at.pos)
            .and_then(|entity| entity.data(&*host))
            .map_or(0, |data| read_long(&data, KEY_HOT_UNTIL))
    }

    fn set_hot_until(&self, host: &mut dyn ServerHost, until: i64) -> bool {
        let Some(entity) = host.block_entity(self.at.level, self.at.pos) else {
            return false;
        };
        let mut patch = Compound::new();
        write_long(&mut patch, KEY_HOT_UNTIL, until);
        entity.merge_data(host, patch).is_ok()
    }

    fn ready_to_receive(&self, host: &mut dyn ServerHost) -> bool {
        let Some(kind) = host
            .block_entity(self.at.level, self.at.pos)
            .and_then(|entity| entity.kind(&*host))
            .map(|kind| kind.id(&*host))
        else {
            return false;
        };
        consumer_ready(host, self.at.level, self.at.pos, &kind)
    }
}

/// Whether any block next to `pos` answers the heat-provider capability hot
/// (`HeatConsumerBehaviour.hasHeatProvider`, asked of every side so a foreign
/// provider can attach anywhere; upstream asks only the block below).
fn heat_around(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    for facing in Facing::ALL {
        let (at, side) = heat::provider_at(pos, facing);
        let Some(provider) =
            level.capability(&mut *host, &HEAT_PROVIDER, at, Some(direction_of(side)))
        else {
            continue;
        };
        if provider.is_hot(&mut *host) {
            return true;
        }
    }
    false
}

/// One 20-tick heat sample (`HeatConsumerBehaviour.isHeated`): a hot
/// provider beside the consumer, or the consumer's own receiver hot-until
/// (the caloric emitter's push).
fn sampled_heat(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    hot_until: i64,
    now: u64,
) -> bool {
    heat::heated(
        heat_around(host, level, pos),
        hot_until,
        i64::try_from(now).unwrap_or(i64::MAX),
    )
}

/// The block's own `lit` state, written only when it changed (`native_set_block_property`, the
/// write that keeps the block entity).
fn set_lit(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], lit: bool) {
    let wanted = if lit { "true" } else { "false" };
    if level.block_property(&*host, pos, "lit").as_deref() != Some(wanted) {
        let _ = host.set_block_property(pos, "lit", wanted);
    }
}

/// `Item.getBurnTime`: the engine's cooking-fuel value, 0 for a non-fuel.
fn burn_time(host: &dyn Host, stack: &ItemStack) -> u32 {
    host.item_burn_time(stack.item()).unwrap_or(0).max(0) as u32
}

/// Consume one fuel item, honouring a crafting remainder (a lava bucket leaves its bucket), as
/// `PyromanticBrazierBlockEntity.tickServer` does.
fn take_one_fuel(host: &mut dyn ServerHost, entity: &mut ModBlockEntityView<'_>) {
    let Some(slot) = entity.items.first_mut() else {
        return;
    };
    let Some(stack) = slot else {
        return;
    };
    if stack.count() > 1 {
        let left = stack.count() - 1;
        let _ = stack.set_count(left);
        return;
    }
    *slot = host.item_crafting_remainder(stack);
}

/// An empty hand on the oven or the brazier: the first non-empty slot of `slots` goes to the
/// player, who is given nothing when they have no room (then the slot stays).
fn take_from(
    host: &mut dyn ServerHost,
    click: &BlockClick<'_>,
    id: &str,
    slots: &[usize],
) -> Option<InteractionResult> {
    // `use_without_item` also runs as the fall-through after `use_item_on` passed a held item
    // (`BlockState.useItemOn` returning TRY_WITH_EMPTY_HAND, the default), so the hand must be
    // empty for the take — the retired pin's `right_click_block` checked `game.held()`, and
    // without this a refused item would take the output instead of staying in the hand.
    if click.stack.is_some_and(|stack| stack.count() > 0) {
        return None;
    }
    let level = host.level(click.dimension.key().id())?;
    let pos = click.pos;
    let entity = host.block_entity(level, pos)?;
    if !is_kind(&*host, entity, id) {
        return None;
    }
    if LAST_INSERT_TICK.load(Ordering::Relaxed) == level.game_time(&*host).unwrap_or(0) {
        // The second use a programmatic click delivers in the insert's own tick.
        return None;
    }
    for &slot in slots {
        let Some(stack) = entity.item_slot(&*host, slot as u32).ok().flatten() else {
            continue;
        };
        let given = host.transaction(|host, tx| {
            let entity = host.block_entity(level, pos).ok_or(())?;
            // `Inventory.placeItemBackInInventory`: what does not fit is thrown to the player.
            let player = host.player(click.player).ok_or(())?;
            player.give_stack(host, stack.clone()).map_err(|_| ())?;
            entity
                .set_item_slot(host, tx, slot as u32, None)
                .map_err(|_| ())?;
            Ok::<(), ()>(())
        });
        if given.is_ok() {
            return Some(InteractionResult::Success);
        }
    }
    None
}

/// Give a stored stack back to the acting player and empty its slot, in one transaction.
fn give_back(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    slot: usize,
    stack: ItemStack,
    player: u128,
) -> Option<InteractionResult> {
    let given = host.transaction(|host, tx| {
        let entity = host.block_entity(level, pos).ok_or(())?;
        let actor = host.player(player).ok_or(())?;
        actor.give_stack(host, stack).map_err(|_| ())?;
        entity
            .set_item_slot(host, tx, slot as u32, None)
            .map_err(|_| ())?;
        Ok::<(), ()>(())
    });
    given.ok().map(|()| InteractionResult::Success)
}

fn remember_insert(host: &dyn Host, level: LevelRef) {
    LAST_INSERT_TICK.store(level.game_time(host).unwrap_or(0), Ordering::Relaxed);
}

// ---------------------------------------------------------------------------
// Handles and saved-compound reads
// ---------------------------------------------------------------------------

/// The level whose block entities the server ticks now. A block-entity tick is not told its
/// level; the level in place is the one being ticked.
fn level_in_place(host: &dyn ServerHost) -> Option<LevelRef> {
    host.levels()
        .list_levels()
        .into_iter()
        .find(|level| level.in_place(host))
}

/// Whether the block entity is the type `id` (`theurgy:<path>`).
fn is_kind(host: &dyn Host, entity: BlockEntityRef, id: &str) -> bool {
    entity.kind(host).is_some_and(|kind| kind.id(host) == id)
}

fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    host.item_key(&Identifier::parse(id).ok()?)
}

/// Whether `item` is a member of `tag`, through the engine's merged item tags. An unreadable
/// tag answers false, so the recipe stays inert rather than matching everything.
fn in_item_tag(host: &dyn Host, item: &str, tag: &str) -> bool {
    let Ok(item) = Identifier::parse(item) else {
        return false;
    };
    let Some(item) = host.item_key(&item) else {
        return false;
    };
    let Ok(tag) = Identifier::parse(tag) else {
        return false;
    };
    let Some(tag) = host.tags().key(&tag) else {
        return false;
    };
    host.tags().is_in_tag(item, tag).unwrap_or(false)
}

fn is_theurgy(literals: &[String]) -> bool {
    literals.first().is_some_and(|word| word == "theurgy")
}

/// The three integers `/theurgy info <x> <y> <z>` carries as one `block_pos`.
fn info_position(arguments: &[CommandArgument]) -> Option<[i32; 3]> {
    arguments
        .iter()
        .rev()
        .find(|entry| entry.name == "pos")
        .and_then(|entry| match &entry.value {
            CommandArgumentValue::BlockPos(pos) => Some(*pos),
            _ => None,
        })
}

/// An integer counter: `Int`, or the `Short`/`Byte` upstream wrote some of them as.
fn read_int(nbt: &Compound, key: &str) -> i32 {
    match nbt.get(&key.into()) {
        Some(Tag::Int(value)) => *value,
        Some(Tag::Short(value)) => i32::from(*value),
        Some(Tag::Byte(value)) => i32::from(*value),
        _ => 0,
    }
}

fn write_int(nbt: &mut Compound, key: &str, value: i32) {
    nbt.insert(key.into(), Tag::Int(value));
}

/// A game-tick counter (`DefaultHeatReceiver.isHotUntil` is a long tag
/// upstream); an int tag reads as its value, anything else as zero.
fn read_long(nbt: &Compound, key: &str) -> i64 {
    match nbt.get(&key.into()) {
        Some(Tag::Long(value)) => *value,
        Some(Tag::Int(value)) => i64::from(*value),
        Some(Tag::Short(value)) => i64::from(*value),
        Some(Tag::Byte(value)) => i64::from(*value),
        _ => 0,
    }
}

fn write_long(nbt: &mut Compound, key: &str, value: i64) {
    nbt.insert(key.into(), Tag::Long(value));
}

/// An item id the oven remembers between ticks (`onContentTypeChanged`), `""` for an empty
/// slot.
fn read_str(nbt: &Compound, key: &str) -> String {
    match nbt.get(&key.into()) {
        Some(Tag::String(value)) => value.to_string_lossy(),
        _ => String::new(),
    }
}

fn write_str(nbt: &mut Compound, key: &str, value: &str) {
    nbt.insert(key.into(), Tag::String(value.into()));
}

/// The solvent tank's contents (`fluid id, millibuckets`), as the fluid
/// declaration keeps them in the entity's saved `fluids` list — the shape the
/// engine's `horizon:fluids` handler reads and writes, so a bucket click and
/// this tick share one tank. `None` when the tank is empty or absent.
fn read_solvent(nbt: &Compound) -> Option<(String, u32)> {
    let Some(Tag::List(list)) = nbt.get(&"fluids".into()) else {
        return None;
    };
    let Some(Tag::Compound(entry)) = list.first() else {
        return None;
    };
    let fluid = match entry.get(&"Fluid".into()) {
        Some(Tag::String(fluid)) if fluid.to_string_lossy() != "minecraft:empty" => {
            fluid.to_string_lossy()
        }
        _ => return None,
    };
    let mb = match entry.get(&"Amount".into()) {
        Some(Tag::Int(amount)) if *amount > 0 => u32::try_from(*amount).ok()?,
        _ => return None,
    };
    Some((fluid, mb))
}

/// Write the solvent tank back in the declaration's `fluids` shape; `None`
/// empties it (the engine's own empty entry).
fn write_solvent(nbt: &mut Compound, solvent: Option<(&str, u32)>) {
    let (fluid, mb) = solvent.unwrap_or(("minecraft:empty", 0));
    let mut entry = Compound::new();
    entry.insert("Fluid".into(), Tag::String(fluid.into()));
    entry.insert(
        "Amount".into(),
        Tag::Int(i32::try_from(mb).unwrap_or(i32::MAX)),
    );
    nbt.insert("fluids".into(), Tag::List(vec![Tag::Compound(entry)]));
}

// ---------------------------------------------------------------------------
// Divination rods (0.2.16)
// ---------------------------------------------------------------------------

/// The rods' state key inside `minecraft:custom_data` (upstream keeps it in
/// typed components: linked block/tag, last position, distance bucket).
const ROD_STATE_KEY: &str = "theurgy_divination";
const ROD_CUSTOM_DATA: &str = "minecraft:custom_data";
const ROD_OFF_HAND_SLOT: u32 = 40;

/// Attach the rod Part to the nine rod items (declared in `declare`).
pub fn declare_rods(r: &mut dyn Registrar) {
    for rod in crate::divination::RODS {
        let key = r.item_key(rod.id);
        r.item_part(key, crate::DivinationRodPart);
    }
}

/// The stack's whole `minecraft:custom_data` compound, empty when none.
fn rod_custom_data_of(stack: &ItemStack) -> Compound {
    match stack
        .components()
        .and_then(|patch| patch.as_nbt().get(&ROD_CUSTOM_DATA.into()))
    {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::new(),
    }
}

/// The stack's divination state compound, empty when it carries none.
fn rod_data_of(stack: &ItemStack) -> Compound {
    match rod_custom_data_of(stack).get(&ROD_STATE_KEY.into()) {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::new(),
    }
}

/// Replace the stack's divination state under its own key, keeping every
/// other `custom_data` key and component.
fn write_rod_data(stack: &mut ItemStack, data: Compound) {
    let mut outer = rod_custom_data_of(stack);
    outer.insert(ROD_STATE_KEY.into(), Tag::Compound(data));
    let mut patch = Compound::new();
    patch.insert(ROD_CUSTOM_DATA.into(), Tag::Compound(outer));
    let _ = stack.apply_components(&patch);
}

fn rod_data_string(data: &Compound, key: &str) -> Option<String> {
    match data.get(&key.into()) {
        Some(Tag::String(value)) => Some(value.to_string_lossy()),
        _ => None,
    }
}

/// The rod's attunement as (linked block, linked tag), either possibly absent.
fn rod_link_of(stack: &ItemStack) -> (Option<String>, Option<String>) {
    let data = rod_data_of(stack);
    (
        rod_data_string(&data, "linked_block"),
        rod_data_string(&data, "linked_tag"),
    )
}

fn rod_pos_of(data: &Compound) -> Option<[i32; 3]> {
    let Some(Tag::List(items)) = data.get(&"pos".into()) else {
        return None;
    };
    let mut pos = [0i32; 3];
    for (slot, item) in pos.iter_mut().zip(items.iter()) {
        match item {
            Tag::Int(value) => *slot = *value,
            _ => return None,
        }
    }
    Some(pos)
}

/// The inventory slot a held stack occupies for `hand`.
fn rod_hand_slot(host: &dyn Host, player: PlayerRef, hand: Hand) -> Option<u32> {
    match hand {
        Hand::Main => player
            .selected_slot(host)
            .and_then(|selected| u32::try_from(selected).ok()),
        Hand::Off => Some(ROD_OFF_HAND_SLOT),
    }
}

/// Write `stack` (already mutated) back to the slot `hand` holds.
fn write_held(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: &ItemStack) -> bool {
    let Some(slot) = rod_hand_slot(&*host, player, hand) else {
        return false;
    };
    player
        .set_inventory_slot(&mut *host, slot, Some(stack.clone()))
        .is_ok()
}

/// Clone `stack`, apply `change` to its divination state, and write the
/// result back to the `hand` slot.
fn rewrite_held(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    stack: &ItemStack,
    change: impl FnOnce(&mut Compound),
) -> bool {
    let mut next = stack.clone();
    let mut data = rod_data_of(&next);
    change(&mut data);
    write_rod_data(&mut next, data);
    write_held(host, player, hand, &next)
}

/// Shift-click attunement (`DivinationRodItem.useOn`): the generic tiers
/// attune to the clicked block when the tier, allowed and disallowed tag
/// reads pass; pre-attuned rods refuse. Answering consumes the click.
pub fn rod_use_on(
    host: &mut dyn ServerHost,
    event: &mut UseOnEvent<'_>,
) -> Option<InteractionResult> {
    let rod = crate::divination::rod_for(&event.stack.item().id(&*host))?;
    let player = host.player(event.player)?;
    if !player.is_secondary_use_active(&*host).unwrap_or(false) {
        return None;
    }
    let level = player.level(&*host)?;
    let block = level.block(&*host, event.pos)?;
    let block_id = block.id(&*host);
    if block_id == "minecraft:air" {
        return None;
    }
    let in_incorrect =
        !rod.incorrect_tag.is_empty() && host.block_in_tag(block, rod.incorrect_tag) == Some(true);
    let in_allowed = host.block_in_tag(block, rod.allowed_tag) == Some(true);
    let disallowed_tag = rod
        .allowed_tag
        .replace("_allowed_blocks", "_disallowed_blocks");
    let in_disallowed = host.block_in_tag(block, &disallowed_tag) == Some(true);
    match crate::divination::attune_outcome(rod, in_incorrect, in_allowed, in_disallowed) {
        crate::divination::Attune::Ok => {
            let held = event.stack.clone();
            rewrite_held(host, player, event.hand, &held, |data| {
                data.insert("linked_block".into(), Tag::String(block_id.as_str().into()));
                data.remove(&"linked_tag".into());
                data.remove(&"pos".into());
                data.remove(&"found".into());
                data.insert(
                    "distance".into(),
                    Tag::Int(i32::from(crate::divination::DIST_SEARCHING)),
                );
            });
            feedback(
                host,
                format!("Success: The divination rod is now attuned to {block_id}."),
            );
            Some(InteractionResult::SuccessServer)
        }
        crate::divination::Attune::NotAllowed => {
            feedback(
                host,
                "Warning: This type of divination rod cannot be manually attuned.",
            );
            Some(InteractionResult::Fail)
        }
        crate::divination::Attune::TierTooLow => {
            feedback(
                host,
                format!("Warning: You need a higher tier divination rod to attune to {block_id}."),
            );
            Some(InteractionResult::Fail)
        }
        crate::divination::Attune::BlockNotAllowed | crate::divination::Attune::BlockDisallowed => {
            feedback(
                host,
                format!(
                    "Warning: The divination rod cannot be attuned to this type of block: {block_id}."
                ),
            );
            Some(InteractionResult::Fail)
        }
    }
}

/// Right-click in the air (`DivinationRodItem.use`): an unlinked rod says
/// so and starts no search; a linked rod marks itself searching and lets
/// the engine start the 40-tick use (the scan runs at finish).
pub fn rod_use_item(
    host: &mut dyn ServerHost,
    event: &mut UseItemEvent<'_>,
) -> Option<InteractionResult> {
    let rod = crate::divination::rod_for(&event.stack.item().id(&*host))?;
    let player = host.player(event.player)?;
    if player.is_secondary_use_active(&*host).unwrap_or(false) {
        return Some(InteractionResult::Fail);
    }
    let (linked_block, linked_tag) = rod_link_of(event.stack);
    if linked_block.is_none() && linked_tag.is_none() {
        feedback(host, "The divination rod is not attuned to any material.");
        return Some(InteractionResult::Fail);
    }
    // Upstream's use start marks the rod searching (bucket 8) while the
    // scan runs; the finish rewrites it with the result bucket.
    let held = event.stack.clone();
    rewrite_held(host, player, event.hand, &held, |data| {
        data.insert(
            "distance".into(),
            Tag::Int(i32::from(crate::divination::DIST_SEARCHING)),
        );
    });
    let _ = rod;
    None
}

/// `Item.getUseDuration`: every rod searches for 40 ticks. Answered
/// unconditionally: the dispatch already selects this Part by item, and
/// re-deriving the rod from the stack id answers 0 on the client side
/// (where the use-start decision is made) — attempts 37-60 never started
/// a search with the lookup, BHC/coffee answer theirs the same way.
pub fn rod_use_duration(_host: &dyn Host, event: &mut UseDurationEvent<'_>) {
    event.duration = crate::divination::RODS[0].duration;
}

/// Letting go early (`releaseUsing`): the distance is recomputed from the
/// last found position, or not-found when the search never landed.
pub fn rod_release_using(host: &mut dyn ServerHost, event: &mut ReleaseUsingEvent<'_>) {
    let rod = crate::divination::rod_for(&event.stack.item().id(&*host));
    let Some(_rod) = rod else {
        return;
    };
    let Some(player) = host.players().acting_player() else {
        return;
    };
    let Some(position) = player.entity().position(&*host) else {
        return;
    };
    let data = rod_data_of(event.stack);
    let distance = match rod_pos_of(&data) {
        Some([x, _, z]) => crate::divination::distance_bucket(position[0], position[2], x, z),
        None => crate::divination::DIST_NOT_FOUND,
    };
    // The hand is not named by the event; find the carried rod stack.
    let Some(slots) = player.inventory_slots(&*host) else {
        return;
    };
    for (slot, carried) in slots {
        if carried.same_item(event.stack) && carried.same_components(event.stack) {
            let mut next = carried.clone();
            let mut next_data = rod_data_of(&next);
            next_data.insert("distance".into(), Tag::Int(i32::from(distance)));
            write_rod_data(&mut next, next_data);
            let _ = player.set_inventory_slot(&mut *host, slot, Some(next));
            return;
        }
    }
}

/// A finished search (`finishUsingItem`): scan the ±96 cube around the
/// player for the nearest linked block, record position and distance
/// bucket on the stack, wear one use (survival) and start the cooldown.
/// The scan upstream runs progressively on the client over the 40 ticks;
/// here it runs synchronously at finish (recorded deviation).
pub fn rod_use_finished(host: &mut dyn ServerHost, event: &mut LivingEntityUseItemFinishEvent<'_>) {
    let Some(rod) = crate::divination::rod_for(&event.stack.item().id(&*host)) else {
        return;
    };
    let Some(player) = host.players().acting_player() else {
        // No acting player resolved: still record the finished (empty)
        // search on the stack via the result replacement, so upstream's
        // not-found bucket is what the rod shows.
        let mut next = event.stack.clone();
        let mut data = rod_data_of(&next);
        data.remove(&"pos".into());
        data.remove(&"found".into());
        data.insert(
            "distance".into(),
            Tag::Int(i32::from(crate::divination::DIST_NOT_FOUND)),
        );
        write_rod_data(&mut next, data);
        *event.result = Some(next);
        return;
    };
    let (linked_block, linked_tag) = rod_link_of(event.stack);
    if linked_block.is_none() && linked_tag.is_none() {
        return;
    }
    let creative = player.is_creative(&*host).unwrap_or(false);
    let damage = event.stack.damage();
    if !creative && damage >= rod.uses {
        // Upstream breaks the equipped rod once its damage reaches the max.
        if let Some(slot) = rod_hand_slot(&*host, player, event.hand) {
            let _ = player.set_inventory_slot(&mut *host, slot, None);
        }
        return;
    }
    let found = scan_for_link(
        host,
        player,
        linked_block.as_deref(),
        linked_tag.as_deref(),
        rod.range,
    );
    let mut next = event.stack.clone();
    let mut data = rod_data_of(&next);
    match &found {
        Some((pos, id)) => {
            let position = player.entity().position(&*host).unwrap_or([0.0; 3]);
            let bucket =
                crate::divination::distance_bucket(position[0], position[2], pos[0], pos[2]);
            data.insert(
                "pos".into(),
                Tag::List(vec![Tag::Int(pos[0]), Tag::Int(pos[1]), Tag::Int(pos[2])]),
            );
            data.insert("found".into(), Tag::String(id.as_str().into()));
            data.insert("distance".into(), Tag::Int(i32::from(bucket)));
        }
        None => {
            data.remove(&"pos".into());
            data.remove(&"found".into());
            data.insert(
                "distance".into(),
                Tag::Int(i32::from(crate::divination::DIST_NOT_FOUND)),
            );
        }
    }
    write_rod_data(&mut next, data);
    if !creative {
        next.set_damage(damage + 1);
    }
    let _ = write_held(host, player, event.hand, &next);
    // Belt and braces: the result replacement is the same stack write by
    // the hook's own contract, so the search record lands either way.
    *event.result = Some(next);
    let group = host.item_cooldown_group(event.stack);
    let _ = player.set_item_cooldown(&mut *host, &group, rod.duration);
    if let Some((pos, id)) = &found {
        feedback(
            host,
            format!("Found {id} at [{}, {}, {}].", pos[0], pos[1], pos[2]),
        );
    }
}

/// Scan expanding cube shells around the player's block for the nearest
/// matching block within `range` (upstream's ±range cube, nearest wins).
fn scan_for_link(
    host: &dyn Host,
    player: PlayerRef,
    linked_block: Option<&str>,
    linked_tag: Option<&str>,
    range: i32,
) -> Option<([i32; 3], String)> {
    let level = player.level(host)?;
    let position = player.entity().position(host)?;
    let centre = [
        position[0].floor() as i32,
        position[1].floor() as i32,
        position[2].floor() as i32,
    ];
    let ore_tag = linked_block.map(crate::divination::ore_tag_of);
    let mut candidates: Vec<(i32, i32, i32, String)> = Vec::new();
    let mut shell: i32 = 0;
    loop {
        for dx in -shell..=shell {
            for dy in -shell..=shell {
                for dz in -shell..=shell {
                    if dx.abs().max(dy.abs()).max(dz.abs()) != shell {
                        continue;
                    }
                    let pos = [centre[0] + dx, centre[1] + dy, centre[2] + dz];
                    let Some(block) = level.block(host, pos) else {
                        continue;
                    };
                    let id = block.id(host);
                    let in_ore_tag = ore_tag.as_ref().is_some_and(|tag| {
                        id.contains("_ore") && host.block_in_tag(block, tag) == Some(true)
                    });
                    let in_linked_tag =
                        linked_tag.is_some_and(|tag| host.block_in_tag(block, tag) == Some(true));
                    if crate::divination::block_matches_link(
                        linked_block,
                        linked_tag,
                        &id,
                        in_ore_tag,
                        in_linked_tag,
                    ) {
                        candidates.push((pos[0], pos[1], pos[2], id));
                    }
                }
            }
        }
        if let Some((best_pos, _)) = crate::divination::nearest(
            candidates
                .iter()
                .map(|(x, y, z, id)| (*x, *y, *z, id.as_str())),
            position[0],
            position[1],
            position[2],
        ) {
            let dx = f64::from(best_pos[0]) + 0.5 - position[0];
            let dy = f64::from(best_pos[1]) + 0.5 - position[1];
            let dz = f64::from(best_pos[2]) + 0.5 - position[2];
            if f64::from(shell) > (dx * dx + dy * dy + dz * dz).sqrt() {
                let (_, id) = crate::divination::nearest(
                    candidates
                        .iter()
                        .map(|(x, y, z, id)| (*x, *y, *z, id.as_str())),
                    position[0],
                    position[1],
                    position[2],
                )?;
                return Some((best_pos, id.to_string()));
            }
        }
        shell += 1;
        if shell > range {
            return crate::divination::nearest(
                candidates
                    .iter()
                    .map(|(x, y, z, id)| (*x, *y, *z, id.as_str())),
                position[0],
                position[1],
                position[2],
            )
            .map(|(pos, id)| (pos, id.to_string()));
        }
    }
}

/// Pre-attuned rods take their link when crafted (`DivinationRodRecipe.
/// assemble` upstream): the amethyst rod links budding amethyst; a sulfur
/// rod links whatever its sulfur's source translates to. The take has
/// already happened, so the taken stack is rewritten in place.
pub fn rod_item_crafted(host: &mut dyn ServerHost, event: &mut ItemCraftedEvent<'_>) {
    let result_id = event.stack.item().id(&*host);
    if crate::divination::rod_for(&result_id).is_none() {
        return;
    }
    let link = if result_id == "theurgy:amethyst_divination_rod" {
        Some(crate::divination::Link::Block("minecraft:budding_amethyst"))
    } else {
        event
            .inputs
            .iter()
            .flatten()
            .find_map(|stack| crate::divination::sulfur_link(&stack.item().id(&*host)))
    };
    let Some(link) = link else {
        return;
    };
    let Some(player) = host.player(event.player) else {
        return;
    };
    let Some(slots) = player.inventory_slots(&*host) else {
        return;
    };
    for (slot, carried) in slots {
        if carried.item().id(&*host) != result_id {
            continue;
        }
        let (linked_block, linked_tag) = rod_link_of(&carried);
        if linked_block.is_some() || linked_tag.is_some() {
            continue;
        }
        let mut next = carried.clone();
        let mut data = rod_data_of(&next);
        match link {
            crate::divination::Link::Block(block) => {
                data.insert("linked_block".into(), Tag::String(block.into()));
            }
            crate::divination::Link::Tag(tag) => {
                data.insert("linked_tag".into(), Tag::String(tag.into()));
            }
        }
        write_rod_data(&mut next, data);
        let _ = player.set_inventory_slot(&mut *host, slot, Some(next));
        return;
    }
}

/// `/theurgy rod`: the selected main-hand stack's rod state in upstream's
/// tooltip words (`linked_to`, `last_result`, `no_link`), plus the raw
/// distance bucket the model predicate would show.
fn rod_readout(host: &dyn Host, player: PlayerRef) -> String {
    let Some(selected) = player.selected_slot(host) else {
        return "no divination rod held".to_string();
    };
    let Some(slots) = player.inventory_slots(host) else {
        return "no divination rod held".to_string();
    };
    let Some(stack) = slots
        .iter()
        .find(|(slot, _)| usize::try_from(*slot).ok() == Some(selected))
        .map(|(_, stack)| stack)
    else {
        return "no divination rod held".to_string();
    };
    let id = stack.item().id(host);
    if crate::divination::rod_for(&id).is_none() {
        return "no divination rod held".to_string();
    }
    let data = rod_data_of(stack);
    let (linked_block, linked_tag) = rod_link_of(stack);
    let distance = match data.get(&"distance".into()) {
        Some(Tag::Int(value)) => *value,
        _ => i32::from(crate::divination::DIST_SEARCHING),
    };
    let link = match (linked_block, linked_tag) {
        (Some(block), _) => block,
        (None, Some(tag)) => tag,
        (None, None) => {
            return format!(
                "{id}: The divination rod is not attuned to any material, distance {distance}."
            );
        }
    };
    match (rod_pos_of(&data), rod_data_string(&data, "found")) {
        (Some(pos), Some(found)) => format!(
            "{id}: Found {found} at [{}, {}, {}], distance {distance}.",
            pos[0], pos[1], pos[2]
        ),
        _ => format!("{id}: The divination rod is attuned to {link}, distance {distance}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_written_hot_until_reads_back() {
        let mut nbt = Compound::new();
        write_long(&mut nbt, KEY_HOT_UNTIL, 5_000_000_123);
        assert_eq!(read_long(&nbt, KEY_HOT_UNTIL), 5_000_000_123);
        assert_eq!(read_long(&nbt, "missing"), 0, "a missing key reads zero");
    }

    #[test]
    fn a_written_counter_reads_back() {
        let mut nbt = Compound::new();
        write_int(&mut nbt, KEY_PROGRESS, 42);
        assert_eq!(read_int(&nbt, KEY_PROGRESS), 42);
        assert_eq!(read_int(&nbt, "totalTime"), 0, "a missing key reads zero");
    }

    #[test]
    fn a_short_or_byte_counter_reads_as_an_int() {
        let mut nbt = Compound::new();
        nbt.insert("remainingLitTime".into(), Tag::Short(1600));
        nbt.insert("heatCache".into(), Tag::Byte(1));
        assert_eq!(read_int(&nbt, "remainingLitTime"), 1600);
        assert_eq!(read_int(&nbt, "heatCache"), 1);
    }

    #[test]
    fn a_written_item_key_reads_back() {
        let mut nbt = Compound::new();
        write_str(&mut nbt, KEY_INPUT_ITEM, "minecraft:blackstone");
        assert_eq!(read_str(&nbt, KEY_INPUT_ITEM), "minecraft:blackstone");
        assert_eq!(read_str(&nbt, "missing"), "");
    }

    #[test]
    fn an_absent_direction_reads_as_none() {
        let mut nbt = Compound::new();
        assert_eq!(
            leaf_config_of(&nbt).direction_override,
            None,
            "a fresh leaf has no direction override (not DOWN)"
        );
        write_leaf_config(&mut nbt, &LeafConfig::default());
        assert_eq!(
            leaf_config_of(&nbt).direction_override,
            None,
            "the none override round-trips as -1"
        );
        let cycled = LeafConfig {
            direction_override: Some(wand::DIR_UP),
            ..LeafConfig::default()
        };
        write_leaf_config(&mut nbt, &cycled);
        assert_eq!(
            leaf_config_of(&nbt).direction_override,
            Some(wand::DIR_UP),
            "a cycled override reads back"
        );
    }

    #[test]
    fn only_the_theurgy_root_is_ours() {
        let words = |words: &[&str]| {
            words
                .iter()
                .map(|word| (*word).to_owned())
                .collect::<Vec<_>>()
        };
        assert!(is_theurgy(&words(&["theurgy", "info"])));
        assert!(!is_theurgy(&words(&["other", "info"])));
        assert!(!is_theurgy(&[]));
    }

    #[test]
    fn the_info_position_is_one_block_pos() {
        let given = [CommandArgument::new(
            "pos".to_owned(),
            CommandArgumentValue::BlockPos([200, 102, 0]),
        )];
        assert_eq!(info_position(&given), Some([200, 102, 0]));
        let wrong = [CommandArgument::new(
            "pos".to_owned(),
            CommandArgumentValue::Integer(1),
        )];
        assert_eq!(
            info_position(&wrong),
            None,
            "a wrongly typed argument is no position"
        );
    }

    #[test]
    fn the_solvent_tank_round_trips_through_the_saved_fluids() {
        let mut nbt = Compound::new();
        assert_eq!(read_solvent(&nbt), None, "no fluids key is an empty tank");
        write_solvent(&mut nbt, Some(("theurgy:sal_ammoniac", 990)));
        assert_eq!(
            read_solvent(&nbt),
            Some(("theurgy:sal_ammoniac".to_owned(), 990))
        );
        write_solvent(&mut nbt, None);
        assert_eq!(read_solvent(&nbt), None, "the empty entry reads empty");
    }

    #[test]
    fn a_saved_standard_trait_reads_back() {
        let test = AttributeTest {
            kind: AttributeKind::Standard(filters::StandardTrait::Smeltable),
            inverted: true,
        };
        let (kind, value) = filter_test_fields(&test);
        assert_eq!(kind, 1, "a standard trait saves as kind 1");
        assert_eq!(value, "smeltable");
        assert_eq!(test_from_fields(kind, value.to_owned(), true), test);
    }

    #[test]
    fn a_saved_addedby_reads_back() {
        let test = AttributeTest {
            kind: AttributeKind::AddedBy("theurgy".to_owned()),
            inverted: false,
        };
        let (kind, value) = filter_test_fields(&test);
        assert_eq!(kind, 4, "addedby saves as kind 4");
        assert_eq!(value, "theurgy");
        assert_eq!(test_from_fields(kind, value.to_owned(), false), test);
    }

    #[test]
    fn an_empty_hand_takes_the_output_before_the_input() {
        assert_eq!(OVEN_TAKE, [OUTPUT, INPUT]);
        assert_eq!(OUTPUT, 1, "upstream's output slot");
        assert_eq!(INPUT, 0, "upstream's input slot");
        assert_eq!(BRAZIER_TAKE, [0]);
    }
}
