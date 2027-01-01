//! PlutoLib for the Horizon NEW mod API — bridge skeleton (step 2, item 2).
//!
//! One `impl Hooks` at the crate root (the API's one-mod-one-impl rule,
//! horizon-mod-api/src/lib.rs:10-35), a `register` that wires the
//! skeleton's Parts and declarations into the `Registrar`, and the
//! surface modules the (a)-class rows hang off:
//!
//! - [`fluid`] — A1a, the fluid Capability face, with requirement R1
//!   (trades answered at the clicked block) baked into its shape.
//! - [`parts`] — the Part shells (block / tank block entity / menu).
//! - [`handles`] — PlutoLib's handle types over the API's handles.
//! - [`slots`] + [`slot_records`] — the Slot pass: `[[inject]]`
//!   listeners for the classification's (b) rows whose point is listed
//!   in the pinned build's points.json without an `api_refusal`
//!   (37 of 123 rows; the rest are recorded with reasons in
//!   ~/workspace/horizon-newapi-impl/SLOT-STATUS.md).
//! - [`payloads`] + [`stack_data`] — the decomposition pass: the
//!   classification's (d) rows re-expressed as compositions of API
//!   primitives (typed payloads, the crafting / creative-tab /
//!   recipe-source / damage / menu-data hooks, wire-by-design stack
//!   data). 18 of 22 rows decomposed; the 4 blocked rows and their
//!   missing primitive are recorded in
//!   ~/workspace/horizon-newapi-impl/DECOMP-STATUS.md.
//! - [`r2_menu`] — the R2 prototype: a 256-slot-class menu on the
//!   native MenuPart / menu-extra-data path, proving menu data
//!   delivery (open + data channel + client read-back + click
//!   round-trip + close) before any Tinkers menu is ported. The
//!   verdict is recorded in
//!   ~/workspace/horizon-newapi-impl/R2-STATUS.md.
//!
//! Scope: the classification's (a) rows (Part 1: 34 rows; Part 2:
//! 13 rows) plus the Slot pass above. The Slot pass's 12 re-routed
//! rows are wired as well: `fall_on` and the reload family were
//! already in the skeleton, and the remaining six named receivers
//! (break speed, HUD draw, visibility, special model renderers,
//! conversion pre/post, the item family) are wired in the hook-wire
//! pass — see ~/workspace/horizon-newapi-impl/HOOKWIRE-STATUS.md.
//! The native-route pass
//! ((c), 19 rows) is a later step; no gap is filed
//! from here. Hook and handler bodies are skeletons: each takes its
//! event/record and gives the "no opinion" answer, so the
//! subscriptions exist and compile; behaviour lands per surface
//! behind these same signatures.
//!
//! The shared API shape now stands at the crate root as well: the
//! master crate's host-independent surface (`pure`, vendored
//! verbatim) is re-exported flat through the master crate's own
//! `exports` list, with `movement` and the entry-point names
//! (`ModHooks`, `no_hooks`, `hooks`) beside it — see
//! ~/workspace/horizon-newapi-impl/SURFACE-STATUS.md for coverage,
//! the wired-vs-inert split, and every shape decision.
//!
//! Pinned SDK: upstream exact-build f1bb66f353cf67f2aa4665293fc75c8d91186fc7
//! (2026-11-22 nightly; horizon-mod-api source in
//! ~/workspace/horizon-sdk-probe/sdk-f1bb66f353cf67f2aa4665293fc75c8d91186fc7).
//! Re-pinned from fork build 4dc6455d in step 1 of the migration's
//! second stage — see ~/workspace/plutolib-horizon-modapi/STEP1-REPORT.md.
//! The step-0 re-judged rows are wired below (the `living_fall` /
//! `living_jump_power` / `client_level_unload` hooks here and
//! `block_path_type` in [`parts`]), and the FAMILY-A names
//! (`menu_clicked`, `menu_quick_move`, `screen_opening`,
//! `register_particle_providers`) are confirmed exact against this
//! pin's generated traits and surface.json.

pub mod fluid;
pub mod handles;
pub mod parts;
pub mod payloads;
pub mod r2_menu;
pub mod slot_records;
pub mod slots;
pub mod stack_data;

// --- The shared API shape (SURFACE-STATUS.md) ----------------------
// `pure` is PlutoLib's host-independent API surface, vendored verbatim
// from the master crate (`pluto-lib/mod/api/src/pure`) — the same
// source the Sunrise tree carries — and `exports` is the master
// crate's own root re-export list, so the flat root names a consumer
// imports (`pluto_lib::BlockPos`, `pluto_lib::item_api_v1`, …) are the
// shared shape by construction, not by re-typing. `movement` is the
// master crate's `pluto_movement` API crate vendored as a module (the
// master crate re-exports that crate as `pluto_lib::movement`).
// `entry` carries the entry-point names (`ModHooks`, `no_hooks`)
// over this platform's `mod_api::Hooks`; `hooks` itself is
// generated at the root by the `#[horizon_mod]` macro below.
// Vendored verbatim from the master crate (see above); the master
// sources' own lint noise is allowed at this boundary rather than
// edited out of the vendored files, so the copy stays byte-identical
// and re-vendoring is a plain file copy. The three allowed lints:
// `unused_imports` / `unused_mut` (noise in the master sources
// themselves) and `dead_code` (the surface's `pub(crate)` plumbing,
// which the master crate's `hooks.rs` consumes; here it waits for
// the per-surface bridge wiring that lands behind these signatures).
#[allow(unused_imports, unused_mut, dead_code)]
pub mod pure;
pub mod behavior;
mod exports;
pub mod movement;
mod entry;

