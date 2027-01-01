//! Horizon port of Functional Storage Create & Aero (`functionalstoragecreateaero`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types); Horizon host glue lives in
//! `game.rs` and here.

pub mod rules;
mod game;

use std::sync::Arc;

use mod_api::*;

/// Root mod object registered with Horizon.
#[derive(Default)]
pub struct Functionalstoragecreateaero {
    state: Arc<game::RuntimeState>,
}

impl Functionalstoragecreateaero {
    /// Access the shared runtime state (used by host tests).
    pub fn state(&self) -> &Arc<game::RuntimeState> {
        &self.state
    }
}

#[mod_api::horizon_mod]
impl Hooks for Functionalstoragecreateaero {
    fn register(&self, _r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        // Functional Storage Create & Aero adds zero standalone blocks/items upstream;
        // it supplies Create/Sable mounted storage types, relocation tag overrides,
        // hit-shape resolution, and Sable assembly link preservation.
    }

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        for usage in game::COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match game::run_command(&self.state, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn left_click_block(
        &self,
        host: &mut dyn ServerHost,
        event: &mut LeftClickBlockEvent,
    ) -> Flow {
        if let Some(name) = game::block_name_of(host, event.state) {
            if rules::is_relocatable_drawer(&name) {
                self.state.record_drawer_left_click();
            }
        }
        Flow::Continue
    }

    fn block_highlight(
        &self,
        host: &dyn ClientHost,
        event: &mut BlockHighlightEvent,
    ) -> Flow {
        if let Some(name) = game::client_block_name_of(host, event.state) {
            if rules::is_relocatable_drawer(&name) {
                self.state.record_drawer_highlight();
            }
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    fn make_invocation(literals: &[&str], arguments: Vec<CommandArgument>) -> CommandInvocation {
        CommandInvocation::new(
            literals.iter().map(|s| (*s).to_string()).collect(),
            arguments,
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        )
    }

    #[test]
    fn registers_commands_cleanly_on_fake_host() {
        let mod_impl = Functionalstoragecreateaero::default();
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(mod_impl),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut commands = Vec::new();
            let mut event = RegisterCommandsEvent {
                commands: &mut commands,
            };
            let inst = Functionalstoragecreateaero::default();
            inst.register_commands(&mut host, &mut event);
            assert_eq!(commands.len(), game::COMMANDS.len());
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert!(rules::is_valid_id(rules::DRAWER_STORAGE_TYPE_ID));
            assert!(rules::is_valid_id(rules::FLUID_DRAWER_STORAGE_TYPE_ID));
        });
    }

    #[test]
    fn command_status_and_list_report_exact_catalog() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(Functionalstoragecreateaero::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let inst = Functionalstoragecreateaero::default();
            let source = CommandSource::Console {
                permission: PermissionLevel::All,
            };

            let status_cmd = make_invocation(&["fsca", "status"], vec![]);
            let mut event = RunModCommandEvent {
                source: &source,
                command: &status_cmd,
                cancelled: false,
            };
            assert!(matches!(inst.run_mod_command(&mut host, &mut event), Flow::Cancel));

            let list_cmd = make_invocation(&["fsca", "list"], vec![]);
            let out = game::run_command(inst.state(), &list_cmd).unwrap();
            assert!(out.contains("relocatable_drawers=44"), "got: {out}");
            assert!(out.contains("standard=33"), "got: {out}");
            assert!(out.contains("compacting=4"), "got: {out}");
            assert!(out.contains("fluid=6"), "got: {out}");
            assert!(out.contains("ender=1"), "got: {out}");
        });
    }

    #[test]
    fn command_check_distinguishes_item_fluid_and_ender_drawers() {
        let state = game::RuntimeState::default();

        let oak = make_invocation(
            &["fsca", "check"],
            vec![CommandArgument::new(
                "block".into(),
                CommandArgumentValue::Id(Identifier::parse("functionalstorage:oak_4").unwrap()),
            )],
        );
        let out = game::run_command(&state, &oak).unwrap();
        assert_eq!(
            out,
            "[fsca] block=functionalstorage:oak_4 relocatable=true item_mounted=true fluid_mounted=false"
        );

        let fluid = make_invocation(
            &["fsca", "check"],
            vec![CommandArgument::new(
                "block".into(),
                CommandArgumentValue::Id(Identifier::parse("functionalstorage:fluid_2").unwrap()),
            )],
        );
        let out = game::run_command(&state, &fluid).unwrap();
        assert_eq!(
            out,
            "[fsca] block=functionalstorage:fluid_2 relocatable=true item_mounted=false fluid_mounted=true"
        );

        let ender = make_invocation(
            &["fsca", "check"],
            vec![CommandArgument::new(
                "block".into(),
                CommandArgumentValue::Id(Identifier::parse("functionalstorage:ender_drawer").unwrap()),
            )],
        );
        let out = game::run_command(&state, &ender).unwrap();
        assert_eq!(
            out,
            "[fsca] block=functionalstorage:ender_drawer relocatable=true item_mounted=false fluid_mounted=false"
        );
    }

    #[test]
    fn command_sim_slot_and_hit_return_exact_math() {
        let state = game::RuntimeState::default();

        let sim = make_invocation(
            &["fsca", "sim_slot"],
            vec![
                CommandArgument::new("max_stack".into(), CommandArgumentValue::Integer(64)),
                CommandArgument::new("multiplier".into(), CommandArgumentValue::Number(2.0)),
            ],
        );
        let out = game::run_command(&state, &sim).unwrap();
        assert!(out.contains("big_limit=128"), "got: {out}");
        assert!(out.contains("compact2_cap=1152"), "got: {out}");
        assert!(out.contains("compact3_cap=10368"), "got: {out}");

        let hit = make_invocation(
            &["fsca", "hit"],
            vec![
                CommandArgument::new("x".into(), CommandArgumentValue::Number(0.75)),
                CommandArgument::new("y".into(), CommandArgumentValue::Number(0.75)),
                CommandArgument::new("z".into(), CommandArgumentValue::Number(0.02)),
            ],
        );
        let out = game::run_command(&state, &hit).unwrap();
        assert!(out.contains("slot=0"), "got: {out}");

        let miss = make_invocation(
            &["fsca", "hit"],
            vec![
                CommandArgument::new("x".into(), CommandArgumentValue::Number(0.5)),
                CommandArgument::new("y".into(), CommandArgumentValue::Number(0.5)),
                CommandArgument::new("z".into(), CommandArgumentValue::Number(0.9)),
            ],
        );
        let out = game::run_command(&state, &miss).unwrap();
        assert!(out.contains("slot=-1"), "got: {out}");

        // Integer args passed to number parameters (e.g. `fsca hit 0 0 0`) also work
        let int_hit = make_invocation(
            &["fsca", "hit"],
            vec![
                CommandArgument::new("x".into(), CommandArgumentValue::Integer(0)),
                CommandArgument::new("y".into(), CommandArgumentValue::Integer(0)),
                CommandArgument::new("z".into(), CommandArgumentValue::Integer(0)),
            ],
        );
        let out = game::run_command(&state, &int_hit).unwrap();
        assert!(out.contains("slot=3"), "got: {out}");

        // Fluid sim confirms upstream two-pass single-tank fill
        let fluid_sim = make_invocation(
            &["fsca", "sim_fluid"],
            vec![
                CommandArgument::new("capacity".into(), CommandArgumentValue::Integer(4000)),
                CommandArgument::new("fill".into(), CommandArgumentValue::Integer(6000)),
            ],
        );
        let out = game::run_command(&state, &fluid_sim).unwrap();
        assert_eq!(
            out,
            "[fsca] fluid_sim cap=4000 req=6000 accepted=4000 tank0=4000 tank1=0"
        );
    }

    #[test]
    fn command_check_accepts_string_id_and_rejects_non_drawer() {
        let state = game::RuntimeState::default();
        let str_arg = make_invocation(
            &["fsca", "check"],
            vec![CommandArgument::new(
                "block".into(),
                CommandArgumentValue::String("functionalstorage:compacting_drawer".into()),
            )],
        );
        let out = game::run_command(&state, &str_arg).unwrap();
        assert_eq!(
            out,
            "[fsca] block=functionalstorage:compacting_drawer relocatable=true item_mounted=true fluid_mounted=false"
        );

        let chest = make_invocation(
            &["fsca", "check"],
            vec![CommandArgument::new(
                "block".into(),
                CommandArgumentValue::Id(Identifier::parse("minecraft:chest").unwrap()),
            )],
        );
        let out = game::run_command(&state, &chest).unwrap();
        assert_eq!(
            out,
            "[fsca] block=minecraft:chest relocatable=false item_mounted=false fluid_mounted=false"
        );

        // Unknown subcommand under fsca is not swallowed
        let unknown = make_invocation(&["fsca", "nope"], vec![]);
        assert!(game::run_command(&state, &unknown).is_none());
    }

    #[test]
    fn foreign_command_is_ignored() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(Functionalstoragecreateaero::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let inst = Functionalstoragecreateaero::default();
            let source = CommandSource::Console {
                permission: PermissionLevel::All,
            };
            let cmd = make_invocation(&["say", "hi"], vec![]);
            let mut event = RunModCommandEvent {
                source: &source,
                command: &cmd,
                cancelled: false,
            };
            assert!(matches!(
                inst.run_mod_command(&mut host, &mut event),
                Flow::Continue
            ));
        });
    }

    #[test]
    fn assembly_lifecycle_records_counts_in_status() {
        let state = game::RuntimeState::default();
        state.begin_assembly();
        state.capture_assembly(
            [10, 64, 20],
            &[[0, 64, 1], [0, 64, 2]],
            |[x, y, z]| [x + 10, y, z + 20],
        );
        let restored = state.finish_assembly();
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].0, [10, 64, 20]);
        assert_eq!(restored[0].1, vec![[10, 64, 21], [10, 64, 22]]);
        let status = state.status_line();
        assert!(status.contains("last_move=1ctrl/2drawers"), "got: {status}");
    }
}
