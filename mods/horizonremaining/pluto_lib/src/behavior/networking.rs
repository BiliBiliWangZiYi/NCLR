//! The networking family: join/leave and payload receives → the
//! pure networking dispatch, always inside the host + player-ops
//! scopes, as the production crate's `scoped(host, …)` receivers
//! ran them (hooks.rs `net_from_client`, `net_from_server`,
//! `player_logged_in`, `player_logged_out`,
//! `client_player_network_logging_in`, `client_disconnecting`).
//!
//! Sends ride the typed payload channel in [`crate::payloads`]:
//! the pure surface's (channel, data) pairs travel inside the
//! `pluto:custom_data` envelope, and the pure send entry points
//! reach the tokens through the player ops adapter
//! ([`super::player_ops`]).

use crate::pure::networking_api_v1;

use super::{lifecycle, player_ops};

/// A client→server payload arrived: dispatch to the pure
/// from-client handlers with the server scopes open.
pub fn from_client(host: &mut dyn mod_api::ServerHost, player: u128, channel: &str, data: &[u8]) {
    player_ops::scoped_server(host, || networking_api_v1::from_client(player, channel, data));
}

/// A server→client payload arrived: dispatch to the pure
/// from-server handlers with the client scopes open.
pub fn from_server(host: &mut dyn mod_api::ClientHost, channel: &str, data: &[u8]) {
    player_ops::scoped_client(host, || networking_api_v1::from_server(channel, data));
}

/// `player_logged_in`: remember the player, then the pure
/// joined dispatch.
pub fn player_joined(host: &mut dyn mod_api::ServerHost, uuid: u128, name: &str) {
    lifecycle::remember_player(uuid, name, true);
    let name = name.to_string();
    player_ops::scoped_server(host, || networking_api_v1::player_joined(uuid, name));
}

/// `player_logged_out`: the pure left dispatch, then forget the
/// player. The production body first unwound the player's
/// attribute contributions (`entity_events_v1::forget_attributes` /
/// `forget_multiply_factors` against the host's attribute reads) —
/// that half belongs to the entity/attribute family and is recorded
/// as remaining work in BEHAVIOR-REPORT.md; the networking half
/// runs here in the production order (cleanup, then the dispatch —
/// the cleanup slots in before this call when it lands).
pub fn player_left(host: &mut dyn mod_api::ServerHost, uuid: u128, name: &str) {
    // Production order: remember the departure, run the pure
    // cleanup (armor / aim / attack-tick memories), unwind the
    // attribute record against the player's live bases (additions
    // come off first, then the multiply folds are divided back
    // out — production's order in `player_logged_out`), then
    // dispatch. The unwind is best-effort: a player the host can
    // no longer reach keeps the pure forget only, as production
    // noted of its own reach.
    lifecycle::remember_player(uuid, name, false);
    crate::pure::entity_events_v1::forget_armor(uuid);
    crate::pure::entity_events_v1::forget_aim(uuid);
    crate::pure::entity_events_v1::forget_attack_ticks(uuid);
    let held = crate::pure::entity_events_v1::forget_attributes(uuid);
    let factors = crate::pure::entity_events_v1::forget_multiply_factors(uuid);
    if !held.is_empty() || !factors.is_empty() {
        let living = {
            let host_ref: &dyn mod_api::Host = host;
            host.player(uuid).and_then(|target| host_ref.living(target.entity()))
        };
        if let Some(living) = living {
            for (attribute, amount) in &held {
                let base = {
                    let host_ref: &dyn mod_api::Host = host;
                    living.attribute_base(host_ref, attribute)
                };
                if let Some(base) = base {
                    living.set_attribute_base(host, attribute, base - amount);
                }
            }
            for (attribute, factor) in &factors {
                if *factor == 1.0 {
                    continue;
                }
                let base = {
                    let host_ref: &dyn mod_api::Host = host;
                    living.attribute_base(host_ref, attribute)
                };
                if let Some(base) = base {
                    living.set_attribute_base(host, attribute, base / factor);
                }
            }
        }
    }
    let name_owned = name.to_string();
    player_ops::scoped_server(host, || networking_api_v1::player_left(uuid, name_owned));
}

/// The local player logged into a world on the client.
pub fn client_joined(host: &mut dyn mod_api::ClientHost) {
    player_ops::scoped_client(host, networking_api_v1::client_joined);
}

/// The client is disconnecting.
pub fn client_disconnecting() {
    networking_api_v1::client_disconnecting();
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use crate::pure::base::Identifier;
    use crate::pure::networking_api_v1::{ServerPlayConnectionEvents, ServerPlayNetworking};

    use super::*;

    static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

    #[test]
    fn join_and_payload_dispatch_reach_the_pure_handlers_scoped() {
        ServerPlayConnectionEvents::JOIN.register(|connection| {
            SEEN.lock().unwrap().push(format!("join:{}:{}", connection.player.uuid, connection.name));
        });
        ServerPlayNetworking::register_global_receiver(
            Identifier::parse("test:bridge_channel").unwrap(),
            |player, data| {
                SEEN.lock().unwrap().push(format!("payload:{player}:{}", String::from_utf8_lossy(data)));
            },
        )
        .expect("receiver registration");

        let mut fake = mod_api::testing::FakeHost::new();
        let host: &mut dyn mod_api::ServerHost = &mut fake;
        player_joined(host, 42, "Tester");
        from_client(host, 42, "test:bridge_channel", b"hello");
        player_left(host, 42, "Tester");

        let seen = SEEN.lock().unwrap();
        assert_eq!(
            *seen,
            vec![
                "join:42:Tester".to_string(),
                "payload:42:hello".to_string(),
            ],
            "the join and payload dispatches must reach the pure handlers"
        );
    }
}
