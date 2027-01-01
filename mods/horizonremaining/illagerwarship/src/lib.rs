//! Horizon port of Illager-Warship (`illagerwarship`).
//!
//! Pure rules live in `rules.rs` (zero Horizon types); Horizon host glue lives here.
//! Worldgen structure data (`data/illagerwarship/`) is extracted and Horizon-normalized
//! by `tools/build_content.py`.

pub mod rules;
mod game;

use mod_api::*;
use std::sync::Mutex;

/// Commands registered by this mod for inspecting the warship structure metadata.
const COMMANDS: [&str; 1] = ["illagerwarship info"];

#[derive(Default)]
pub struct Illagerwarship {
    work_queue: Mutex<rules::WorkQueue>,
}

impl Illagerwarship {
    /// Queue a delayed labeled task matching upstream `IllagerwarshipMod.queueServerWork`.
    pub fn queue_server_work(&self, delay_ticks: u32, label: impl Into<String>) -> Option<u64> {
        self.work_queue
            .lock()
            .expect("illagerwarship work_queue poisoned")
            .enqueue(delay_ticks, label)
    }

    /// Pending task count in the server-tick work queue.
    pub fn pending_work(&self) -> usize {
        self.work_queue
            .lock()
            .expect("illagerwarship work_queue poisoned")
            .len()
    }

    fn tick_phase(&self, phase: ServerTickPhase) -> Vec<rules::QueuedWork> {
        if matches!(phase, ServerTickPhase::ServerTickEnd { .. }) {
            self.work_queue
                .lock()
                .expect("illagerwarship work_queue poisoned")
                .tick()
        } else {
            Vec::new()
        }
    }

    fn dispatch_command(&self, host: &mut dyn ServerHost, literals: &[&str]) -> Flow {
        match literals {
            ["illagerwarship", "info"] => {
                let _ = host
                    .commands()
                    .feedback(Text::literal(rules::structure_summary()));
                Flow::Cancel
            }
            _ => Flow::Continue,
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Illagerwarship {
    fn register(&self, _r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        // Upstream mod registers no blocks, items, or custom entities.
    }

    fn server_tick(&self, _host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        let _due = self.tick_phase(event.phase);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let words: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        self.dispatch_command(host, &words)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "illagerwarship",
            Box::new(Illagerwarship::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert!(rules::is_valid_id(rules::STRUCTURE_ID));
            assert!(rules::is_warship_biome("minecraft:deep_ocean"));
        });
    }

    #[test]
    fn registers_info_command_and_handles_dispatch() {
        let mod_impl = Illagerwarship::default();
        let mut host = FakeHost::new();

        let mut cmds = Vec::new();
        let mut reg_ev = RegisterCommandsEvent {
            commands: &mut cmds,
        };
        mod_impl.register_commands(&mut host, &mut reg_ev);
        assert_eq!(cmds.len(), 1);
        assert_eq!(cmds[0].usage, "illagerwarship info");

        assert!(matches!(
            mod_impl.dispatch_command(&mut host, &["illagerwarship", "info"]),
            Flow::Cancel
        ));
        assert_eq!(host.commands.feedback.len(), 1);
        assert_eq!(
            host.commands.feedback[0],
            Text::literal(rules::structure_summary())
        );

        assert!(matches!(
            mod_impl.dispatch_command(&mut host, &["other", "info"]),
            Flow::Continue
        ));
        assert!(matches!(
            mod_impl.dispatch_command(&mut host, &["illagerwarship", "unknown"]),
            Flow::Continue
        ));
        assert_eq!(
            host.commands.feedback.len(),
            1,
            "unmatched commands must not emit feedback"
        );
    }

    #[test]
    fn queue_server_work_rejects_zero_delay() {
        let mod_impl = Illagerwarship::default();
        assert_eq!(mod_impl.queue_server_work(0, "invalid"), None);
        assert_eq!(mod_impl.pending_work(), 0);
    }

    #[test]
    fn server_tick_drains_work_queue_only_at_tick_end() {
        let mod_impl = Illagerwarship::default();
        assert!(mod_impl.queue_server_work(1, "first").is_some());
        assert!(mod_impl.queue_server_work(2, "second").is_some());
        assert_eq!(mod_impl.pending_work(), 2);

        let due_start = mod_impl.tick_phase(ServerTickPhase::ServerTickStart {
            world_running: true,
        });
        assert!(due_start.is_empty());
        assert_eq!(mod_impl.pending_work(), 2);

        let due_end_1 = mod_impl.tick_phase(ServerTickPhase::ServerTickEnd {
            world_running: true,
        });
        assert_eq!(due_end_1.len(), 1);
        assert_eq!(due_end_1[0].label, "first");
        assert_eq!(mod_impl.pending_work(), 1);

        let due_end_2 = mod_impl.tick_phase(ServerTickPhase::ServerTickEnd {
            world_running: true,
        });
        assert_eq!(due_end_2.len(), 1);
        assert_eq!(due_end_2[0].label, "second");
        assert_eq!(mod_impl.pending_work(), 0);
    }
}
