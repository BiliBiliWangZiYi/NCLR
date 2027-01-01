//! Slot listeners: the receiving handlers for the `[[inject]]`
//! declarations in `horizon-mod.toml` (Slot pass, (b) rows).
//!
//! Each handler is named by its declaration's `with` and takes the
//! point's record as `&mut`. The generated listener alias (SDK
//! source: horizon-mod-point-shape, `Shape::api_items`) is
//! `mod_points::listeners::<Point>Listener = fn(host…, args: &mut
//! <Point>Args)` — the host parameter's exact form follows the
//! point's receiver and side and is part of the generated alias;
//! the skeleton handlers take the record only, and each handler's
//! doc names its alias and point. Bodies are skeletons: the "no
//! opinion" answer (no cancellation, no result, no mutation), so
//! the subscriptions exist and compile; behaviour lands per
//! surface behind these same signatures.
//!
//! Only rows whose point is listed in the pinned build's
//! points.json WITHOUT an `api_refusal` have handlers here. The
//! remaining (b) rows are recorded in SLOT-STATUS.md with their
//! blocking reasons; no declaration was invented for them.

use crate::slot_records::*;

/// Classification row 1 — `[[inject]]` id `advancement-event-drain`, head place at
/// `horizon_client::game::advancements::Game<'_>::tick_advancements`.
/// Generated listener: `mod_points::listeners::TickAdvancementsListener`,
/// record `mod_points::TickAdvancementsArgs` (stand-in: `crate::slot_records::TickAdvancementsArgs`).
pub fn advancement_event_drain(args: &mut TickAdvancementsArgs) {
    let _ = args;
}

/// Classification row 3 — `[[inject]]` id `advancement-tag-index`, head place at
/// `horizon_client::game::advancements::Game<'_>::inventory_index`.
/// Generated listener: `mod_points::listeners::InventoryIndexListener`,
/// record `mod_points::InventoryIndexArgs` (stand-in: `crate::slot_records::InventoryIndexArgs`).
pub fn advancement_tag_index(args: &mut InventoryIndexArgs) {
    let _ = args;
}

/// Classification row 8 — `[[inject]]` id `click-buttons`, head place at
/// `horizon_client::game::creative_screen::Game<'_>::click_creative`.
/// Generated listener: `mod_points::listeners::ClickCreativeListener`,
/// record `mod_points::ClickCreativeArgs` (stand-in: `crate::slot_records::ClickCreativeArgs`).
/// Point resolution: fuzzy-hint — the classification's target
/// `horizon_client::game::Game<'_>::click_creative` is listed in this build at the `at` path above.
pub fn click_buttons(args: &mut ClickCreativeArgs) {
    let _ = args;
}

/// Classification row 20 — `[[inject]]` id `equipment-ordinary-replacement`, head place at
/// `horizon_client::game::creatures::Game<'_>::hurt_player_from`.
/// Generated listener: `mod_points::listeners::HurtPlayerFromListener`,
/// record `mod_points::HurtPlayerFromArgs` (stand-in: `crate::slot_records::HurtPlayerFromArgs`).
pub fn equipment_ordinary_replacement(args: &mut HurtPlayerFromArgs) {
    let _ = args;
}

/// Classification row 22 — `[[inject]]` id `inventory-advancement-components`, head place at
/// `horizon_client::game::advancements::Game<'_>::check_inventory_trigger`.
/// Generated listener: `mod_points::listeners::CheckInventoryTriggerListener`,
/// record `mod_points::CheckInventoryTriggerArgs` (stand-in: `crate::slot_records::CheckInventoryTriggerArgs`).
pub fn inventory_advancement_components(args: &mut CheckInventoryTriggerArgs) {
    let _ = args;
}

