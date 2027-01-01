//! Sal ammoniac ores (0.2.15): the pure rules behind the two ore blocks —
//! the jar's `DropExperienceBlock` experience range (2–5 XP, upstream
//! `BlockRegistry`) and which stack the loot table's alternatives entry
//! yields (the ore block itself under silk touch, otherwise the crystal,
//! fortune scaling the crystal count in the engine's `apply_bonus`).

/// The stone ore block id (jar `BlockRegistry.SAL_AMMONIAC_ORE`).
pub const ORE: &str = "theurgy:sal_ammoniac_ore";
/// The deepslate ore block id (jar `BlockRegistry.DEEPSLATE_SAL_AMMONIAC_ORE`).
pub const DEEPSLATE_ORE: &str = "theurgy:deepslate_sal_ammoniac_ore";
/// The crystal the ores drop without silk touch (jar loot tables).
pub const CRYSTAL: &str = "theurgy:sal_ammoniac_crystal";

/// The jar's experience range for both ores: `DropExperienceBlock` 2–5 XP.
pub const XP_MIN: i32 = 2;
/// See [`XP_MIN`].
pub const XP_MAX: i32 = 5;

/// What breaking an ore yields, mirroring the jar loot tables' alternatives
/// entry: silk touch takes the ore block, anything else the crystal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OreDrop {
    /// Silk touch: the ore block itself.
    OreBlock,
    /// No silk touch: one sal ammoniac crystal (fortune may multiply it).
    Crystal,
}

/// The jar loot tables' first matching alternative: silk touch drops the
/// ore, every other tool the crystal.
pub fn drop_for(silk_touch: bool) -> OreDrop {
    if silk_touch {
        OreDrop::OreBlock
    } else {
        OreDrop::Crystal
    }
}

/// The experience a break at `(x, y, z)` drops: a uniform draw in the
/// jar's 2–5 range, derived deterministically from the position (the pin
/// hands a block Part no level random; the range, not the sequence, is
/// upstream's contract).
pub fn experience_at(x: i32, y: i32, z: i32) -> i32 {
    // A splitmix-style mix of the position, folded to the range width.
    let mut h = (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (z as i64 as u64).wrapping_mul(0xA24B_AED5_19E3_78D9);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    XP_MIN + (h % (XP_MAX - XP_MIN + 1) as u64) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ores_and_the_crystal_are_the_jars_ids() {
        assert_eq!(ORE, "theurgy:sal_ammoniac_ore");
        assert_eq!(DEEPSLATE_ORE, "theurgy:deepslate_sal_ammoniac_ore");
        assert_eq!(CRYSTAL, "theurgy:sal_ammoniac_crystal");
    }

    #[test]
    fn silk_touch_drops_the_ore_everything_else_the_crystal() {
        assert_eq!(
            drop_for(true),
            OreDrop::OreBlock,
            "silk touch, jar alternatives[0]"
        );
        assert_eq!(
            drop_for(false),
            OreDrop::Crystal,
            "plain pickaxe, jar alternatives[1]"
        );
    }

    #[test]
    fn experience_stays_in_the_jars_two_to_five_range() {
        for x in -64..64 {
            for y in (-64..200).step_by(37) {
                for z in -64..64 {
                    let xp = experience_at(x, y, z);
                    assert!(
                        (XP_MIN..=XP_MAX).contains(&xp),
                        "experience_at({x},{y},{z}) = {xp}, outside 2..=5"
                    );
                }
            }
        }
    }

    #[test]
    fn experience_is_deterministic_and_spans_the_range() {
        assert_eq!(experience_at(12, 40, -9), experience_at(12, 40, -9));
        let seen: std::collections::BTreeSet<i32> =
            (-128..128).map(|x| experience_at(x, 40, x * 3)).collect();
        assert_eq!(
            seen,
            [XP_MIN, XP_MIN + 1, XP_MIN + 2, XP_MAX]
                .into_iter()
                .collect(),
            "every value in 2..=5 occurs"
        );
    }
}
