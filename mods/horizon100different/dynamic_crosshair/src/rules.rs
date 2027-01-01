// SPDX-License-Identifier: LGPL-3.0-only
// Translated to Rust from Dynamic Crosshair by Crendgrim
// (https://github.com/Crendgrim/DynamicCrosshair), and simplified.

//! What the crosshair is for right now: from what is in each hand and what is aimed at.
//! Nothing here touches the game, so all of it is tested on its own.

/// One thing a click would do. The first group decides the middle of the crosshair, the
/// second what is drawn around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Empty,
    NoAction,
    // primary
    TargetBlock,
    TargetEntity,
    Melee,
    Tool,
    CorrectTool,
    IncorrectTool,
    // secondary
    UseItem,
    Throw,
    Place,
    Interact,
    Ranged,
    Shield,
    // both: a tool that also does something to this block
    UsableTool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cross {
    pub primary: Act,
    pub secondary: Act,
}

impl Cross {
    pub const NONE: Cross = Cross { primary: Act::Empty, secondary: Act::Empty };

    pub fn of(act: Act) -> Cross {
        use Act::*;
        match act {
            TargetBlock | TargetEntity | Melee | Tool | CorrectTool | IncorrectTool => {
                Cross { primary: act, secondary: Empty }
            }
            UseItem | Throw | Place | Interact | Ranged | Shield => {
                Cross { primary: Empty, secondary: act }
            }
            UsableTool => Cross { primary: Tool, secondary: UseItem },
            Empty | NoAction => Cross::NONE,
        }
    }

    /// What `self` already says wins; `other` fills the gaps, and says whether a tool is the right one.
    pub fn combine(self, other: Cross) -> Cross {
        let primary = match self.primary {
            Act::Empty => other.primary,
            Act::Tool if matches!(other.primary, Act::CorrectTool | Act::IncorrectTool) => {
                other.primary
            }
            p => p,
        };
        let secondary = if self.secondary == Act::Empty { other.secondary } else { self.secondary };
        Cross { primary, secondary }
    }

