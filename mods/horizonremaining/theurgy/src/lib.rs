//! Theurgy for Horizon — the calcination slice as one `impl Hooks` and two block entity Parts.
//!
//! Ported from Theurgy 1.78.0 (`klikli-dev/theurgy`, MIT AND CC-BY-4.0); see `FINDINGS.md`
//! for the behaviour read from the jar and the upstream repository, `CONTENT.md` for the
//! carried content, and `notes.md` for the hook map, the gaps and the migration to the SDK
//! format.
//!
//! The two blocks are **block entities**, so their moments are Parts attached to the types
//! this mod declares — not global hooks: the pyromantic brazier burns furnace fuel and
//! publishes its `lit` state, and the calcination oven above it samples that heat once every
//! 20 ticks and advances one recipe tick per heated tick. A click on either block is a block
//! Part (`use_item_on` carries an item, `use_without_item` an empty hand), and the
//! `/theurgy` readouts are the harness surface.
//!
//! The numbers — the jar's 86 recipes, the oven's progress rule and the brazier's burn rule —
//! live in [`runtime`], which holds no `mod_api` type and is unit-tested by `cargo test` alone.

pub mod accumulation;
pub mod caloric;
pub mod digestion;
pub mod distillation;
pub mod divination;
pub mod fermentation;
pub mod filters;
pub mod heat;
pub mod incubation;
pub mod liquefaction;
pub mod logistics;
pub mod ores;
pub mod reformation;
pub mod runtime;
pub mod support;
pub mod wand;

use mod_api::{
    self, BlockEntityEvent, BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent,
    BlockPart, BlockState, BreakBlockEvent, CanSurviveEvent, ClientHost, Compound, ExpDropEvent,
    Flow, Hooks, Host, HostSide, InteractionResult, ItemCraftedEvent, ItemPart, LevelHost,
    LevelSide, LevelTicksHost, LivingEntityUseItemFinishEvent, MenuClickedEvent, MenuClosedEvent,
    RegisterCommandsEvent, Registrar, RegistrationContext, ReleaseUsingEvent, RunModCommandEvent,
    ServerHost, StateForPlacementEvent, UpdateShapeEvent, UseAnimation, UseAnimationEvent,
    UseDurationEvent, UseItemEvent, UseItemOnEvent, UseOnEvent, UseWithoutItemEvent,
};

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Declare the two block entity types, their Parts and the item slots the world reaches
    /// (upstream's `EntityBlock` plus NeoForge's `RegisterCapabilitiesEvent`).
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        support::declare(r);
    }

    /// `/theurgy info|recipe|recipes`.
    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        support::declare_commands(event.commands);
    }

    /// Run one of the commands above and take it.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        support::run_command(host, event)
    }

    /// A finished divination search (the rods' 40-tick use ran out): scan,
    /// record, wear and report — server side only.
    fn living_entity_use_item_finish(
        &self,
        host: HostSide<'_>,
        event: &mut LivingEntityUseItemFinishEvent<'_>,
    ) {
        let HostSide::Server(host) = host else {
            return;
        };
        support::rod_use_finished(host, event);
    }

    /// A taken crafting result: pre-attuned rods take their link here
    /// (upstream stamps it in the recipe's `assemble`).
    fn item_crafted(&self, host: &mut dyn ServerHost, event: &mut ItemCraftedEvent<'_>) {
        support::rod_item_crafted(host, event);
    }

    /// A player breaks a block: a broken logistics node returns its wires and
    /// its filter and the surviving nodes forget it (upstream `onRemove`).
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        support::logistics_break_block(host, event);
        Flow::Continue
    }

    /// A click in a filter menu (`open_menu`): the pin's server menus move
    /// nothing, so the menus' rules run here.
    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent) {
        support::filter_menu_clicked(host, event);
    }

    /// The filter menu closed: forget its window.
    fn menu_closed(&self, host: &mut dyn ServerHost, event: &mut MenuClosedEvent) {
        support::filter_menu_closed(host, event);
    }

    /// A block click: remembered for the filter menu's same-tick guard, so the
    /// item release a ctl click delivers with it does not open the menu.
    fn use_item_on_block(
        &self,
        host: HostSide<'_>,
        event: &mut mod_api::UseItemOnBlockEvent<'_>,
    ) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        support::note_block_use(host, event);
        Flow::Continue
    }
}

/// The calcination oven: its block entity (input 0, output 1) and the click that feeds it and
/// takes its result.
pub(crate) struct Oven;