pub use crate::entry::{no_hooks, ModHooks};
pub use crate::exports::*;

/// The declared-settings bridge entries a consumer's own hooks call
/// (see [`behavior::settings`]): `register_declared` from its
/// register hook, `setting_changed` forwarded from its
/// `setting_changed` hook.
pub use crate::behavior::settings::{register_declared, setting_changed};

use mod_api::{
    AddServerReloadListenersEvent, AttackEntityEvent, BreakBlockEvent,
    BuildCreativeModeTabContentsEvent,
    ChunkLoadEvent, ChunkUnloadEvent, ClientDisconnectingEvent, ClientHost,
    ClientInformationUpdatedEvent, ClientLevelUnloadEvent, ClientPlayerLoggingInEvent,
    ClientSetupEvent, CriticalHitEvent, DataLoadContext,
    EntityInteractEvent, EntityTickPostEvent, EntityTickPreEvent, FinalizeSpawnEvent,
    Flow, GuiLayerDrawEvent, Hooks, Host, HostSide, IngredientEvent, IngredientTestEvent,
    InteractionResult, ItemCraftedEvent, ItemDespawnEvent, ItemSpawnEvent,
    LeftClickBlockEvent,
    LevelTickPostEvent, LevelTickPreEvent,
    LivingConversionPostEvent, LivingConversionPreEvent, LivingDamagePostEvent,
    LivingDamagePreEvent, LivingDeathEvent, LivingExperienceDropEvent, LivingFallEvent,
    LivingIncomingDamageEvent,
    LivingJumpEvent, LivingJumpPowerEvent, LivingKnockbackEvent,
    LivingVisibilityEvent, LootDropsEvent, LootFunctionEvent, MenuClickedEvent,
    MenuClosedEvent, MenuExtraDataEvent, MobSpawnedEvent, MovementInputEvent,
    PlayerAttackCooldownResetEvent, PlayerBreakSpeedEvent,
    PlayerFishEvent, PlayerLoggedInEvent, PlayerLoggedOutEvent, PlayerTickPostEvent,
    PlayerTickPreEvent, PrepareItemCraftEvent,
    RecipeSourcesEvent, RegisterCommandsEvent, RegisterParticleProvidersEvent,
    RegisterSpecialModelRendererEvent, Registrar, RegistrationContext,
    RightClickBlockEvent, RightClickItemEvent, RunModCommandEvent, ScreenOpening,
    RenderLevelStageEvent,
    ScreenOpeningEvent, ScreenRenderPostEvent, ServerAboutToStartEvent, ServerHost,
    ServerStoppedEvent, ServerStoppingEvent, ServerTickEvent, SettingChangedEvent,
    TagsUpdatedEvent, LevelRandomHost, LoopContext,
};

use parts::{PlutoBlockPart, PlutoItemPart, PlutoMenuPart, PlutoTankPart};

