//! A placed block's state for the common rotatable families, as the vanilla placement would
//! pick it from the player's facing and the clicked face (`getStateForPlacement`), for the
//! server's `setblock`. MVP: stairs, logs and pillars, slabs, and blocks that face the player.
//! The exact vanilla rule for every block needs a game module (README-PLAN.md, phase 2).

use super::shapes::P;

/// The horizontal direction a yaw faces (`Direction.fromYRot`: 0 south, 90 west, 180 north,
/// 270 east).
pub fn facing(yaw: f32) -> &'static str {
    let i = ((yaw as f64 / 90.0 + 0.5).floor() as i64).rem_euclid(4);
    ["south", "west", "north", "east"][i as usize]
}

pub fn opposite(dir: &str) -> &'static str {
    match dir {
        "south" => "north",
        "north" => "south",
        "east" => "west",
        "west" => "east",
        "up" => "down",
        _ => "up",
    }
}

/// The axis of a face offset.
pub fn axis(face: P) -> &'static str {
    if face[0] != 0 {
        "x"
    } else if face[2] != 0 {
        "z"
    } else {
        "y"
    }
}

const PILLARS: &[&str] = &[
    "_log", "_wood", "_stem", "_hyphae", "basalt", "_pillar", "minecraft:hay_block", "minecraft:bone_block",
    "minecraft:chain", "minecraft:bamboo_block", "minecraft:stripped_bamboo_block", "minecraft:muddy_mangrove_roots",
    "minecraft:ochre_froglight", "minecraft:verdant_froglight", "minecraft:pearlescent_froglight",
];

/// Blocks whose front turns toward the player (`facing` = the opposite of the look).
const FACE_PLAYER: &[&str] = &[
    "minecraft:furnace", "minecraft:blast_furnace", "minecraft:smoker", "minecraft:chest", "minecraft:trapped_chest",
    "minecraft:barrel", "minecraft:carved_pumpkin", "minecraft:jack_o_lantern", "minecraft:loom",
    "minecraft:stonecutter", "minecraft:beehive", "minecraft:bee_nest", "minecraft:lectern", "minecraft:ender_chest",
    "minecraft:dispenser", "minecraft:dropper", "_glazed_terracotta", "minecraft:crafter",
];

/// The state string to place `block` (`minecraft:oak_stairs`) with, given the player's yaw and
/// the face the first click was on; the block alone when it has nothing to turn.
pub fn state_for(block: &str, yaw: f32, face: P) -> String {
    let ends = |list: &[&str]| list.iter().any(|s| if s.starts_with("minecraft:") { block == *s } else { block.ends_with(s) });
    let props = if block.ends_with("_stairs") {
        // Stairs face the way the player looks; on a ceiling click, upside down.
        let half = if face == [0, -1, 0] { "top" } else { "bottom" };
        format!("facing={},half={half}", facing(yaw))
    } else if block.ends_with("_slab") {
        if face == [0, -1, 0] { "type=top".into() } else { String::new() }
    } else if ends(PILLARS) {
        format!("axis={}", axis(face))
    } else if ends(FACE_PLAYER) {
        // Glazed terracotta faces the player too (its `facing` is the opposite of the look).
        format!("facing={}", opposite(facing(yaw)))
    } else {
        String::new()
    };
    if props.is_empty() { block.to_string() } else { format!("{block}[{props}]") }
}