#[mod_api::horizon_part]
impl BlockPart for Oven {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::oven_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::oven_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Oven {
    /// The oven starts with upstream's empty compound; a declared type gets one either way.
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        support::oven_tick(host, event);
    }
}

/// The pyromantic brazier: one fuel slot and the burn that publishes `lit`.
pub(crate) struct Brazier;

#[mod_api::horizon_part]
impl BlockPart for Brazier {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::brazier_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::brazier_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Brazier {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        support::brazier_tick(host, event);
    }
}

/// The mercury distiller: its block entity (input 0, output 1) and the click
/// that feeds it and takes its shards. The pure rule is
/// [`distillation::Distiller`] over the jar's 45 distillation recipes.
pub(crate) struct DistillerPart;

#[mod_api::horizon_part]
impl BlockPart for DistillerPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::distiller_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::distiller_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for DistillerPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        support::distiller_tick(host, event);
    }
}

/// The liquefaction cauldron: its block entity (input 0, output 1, one
/// solvent tank) and the click that fills it (a fluid container), feeds it
/// (an item) and takes its sulfurs. The pure rule is
/// [`liquefaction::Cauldron`] over the jar's 358 liquefaction recipes.
pub(crate) struct CauldronPart;

#[mod_api::horizon_part]
impl BlockPart for CauldronPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::cauldron_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::cauldron_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CauldronPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        support::cauldron_tick(host, event);
    }
}

/// The fermentation vat: its block entity (inputs 0-2, output 3, one fluid
/// tank, an `open` lid state) and the clicks that fill, feed, close and
/// empty it. The pure rule is [`fermentation::Vat`] over the jar's 286
/// fermentation recipes.
pub(crate) struct VatPart;

#[mod_api::horizon_part]
impl BlockPart for VatPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::vat_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::vat_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for VatPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        support::vat_tick(host, event);
    }
}

/// The digestion vat: its block entity (inputs 0-2, output 3, one fluid
/// tank, an `open` lid state) and the clicks that fill, feed, close and
/// empty it. The pure rule is [`digestion::DigestionVat`] over the jar's
/// 31 digestion recipes.
pub(crate) struct DigestionVatPart;

#[mod_api::horizon_part]
impl BlockPart for DigestionVatPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::digestion_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::digestion_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for DigestionVatPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        support::digestion_tick(host, event);
    }
}

/// The incubator: its block entity (one output slot, no inputs of its own)
/// and the empty-hand take of its result. The pure rule is
/// [`incubation::Incubator`] over the jar's 287 incubation recipes; the
/// mercury, salt and sulfur inputs live in the three vessel block entities
/// beside it.
pub(crate) struct IncubatorPart;

#[mod_api::horizon_part]
impl BlockPart for IncubatorPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::incubator_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::incubator_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for IncubatorPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        support::incubator_tick(host, event);
    }
}

/// The incubator's mercury vessel: one input slot, filled and emptied by
/// click; the incubator's tick consumes from it. It does not tick itself.
pub(crate) struct MercuryVesselPart;

#[mod_api::horizon_part]
impl BlockPart for MercuryVesselPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::mercury_vessel_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::mercury_vessel_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for MercuryVesselPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
}

/// The incubator's salt vessel: one input slot, as the mercury vessel.
pub(crate) struct SaltVesselPart;

#[mod_api::horizon_part]
impl BlockPart for SaltVesselPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::salt_vessel_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::salt_vessel_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for SaltVesselPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
}

/// The incubator's sulfur vessel: one input slot, as the mercury vessel.
pub(crate) struct SulfurVesselPart;

#[mod_api::horizon_part]
impl BlockPart for SulfurVesselPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::sulfur_vessel_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::sulfur_vessel_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for SulfurVesselPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
}

/// The reformation source pedestal: one input slot, filled and emptied by
/// click (a click with the emitter in hand links it instead); the emitter's
/// tick consumes from it. It does not tick itself.
pub(crate) struct SourcePedestalPart;

#[mod_api::horizon_part]
impl BlockPart for SourcePedestalPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::source_pedestal_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::source_pedestal_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for SourcePedestalPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
}

/// The reformation target pedestal: one input slot holding the item to
/// replicate (never consumed), as the source pedestal.
pub(crate) struct TargetPedestalPart;

#[mod_api::horizon_part]
impl BlockPart for TargetPedestalPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::target_pedestal_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::target_pedestal_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for TargetPedestalPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
}

