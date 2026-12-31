//! `mns` — Moog's Nether Structures for Horizon: the jar's 52 Nether structures
//! carried as 26.3 data on the vanilla jigsaw route (the required
//! `moogs_structures` library types map to `minecraft:jigsaw` and the `horizon:`
//! worldgen keys at the pin; see `notes.md` for the family table). This crate
//! registers no structure type and places nothing itself — the game's own
//! jigsaw assembler runs the carried pools.
//!
//! | Moment | What the port does |
//! |---|---|
//! | [`Mod::register_commands`] | declares `/mns status` |
//! | [`Mod::run_mod_command`] | answers it from [`runtime`] |
pub mod runtime;

use mod_api::{
    self, Command, Flow, Hooks, RegisterCommandsEvent, RunModCommandEvent, ServerHost, Text,
};

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Declare `/mns …` in the server's command tree.
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::new("mns"));
        event.commands.push(Command::new("mns status"));
    }

    /// Answer `/mns status` with the carried counts and the blocked family.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let path: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        let lines: Vec<String> = match path.as_slice() {
            ["mns"] => vec!["mns: /mns status".to_string()],
            ["mns", "status"] => runtime::status_lines(),
            _ => return Flow::Continue,
        };
        for line in lines {
            let _ = host.commands().feedback(Text::literal(line));
        }
        Flow::Cancel
    }
}
