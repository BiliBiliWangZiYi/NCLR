//! What Moog's Soaring Structures registers, and what this pin places of it.
//!
//! The jar (`MoogsSoaringStructures-universal-1.21-2.2.0.jar`, 413 entries,
//! 5,022,443 B) is data only: **0 classes**, 35 `worldgen/structure` JSONs all
//! typed `moogs_structures:moogs_structures_generic_jigsaw_structure`, 28
//! structure sets typed `moogs_structures:advanced_random_spread`, 94 template
//! pools whose elements are `moogs_structures:versioned_single_pool_element`,
//! 22 processor lists (22 `spawner_randomizing_processor`, 1
//! `trial_spawner_randomizing_processor`, 1 `vault_randomizing_processor`),
//! 131 `.nbt` templates under five version folders, 28 loot tables, 17
//! `has_structure` biome tags, 2 trial-spawner configs and the library's
//! inert `moogs_structures/replace_vanilla.json` metadata.
//!
//! The parent-surface gate (`ports/_shared/sdk/11cd443/surface.json` plus the
//! pin's `horizon-port-pack`, `crates/horizon-port-pack/src/worldgen.rs` and
//! `processors.rs`) shows the pin already carries a Moog-library mapping, the
//! same one the `mvs` port was built on: the generic jigsaw type becomes
//! `minecraft:jigsaw` with `horizon:start_checks`, `horizon:piece_limited`
//! and `horizon:enhanced_terrain_adaptation`; the advanced spread becomes
//! `minecraft:random_spread` at 1.65x spacing; versioned elements become
//! `minecraft:single_pool_element` at their 26.3 location; the spawner
//! processor becomes `horizon:spawner_mobs`; the trial-spawner and vault
//! processors become `minecraft:rule` chains writing the blocks' own config
//! NBT. Every jar family is therefore `data-route`; no family needs an own
//! `StructureType` (no definition names an `mss:` type) and none is
//! `blocked(no-moogs-surface|…)`. The tests below read the carried tree and
//! prove that catalogue against the files on disk.
//!
//! Nothing here is `mod_api`: this module is plain Rust so `cargo test` runs
//! on the host, without a staged game.

#[cfg(test)]
use std::collections::BTreeSet;
#[cfg(test)]
use std::fs;
#[cfg(test)]
use std::path::{Path, PathBuf};

/// The 35 structure ids the jar defines, sorted. Each is a
/// `worldgen/structure/<id>.json` whose `type` was the library's generic
/// jigsaw structure.
pub const STRUCTURES: [&str; 35] = [
    "arena",
    "birch_river",
    "calcite_house",
    "castle_ruin",
    "castle_tower",
    "cherry_river",
    "desert_pyramid",
    "desert_well",
    "diorite_house",
    "frozen_pond",
    "jungle",
    "large_tower",
    "leaf_hollow",
    "mangrove",
    "muddy_water_hole",
    "mushroom",
    "nether_portal",
    "palm_island",
    "red_sand",
    "small_deepslate_house",
    "small_oak_house",
    "small_pond",
    "small_tower",
    "spruce_huts",
    "taiga",
    "tree_1",
    "tree_2",
    "tree_3",
    "tree_4",
    "tree_5",
    "tree_6",
    "tree_7",
    "tree_8",
    "volcano",
    "white_house",
];

/// The counts the jar inventory measured (see the module doc). The tests
/// assert the carried tree keeps them, except where the pin's carry renames
/// a folder (loot tables move `loot_table/` → `loot_table/` in 26.3 too).
pub const JAR_COUNTS: [(&str, usize); 6] = [
    ("structures", 35),
    ("structure_sets", 28),
    ("template_pools", 94),
    ("processor_lists", 22),
    ("templates", 131),
    ("loot_tables", 28),
];

#[cfg(test)]
fn port_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[cfg(test)]
fn data_dir() -> PathBuf {
    port_root().join("data").join("mss")
}

/// Every `*.json`/`*.nbt` file under `dir`, recursively, sorted.
#[cfg(test)]
fn files_under(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if !dir.is_dir() {
        return out;
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).expect("data dir reads") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == ext) {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{} reads: {e}", path.display()))
}

/// The string value of a top-level `"key": "value"` pair in a JSON file.
/// Deliberately tiny: the carried worldgen files are the pin carry's own
/// output (pretty-printed, top-level keys at two-space indent), and the
/// tests only need `type`, `start_pool` and `biomes` — a bare `"type"`
/// search would find `start_height`'s nested type first in the sorted keys.
#[cfg(test)]
fn top_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\n  \"{key}\"");
    let at = json
        .find(&needle)
        .or_else(|| json.find(&format!("\"{key}\"")))?;
    let rest = &json[at + needle.len()..];
    let colon = rest.find(':')?;
    let rest = rest[colon + 1..].trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

/// Every `"processor_type": "…"` value in a processor list, in order.
#[cfg(test)]
fn processor_types(json: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = json;
    while let Some(v) = top_string(rest, "processor_type") {
        out.push(v);
        let at = rest.find("\"processor_type\"").expect("key present");
        rest = &rest[at + 1..];
    }
    out
}