/// The reformation result pedestal: one take-only output slot; the emitter's
/// tick inserts the result into it. It does not tick itself.
pub(crate) struct ResultPedestalPart;

#[mod_api::horizon_part]
impl BlockPart for ResultPedestalPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::result_pedestal_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::result_pedestal_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ResultPedestalPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
}

/// The sulfuric flux emitter: no slots of its own; its tick drives the
/// linked array. The pure rule is [`reformation::Emitter`] over the jar's
/// 631 reformation recipes.
pub(crate) struct EmitterPart;

#[mod_api::horizon_part]
impl BlockPart for EmitterPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::emitter_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::emitter_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for EmitterPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        support::emitter_tick(host, event);
    }
}

/// The sal ammoniac accumulator: one solute slot and one 10-bucket fluid
/// tank; its tick evaporates the tank's fluid and pushes the result into
/// the tank below (with no fluid handler below it never ticks). The pure
/// rule is [`accumulation::Accumulator`] over the jar's 4 accumulation
/// recipes.
pub(crate) struct AccumulatorPart;

#[mod_api::horizon_part]
impl BlockPart for AccumulatorPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::accumulator_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::accumulator_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for AccumulatorPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        support::accumulator_tick(host, event);
    }
}

/// The sal ammoniac tank: no slots and no tick (upstream registers only
/// its fluid handler); its click is the shared fluid-handler behaviour,
/// and the accumulator above pushes into it. The pure rules are
/// [`accumulation::tank_click_move`] and the accumulator's output gate.
pub(crate) struct SalAmmoniacTankPart;

#[mod_api::horizon_part]
impl BlockPart for SalAmmoniacTankPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::tank_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::tank_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for SalAmmoniacTankPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
}

/// The caloric flux emitter: no slots of its own; its tick spends stored
/// mercury flux to keep a linked heat consumer hot within 8 blocks. The
/// pure rules are [`caloric`]'s.
pub(crate) struct CaloricEmitterPart;

#[mod_api::horizon_part]
impl BlockPart for CaloricEmitterPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::caloric_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::caloric_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CaloricEmitterPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        support::caloric_tick(host, event);
    }
}

/// The mercurial connection node: no slot, no tick of its own; it is a
/// wire endpoint that lets a logistics network hop further than one wire.
/// Upstream it has no block entity; this port's wire neighbours live in
/// one, which is also how a tick finds the graph (recorded in `notes.md`).
pub(crate) struct ConnectorNodePart;

#[mod_api::horizon_part]
impl BlockPart for ConnectorNodePart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        support::logistics_state_for_placement(level, event)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::logistics_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::logistics_use_without_item(host, event)
    }

    fn can_survive(&self, level: &dyn LevelHost, event: &mut CanSurviveEvent) -> Option<bool> {
        support::logistics_can_survive(level, event)
    }

    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        support::logistics_update_shape(level, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ConnectorNodePart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
}

/// The mercurial fluid extractor: its tick moves fluid from the tank
/// beside it to a reachable fluid inserter's tank. The pure rule is
/// [`logistics::fluid_extraction`].
pub(crate) struct FluidExtractorPart;

#[mod_api::horizon_part]
impl BlockPart for FluidExtractorPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        support::logistics_state_for_placement(level, event)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::logistics_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::logistics_use_without_item(host, event)
    }

    fn can_survive(&self, level: &dyn LevelHost, event: &mut CanSurviveEvent) -> Option<bool> {
        support::logistics_can_survive(level, event)
    }

    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        support::logistics_update_shape(level, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for FluidExtractorPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        support::fluid_extractor_tick(host, event);
    }
}

/// The mercurial fluid inserter: the fluid extractor's reachable target;
/// its own tank stands beside it. It does not tick itself.
pub(crate) struct FluidInserterPart;

#[mod_api::horizon_part]
impl BlockPart for FluidInserterPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        support::logistics_state_for_placement(level, event)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::logistics_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::logistics_use_without_item(host, event)
    }

    fn can_survive(&self, level: &dyn LevelHost, event: &mut CanSurviveEvent) -> Option<bool> {
        support::logistics_can_survive(level, event)
    }

    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        support::logistics_update_shape(level, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for FluidInserterPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
}

/// The mercurial item extractor: its tick moves one stack from the
/// inventory beside it to a reachable item inserter's inventory. The pure
/// rule is [`logistics::item_extraction`].
pub(crate) struct ItemExtractorPart;

