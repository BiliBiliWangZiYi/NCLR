//! Iron Furnaces for Horizon — thirteen tiered fuel furnaces (copper … netherite, silver, the
//! three modded tiers and the rainbow million furnace).
//!
//! Ported from Iron Furnaces 4.3.2 (`Qelifern/IronFurnacesNeoForge` branch 4.3.2, Apache-2.0).
//! [`runtime`] is the pure truth — the tier table, the cook/burn scaling and the furnace tick —
//! and is byte-identical to the retired `.hnmod` port's file. [`support`] is the glue: the block
//! entity, its three-slot container, the tick, the tier-upgrade items and the `/ironfurnaces info`
//! readout. This file is the one `impl Hooks`.
//!
//! # Where the retired container's hooks went
//!
//! The 2026-11-17 mod-API merge (#16941, launcher ≥ 0.2.70) retired `.hnmod`: the plan, the
//! injection points and the per-hook helper files are gone. A hook is a typed method here, and a
//! moment that belongs to one block, item or block entity type is a **Part** attached to it.
//!
//! | `.hnmod` hook (API) | here |
//! |---|---|
//! | the `content_root` injection (AE2 pattern) | gone: one flat `.hmod` carries `assets/` and `data/` itself |
//! | `block_entity` (15) | the block entity **type** declared in [`Mod::register`]; the type starts with the empty compound the old hook returned |
//! | `block_entity_ticks` (15) | `support::Furnace` (`BlockEntityPart::block_entity_ticks`) |
//! | `block_entity_container` (16/17) | `Registrar::block_container` in [`Mod::register`] |
//! | `block_entity_tick` (17) | `BlockEntityPart::block_entity_tick` on `support::Furnace` |
//! | `right_click_block` (21) | [`Mod::right_click_block`] → `support::right_click` |
//! | `register_commands` (8) | [`Mod::register_commands`] → `support::declare_commands` |
//! | `perform_command` (8) | [`Mod::run_mod_command`] → `support::run_command` (typed arguments) |

pub mod runtime;
pub mod screen;
pub mod support;

use mod_api::{
    self, BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockPart, ClientHost,
    Flow, Hooks, HostSide, RegisterCommandsEvent, Registrar, RegistrationContext,
    RunModCommandEvent, ServerHost,
};

use crate::screen::SettingsPress;

/// The mod keeps no state of its own: a furnace's burn/cook state lives in its block entity's
/// saved compound, and the upgrade queue is a `static` in `support`.
#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Declare what the game answers for the thirteen blocks (`EntityBlock` plus NeoForge's
    /// `RegisterCapabilitiesEvent`): one block entity type holding all of them, the Part that
    /// ticks it, and the three-slot furnace container on every tier.
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        support::declare(r);
    }

    /// A right click with a tier-upgrade item: swap the furnace for the next tier before the
    /// furnace's own use opens its menu.
    fn right_click_block(
        &self,
        host: HostSide<'_>,
        event: &mut mod_api::RightClickBlockEvent<'_>,
    ) -> Flow {
        support::right_click(host, event)
    }

    /// `/ironfurnaces info <pos>` (the harness readout).
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        support::declare_commands(event.commands);
    }

    /// Run `/ironfurnaces info <pos>` and take it.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        support::run_command(host, event)
    }

    /// After a level's tick: a factory furnace queued by its own tick pulls FE from the energy
    /// handlers beside it. A block entity is out of the world during its own tick, so the
    /// cross-block move waits for this moment, where both ends are back.
    fn level_tick_post(&self, host: HostSide<'_>, event: &mut mod_api::LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        support::on_level_tick_post(host, event.level);
    }
}

/// The Part the game asks about every tier furnace: it ticks on the server, each tick runs the
/// pure smelting rules, the `lit` state follows, and the jar's settings-gated comparator answer is
/// read from the strength the tick mirrors for this position.
pub struct Furnace;

#[mod_api::horizon_part]
impl BlockPart for Furnace {
    /// `BlockBehaviour.hasAnalogOutputSignal`: a furnace's container fullness is comparator-readable.
    fn has_analog_output(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::HasAnalogOutputEvent,
    ) {
        if support::is_furnace_state(level, event.state) {
            event.output = true;
        }
    }

    /// `BlockBehaviour.getAnalogOutputSignal`: the gated strength mirrored by the furnace's tick.
    fn analog_output(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::AnalogOutputEvent,
    ) {
        if support::is_furnace_state(level, event.state) {
            event.output = support::signal_at(
                event.dimension.key().id(),
                [event.pos.x, event.pos.y, event.pos.z],
            );
        }
    }

    /// `BlockState.isSignalSource`: redstone wire beside a furnace may connect to it.
    fn is_signal_source(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::IsSignalSourceEvent,
    ) {
        if support::is_furnace_state(level, event.state) {
            event.source = true;
        }
    }

    /// `BlockState.getSignal`/`getDirectSignal`: the same gated strength the comparator reads, for
    /// a redstone wire in any face (the jar's `getSignal` forwards to `getDirectSignal`).
    fn block_signal(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockSignalEvent) {
        if support::is_furnace_state(level, event.state) {
            event.signal = support::signal_at(
                event.dimension.key().id(),
                [event.pos.x, event.pos.y, event.pos.z],
            );
        }
    }

    /// `IBlockExtension.getExpDrop`: a broken furnace gives back the experience its smelts
    /// stored (upstream's own break path, `BlockIronFurnaceBase.java:296`).
    fn exp_drop(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::ExpDropEvent<'_>,
    ) -> Option<i32> {
        support::experience_drop(level, event)
    }

    /// `IBlockExtension.onDestroyedByPlayer`: upstream's `onRemove` drops a broken million
    /// furnace from its owner's furnace list (`BlockIronFurnaceBase.java:288-292`). Left to
    /// vanilla removal (`None`).
    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        support::forget_furnace(host, event);
        None
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Furnace {
    /// A tier furnace's block entity ticks on the server (`EntityBlock.getTicker`).
    fn block_entity_ticks(&self, _host: &dyn mod_api::Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick: apply an upgrade the replacement could not take synchronously, then
    /// smelt. The upgrade itself moves the contents in its own call (`support::apply_upgrade`);
    /// the queue is only the fallback for a replacement that had no block entity yet.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        support::tick(host, event);
    }

    /// The client half of this slice: lay the settings panel over the three furnace slots. The
    /// ledger row stays `machines`; this is the port's declared **client** extra half, using the
    /// pin's stamped `screen`/`screen_draw`/`screen_click`/`menu_button` surfaces.
    fn screen(
        &self,
        _host: &dyn mod_api::Host,
        event: &mut mod_api::ScreenEvent<'_>,
    ) -> Option<mod_api::Screen> {
        support::is_furnace_block(event.block).then(crate::screen::settings_layout)
    }

    /// Draw the five redstone-mode controls and the subtract pair over the engine's panel.
    fn screen_draw(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenDrawEvent<'_>) {
        if support::is_furnace_block(event.block) {
            crate::screen::draw(host, event);
        }
    }

    /// A press over no slot becomes a menu button id, sent to the server as an upstream settings
    /// packet would be.
    fn screen_click(
        &self,
        _host: &dyn ClientHost,
        event: &mut mod_api::ScreenClickEvent<'_>,
    ) -> Option<i32> {
        if !support::is_furnace_block(event.block) {
            return None;
        }
        crate::screen::button_at(event.at).map(SettingsPress::id)
    }

    /// The server half: write the saved mode/subtract and re-publish the redstone strength.
    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuButtonEvent<'_>) {
        support::settings_button(host, event);
    }
}