/// The state `state` (`minecraft:oak_stairs[facing=east,half=bottom]`) as a modifier's copy:
/// mirrored and turned as `xf` says (`BlockState.mirror` / `rotate` for the properties the MVP
/// sets: `facing`, `half`, slab `type`, `axis`). A turn that isn't a whole number of quarter
/// turns leaves the facing as it is.
pub fn transform(state: &str, xf: &super::modifiers::Xf) -> String {
    let Some((block, rest)) = state.split_once('[') else { return state.to_string() };
    let Some(props) = rest.strip_suffix(']') else { return state.to_string() };
    let quarter = xf.quarter_turns().unwrap_or(0);
    const RING: [&str; 4] = ["south", "west", "north", "east"];
    let out: Vec<String> = props
        .split(',')
        .map(|kv| {
            let Some((k, v)) = kv.split_once('=') else { return kv.to_string() };
            let mut v = v.to_string();
            match k {
                "facing" => {
                    if xf.flip_x && (v == "east" || v == "west") || xf.flip_z && (v == "north" || v == "south") || xf.flip_y && (v == "up" || v == "down") {
                        v = opposite(&v).to_string();
                    }
                    if let Some(i) = RING.iter().position(|d| *d == v) {
                        v = RING[(i + quarter as usize) % 4].to_string();
                    }
                }
                "half" | "type" if xf.flip_y => {
                    v = match v.as_str() {
                        "top" => "bottom".into(),
                        "bottom" => "top".into(),
                        _ => v,
                    };
                }
                "axis" if quarter % 2 == 1 => {
                    v = match v.as_str() {
                        "x" => "z".into(),
                        "z" => "x".into(),
                        _ => v,
                    };
                }
                _ => {}
            }
            format!("{k}={v}")
        })
        .collect();
    format!("{block}[{}]", out.join(","))
}

/// Blocks `setblock` gets wrong without the game's own placing: two-part blocks (doors, beds,
/// tall plants), blocks on a wall or with a support (torches, buttons, signs, ladders, rails,
/// plants), blocks that connect (fences, walls, panes) or decay (leaves), and blocks that turn
/// many ways. Matched by the id's ending or a word in it.
const GAME_PLACES: &[&str] = &[
    "_door", "_bed", "torch", "_fence", "_fence_gate", "_wall", "_pane", "iron_bars", "_leaves", "_button",
    "lever", "_sign", "_banner", "_trapdoor", "ladder", "rail", "redstone", "repeater", "comparator", "observer",
    "piston", "hopper", "lantern", "bell", "campfire", "anvil", "grindstone", "_head", "_skull", "candle",
    "sapling", "flower", "tulip", "orchid", "allium", "bluet", "daisy", "dandelion", "poppy", "cornflower",
    "lily", "rose", "peony", "lilac", "sunflower", "_mushroom", "fungus", "_roots", "sprouts", "scaffolding",
    "tripwire", "kelp", "vine", "sugar_cane", "bamboo", "cactus", "minecraft:snow", "_plate", "_bud", "cluster",
    "dripstone", "dripleaf", "end_rod", "lightning_rod", "chiseled_bookshelf", "decorated_pot", "shulker_box",
    "lichen", "sculk_vein", "petals", "spore_blossom", "azalea", "seagrass", "coral", "pickle", "frogspawn",
    "_carpet", "moss_carpet", "pumpkin_stem", "melon_stem", "cocoa", "nether_wart", "turtle_egg", "sniffer_egg",
    "conduit", "beacon", "brewing_stand", "cauldron", "flower_pot", "potted", "_cake", "minecraft:cake", "chain",
    "crafter", "trial_spawner", "vault", "heavy_core", "pointed",
];

/// Whether the server's `setblock` places `block` as the game would (single-block mode places
/// through the server only these; the game places the rest itself): the families [`state_for`]
/// turns, and blocks not in [`GAME_PLACES`].
pub fn server_places(block: &str) -> bool {
    let ends = |list: &[&str]| list.iter().any(|s| if s.starts_with("minecraft:") { block == *s } else { block.ends_with(s) });
    if block.ends_with("_stairs") || block.ends_with("_slab") || ends(PILLARS) || ends(FACE_PLAYER) {
        return true;
    }
    !GAME_PLACES.iter().any(|w| if w.starts_with("minecraft:") { block == *w } else { block.contains(w) })
}

/// Blocks a right click uses (opens, turns, rings): single-block mode leaves a click on them to
/// the game, which opens them (or, sneaking, places as usual). Any mod block (Create's machines
/// take clicks) counts.
pub fn interactive(block: &str) -> bool {
    const USED: &[&str] = &[
        "chest", "barrel", "furnace", "smoker", "crafting_table", "_door", "_trapdoor", "_gate", "lever", "_button",
        "_bed", "anvil", "enchanting_table", "shulker_box", "hopper", "dispenser", "dropper", "loom", "stonecutter",
        "grindstone", "smithing_table", "cartography_table", "brewing_stand", "beacon", "note_block", "jukebox",
        "repeater", "comparator", "daylight_detector", "bell", "lectern", "cake", "_sign", "crafter", "campfire",
        "composter", "cauldron", "respawn_anchor", "lodestone", "flower_pot", "decorated_pot", "chiseled_bookshelf",
        "command_block", "structure_block", "jigsaw", "beehive", "bee_nest", "vault", "trial_spawner", "candle",
    ];
    !block.starts_with("minecraft:") || USED.iter().any(|w| block.contains(w))
}