#[mod_api::horizon_part]
impl BlockPart for ItemExtractorPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        support::logistics_state_for_placement(level, event)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::logistics_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::logistics_use_without_item(host, event)
    }

    fn can_survive(&self, level: &dyn LevelHost, event: &mut CanSurviveEvent) -> Option<bool> {
        support::logistics_can_survive(level, event)
    }

    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        support::logistics_update_shape(level, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ItemExtractorPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        support::item_extractor_tick(host, event);
    }
}

/// The mercurial item inserter: the item extractor's reachable target; its
/// own inventory stands beside it. It does not tick itself.
pub(crate) struct ItemInserterPart;

#[mod_api::horizon_part]
impl BlockPart for ItemInserterPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        support::logistics_state_for_placement(level, event)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::logistics_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::logistics_use_without_item(host, event)
    }

    fn can_survive(&self, level: &dyn LevelHost, event: &mut CanSurviveEvent) -> Option<bool> {
        support::logistics_can_survive(level, event)
    }

    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        support::logistics_update_shape(level, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ItemInserterPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
}

/// The mercury catalyst: one input slot; its tick converts mercury batches
/// into stored flux and pushes flux into a neighbouring emitter. The pure
/// rule is [`reformation::Catalyst`] over the jar's 2 catalysation recipes.
pub(crate) struct CatalystPart;

#[mod_api::horizon_part]
impl BlockPart for CatalystPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        support::catalyst_use_item_on(host, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        support::catalyst_use_without_item(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CatalystPart {
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        support::catalyst_tick(host, event);
    }
}

/// The sal ammoniac ores (0.2.15): content blocks with no behaviour but
/// their experience — the jar's `DropExperienceBlock` 2–5 XP, which vanilla
/// sampling cannot know for a modded id, so the Part answers `exp_drop`
/// from [`ores::experience_at`]. The drops themselves are the carried loot
/// tables (silk touch self / fortune crystal).
pub(crate) struct SalAmmoniacOrePart;

#[mod_api::horizon_part]
impl BlockPart for SalAmmoniacOrePart {
    fn exp_drop(&self, _: &dyn LevelHost, event: &mut ExpDropEvent<'_>) -> Option<i32> {
        Some(ores::experience_at(event.pos.x, event.pos.y, event.pos.z))
    }
}

/// The divination rods (0.2.16): one stateless Part on all nine rod items —
/// shift-click attunement on a block, the air use that searches, the
/// 40-tick duration and the early-release distance. The rod's settings and
/// attunement come from the stack itself ([`divination`]).
pub(crate) struct DivinationRodPart;

#[mod_api::horizon_part]
impl ItemPart for DivinationRodPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        support::rod_use_on(host, event)
    }

    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        support::rod_use_item(host, event)
    }

    fn use_duration(&self, host: &dyn Host, event: &mut UseDurationEvent<'_>) {
        support::rod_use_duration(host, event);
    }

    /// The raised-rod pose while searching. The engine starts a mod
    /// item's timed use only with an animation answer (the BHC hearts
    /// and coffee cup both set one); upstream starts its use explicitly
    /// with the default animation, so this is the port's substitute.
    fn use_animation(&self, _host: &dyn ClientHost, event: &mut UseAnimationEvent<'_>) {
        *event.animation = UseAnimation::Bow;
    }

    fn release_using(&self, host: HostSide<'_>, event: &mut ReleaseUsingEvent<'_>) {
        let HostSide::Server(host) = host else {
            return;
        };
        support::rod_release_using(host, event);
    }
}

/// The attribute filter (0.2.32): its main-hand right click opens the filter
/// menu upstream's `AttributeFilterItem.createMenu` opens; the menu's clicks
/// are the mod's (`menu_clicked`), handled in [`support`].
pub(crate) struct AttributeFilterPart;

#[mod_api::horizon_part]
impl ItemPart for AttributeFilterPart {
    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        support::filter_use_item(host, event)
    }
}

/// The list filter (0.2.35): its main-hand right click opens the 18-slot ghost
/// menu upstream's `ListFilterItem.createMenu` opens; the menu's clicks are
/// the mod's (`menu_clicked`), handled in [`support`].
pub(crate) struct ListFilterPart;

#[mod_api::horizon_part]
impl ItemPart for ListFilterPart {
    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        support::filter_use_item(host, event)
    }
}
