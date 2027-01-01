//! The caloric flux emitter's pure rules (`CaloricFluxEmitterBlockEntity`):
//! a mercury-flux store that, every 20 ticks while enabled, spends 100 flux
//! to keep one linked heat consumer hot for 120 ticks — within a maximum
//! range of 8 blocks (`CaloricFluxEmitterSelectionBehaviour.getBlockRange`),
//! and only while that consumer could craft (`CraftingHeatReceiver`).
//! The consumer side is `HeatConsumerBehaviour`: heated when its saved
//! `hotUntil` is still ahead of the game time.

/// The emitter's mercury-flux capacity (`CAPACITY`).
pub const FLUX_CAPACITY: u32 = 1000;
/// Flux spent per heating (`FLUX_PER_HEAT`): one mercury shard's 800 flux
/// therefore heats for eight pushes.
pub const FLUX_PER_HEAT: u32 = 100;
/// How long one push keeps the target hot (`HEAT_TARGET_FOR_TICKS`).
pub const HEAT_TARGET_TICKS: i64 = 120;
/// The emitter's slow tick (`TICK_INTERVAL`) and the consumers' heat sample.
pub const TICK_INTERVAL: u64 = 20;
/// The maximum target range in blocks (`getBlockRange`); the book's
/// "maximum range is 8 blocks".
pub const RANGE: i32 = 8;

/// Whether `target` stands within [`RANGE`] of `emitter`, by squared
/// distance. Upstream keeps a selected point only while
/// `closerThan(emitter, 8)` — the squared distance *under* 64 — which drops
/// a target exactly 8 blocks away although the book promises a maximum
/// range of 8; this port follows the book (inclusive), recorded in
/// `notes.md`.
#[must_use]
pub fn in_range(emitter: [i32; 3], target: [i32; 3]) -> bool {
    let dist_sq = (0..3).map(|axis| {
        let delta = i64::from(target[axis]) - i64::from(emitter[axis]);
        delta * delta
    });
    dist_sq.sum::<i64>() <= i64::from(RANGE) * i64::from(RANGE)
}

/// Whether a slow tick / heat sample is due at game tick `now`
/// (`gameTime % TICK_INTERVAL == 0`).
#[must_use]
pub fn heat_due(now: u64) -> bool {
    now.is_multiple_of(TICK_INTERVAL)
}

/// Whether a consumer whose hot-until is `hot_until` reads heated at game
/// tick `now` (`getIsHotUntil() > gameTime`).
#[must_use]
pub fn is_hot(hot_until: i64, now: i64) -> bool {
    hot_until > now
}

/// One push decision (`CaloricFluxEmitterBlockEntity.tickServer`): when the
/// emitter is enabled, holds at least [`FLUX_PER_HEAT`] flux, the consumer
/// is ready to receive and is not already hot past the next slow tick, the
/// push spends the flux and sets the consumer hot until `now +
/// HEAT_TARGET_TICKS`. Returns `(flux left, hot until)`.
#[must_use]
pub fn push(now: i64, enabled: bool, flux: u32, ready: bool, hot_until: i64) -> Option<(u32, i64)> {
    if !enabled || !ready || flux < FLUX_PER_HEAT {
        return None;
    }
    if hot_until > now.saturating_add(i64::try_from(TICK_INTERVAL).unwrap_or(i64::MAX)) {
        return None;
    }
    Some((flux - FLUX_PER_HEAT, now.saturating_add(HEAT_TARGET_TICKS)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fed emitter 8 blocks from (not under) its oven heats it.
    #[test]
    fn fed_at_eight_blocks_heats() {
        assert!(in_range([202, 102, 1], [202, 102, 9]));
        assert!(in_range([0, 0, 0], [0, 8, 0]));
        assert!(in_range([0, 0, 0], [4, 4, 4]));
        assert_eq!(
            push(1_000, true, 800, true, 0),
            Some((700, 1_000 + HEAT_TARGET_TICKS))
        );
    }

    /// Past the maximum range the target is never heated.
    #[test]
    fn nine_blocks_is_out_of_range() {
        assert!(!in_range([0, 0, 0], [9, 0, 0]));
        assert!(!in_range([0, 0, 0], [8, 1, 0]), "65 > 64");
        assert!(!in_range([0, 0, 0], [5, 5, 4]), "66 > 64");
    }

    /// Below one push's price the store never spends.
    #[test]
    fn unfed_emitter_never_pushes() {
        assert_eq!(push(1_000, true, 99, true, 0), None);
        assert_eq!(push(1_000, true, 0, true, 0), None);
        assert_eq!(push(1_000, true, 100, true, 0), Some((0, 1_120)));
    }

    /// An active redstone signal disables the emitter (`ENABLED`).
    #[test]
    fn redstone_off_never_pushes() {
        assert_eq!(push(1_000, false, 1_000, true, 0), None);
    }

    /// A consumer that could not craft last tick (`readyToReceive`) is not
    /// heated, so no flux is spent on it.
    #[test]
    fn not_ready_consumer_is_not_heated() {
        assert_eq!(push(1_000, true, 1_000, false, 0), None);
    }

    /// While the target stays hot past the next slow tick the emitter does
    /// nothing; exactly at that boundary it pushes again (upstream's `>`).
    #[test]
    fn still_hot_consumer_is_not_reheated() {
        assert_eq!(push(1_000, true, 1_000, true, 1_021), None);
        assert_eq!(push(1_000, true, 1_000, true, 1_020), Some((900, 1_120)));
    }

    /// The consumer's heat sample reads `hotUntil > now`, strictly.
    #[test]
    fn hot_until_gates_the_consumer_sample() {
        assert!(is_hot(1_001, 1_000));
        assert!(!is_hot(1_000, 1_000));
        assert!(!is_hot(999, 1_000));
        assert!(!is_hot(0, 1_000));
    }

    /// Slow ticks land every 20 game ticks.
    #[test]
    fn push_lands_every_twenty_ticks() {
        assert!(heat_due(0));
        assert!(heat_due(20));
        assert!(heat_due(1_000));
        assert!(!heat_due(19));
        assert!(!heat_due(21));
    }

    /// The jar's store numbers: capacity 1000, 100 per push, 120 hot ticks.
    #[test]
    fn the_jar_store_numbers() {
        assert_eq!(FLUX_CAPACITY, 1000);
        assert_eq!(FLUX_PER_HEAT, 100);
        assert_eq!(HEAT_TARGET_TICKS, 120);
        assert_eq!(TICK_INTERVAL, 20);
        assert_eq!(RANGE, 8);
    }
}