/// Classification row 26 — `[[inject]]` id `pluto-advancement-event-drain`, head place at
/// `horizon_client::game::advancements::Game<'_>::tick_advancements`.
/// Generated listener: `mod_points::listeners::TickAdvancementsListener`,
/// record `mod_points::TickAdvancementsArgs` (stand-in: `crate::slot_records::TickAdvancementsArgs`).
pub fn pluto_advancement_event_drain(args: &mut TickAdvancementsArgs) {
    let _ = args;
}

/// Classification row 27 — `[[inject]]` id `pluto-advancement-function-reward`, head place at
/// `horizon_client::game::functions::Game<'_>::run_advancement_reward_function`.
/// Generated listener: `mod_points::listeners::RunAdvancementRewardFunctionListener`,
/// record `mod_points::RunAdvancementRewardFunctionArgs` (stand-in: `crate::slot_records::RunAdvancementRewardFunctionArgs`).
pub fn pluto_advancement_function_reward(args: &mut RunAdvancementRewardFunctionArgs) {
    let _ = args;
}

/// Classification row 28 — `[[inject]]` id `pluto-advancement-tag-index`, head place at
/// `horizon_client::game::advancements::Game<'_>::inventory_index`.
/// Generated listener: `mod_points::listeners::InventoryIndexListener`,
/// record `mod_points::InventoryIndexArgs` (stand-in: `crate::slot_records::InventoryIndexArgs`).
pub fn pluto_advancement_tag_index(args: &mut InventoryIndexArgs) {
    let _ = args;
}

/// Classification row 54 — `[[inject]]` id `pluto-block-remove-drain-head`, head place at
/// `horizon_client::game::spill::Game<'_>::flush_spill`.
/// Generated listener: `mod_points::listeners::FlushSpillListener`,
/// record `mod_points::FlushSpillArgs` (stand-in: `crate::slot_records::FlushSpillArgs`).
pub fn pluto_block_remove_drain_head(args: &mut FlushSpillArgs) {
    let _ = args;
}

/// Classification row 60 — `[[inject]]` id `pluto-break-complete-return`, return place at
/// `horizon_client::game::block_breaking::Game<'_>::player_break_block`.
/// Generated listener: `mod_points::listeners::PlayerBreakBlockReturnListener`,
/// record `mod_points::PlayerBreakBlockArgs` (stand-in: `crate::slot_records::PlayerBreakBlockArgs`).
pub fn pluto_break_complete_return(args: &mut PlayerBreakBlockArgs) {
    let _ = args;
}

/// Classification row 62 — `[[inject]]` id `pluto-contact-sound-flush`, head place at
/// `horizon_client::game::potions::Game<'_>::tick_mob_effects`.
/// Generated listener: `mod_points::listeners::TickMobEffectsListener`,
/// record `mod_points::TickMobEffectsArgs` (stand-in: `crate::slot_records::TickMobEffectsArgs`).
pub fn pluto_contact_sound_flush(args: &mut TickMobEffectsArgs) {
    let _ = args;
}

/// Classification row 63 — `[[inject]]` id `pluto-cooking-recipes-tick`, head place at
/// `horizon_client::game::creatures::Game<'_>::tick_creatures`.
/// Generated listener: `mod_points::listeners::TickCreaturesListener`,
/// record `mod_points::TickCreaturesArgs` (stand-in: `crate::slot_records::TickCreaturesArgs`).
pub fn pluto_cooking_recipes_tick(args: &mut TickCreaturesArgs) {
    let _ = args;
}

/// Classification row 66 — `[[inject]]` id `pluto-crafting-special-synced`, head place at
/// `horizon_client::game::native_recipes::Game<'_>::recipes_received_now`.
/// Generated listener: `mod_points::listeners::RecipesReceivedNowListener`,
/// record `mod_points::RecipesReceivedNowArgs` (stand-in: `crate::slot_records::RecipesReceivedNowArgs`).
pub fn pluto_crafting_special_synced(args: &mut RecipesReceivedNowArgs) {
    let _ = args;
}

