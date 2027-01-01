//! Old schematics brought up to date. The mod API has no way to the game's own data fixer, so this
//! is a short list of its own: blocks renamed since 1.13 and properties that changed their values.
//! What isn't listed keeps its name; properties the game doesn't know are left out when the state
//! is looked up (`Blocks::resolve`), and a block it doesn't know shows as a box.

use horizonmatica_core::{NamedState, Schematic, legacy};

/// The table of 1.12's numeric block ids that MCEdit `.schematic` files need.
pub fn install() {
    horizonmatica_core::formats::install_legacy(legacy::lookup);
}

/// Data versions (the `DataVersion` files carry) the changes came with.
const V1_14: i64 = 1952;
const V1_16: i64 = 2566;
const V1_17: i64 = 2724;
const V1_20_3: i64 = 3698;

/// Brings the palettes of a schematic saved by an older game up to date. How many states changed.
pub fn upgrade(schematic: &mut Schematic) -> usize {
    let from = schematic.data_version;
    if from <= 0 || from >= i64::from(crate::DATA_VERSION) {
        return 0;
    }
    let mut changed = 0;
    for state in schematic.regions.iter_mut().flat_map(|r| &mut r.palette) {
        if let Some(new) = newer(state, from) {
            *state = new;
            changed += 1;
        }
    }
    schematic.data_version = i64::from(crate::DATA_VERSION);
    changed
}

fn newer(old: &NamedState, from: i64) -> Option<NamedState> {
    let mut s = old.clone();
    let name = match old.name.as_str() {
        "minecraft:stone_slab" if from < V1_14 => "minecraft:smooth_stone_slab",
        "minecraft:sign" => "minecraft:oak_sign",
        "minecraft:wall_sign" => "minecraft:oak_wall_sign",
        "minecraft:grass_path" => "minecraft:dirt_path",
        "minecraft:grass" if from < V1_20_3 => "minecraft:short_grass",
        "minecraft:chain" => "minecraft:iron_chain",
        "minecraft:cauldron" if from < V1_17 && old.prop("level").is_some_and(|l| l != "0") => "minecraft:water_cauldron",
        name => name,
    };
    s.name = name.to_owned();
    if s.name == "minecraft:cauldron" {
        s.properties.remove("level");
    }
    // Walls had on/off sides before 1.16.
    if from < V1_16 && s.name.ends_with("_wall") {
        for side in ["north", "east", "south", "west"] {
            if let Some(v) = s.properties.get_mut(side) {
                match v.as_str() {
                    "true" => *v = "low".into(),
                    "false" => *v = "none".into(),
                    _ => {}
                }
            }
        }
    }
    (s != *old).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_names_and_walls() {
        let up = |t: &str, v| newer(&NamedState::parse(t).unwrap(), v).map(|s| s.to_string_full());
        assert_eq!(up("minecraft:grass", 2000).as_deref(), Some("minecraft:short_grass"));
        assert_eq!(up("minecraft:stone_slab[type=top]", 1631).as_deref(), Some("minecraft:smooth_stone_slab[type=top]"));
        assert_eq!(up("minecraft:stone_slab[type=top]", 3000), None);
        assert_eq!(up("minecraft:cobblestone_wall[east=true]", 2000).as_deref(), Some("minecraft:cobblestone_wall[east=low]"));
        assert_eq!(up("minecraft:cauldron[level=3]", 2000).as_deref(), Some("minecraft:water_cauldron[level=3]"));
    }
}
