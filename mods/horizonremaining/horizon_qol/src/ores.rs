//! Shared pure ore classification, family normalization, pickaxe fallback, and worldgen
//! host-rock helpers.
//!
//! Kept free of host calls so it can be unit tested directly with `cargo test`.

/// NeoForge / Fabric convention tag shared by vanilla and modded ores.
pub const TAG_C_ORES: &str = "c:ores";

/// Legacy Forge convention tag for ores.
pub const TAG_FORGE_ORES: &str = "forge:ores";

/// Mod-specific opt-in block tag for additional vein-mineable / sculptable ores.
pub const TAG_CUSTOM_ORES: &str = "horizon_qol:vein_mineable_ores";

/// Mod-specific opt-out block tag excluding blocks from ore vein mechanics.
pub const TAG_ORE_BLACKLIST: &str = "horizon_qol:vein_mining_blacklist";

/// Vanilla per-ore block tags covering standard Overworld ores.
pub const VANILLA_ORE_TAGS: &[&str] = &[
    "minecraft:coal_ores",
    "minecraft:iron_ores",
    "minecraft:copper_ores",
    "minecraft:gold_ores",
    "minecraft:redstone_ores",
    "minecraft:emerald_ores",
    "minecraft:lapis_ores",
    "minecraft:diamond_ores",
];

/// Vanilla replaceable stone host-rock tag for Overworld ores.
pub const TAG_STONE_REPLACEABLES: &str = "minecraft:stone_ore_replaceables";

/// Vanilla replaceable deepslate host-rock tag for deep Overworld ores.
pub const TAG_DEEPSLATE_REPLACEABLES: &str = "minecraft:deepslate_ore_replaceables";

/// Vanilla Nether base stone host-rock tag.
pub const TAG_NETHER_REPLACEABLES: &str = "minecraft:base_stone_nether";

/// Convention tag for End stone host rock.
pub const TAG_END_STONES: &str = "c:end_stones";

/// Host-rock category used to keep veins inside compatible geological strata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostKind {
    Stone,
    Deepslate,
    Nether,
    End,
}

/// Host-rock prefixes stripped when deriving an ore family from a block ID.
///
/// Ordered longest-first so compound prefixes like `red_sandstone_` match before `sandstone_`.
const HOST_ROCK_PREFIXES: &[&str] = &[
    "red_sandstone_",
    "blackstone_",
    "sandstone_",
    "deepslate_",
    "andesite_",
    "calcite_",
    "diorite_",
    "granite_",
    "basalt_",
    "nether_",
    "tuff_",
    "end_",
];

/// Returns `true` if `block_id` matches an ore naming fallback (`*_ore` or `minecraft:ancient_debris`).
pub fn is_ore_id_fallback(block_id: &str) -> bool {
    if block_id == "minecraft:ancient_debris" {
        return true;
    }
    let path = block_id.split_once(':').map_or(block_id, |(_, p)| p);
    path.ends_with("_ore")
}

/// Normalizes a block ID into its ore family key by stripping common host-rock prefixes.
///
/// Examples:
/// - `minecraft:deepslate_iron_ore` -> `minecraft:iron_ore`
/// - `minecraft:nether_gold_ore` -> `minecraft:gold_ore`
/// - `othermod:deepslate_tin_ore` -> `othermod:tin_ore`
/// - `minecraft:ancient_debris` -> `minecraft:ancient_debris`
pub fn ore_family_from_block_id(block_id: &str) -> String {
    let (namespace, path) = block_id.split_once(':').unwrap_or(("minecraft", block_id));
    if namespace == "minecraft" {
        match path {
            "nether_gold_ore" | "deepslate_gold_ore" | "gold_ore" => {
                return "minecraft:gold_ore".to_owned();
            }
            "ancient_debris" => return "minecraft:ancient_debris".to_owned(),
            _ => {}
        }
    }
    let normalized = HOST_ROCK_PREFIXES
        .iter()
        .find_map(|prefix| path.strip_prefix(prefix))
        .unwrap_or(path);
    format!("{namespace}:{normalized}")
}

/// Extracts a canonical ore family key from a block's tag names (e.g. `c:ores/iron`).
///
/// Normalizes `forge:ores/<material>` to `c:ores/<material>` so mixed mod tag conventions
/// group together seamlessly.
pub fn ore_family_from_tags(tag_names: &[String]) -> Option<String> {
    tag_names.iter().find_map(|tag| {
        if let Some(material) = tag.strip_prefix("c:ores/")
            && !material.is_empty()
        {
            return Some(format!("c:ores/{material}"));
        }
        if let Some(material) = tag.strip_prefix("forge:ores/")
            && !material.is_empty()
        {
            return Some(format!("c:ores/{material}"));
        }
        None
    })
}