/// Classification row 73 — `[[inject]]` id `pluto-entity-drain`, head place at
/// `horizon_client::game::passengers::Game<'_>::sync_riders`.
/// Generated listener: `mod_points::listeners::SyncRidersListener`,
/// record `mod_points::SyncRidersArgs` (stand-in: `crate::slot_records::SyncRidersArgs`).
pub fn pluto_entity_drain(args: &mut SyncRidersArgs) {
    let _ = args;
}

/// Classification row 77 — `[[inject]]` id `pluto-entity-seat-player`, head place at
/// `horizon_client::game::seats::Game<'_>::seat`.
/// Generated listener: `mod_points::listeners::SeatListener`,
/// record `mod_points::SeatArgs` (stand-in: `crate::slot_records::SeatArgs`).
pub fn pluto_entity_seat_player(args: &mut SeatArgs) {
    let _ = args;
}

/// Classification row 88 — `[[inject]]` id `pluto-fishing-holds-rod-head`, head place at
/// `horizon_client::game::fishing::Game<'_>::holds_rod`.
/// Generated listener: `mod_points::listeners::HoldsRodListener`,
/// record `mod_points::HoldsRodArgs` (stand-in: `crate::slot_records::HoldsRodArgs`).
pub fn pluto_fishing_holds_rod_head(args: &mut HoldsRodArgs) {
    let _ = args;
}

/// Classification row 89 — `[[inject]]` id `pluto-fishing-tick-head`, head place at
/// `horizon_client::game::fishing::Game<'_>::tick_fishing`.
/// Generated listener: `mod_points::listeners::TickFishingListener`,
/// record `mod_points::TickFishingArgs` (stand-in: `crate::slot_records::TickFishingArgs`).
pub fn pluto_fishing_tick_head(args: &mut TickFishingArgs) {
    let _ = args;
}

/// Classification row 95 — `[[inject]]` id `pluto-hanging-frame-hit`, return place at
/// `horizon_client::game::frames::Game<'_>::hit_frame`.
/// Generated listener: `mod_points::listeners::HitFrameReturnListener`,
/// record `mod_points::HitFrameArgs` (stand-in: `crate::slot_records::HitFrameArgs`).
pub fn pluto_hanging_frame_hit(args: &mut HitFrameArgs) {
    let _ = args;
}

/// Classification row 99 — `[[inject]]` id `pluto-hanging-frame-tick`, head place at
/// `horizon_client::game::frames::Game<'_>::tick_item_frames`.
/// Generated listener: `mod_points::listeners::TickItemFramesListener`,
/// record `mod_points::TickItemFramesArgs` (stand-in: `crate::slot_records::TickItemFramesArgs`).
pub fn pluto_hanging_frame_tick(args: &mut TickItemFramesArgs) {
    let _ = args;
}

/// Classification row 104 — `[[inject]]` id `pluto-hanging-stand-tick-after`, head place at
/// `horizon_client::game::cushions::Game<'_>::tick_cushions`.
/// Generated listener: `mod_points::listeners::TickCushionsListener`,
/// record `mod_points::TickCushionsArgs` (stand-in: `crate::slot_records::TickCushionsArgs`).
pub fn pluto_hanging_stand_tick_after(args: &mut TickCushionsArgs) {
    let _ = args;
}

/// Classification row 105 — `[[inject]]` id `pluto-hanging-stand-tick-head`, head place at
/// `horizon_client::game::armor_stands::Game<'_>::tick_armor_stands`.
/// Generated listener: `mod_points::listeners::TickArmorStandsListener`,
/// record `mod_points::TickArmorStandsArgs` (stand-in: `crate::slot_records::TickArmorStandsArgs`).
pub fn pluto_hanging_stand_tick_head(args: &mut TickArmorStandsArgs) {
    let _ = args;
}

/// Classification row 108 — `[[inject]]` id `pluto-highlight-border-head`, head place at
/// `horizon_client::game::Game<'_>::tick`.
/// Generated listener: `mod_points::listeners::TickListener`,
/// record `mod_points::TickArgs` (stand-in: `crate::slot_records::TickArgs`).
pub fn pluto_highlight_border_head(args: &mut TickArgs) {
    let _ = args;
}

