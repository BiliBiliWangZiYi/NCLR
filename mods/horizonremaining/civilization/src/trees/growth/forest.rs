//! A final decoration pass. Work only from real tree columns in the generating
//! chunk. Do not scatter extra trees, visit loaded saves, or replace a biome's
//! vanilla selectors (which also generate fallen logs, mushrooms and giants).
use super::*;
use crate::trees::{faces, neighbours};
use std::collections::{BTreeSet, HashMap};
const ID: &str = "civilization:forest_floor";
const FORESTS: &[&str] = &[
    "forest",
    "flower_forest",
    "birch_forest",
    "old_growth_birch_forest",
    "dark_forest",
    "pale_garden",
    "dappled_forest",
    "taiga",
    "snowy_taiga",
    "grove",
    "old_growth_spruce_taiga",
    "old_growth_pine_taiga",
    "windswept_forest",
    "jungle",
    "sparse_jungle",
    "bamboo_jungle",
    "cherry_grove",
    "savanna",
    "savanna_plateau",
    "windswept_savanna",
    "swamp",
    "wooded_badlands",
];
const HEIGHT: HeightmapType = HeightmapType::MotionBlockingNoLeaves;
struct Forest {
    air: BlockKey,
    branch: BlockKey,
    young: BlockKey,
    small: BlockKey,
}

pub(super) fn register(r: &mut dyn Registrar, young: BlockKey, small: BlockKey) {
    let forest = Forest {
        air: r.block_key("minecraft:air"),
        branch: r.block_key(crate::tinder::BRANCH),
        young,
        small,
    };
    #[cfg(not(target_arch = "wasm32"))]
    r.register_feature_type(ID, vec![], forest);
    let modifier = BiomeModifier {
        biomes: FORESTS
            .iter()
            .map(|name| format!("minecraft:{name}"))
            .collect(),
        operation: BiomeModifierOperation::AddFeatures {
            features: vec![ID.into()],
            step: "top_layer_modification".into(),
        },
    };
    if let Err(e) = r.declare_biome_modifier("forest_floor", modifier) {
        eprintln!("[civilization] forest floor: {e:?}");
    }
}

fn soil(id: &str) -> bool {
    matches!(
        id,
        "minecraft:dirt"
            | "minecraft:grass_block"
            | "minecraft:coarse_dirt"
            | "minecraft:podzol"
            | "minecraft:rooted_dirt"
            | "minecraft:moss_block"
            | "minecraft:pale_moss_block"
    )
}

