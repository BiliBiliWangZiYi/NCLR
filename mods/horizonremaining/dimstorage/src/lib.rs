//! DimStorage for Horizon — frequency-linked dimensional chests.
//!
//! Ported from DimStorage 9.1.1 (`Edivad99/DimStorage`, AGPL-3.0-only). [`runtime`] is the pure
//! truth — the frequency, the 54-slot store, the three-way merge and the store file codec, with its
//! tests — and is byte-identical to the retired `.hnmod` port's file. [`support`] is the glue: the
//! chest's block entity Part, the store file, the break/explosion accounting and the commands. This
//! file is the one `impl Hooks`.
//!
//! The 2026-11-17 mod-API merge (#16941, launcher ≥ 0.2.70) retired `.hnmod`: the plan, its
//! injection points and the per-hook helper files are gone. A hook is a typed method here, and a
//! moment that belongs to one block entity is a **Part** attached to its declared type.
//!
//! # Where the retired container's hooks went
//!
//! | `.hnmod` hook (API) | here |
//! |---|---|
//! | the `content_root` injection (AE2 pattern) | gone: one flat `.hmod` carries `assets/` and `data/` itself |
//! | `block_entity` (15) | [`support::Chest::block_entity`] (`BlockEntityPart`) |
//! | `block_entity_ticks` (15) | [`support::Chest::block_entity_ticks`] |
//! | `block_entity_container` (16/17) | `Registrar::block_container` in [`Mod::register`], its menu access-gated by [`Mod::container_opened`] |
//! | `block_entity_tick` (17) | [`support::Chest::block_entity_tick`] |
//! | `destroy_block` (14) | [`Mod::break_block`] → `support::break_block` |
//! | `explosion_detonate` (22) | [`Mod::explosion_detonate`] → `support::explosion_detonate` |
//! | `world_lifecycle` (3) | [`Mod::world_lifecycle`] → `support::world_lifecycle` |
//! | `server_tick` (4) | [`Mod::server_tick`] → `support::server_tick` |
//! | `server_stopping` (44) | [`Mod::server_stopping`] → `support::server_stopping` |
//! | `register_commands` (8) | [`Mod::register_commands`] → `support::declare_commands` |
//! | `perform_command` (8) | [`Mod::run_mod_command`] → `support::run_command` (typed `CommandInvocation`) |
pub mod runtime;
pub mod support;

use mod_api::{
    self, ClientHost, ComponentTypesEvent, ConfigLoadingEvent, ExplosionDetonateEvent, Flow, Hooks,
    HostSide, RegisterCommandsEvent, RegisterConfigsEvent, Registrar, RegistrationContext,
    RunModCommandEvent, ServerHost, ServerStoppingEvent, ServerTickEvent, WorldLifecycleEvent,
};

/// The mod keeps its state in the shared store, not in this struct: one store serves every chest in
/// every dimension (see `support`).
#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Declare what the game answers for the chest (`EntityBlock` plus the container capability): a
    /// block entity type with its Part, its first saved compound, and the 54-slot 9x6 container.
    /// The tank declares its block entity and its 16000 mB fluid capability beside it.
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        support::declare(r);
        support::declare_tank(r);
    }

    /// The `dimstorage:frequency` item component, registered before content loads so a
    /// broken chest's or tank's drop can carry its frequency into its next placement.
    fn component_types(&self, _context: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        support::declare_component(event.types);
    }

    /// The chest model's five layers (upstream's `ClientSetup` layer registration):
    /// the static chest, its movable lid and the three indicators.
    fn register_layer_definitions(
        &self,
        _context: &RegistrationContext,
        event: &mut mod_api::RegisterLayerDefinitionsEvent<'_>,
    ) {
        support::declare_chest_layers(event);
    }

    /// The tablet's allow-list config: the game writes the default file when it is missing
    /// (upstream's `registerConfig`).
    fn register_configs(&self, _host: HostSide<'_>, event: &mut RegisterConfigsEvent<'_>) {
        support::register_config(event);
    }

    /// A registered config was read: the tablet's allow list takes the file's value
    /// (upstream's `ModConfigEvent.Loading`).
    fn config_loading(&self, _host: HostSide<'_>, event: &mut ConfigLoadingEvent<'_>) {
        support::config_loaded(event);
    }

    /// A broken chest or tank stamps its frequency onto its own drop.
    fn block_drops(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::BlockDropsEvent<'_>,
    ) -> Flow {
        support::on_block_drops(level, event)
    }

    /// A click in the tablet's remote menu: a menu a mod opened moves nothing by itself, so
    /// the port answers the click and commits the result to the store.
    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuClickedEvent) {
        support::menu_clicked(host, event)
    }

    /// The tablet's remote menu closed: commit and forget it.
    fn menu_closed(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuClosedEvent) {
        support::menu_closed(host, event)
    }

    /// `/dimstorage channel|info|put|take`.
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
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

    /// A player is opening a chest's or tank's menu: another player's frequency refuses it
    /// (upstream's `canAccess` in `BlockEntityFrequencyOwner.useItemOn`).
    fn container_opened(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::ContainerOpenedEvent<'_>,
    ) -> Flow {
        support::container_opened(host, event)
    }

    /// A player broke a chest: commit its last changes and empty its slots, so the store's only
    /// copy does not spill.
    fn break_block(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::BreakBlockEvent<'_>,
    ) -> Flow {
        support::break_block(host, event)
    }

    /// An explosion about to break chests: the same commit and empty for each one.
    fn explosion_detonate(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ExplosionDetonateEvent<'_>,
    ) {
        support::explosion_detonate(host, event);
    }

    /// The world closed: save the store and forget it. It is loaded lazily on the first server tick,
    /// because `WorldOpenReady` is not a phase at this pin.
    fn world_lifecycle(&self, host: &mut dyn ServerHost, event: &mut WorldLifecycleEvent<'_>) {
        support::world_lifecycle(host, event);
    }

    /// End of a running tick: the store write is debounced.
    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        support::server_tick(host, event);
    }

    /// The server is stopping: flush the store.
    fn server_stopping(&self, host: &mut dyn ServerHost, event: &mut ServerStoppingEvent) {
        support::server_stopping(host, event);
    }

    /// A left press: the tank's or the chest's frequency field takes the focus from it.
    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        support::screen_mouse_pressed(host, event)
    }

    /// A typed character: the frequency field takes it while it has
    /// the focus (upstream's FrequencyText EditBox).
    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        support::screen_char_typed(host, event)
    }

    /// A key press: the focused frequency field's editing keys.
    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        support::screen_key_pressed(host, event)
    }

    /// A screen closed: the frequency field forgets its focus and text.
    fn screen_closing(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenClosingEvent<'_>) {
        support::screen_closing(host, event)
    }

    /// A client tick: the chest screen's settings panel advances one slide step
    /// (paced by the tick, not the render frame rate).
    fn client_tick_post(
        &self,
        host: &mut dyn ClientHost,
        event: &mut mod_api::ClientTickPostEvent,
    ) {
        support::client_tick(host, event)
    }
}