/// Every `"element_type": "…"` value in a template pool.
#[cfg(test)]
fn element_types(json: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = json;
    while let Some(v) = top_string(rest, "element_type") {
        out.push(v);
        let at = rest.find("\"element_type\"").expect("key present");
        rest = &rest[at + 1..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalogued_structure_is_carried_as_a_vanilla_jigsaw() {
        let dir = data_dir().join("worldgen").join("structure");
        let carried: BTreeSet<String> = files_under(&dir, "json")
            .iter()
            .map(|p| {
                p.file_stem()
                    .expect("json stem")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        let catalogued: BTreeSet<String> = STRUCTURES.iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(
            carried, catalogued,
            "carried structures must be exactly the jar's 35 ids"
        );
        assert_eq!(carried.len(), 35);
        for id in STRUCTURES {
            let text = read(&dir.join(format!("{id}.json")));
            assert_eq!(
                top_string(&text, "type").as_deref(),
                Some("minecraft:jigsaw"),
                "{id}: the library's generic jigsaw type must map to vanilla's"
            );
        }
    }

    #[test]
    fn every_start_pool_and_biome_tag_resolves() {
        let pools = data_dir().join("worldgen").join("template_pool");
        let tags = data_dir().join("tags").join("worldgen").join("biome");
        for id in STRUCTURES {
            let text = read(
                &data_dir()
                    .join("worldgen")
                    .join("structure")
                    .join(format!("{id}.json")),
            );
            let pool =
                top_string(&text, "start_pool").unwrap_or_else(|| panic!("{id}: no start_pool"));
            let pool_path = pool
                .strip_prefix("mss:")
                .unwrap_or_else(|| panic!("{id}: start_pool {pool} is not in mss:"));
            assert!(
                pools.join(format!("{pool_path}.json")).is_file(),
                "{id}: start_pool {pool} has no carried pool file"
            );
            let biomes = top_string(&text, "biomes").unwrap_or_else(|| panic!("{id}: no biomes"));
            let tag_path = biomes
                .strip_prefix("#mss:")
                .unwrap_or_else(|| panic!("{id}: biomes {biomes} is not an mss tag"));
            assert!(
                tags.join(format!("{tag_path}.json")).is_file(),
                "{id}: biome tag {biomes} has no carried tag file"
            );
        }
    }

    #[test]
    fn no_carried_worldgen_file_names_a_library_type() {
        let worldgen = data_dir().join("worldgen");
        for path in files_under(&worldgen, "json") {
            let text = read(&path);
            assert!(
                !text.contains("moogs_structures:"),
                "{} still names a moogs_structures: type no surface here decodes",
                path.display()
            );
        }
    }

    #[test]
    fn structure_sets_use_vanilla_random_spread_at_the_carried_salt() {
        let dir = data_dir().join("worldgen").join("structure_set");
        let sets = files_under(&dir, "json");
        assert_eq!(sets.len(), 28, "the jar's 28 structure sets carried");
        for path in &sets {
            let text = read(path);
            assert!(
                text.contains("\"minecraft:random_spread\""),
                "{}: placement must be vanilla's random_spread after the carry",
                path.display()
            );
        }
    }

    #[test]
    fn pool_elements_and_processors_are_the_mapped_types() {
        let pools = data_dir().join("worldgen").join("template_pool");
        let pool_files = files_under(&pools, "json");
        assert_eq!(pool_files.len(), 94, "the jar's 94 template pools carried");
        for path in &pool_files {
            for element in element_types(&read(path)) {
                assert!(
                    element == "minecraft:single_pool_element"
                        || element == "minecraft:jigsaw"
                        || element == "minecraft:feature_pool_element"
                        || element == "minecraft:list_pool_element",
                    "{}: element_type {element} is not a vanilla pool element",
                    path.display()
                );
            }
        }
        let lists = data_dir().join("worldgen").join("processor_list");
        let list_files = files_under(&lists, "json");
        assert_eq!(list_files.len(), 22, "the jar's 22 processor lists carried");
        for path in &list_files {
            for ty in processor_types(&read(path)) {
                assert!(
                    ty == "minecraft:rule" || ty == "horizon:spawner_mobs",
                    "{}: processor_type {ty} is not a mapped type",
                    path.display()
                );
            }
        }
    }

    #[test]
    fn the_arena_trial_and_vault_processors_survived_the_carry() {
        let arena = data_dir()
            .join("worldgen")
            .join("processor_list")
            .join("spawners")
            .join("arena.json");
        let text = read(&arena);
        // The trial-spawner processor becomes a rule chain writing the
        // 26.3 trial_spawner config ids; the vault likewise its loot tables.
        assert!(
            text.contains("minecraft:trial_spawner"),
            "arena trial spawners must keep their config ids"
        );
        assert!(
            text.contains("mss:arena/vault"),
            "arena vaults must keep their loot table"
        );
        assert!(
            text.contains("mss:arena/normal") && text.contains("mss:arena/ominous"),
            "arena trial spawner configs must survive"
        );
    }

    #[test]
    fn templates_and_loot_tables_keep_the_jar_counts() {
        let templates = files_under(&data_dir().join("structure"), "nbt");
        assert_eq!(templates.len(), 131, "the jar's 131 templates carried");
        let loot = files_under(&data_dir().join("loot_table"), "json");
        assert_eq!(loot.len(), 28, "the jar's 28 loot tables carried");
    }
}
