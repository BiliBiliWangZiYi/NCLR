//! Slice 8: the regulator tube module's pure rules.
//!
//! `runtime.rs` is slice 1's file, `tubes.rs` slice 2's, `wrench.rs` slice 4's,
//! `overpressure.rs` slice 5's, `safety_valve.rs` slice 6's and `gauge.rs` slice 7's; each
//! slice's pure part is its own small, tested module.
//!
//! Upstream (`PneumaticCraft: Repressurized`, `pnc-repressurized` `1.21` @ `0206d00`,
//! `RegulatorModule`, `AbstractRedstoneReceivingModule`, `MachineAirHandler.disperseAir` and
//! `PressureTubeBlockEntity.canConnectPneumatic`, read 2026-12-16):
//!
//! * the regulator is an **inline** module: its threshold is
//!   `(4.9 bar) * (15 - redstone) / 15`, so 4.9 bar with no redstone and 0 bar at 15;
//! * it caps the air the tube disperses through its side at
//!   `(int)((threshold - neighbourPressure) * neighbourVolume)`, never below zero, so the
//!   neighbour stops at the threshold instead of equalising with the tube;
//! * a tube with an inline module connects only along that module's axis, a side carrying a
//!   non-inline module refuses a connection, and a closed side refuses too.

use crate::tubes::{Side, Sides};

/// The regulator's threshold at redstone 0 (`PneumaticValues.DANGER_PRESSURE_TIER_ONE - 0.1`).
pub const MAX_THRESHOLD: f32 = 4.9;

/// The regulator's configured pressure in bar for a received redstone level
/// (`RegulatorModule.getThreshold`, not upgraded): linear from 4.9 bar at 0 to 0 at 15.
#[must_use]
pub fn threshold(redstone_level: i32) -> f32 {
    // RegulatorModule.getThreshold (not upgraded): the 4.9 bar gradient, linear in the
    // received redstone level.
    let level = redstone_level.clamp(0, 15);
    MAX_THRESHOLD * (15 - level) as f32 / 15.0
}

/// The most air the tube may disperse through the regulator's side this tick
/// (`RegulatorModule.getMaxDispersion`): enough to bring the neighbour to the threshold.
#[must_use]
pub fn max_dispersion(threshold: f32, neighbour_pressure: f32, neighbour_volume: i32) -> i32 {
    // RegulatorModule.getMaxDispersion: (int)((threshold - pressure) * volume), floored at 0.
    // Java's cast truncates towards zero, which the Rust cast also does.
    (((threshold - neighbour_pressure) * neighbour_volume as f32) as i32).max(0)
}

/// Whether a tube accepts a connection on `side`
/// (`PressureTubeBlockEntity.canConnectPneumatic`): never through a closed side, never
/// through a side carrying a non-inline module, and with an inline module only along its axis.
#[must_use]
pub fn accepts_connection(closed: Sides, modules: Sides, inline: Option<Side>, side: Side) -> bool {
    // PressureTubeBlockEntity.canConnectPneumatic: no connection through a closed side, none
    // through a side whose module is not inline (the inline module itself passes), and an
    // inline module confines the flow to its own axis.
    !closed.has(side)
        && (!modules.has(side) || inline == Some(side))
        && inline.is_none_or(|module| same_axis(module, side))
}

/// Whether two sides lie on one axis.
fn same_axis(a: Side, b: Side) -> bool {
    matches!(
        (a, b),
        (Side::Down | Side::Up, Side::Down | Side::Up)
            | (Side::North | Side::South, Side::North | Side::South)
            | (Side::West | Side::East, Side::West | Side::East)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_threshold_falls_from_4_9_bar_to_zero_with_redstone() {
        // RegulatorModule.getThreshold: 4.9 * (15 - redstone) / 15.
        assert_eq!(threshold(0), MAX_THRESHOLD);
        assert_eq!(threshold(15), 0.0);
        assert!((threshold(5) - MAX_THRESHOLD * 10.0 / 15.0).abs() < 1e-6);
        assert_eq!(threshold(-3), MAX_THRESHOLD, "a negative level clamps to 0");
        assert_eq!(threshold(99), 0.0, "a level past 15 clamps to 15");
    }

    #[test]
    fn the_dispersion_stops_at_the_threshold() {
        // (int)((threshold - neighbour pressure) * neighbour volume), floored at 0.
        assert_eq!(max_dispersion(4.9, 1.0, 4_000), 15_600);
        assert_eq!(max_dispersion(4.9, 0.0, 1_000), 4_900);
        assert_eq!(max_dispersion(4.9, 4.0, 1_000), 900);
        assert_eq!(max_dispersion(4.9, 4.9, 4_000), 0);
        assert_eq!(max_dispersion(4.9, 5.5, 4_000), 0, "above it nothing moves");
        assert_eq!(
            max_dispersion(4.9, 4.95, 1_000),
            0,
            "a negative cap is zero, not a pull"
        );
    }

    #[test]
    fn an_inline_module_only_lets_its_axis_through() {
        let inline = Some(Side::South);
        assert!(accepts_connection(
            Sides::NONE,
            Sides::NONE,
            None,
            Side::East
        ));
        assert!(accepts_connection(
            Sides::NONE,
            Sides::NONE,
            inline,
            Side::South
        ));
        assert!(accepts_connection(
            Sides::NONE,
            Sides::NONE,
            inline,
            Side::North
        ));
        assert!(!accepts_connection(
            Sides::NONE,
            Sides::NONE,
            inline,
            Side::East
        ));
        assert!(!accepts_connection(
            Sides::NONE,
            Sides::NONE,
            inline,
            Side::Up
        ));
    }

    #[test]
    fn a_module_or_a_closed_side_refuses_its_side() {
        let east = Side::East;
        assert!(
            !accepts_connection(Sides::NONE, Sides::of([east]), None, east),
            "a non-inline module refuses its side"
        );
        assert!(
            accepts_connection(Sides::NONE, Sides::of([east]), Some(east), east),
            "the inline module itself passes"
        );
        assert!(
            !accepts_connection(Sides::of([east]), Sides::NONE, None, east),
            "a closed side refuses"
        );
        assert!(accepts_connection(
            Sides::NONE,
            Sides::NONE,
            None,
            Side::West
        ));
    }
}
