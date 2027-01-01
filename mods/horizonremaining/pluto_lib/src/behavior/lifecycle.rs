//! The lifecycle family: server/level/chunk lifecycle receivers →
//! the pure lifecycle dispatch, plus the bridge's logged-in player
//! cache the player ops read back.
//!
//! Ported from the production crate's hooks of the same names
//! (hooks.rs `server_about_to_start`, `server_stopping`,
//! `server_tick`, `level_tick_pre`, `level_tick_post`, `chunk_load`,
//! `chunk_unload`) and its `remember_player` / `sole_player` pair.
//! The production line's `server_stopped` rode a native point
//! (`pluto_server_stopped`); the new API has the hook itself, so the
//! hook is the route here. The Slots listener
//! `server_stopped_dedicated` covers the dedicated server's
//! `Game::run_dedicated` return point — it deliberately does NOT
//! dispatch a second time (see slots.rs); whether the hook fires on
//! the dedicated path too is an in-game-proof question, recorded in
//! BEHAVIOR-REPORT.md.

use std::sync::Mutex;

use crate::pure::{i18n_api, lifecycle_events_v1, world_api_v1};

use super::player_ops;

/// Players currently logged in, (uuid, name) — the production
/// line's `LOGGED_IN` table, kept by the login/logout receivers.
static LOGGED_IN: Mutex<Vec<(u128, String)>> = Mutex::new(Vec::new());

/// Client locales by player uuid, from the
/// `client_information_updated` receiver — the new API's form of
/// the client information the old host read directly.
static LOCALES: Mutex<Vec<(u128, String)>> = Mutex::new(Vec::new());

/// Records a login (`joined`) or logout in the player cache.
pub fn remember_player(uuid: u128, name: &str, joined: bool) {
    let Ok(mut players) = LOGGED_IN.lock() else { return };
    players.retain(|(known, _)| *known != uuid);
    if joined {
        players.push((uuid, name.to_string()));
    }
}

/// The only player logged in (a single-player world's), None when
/// there are none or several.
pub fn sole_player() -> Option<(u128, String)> {
    let players = LOGGED_IN.lock().ok()?;
    if players.len() == 1 { players.first().cloned() } else { None }
}

/// Records a player's client locale (the
/// `client_information_updated` receiver).
pub fn note_player_language(uuid: u128, locale: &str) {
    let Ok(mut locales) = LOCALES.lock() else { return };
    locales.retain(|(known, _)| *known != uuid);
    locales.push((uuid, locale.to_string()));
}

/// A player's client locale, when the bridge has been told it.
pub fn player_language(uuid: u128) -> Option<String> {
    LOCALES.lock().ok()?.iter().find(|(known, _)| *known == uuid).map(|(_, locale)| locale.clone())
}

/// `server_about_to_start` → the pure starting dispatch.
pub fn about_to_start(dedicated: bool) {
    lifecycle_events_v1::server_starting(dedicated);
}

/// `server_stopping` → the pure stopping dispatch.
pub fn stopping(dedicated: bool) {
    lifecycle_events_v1::server_stopping(dedicated);
}

/// `server_stopped` → the pure stopped dispatch.
pub fn stopped(dedicated: bool) {
    lifecycle_events_v1::server_stopped(dedicated);
}

/// `server_tick`: at the start phase the language poll runs first,
/// as on the production line, then the pure tick dispatch for the
/// phase. The dispatch runs scoped — server-tick pure callbacks
/// reach players through the ops scope.
pub fn server_tick(host: &mut dyn mod_api::ServerHost, phase: &mod_api::ServerTickPhase) {
    player_ops::scoped_server(host, || match phase {
        mod_api::ServerTickPhase::ServerTickStart { .. } => {
            i18n_api::poll_language();
            lifecycle_events_v1::server_tick(true);
        }
        mod_api::ServerTickPhase::ServerTickEnd { .. } => {
            lifecycle_events_v1::server_tick(false);
        }
        _ => {}
    });
}

