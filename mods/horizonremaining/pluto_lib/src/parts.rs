//! Part shells: the (a)-class surfaces that hang off Parts.
//!
//! Every method below is a skeleton: it takes the API's event and gives
//! the trait's "no opinion" answer (`None` / `Flow::Continue` / unit),
//! so the wiring compiles and subscribes today, and each surface's real
//! behaviour lands behind its own method later. Signatures are copied
//! from the generated trait definitions in
//! horizon-mod-vocab/generated/mod_api_generated.rs (BlockPart L7913,
//! BlockEntityPart L8879, ItemPart L9106, MenuPart L9698) — see
//! STATUS.md for the per-row receiver map and HOOKWIRE-STATUS.md for
//! the re-routed-row wiring.

use mod_api::{
    AnalogOutputEvent, BlockEntityClientTickEvent, BlockEntityPart, BlockEntityTickEvent,
    BlockPart, BlockPathTypeEvent, BlockState, CanSurviveEvent, ClientHost, ExpDropEvent,
    FallOnEvent,
    FireOddsEvent, Flow, HasAnalogOutputEvent, Host, InteractionResult, IsBonemealSuccessEvent,
    IsValidBonemealTargetEvent, ItemPart, LevelHost, LevelRandomHost, LevelTicksHost,
    LevelWriteHost, MayPlaceOnEvent, MenuButtonEvent, MenuPart, MenuQuickMoveEvent,
    MenuSlotRulesEvent, MenuStillValidEvent, MenuTransferEvent, OnEntityItemUpdateEvent,
    PerformBonemealEvent, RandomTickEvent, RecipeTransferResult, Screen, ScreenClickEvent,
    ScreenDrawEvent, ScreenEvent, ScreenTooltipEvent, ServerHost, StateForPlacementEvent,
    TickBlockEvent, UpdateShapeEvent, UseItemOnEvent, UseWithoutItemEvent, LoopContext,
};

use crate::fluid;

/// The generic block behaviour shell: the bonemeal / placement / tick /
/// shape family (Part 1 rows 34, 35, 36, 48, 50, 52, 53, 56, 58, 59 and
/// the world-fluid rows 218/219, whose receivers are `update_shape` and
/// `tick_block`), the analog-output pair (row 90, VERIFIED-RENAMED to
/// BlockPart's scoped hooks), and block experience (Part 2 row A4).
pub struct PlutoBlockPart;

#[mod_api::horizon_part]
impl BlockPart for PlutoBlockPart {
    /// Row 34 — `part:block perform_bonemeal`.
    fn perform_bonemeal(
        &self,
        level: &mut dyn LevelWriteHost,
        event: &mut PerformBonemealEvent,
    ) {
        let _ = (level, event);
    }

    /// Row 35 — `part:block is_bonemeal_success`.
    fn is_bonemeal_success(
        &self,
        level: &mut dyn LevelRandomHost,
        event: &mut IsBonemealSuccessEvent,
    ) {
        let _ = (level, event);
    }

    /// Row 36 — `part:block is_valid_bonemeal_target`.
    fn is_valid_bonemeal_target(
        &self,
        level: mod_api::LevelSide,
        event: &mut IsValidBonemealTargetEvent,
    ) -> Option<bool> {
        let _ = (level, event);
        None
    }

    /// Row 48 — `part:block fire_odds` (a `fire_odds` hook exists beside it).
    fn fire_odds(
        &self,
        level: &dyn LevelHost,
        event: &mut FireOddsEvent,
    ) -> Option<(i32, i32)> {
        let _ = (level, event);
        None
    }

    /// Row 50 — `part:block may_place_on`.
    fn may_place_on(
        &self,
        level: &dyn LevelHost,
        event: &mut MayPlaceOnEvent,
    ) -> Option<bool> {
        let _ = (level, event);
        None
    }

