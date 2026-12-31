//! Bells & Whistles — the one `impl Hooks` at the crate root.
//!
//! The slice is content only: the 36 decorative blocks and their items, loot, recipes, tags and
//! creative tab are carried in `assets/` and `data/`, and the original mod at 0.4.7 ships no
//! block entity, entity, menu, renderer, config or network code. There is therefore no hook to
//! implement — the empty `impl Hooks` is the whole glue, and it exists because a flat SDK package
//! with code is a native mod.
//!
//! `runtime` is the port's pure catalogue and, since 0.3.1/0.3.2/0.3.3, the pure `published_speed`,
//! `published_status`, `published_measure` and `headlight_reading_at` mappings for the cross-mod gate;
//! since 0.3.14 also the `upstream_map_colour` table and its `map_colour_matches` verdict. It has no
//! `mod_api` types, so `cargo test` alone proves it. `support` is the thin game-side glue that reads a
//! neighbouring Create block entity's saved NBT through the SDK's block-entity data API, walks the
//! six faces of one of this port's own placed headlights, and reads a placed block's resolved
//! `MapColor` through the block-state host API — no Rust symbol from another port is named.
pub mod runtime;
mod support;

use mod_api::{self, Flow, Hooks, RegisterCommandsEvent, RunModCommandEvent, ServerHost};

/// The mod's session value. The macro boxes one `Default` instance for the session; nothing is
/// kept in it because this slice registers content from data and never runs code.
#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// `/bellsandwhistles speed <pos>` — this port's own parsed readout of a
    /// neighbour's published kinetics data (0.3.1, the cross-mod gate).
    fn register_commands(&self, host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        let _ = host;
        support::on_register_commands(event);
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        support::on_run_mod_command(host, event)
    }
}