fn form(log: &str, leaf: &str) -> Option<&'static str> {
    match (
        log.strip_prefix("minecraft:")?,
        leaf.strip_prefix("minecraft:")?,
    ) {
        ("oak_log", "oak_leaves") => Some("oak"),
        ("birch_log", "birch_leaves") => Some("birch"),
        ("spruce_log", "spruce_leaves") => Some("spruce"),
        ("jungle_log", "jungle_leaves") => Some("jungle_tree_no_vine"),
        ("acacia_log", "acacia_leaves") => Some("acacia"),
        ("cherry_log", "cherry_leaves") => Some("cherry"),
        ("poplar_log", "red_poplar_leaves") => Some("red_poplar"),
        ("poplar_log", "orange_poplar_leaves") => Some("orange_poplar"),
        ("poplar_log", "yellow_poplar_leaves") => Some("yellow_poplar"),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cell {
    Wood,
    Leaf(u8),
    Clear,
    Protected,
}
use Cell::*;
fn classify(c: &mut dyn FeatureContext, p: Pos) -> Cell {
    let Some(s) = c.block(p) else {
        return Protected;
    };
    if c.is_air(s) {
        return Clear;
    }
    let m = c.metadata();
    let Ok(id) = m.name(s.block()) else {
        return Protected;
    };
    if id.ends_with("_log") {
        return Wood;
    }
    if id.ends_with("_leaves")
        && s.property(m, "persistent").ok().flatten() == Some("false")
        && s.property(m, "waterlogged").ok().flatten() != Some("true")
        && let Some(n @ 1..=6) = s
            .property(m, "distance")
            .ok()
            .flatten()
            .and_then(|d| d.parse().ok())
    {
        return Leaf(n);
    }
    if soil(id)
        || crate::tools::FIBER_GRASS_BLOCKS.contains(&id)
        || matches!(
            id,
            "minecraft:leaf_litter"
                | "minecraft:wildflowers"
                | "minecraft:pink_petals"
                | crate::tinder::BRANCH
        )
    {
        Clear
    } else {
        Protected
    }
}

// A leaf belongs exclusively to this tree only when *every* shortest path
// back to a trunk goes through this column. Keep ties and all their children.
fn crown(root: Pos, height: usize, mut read: impl FnMut(Pos) -> Cell) -> Option<BTreeSet<Pos>> {
    let trunk: BTreeSet<_> = (0..height).map(|i| up(root, i)).collect();
    for &p in &trunk {
        for q in neighbours(p) {
            if trunk.contains(&q) {
                continue;
            }
            // Reject forks (including diagonals), giants and attached blocks
            // such as bee nests, vines or the mod's shelf fungi.
            match read(q) {
                Wood => return None,
                Protected if q[1] == p[1] => return None,
                _ => {}
            }
        }
    }
    if read(up(root, height)) != Leaf(1) {
        return None;
    }
    let mut previous = trunk;
    let mut removed = BTreeSet::new();
    for d in 1..=6 {
        let parent = if d == 1 { Wood } else { Leaf(d - 1) };
        let mut layer = BTreeSet::new();
        for p in &previous {
            for q in faces(*p) {
                if read(q) != Leaf(d) || layer.contains(&q) {
                    continue;
                }
                let mut shared = false;
                for other in faces(q) {
                    let neighbor = read(other);
                    if neighbor == Protected {
                        return None;
                    }
                    if neighbor == parent && !previous.contains(&other) {
                        shared = true;
                    }
                }
                if !shared {
                    layer.insert(q);
                }
            }
        }
        if layer.is_empty() {
            break;
        }
        if removed.len() + layer.len() > 256 {
            return None;
        }
        removed.extend(&layer);
        previous = layer;
    }
    (removed.len() >= 8 && removed.contains(&up(root, height))).then_some(removed)
}

struct Trunk {
    root: Pos,
    height: usize,
    form: Option<&'static str>,
}
fn trunk(c: &mut dyn FeatureContext, x: i32, z: i32) -> Option<Trunk> {
    let y = c.height(HEIGHT, x, z)?;
    let log = c.block([x, y - 1, z])?;
    if !c.metadata().name(log.block()).ok()?.ends_with("_log")
        || log.property(c.metadata(), "axis").ok()?? != "y"
    {
        return None;
    }
    let mut bottom = y - 1;
    let below = loop {
        if y - bottom > 24 {
            return None;
        }
        let state = c.block([x, bottom - 1, z])?;
        if state != log {
            break state;
        }
        bottom -= 1;
    };
    if y - bottom < 4 || !soil(c.metadata().name(below.block()).ok()?) {
        return None;
    }
    let leaf = c.block([x, y, z])?;
    let m = c.metadata();
    let leaves = m.name(leaf.block()).ok()?;
    if !leaves.ends_with("_leaves") {
        return None;
    }
    Some(Trunk {
        root: [x, bottom, z],
        height: (y - bottom) as usize,
        form: form(m.name(log.block()).ok()?, leaves),
    })
}

impl Forest {
    fn replace(&self, c: &mut dyn FeatureContext, t: &Trunk, young: bool) -> Option<()> {
        let form = t.form?;
        let mut cache = HashMap::new();
        let foliage = crown(t.root, t.height, |p| {
            *cache.entry(p).or_insert_with(|| classify(c, p))
        })?;
        // Check the whole footprint before the first write, including leaves
        // over a chunk boundary. In WorldGenRegion acceptance is determined
        // by ensure_can_write, not by whether a state actually changed.
        if !(0..t.height)
            .map(|i| up(t.root, i))
            .chain(foliage.iter().copied())
            .all(|p| c.ensure_can_write(p))
        {
            return None;
        }
        let air = c.state(self.air);
        let (key, segments) = if young {
            (self.young, YOUNG_PARTS)
        } else {
            (self.small, SMALL_PARTS)
        };
        for i in 0..t.height {
            let state = segments.get(i).map_or(air, |part| {
                c.state_with(key, &[("form", form), ("part", part)])
            });
            c.set_block(up(t.root, i), state, flags()).then_some(())?;
        }
        for p in foliage {
            c.set_block(p, air, flags()).then_some(())?;
        }
        Some(())
    }

    fn branch(&self, c: &mut dyn FeatureContext, [x, y, z]: Pos) -> bool {
        for _ in 0..8 {
            let a = x + c.random().next_int_bound(7) - 3;
            let b = z + c.random().next_int_bound(7) - 3;
            if (a >> 4) != (x >> 4) || (b >> 4) != (z >> 4) || (a == x && b == z) {
                continue;
            }
            let Some(h) = c.height(HEIGHT, a, b) else {
                continue;
            };
            let p = [a, h, b];
            if (h - y).abs() <= 2
                && c.ensure_can_write(p)
                && c.block(p).is_some_and(|s| c.is_air(s))
                && let Some(ground) = c.block([a, h - 1, b])
                && c.metadata().name(ground.block()).is_ok_and(soil)
            {
                // Point the fork away from the trunk along the longer axis.
                let facing = if (a - x).abs() >= (b - z).abs() {
                    if a > x { "north" } else { "south" }
                } else if b > z {
                    "east"
                } else {
                    "west"
                };
                let state = c.state_with(self.branch, &[("facing", facing)]);
                return c.set_block(p, state, BlockUpdateFlags::CLIENTS);
            }
        }
        false
    }
}
impl FeatureType for Forest {
    fn place(&self, c: &mut dyn FeatureContext, [x, _, z]: Pos) -> Result<bool, FeatureError> {
        let mut changed = false;
        for a in (x & !15)..(x & !15) + 16 {
            for b in (z & !15)..(z & !15) + 16 {
                let Some(t) = trunk(c, a, b) else { continue };
                // One in ten attempts a young tree, three a small tree.
                // Unsafe candidates stay adult. Never find a substitute site.
                let roll = c.random().next_int_bound(10);
                if roll < 4 && self.replace(c, &t, roll == 0).is_some() {
                    changed = true;
                }
                if c.random().next_boolean() && self.branch(c, t.root) {
                    changed = true;
                }
            }
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROOT: Pos = [0, 0, 0];

    fn tree() -> HashMap<Pos, Cell> {
        let mut cells = HashMap::new();
        for y in 0..4 {
            cells.insert([0, y, 0], Wood);
        }
        for x in -1_i32..=1 {
            for z in -1_i32..=1 {
                cells.insert([x, 4, z], Leaf((x.abs() + z.abs() + 1) as u8));
            }
        }
        cells
    }

    fn remove(cells: &HashMap<Pos, Cell>) -> Option<BTreeSet<Pos>> {
        crown(ROOT, 4, |p| cells.get(&p).copied().unwrap_or(Clear))
    }

    #[test]
    fn only_a_straight_natural_tree_with_a_crown_is_a_candidate() {
        let cells = tree();
        assert_eq!(remove(&cells).unwrap().len(), 9);
        for (pos, cell) in [
            ([1, 0, 0], Wood),       // second column of a giant
            ([-1, 3, 1], Wood),      // branch
            ([0, 1, -1], Protected), // nest or a neighbouring structure
            ([1, 5, 0], Protected),  // attachment on the canopy
            ([0, 4, 0], Clear),
            ([0, 4, 0], Protected), // persistent or waterlogged leaf
        ] {
            let mut changed = cells.clone();
            changed.insert(pos, cell);
            assert!(remove(&changed).is_none(), "{pos:?}, {cell:?}");
        }
    }

    #[test]
    fn keep_equal_distance_leaves_and_their_descendants() {
        let mut cells = tree();
        cells.insert([1, 3, 0], Leaf(1));
        cells.insert([2, 3, 0], Leaf(2));
        cells.insert([2, 4, 0], Leaf(3));
        cells.insert([3, 3, 0], Leaf(1));
        cells.insert([4, 3, 0], Wood);
        let removed = remove(&cells).unwrap();
        assert!(removed.contains(&[1, 3, 0]));
        for p in [[2, 3, 0], [2, 4, 0], [3, 3, 0], [4, 3, 0]] {
            assert!(!removed.contains(&p), "{p:?}");
        }
    }

    #[test]
    fn matching_logs_and_leaves_keep_their_species() {
        assert_eq!(
            form("minecraft:poplar_log", "minecraft:red_poplar_leaves"),
            Some("red_poplar")
        );
        assert_eq!(form("minecraft:oak_log", "minecraft:birch_leaves"), None);
        assert_eq!(
            form("minecraft:dark_oak_log", "minecraft:dark_oak_leaves"),
            None
        );
        assert_eq!(form("other:oak_log", "minecraft:oak_leaves"), None);
    }
}
