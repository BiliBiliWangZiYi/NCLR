//! Which game version brought a block, to mark blocks an older version lacks. Written by hand
//! from the names; a block no line knows counts as old, one of 26.x only where it is listed.
use crate::world::states::States;
use std::cell::RefCell;
use std::collections::HashMap;

/// Oldest first. `*` stands for any text; of several matches the latest line counts.
const NEW: &[(&str, &str)] = &[
    ("1.14", "*_sign bamboo bamboo_sapling barrel bell blast_furnace campfire cartography_table composter cornflower fletching_table grindstone jigsaw lantern lectern lily_of_the_valley loom scaffolding smithing_table smoker stonecutter sweet_berry_bush wither_rose potted_bamboo potted_cornflower potted_lily_of_the_valley potted_wither_rose andesite_* diorite_* granite_* polished_andesite_* polished_diorite_* polished_granite_* brick_wall sandstone_wall red_sandstone_wall prismarine_wall stone_brick_wall mossy_stone_brick_* mossy_cobblestone_stairs mossy_cobblestone_slab nether_brick_wall red_nether_brick_* end_stone_brick_* smooth_*_stairs smooth_*_slab smooth_stone stone_stairs cut_*sandstone_slab"),
    ("1.15", "bee_nest beehive honey_block honeycomb_block"),
    ("1.16", "ancient_debris basalt polished_basalt *blackstone* *crimson_* *warped_* crying_obsidian netherite_block lodestone respawn_anchor nether_gold_ore shroomlight soul_* target chain iron_chain quartz_bricks *_nether_bricks twisting_vines* weeping_vines*"),
    ("1.17", "amethyst_* *_amethyst_bud budding_amethyst azalea* flowering_azalea* potted_*azalea* big_dripleaf* small_dripleaf calcite candle *_candle *candle_cake cave_vines* *copper* lightning_rod *deepslate* dripstone_block pointed_dripstone glow_lichen hanging_roots light moss_* powder_snow* raw_*_block rooted_dirt smooth_basalt spore_blossom tinted_glass tuff sculk_sensor dirt_path water_cauldron lava_cauldron"),
    ("1.19", "*mangrove_* mud mud_brick* packed_mud sculk sculk_catalyst sculk_shrieker sculk_vein reinforced_deepslate frogspawn *_froglight"),
    ("1.20", "*cherry_* pink_petals bamboo_* stripped_bamboo* *hanging_sign chiseled_bookshelf decorated_pot torchflower* potted_torchflower pitcher_* suspicious_* sniffer_egg calibrated_sculk_sensor piglin_*head"),
    ("1.21", "crafter trial_spawner vault heavy_core *chiseled_copper *copper_grate *copper_bulb *copper_door *copper_trapdoor tuff_* chiseled_tuff* polished_tuff* "),
    ("1.21.4", "*pale_* creaking_heart *resin* *_eyeblossom"),
    ("1.21.5", "leaf_litter wildflowers bush firefly_bush short_dry_grass tall_dry_grass cactus_flower test_block test_instance_block"),
    ("1.21.6", "dried_ghast"),
    ("1.21.9", "*copper_chest *copper_golem_statue *_shelf copper_torch copper_wall_torch *copper_lantern *copper_bars *copper_chain exposed_lightning_rod weathered_lightning_rod oxidized_lightning_rod waxed_*lightning_rod"),
    ("26.2", "*sulfur* *cinnabar*"),
];
/// Blocks a wide pattern above takes by mistake.
const OLD: &str = "smooth_red_sandstone smooth_quartz soul_sand bamboo bamboo_sapling";

/// The versions to choose from.
pub fn all() -> impl Iterator<Item = &'static str> {
    std::iter::once("1.13").chain(NEW.iter().map(|(v, _)| *v))
}
fn fits(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(mut rest) = text.strip_prefix(parts.next().unwrap_or_default()) else { return false };
    let mut parts = parts.peekable();
    if parts.peek().is_none() {
        return rest.is_empty();
    }
    while let Some(p) = parts.next() {
        if parts.peek().is_none() {
            return rest.ends_with(p);
        }
        let Some(at) = rest.find(p) else { return false };
        rest = &rest[at + p.len()..];
    }
    true
}
/// The place in [`all`] of the version that brought it.
fn since(id: &str) -> usize {
    let id = id.strip_prefix("minecraft:").unwrap_or(id);
    let at = NEW.iter().rposition(|(_, l)| l.split_whitespace().any(|p| fits(p, id)));
    if OLD.split_whitespace().any(|o| o == id) {
        return NEW.iter().position(|(_, l)| l.split_whitespace().any(|p| p == id)).map_or(0, |i| i + 1);
    }
    at.map_or(0, |i| i + 1)
}
/// The version that brought the block, if `chosen` is older.
pub fn missing(states: &States, state: u32, chosen: &str) -> Option<&'static str> {
    thread_local!(static KNOWN: RefCell<HashMap<String, usize>> = RefCell::new(HashMap::new()));
    let b = states.of(state)?;
    let limit = all().position(|v| v == chosen)?;
    let at = KNOWN.with_borrow_mut(|k| match k.get(&b.id) {
        Some(n) => *n,
        None => {
            let n = since(&b.id);
            k.insert(b.id.clone(), n);
            n
        }
    });
    (at > limit).then(|| all().nth(at)).flatten()
}

#[cfg(test)]
mod tests {
    #[test]
    fn blocks_know_their_version() {
        let v = |id| super::all().nth(super::since(id)).unwrap();
        assert_eq!(["stone", "minecraft:soul_sand", "bamboo", "bamboo_planks", "cherry_log", "copper_block", "waxed_copper_grate", "oak_hanging_sign", "oak_sign", "pale_oak_log", "smooth_quartz_stairs", "bookshelf"].map(v), ["1.13", "1.13", "1.14", "1.20", "1.20", "1.17", "1.21", "1.20", "1.14", "1.21.4", "1.14", "1.13"]);
    }
}
