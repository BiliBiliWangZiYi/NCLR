//! Groups of blocks by a plain word, `@logs`: the game's tags and what the ids add to them. A
//! group is there in every version, also where a tag is missing or has another name.
use crate::world::states::{States, is};

pub struct Group {
    /// As written behind `@`.
    pub word: &'static str,
    pub name: &'static str,
    /// Block tags whose blocks belong to it.
    tags: &'static [&'static str],
    /// Ids: whole, `*end`, or `*part*`.
    ids: &'static [&'static str],
    /// States with one of these bits belong to it.
    bits: u16,
}
const fn g(word: &'static str, name: &'static str, tags: &'static [&'static str], ids: &'static [&'static str]) -> Group {
    Group { word, name, tags, ids, bits: 0 }
}
const fn bits(word: &'static str, name: &'static str, bits: u16) -> Group {
    Group { word, name, tags: &[], ids: &[], bits }
}
pub const ALL: &[Group] = &[
    bits("air", "Air", is::AIR),
    bits("solid", "Solid blocks", is::SOLID),
    bits("liquid", "Water and lava", is::FLUID),
    // Air and liquids give way too, but nobody means them here.
    bits("soft", "Grass, snow layers and the like", is::REPLACEABLE),
    g("stone", "Natural stone", &["base_stone_overworld", "base_stone_nether"], &["stone", "granite", "diorite", "andesite", "deepslate", "tuff", "calcite", "dripstone_block", "blackstone", "basalt", "smooth_basalt", "netherrack", "end_stone"]),
    g("bricks", "Bricks and cobblestone", &["stone_bricks"], &["*brick*", "*cobble*"]),
    g("dirt", "Dirt and grass blocks", &["dirt"], &["dirt", "coarse_dirt", "rooted_dirt", "grass_block", "podzol", "mycelium", "mud", "moss_block", "farmland", "dirt_path"]),
    g("sand", "Sand and gravel", &["sand"], &["sand", "red_sand", "gravel", "suspicious_gravel"]),
    g("ores", "Ores", &[], &["*_ore", "ancient_debris"]),
    g("logs", "Logs", &["logs"], &["*_log", "*_wood", "*_hyphae", "crimson_stem", "warped_stem"]),
    g("leaves", "Leaves", &["leaves"], &["*_leaves"]),
    g("plants", "Flowers and plants", &["flowers", "small_flowers", "saplings", "crops"], &["short_grass", "tall_grass", "short_dry_grass", "tall_dry_grass", "fern", "large_fern", "bush", "*_bush", "*_sapling", "*_tulip", "*_roots", "vine", "*_vines", "*_vines_plant", "lily_pad", "sugar_cane", "seagrass", "tall_seagrass", "kelp", "kelp_plant", "brown_mushroom", "red_mushroom", "crimson_fungus", "warped_fungus", "nether_sprouts", "pink_petals", "wildflowers", "leaf_litter", "glow_lichen", "moss_carpet", "*_dripleaf", "dandelion", "poppy", "sunflower", "lilac", "peony"]),
    g("snow", "Snow and ice", &["snow", "ice"], &["snow", "snow_block", "powder_snow", "ice", "packed_ice", "blue_ice", "frosted_ice"]),
    g("planks", "Planks", &["planks"], &["*_planks"]),
    g("wool", "Wool", &["wool"], &["*_wool"]),
    g("glass", "Glass", &[], &["*glass", "*glass_pane"]),
    g("concrete", "Concrete", &[], &["*_concrete"]),
    g("terracotta", "Terracotta", &["terracotta"], &["*terracotta"]),
    g("stairs", "Stairs", &["stairs"], &["*_stairs"]),
    g("slabs", "Slabs", &["slabs"], &["*_slab"]),
    g("fences", "Fences and walls", &["fences", "walls", "fence_gates"], &["*_fence", "*_wall", "*_fence_gate"]),
];
pub fn find(word: &str) -> Option<&'static Group> {
    ALL.iter().find(|g| g.word == word)
}
impl Group {
    pub fn has(&self, states: &States, state: u32) -> bool {
        if self.bits != 0 {
            return states.is(state, self.bits) && (self.bits != is::REPLACEABLE || !states.is(state, is::AIR | is::FLUID));
        }
        let (Some(s), Some(b)) = (states.states.get(state as usize), states.of(state)) else { return false };
        let id = b.id.split_once(':').map_or(&*b.id, |i| i.1);
        // Azalea leaves count as flowers in the game.
        if self.word == "plants" && id.ends_with("_leaves") {
            return false;
        }
        let like = |of: &str| match of.strip_prefix('*') {
            Some(rest) => rest.strip_suffix('*').map_or_else(|| id.ends_with(rest), |part| id.contains(part)),
            None => id == of,
        };
        self.ids.iter().any(|i| like(i)) || self.tags.iter().any(|t| states.tags.get(*t).or_else(|| states.tags.get(&format!("minecraft:{t}"))).is_some_and(|l| l.contains(&s.block)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::masks::Set;
    use crate::world::states::{Block, State};
    #[test]
    fn groups_hold_their_blocks_with_and_without_tags() {
        let ids = ["air", "stone", "oak_log", "mushroom_stem", "glass", "red_stained_glass_pane", "water", "coal_ore", "azure_bluet", "flowering_azalea_leaves", "short_grass"];
        let bit = |i: usize| match i { 0 => is::AIR | is::REPLACEABLE, 6 => is::FLUID | is::REPLACEABLE, 10 => is::REPLACEABLE, _ => is::SOLID };
        let states = (0..ids.len()).map(|i| State { block: i as u32, properties: vec![], is: bit(i) }).collect();
        let blocks = ids.iter().enumerate().map(|(i, n)| Block { id: format!("minecraft:{n}"), name: (*n).into(), default: i as u32, states: vec![], item: true }).collect();
        let mut s = States::new(states, blocks);
        s.tags.insert("minecraft:flowers".into(), vec![8, 9]);
        let of = |word: &str| -> Vec<&str> { let set = Set::new(vec![format!("@{word}")], &s).unwrap(); (0..ids.len()).filter(|i| set.has(*i as u32)).map(|i| ids[i]).collect() };
        assert_eq!((of("logs"), of("glass"), of("ores")), (vec!["oak_log"], vec!["glass", "red_stained_glass_pane"], vec!["coal_ore"]));
        assert_eq!((of("plants"), of("liquid"), of("soft"), of("air")), (vec!["azure_bluet", "short_grass"], vec!["water"], vec!["short_grass"], vec!["air"]));
        assert!(ALL.iter().all(|g| find(g.word).is_some_and(|f| f.name == g.name)));
    }
}