    pub fn any(self) -> bool {
        self != Cross::NONE
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub on_block: bool,
    pub on_entity: bool,
    /// Off: a tool shows the crosshair only while aimed at something.
    pub tool_always: bool,
    pub melee: bool,
    pub ranged: bool,
    pub throwable: bool,
    pub blocks: bool,
    pub usable: bool,
    pub shield: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            on_block: true,
            on_entity: true,
            tool_always: true,
            melee: true,
            ranged: true,
            throwable: true,
            blocks: true,
            usable: true,
            shield: true,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Target {
    Nothing,
    /// The block's id and how hard it is to break.
    AimedBlock { id: String, hardness: f32 },
    /// The entity type's id.
    AimedMob { id: String },
}

#[derive(Clone, Debug)]
pub struct Held {
    pub id: String,
    /// A block of the same id exists, so the item places it.
    pub is_block: bool,
    /// The item is a correct tool for the aimed-at block's drops.
    pub correct: bool,
    /// How fast the item mines the aimed-at block; 1 is a bare hand.
    pub speed: f32,
}

#[derive(Clone, Debug)]
pub struct Situation {
    pub target: Target,
    pub main: Option<Held>,
    pub off: Option<Held>,
    pub sneaking: bool,
    pub hungry: bool,
}

fn path(id: &str) -> &str {
    id.split_once(':').map_or(id, |(_, p)| p)
}

fn one_of(p: &str, list: &[&str]) -> bool {
    list.contains(&p)
}

fn ends(p: &str, list: &[&str]) -> bool {
    list.iter().any(|s| p.ends_with(s))
}

fn is_mining_tool(p: &str) -> bool {
    ends(p, &["_pickaxe", "_axe", "_shovel", "_hoe"])
}

fn is_tool(p: &str) -> bool {
    is_mining_tool(p) || p == "shears"
}

fn is_melee(p: &str) -> bool {
    ends(p, &["_sword", "_spear"]) || one_of(p, &["mace", "trident"])
}

fn is_ranged(p: &str) -> bool {
    one_of(p, &["bow", "crossbow", "trident", "fishing_rod"])
}

fn is_throwable(p: &str) -> bool {
    one_of(
        p,
        &[
            "egg", "blue_egg", "brown_egg", "snowball", "splash_potion", "lingering_potion",
            "experience_bottle", "ender_pearl", "wind_charge",
        ],
    )
}

fn always_usable(p: &str) -> bool {
    one_of(
        p,
        &[
            "potion", "honey_bottle", "golden_apple", "enchanted_golden_apple", "milk_bucket",
            "ominous_bottle", "goat_horn", "writable_book", "written_book", "chorus_fruit",
            "spyglass", "ender_eye", "bucket", "map",
        ],
    )
}

fn is_food(p: &str) -> bool {
    one_of(
        p,
        &[
            "apple", "baked_potato", "beef", "beetroot", "beetroot_soup", "bread", "carrot",
            "chicken", "cod", "cooked_beef", "cooked_chicken", "cooked_cod", "cooked_mutton",
            "cooked_porkchop", "cooked_rabbit", "cooked_salmon", "cookie", "dried_kelp",
            "glow_berries", "golden_carrot", "melon_slice", "mushroom_stew", "mutton",
            "poisonous_potato", "porkchop", "potato", "pufferfish", "pumpkin_pie", "rabbit",
            "rabbit_stew", "rotten_flesh", "salmon", "spider_eye", "suspicious_stew",
            "sweet_berries", "tropical_fish",
        ],
    )
}

fn is_wearable(p: &str) -> bool {
    ends(p, &["_helmet", "_chestplate", "_leggings", "_boots"]) || p == "elytra"
}

/// Items that put something into the world without being a block of the same name.
fn places(p: &str) -> bool {
    one_of(
        p,
        &[
            "armor_stand", "end_crystal", "water_bucket", "lava_bucket", "powder_snow_bucket",
            "redstone", "string", "item_frame", "glow_item_frame", "painting", "pitcher_pod",
            "sweet_berries", "glow_berries", "minecart",
        ],
    ) || ends(p, &["_minecart", "_boat", "_raft", "_seeds", "_spawn_egg"])
        || (p.ends_with("_bucket") && p != "milk_bucket")
}

fn is_copper(p: &str) -> bool {
    p.contains("copper") && !p.contains("ore") && !p.contains("raw_")
}

fn soil(p: &str) -> bool {
    one_of(p, &["grass_block", "dirt", "coarse_dirt", "rooted_dirt", "podzol", "mycelium"])
}

fn grows(p: &str) -> bool {
    one_of(
        p,
        &[
            "wheat", "carrots", "potatoes", "beetroots", "melon_stem", "pumpkin_stem", "cocoa",
            "grass_block", "moss_block", "pale_moss_block", "sweet_berry_bush", "bamboo",
            "bamboo_sapling", "torchflower_crop", "pitcher_crop", "short_grass", "fern",
            "azalea", "flowering_azalea", "mangrove_propagule",
        ],
    ) || p.ends_with("_sapling")
}

/// A block that does something when right-clicked.
pub fn interactable_block(id: &str) -> bool {
    let p = path(id);
    if one_of(p, &["iron_door", "iron_trapdoor"]) {
        return false;
    }
    one_of(
        p,
        &[
            "chest", "furnace", "blast_furnace", "smoker", "crafting_table", "barrel", "beacon",
            "bell", "brewing_stand", "daylight_detector", "dispenser", "dropper",
            "enchanting_table", "hopper", "shulker_box", "stonecutter", "grindstone",
            "cartography_table", "loom", "crafter", "note_block", "lever", "comparator",
            "repeater", "anvil", "chipped_anvil", "damaged_anvil", "smithing_table", "jukebox",
            "lectern", "cake", "chiseled_bookshelf", "flower_pot", "respawn_anchor",
            "dragon_egg", "vault",
        ],
    ) || ends(
        p,
        &[
            "_chest", "_shulker_box", "_bed", "_door", "_trapdoor", "_fence_gate", "_button",
            "_sign", "_shelf", "_cake",
        ],
    ) || p.starts_with("potted_")
}

fn interactable_entity(p: &str) -> bool {
    one_of(
        p,
        &[
            "leash_knot", "item_frame", "glow_item_frame", "minecart", "chest_minecart",
            "hopper_minecart", "cat", "wolf", "parrot", "horse", "donkey", "mule",
            "skeleton_horse", "zombie_horse", "camel", "llama", "trader_llama", "villager",
            "wandering_trader", "allay", "armor_stand", "copper_golem", "happy_ghast",
        ],
    ) || ends(p, &["_boat", "_raft"])
}

fn feeds(animal: &str, item: &str) -> bool {
    match animal {
        "cow" | "mooshroom" | "sheep" | "goat" => item == "wheat",
        "pig" => one_of(item, &["carrot", "potato", "beetroot"]),
        "chicken" => item.ends_with("_seeds") || item == "pitcher_pod",
        "rabbit" => one_of(item, &["carrot", "golden_carrot", "dandelion"]),
        "wolf" => one_of(
            item,
            &[
                "bone", "beef", "cooked_beef", "porkchop", "cooked_porkchop", "chicken",
                "cooked_chicken", "mutton", "cooked_mutton", "rabbit", "cooked_rabbit",
                "rotten_flesh",
            ],
        ),
        "cat" | "ocelot" => one_of(item, &["cod", "salmon"]),
        "parrot" => item.ends_with("_seeds"),
        "turtle" => item == "seagrass",
        "fox" => one_of(item, &["sweet_berries", "glow_berries"]),
        "panda" => item == "bamboo",
        "frog" => item == "slime_ball",
        "armadillo" => item == "spider_eye",
        "horse" | "donkey" | "mule" => one_of(item, &["golden_apple", "golden_carrot"]),
        "llama" | "trader_llama" => item == "hay_block",
        "camel" => item == "cactus",
        "sniffer" => item == "torchflower_seeds",
        "axolotl" => item == "tropical_fish_bucket",
        _ => false,
    }
}

fn uses_on_entity(entity: &str, item: &str) -> bool {
    feeds(entity, item)
        || matches!(item, "lead" | "name_tag" | "saddle")
        || (item == "shears" && one_of(entity, &["sheep", "mooshroom", "snow_golem", "bogged"]))
        || (item == "bucket" && one_of(entity, &["cow", "mooshroom", "goat"]))
        || (item == "bowl" && entity == "mooshroom")
        || (item == "water_bucket"
            && one_of(entity, &["cod", "salmon", "tropical_fish", "pufferfish", "axolotl", "tadpole"]))
        || (item.ends_with("_dye") && entity == "sheep")
}

/// Whether tool `p` does something of its own to block `block` when right-clicked.
fn tool_uses_on(p: &str, block: &str) -> bool {
    if p.ends_with("_pickaxe") {
        false
    } else if p.ends_with("_axe") {
        is_copper(block)
            || block == "bamboo_block"
            || (!block.starts_with("stripped_") && ends(block, &["_log", "_wood", "_stem", "_hyphae"])
                && !one_of(block, &["melon_stem", "pumpkin_stem", "mushroom_stem"]))
    } else if p.ends_with("_shovel") {
        soil(block) || one_of(block, &["campfire", "soul_campfire"])
    } else if p.ends_with("_hoe") {
        one_of(block, &["grass_block", "dirt", "coarse_dirt", "rooted_dirt", "dirt_path"])
    } else if p == "shears" {
        one_of(block, &["pumpkin", "beehive", "bee_nest"])
    } else {
        false
    }
}

fn targeting(t: &Target) -> bool {
    !matches!(t, Target::Nothing)
}

/// What the item does by itself, before the player's options are applied.
fn item_act(held: &Held, s: &Situation, o: &Options) -> Act {
    let p = path(&held.id);
    let block = match &s.target {
        Target::AimedBlock { id, .. } => Some(path(id)),
        _ => None,
    };
    let entity = match &s.target {
        Target::AimedMob { id } => Some(path(id)),
        _ => None,
    };
    if let Some(e) = entity
        && uses_on_entity(e, p)
    {
        return Act::UseItem;
    }
    if matches!(p, "flint_and_steel" | "fire_charge") {
        return if block.is_some() { Act::Place } else { Act::NoAction };
    }
    if let Some(b) = block {
        if is_tool(p) && o.usable && tool_uses_on(p, b) {
            return Act::UsableTool;
        }
        let on_block = match p {
            "brush" | "firework_rocket" => true,
            "bone_meal" => grows(b),
            "honeycomb" => is_copper(b) || b.ends_with("_sign"),
            "glass_bottle" => one_of(b, &["beehive", "bee_nest", "water_cauldron"]),
            "compass" => b == "lodestone",
            _ => p.starts_with("music_disc_") && b == "jukebox",
        };
        if on_block {
            return Act::UseItem;
        }
    }
    if p.ends_with("_axe") && block.is_none() {
        return Act::Melee;
    }
    if is_food(p) && s.hungry {
        return Act::UseItem;
    }
    if always_usable(p) {
        Act::UseItem
    } else if is_tool(p) {
        Act::Tool
    } else if is_throwable(p) {
        Act::Throw
    } else if p == "shield" {
        Act::Shield
    } else if is_melee(p) {
        Act::Melee
    } else if is_ranged(p) {
        Act::Ranged
    } else if held.is_block || places(p) {
        Act::Place
    } else if is_wearable(p) {
        Act::UseItem
    } else {
        Act::Empty
    }
}

fn allowed(act: Act, main_hand: bool, s: &Situation, o: &Options) -> Act {
    let tool = main_hand && (o.tool_always || targeting(&s.target));
    let keep = |yes: bool| if yes { act } else { Act::Empty };
    match act {
        Act::Melee => keep(main_hand && o.melee),
        Act::Ranged => keep(o.ranged),
        Act::Place => keep(o.blocks && targeting(&s.target)),
        Act::Shield => keep(o.shield),
        Act::Tool | Act::CorrectTool | Act::IncorrectTool => keep(tool),
        Act::UsableTool => {
            if tool { act } else { Act::UseItem }
        }
        Act::UseItem => keep(o.usable),
        Act::Throw => keep(o.throwable),
        other => other,
    }
}

/// Whether the held item is the right one for the aimed-at block.
fn tool_check(held: &Held) -> Act {
    let p = path(&held.id);
    if is_mining_tool(p) {
        if held.correct { Act::CorrectTool } else { Act::IncorrectTool }
    } else if held.speed > 1.0 {
        Act::CorrectTool
    } else if p == "shears" {
        Act::IncorrectTool
    } else {
        Act::Tool
    }
}

fn from_item(held: Option<&Held>, main_hand: bool, s: &Situation, o: &Options) -> Cross {
    let Some(held) = held else {
        return Cross::NONE;
    };
    let p = path(&held.id);
    let mut act = allowed(item_act(held, s, o), main_hand, s, o);
    if is_melee(p) && o.melee && main_hand && act != Act::UsableTool {
        match &s.target {
            Target::AimedBlock { hardness, .. } if *hardness == 0.0 => {
                return Cross::of(Act::CorrectTool);
            }
            // A weapon adds nothing of its own over a mob: the mob's crosshair says it.
            Target::AimedMob { .. } => return Cross::NONE,
            _ => {}
        }
        if is_ranged(p) && o.ranged {
            act = Act::Ranged;
        }
    }
    let cross = Cross::of(act);
    if matches!(act, Act::Tool | Act::UsableTool) && matches!(s.target, Target::AimedBlock { .. }) {
        return cross.combine(Cross::of(tool_check(held)));
    }
    cross
}

fn by_hand(held: Option<&Held>, main_hand: bool, s: &Situation, o: &Options) -> Cross {
    let both_empty = s.main.is_none() && s.off.is_none();
    let from_target = match &s.target {
        Target::AimedMob { id } if interactable_entity(path(id)) => Cross::of(Act::Interact),
        Target::AimedBlock { id, .. } if interactable_block(id) && (!s.sneaking || both_empty) => {
            Cross::of(Act::Interact)
        }
        _ => Cross::NONE,
    };
    from_target.combine(from_item(held, main_hand, s, o))
}

/// The crosshair for this moment. `Cross::NONE` means there is nothing to show one for.
pub fn decide(s: &Situation, o: &Options) -> Cross {
    let mut cross = by_hand(s.main.as_ref(), true, s, o);
    if cross.secondary == Act::Empty {
        cross = cross.combine(by_hand(s.off.as_ref(), false, s, o));
    }
    let aimed = match &s.target {
        Target::AimedMob { .. } if o.on_entity => Cross::of(Act::TargetEntity),
        Target::AimedBlock { id, .. } if o.on_block || interactable_block(id) => {
            Cross::of(Act::TargetBlock)
        }
        _ => Cross::NONE,
    };
    cross.combine(aimed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(id: &str) -> Held {
        Held { id: format!("minecraft:{id}"), is_block: false, correct: false, speed: 1.0 }
    }

    fn block(id: &str) -> Target {
        Target::AimedBlock { id: format!("minecraft:{id}"), hardness: 1.5 }
    }

    fn mob(id: &str) -> Target {
        Target::AimedMob { id: format!("minecraft:{id}") }
    }

    fn at(target: Target, main: Option<Held>) -> Cross {
        decide(&situation(target, main), &Options::default())
    }

    fn situation(target: Target, main: Option<Held>) -> Situation {
        Situation { target, main, off: None, sneaking: false, hungry: false }
    }

    fn is(c: Cross, primary: Act, secondary: Act) {
        assert_eq!(c, Cross { primary, secondary });
    }

    #[test]
    fn nothing_to_do_means_no_crosshair() {
        assert!(!at(Target::Nothing, None).any());
        assert!(!at(Target::Nothing, Some(held("stick"))).any());
    }

    #[test]
    fn a_block_and_a_mob_each_show_one() {
        is(at(block("stone"), None), Act::TargetBlock, Act::Empty);
        is(at(mob("zombie"), None), Act::TargetEntity, Act::Empty);
    }

    #[test]
    fn a_chest_can_be_opened() {
        is(at(block("chest"), None), Act::TargetBlock, Act::Interact);
        is(at(block("oak_door"), None), Act::TargetBlock, Act::Interact);
        is(at(block("iron_door"), None), Act::TargetBlock, Act::Empty);
    }

    #[test]
    fn sneaking_with_an_item_skips_the_chest() {
        let mut s = situation(block("chest"), Some(held("stick")));
        s.sneaking = true;
        is(decide(&s, &Options::default()), Act::TargetBlock, Act::Empty);
        s.main = None;
        is(decide(&s, &Options::default()), Act::TargetBlock, Act::Interact);
    }

    #[test]
    fn a_villager_can_be_talked_to() {
        is(at(mob("villager"), None), Act::TargetEntity, Act::Interact);
        is(at(mob("oak_boat"), None), Act::TargetEntity, Act::Interact);
    }

    #[test]
    fn a_pickaxe_shows_even_at_the_sky() {
        is(at(Target::Nothing, Some(held("iron_pickaxe"))), Act::Tool, Act::Empty);
    }

    #[test]
    fn a_tool_can_be_set_to_show_only_when_aimed() {
        let o = Options { tool_always: false, ..Options::default() };
        assert!(!decide(&situation(Target::Nothing, Some(held("iron_pickaxe"))), &o).any());
    }

    #[test]
    fn the_right_tool_and_the_wrong_one() {
        let mut pick = held("iron_pickaxe");
        pick.correct = true;
        is(at(block("stone"), Some(pick.clone())), Act::CorrectTool, Act::Empty);
        pick.correct = false;
        is(at(block("dirt"), Some(pick)), Act::IncorrectTool, Act::Empty);
    }

    #[test]
    fn an_axe_on_a_log_can_also_strip_it() {
        let mut axe = held("iron_axe");
        axe.correct = true;
        is(at(block("oak_log"), Some(axe.clone())), Act::CorrectTool, Act::UseItem);
        is(at(block("stripped_oak_log"), Some(axe)), Act::CorrectTool, Act::Empty);
    }

    #[test]
    fn an_axe_is_a_weapon_away_from_blocks() {
        is(at(Target::Nothing, Some(held("iron_axe"))), Act::Melee, Act::Empty);
    }

    #[test]
    fn a_sword_over_a_mob_leaves_the_mob_crosshair() {
        is(at(mob("zombie"), Some(held("iron_sword"))), Act::TargetEntity, Act::Empty);
        is(at(Target::Nothing, Some(held("iron_sword"))), Act::Melee, Act::Empty);
    }

    #[test]
    fn a_sword_is_right_for_what_breaks_at_a_touch() {
        let grass = Target::AimedBlock { id: "minecraft:short_grass".into(), hardness: 0.0 };
        is(at(grass, Some(held("iron_sword"))), Act::CorrectTool, Act::Empty);
    }

    #[test]
    fn a_bow_and_a_trident_are_ranged() {
        is(at(Target::Nothing, Some(held("bow"))), Act::Empty, Act::Ranged);
        is(at(Target::Nothing, Some(held("trident"))), Act::Empty, Act::Ranged);
    }

    #[test]
    fn a_snowball_is_thrown() {
        is(at(Target::Nothing, Some(held("snowball"))), Act::Empty, Act::Throw);
    }

    #[test]
    fn a_block_in_hand_shows_only_where_it_can_go() {
        let mut planks = held("oak_planks");
        planks.is_block = true;
        assert!(!at(Target::Nothing, Some(planks.clone())).any());
        is(at(block("stone"), Some(planks)), Act::TargetBlock, Act::Place);
    }

    #[test]
    fn food_counts_only_when_hungry() {
        let mut s = situation(Target::Nothing, Some(held("bread")));
        assert!(!decide(&s, &Options::default()).any());
        s.hungry = true;
        is(decide(&s, &Options::default()), Act::Empty, Act::UseItem);
    }

    #[test]
    fn a_golden_apple_always_counts() {
        is(at(Target::Nothing, Some(held("golden_apple"))), Act::Empty, Act::UseItem);
    }

    #[test]
    fn wheat_means_something_to_a_cow_only() {
        is(at(mob("cow"), Some(held("wheat"))), Act::TargetEntity, Act::UseItem);
        is(at(mob("zombie"), Some(held("wheat"))), Act::TargetEntity, Act::Empty);
    }

    #[test]
    fn flint_and_steel_needs_a_block() {
        assert!(!at(Target::Nothing, Some(held("flint_and_steel"))).any());
        is(at(block("netherrack"), Some(held("flint_and_steel"))), Act::TargetBlock, Act::Place);
    }

    #[test]
    fn a_shield_in_the_off_hand_shows() {
        let mut s = situation(Target::Nothing, None);
        s.off = Some(held("shield"));
        is(decide(&s, &Options::default()), Act::Empty, Act::Shield);
    }

    #[test]
    fn the_main_hand_comes_first() {
        let mut s = situation(Target::Nothing, Some(held("bow")));
        s.off = Some(held("shield"));
        is(decide(&s, &Options::default()), Act::Empty, Act::Ranged);
    }

    #[test]
    fn a_weapon_in_the_off_hand_is_ignored() {
        let mut s = situation(Target::Nothing, None);
        s.off = Some(held("iron_sword"));
        assert!(!decide(&s, &Options::default()).any());
    }

    #[test]
    fn every_option_switches_its_case_off() {
        let off = |change: fn(&mut Options), target: Target, item: &str| {
            let mut o = Options::default();
            change(&mut o);
            decide(&situation(target, Some(held(item))), &o)
        };
        assert!(!off(|o| o.melee = false, Target::Nothing, "iron_sword").any());
        assert!(!off(|o| o.ranged = false, Target::Nothing, "bow").any());
        assert!(!off(|o| o.throwable = false, Target::Nothing, "egg").any());
        assert!(!off(|o| o.shield = false, Target::Nothing, "shield").any());
        assert!(!off(|o| o.usable = false, Target::Nothing, "potion").any());
        assert!(!off(|o| o.on_entity = false, mob("zombie"), "stick").any());
        assert!(!off(|o| o.on_block = false, block("stone"), "stick").any());
    }

    #[test]
    fn a_chest_still_shows_with_blocks_switched_off() {
        let o = Options { on_block: false, ..Options::default() };
        is(decide(&situation(block("chest"), None), &o), Act::TargetBlock, Act::Interact);
    }
}