    /// Row 52 — `part:block state_for_placement`.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let _ = (level, event);
        None
    }

    /// Row 53 — `part:block random_tick`.
    fn random_tick(
        &self,
        level: &mut dyn LevelWriteHost,
        event: &mut RandomTickEvent,
    ) -> Flow {
        let _ = (level, event);
        Flow::Continue
    }

    /// Rows 56 / 219 — `part:block tick_block` (scheduled tick; also the
    /// world-fluid tick row's receiver).
    fn tick_block(
        &self,
        level: &mut dyn LevelWriteHost,
        event: &mut TickBlockEvent,
    ) -> Flow {
        let _ = (level, event);
        Flow::Continue
    }

    /// Row 58 — `part:block can_survive`.
    fn can_survive(
        &self,
        level: &dyn LevelHost,
        event: &mut CanSurviveEvent,
    ) -> Option<bool> {
        let _ = (level, event);
        None
    }

    /// Rows 59 / 218 — `part:block update_shape` (also the world-fluid
    /// neighbour row's receiver).
    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let _ = (level, event);
        None
    }

    /// Row 90 — `part:block has_analog_output` (the answer rides the event).
    fn has_analog_output(
        &self,
        level: &dyn LevelHost,
        event: &mut HasAnalogOutputEvent,
    ) {
        let _ = (level, event);
    }

    /// Row 90 — `part:block analog_output` (the answer rides the event).
    fn analog_output(
        &self,
        level: &dyn LevelHost,
        event: &mut AnalogOutputEvent,
    ) {
        let _ = (level, event);
    }

    /// Part 2 row A4 — block experience drop (`part:block exp_drop`).
    fn exp_drop(
        &self,
        level: &dyn LevelHost,
        event: &mut ExpDropEvent<'_>,
    ) -> Option<i32> {
        let _ = (level, event);
        None
    }

    /// Fall landing on this block (the (a)-route half of the old fall
    /// cluster: `fall_on` was one of the three (e) rows that gained an
    /// (a) route in the catalog pass).
    fn fall_on(
        &self,
        level: &mut dyn LevelRandomHost,
        event: &mut FallOnEvent<'_>,
    ) {
        let _ = (level, event);
    }

    /// Step-0 row `pluto-path-node-type` ((c) origin, receiver
    /// determined in step 0) — `part:block block_path_type`
    /// (f1bb66f pin, mod_api_generated.rs L8597,
    /// BlockPart::block_path_type). The hook's doc is the old
    /// helper's computation itself: the optional classification of a
    /// block state (`IBlockExtension.getBlockPathType`), where `Some`
    /// replaces the whole static classification. The skeleton
    /// declines (`None` = vanilla's answer stands).
    fn block_path_type(
        &self,
        host: &dyn Host,
        event: &mut BlockPathTypeEvent,
    ) -> Option<mod_api::PathType> {
        let _ = (host, event);
        None
    }
}

/// A fluid tank block: the R1 trade surface plus its block entity.
/// One struct implements both `BlockPart` (the click) and
/// `BlockEntityPart` (the tick and the screen/menu family), and
/// `register` attaches it to the block key and to the block entity type.
pub struct PlutoTankPart;

#[mod_api::horizon_part]
impl BlockPart for PlutoTankPart {
    /// THE R1 trade (Part 1 rows 217/220 `use` / `world-fluid-use`,
    /// Part 2 A1a/A3): the click is answered here, by this block's own
    /// Part, at the clicked position, against this block's own tanks.
    /// No other block is consulted; if this block's tanks cannot trade,
    /// the click falls through (`None`).
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        fluid::trade_at_clicked_block(host, event.click)
            .then_some(InteractionResult::Success)
    }

    /// An empty-hand click on the tank: no trade is possible, and the
    /// skeleton takes no other action.
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let _ = (host, event);
        None
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for PlutoTankPart {
    /// Row 40 — the block entity's server tick (beside the published
    /// loop `block_entities.tick`).
    fn block_entity_tick(
        &self,
        host: &mut dyn ServerHost,
        event: &mut BlockEntityTickEvent<'_>,
    ) {
        crate::behavior::menus::block_entity_tick(host, event);
    }

    /// Row 40 — the block entity's client tick.
    fn block_entity_client_tick(
        &self,
        host: &mut dyn ClientHost,
        event: &mut BlockEntityClientTickEvent<'_>,
    ) {
        let _ = (host, event);
    }

    /// Row 41 — container reach: which screen (if any) this block entity
    /// opens. The skeleton opens none; the menu family below is wired so
    /// the surface exists when a screen lands. (Menu data, when it comes,
    /// rides this native screen path — requirement R2.)
    fn screen(
        &self,
        host: &dyn Host,
        event: &mut ScreenEvent<'_>,
    ) -> Option<Screen> {
        let _ = host;
        crate::behavior::menus::screen(event.block)
    }

    /// Part 2 row A2a — a click inside this block entity's screen.
    fn screen_click(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenClickEvent<'_>,
    ) -> Option<i32> {
        let _ = host;
        crate::behavior::menus::screen_click(event.block, event.at, event.right, event.data)
    }

    /// Part 2 row A2a/A2d — drawing this block entity's screen.
    fn screen_draw(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenDrawEvent<'_>,
    ) {
        crate::behavior::menus::screen_draw(host, event);
    }

    /// Part 2 row A2a/A2d — a tooltip inside this block entity's screen.
    fn screen_tooltip(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenTooltipEvent<'_>,
    ) {
        let _ = host;
        crate::behavior::menus::screen_tooltip(event.block, event.at, event.data, event.lines);
    }

    /// Part 1 row 146 (FAMILY-A) — a menu button press, answered on the
    /// block entity's menu surface beside the `menu_clicked` hook.
    fn menu_button(
        &self,
        host: &mut dyn ServerHost,
        event: &mut MenuButtonEvent<'_>,
    ) {
        crate::behavior::menus::menu_button(host, event);
    }

    /// Part 1 row 155 (FAMILY-A) — shift-click (quick move) rules for
    /// this block entity's menu, beside the `menu_quick_move` family.
    fn menu_quick_move(
        &self,
        host: &mut dyn ServerHost,
        event: &mut MenuQuickMoveEvent<'_>,
    ) -> Flow {
        crate::behavior::menus::menu_quick_move(host, event)
    }
}

