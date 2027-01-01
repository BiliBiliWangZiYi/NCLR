//! The heat capability's pure rules (upstream `HeatProvider` / `HeatReceiver`,
//! `CapabilityRegistry.HEAT_PROVIDER` / `HEAT_RECEIVER`): a heat consumer is
//! heated by a provider next to it, asked through the provider's face toward
//! the consumer (`HeatConsumerBehaviour.hasHeatProvider` asks the block below
//! through `Direction.UP`), or by its own receiver's hot-until window (the
//! caloric emitter's push, `caloric::is_hot`).

use crate::logistics::{Facing, Pos};

/// The mod's heat-provider capability name (upstream
/// `Theurgy.loc("heat_provider")`).
pub const HEAT_PROVIDER_NAME: &str = "theurgy:heat_provider";
/// The mod's heat-receiver capability name (upstream
/// `Theurgy.loc("heat_receiver")`).
pub const HEAT_RECEIVER_NAME: &str = "theurgy:heat_receiver";

/// The cell of the heat provider `facing` of `pos`, and the side it is asked
/// through: the provider's own face pointing back at the consumer
/// (`facing.opposite()`; the block below is asked through `Direction.UP`).
#[must_use]
pub fn provider_at(pos: Pos, facing: Facing) -> (Pos, Facing) {
    let step = facing.offset();
    (
        [pos[0] + step[0], pos[1] + step[1], pos[2] + step[2]],
        facing.opposite(),
    )
}

/// Whether one heat sample reads heated (`HeatConsumerBehaviour.isHeated`):
/// a provider answered hot, or the receiver's hot-until lies ahead of `now`
/// (strictly, upstream's `getIsHotUntil() > gameTime`).
#[must_use]
pub fn heated(provider_hot: bool, hot_until: i64, now: i64) -> bool {
    provider_hot || hot_until > now
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Upstream asks `HEAT_PROVIDER` at `pos.below()` with `Direction.UP`.
    #[test]
    fn the_block_below_is_asked_through_its_up_side() {
        assert_eq!(
            provider_at([10, 20, 30], Facing::Down),
            ([10, 19, 30], Facing::Up)
        );
    }

    /// Every side is asked once, from its own cell, through the face toward
    /// the consumer.
    #[test]
    fn every_side_is_asked_once_from_its_own_cell() {
        let mut seen: Vec<Pos> = Vec::new();
        for facing in Facing::ALL {
            let (at, side) = provider_at([0, 0, 0], facing);
            assert_eq!(at, facing.offset(), "{facing:?} lands on its own cell");
            assert_eq!(
                side,
                facing.opposite(),
                "the provider is asked through the face toward the consumer"
            );
            assert!(!seen.contains(&at), "the same cell twice: {at:?}");
            seen.push(at);
        }
        assert_eq!(seen.len(), 6);
    }

    /// A hot provider heats even with no receiver window; an unexpired
    /// receiver window heats with no provider; exactly now is expired.
    #[test]
    fn any_hot_provider_or_a_pending_hot_until_heats() {
        assert!(heated(true, 0, 100), "a hot provider heats");
        assert!(heated(false, 101, 100), "hot until after now heats");
        assert!(!heated(false, 100, 100), "hot until exactly now expired");
        assert!(!heated(false, 0, 100), "nothing hot anywhere");
    }

    /// The names are upstream's, namespaced `theurgy:` - the contract a
    /// foreign provider would have to agree on.
    #[test]
    fn the_capability_names_are_upstreams() {
        assert_eq!(HEAT_PROVIDER_NAME, "theurgy:heat_provider");
        assert_eq!(HEAT_RECEIVER_NAME, "theurgy:heat_receiver");
    }
}
