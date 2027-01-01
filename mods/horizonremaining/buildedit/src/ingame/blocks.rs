//! What the switches do to block states: Type Replace's families, Tinker, symmetry. No game types.
use crate::world::states::{States, is};
use crate::world::turn::Turn;
use crate::world::{AIR, P};

/// Endings that say what a block is made into; the rest of its name says from what.
const SHAPES: &[&str] = &[
    "_stairs", "_slab", "_wall_hanging_sign", "_hanging_sign", "_wall_sign", "_sign", "_wall", "_fence_gate", "_fence", "_pressure_plate", "_button", "_trapdoor", "_door", "_stained_glass_pane",
    "_stained_glass", "_carpet", "_bed", "_wool", "_concrete_powder", "_concrete", "_glazed_terracotta", "_terracotta", "_shulker_box", "_wall_banner", "_banner", "_candle_cake", "_candle", "_log",
    "_wood", "_stem", "_hyphae", "_leaves", "_sapling", "_planks", "_pane",
];

/// What a block's name calls its material: `oak_planks` is oak, `stone_bricks` stone_brick.
fn materials(id: &str) -> Vec<String> {
    let id = id.trim_start_matches("minecraft:");
    let mut out = vec![id.to_owned()];
    out.extend(SHAPES.iter().chain(&["_block"]).filter_map(|s| id.strip_suffix(s)).map(str::to_owned));
    out.extend(id.strip_suffix('s').map(str::to_owned));
    if let Some(m) = id.strip_prefix("smooth_") {
        out.push(m.to_owned());
    }
    if id == "glass" {
        out.push("glass".into());
    }
    out
}
/// The target's shape in the held block's material, its properties kept. Stripped logs stay
/// stripped, polished stone stays polished where there is such a block.
pub fn same_shape(states: &States, old: u32, held: u32) -> Option<u32> {
    let (from, to) = (states.of(old)?, states.of(held)?);
    let name = from.id.trim_start_matches("minecraft:");
    let shape = if name == "glass_pane" { "_pane" } else { SHAPES.iter().copied().find(|s| name.ends_with(s))? };
    let prefix = ["stripped_", "polished_", "smooth_", "cut_", "chiseled_"].into_iter().find(|p| name.starts_with(p));
    let all = materials(&to.id);
    let tries = prefix.into_iter().flat_map(|p| all.iter().map(move |m| format!("{p}{m}{shape}"))).chain(all.iter().map(|m| format!("{m}{shape}")));
    let found = tries.filter_map(|id| states.block(&id)).next()?;
    Some(states.alike(old, found.default))
}