/// The sound vanilla plays when `block` is placed, by its material, near enough.
pub fn place_sound(block: &str) -> &'static str {
    let b = block.split(':').nth(1).unwrap_or(block);
    let has = |words: &[&str]| words.iter().any(|w| b.contains(w));
    if has(&["glass", "ice"]) {
        "minecraft:block.glass.place"
    } else if has(&["wool", "carpet"]) {
        "minecraft:block.wool.place"
    } else if has(&["planks", "_log", "_wood", "stem", "hyphae", "bookshelf", "barrel", "chest", "crafting_table"]) {
        "minecraft:block.wood.place"
    } else if has(&["sand", "concrete_powder"]) {
        "minecraft:block.sand.place"
    } else if has(&["gravel"]) {
        "minecraft:block.gravel.place"
    } else if has(&["dirt", "grass_block", "mud", "clay", "farmland", "podzol", "mycelium", "moss"]) {
        "minecraft:block.grass.place"
    } else if has(&["copper"]) {
        "minecraft:block.copper.place"
    } else if has(&["deepslate"]) {
        "minecraft:block.deepslate.place"
    } else {
        "minecraft:block.stone.place"
    }
}

/// One of `choices` (item, weight) for `p`, weighted, the same for the same position and seed
/// (the randomizer: the client's preview and the server needn't agree, only be fair).
pub fn pick<'a>(choices: &'a [(String, u32)], p: P, seed: u64) -> Option<&'a str> {
    let total: u64 = choices.iter().map(|c| u64::from(c.1)).sum();
    if total == 0 {
        return None;
    }
    let mut h = seed ^ 0x9E37_79B9_7F4A_7C15;
    for c in p {
        h = (h ^ (c as u32 as u64)).wrapping_mul(0x100_0000_01B3);
        h ^= h >> 29;
    }
    let mut r = h % total;
    for (item, w) in choices {
        if r < u64::from(*w) {
            return Some(item);
        }
        r -= u64::from(*w);
    }
    None
}

