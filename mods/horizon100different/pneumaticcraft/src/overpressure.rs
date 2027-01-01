//! Slice 5: the overpressure explosion's pure rule.
//!
//! Upstream (PneumaticCraft: Repressurized, `pnc-repressurized` `1.21` @ `0206d00`, read in
//! `MachineAirHandler.doOverpressureChecks`; the clone was deleted after the findings were
//! recorded): every air handler checks its pressure whenever it gained air since the
//! previous handler tick, and above its tier's danger pressure a draw from the level's
//! random decides between an explosion and a creak:
//!
//! ```text
//! if air > prevAir && pressure > danger:
//!     range = critical - danger
//!     delta = pressure - danger
//!     rnd   = random.nextFloat() * range
//!     if rnd < delta / 125 or pressure > critical: explode
//!     elif rnd < delta / 25:                       creak
//! ```
//!
//! The draw is passed in (`draw`, vanilla's `nextFloat`, 0..1) so the rule is testable; the
//! glue draws it from the level's own random only when the check runs, as upstream does.

/// The danger pressure of `PressureTier.TIER_TWO` (the machines' tier): at or below it
/// nothing happens; above it the draw may explode or creak.
pub const DANGER_PRESSURE: f32 = 20.0;

/// What a handler's overpressure check does this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overpressure {
    /// No explosion, no creak.
    Nothing,
    /// Upstream plays `ModSounds.CREAK`; this port has no sound path for a block tick.
    Creak,
    /// The handler explodes and its block is destroyed.
    Explode,
}

/// `MachineAirHandler.doOverpressureChecks`, without the world: whether the handler gained
/// air since its previous handler tick, how far above its tier's danger pressure it is, and
/// the level's draw decide the outcome.
#[must_use]
pub fn check(
    pressure: f32,
    danger: f32,
    critical: f32,
    air_increased: bool,
    draw: f32,
) -> Overpressure {
    if !air_increased || pressure <= danger {
        return Overpressure::Nothing;
    }
    let range = critical - danger;
    let delta = pressure - danger;
    let roll = draw * range;
    if roll < delta / 125.0 || pressure > critical {
        Overpressure::Explode
    } else if roll < delta / 25.0 {
        Overpressure::Creak
    } else {
        Overpressure::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn air_must_have_increased_since_the_last_handler_tick() {
        // Same pressure, no gain: nothing, whatever the draw.
        assert_eq!(check(6.0, 5.0, 7.0, false, 0.0), Overpressure::Nothing);
        assert_eq!(check(24.0, 20.0, 25.0, false, 0.0), Overpressure::Nothing);
        // With a gain the draw runs (0.0 is always below both thresholds above danger).
        assert_eq!(check(6.0, 5.0, 7.0, true, 0.0), Overpressure::Explode);
    }

    #[test]
    fn nothing_happens_at_or_below_the_danger_pressure() {
        assert_eq!(check(5.0, 5.0, 7.0, true, 0.0), Overpressure::Nothing);
        assert_eq!(check(4.9, 5.0, 7.0, true, 0.0), Overpressure::Nothing);
        assert_eq!(check(20.0, 20.0, 25.0, true, 0.0), Overpressure::Nothing);
    }

    #[test]
    fn past_the_critical_pressure_it_explodes_whatever_the_draw() {
        assert_eq!(check(7.1, 5.0, 7.0, true, 0.999), Overpressure::Explode);
        assert_eq!(check(26.0, 20.0, 25.0, true, 0.999), Overpressure::Explode);
    }

    #[test]
    fn between_danger_and_critical_the_draw_decides() {
        // TIER_ONE at 6 bar: range 2, delta 1. Explode below rnd 0.008 (draw < 0.004),
        // creak below rnd 0.04 (draw < 0.02), nothing above.
        assert_eq!(check(6.0, 5.0, 7.0, true, 0.0), Overpressure::Explode);
        assert_eq!(check(6.0, 5.0, 7.0, true, 0.003), Overpressure::Explode);
        assert_eq!(check(6.0, 5.0, 7.0, true, 0.01), Overpressure::Creak);
        assert_eq!(check(6.0, 5.0, 7.0, true, 0.5), Overpressure::Nothing);
    }

    #[test]
    fn at_exactly_critical_only_a_rare_draw_explodes() {
        // `pressure > critical` is strict: at 7.0 the draw rules, delta == range, so an
        // explosion needs draw < 1/125 = 0.008.
        assert_eq!(check(7.0, 5.0, 7.0, true, 0.007), Overpressure::Explode);
        assert_eq!(check(7.0, 5.0, 7.0, true, 0.5), Overpressure::Nothing);
    }

    #[test]
    fn the_machines_are_tier_two() {
        assert_eq!(DANGER_PRESSURE, 20.0);
        assert_eq!(crate::runtime::CRITICAL_PRESSURE, 25.0);
    }
}