/// Classification row 110 — `[[inject]]` id `pluto-inventory-advancement-components`, head place at
/// `horizon_client::game::advancements::Game<'_>::check_inventory_trigger`.
/// Generated listener: `mod_points::listeners::CheckInventoryTriggerListener`,
/// record `mod_points::CheckInventoryTriggerArgs` (stand-in: `crate::slot_records::CheckInventoryTriggerArgs`).
pub fn pluto_inventory_advancement_components(args: &mut CheckInventoryTriggerArgs) {
    let _ = args;
}

/// Classification row 124 — `[[inject]]` id `pluto-item-shear-mob`, head place at
/// `horizon_client::game::creatures::Game<'_>::interact_shear_mob`.
/// Generated listener: `mod_points::listeners::InteractShearMobListener`,
/// record `mod_points::InteractShearMobArgs` (stand-in: `crate::slot_records::InteractShearMobArgs`).
pub fn pluto_item_shear_mob(args: &mut InteractShearMobArgs) {
    let _ = args;
}

/// Classification row 125 — `[[inject]]` id `pluto-item-shear-saddle`, head place at
/// `horizon_client::game::mounts::Game<'_>::shear_saddle`.
/// Generated listener: `mod_points::listeners::ShearSaddleListener`,
/// record `mod_points::ShearSaddleArgs` (stand-in: `crate::slot_records::ShearSaddleArgs`).
pub fn pluto_item_shear_saddle(args: &mut ShearSaddleArgs) {
    let _ = args;
}

/// Classification row 144 — `[[inject]]` id `pluto-map-tick-head`, head place at
/// `horizon_client::game::maps::Game<'_>::tick_maps`.
/// Generated listener: `mod_points::listeners::TickMapsListener`,
/// record `mod_points::TickMapsArgs` (stand-in: `crate::slot_records::TickMapsArgs`).
pub fn pluto_map_tick_head(args: &mut TickMapsArgs) {
    let _ = args;
}

/// Classification row 145 — `[[inject]]` id `pluto-map-tick-return`, head place at
/// `horizon_client::game::maps::Game<'_>::tick_lodestone_compasses`.
/// Generated listener: `mod_points::listeners::TickLodestoneCompassesListener`,
/// record `mod_points::TickLodestoneCompassesArgs` (stand-in: `crate::slot_records::TickLodestoneCompassesArgs`).
pub fn pluto_map_tick_return(args: &mut TickLodestoneCompassesArgs) {
    let _ = args;
}

/// Classification row 151 — `[[inject]]` id `pluto-menu-equipment-slot`, head place at
/// `horizon_client::game::native_menu_refs::Game<'_>::menu_slot`.
/// Generated listener: `mod_points::listeners::MenuSlotListener`,
/// record `mod_points::MenuSlotArgs` (stand-in: `crate::slot_records::MenuSlotArgs`).
/// Point resolution: fuzzy-hint — the classification's target
/// `horizon_client::game::remote::Game<'_>::menu_slot` is listed in this build at the `at` path above.
pub fn pluto_menu_equipment_slot(args: &mut MenuSlotArgs) {
    let _ = args;
}

/// Classification row 157 — `[[inject]]` id `pluto-menu-switch-guest-flush`, return place at
/// `horizon_client::game::lan_stations::Game<'_>::lan_station_button`.
/// Generated listener: `mod_points::listeners::LanStationButtonReturnListener`,
/// record `mod_points::LanStationButtonArgs` (stand-in: `crate::slot_records::LanStationButtonArgs`).
pub fn pluto_menu_switch_guest_flush(args: &mut LanStationButtonArgs) {
    let _ = args;
}