/// The mod: PlutoLib's bridge. Stateless at this skeleton stage — the
/// API calls each hook with the host, and state lives in the game's
/// holders (block entity compounds, attachments), not in the mod.
#[derive(Default)]
pub struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Registration: everything the skeleton declares, in one place.
    ///
    /// - A generic block Part on a placeholder PlutoLib block key
    ///   (the bonemeal/placement/tick/shape family).
    /// - A tank block: its Part, its block entity type + Part (the old
    ///   factory weave is abolished — Part 1 row 42 is Registrar +
    ///   BlockEntityPart), and its fluid tanks declaration (A1a).
    /// - A menu Part on a placeholder PlutoLib menu type (A2a).
    /// - An item Part on a placeholder PlutoLib item key (the Part
    ///   half of slot-pass re-routed row #115).
    /// - The typed custom-data payload channel (decomposition rows
    ///   9 + 209 — see [`payloads`]).
    /// - One setting (A5a, config/settings surface).
    ///
    /// The `pluto:` ids are skeleton placeholders for PlutoLib's own
    /// content keys; consumers' keys attach through the same calls.
    fn register(&self, r: &mut dyn Registrar, cx: &RegistrationContext) {
        let _ = cx;

        // The host-backed lookups the pure surface reads through
        // (the cooking lookup today; block-fact lookups join it in
        // the world family). Installed at registration, as the
        // production crate installed them at bundle construction;
        // each lookup resolves the current host per call.
        behavior::recipes::install_lookups();

        // Generic block behaviour family.
        let block = r.block_key("pluto:block");
        r.block_part(block, PlutoBlockPart);

        // The tank: block Part (the R1 click), tanks declaration,
        // block entity type and its Part (tick + screen family).
        let tank = r.block_key("pluto:tank");
        r.block_part(tank, PlutoTankPart);
        r.block_fluids(&tank, fluid::tank_declaration_for("pluto:tank"));
        let tank_type = r.block_entity_type("pluto:tank").blocks(&["tank"]).build();
        let _ = r.block_entity_part(&tank_type, PlutoTankPart);

        // Menu surface.
        r.menu_part("pluto:menu", PlutoMenuPart);

        // R2 prototype menu (r2_menu module): the 256-slot-class
        // menu whose data delivery R2 requires proving. Its menu
        // type is content-declared in the package, like every menu
        // type on this API; this attaches the code half.
        r.menu_part(r2_menu::MENU_TYPE, r2_menu::R2MenuPart);

        // Item surface: the Part half of slot-pass re-routed row
        // #115 (the hooks half is the `item_spawn` / `item_despawn`
        // overrides below).
        let item = r.item_key("pluto:item");
        r.item_part(item, PlutoItemPart);

        // Typed payload channel (decomposition rows 9 + 209).
        payloads::register_custom_data(r);

        // Settings surface (A5a).
        let _ = r.register_setting(mod_api::SettingSpec::toggle(
            "pluto_lib.enabled",
            "pluto_lib.setting.enabled",
            true,
        ));

        // PlutoLib's own declared settings, through the same bridge
        // entry a consumer calls from its register hook (G-H22).
        behavior::settings::register_declared(r, "pluto_lib");
    }

    /// Part 1 row 61 + Part 2 A4 — `hook:break_block`
    /// (mod_api_generated.rs, Hooks::break_block).
    fn break_block(
        &self,
        host: &mut dyn ServerHost,
        event: &mut BreakBlockEvent<'_>,
    ) -> Flow {
        behavior::interaction::break_block(host, event)
    }

    /// `hook:attack_entity` — production's attack note + dispatch
    /// (see behavior::interaction).
    fn attack_entity(
        &self,
        host: &mut dyn ServerHost,
        event: &mut AttackEntityEvent<'_>,
    ) -> Flow {
        behavior::interaction::attack_entity(host, event)
    }

    /// `hook:left_click_block` — production only recorded the dig
    /// face for the break context that follows.
    fn left_click_block(
        &self,
        host: &mut dyn ServerHost,
        event: &mut LeftClickBlockEvent,
    ) -> Flow {
        behavior::interaction::left_click_block(host, event)
    }

    /// Part 1 rows 68/69/159 + Part 2 A12 — `hook:living_incoming_damage`.
    /// Production's v1/v2 damage hooks and the player-hurt sink's
    /// wearer note, merged (see behavior::damage's module doc).
    fn living_incoming_damage(
        &self,
        level: &mut dyn LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        behavior::damage::incoming_damage(level, event)
    }

    /// Part 1 row 168 + Part 2 A12 — `hook:living_knockback`.
    fn living_knockback(
        &self,
        level: &mut dyn LevelRandomHost,
        event: &mut LivingKnockbackEvent<'_>,
    ) -> Flow {
        behavior::damage::knockback(level, event)
    }

    /// `hook:entity_tick_pre` — production's entity tick gate.
    fn entity_tick_pre(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityTickPreEvent<'_>,
    ) -> Flow {
        behavior::damage::entity_tick_pre(host, event)
    }

    /// `hook:entity_tick_post` — late actions, mob tick, after
    /// report (behavior::damage).
    fn entity_tick_post(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityTickPostEvent<'_>,
    ) {
        behavior::damage::entity_tick_post(host, event);
    }

    /// `hook:living_death` — production's after-death dispatch.
    fn living_death(
        &self,
        host: &mut dyn ServerHost,
        event: &mut LivingDeathEvent<'_>,
    ) -> Flow {
        behavior::damage::death(host, event)
    }

    /// `hook:living_experience_drop` — production's experience
    /// drop dispatch (behavior::damage).
    fn living_experience_drop(
        &self,
        host: &mut dyn ServerHost,
        event: &mut LivingExperienceDropEvent<'_>,
    ) -> Flow {
        behavior::damage::experience_drop(host, event)
    }

    /// `hook:critical_hit` — production's critical-hit dispatch.
    fn critical_hit(
        &self,
        host: &mut dyn ServerHost,
        event: &mut CriticalHitEvent<'_>,
    ) {
        behavior::damage::critical_hit(host, event);
    }

    /// `hook:living_jump` — the pure jump dispatch only.
    fn living_jump(
        &self,
        context: &dyn LoopContext,
        event: &mut LivingJumpEvent<'_>,
    ) {
        behavior::damage::jump(context, event);
    }

    /// `hook:movement_input` — the pure movement-input dispatch
    /// (behavior::damage records the local-player reshape).
    fn movement_input(
        &self,
        host: &dyn ClientHost,
        event: &mut MovementInputEvent,
    ) {
        behavior::damage::movement_input(host, event);
    }

    /// `hook:player_attack_cooldown_reset` — production reset the
    /// player's attack ticker here (it fires after the weapon-hit
    /// hook of the same swing).
    fn player_attack_cooldown_reset(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerAttackCooldownResetEvent<'_>,
    ) {
        let _ = host;
        crate::pure::entity_events_v1::reset_attack_ticks(event.player);
    }

    /// Part 1 row 78 — `hook:finalize_spawn`.
    fn finalize_spawn(
        &self,
        host: &dyn Host,
        event: &mut FinalizeSpawnEvent<'_>,
    ) -> Flow {
        let _ = (host, event);
        Flow::Continue
    }

    /// Part 1 row 78 — `hook:mob_spawned`.
    fn mob_spawned(
        &self,
        host: &mut dyn ServerHost,
        event: &mut MobSpawnedEvent<'_>,
    ) {
        let _ = (host, event);
    }

    /// Part 1 row 154 + Part 2 A3 — `hook:right_click_block`.
    ///
    /// R1 note: this hook deliberately does NOT trade here. It has no
    /// server host to trade with, and re-routing the click from a
    /// global hook is how the old line's route landscape grew. The
    /// trade is answered by the clicked block's own Part
    /// (`PlutoTankPart::use_item_on`), at the clicked position.
    fn right_click_block(
        &self,
        host: HostSide,
        event: &mut RightClickBlockEvent<'_>,
    ) -> Flow {
        behavior::interaction::right_click_block(host, event)
    }

    /// Part 2 A3 — `hook:right_click_item` (the item half of the
    /// interaction family).
    fn right_click_item(
        &self,
        host: HostSide,
        event: &mut RightClickItemEvent<'_>,
    ) -> Flow {
        behavior::interaction::right_click_item(host, event)
    }

    /// Part 2 A3 — `hook:entity_interact`.
    fn entity_interact(
        &self,
        host: HostSide,
        event: &mut EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        behavior::interaction::entity_interact(host, event)
    }

    /// Part 2 A3 — `hook:player_fish`.
    fn player_fish(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerFishEvent<'_>,
    ) -> Flow {
        behavior::interaction::player_fish(host, event)
    }

    /// Part 1 row 167 + Part 2 A12 — `hook:player_tick_pre`.
    fn player_tick_pre(
        &self,
        host: HostSide,
        event: &mut PlayerTickPreEvent,
    ) {
        // The production line's single player tick, ported whole
        // onto pre (see behavior::player's module doc). The client
        // side has no counterpart in the production line.
        if let HostSide::Server(host) = host {
            behavior::player::player_tick(host, event.player);
        }
    }

    /// Part 1 row 167 + Part 2 A12 — `hook:player_tick_post`.
    fn player_tick_post(
        &self,
        host: HostSide,
        event: &mut PlayerTickPostEvent,
    ) {
        let _ = (host, event);
    }

    /// Part 1 row 146 (FAMILY-A) — `hook:menu_clicked`, the global half
    /// of the menu-click surface (the per-menu half is the block
    /// entity's `menu_button`). The R2 prototype's click round-trip
    /// lives here too: [`r2_menu::handle_click`] answers pickup
    /// clicks on the prototype menu's own slots with journalled
    /// `ItemPlace` writes, and leaves every other menu's clicks
    /// alone (it resolves the open menu and checks its type first).
    fn menu_clicked(
        &self,
        host: &mut dyn ServerHost,
        event: &mut MenuClickedEvent,
    ) {
        r2_menu::handle_click(host, event);
        behavior::menus::menu_clicked(host, event);
    }

    /// `hook:menu_closed` — the R2 prototype's close half. No
    /// mod-side cleanup exists to do: the menu's data channel is
    /// per-open (handed over by `menu_extra_data` at open, gone with
    /// the screen) and menu state lives in the game's holders, so
    /// closing is complete when the game closes the menu.
    fn menu_closed(
        &self,
        host: &mut dyn ServerHost,
        event: &mut MenuClosedEvent,
    ) {
        behavior::menus::menu_closed(host, event);
    }

    /// `hook:screen_render_post` — the R2 prototype's client half:
    /// while the prototype menu's screen is open, [`r2_menu::
    /// draw_proof`] reads the delivered data channel back through
    /// `screen_extra_data` and draws the delivered values (slot
    /// count, bucket state, a heat bar, the dynamic slot frames)
    /// over the screen. Data that did not arrive draws nothing.
    fn screen_render_post(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenRenderPostEvent<'_>,
    ) {
        r2_menu::draw_proof(host, event);
    }

    /// `hook:render_level_stage` — production's `world_primitives`
    /// highlight pass (see behavior::highlight).
    fn render_level_stage(
        &self,
        host: &dyn ClientHost,
        event: &mut RenderLevelStageEvent<'_>,
    ) {
        behavior::highlight::render_level_stage(host, event);
    }

    /// Part 1 row 117 (FAMILY-A) + Part 2 A2a — `hook:screen_opening`.
    fn screen_opening(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenOpeningEvent<'_>,
    ) -> Option<ScreenOpening> {
        let _ = (host, event);
        None
    }

    /// Part 1 row 118 (FAMILY-A) — `hook:register_particle_providers`.
    fn register_particle_providers(
        &self,
        context: &RegistrationContext,
        event: &mut RegisterParticleProvidersEvent<'_>,
    ) {
        let _ = (context, event);
    }

    /// `hook:register_commands` — registers the R2 prototype's test
    /// command (`/pluto r2_open`, see [`r2_menu::register_command`]).
    /// Prototype harness only; not a PlutoLib surface.
    fn register_commands(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        let _ = host;
        r2_menu::register_command(event);
    }

    /// `hook:run_mod_command` — runs the R2 prototype's test command
    /// (see [`r2_menu::run_command`]); every other command passes
    /// through untouched.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        r2_menu::run_command(host, event)
    }

    /// Part 2 A6 — `hook:add_server_reload_listeners`.
    fn add_server_reload_listeners(
        &self,
        host: &dyn Host,
        event: &mut AddServerReloadListenersEvent<'_>,
    ) {
        let _ = (host, event);
    }

    /// Part 2 A6 — `hook:tags_updated`.
    fn tags_updated(
        &self,
        host: HostSide,
        event: &mut TagsUpdatedEvent,
    ) {
        let _ = (host, event);
    }

    /// Part 2 A8 + decomposition row 213 (`station-ingredient-parser`,
    /// runtime half) — `hook:ingredient_test`. The parser's data-load
    /// half is the `ingredient` override in the decomposition section
    /// below.
    fn ingredient_test(
        &self,
        context: &dyn mod_api::LoopContext,
        event: &mut IngredientTestEvent<'_>,
    ) {
        let _ = context;
        event.accept = behavior::recipes::ingredient_test(event.kind, event.data, event.stack, event.accept);
    }

    /// Part 2 A8 + decomposition row 106 (`pluto-head-loot-gate`) —
    /// `hook:loot_drops`. The catalog verdict for row 106: this
    /// event's list IS the rolled drops, modifiable — the gate that
    /// sat at `mobs::drops::roll` HEAD inspects/edits the rolled list
    /// here instead.
    fn loot_drops(
        &self,
        host: &mut dyn ServerHost,
        event: &mut LootDropsEvent<'_>,
    ) {
        behavior::loot::loot_drops(host, event);
    }

    /// Part 2 A8 — `hook:loot_function`.
    fn loot_function(
        &self,
        event: &mut LootFunctionEvent<'_>,
    ) {
        behavior::loot::loot_function(event);
    }

    /// `hook:loot_table_load` (behavior phase): the pure surface's
    /// table edits at load.
    fn loot_table_load(
        &self,
        context: &dyn DataLoadContext,
        event: &mut mod_api::LootTableLoadEvent<'_>,
    ) {
        let _ = context;
        behavior::loot::loot_table_load(event);
    }

    /// Part 2 A7b (client-start half, (a)) — `hook:client_setup`.
    fn client_setup(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientSetupEvent,
    ) {
        let _ = (host, event);
    }

    // --- Slot-pass re-routed rows (HOOKWIRE-STATUS.md) ---------------
    // The catalog pass found these (b) surfaces are received by a
    // mod_api hook/Part family instead of a slot; the overrides below
    // wire the six named receivers that were not yet in the skeleton.

    /// Re-routed row #45 (`pluto-block-facts-head`, VERIFIED-A-ALT) —
    /// `hook:player_break_speed` (mod_api_generated.rs L6750,
    /// Hooks::player_break_speed).
    fn player_break_speed(
        &self,
        host: HostSide,
        event: &mut PlayerBreakSpeedEvent,
    ) -> Flow {
        behavior::interaction::break_speed(host, event)
    }

    /// Re-routed rows #71 (`pluto-effect-icon-head`) and #143
    /// (`pluto-map-face-flush`), VERIFIED-A-ALT — `hook:gui_layer_draw`,
    /// the public HUD form (gap draft G-H2 dissolved at the catalog
    /// pass) (mod_api_generated.rs L6049, Hooks::gui_layer_draw).
    fn gui_layer_draw(
        &self,
        host: &dyn ClientHost,
        event: &mut GuiLayerDrawEvent<'_>,
    ) {
        let _ = (host, event);
    }

    /// Re-routed row #169 (`pluto-player-visibility`, FAMILY-A) —
    /// `hook:living_visibility` (mod_api_generated.rs L6528,
    /// Hooks::living_visibility).
    fn living_visibility(
        &self,
        host: &dyn Host,
        event: &mut LivingVisibilityEvent,
    ) {
        // Stays unimplemented at f1bb66f: the pure dispatch keys on
        // the wearer's uuid, which neither the event's LivingRef
        // nor this read-only host can produce (see
        // behavior::damage's module doc; gap candidate in
        // BEHAVIOR2-REPORT.md).
        let _ = (host, event);
    }

    /// Re-routed rows #178/#180/#181 (the skull special-model family,
    /// FAMILY-A) — `hook:register_special_model_renderer`
    /// (mod_api_generated.rs L7292,
    /// Hooks::register_special_model_renderer).
    fn register_special_model_renderer(
        &self,
        context: &RegistrationContext,
        event: &mut RegisterSpecialModelRendererEvent<'_>,
    ) {
        let _ = (context, event);
    }

    /// Re-routed row #79 (`pluto-entity-spawn-conversion`,
    /// REFUSED-ALT: the old `convert_to` weave target is refused in
    /// this build, and the conversion hooks give the (a) route) —
    /// `hook:living_conversion_pre` (mod_api_generated.rs L6333,
    /// Hooks::living_conversion_pre).
    fn living_conversion_pre(
        &self,
        host: &mut dyn ServerHost,
        event: &mut LivingConversionPreEvent<'_>,
    ) -> Flow {
        let _ = (host, event);
        Flow::Continue
    }

    /// Re-routed row #79 — `hook:living_conversion_post`
    /// (mod_api_generated.rs L6319, Hooks::living_conversion_post).
    fn living_conversion_post(
        &self,
        host: &mut dyn ServerHost,
        event: &mut LivingConversionPostEvent<'_>,
    ) {
        let _ = (host, event);
    }

    /// Re-routed row #115 (`pluto-item-indestructible`, FAMILY-A) —
    /// `hook:item_spawn`, the global half of the item family; the
    /// per-item half is `PlutoItemPart::on_entity_item_update`
    /// (mod_api_generated.rs L3915, Hooks::item_spawn).
    fn item_spawn(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ItemSpawnEvent<'_>,
    ) {
        let _ = (host, event);
    }

    /// Re-routed row #115 — `hook:item_despawn`
    /// (mod_api_generated.rs L3905, Hooks::item_despawn).
    fn item_despawn(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ItemDespawnEvent<'_>,
    ) {
        let _ = (host, event);
    }

    // --- Step-0 re-judged rows (STEP0-REPORT.md §3.1) ------------------
    // These receivers were confirmed against the re-pinned catalogs in
    // step 0 of the migration's second stage and are wired here in
    // step 1. Signatures are copied from the f1bb66f pin's generated
    // traits (line numbers below are that pin's mod_api_generated.rs).

    /// Step-0 row `pluto-living-cause-fall` ((c) origin, receiver
    /// determined in step 0) — `hook:living_fall`
    /// (mod_api_generated.rs L4849, Hooks::living_fall). The event's
    /// fields (entity, kind, distance, multiplier, cancelled) map 1:1
    /// onto the old helper's bindings, and the cancellable contract
    /// matches. The same receiver is also the determined half of
    /// `pluto-living-entity-fall` (a "reshape" row: that row rewrites
    /// the computed damage value, which this hook does not publish —
    /// only distance / multiplier / cancel — so its conversion lands
    /// behind this signature later, not in the skeleton answer).
    fn living_fall(
        &self,
        context: &dyn LoopContext,
        event: &mut LivingFallEvent<'_>,
    ) -> Flow {
        behavior::damage::fall(context, event)
    }

    /// Step-0 row `pluto-living-entity-jump` ((c) origin) —
    /// `hook:living_jump_power` (mod_api_generated.rs L6631,
    /// Hooks::living_jump_power). The event's `power` field is
    /// written back by the dispatch, which is the replacement form
    /// the old helper returned.
    fn living_jump_power(
        &self,
        context: &dyn LoopContext,
        event: &mut LivingJumpPowerEvent<'_>,
    ) {
        let _ = (context, event);
    }

    /// Step-0 rows `pluto-advancement-tags-clear`,
    /// `advancement-tags-clear`, `landing-state-clear`,
    /// `saved-book-clear` (the ChunkMap::clear family, slot
    /// BLOCKED-UNVERIFIED → REROUTED-A in step 0) —
    /// `hook:client_level_unload` (mod_api_generated.rs L3200,
    /// Hooks::client_level_unload). The helpers only drop PlutoLib's
    /// own per-level state hung off the chunk map; what they need is
    /// the level-drop moment (setLevel / disconnect, the 1:1 pair of
    /// `client_level_load`), which is this hook. The remaining proof
    /// obligation — that ChunkMap::clear has no call site other than
    /// level teardown — is a game-source check recorded for step 3
    /// in STEP0-REPORT.md §3.1.
    fn client_level_unload(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientLevelUnloadEvent<'_>,
    ) {
        let _ = (host, event);
    }

    // --- Decomposition pass (DECOMP-STATUS.md) -----------------------
    // The classification's (d) rows whose decomposition is a hook
    // family. Rows decomposed elsewhere: 9 + 209 (typed payloads,
    // `payloads` module + `register`), 24 + 214 + 215 (wire-by-design
    // stack data, `stack_data` module), 106 + 213 (receivers wired
    // earlier as Part 2 A8, annotated above), 17 + 18 + 147 + 148
    // (the menu family: `menu_extra_data` below + `menu_clicked` +
    // the MenuPart/BlockEntityPart menu methods in parts.rs).

    /// Decomposition rows 12 (`crafting-match-veto`), 13
    /// (`crafting-special`), 64 (`pluto-crafting-match-veto`) and the
    /// result half of 205 (`recipe-placement-definition`) —
    /// `hook:prepare_item_craft` (mod_api_generated.rs L4621,
    /// Hooks::prepare_item_craft). The hook's answer is the assembled
    /// result itself (`Option<ItemStack>`, None = no opinion), so
    /// PlutoLib's own match logic — which the old surfaces ran inside
    /// `Recipes::assemble_if_matches` / `Recipes::find_with` — supplies
    /// the craft here. A pure veto of a vanilla match has no return
    /// form in this hook; that residue stays in gap draft G-H11.
    ///
    /// BEHAVIOR PHASE (2026-12-12): NOT implementable faithfully at
    /// this pin — gap candidate G-H20 (see BEHAVIOR-REPORT.md). The
    /// event carries only the player and the crafting table's
    /// position: the grid is not on the event, the incoming vanilla
    /// result is not visible (the dispatcher's first `Some` replaces
    /// outright), and no host surface reads an arbitrary open menu's
    /// grid — `MenusServerHost::menu` returns only menus a mod
    /// opened, and the hidden `PlayersBackend::player_container_menu`
    /// explicitly refuses crafting tables. The pure match logic
    /// therefore has no grid to match against; the receiver stays
    /// opinion-less rather than inventing a reach.
    fn prepare_item_craft(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PrepareItemCraftEvent<'_>,
    ) -> Option<mod_api::ItemStack> {
        let _ = (host, event);
        None
    }

    /// Decomposition rows 12/13/64/205, the completion half —
    /// `hook:item_crafted` (mod_api_generated.rs L3901,
    /// Hooks::item_crafted): the craft happened, with the recipe and
    /// the consumed inputs on the event.
    ///
    /// BEHAVIOR PHASE (2026-12-12): the pure surface at this
    /// revision has no crafted-listener registry (checked across
    /// `pure::recipe_api_v1` — the only "crafted" mention is a doc
    /// comment), so there is no behavior to port; the receiver stays
    /// a no-op until the surface grows one. Not a gap: nothing on the
    /// old line consumed this event either (the old line's crafted
    /// handling rode the prepare/assemble surfaces).
    fn item_crafted(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ItemCraftedEvent<'_>,
    ) {
        let _ = (host, event);
    }

    /// Decomposition row 205 (`recipe-placement-definition`), the
    /// placement half — `hook:recipe_sources` (mod_api_generated.rs
    /// L7020, Hooks::recipe_sources): which containers the open menu
    /// crafts from; the event's `sources` list is the placement
    /// definition's runtime form. (The recipes themselves are content
    /// declarations in the package.)
    fn recipe_sources(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RecipeSourcesEvent<'_>,
    ) {
        behavior::menus::recipe_sources(host, event);
    }

    /// Decomposition row 67 (`pluto-creative-rebuild`) —
    /// `hook:build_creative_mode_tab_contents` (mod_api_generated.rs
    /// L5050, Hooks::build_creative_mode_tab_contents). The old
    /// surface patched `Creative::rebuild`; here the tab's contents
    /// are composed at the build moment the hook names — the event
    /// carries the tab's `items` list, which the host validates on
    /// write.
    fn build_creative_mode_tab_contents(
        &self,
        host: &mut dyn ClientHost,
        event: &mut BuildCreativeModeTabContentsEvent<'_>,
    ) {
        let _ = (host, event);
    }

    /// Decomposition rows 17 (`dynamic-screen-slots-data-update`) and
    /// 18 (`dynamic-screen-slots-update`), with 147/148's open half —
    /// `hook:menu_extra_data` (mod_api_generated.rs L6546,
    /// Hooks::menu_extra_data; declaration in horizon-mod-vocab
    /// src/hooks/menu_extra_data.rs). R2's native menu data path:
    /// when a block opens its menu, this hook hands the screen its
    /// data bytes (up to 32 KiB) with the open, and the client reads
    /// them via `screen_extra_data` while the screen is open. Menu
    /// data rides this path and the MenuPart/screen family — the old
    /// BE-NBT diff-sync is NOT recreated. (The 32 KiB cap is gap
    /// draft G-H10's conditional item; the R2 prototype in
    /// [`r2_menu`] is the test of whether real menus fit under it —
    /// its 237-value smeltery-shaped channel encodes to 479 bytes.)
    /// The answer itself lives in [`r2_menu::extra_data`]: the
    /// encoded channel for the prototype block + menu, `None` for
    /// anything else (the first mod to answer wins, so answer only
    /// for our own).
    fn menu_extra_data(
        &self,
        host: &mut dyn ServerHost,
        event: &mut MenuExtraDataEvent<'_>,
    ) -> Option<Vec<u8>> {
        let _ = host;
        r2_menu::extra_data(event)
    }

    /// Decomposition rows 200 (`protection-arm`) and 202
    /// (`protection-player-scope`) — `hook:living_damage_pre`
    /// (mod_api_generated.rs L6364, Hooks::living_damage_pre). The
    /// old surfaces reached out of lib-crate trait impls for the
    /// level (`<Environment as ArmorWorld>::server_level`,
    /// `PlayerMotion::hurt_caused_by`); here the level IS the hook's
    /// host argument, and the event carries the entity, the
    /// `HurtSource` and the `DamageContainer` the protection logic
    /// reads and adjusts — beside `living_incoming_damage` above.
    fn living_damage_pre(
        &self,
        level: &mut dyn LevelRandomHost,
        event: &mut LivingDamagePreEvent<'_>,
    ) {
        behavior::damage::damage_pre(level, event);
    }

    /// Decomposition rows 200/202, the post half —
    /// `hook:living_damage_post` (mod_api_generated.rs L6350,
    /// Hooks::living_damage_post).
    fn living_damage_post(
        &self,
        level: &mut dyn LevelRandomHost,
        event: &mut LivingDamagePostEvent<'_>,
    ) {
        // Production had no post-stage body beyond its sinks (the
        // damage-facts sink was a pack transport with no core
        // route); the vendored pure pairs its dealt telling with
        // the pre stage, which damage_pre runs.
        let _ = (level, event);
    }

    /// Decomposition row 213 (`station-ingredient-parser`), the
    /// data-load half — `hook:ingredient` (mod_api_generated.rs
    /// L3869, Hooks::ingredient): ingredient definitions are parsed
    /// at data load, where the old `stations::ingredient` surface
    /// sat; the runtime half is `ingredient_test` above.
    fn ingredient(
        &self,
        context: &dyn DataLoadContext,
        event: &mut IngredientEvent<'_>,
    ) {
        let _ = context;
        behavior::recipes::ingredient(event.kind, event.data, event.items);
    }

    // --- Behavior phase: lifecycle + networking (2026-12-12) --------
    // Hooks the step-1 wiring did not override (the trait's defaults
    // are no-ops); the bodies live in behavior::lifecycle /
    // behavior::networking, ported from the production hooks of the
    // same names.

    /// `hook:server_about_to_start` → pure `server_starting`.
    fn server_about_to_start(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ServerAboutToStartEvent,
    ) {
        let _ = host;
        behavior::lifecycle::about_to_start(event.dedicated);
    }

    /// `hook:server_stopping` → pure `server_stopping`.
    fn server_stopping(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ServerStoppingEvent,
    ) {
        let _ = host;
        behavior::lifecycle::stopping(event.dedicated);
    }

    /// `hook:server_stopped` → pure `server_stopped`. The
    /// production line rode a native point for this; the new API's
    /// hook covers integrated and dedicated servers, so it is the
    /// single route (the Slots dedicated listener does not also
    /// dispatch — see behavior::lifecycle).
    fn server_stopped(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ServerStoppedEvent,
    ) {
        let _ = host;
        behavior::lifecycle::stopped(event.dedicated);
    }

    /// `hook:server_tick` → i18n poll + pure `server_tick(phase)`.
    fn server_tick(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ServerTickEvent<'_>,
    ) {
        behavior::lifecycle::server_tick(host, &event.phase);
    }

    /// `hook:level_tick_pre` → level-height publication + pure
    /// `world_tick(true, dimension)`.
    fn level_tick_pre(
        &self,
        host: HostSide,
        event: &mut LevelTickPreEvent,
    ) {
        behavior::lifecycle::level_tick_pre(host, event.level);
    }

    /// `hook:level_tick_post` → pure `world_tick(false, dimension)`.
    fn level_tick_post(
        &self,
        host: HostSide,
        event: &mut LevelTickPostEvent,
    ) {
        behavior::lifecycle::level_tick_post(host, event.level);
    }

    /// `hook:chunk_load` → pure `chunk_loaded`.
    fn chunk_load(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ChunkLoadEvent<'_>,
    ) {
        let _ = host;
        behavior::lifecycle::chunk_loaded(event.dimension, event.chunk, event.new);
    }

    /// `hook:chunk_unload` → pure `chunk_unloaded`.
    fn chunk_unload(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ChunkUnloadEvent<'_>,
    ) {
        let _ = host;
        behavior::lifecycle::chunk_unloaded(event.dimension, event.chunk);
    }

    /// `hook:player_logged_in` → player cache + pure
    /// `player_joined`.
    fn player_logged_in(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerLoggedInEvent<'_>,
    ) {
        behavior::networking::player_joined(host, event.player, event.name);
    }

    /// `hook:player_logged_out` → pure `player_left` + cache
    /// removal. (The production body's attribute-unwind half is
    /// entity-family work, recorded in BEHAVIOR-REPORT.md.)
    fn player_logged_out(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerLoggedOutEvent<'_>,
    ) {
        behavior::networking::player_left(host, event.player, event.name);
    }

    /// `hook:client_information_updated` → the bridge's locale
    /// cache, which the player ops' `language` reads back.
    fn client_information_updated(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ClientInformationUpdatedEvent<'_>,
    ) {
        let _ = host;
        behavior::lifecycle::note_player_language(event.player, &event.new.language);
    }

    /// `hook:client_player_logging_in` → pure `client_joined`.
    fn client_player_logging_in(
        &self,
        host: &mut dyn ClientHost,
        _event: &mut ClientPlayerLoggingInEvent,
    ) {
        behavior::networking::client_joined(host);
        // A session starts: seed the settings mirror from the game's
        // store and publish PlutoLib's queued setting writes (G-H22).
        behavior::settings::session_started(host);
    }

    /// `hook:setting_changed` → the declared-settings bridge
    /// (G-H22): PlutoLib's own settings are delivered here; a
    /// consumer's are delivered to the consumer, which forwards the
    /// same hook to `pluto_lib::setting_changed`.
    fn setting_changed(
        &self,
        host: &mut dyn ClientHost,
        event: &mut SettingChangedEvent<'_>,
    ) {
        behavior::settings::setting_changed(host, event);
    }

    /// `hook:client_disconnecting` → pure `client_disconnecting`.
    fn client_disconnecting(
        &self,
        host: &dyn ClientHost,
        event: &mut ClientDisconnectingEvent,
    ) {
        let _ = (host, event);
        behavior::networking::client_disconnecting();
    }
}