/// Where a click on a block does something else depending on the place: the side of the block
/// nearest to it, `up` for the middle seen from above.
fn side(face: P, at: [f64; 3]) -> &'static str {
    let (x, z) = (at[0] - 0.5, at[2] - 0.5);
    match face {
        [1, ..] => "east",
        [-1, ..] => "west",
        [.., 1] => "south",
        [.., -1] => "north",
        _ if x.abs().max(z.abs()) < 0.25 => "up",
        _ if x.abs() > z.abs() => if x > 0.0 { "east" } else { "west" },
        _ => if z > 0.0 { "south" } else { "north" },
    }
}
/// The next value of a property, in the order the block's states name them.
fn next(states: &States, s: u32, key: &str) -> Option<u32> {
    let now = states.get(s, key)?;
    let mut values: Vec<&str> = Vec::new();
    for v in states.of(s)?.states.iter().filter_map(|&o| states.get(o, key)) {
        if !values.contains(&v) {
            values.push(v);
        }
    }
    let at = values.iter().position(|v| *v == now)?;
    states.with(s, key, values[(at + 1) % values.len()])
}
fn to(states: &States, s: u32, id: &str) -> Option<u32> {
    states.block(id).map(|b| states.alike(s, b.default))
}
/// Swaps of whole blocks, both ways.
const SWAPS: &[(&str, &str)] = &[
    ("sand", "suspicious_sand"), ("gravel", "suspicious_gravel"), ("grass_block", "dirt_path"), ("pumpkin", "carved_pumpkin"), ("carved_pumpkin", "jack_o_lantern"),
    ("jack_o_lantern", "pumpkin"), ("azalea", "flowering_azalea"), ("azalea_leaves", "flowering_azalea_leaves"), ("bamboo_block", "stripped_bamboo_block"),
];
/// Tinker with an item in hand: the name of the block that a click with it makes of `block`.
/// Moss makes stone mossy and shears take it off, a clock ages copper, a plant swaps that in a pot.
pub fn tinker_with(item: &str, block: &str) -> Option<String> {
    let [item, block] = [item, block].map(|t| t.trim_start_matches("minecraft:"));
    let stone = |t: &str| ["cobblestone", "stone_brick"].iter().any(|k| t.starts_with(k) || t.starts_with(&format!("infested_{k}")) && *k == "stone_brick");
    match item {
        "moss_block" | "moss_carpet" if stone(block) => Some(match block.strip_prefix("infested_") {
            Some(rest) => format!("infested_mossy_{rest}"),
            None => format!("mossy_{block}"),
        }),
        "shears" if block.starts_with("mossy_") || block.starts_with("infested_mossy_") => Some(block.replacen("mossy_", "", 1)),
        "clock" if block.contains("copper") || block.contains("lightning_rod") => {
            const AGES: [&str; 4] = ["", "exposed_", "weathered_", "oxidized_"];
            let (wax, bare) = block.strip_prefix("waxed_").map_or(("", block), |b| ("waxed_", b));
            if bare.starts_with("raw_") || bare.ends_with("_ore") || bare.contains("copper_torch") || bare.contains("copper_wall_torch") {
                return None;
            }
            let now = (1..4).find(|i| bare.starts_with(AGES[*i])).unwrap_or(0);
            let kind = &bare[AGES[now].len()..];
            // The plain block alone has another name when new.
            let kind = if kind == "copper_block" { "copper" } else { kind };
            let next = AGES[(now + 1) % 4];
            Some(format!("{wax}{next}{}", if next.is_empty() && kind == "copper" { "copper_block" } else { kind }))
        }
        _ if block.starts_with("potted_") => {
            let plant = match item {
                "azalea" => "azalea_bush",
                "flowering_azalea" => "flowering_azalea_bush",
                i => i,
            };
            let new = format!("potted_{plant}");
            let plants = ["_sapling", "_tulip", "_mushroom", "_fungus", "_roots", "_propagule", "_bush"].iter().any(|k| plant.ends_with(k));
            let known = ["torchflower", "fern", "dandelion", "poppy", "blue_orchid", "allium", "azure_bluet", "oxeye_daisy", "cornflower", "lily_of_the_valley", "wither_rose", "cactus", "bamboo", "open_eyeblossom", "closed_eyeblossom"];
            ((plants || known.contains(&plant)) && new != block).then_some(new)
        }
        _ => None,
    }
}
/// Tinker with a sherd or a brick on a decorated pot: the name its data has for the side clicked.
/// `facing` is where the player looked who placed it, so the front is the other way.
pub fn pot_side(item: &str, facing: &str, face: P) -> Option<&'static str> {
    let item = item.trim_start_matches("minecraft:");
    if !item.ends_with("_pottery_sherd") && item != "brick" {
        return None;
    }
    // Clockwise from above.
    const ROUND: [(&str, P); 4] = [("north", [0, 0, -1]), ("east", [1, 0, 0]), ("south", [0, 0, 1]), ("west", [-1, 0, 0])];
    let (from, to) = (ROUND.iter().position(|r| r.0 == facing)?, ROUND.iter().position(|r| r.1 == face)?);
    Some(["back", "right", "front", "left"][(to + 4 - from) % 4])
}
/// Tinker: the state a click with an empty hand makes. `at` is the place clicked, 0 to 1 in the block.
pub fn tinker(states: &States, s: u32, face: P, at: [f64; 3]) -> Option<u32> {
    let id = states.of(s)?.id.trim_start_matches("minecraft:").to_owned();
    let has = |k: &str| states.get(s, k).is_some();
    let toggle = |k: &str| next(states, s, k);
    let on = |k: &str| states.get(s, k) == Some("true");
    // Connections of each side.
    if has("north") && has("east") && (id.ends_with("_wall") || id.ends_with("fence") || id.ends_with("_pane") || id.ends_with("bars") || id == "chorus_plant" || id.ends_with("mushroom_block") || id == "mushroom_stem") {
        let k = if face[1] < 0 && has("down") { "down" } else { side(face, at) };
        return if has(k) { toggle(k) } else { None };
    }
    if let Some((_, b)) = SWAPS.iter().find(|w| w.0 == id).or(None) {
        return to(states, s, b);
    }
    if let Some((a, _)) = SWAPS.iter().find(|w| w.1 == id) {
        return to(states, s, a);
    }
    // A click on a front turns what is there; on another side the block itself.
    let front = states.get(s, "facing").and_then(|f| ["west", "east", "down", "up", "north", "south"].iter().position(|n| *n == f)) == Some(match face {
        [-1, ..] => 0,
        [1, ..] => 1,
        [_, -1, _] => 2,
        [_, 1, _] => 3,
        [.., -1] => 4,
        _ => 5,
    });
    let first = match id.as_str() {
        "piston" | "sticky_piston" => Some("extended"),
        "furnace" | "blast_furnace" | "smoker" if front => Some("lit"),
        "observer" if !front => None,
        "observer" => Some("powered"),
        "scaffolding" => Some("bottom"),
        "lectern" if face[1] > 0 => Some("has_book"),
        "cave_vines" | "cave_vines_plant" => Some("berries"),
        "bamboo" => Some("leaves"),
        "end_portal_frame" if face[1] > 0 => Some("eye"),
        "beehive" | "bee_nest" if front => Some("honey_level"),
        "brewing_stand" => Some(if at[0] > 0.5 { "has_bottle_0" } else if at[2] < 0.5 { "has_bottle_1" } else { "has_bottle_2" }),
        _ if id.ends_with("fence_gate") => Some(if face[1] > 0 { "in_wall" } else { "open" }),
        _ if id.ends_with("trapdoor") || id.ends_with("_door") => Some("open"),
        _ if id.ends_with("lantern") => Some("hanging"),
        _ => None,
    };
    if let Some(k) = first.filter(|k| has(k)) {
        return toggle(k);
    }
    if let Some(shaped) = reshape(states, s, &id, face, at) {
        return Some(shaped);
    }
    for k in ["moisture", "level", "honey_level", "bites", "layers", "eggs", "rotation", "shape", "age", "stage", "candles", "pickles", "flower_amount", "segment_amount", "lit", "powered", "facing", "axis", "note"] {
        // Stairs know their shape by their neighbours.
        if has(k) && !(k == "shape" && has("half")) && !(k == "lit" && on("waterlogged")) {
            return toggle(k);
        }
    }
    None
}
/// Full block, stairs and slab: a click takes the part away it hits, or fills it.
fn reshape(states: &States, s: u32, id: &str, face: P, at: [f64; 3]) -> Option<u32> {
    let word = |d: P| match d {
        [1, ..] => "east",
        [-1, ..] => "west",
        [.., 1] => "south",
        _ => "north",
    };
    let upper = if face[1] != 0 { face[1] > 0 } else { at[1] > 0.5 };
    let wet = |to: u32| states.get(s, "waterlogged").and_then(|w| states.with(to, "waterlogged", w)).unwrap_or(to);
    let full = |stem: &str| [stem.to_owned(), format!("{stem}s"), format!("{stem}_planks"), format!("{stem}_block")].iter().find_map(|n| states.block(n)).map(|b| b.default);
    if let Some(stem) = id.strip_suffix("_stairs") {
        let bottom = states.get(s, "half") == Some("bottom");
        // The step goes and leaves a slab; the slab's side fills up the block.
        return if upper == bottom {
            let slab = states.block(&format!("{stem}_slab"))?.default;
            states.with(slab, "type", if bottom { "bottom" } else { "top" }).map(wet)
        } else {
            full(stem)
        };
    }
    if let Some(stem) = id.strip_suffix("_slab") {
        return if states.get(s, "type") == Some("double") { states.with(s, "type", if upper { "bottom" } else { "top" }) } else { full(stem) };
    }
    if !states.is(s, is::FULL) {
        return None;
    }
    let stairs = materials(id).iter().find_map(|m| states.block(&format!("{m}_stairs")))?.default;
    // The clicked edge goes: the stairs look away from it.
    let away = if face[1] == 0 {
        face.map(|v| -v)
    } else {
        let (x, z) = (at[0] - 0.5, at[2] - 0.5);
        if x.abs() > z.abs() { [-x.signum() as i32, 0, 0] } else { [0, 0, -z.signum() as i32] }
    };
    states.with(states.with(stairs, "facing", word(away))?, "half", if upper { "bottom" } else { "top" })
}

