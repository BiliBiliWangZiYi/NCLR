//! The `rednet` surface: the pure rules under the Lua API.
//!
//! Pure: no host, no world. The artefact is `rom/apis/rednet.lua` in the jar
//! (`cc-tweaked-1.21.1-forge-1.121.0.jar`): `rednet.open(side)` opens a modem on
//! the computer's own id channel and on `CHANNEL_BROADCAST`, `rednet.send`
//! wraps a message for one recipient id, and `rednet.lookup` answers through
//! the `host`/`unhost` registrations a computer makes. This module owns the
//! numbers and decisions that logic rests on; `lib.rs` performs the world
//! side (scanning peers, enqueueing on their block entities) and `runtime.rs`
//! the Lua builtins.

use crate::runtime::LuaValue;

/// The channel `rednet.broadcast` sends on (`CHANNEL_BROADCAST` in the artefact).
pub const CHANNEL_BROADCAST: i64 = 65_535;

/// The channel rednet repeaters rebroadcast on (`CHANNEL_REPEAT`). Carried as the
/// artefact's number; the repeater program over it is not ported.
pub const CHANNEL_REPEAT: i64 = 65_533;

/// How many channels rednet reserves for computer ids: an id at or past this
/// wraps (`MAX_ID_CHANNELS` in the artefact).
pub const MAX_ID_CHANNELS: i64 = 65_500;

/// The channel a computer's own id opens (`id_as_channel` in the artefact).
#[must_use]
pub fn id_as_channel(id: i64) -> i64 {
    id.rem_euclid(MAX_ID_CHANNELS)
}

/// The next computer id in the world counter file's text, or 0 for a fresh or
/// malformed file (the counter `lib.rs` keeps in the world's data file).
#[must_use]
pub fn parse_next_id(text: &str) -> i64 {
    text.trim()
        .parse::<i64>()
        .ok()
        .filter(|next| *next >= 0)
        .unwrap_or(0)
}

/// The world counter file's text for `next`.
#[must_use]
pub fn format_next_id(next: i64) -> String {
    format!("{next}\n")
}

/// Whether a transmission between two rednet-open computers is heard: both
/// ends hold a modem of the same kind, and a wireless pair stands within the
/// modem network's [`crate::modem_net::WIRELESS_RANGE`] (the artefact's
/// wireless rule; a wired pair's reach is the cable network, which this port
/// does not carry, so the peer scan bounds it).
#[must_use]
pub fn delivery_eligible(
    sender_wireless: bool,
    sender_wired: bool,
    target_wireless: bool,
    target_wired: bool,
    distance: f64,
) -> bool {
    (sender_wireless && target_wireless && distance <= crate::modem_net::WIRELESS_RANGE)
        || (sender_wired && target_wired)
}

/// Whether `hosts` (protocol, hostname pairs a computer registered) answers a
/// lookup for `protocol`, restricted to `hostname` when one is given.
#[must_use]
pub fn host_matches(hosts: &[(String, String)], protocol: &str, hostname: Option<&str>) -> bool {
    hosts.iter().any(|(registered, host)| {
        registered == protocol && hostname.is_none_or(|name| name == host || name == "localhost")
    })
}

/// The deterministic-replay dedup key for one `rednet.send`: a replayed run
/// must not deliver the same send twice, so the sending computer remembers
/// the keys it already sent (in its saved compound) and a repeat is answered
/// as sent without delivering again.
#[must_use]
pub fn sent_key(recipient: i64, message: &LuaValue, protocol: Option<&str>) -> String {
    format!("{recipient}|{}|{message:?}", protocol.unwrap_or(""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_as_channel_wraps_at_the_artefacts_limit() {
        assert_eq!(CHANNEL_BROADCAST, 65_535);
        assert_eq!(CHANNEL_REPEAT, 65_533);
        assert_eq!(id_as_channel(0), 0);
        assert_eq!(id_as_channel(2), 2);
        assert_eq!(id_as_channel(65_500), 0);
        assert_eq!(id_as_channel(65_501), 1);
    }

    #[test]
    fn the_world_counter_round_trips_and_a_bad_file_is_a_fresh_world() {
        assert_eq!(parse_next_id(""), 0);
        assert_eq!(parse_next_id("garbage"), 0);
        assert_eq!(parse_next_id("-3"), 0);
        assert_eq!(parse_next_id(" 41\n"), 41);
        assert_eq!(format_next_id(41), "41\n");
        assert_eq!(parse_next_id(&format_next_id(7)), 7);
    }

    #[test]
    fn delivery_needs_the_same_modem_kind_and_wireless_range() {
        // Wireless to wireless within range; wired to wired at any scanned
        // distance (the cable graph is not carried); a kind mismatch never.
        assert!(delivery_eligible(true, false, true, false, 64.0));
        assert!(!delivery_eligible(true, false, true, false, 64.1));
        assert!(delivery_eligible(false, true, false, true, 500.0));
        assert!(!delivery_eligible(true, false, false, true, 3.0));
        assert!(!delivery_eligible(false, true, true, false, 3.0));
        assert!(!delivery_eligible(false, false, true, false, 3.0));
    }

    #[test]
    fn a_host_registration_matches_its_protocol_and_optional_hostname() {
        let hosts = vec![("testsvc".to_owned(), "recvhost".to_owned())];
        assert!(host_matches(&hosts, "testsvc", None));
        assert!(host_matches(&hosts, "testsvc", Some("recvhost")));
        assert!(host_matches(&hosts, "testsvc", Some("localhost")));
        assert!(!host_matches(&hosts, "testsvc", Some("other")));
        assert!(!host_matches(&hosts, "other", None));
        assert!(!host_matches(&[], "testsvc", None));
    }

    #[test]
    fn a_sent_key_names_recipient_message_and_protocol() {
        let hello = LuaValue::Str("hello".to_owned());
        assert_eq!(
            sent_key(2, &hello, None),
            sent_key(2, &hello, None),
            "the same send keys the same"
        );
        assert_ne!(sent_key(2, &hello, None), sent_key(3, &hello, None));
        assert_ne!(sent_key(2, &hello, None), sent_key(2, &hello, Some("dns")));
        assert_ne!(
            sent_key(2, &hello, None),
            sent_key(2, &LuaValue::Str("again".to_owned()), None)
        );
    }
}