/// Classifies common vanilla host-rock blocks for worldgen replacement safety.
pub fn host_rock_kind_from_block_id(block_id: &str) -> Option<HostKind> {
    match block_id {
        "minecraft:stone" | "minecraft:granite" | "minecraft:diorite" | "minecraft:andesite" => {
            Some(HostKind::Stone)
        }
        "minecraft:deepslate" | "minecraft:tuff" => Some(HostKind::Deepslate),
        "minecraft:netherrack" | "minecraft:basalt" | "minecraft:blackstone" => {
            Some(HostKind::Nether)
        }
        "minecraft:end_stone" => Some(HostKind::End),
        _ => None,
    }
}

/// Returns `true` for raw metal blocks that mark vanilla `OreVeinifier` mega-veins.
pub fn is_vanilla_mega_vein_indicator(block_id: &str) -> bool {
    matches!(
        block_id,
        "minecraft:raw_iron_block" | "minecraft:raw_copper_block"
    )
}

/// Returns `true` for ores that must remain completely unexposed to air (Ancient Debris).
pub fn is_always_buried_ore(block_id: &str) -> bool {
    block_id == "minecraft:ancient_debris"
}

/// Infers `(stone_variant_id, deepslate_variant_id)` for standard `<ns>:<name>_ore` pairs.
pub fn infer_variant_pair_ids(block_id: &str) -> (Option<String>, Option<String>) {
    let (namespace, path) = block_id.split_once(':').unwrap_or(("minecraft", block_id));
    if !path.ends_with("_ore") {
        return (None, None);
    }
    if let Some(rest) = path.strip_prefix("deepslate_") {
        return (
            Some(format!("{namespace}:{rest}")),
            Some(block_id.to_owned()),
        );
    }
    if path.starts_with("nether_") || path.starts_with("end_") {
        return (None, None);
    }
    (
        Some(block_id.to_owned()),
        Some(format!("{namespace}:deepslate_{path}")),
    )
}

/// Returns `true` if a vein anchored in `origin_host` may replace `target_host`.
///
/// Overworld `Stone` and `Deepslate` are interchangeable so veins crossing Y=0 swap variants
/// cleanly; `Nether` and `End` veins stay strictly within their own strata.
pub fn host_compatible(origin_host: HostKind, target_host: HostKind) -> bool {
    match (origin_host, target_host) {
        (HostKind::Stone | HostKind::Deepslate, HostKind::Stone | HostKind::Deepslate) => true,
        (a, b) => a == b,
    }
}

