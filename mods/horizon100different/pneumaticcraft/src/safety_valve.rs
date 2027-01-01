//! Slice 6: the safety-valve tube module's pure rules.
//!
//! `runtime.rs` is slice 1's file, `tubes.rs` slice 2's, `wrench.rs` slice 4's and
//! `overpressure.rs` slice 5's; each slice's pure part is its own small, tested module.
//!
//! Upstream (`PneumaticCraft: Repressurized`, `pnc-repressurized` `1.21` @ `0206d00`,
//! `MachineAirHandler.tick` and `SafetyValveModule`, read 2026-12-16):
//!
//! * a safety valve installed on a tube side replaces the overpressure check with its own
//!   branch: the handler never explodes from overpressure while the module sits there;
//! * the module's threshold is **19.9 bar on the advanced tube** (danger 20) and **4.92 bar on
//!   every other tube** - deliberately under the danger pressures 5 and 10, so it vents before
//!   the explosion band;
//! * the vent has hysteresis: it starts when `pressure > threshold`, and stops only once
//!   `pressure + 0.2 <= threshold`, so a vented tube does not chatter around the threshold;
//! * the pressure is also capped at the tube's critical pressure, because air can be added
//!   faster than it vents: `air = min(air, critical * volume)`.
//!
//! The vented amount itself is the handler's ordinary leak
//! (`(int)(pressure * 40) + 20`, [`crate::runtime::leak`]), released from the module's side.

/// The advanced pressure tube's danger pressure (`PressureTier.TIER_TWO`): the one tube whose
/// safety valve uses the high threshold.
pub const ADVANCED_TUBE_DANGER: f32 = 20.0;

/// The safety valve's vent threshold on a tube with this danger pressure
/// (`SafetyValveModule.getThreshold`): 19.9 bar on the advanced tube, 4.92 bar otherwise.
///
/// 4.92 rather than 4.9 upstream's own comment explains: a regulator feeding the tube from a
/// high-pressure line leaves it at 4.9 bar, which would make the valve leak needlessly.
#[must_use]
pub fn threshold(danger: f32) -> f32 {
    if danger == ADVANCED_TUBE_DANGER {
        19.9
    } else {
        4.92
    }
}

/// The vent's hysteresis, from `MachineAirHandler.tick`: while venting, keep until the
/// pressure has fallen 0.2 bar under the threshold; otherwise start only above it.
#[must_use]
pub fn venting(pressure: f32, threshold: f32, was_venting: bool) -> bool {
    if was_venting {
        pressure + 0.2 > threshold
    } else {
        pressure > threshold
    }
}

/// The critical-pressure cap in the same branch: at or past `critical`, the air is set to
/// exactly `critical * volume`; below it nothing changes.
#[must_use]
pub fn capped_air(air: i32, volume: i32, critical: f32) -> i32 {
    if crate::runtime::pressure(air, volume) >= critical {
        (critical * volume as f32) as i32
    } else {
        air
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_advanced_tube_gets_its_own_threshold() {
        // SafetyValveModule.getThreshold: 19.9 only when the tube's danger is the advanced
        // tube's 20 bar; the basic (5) and reinforced (10) tubes both get 4.92.
        assert_eq!(threshold(ADVANCED_TUBE_DANGER), 19.9);
        assert_eq!(threshold(5.0), 4.92);
        assert_eq!(threshold(10.0), 4.92);
    }

    #[test]
    fn venting_starts_only_above_the_threshold() {
        assert!(!venting(4.9, 4.92, false));
        assert!(!venting(4.92, 4.92, false));
        assert!(venting(4.93, 4.92, false));
        assert!(venting(7.0, 4.92, false));
    }

    #[test]
    fn venting_keeps_until_the_pressure_is_point_two_under() {
        // Already venting: it holds while pressure + 0.2 > threshold, i.e. pressure > 4.72.
        assert!(venting(4.8, 4.92, true));
        assert!(venting(4.73, 4.92, true));
        // p + 0.2 == threshold is no longer above: the vent stops.
        assert!(!venting(4.72, 4.92, true));
        assert!(!venting(4.0, 4.92, true));
        // The hysteresis is one-sided: a stopped valve does not restart at 4.8.
        assert!(!venting(4.8, 4.92, false));
    }

    #[test]
    fn the_cap_holds_at_the_critical_pressure() {
        // Basic tube: critical 7 bar over 1,000 mL.
        assert_eq!(capped_air(6700, 1000, 7.0), 6700);
        assert_eq!(capped_air(7000, 1000, 7.0), 7000);
        assert_eq!(capped_air(9000, 1000, 7.0), 7000);
        // Advanced tube: critical 25 bar over 4,000 mL.
        assert_eq!(capped_air(104_000, 4000, 25.0), 100_000);
        // A negative handler (upstream vents it back towards zero) is left alone.
        assert_eq!(capped_air(-500, 1000, 7.0), -500);
    }
}