/// `level_tick_pre`: publish the level's build range for the
/// readers that run outside a world callback, then the pure
/// world-tick dispatch. Runs on either side, as the hook does.
pub fn level_tick_pre(side: mod_api::HostSide, level: mod_api::LevelRef) {
    let (dimension, height) = match side {
        mod_api::HostSide::Server(host) => (level.dimension().id(host), level.height(host)),
        mod_api::HostSide::Client(host) => (level.dimension().id(host), level.height(host)),
    };
    let Some(dimension) = dimension else { return };
    if let Some((min_y, height)) = height {
        world_api_v1::publish_level_height(&dimension, [min_y, min_y + height]);
    }
    lifecycle_events_v1::world_tick(true, &dimension);
}

/// `level_tick_post`: the pure world-tick end dispatch. The
/// production line also flushed the damage callbacks' queued drop
/// actions here through a native entry
/// (`pluto_damage_facts_access::push_drop`) that has no new-API
/// counterpart yet — that flush is recorded as remaining work in
/// BEHAVIOR-REPORT.md, with the entity family.
pub fn level_tick_post(side: mod_api::HostSide, level: mod_api::LevelRef) {
    let dimension = match &side {
        mod_api::HostSide::Server(host) => level.dimension().id(*host),
        mod_api::HostSide::Client(host) => level.dimension().id(*host),
    };
    if let Some(dimension) = &dimension {
        lifecycle_events_v1::world_tick(false, dimension);
    }
    // The drop actions the damage callbacks queued (production
    // drained them here through the damage-facts pack transport's
    // `push_drop`): on this API they spawn directly at the entity
    // (`EntityRef::spawn_at_location`, generated host impl L1300).
    // Reshape recorded in BEHAVIOR2-REPORT.md.
    if let mod_api::HostSide::Server(host) = side {
        for (entity, stack) in crate::pure::entity_events_v1::take_drop_actions() {
            let Ok(id) = u32::try_from(entity) else { continue };
            let host_ref: &dyn mod_api::Host = host;
            let Some(target) = host_ref.entity(id) else { continue };
            let Some(native) = super::entity_actions::native_of(host_ref, &stack) else {
                continue;
            };
            let _ = target.spawn_at_location(host, native, 0.0);
        }
        // The queued block work (production drained it through the
        // pack schedule-drain seam): extra breaks destroy with
        // drops, scheduled ticks fire now (this API has no delayed
        // tick call — the delay is dropped, recorded), and queued
        // actions apply what a LevelRef can apply. A queued *use*
        // has no reach here and reports unapplied.
        if let Some(dimension) = &dimension {
            crate::pure::events_interaction_v0::apply_pending_extra_breaks(dimension, |pos| {
                level
                    .destroy_block(host, pos, true, None, false)
                    .map(|drops| drops.is_some())
                    .unwrap_or(false)
            });
            world_api_v1::apply_pending_block_ticks(dimension, |pos, _block, _delay| {
                level.block_tick(host, pos)
            });
            world_api_v1::apply_pending_block_actions(dimension, |action| {
                use world_api_v1::PendingBlockAction;
                match action {
                    PendingBlockAction::Break { pos, drop } => level
                        .destroy_block(host, *pos, *drop, None, false)
                        .map(|drops| drops.is_some())
                        .unwrap_or(false),
                    PendingBlockAction::SetState { pos, state } => {
                        let host_ref: &dyn mod_api::Host = host;
                        let Some(native) = host_ref.block_state_id(state) else {
                            return false;
                        };
                        level
                            .set_block(
                                host,
                                *pos,
                                native,
                                mod_api::BlockUpdateFlags::NEIGHBORS
                                    | mod_api::BlockUpdateFlags::CLIENTS,
                            )
                            .unwrap_or(false)
                    }
                    PendingBlockAction::Use { .. } => false,
                }
            });
        }
    }
}

/// `chunk_load` → the pure chunk-loaded dispatch.
pub fn chunk_loaded(dimension: &str, chunk: [i32; 2], new: bool) {
    lifecycle_events_v1::chunk_loaded(dimension, chunk, new);
}

/// `chunk_unload` → the pure chunk-unloaded dispatch.
pub fn chunk_unloaded(dimension: &str, chunk: [i32; 2]) {
    lifecycle_events_v1::chunk_unloaded(dimension, chunk);
}
