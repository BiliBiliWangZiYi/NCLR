// Support module injected as `crate::game::native_configs::ws_config`.
//
// The anvil wear override runs inside the game crate (a mixin in
// `stations.rs`) and cannot call the mod's hooks. It reads the three wear keys
// from the server config text the game has already loaded and hot-reloads
// (`native_configs.rs`) through the mod crate's public `parse_wear_settings`,
// so comments, quoted `#`, repeated keys and invalid booleans/numbers follow
// the same rules as the mod's own config parser. That is the same text the
// mod's `config_reloading` hook receives, so editing the file while a world is
// open is picked up the next time the game reads it.
use super::Game;
use std::sync::atomic::{AtomicBool, Ordering};

const MOD_ID: &str = "workstation_showcase";

/// Whether the local combine about to take its result is a rename-only
/// operation; read and cleared by the wear override.
static RENAME_ONLY: AtomicBool = AtomicBool::new(false);

pub(crate) fn note_rename_only(only: bool) {
    RENAME_ONLY.store(only, Ordering::Relaxed);
}

/// Takes the rename-only flag, leaving it clear for the next combine.
pub(crate) fn take_rename_only() -> bool {
    RENAME_ONLY.swap(false, Ordering::Relaxed)
}

/// `anvil_rules_enabled`, `anvil_break_chance` and `risk_free_anvil_renaming`
/// from the loaded server config: vanilla (0.12, never risk-free) when the
/// rules are disabled or no config is loaded yet, the Easy Anvils defaults
/// otherwise. The text goes through the mod's own `parse_wear_settings`, so
/// comments, quoted `#`, repeated keys and invalid booleans/numbers behave
/// exactly as the anvil cost config does.
pub(crate) fn wear_settings(game: &Game<'_>) -> (f32, bool) {
    let mut wear = (true, 0.05f32, true);
    for tracked in &game.native_configs.files {
        let config = &tracked.config;
        if config.mod_id != MOD_ID || config.kind != mod_api::ConfigKind::Server {
            continue;
        }
        wear = mod_workstation_showcase::parse_wear_settings(&config.text);
    }
    if wear.0 {
        (wear.1, wear.2)
    } else {
        (0.12, false)
    }
}

/// Drop the pending rename-only note when the server/world stops and its
/// configs unload; the flag is per take and must not outlive the world (a
/// portable station or a no-remote local take can leave it set otherwise).
pub(crate) fn reset() {
    RENAME_ONLY.store(false, Ordering::Relaxed);
}
