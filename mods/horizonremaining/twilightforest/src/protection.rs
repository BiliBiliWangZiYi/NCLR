//! The checks a portal activation must pass before it converts a pool or calls lightning.
//!
//! Upstream forms a portal from `PlayerTickEvent.Post`: the *player* is the actor even though
//! the block write is actor-free (`Level.setBlock`), so the same gate vanilla applies to that
//! player's own block placement has to be applied here — build permission, the world border,
//! and a dedicated server's spawn protection (`ServerLevel.mayInteract`). And upstream requires
//! the catalyst to be the player's own drop (`entityItem.getOwner() == player`), so a dropped
//! item never acts with someone else's rights.
//!
//! The rule is pure (see the tests at the bottom); [`crate::portal`] reads the game for it.

use mod_api::EntityRef;

/// Vanilla's `server.properties` default for `spawn-protection` (blocks around the world
/// spawn): the value the server uses when its file does not carry the key.
pub(crate) const VANILLA_SPAWN_PROTECTION: i32 = 16;

/// `Commands.LEVEL_ADMINS`: an operator bypasses spawn protection
/// (`DedicatedServer.isSpawnProtected`'s `player.hasPermissions(2)`).
pub(crate) const LEVEL_ADMINS: u8 = 2;

/// What the game answers about one player's right to convert the pool at `pos`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rights {
    /// `Player.mayBuild`: survival and creative may; a spectator may not, and an adventure
    /// player depends on the stack (the next field).
    pub may_build: bool,
    /// `Player.mayUseItemAt(pos, face, stack)`: the game's own "may this player use this
    /// stack here" check, which an adventure player's `can_place_on` component decides.
    pub may_use_at: bool,
    /// Inside the level's world border.
    pub inside_border: bool,
    /// A dedicated server process (`Dist::DedicatedServer`). An integrated server never
    /// applies spawn protection (`MinecraftServer.isSpawnProtected` is false there).
    pub dedicated: bool,
    /// The player's permission level is at least `LEVEL_ADMINS`.
    pub op: bool,
    /// The server's `spawn-protection` radius, 0 when it is off.
    pub spawn_protection: i32,
    /// The world's shared spawn (`LevelData.getRespawnData`), Overworld coordinates.
    pub spawn: Option<[i32; 3]>,
    /// The pool is in the Overworld, the only dimension spawn protection covers
    /// (`DedicatedServer.isSpawnProtected` compares against `Level.OVERWORLD`).
    pub in_overworld: bool,
}

/// Whether the player may convert a pool at `pos`: vanilla's `ServerLevel.mayInteract` plus
/// the build permission its own placement would need.
#[must_use]
pub(crate) fn may_edit(pos: [i32; 3], rights: &Rights) -> bool {
    rights.may_build && rights.may_use_at && rights.inside_border && !spawn_protected(pos, rights)
}

/// `DedicatedServer.isSpawnProtected(pos, player)`: a non-operator inside a positive
/// `spawn-protection` radius of the Overworld's shared spawn.
#[must_use]
pub(crate) fn spawn_protected(pos: [i32; 3], rights: &Rights) -> bool {
    if !rights.dedicated || rights.op || rights.spawn_protection <= 0 || !rights.in_overworld {
        return false;
    }
    let Some(spawn) = rights.spawn else {
        // Without the world's spawn there is no radius to test; nothing is claimed.
        return false;
    };
    let radius = rights.spawn_protection.max(1);
    (pos[0] - spawn[0]).abs() <= radius && (pos[2] - spawn[2]).abs() <= radius
}

/// Whether the catalyst entity belongs to the ticked player
/// (`entityItem.getOwner() == player`): someone else's drop is not this player's action.
#[must_use]
pub(crate) fn catalyst_is_players(owner: Option<EntityRef>, player: EntityRef) -> bool {
    owner == Some(player)
}

