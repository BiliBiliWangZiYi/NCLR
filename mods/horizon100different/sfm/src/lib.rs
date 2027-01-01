//! Super Factory Manager for Horizon — slice 1: the Factory Manager, its cable network and
//! the compiled SFML subset it runs.
//!
//! Ported from Super Factory Manager 4.34.0 (TeamDman/SuperFactoryManager, MPL-2.0); see
//! `FINDINGS.md` for the behaviour read from the jar and the upstream repository, and
//! `notes.md` for the hook map, the gaps and the migration to the SDK format.
//!
//! The manager is a **block entity**, so its moments are a Part attached to the type this mod
//! declares: its tick queues the manager, and the program's moves run once at
//! `level_tick_post` (the SDK cannot enumerate a level's block entities, and a block entity
//! is out of the world during its own tick). The rules — the parser, the timer predicate,
//! the plan a trigger makes and the retention accounting — live in [`runtime`], which has no
//! `mod_api` type and is unit-tested by `cargo test` alone. [`support`] is the game glue: the
//! manager's saved compound, the cable network, the container reads, the moves and `/sfm`.

pub mod runtime;
mod support;

use mod_api::{
    self, BlockDropsEvent, Flow, Hooks, HostSide, LevelHost, LevelTickPostEvent,
    RegisterCommandsEvent, Registrar, RegistrationContext, RightClickBlockEvent,
    RunModCommandEvent, ServerHost, UseItemOnBlockEvent,
};

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Declare the manager's block entity type and its Part.
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        support::register(registrar);
    }

    /// `/sfm program|show|label|unlabel|labels|tick` (upstream has no commands; the program
    /// editor is a GUI on the disk, which this slice does not port).
    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        support::declare_commands(event);
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        support::run_command(host, event)
    }

    /// A disk, label-gun or network-tool click: the disk goes into a manager, the
    /// gun labels a block or pushes its labels to the manager, the tool paints the
    /// clicked cable's facade with the off-hand stack.
    fn use_item_on_block(&self, host: HostSide<'_>, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
        support::on_use_item_on_block(host, event)
    }

    /// The network tool's upstream arrangement: the tool in the off hand and the
    /// paint (or an empty hand, a clear) in the main one.
    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        support::on_right_click_block(host, event)
    }

    /// A broken manager gives back the disk it holds, with its program and labels.
    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        support::on_block_drops(level, event)
    }

    /// After the level's tick: every manager that ticked this tick counts up and runs the
    /// programs whose timer is due. A client's level has no server block entities to run.
    fn level_tick_post(&self, host: HostSide<'_>, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(server) = host {
            support::on_level_tick_post(server, event.level);
        }
    }
}
