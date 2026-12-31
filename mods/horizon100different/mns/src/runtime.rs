//! Pure rules for the mns carry: which jar types the pin's data routes express,
//! the one processor they do not, and the spacing the carry writes. No `mod_api`
//! type lives here, so `cargo test` proves the classification without the game.
//!
//! The measurements these constants and routes encode are the jar inventory's
//! (`tools/inventory.py`, evidence `inventory.json`): 52 structure definitions,
//! all of type `moogs_structures:moogs_structures_generic_nether_jigsaw_structure`;
//! 42 structure sets, all `moogs_structures:advanced_random_spread`; 307 pool
//! elements, all `moogs_structures:versioned_single_pool_element`; 12 processor
//! lists with 6 processor types; 476 templates; 34 loot tables.

/// Structure definitions in the jar.
pub const STRUCTURES: usize = 52;
/// Structure sets in the jar.
pub const STRUCTURE_SETS: usize = 42;
/// Template pools in the jar.
pub const TEMPLATE_POOLS: usize = 168;
/// Processor lists in the jar.
pub const PROCESSOR_LISTS: usize = 12;
/// Structure templates (`.nbt`) in the jar.
pub const TEMPLATES: usize = 476;
/// Loot tables in the jar.
pub const LOOT_TABLES: usize = 34;

/// The structure type every jar definition names: the required library's
/// generic Nether jigsaw (`worldgen.rs` at the pin maps it to vanilla's).
pub const LIBRARY_NETHER_JIGSAW: &str =
    "moogs_structures:moogs_structures_generic_nether_jigsaw_structure";
/// The library's overworld generic jigsaw, mapped the same way by the carry.
pub const LIBRARY_JIGSAW: &str = "moogs_structures:moogs_structures_generic_jigsaw_structure";
/// The one processor type with no game-side form at this pin: its single use
/// (in `pillars_armored`) is dropped by the carry and recorded blocked.
pub const BLOCKED_PROCESSOR: &str = "moogs_structures:equip_armor_stand_processor";

/// How a jar structure definition can be carried at the pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StructureRoute {
    /// The carry's route: `minecraft:jigsaw` plus the `horizon:` start and
    /// piece-limited keys the library type's rules map to.
    JigsawCarry,
    /// No pin surface expresses this definition; it is not carried.
    Blocked,
}

/// Routes a jar structure `type` to its carry route.
#[must_use]
pub fn structure_route(ty: &str) -> StructureRoute {
    match ty {
        LIBRARY_NETHER_JIGSAW | LIBRARY_JIGSAW | "minecraft:jigsaw" => StructureRoute::JigsawCarry,
        _ => StructureRoute::Blocked,
    }
}

/// Whether the pin's carry rewrites this processor type into a form the game
/// reads (`horizon:spawner_mobs`, `horizon:pillar`, rule+`horizon:edit`, or the
/// vanilla-loot-swap no-op it becomes while its preset is off by default).
#[must_use]
pub fn processor_carried(ty: &str) -> bool {
    matches!(
        ty,
        "moogs_structures:spawner_randomizing_processor"
            | "moogs_structures:pillar_processor"
            | "moogs_structures:vanilla_loot_swap_processor"
            | "moogs_structures:trial_spawner_randomizing_processor"
            | "moogs_structures:vault_randomizing_processor"
            | "minecraft:rule"
    )
}

/// The spacing or separation the carry writes for a jar value: Moog's
/// `AdvancedRandomSpread` constructor spreads the library's structures 1.65
/// times as far apart as its files say, rounded half up by the carry.
#[must_use]
pub fn scaled_spacing(value: i64) -> i64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "spacing values are small chunk counts; the carry computes in f64 too"
    )]
    let scaled = value as f64 * 1.65;
    // f64::round is half away from zero, matching the carry's half-up for the
    // non-negative values a structure set carries.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the scaled value is a chunk spacing, far inside i64 range"
    )]
    {
        scaled.round() as i64
    }
}

/// The `/mns status` readout lines.
#[must_use]
pub fn status_lines() -> Vec<String> {
    vec![
        format!(
            "mns: {STRUCTURES} structures on the minecraft:jigsaw carry route, \
             {STRUCTURE_SETS} sets, {TEMPLATE_POOLS} pools, {PROCESSOR_LISTS} processor lists, \
             {TEMPLATES} templates, {LOOT_TABLES} loot tables"
        ),
        format!("blocked: {BLOCKED_PROCESSOR} (1 use, no game-side form at this pin)"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_jar_structure_type_takes_the_jigsaw_carry_route() {
        assert_eq!(
            structure_route(LIBRARY_NETHER_JIGSAW),
            StructureRoute::JigsawCarry
        );
        assert_eq!(structure_route(LIBRARY_JIGSAW), StructureRoute::JigsawCarry);
        assert_eq!(
            structure_route("minecraft:jigsaw"),
            StructureRoute::JigsawCarry
        );
    }

    #[test]
    fn an_unknown_structure_type_is_blocked_not_guessed() {
        assert_eq!(
            structure_route("mns:some_invented_type"),
            StructureRoute::Blocked
        );
        assert_eq!(structure_route(""), StructureRoute::Blocked);
    }

    #[test]
    fn the_five_library_processors_the_carry_maps_are_carried() {
        for ty in [
            "moogs_structures:spawner_randomizing_processor",
            "moogs_structures:pillar_processor",
            "moogs_structures:vanilla_loot_swap_processor",
            "moogs_structures:trial_spawner_randomizing_processor",
            "moogs_structures:vault_randomizing_processor",
            "minecraft:rule",
        ] {
            assert!(processor_carried(ty), "{ty} should be carried");
        }
    }

    #[test]
    fn the_armor_stand_processor_is_the_one_blocked_type() {
        assert!(!processor_carried(BLOCKED_PROCESSOR));
        assert!(!processor_carried("moogs_structures:made_up_processor"));
    }

    #[test]
    fn spacing_scales_by_165_half_up_like_the_carry() {
        // mega_fortress: 116 -> 191, 76 -> 125 (the carried set's own values).
        assert_eq!(scaled_spacing(116), 191);
        assert_eq!(scaled_spacing(76), 125);
        // shrine: 24 -> 40, 17 -> 28.
        assert_eq!(scaled_spacing(24), 40);
        assert_eq!(scaled_spacing(17), 28);
        // bridge_1: 90 -> 149 (148.5 rounds half up, not to even).
        assert_eq!(scaled_spacing(90), 149);
    }

    #[test]
    fn the_status_readout_names_the_counts_and_the_blocked_processor() {
        let text = status_lines().join("\n");
        assert!(text.contains("52 structures"), "{text}");
        assert!(text.contains("42 sets"), "{text}");
        assert!(text.contains("168 pools"), "{text}");
        assert!(text.contains("476 templates"), "{text}");
        assert!(text.contains("34 loot"), "{text}");
        assert!(text.contains(BLOCKED_PROCESSOR), "{text}");
    }
}
