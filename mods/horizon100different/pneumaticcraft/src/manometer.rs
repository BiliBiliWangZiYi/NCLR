//! Slice 11: the manometer's pure rules.
//!
//! `runtime.rs` is slice 1's file, `tubes.rs` slice 2's, `wrench.rs` slice 4's,
//! `overpressure.rs` slice 5's, `safety_valve.rs` slice 6's, `gauge.rs` slice 7's,
//! `regulator.rs` slice 8's, `flow.rs` slice 9's and `junction.rs` slice 10's; each slice's
//! pure part is its own small, tested module.
//!
//! Upstream (`PneumaticCraft: Repressurized`, `pnc-repressurized` `1.21` @ `0206d00`,
//! `ManometerItem.onItemUseFirst`, `MachineAirHandler.printManometerMessage` and
//! `PneumaticCraftUtils.roundNumberTo`, read 2026-12-17):
//!
//! * the first line is the measured block's name (a `Nameable` block entity's display name,
//!   else the block's description id), sent as a translatable component;
//! * a block with an air handler adds `pneumaticcraft.gui.tooltip.pressure` -
//!   `"Pressure: %s bar"` - with the handler's pressure rounded to one decimal,
//!   `RoundingMode.HALF_DOWN` (towards zero at an exact half, unlike Rust's own
//!   half-to-even formatting);
//! * a tube adds the focused module's own info lines (`IManoMeasurable`), and a block
//!   entity with heat data adds temperature lines - neither is modelled here;
//! * each successful use costs 30 mL of the item's own air outside creative
//!   (`USAGE_ITEM_MANOMETER`); the air canister and charging-station families are not
//!   ported, so this port's manometer carries no air.

/// `PneumaticCraftUtils.roundNumberTo(value, 1)`: one decimal, halves rounded down
/// (`BigDecimal.setScale(1, RoundingMode.HALF_DOWN)`).
#[must_use]
pub fn round_1(value: f32) -> String {
    // BigDecimal rounds the exact binary value, so scale first and only then decide; the
    // one difference from Rust's `{:.1}` is the tie rule (half down, not half to even).
    let scaled = f64::from(value) * 10.0;
    let rounded = if scaled < 0.0 {
        -(-scaled - 0.5).ceil()
    } else {
        (scaled - 0.5).ceil()
    };
    // Keep a zero positive: -0.0 would format as "-0.0".
    let rounded = if rounded == 0.0 { 0.0 } else { rounded };
    format!("{:.1}", rounded / 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pressure_is_rounded_to_one_decimal_half_down() {
        assert_eq!(round_1(0.0), "0.0");
        assert_eq!(round_1(2.0), "2.0");
        assert_eq!(round_1(1.44), "1.4");
        assert_eq!(round_1(1.46), "1.5");
        // An exact half goes down (towards zero), where `{:.1}` rounds half to even.
        assert_eq!(round_1(1.25), "1.2");
        assert_eq!(round_1(1.75), "1.7");
        // 1.35 is not an exact half in binary: 1.35000002..., so BigDecimal rounds it up.
        assert_eq!(round_1(1.35), "1.4");
        assert_eq!(round_1(19.96), "20.0");
    }

    #[test]
    fn a_negative_pressure_keeps_its_sign_and_rounds_towards_zero() {
        assert_eq!(round_1(-1.25), "-1.2");
        assert_eq!(round_1(-2.0), "-2.0");
        // Never "-0.0": a tiny negative rounds to a plain zero.
        assert_eq!(round_1(-0.04), "0.0");
    }

    #[test]
    fn a_tube_pressure_reads_like_upstreams_tooltip() {
        // "Pressure: %s bar" with 2,000 mL over a basic tube's 1,000 mL, then emptied.
        assert_eq!(round_1(2.0), "2.0");
        assert_eq!(round_1(0.5), "0.5");
        // 50 mL over the 1,000 mL tube: 0.05 bar, just above an exact half in binary.
        assert_eq!(round_1(0.05), "0.1");
    }

    #[test]
    fn every_reading_keeps_one_decimal_within_half_a_tenth() {
        for step in -1000..=1000 {
            let value = step as f32 / 10.0;
            let text = round_1(value);
            let parsed: f32 = text.parse().expect("one decimal parses");
            assert!(
                (parsed - value).abs() <= 0.05 + f32::EPSILON,
                "{value} -> {text}"
            );
            assert_eq!(
                text.split('.').nth(1).map(str::len),
                Some(1),
                "{value} -> {text}"
            );
        }
    }
}