/// Classification row 160 — `[[inject]]` id `pluto-mob-effect-apply-tick`, head place at
/// `horizon_client::game::lan_attributes::Game<'_>::update_player_attributes`.
/// Generated listener: `mod_points::listeners::UpdatePlayerAttributesListener`,
/// record `mod_points::UpdatePlayerAttributesArgs` (stand-in: `crate::slot_records::UpdatePlayerAttributesArgs`).
pub fn pluto_mob_effect_apply_tick(args: &mut UpdatePlayerAttributesArgs) {
    let _ = args;
}

/// Classification row 170 — `[[inject]]` id `pluto-projectile-flight-return`, head place at
/// `horizon_client::game::fangs::Game<'_>::tick_fangs`.
/// Generated listener: `mod_points::listeners::TickFangsListener`,
/// record `mod_points::TickFangsArgs` (stand-in: `crate::slot_records::TickFangsArgs`).
pub fn pluto_projectile_flight_return(args: &mut TickFangsArgs) {
    let _ = args;
}

/// Classification row 183 — `[[inject]]` id `pluto-skull-worn-kind`, head place at
/// `horizon_client::game::armor_stands::skull_kind`.
/// Generated listener: `mod_points::listeners::GameArmorStandsSkullKindListener`,
/// record `mod_points::GameArmorStandsSkullKindArgs` (stand-in: `crate::slot_records::GameArmorStandsSkullKindArgs`).
pub fn pluto_skull_worn_kind(args: &mut GameArmorStandsSkullKindArgs) {
    let _ = args;
}

/// Classification row 188 — `[[inject]]` id `pluto-spawn-placement-permit`, return place at
/// `horizon_client::game::natural_spawning::Game<'_>::spawn_natural`.
/// Generated listener: `mod_points::listeners::SpawnNaturalReturnListener`,
/// record `mod_points::SpawnNaturalArgs` (stand-in: `crate::slot_records::SpawnNaturalArgs`).
pub fn pluto_spawn_placement_permit(args: &mut SpawnNaturalArgs) {
    let _ = args;
}

/// Classification row 196 — `[[inject]]` id `pluto-trade-offers`, head place at
/// `horizon_client::game::trading::Game<'_>::offers_from_set`.
/// Generated listener: `mod_points::listeners::OffersFromSetListener`,
/// record `mod_points::OffersFromSetArgs` (stand-in: `crate::slot_records::OffersFromSetArgs`).
pub fn pluto_trade_offers(args: &mut OffersFromSetArgs) {
    let _ = args;
}

/// Classification row 197 — `[[inject]]` id `pluto-world-contact-begin`, head place at
/// `horizon_client::game::creatures::Game<'_>::tick_creature_entities`.
/// Generated listener: `mod_points::listeners::TickCreatureEntitiesListener`,
/// record `mod_points::TickCreatureEntitiesArgs` (stand-in: `crate::slot_records::TickCreatureEntitiesArgs`).
pub fn pluto_world_contact_begin(args: &mut TickCreatureEntitiesArgs) {
    let _ = args;
}

/// Classification row 204 — `[[inject]]` id `recipe-placement-click`, head place at
/// `horizon_client::game::native_hooks::base::Game<'_>::place_recipe`.
/// Generated listener: `mod_points::listeners::PlaceRecipeListener`,
/// record `mod_points::PlaceRecipeArgs` (stand-in: `crate::slot_records::PlaceRecipeArgs`).
/// Point resolution: fuzzy-hint — the classification's target
/// `horizon_client::game::recipe_book::Game<'_>::place_recipe` is listed in this build at the `at` path above.
pub fn recipe_placement_click(args: &mut PlaceRecipeArgs) {
    let _ = args;
}

/// Classification row 210 — `[[inject]]` id `server-stopped-dedicated`, return place at
/// `horizon_client::game::dedicated::Game<'_>::run_dedicated`.
/// Generated listener: `mod_points::listeners::RunDedicatedReturnListener`,
/// record `mod_points::RunDedicatedArgs` (stand-in: `crate::slot_records::RunDedicatedArgs`).
pub fn server_stopped_dedicated(args: &mut RunDedicatedArgs) {
    let _ = args;
}