/// The item shell: the ItemPart half of slot-pass re-routed row #115
/// (`pluto-item-indestructible`, FAMILY-A — the old `ItemEntity`
/// environment tick has no slot in this build; the surface is received
/// by this Part method plus the `item_spawn` / `item_despawn` hooks in
/// lib.rs). Signatures are copied from the generated trait definition
/// in horizon-mod-vocab/generated/mod_api_generated.rs (ItemPart
/// L9106) — see HOOKWIRE-STATUS.md.
pub struct PlutoItemPart;

#[mod_api::horizon_part]
impl ItemPart for PlutoItemPart {
    /// Row #115 — `part:item on_entity_item_update`: the dropped item
    /// entity's own tick, heard only by the Parts attached to the
    /// stack's item. The skeleton lets the tick run (`Flow::Continue`
    /// is the trait's "do not cancel" answer).
    fn on_entity_item_update(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnEntityItemUpdateEvent<'_>,
    ) -> Flow {
        let _ = (host, event);
        Flow::Continue
    }
}

/// The menu shell (Part 2 row A2a; Part 1 rows 146/150/152's MenuPart
/// half): slot rules, validity and recipe transfer for a PlutoLib menu
/// type. Menu DATA rides the native MenuPart/screen path (R2) — this
/// skeleton deliberately contains no data-sync code of its own.
///
/// Decomposition rows 17/18/147/148 land on this family as a whole:
/// the old session OVERWRITEs (`menu_session`, `lan_machine_click` —
/// the latter's point is API-refused in this build, the former
/// refused outright) and the old screen-data patch points are
/// replaced by the MenuPart methods here + the block entity's
/// `menu_button`/`menu_quick_move` above + the `menu_clicked` and
/// `menu_extra_data` hooks in lib.rs. See DECOMP-STATUS.md.
pub struct PlutoMenuPart;

#[mod_api::horizon_part]
impl MenuPart for PlutoMenuPart {
    /// Which slots accept what (the answer rides the event).
    fn menu_slot_rules(
        &self,
        host: &dyn Host,
        event: &mut MenuSlotRulesEvent<'_>,
    ) {
        crate::behavior::menus::menu_slot_rules(host, event);
    }

    /// Whether the menu is still valid for its viewer.
    fn menu_still_valid(
        &self,
        context: &dyn LoopContext,
        event: &mut MenuStillValidEvent<'_>,
    ) {
        let _ = (context, event);
    }

    /// Recipe-book transfer into this menu.
    fn menu_transfer(
        &self,
        host: &mut dyn ServerHost,
        event: &mut MenuTransferEvent<'_>,
    ) -> Option<RecipeTransferResult> {
        let _ = (host, event);
        None
    }
}
