//! Stand-in records for the `[[inject]]` slot listeners.
//!
//! At staging, the launcher's build generates one record struct per
//! injection point into the `mod_points` crate, from the pinned
//! build's `points.json` (SDK source: horizon-mod-point-shape,
//! `Shape::record_item`). That generated crate ships only as a
//! compiled rmeta in the prebuilt SDK tarballs — its source is not
//! in the SDK source tree — so the skeleton carries one stand-in
//! per point here, under the exact generated name, with the
//! point's API argument list and outcome documented from
//! points.json. The swap at staging is a path change:
//! `crate::slot_records::X` -> `mod_points::X`, plus the generated
//! field set. Fields are not materialised here: their API types
//! are themselves generated (engine mirrors), and inventing them
//! would fake a surface the pin does not ship in source form.
//!
//! Outcome, per the generated contract (`Shape::record_item`): a
//! point whose `returns` is `cancel` carries `cancel: bool` (a head
//! listener sets it to skip the body); `result` carries
//! `result: Option<T>` (a head listener sets it to return early;
//! return listeners find and may change the value there); `none`
//! carries neither.

/// `horizon_client::game::advancements::Game<'_>::check_inventory_trigger`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `51ea78a5d7eab3542a335484a2955f91`;
/// side `both`, host `both`.
pub struct CheckInventoryTriggerArgs;

/// `horizon_client::game::creative_screen::Game<'_>::click_creative`
///
/// API arguments (points.json):
/// - `right`: `bool`
/// Outcome field: `cancel: bool`. Signature hash `e004b2216bab3a9bcafb3bbc320fad23`;
/// side `both`, host `both`.
pub struct ClickCreativeArgs;

/// `horizon_client::game::spill::Game<'_>::flush_spill`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `7bea4dd44f22ac272277c1a1735ded54`;
/// side `both`, host `both`.
pub struct FlushSpillArgs;

/// `horizon_client::game::armor_stands::skull_kind`
///
/// API arguments (points.json):
/// - `item`: `&str`
/// Outcome field: neither `cancel` nor `result`. Signature hash `6bd6402cbbd8bb75711d133726f9876a`;
/// side `none`, host `none`.
pub struct GameArmorStandsSkullKindArgs;

/// `horizon_client::game::frames::Game<'_>::hit_frame`
///
/// API arguments (points.json):
/// - `i`: `usize`
/// - `by_player`: `bool`
/// - `creative`: `bool`
/// Outcome field: `cancel: bool`. Signature hash `3442474cb7fff62bde2cdd4bb4086214`;
/// side `both`, host `both`.
pub struct HitFrameArgs;

/// `horizon_client::game::fishing::Game<'_>::holds_rod`
/// API arguments (points.json): none.
/// Outcome field: `result: Option<bool>`. Signature hash `a6cd59c5ee419327f91c92f530da6781`;
/// side `both`, host `host`.
pub struct HoldsRodArgs;

/// `horizon_client::game::creatures::Game<'_>::hurt_player_from`
///
/// API arguments (points.json):
/// - `amount`: `f32`
/// - `from`: `Option < [f64 ; 3] >`
/// - `damage_type`: `&str`
/// - `known`: `Option < Option < u32 > >`
/// - `by_creative_player`: `bool`
/// Outcome field: `result: Option<bool>`. Signature hash `0a39705741a177a82fe1cad1702bb8fb`;
/// side `both`, host `both`.
pub struct HurtPlayerFromArgs;

/// `horizon_client::game::creatures::Game<'_>::interact_shear_mob`
///
/// API arguments (points.json):
/// - `index`: `usize`
/// - `shears`: `bool`
/// Outcome field: `result: Option<bool>`. Signature hash `af3982fa2b6a4aec6de500aed518987e`;
/// side `both`, host `both`.
pub struct InteractShearMobArgs;

/// `horizon_client::game::advancements::Game<'_>::inventory_index`
/// API arguments (points.json): none.
/// Outcome field: neither `cancel` nor `result`. Signature hash `d347337ec240ae00c8875bc613037f1a`;
/// side `both`, host `both`.
pub struct InventoryIndexArgs;

/// `horizon_client::game::lan_stations::Game<'_>::lan_station_button`
///
/// API arguments (points.json):
/// - `conn`: `u32`
/// - `window`: `i32`
/// - `id`: `i32`
/// Outcome field: `cancel: bool`. Signature hash `166f519a55d25d5453df1e24b4c631ee`;
/// side `both`, host `both`.
pub struct LanStationButtonArgs;

/// `horizon_client::game::native_menu_refs::Game<'_>::menu_slot`
///
/// API arguments (points.json):
/// - `menu`: `MenuRef`
/// - `slot`: `usize`
/// Outcome field: neither `cancel` nor `result`. Signature hash `f0775608ff53e71b3c1b59ec711b426d`;
/// side `both`, host `host`.
pub struct MenuSlotArgs;

/// `horizon_client::game::trading::Game<'_>::offers_from_set`
///
/// API arguments (points.json):
/// - `set`: `&str`
/// - `variant`: `&str`
/// - `origin`: `[f64 ; 3]`
/// Outcome field: neither `cancel` nor `result`. Signature hash `356767317a2417920abc0658533b447a`;
/// side `both`, host `both`.
pub struct OffersFromSetArgs;

