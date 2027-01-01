//! `WrappedUserProperties.java`.

use crate::config::ncr_config::NCRConfig;

/// authlib's `UserFlag`s, as Horizon's `ban_notice::UserProperties` keeps them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UserFlags {
    pub servers_allowed: bool,
    pub realms_allowed: bool,
    pub chat_allowed: bool,
    pub chat_friends_only: bool,
    pub profanity_filter_enabled: bool,
    pub friends_enabled: bool,
    pub accept_friend_invites: bool,
    pub telemetry_enabled: bool,
    pub optional_telemetry_available: bool,
}

/// `of(properties)`: the new properties' flags. The new `UserProperties` has an empty banned
/// scopes map (`Map.of()`): the caller clears the multiplayer ban.
pub fn of(properties: UserFlags) -> UserFlags {
    of_with(NCRConfig::get_instance(), properties)
}

fn of_with(config: NCRConfig, properties: UserFlags) -> UserFlags {
    let mut flags = UserFlags::default();

    flags.chat_allowed = true; // always let the player access chat
    flags.servers_allowed = true; // always let the player open multiplayer menu
    flags.realms_allowed = true; // always let the player open Realms menu
    flags.friends_enabled = true; // not sure if we need this, but let it be
    // flags.chat_friends_only = true; // not adding this for obvious reasons

    flags.accept_friend_invites = properties.accept_friend_invites; // I assume this is user-controller

    if config.allow_telemetry {
        // weird flex but ok
        flags.telemetry_enabled = properties.telemetry_enabled;
        flags.optional_telemetry_available = properties.optional_telemetry_available;
    }

    if config.allow_profanity_filter {
        // never seen anyone actually want this, but sure
        flags.profanity_filter_enabled = properties.profanity_filter_enabled;
    }

    flags
}

#[cfg(test)]
mod tests {
    use super::*;

    fn restricted() -> UserFlags {
        UserFlags {
            chat_friends_only: true,
            profanity_filter_enabled: true,
            accept_friend_invites: true,
            telemetry_enabled: true,
            optional_telemetry_available: true,
            ..UserFlags::default()
        }
    }

    #[test]
    fn default_config_opens_chat_servers_realms_and_drops_the_rest() {
        let config = NCRConfig { enable_mod: true, allow_telemetry: false, allow_profanity_filter: false };
        let flags = of_with(config, restricted());
        assert!(flags.chat_allowed && flags.servers_allowed && flags.realms_allowed && flags.friends_enabled);
        assert!(!flags.chat_friends_only);
        assert!(flags.accept_friend_invites);
        assert!(!flags.profanity_filter_enabled);
        assert!(!flags.telemetry_enabled && !flags.optional_telemetry_available);
    }

    #[test]
    fn telemetry_and_profanity_flags_follow_the_account_when_allowed() {
        let config = NCRConfig { enable_mod: true, allow_telemetry: true, allow_profanity_filter: true };
        let flags = of_with(config, restricted());
        assert!(flags.telemetry_enabled && flags.optional_telemetry_available && flags.profanity_filter_enabled);
        let flags = of_with(config, UserFlags::default());
        assert!(!flags.telemetry_enabled && !flags.profanity_filter_enabled && !flags.accept_friend_invites);
    }
}