/// Fallback check returning `true` if `item_id` appears to be a pickaxe.
///
/// Used only when the host tag service is unavailable; primary checks use `#minecraft:pickaxes`.
pub fn is_pickaxe_item_id(item_id: &str) -> bool {
    matches!(
        item_id,
        "minecraft:wooden_pickaxe"
            | "minecraft:stone_pickaxe"
            | "minecraft:copper_pickaxe"
            | "minecraft:iron_pickaxe"
            | "minecraft:golden_pickaxe"
            | "minecraft:diamond_pickaxe"
            | "minecraft:netherite_pickaxe"
    ) || item_id.ends_with("_pickaxe")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_ore_id_fallbacks_and_excludes_non_ores() {
        assert!(is_ore_id_fallback("minecraft:iron_ore"));
        assert!(is_ore_id_fallback("minecraft:deepslate_diamond_ore"));
        assert!(is_ore_id_fallback("minecraft:nether_quartz_ore"));
        assert!(is_ore_id_fallback("minecraft:ancient_debris"));
        assert!(is_ore_id_fallback("othermod:tin_ore"));

        assert!(!is_ore_id_fallback("minecraft:stone"));
        assert!(!is_ore_id_fallback("minecraft:deepslate"));
        assert!(!is_ore_id_fallback("minecraft:iron_block"));
        assert!(!is_ore_id_fallback("minecraft:raw_iron_block"));
        assert!(!is_ore_id_fallback("minecraft:oak_log"));
        assert!(!is_ore_id_fallback("minecraft:spore_blossom"));
    }

    #[test]
    fn normalizes_ore_families_from_block_ids() {
        assert_eq!(
            ore_family_from_block_id("minecraft:iron_ore"),
            "minecraft:iron_ore"
        );
        assert_eq!(
            ore_family_from_block_id("minecraft:deepslate_iron_ore"),
            "minecraft:iron_ore"
        );
        assert_eq!(
            ore_family_from_block_id("minecraft:gold_ore"),
            "minecraft:gold_ore"
        );
        assert_eq!(
            ore_family_from_block_id("minecraft:deepslate_gold_ore"),
            "minecraft:gold_ore"
        );
        assert_eq!(
            ore_family_from_block_id("minecraft:nether_gold_ore"),
            "minecraft:gold_ore"
        );
        assert_eq!(
            ore_family_from_block_id("minecraft:ancient_debris"),
            "minecraft:ancient_debris"
        );
        assert_eq!(
            ore_family_from_block_id("othermod:deepslate_tin_ore"),
            "othermod:tin_ore"
        );
        assert_eq!(
            ore_family_from_block_id("othermod:red_sandstone_cobalt_ore"),
            "othermod:cobalt_ore"
        );
        assert_eq!(
            ore_family_from_block_id("othermod:end_mithril_ore"),
            "othermod:mithril_ore"
        );
    }

    #[test]
    fn prefers_and_unifies_convention_ore_family_tags() {
        let c_tags = vec!["c:ores".to_owned(), "c:ores/zinc".to_owned()];
        assert_eq!(
            ore_family_from_tags(&c_tags),
            Some("c:ores/zinc".to_owned())
        );

        let forge_tags = vec!["forge:ores".to_owned(), "forge:ores/zinc".to_owned()];
        assert_eq!(
            ore_family_from_tags(&forge_tags),
            Some("c:ores/zinc".to_owned())
        );

        let unrelated = vec!["minecraft:mineable/pickaxe".to_owned(), "c:ores".to_owned()];
        assert_eq!(ore_family_from_tags(&unrelated), None);
    }

    #[test]
    fn classifies_host_rocks_and_special_indicators() {
        assert_eq!(
            host_rock_kind_from_block_id("minecraft:stone"),
            Some(HostKind::Stone)
        );
        assert_eq!(
            host_rock_kind_from_block_id("minecraft:deepslate"),
            Some(HostKind::Deepslate)
        );
        assert_eq!(
            host_rock_kind_from_block_id("minecraft:netherrack"),
            Some(HostKind::Nether)
        );
        assert_eq!(
            host_rock_kind_from_block_id("minecraft:end_stone"),
            Some(HostKind::End)
        );
        assert_eq!(host_rock_kind_from_block_id("minecraft:oak_planks"), None);
        assert_eq!(host_rock_kind_from_block_id("minecraft:bedrock"), None);

        assert!(is_vanilla_mega_vein_indicator("minecraft:raw_iron_block"));
        assert!(is_vanilla_mega_vein_indicator("minecraft:raw_copper_block"));
        assert!(!is_vanilla_mega_vein_indicator("minecraft:iron_ore"));

        assert!(is_always_buried_ore("minecraft:ancient_debris"));
        assert!(!is_always_buried_ore("minecraft:diamond_ore"));
    }

    #[test]
    fn infers_stone_and_deepslate_variant_pairs() {
        assert_eq!(
            infer_variant_pair_ids("minecraft:iron_ore"),
            (
                Some("minecraft:iron_ore".to_owned()),
                Some("minecraft:deepslate_iron_ore".to_owned())
            )
        );
        assert_eq!(
            infer_variant_pair_ids("othermod:deepslate_cobalt_ore"),
            (
                Some("othermod:cobalt_ore".to_owned()),
                Some("othermod:deepslate_cobalt_ore".to_owned())
            )
        );
        assert_eq!(
            infer_variant_pair_ids("minecraft:nether_gold_ore"),
            (None, None)
        );
        assert_eq!(
            infer_variant_pair_ids("othermod:end_mithril_ore"),
            (None, None)
        );
        assert_eq!(
            infer_variant_pair_ids("minecraft:ancient_debris"),
            (None, None)
        );
    }

    #[test]
    fn checks_host_rock_compatibility() {
        assert!(host_compatible(HostKind::Stone, HostKind::Deepslate));
        assert!(host_compatible(HostKind::Deepslate, HostKind::Stone));
        assert!(host_compatible(HostKind::Nether, HostKind::Nether));
        assert!(host_compatible(HostKind::End, HostKind::End));
        assert!(!host_compatible(HostKind::Stone, HostKind::Nether));
        assert!(!host_compatible(HostKind::Nether, HostKind::End));
    }

    #[test]
    fn identifies_pickaxe_ids() {
        assert!(is_pickaxe_item_id("minecraft:wooden_pickaxe"));
        assert!(is_pickaxe_item_id("minecraft:copper_pickaxe"));
        assert!(is_pickaxe_item_id("minecraft:netherite_pickaxe"));
        assert!(is_pickaxe_item_id("othermod:cobalt_pickaxe"));
        assert!(!is_pickaxe_item_id("minecraft:diamond_axe"));
        assert!(!is_pickaxe_item_id("minecraft:iron_shovel"));
        assert!(!is_pickaxe_item_id("minecraft:stick"));
    }
}