/// Whether `id` is safe to put into a command line: a namespaced id of plain characters.
pub fn safe_id(id: &str) -> bool {
    let mut parts = id.splitn(2, ':');
    let (Some(ns), Some(path)) = (parts.next(), parts.next()) else { return false };
    let ok = |s: &str, extra: &[char]| !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || extra.contains(&c));
    id.len() <= 96 && ok(ns, &['.', '-']) && ok(path, &['.', '-', '/'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaw_to_facing() {
        assert_eq!(facing(0.0), "south");
        assert_eq!(facing(90.0), "west");
        assert_eq!(facing(180.0), "north");
        assert_eq!(facing(-90.0), "east");
        assert_eq!(facing(270.0), "east");
        assert_eq!(facing(44.0), "south");
        assert_eq!(facing(46.0), "west");
        assert_eq!(facing(-181.0), "north");
    }

    #[test]
    fn states() {
        assert_eq!(state_for("minecraft:oak_stairs", 180.0, [0, 1, 0]), "minecraft:oak_stairs[facing=north,half=bottom]");
        assert_eq!(state_for("minecraft:oak_stairs", 0.0, [0, -1, 0]), "minecraft:oak_stairs[facing=south,half=top]");
        assert_eq!(state_for("minecraft:oak_log", 0.0, [1, 0, 0]), "minecraft:oak_log[axis=x]");
        assert_eq!(state_for("minecraft:quartz_pillar", 0.0, [0, 1, 0]), "minecraft:quartz_pillar[axis=y]");
        assert_eq!(state_for("minecraft:stone_slab", 0.0, [0, -1, 0]), "minecraft:stone_slab[type=top]");
        assert_eq!(state_for("minecraft:stone_slab", 0.0, [0, 1, 0]), "minecraft:stone_slab");
        assert_eq!(state_for("minecraft:furnace", 0.0, [0, 1, 0]), "minecraft:furnace[facing=north]");
        assert_eq!(state_for("minecraft:stone", 0.0, [0, 1, 0]), "minecraft:stone");
    }

    #[test]
    fn copies_turn_and_mirror() {
        use super::super::modifiers::Xf;
        let s = "minecraft:oak_stairs[facing=east,half=bottom]";
        assert_eq!(transform(s, &Xf { flip_x: true, ..Default::default() }), "minecraft:oak_stairs[facing=west,half=bottom]");
        assert_eq!(transform(s, &Xf { flip_z: true, ..Default::default() }), s);
        assert_eq!(transform(s, &Xf { flip_y: true, ..Default::default() }), "minecraft:oak_stairs[facing=east,half=top]");
        // East, a quarter turn clockwise: south.
        assert_eq!(transform(s, &Xf { turn: 1, slices: 4, ..Default::default() }), "minecraft:oak_stairs[facing=south,half=bottom]");
        assert_eq!(transform(s, &Xf { turn: 1, slices: 6, ..Default::default() }), s);
        assert_eq!(transform("minecraft:oak_log[axis=x]", &Xf { turn: 1, slices: 4, ..Default::default() }), "minecraft:oak_log[axis=z]");
        assert_eq!(transform("minecraft:oak_log[axis=x]", &Xf { turn: 2, slices: 4, ..Default::default() }), "minecraft:oak_log[axis=x]");
        assert_eq!(transform("minecraft:stone_slab[type=top]", &Xf { flip_y: true, ..Default::default() }), "minecraft:stone_slab[type=bottom]");
        assert_eq!(transform("minecraft:stone", &Xf { flip_x: true, turn: 1, slices: 4, ..Default::default() }), "minecraft:stone");
    }

    #[test]
    fn what_the_server_places() {
        for ok in ["minecraft:stone", "minecraft:oak_stairs", "minecraft:oak_log", "minecraft:stone_slab", "minecraft:furnace", "minecraft:white_wool", "minecraft:glass", "create:andesite_casing", "minecraft:mushroom_stem"] {
            assert!(server_places(ok), "{ok}");
        }
        for no in ["minecraft:oak_door", "minecraft:red_bed", "minecraft:torch", "minecraft:oak_fence", "minecraft:cobblestone_wall", "minecraft:glass_pane", "minecraft:oak_leaves", "minecraft:ladder", "minecraft:poppy", "minecraft:snow", "minecraft:white_carpet"] {
            assert!(!server_places(no), "{no}");
        }
        assert_eq!(place_sound("minecraft:oak_planks"), "minecraft:block.wood.place");
        assert_eq!(place_sound("minecraft:white_wool"), "minecraft:block.wool.place");
        assert_eq!(place_sound("minecraft:cobblestone"), "minecraft:block.stone.place");
    }

    #[test]
    fn picks_by_weight() {
        let c = vec![("a".to_string(), 3u32), ("b".to_string(), 1)];
        let mut n = [0; 2];
        for x in 0..400 {
            match pick(&c, [x, 64, x * 7], 5) {
                Some("a") => n[0] += 1,
                Some("b") => n[1] += 1,
                _ => panic!(),
            }
        }
        assert!(n[0] > 230 && n[1] > 60, "{n:?}");
        assert_eq!(pick(&c, [1, 2, 3], 9), pick(&c, [1, 2, 3], 9));
        assert_eq!(pick(&[], [0, 0, 0], 1), None);
    }

    #[test]
    fn clicks_that_open() {
        assert!(interactive("minecraft:chest") && interactive("minecraft:oak_door") && interactive("create:basin"));
        assert!(!interactive("minecraft:stone") && !interactive("minecraft:oak_planks"));
    }

    #[test]
    fn ids_for_commands() {
        assert!(safe_id("minecraft:oak_planks") && safe_id("create:andesite_casing") && safe_id("mod:a/b.c"));
        for bad in ["stone", "minecraft:stone 1", "minecraft:stone{a:1}", "minecraft:", ":x", "MINECRAFT:STONE", "a:b;say hi"] {
            assert!(!safe_id(bad), "{bad}");
        }
    }
}
