//! Slice 7: the pressure-gauge tube module's pure rules.
//!
//! `runtime.rs` is slice 1's file, `tubes.rs` slice 2's, `wrench.rs` slice 4's,
//! `overpressure.rs` slice 5's and `safety_valve.rs` slice 6's; each slice's pure part is its
//! own small, tested module.
//!
//! Upstream (`PneumaticCraft: Repressurized`, `pnc-repressurized` `1.21` @ `0206d00`,
//! `PressureGaugeModule`, `AbstractRedstoneEmittingModule` and `PressureTubeBlock.getSignal`,
//! read 2026-12-16):
//!
//! * the gauge's default range is 0..7.5 bar (`lowerBound = 0`, `higherBound = 7.5` in its
//!   constructor), so its level is `(int)((pressure - lower) / (higher - lower) * 15)` - the
//!   jar's own tooltip states it as `Redstone = 2.0 x pressure(bar)`;
//! * `setRedstone` clamps that to 0..15 and re-notifies the neighbours only when it changed;
//! * a tube gives a module's level on that module's own side only (`getSignal`: for a
//!   non-inline module, `side.getOpposite() == moduleSide`, which is `face == moduleSide` in
//!   the SDK hook whose `face` is the side touching the reader);
//! * `isSignalSource` is true for every tube, with or without a module.

use crate::tubes::{Side, Sides};

/// The gauge's default lower bound (`PressureGaugeModule`'s constructor).
pub const LOWER_BOUND: f32 = 0.0;
/// The gauge's default upper bound (`PressureGaugeModule`'s constructor): 15 redstone at
/// 7.5 bar, the 2.0 per bar its tooltip prints.
pub const HIGHER_BOUND: f32 = 7.5;

/// The redstone level a gauge emits at `pressure` bar (`PressureGaugeModule.getRedstone`,
/// clamped as `AbstractRedstoneEmittingModule.setRedstone` does).
#[must_use]
pub fn redstone(pressure: f32) -> i32 {
    let level = (pressure - LOWER_BOUND) / (HIGHER_BOUND - LOWER_BOUND) * 15.0;
    // Java's (int) cast truncates towards zero; a NaN pressure reads 0 then clamps.
    (level as i32).clamp(0, 15)
}

/// The signal a tube gives on `face` (the hook's side, the one touching the reader) when
/// `sides` carries gauges and their level is `level`: a module answers only its own side.
#[must_use]
pub fn signal(sides: Sides, face: Side, level: i32) -> i32 {
    if sides.has(face) {
        level.clamp(0, 15)
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_redstone_level_is_two_per_bar() {
        // PressureGaugeModule.getRedstone with the default 0..7.5 range: 15/7.5 = 2 per bar,
        // truncated as Java's (int) cast does.
        assert_eq!(redstone(0.0), 0);
        assert_eq!(redstone(1.0), 2);
        assert_eq!(redstone(2.0), 4);
        assert_eq!(redstone(3.75), 7); // 7.5 before the cast
        assert_eq!(redstone(4.0), 8);
        assert_eq!(redstone(7.5), 15);
    }

    #[test]
    fn the_redstone_level_is_clamped() {
        // setRedstone: Mth.clamp(level, 0, 15); a negative handler is possible upstream.
        assert_eq!(redstone(8.0), 15);
        assert_eq!(redstone(100.0), 15);
        assert_eq!(redstone(-1.0), 0);
    }

    #[test]
    fn only_the_gauge_side_gives_the_signal() {
        let south = Sides::of([Side::South]);
        assert_eq!(signal(south, Side::South, 7), 7);
        assert_eq!(signal(south, Side::North, 7), 0);
        assert_eq!(signal(south, Side::East, 7), 0);
        assert_eq!(signal(Sides::NONE, Side::South, 7), 0);
        // The level is the gauge's, already 0..15; a wild one is clamped here too.
        assert_eq!(signal(south, Side::South, 99), 15);
    }

    #[test]
    fn the_range_is_upstreams_default() {
        // The two numbers the GUI would configure; the tooltip's 2.0 per bar follows.
        assert_eq!(LOWER_BOUND, 0.0);
        assert_eq!(HIGHER_BOUND, 7.5);
        assert_eq!(15.0 / (HIGHER_BOUND - LOWER_BOUND), 2.0);
    }
}