/// The node of Setup Symmetry, in halves of a block, and what it repeats.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Node {
    pub at: P,
    pub mirror: [bool; 3],
    pub turns: bool,
}
impl Node {
    pub fn active(&self) -> bool {
        self.turns || self.mirror.contains(&true)
    }
    /// The nearest corner, edge or middle of the face hit.
    pub fn on(pos: P, face: P, point: [f64; 3]) -> P {
        std::array::from_fn(|i| if face[i] != 0 { 2 * pos[i] + if face[i] > 0 { 2 } else { 0 } } else { (point[i] * 2.0).round() as i32 })
    }
    /// The block and all its images, each place once.
    pub fn images(&self, p: P, s: u32, states: &States) -> Vec<(P, u32)> {
        let mut out = vec![(p, s)];
        if self.turns {
            for n in 1..4 {
                let (x, z) = (2 * p[0] + 1 - self.at[0], 2 * p[2] + 1 - self.at[2]);
                let (x, z) = [(x, z), (-z, x), (-x, -z), (z, -x)][n as usize];
                out.push(([(self.at[0] + x - 1).div_euclid(2), p[1], (self.at[2] + z - 1).div_euclid(2)], Turn::quarters(1, n).state(states, s)));
            }
        }
        for axis in (0..3).filter(|&a| self.mirror[a]) {
            for (mut q, s) in out.clone() {
                q[axis] = self.at[axis] - q[axis] - 1;
                out.push((q, Turn::flip(axis).state(states, s)));
            }
        }
        let mut seen = std::collections::HashSet::new();
        out.retain(|(q, _)| seen.insert(*q));
        out
    }
}