/// `server.properties`'s `spawn-protection` (the first `spawn-protection=` line), or vanilla's
/// default when the file does not carry a number for it.
#[must_use]
pub(crate) fn spawn_protection_from(properties: &str) -> i32 {
    properties
        .lines()
        .filter_map(|line| line.trim().split_once('='))
        .find(|(key, _)| key.trim() == "spawn-protection")
        .and_then(|(_, value)| value.trim().parse::<i32>().ok())
        .unwrap_or(VANILLA_SPAWN_PROTECTION)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::WorldEpoch;

    fn rights() -> Rights {
        Rights {
            may_build: true,
            may_use_at: true,
            inside_border: true,
            dedicated: false,
            op: false,
            spawn_protection: 0,
            spawn: Some([0, 64, 0]),
            in_overworld: true,
        }
    }

    /// A survival or creative player acting outside every protection may light a portal:
    /// the control case that keeps the rule from refusing everything.
    #[test]
    fn an_unprotected_survival_edit_is_allowed() {
        assert!(may_edit([1000, 64, 1000], &rights()));
    }

    /// A spectator's or an adventure player's drop must not convert a pool: the actor-free
    /// write never asks the game, so its build permission is checked here.
    #[test]
    fn a_player_who_may_not_build_is_refused() {
        let mut spectator = rights();
        spectator.may_build = false;
        assert!(!may_edit([1000, 64, 1000], &spectator));

        let mut adventure = rights();
        adventure.may_use_at = false;
        assert!(!may_edit([1000, 64, 1000], &adventure));
    }

    /// A position outside the world border is refused, as `Level.mayInteract` refuses it.
    #[test]
    fn an_edit_outside_the_border_is_refused() {
        let mut outside = rights();
        outside.inside_border = false;
        assert!(!may_edit([1000, 64, 1000], &outside));
    }

    /// The review finding: a normal player's tick in a dedicated server's spawn-protection
    /// area must not convert a pool. The radius is the server's, and an operator is exempt.
    #[test]
    fn a_dedicated_servers_spawn_protection_is_enforced() {
        let mut server = rights();
        server.dedicated = true;
        server.spawn_protection = 16;
        assert!(!may_edit([4, 70, 4], &server), "inside the radius");
        assert!(
            may_edit([17, 70, 17], &server),
            "one block outside the radius"
        );
        // The radius is a square around the shared spawn on x/z only.
        assert!(may_edit([0, 70, 17], &server), "z outside the radius");

        let mut op = server;
        op.op = true;
        assert!(may_edit([4, 70, 4], &op), "an operator is exempt");

        let mut off = server;
        off.spawn_protection = 0;
        assert!(may_edit([4, 70, 4], &off), "spawn protection off");

        let mut nether = server;
        nether.in_overworld = false;
        assert!(may_edit([4, 70, 4], &nether), "another dimension");

        let mut integrated = server;
        integrated.dedicated = false;
        assert!(
            may_edit([4, 70, 4], &integrated),
            "an integrated server never applies spawn protection"
        );
    }

    /// Only the player's own drop is a catalyst, as `GatePearlItem`-style owner checks in
    /// upstream require: another player's (or a dispenser's) item never acts for them.
    #[test]
    fn only_the_players_own_catalyst_counts() {
        let player = EntityRef::new(WorldEpoch::new(1), 7);
        let other = EntityRef::new(WorldEpoch::new(1), 8);
        assert!(catalyst_is_players(Some(player), player));
        assert!(!catalyst_is_players(Some(other), player));
        assert!(!catalyst_is_players(None, player));
    }

    /// The radius comes from the server's own file; a missing key is vanilla's default, and
    /// a malformed one is not a radius.
    #[test]
    fn the_spawn_protection_radius_is_the_servers_own() {
        assert_eq!(
            spawn_protection_from("spawn-protection=8\nmax-players=20\n"),
            8
        );
        assert_eq!(spawn_protection_from("spawn-protection=0\n"), 0);
        assert_eq!(
            spawn_protection_from("spawn-protection=abc\n"),
            VANILLA_SPAWN_PROTECTION
        );
        assert_eq!(
            spawn_protection_from("max-players=20\n"),
            VANILLA_SPAWN_PROTECTION
        );
        assert_eq!(
            spawn_protection_from("  spawn-protection = 4  \n"),
            4,
            "the file's own spacing around the key is allowed"
        );
    }
}