/// `horizon_client::game::native_hooks::base::Game<'_>::place_recipe`
///
/// API arguments (points.json):
/// - `book_id`: `i32`
/// - `all`: `bool`
/// Outcome field: `cancel: bool`. Signature hash `0a0544d51d89dae4e7f905749f087c2f`;
/// side `both`, host `both`.
pub struct PlaceRecipeArgs;

/// `horizon_client::game::block_breaking::Game<'_>::player_break_block`
///
/// API arguments (points.json):
/// - `pos`: `[i32 ; 3]`
/// Outcome field: neither `cancel` nor `result`. Signature hash `e4297eb9568baf1c371e45d9d6d8f52e`;
/// side `both`, host `both`.
pub struct PlayerBreakBlockArgs;

/// `horizon_client::game::native_recipes::Game<'_>::recipes_received_now`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `cf5a8c3032b1a3108eb261aad62c9b94`;
/// side `both`, host `both`.
pub struct RecipesReceivedNowArgs;

/// `horizon_client::game::functions::Game<'_>::run_advancement_reward_function`
///
/// API arguments (points.json):
/// - `id`: `&str`
/// Outcome field: `cancel: bool`. Signature hash `44e452ba6fea607227371ae87b2aac56`;
/// side `both`, host `both`.
pub struct RunAdvancementRewardFunctionArgs;

/// `horizon_client::game::dedicated::Game<'_>::run_dedicated`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `ffb0e11f2b7b4a1afa516fecd9590c81`;
/// side `both`, host `both`.
pub struct RunDedicatedArgs;

/// `horizon_client::game::seats::Game<'_>::seat`
///
/// API arguments (points.json):
/// - `id`: `u32`
/// Outcome field: neither `cancel` nor `result`. Signature hash `1db6132ba333ff0221d455eb8fc7223c`;
/// side `both`, host `host`.
pub struct SeatArgs;

/// `horizon_client::game::mounts::Game<'_>::shear_saddle`
///
/// API arguments (points.json):
/// - `index`: `usize`
/// - `item`: `&str`
/// Outcome field: `result: Option<Option<bool>>`. Signature hash `bdc1efc28e317b402b5e73ef1eded6c6`;
/// side `both`, host `both`.
pub struct ShearSaddleArgs;

/// `horizon_client::game::natural_spawning::Game<'_>::spawn_natural`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `cebee42ebdefbf1fa347105ba7f87582`;
/// side `both`, host `both`.
pub struct SpawnNaturalArgs;

/// `horizon_client::game::passengers::Game<'_>::sync_riders`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `61cb6b75ac3ccdec90d4cc9bf7a2737f`;
/// side `both`, host `both`.
pub struct SyncRidersArgs;

/// `horizon_client::game::advancements::Game<'_>::tick_advancements`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `5abac4b34fe11b41b6bd1101cb9193df`;
/// side `both`, host `both`.
pub struct TickAdvancementsArgs;

/// `horizon_client::game::Game<'_>::tick`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `1f858a7a45c8558ca02482b1485010ee`;
/// side `both`, host `both`.
pub struct TickArgs;

/// `horizon_client::game::armor_stands::Game<'_>::tick_armor_stands`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `136ae87d1cc9fe2567ecd3e8da7f7ccb`;
/// side `both`, host `both`.
pub struct TickArmorStandsArgs;

/// `horizon_client::game::creatures::Game<'_>::tick_creature_entities`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `bd4ac885767518fa2d8ac9495c9e889f`;
/// side `both`, host `both`.
pub struct TickCreatureEntitiesArgs;

/// `horizon_client::game::creatures::Game<'_>::tick_creatures`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `3b0a03ba8d57f1dea103b9f4ed9a043a`;
/// side `both`, host `both`.
pub struct TickCreaturesArgs;

/// `horizon_client::game::cushions::Game<'_>::tick_cushions`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `8a7f8f75758aa52a3a5e3cba99b37cda`;
/// side `both`, host `both`.
pub struct TickCushionsArgs;

/// `horizon_client::game::fangs::Game<'_>::tick_fangs`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `ed527f28e15f6a8b5078e78617134212`;
/// side `both`, host `both`.
pub struct TickFangsArgs;

/// `horizon_client::game::fishing::Game<'_>::tick_fishing`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `b688078f4043b0a9039675bd06b2d0a3`;
/// side `both`, host `both`.
pub struct TickFishingArgs;

/// `horizon_client::game::frames::Game<'_>::tick_item_frames`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `7fe856dccb87f24d38fef45a0781561d`;
/// side `both`, host `both`.
pub struct TickItemFramesArgs;

/// `horizon_client::game::maps::Game<'_>::tick_lodestone_compasses`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `5b2a48bcb6cd0966f3430abd8e72f1d0`;
/// side `both`, host `both`.
pub struct TickLodestoneCompassesArgs;

/// `horizon_client::game::maps::Game<'_>::tick_maps`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `3e2604d36587a6c05ee981b5b9ff4c2d`;
/// side `both`, host `both`.
pub struct TickMapsArgs;

/// `horizon_client::game::potions::Game<'_>::tick_mob_effects`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `2b5fb59a601ebc38b3f35338f0adfcb5`;
/// side `both`, host `both`.
pub struct TickMobEffectsArgs;

/// `horizon_client::game::lan_attributes::Game<'_>::update_player_attributes`
/// API arguments (points.json): none.
/// Outcome field: `cancel: bool`. Signature hash `755b6ac7e2c6ef9a293e9c2111d0e4c7`;
/// side `both`, host `both`.
pub struct UpdatePlayerAttributesArgs;