/// What breaking leaves: the water a block stood in.
pub fn broken(states: &States, s: u32) -> u32 {
    if states.is(s, is::WATERLOGGED) { states.block("water").map_or(AIR, |b| b.default) } else { AIR }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_sherd_goes_on_the_side_clicked() {
        let side = |item, face| pot_side(item, "south", face);
        assert_eq!(side("minecraft:archer_pottery_sherd", [0, 0, -1]), Some("front"));
        assert_eq!(side("minecraft:brick", [0, 0, 1]), Some("back"));
        assert_eq!((side("skull_pottery_sherd", [1, 0, 0]), side("skull_pottery_sherd", [-1, 0, 0])), (Some("left"), Some("right")));
        assert_eq!((side("stone", [1, 0, 0]), side("brick", [0, 1, 0])), (None, None));
    }
    use crate::world::states::sample;
    #[test]
    fn a_material_keeps_the_shape() {
        let s = sample();
        let oak = s.parse("oak_stairs[facing=south,half=top]").unwrap();
        let birch = s.block("birch_stairs").unwrap().default;
        assert_eq!(s.text(same_shape(&s, oak, birch).unwrap()), "minecraft:birch_stairs[facing=south,half=top]");
        assert_eq!(same_shape(&s, 1, birch), None);
        assert!(materials("minecraft:spruce_planks").contains(&"spruce".into()) && materials("stone_bricks").contains(&"stone_brick".into()));
    }
    #[test]
    fn items_tinker() {
        let t = |i, b| tinker_with(i, b);
        for (item, from, to) in [
            ("minecraft:moss_block", "minecraft:cobblestone_stairs", "mossy_cobblestone_stairs"),
            ("moss_carpet", "infested_stone_bricks", "infested_mossy_stone_bricks"),
            ("shears", "mossy_stone_brick_wall", "stone_brick_wall"),
            ("clock", "copper_block", "exposed_copper"),
            ("clock", "waxed_oxidized_copper", "waxed_copper_block"),
            ("clock", "weathered_cut_copper_stairs", "oxidized_cut_copper_stairs"),
            ("clock", "lightning_rod", "exposed_lightning_rod"),
            ("poppy", "potted_oak_sapling", "potted_poppy"),
            ("azalea", "potted_fern", "potted_azalea_bush"),
        ] {
            assert_eq!(t(item, from).as_deref(), Some(to), "{item} on {from}");
        }
        for (item, block) in [("moss_block", "mossy_cobblestone"), ("moss_block", "dirt"), ("clock", "copper_ore"), ("stone", "potted_fern"), ("poppy", "potted_poppy"), ("stone", "stone_bricks")] {
            assert_eq!(t(item, block), None, "{item} on {block}");
        }
    }
    #[test]
    fn images_of_a_block() {
        let s = sample();
        // A node on the corner of blocks 9 and 10.
        let mut n = Node { at: [20, 0, 20], ..Default::default() };
        assert_eq!(n.images([10, 5, 11], 1, &s), [([10, 5, 11], 1)]);
        n.turns = true;
        let mut at: Vec<P> = n.images([10, 5, 11], 1, &s).iter().map(|i| i.0).collect();
        at.sort();
        assert_eq!(at, [[8, 5, 10], [9, 5, 8], [10, 5, 11], [11, 5, 9]]);
        // In the middle of a block, its own image is itself.
        let n = Node { at: [21, 0, 21], mirror: [true, false, true], turns: false };
        assert_eq!(n.images([10, 5, 10], 1, &s).len(), 1);
        assert_eq!(n.images([12, 5, 10], 1, &s)[1].0, [8, 5, 10]);
        let north = s.parse("oak_stairs[facing=north,half=top]").unwrap();
        assert_eq!(s.get(n.images([10, 5, 12], north, &s)[1].1, "facing"), Some("south"));
        assert_eq!(Node::on([3, 4, 5], [0, 1, 0], [3.1, 5.0, 5.45]), [6, 10, 11]);
    }
}
