//! Every procedural structure by name, with the box it may draw in.
use super::sculptor::{Bounds, Sculptor};
use super::theme::Theme;
use super::{cities, lairs, relics, towns, villages};

pub struct Layout {
    pub name: &'static str,
    pub radius: i32,
    pub below: i32,
    pub above: i32,
    /// How far from the centre the ground has to be solid; 0: it brings its own ground.
    pub footprint: i32,
    pub build: fn(&mut Sculptor, i32, i32, i32, &'static Theme),
}
const fn layout(
    name: &'static str,
    [radius, below, above, footprint]: [i32; 4],
    build: fn(&mut Sculptor, i32, i32, i32, &'static Theme),
) -> Layout {
    Layout { name, radius, below, above, footprint, build }
}
pub static LAYOUTS: [Layout; 33] = [
    layout("city", [36, 14, 64, 14], cities::city),
    layout("great_city", [60, 34, 104, 0], cities::great_city),
    layout("village", [30, 8, 22, 16], villages::village),
    layout("observatory", [10, 6, 24, 7], relics::observatory),
    layout("greenhouse", [10, 4, 14, 7], relics::greenhouse),
    layout("crypt", [10, 16, 10, 6], relics::crypt),
    layout("forge", [10, 4, 16, 7], relics::forge),
    layout("frost_temple", [12, 6, 18, 9], relics::frost_temple),
    layout("amber_hive", [10, 4, 18, 7], relics::amber_hive),
    layout("ember_altar", [10, 4, 12, 7], relics::ember_altar),
    layout("shipwreck", [13, 8, 16, 8], relics::shipwreck),
    layout("watchtower", [6, 4, 20, 4], relics::watchtower),
    layout("dawn_gate", [8, 4, 14, 6], relics::dawn_gate),
    layout("dawn_palace", [32, 6, 44, 16], relics::dawn_palace),
    layout("dawn_ruins", [10, 4, 10, 6], relics::dawn_ruins),
    layout("ruin", [4, 4, 8, 4], relics::ruin),
    layout("hamlet", [15, 6, 10, 10], villages::hamlet),
    layout("chasm", lairs::CHASM, lairs::chasm),
    layout("citadel", lairs::CITADEL, lairs::citadel),
    layout("sanctuary", lairs::SANCTUARY, lairs::sanctuary),
    layout("aurora_nest", lairs::SPIRE, lairs::aurora_nest),
    layout("void_nest", lairs::COLOSSEUM, lairs::void_nest),
    layout("obsidian_nest", lairs::VOLCANO, lairs::obsidian_nest),
    layout("town", [39, 28, 37, 8], towns::centre),
    layout("town_homes", [25, 20, 37, 0], towns::homes_district),
    layout("town_market", [25, 20, 37, 0], towns::market),
    layout("town_farm", [25, 20, 37, 0], towns::farm),
    layout("town_forge", [25, 20, 37, 0], towns::forge),
    layout("town_towers", [25, 20, 37, 0], towns::towers),
    layout("town_docks", [25, 20, 37, 0], towns::docks),
    layout("town_library", [25, 20, 37, 0], towns::library),
    layout("town_theatre", [25, 20, 37, 0], towns::theatre),
    // Its box is `towns::bridge_bounds`; this one is what the tests below draw in.
    layout("town_bridge", [40, 8, 14, 0], towns::bridge),
];
impl Layout {
    pub fn bounds(&self, [x, y, z]: [i32; 3]) -> Bounds {
        let r = self.radius;
        Bounds { min: [x - r, y - self.below, z - r], max: [x + r, y + self.above, z + r] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::sculptor::{B, Canvas, Dir, Spawn};
    use crate::world::theme::THEMES;
    use std::collections::BTreeMap;

    /// Records what a layout draws. A position may be written many times: the last one wins.
    #[derive(Default, PartialEq, Debug)]
    struct Paper {
        blocks: BTreeMap<[i32; 3], B>,
        things: BTreeMap<[i32; 3], String>,
    }
    impl Canvas for Paper {
        fn set(&mut self, at: [i32; 3], block: B) {
            self.blocks.insert(at, block);
        }
        fn is_air(&mut self, at: [i32; 3]) -> bool {
            self.blocks.get(&at).is_none_or(|b| *b == "minecraft:air")
        }
        fn chest(&mut self, at: [i32; 3], facing: Dir, loot: &'static str, seed: i64) {
            self.blocks.insert(at, "minecraft:chest");
            self.things.insert(at, format!("{loot} {facing:?} {seed}"));
        }
        fn spawn(&mut self, at: [i32; 3], what: Spawn, yaw: f32) {
            self.things.insert(at, format!("{what:?} {yaw}"));
        }
    }
    const CENTER: [i32; 3] = [-23, 64, 41];
    const EVERYWHERE: Bounds = Bounds { min: [-4096; 3], max: [4096; 3] };

    fn draw(layout: &Layout, theme: &'static Theme, seed: i64, clip: Bounds, paper: &mut Paper) {
        let [x, y, z] = CENTER;
        let mut sculptor = Sculptor::new(paper, clip, seed);
        sculptor.toward = if layout.name == "town" { CENTER } else { [x + 32, y + 7, z - 19] };
        (layout.build)(&mut sculptor, x, y, z, theme);
    }

    /// The game asks for one chunk at a time, in any order: together they must be the whole.
    #[test]
    fn chunks_drawn_apart_make_the_same_structure() {
        for layout in &LAYOUTS {
            let theme = &THEMES[0];
            let mut whole = Paper::default();
            draw(layout, theme, 77, EVERYWHERE, &mut whole);
            let (b, mut parts) = (layout.bounds(CENTER), Paper::default());
            for cx in b.min[0].div_euclid(16)..=b.max[0].div_euclid(16) {
                for cz in b.min[2].div_euclid(16)..=b.max[2].div_euclid(16) {
                    let clip = Bounds { min: [cx * 16, b.min[1], cz * 16], max: [cx * 16 + 15, b.max[1], cz * 16 + 15] };
                    draw(layout, theme, 77, clip, &mut parts);
                }
            }
            // Equal only if nothing was drawn outside the box either.
            assert!(whole == parts, "{} differs when drawn by chunk", layout.name);
        }
    }

    #[test]
    fn every_chest_and_mob_has_its_place() {
        let mut wrong = std::collections::BTreeSet::new();
        for layout in &LAYOUTS {
            for seed in 0..8 {
                let mut paper = Paper::default();
                draw(layout, &THEMES[0], seed, EVERYWHERE, &mut paper);
                for (at, what) in &paper.things {
                    let block = paper.blocks.get(at).copied().unwrap_or("minecraft:air");
                    let fits = if what.starts_with("chests/") {
                        block == "minecraft:chest"
                    } else {
                        ["minecraft:air", "chorus_grass", "amber_bloom"].contains(&block)
                    };
                    if !fits {
                        let offset: [i32; 3] = std::array::from_fn(|i| at[i] - CENTER[i]);
                        wrong.insert(format!("{}: {} at {offset:?} is inside {block}", layout.name, what.split(' ').next().unwrap()));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Everywhere a player gets on foot from `start`: steps and jumps of one block, falls of three, ladders.
    fn walk(paper: &Paper, bounds: Bounds, start: [i32; 3]) -> std::collections::HashSet<[i32; 3]> {
        let block = |[x, y, z]: [i32; 3]| paper.blocks.get(&[x, y, z]).copied().unwrap_or("minecraft:air");
        let slab = |at| block(at) == "polished_end_stone_slab" || block(at).starts_with("builder_brick_stairs");
        let ladder = |at| block(at).starts_with("minecraft:ladder");
        let thin = |at| ["minecraft:air", "chorus_grass"].contains(&block(at)) || ladder(at);
        let fits = |[x, y, z]: [i32; 3]| {
            let floor = [x, y - 1, z];
            (thin([x, y, z]) || slab([x, y, z]))
                && thin([x, y + 1, z])
                && (slab([x, y, z])
                    || ladder([x, y, z])
                    || ladder(floor)
                    || !(thin(floor) || slab(floor) || block(floor) == "minecraft:lava"))
        };
        let (mut seen, mut next) = (std::collections::HashSet::from([start]), vec![start]);
        while let Some([x, y, z]) = next.pop() {
            let mut to = vec![];
            if ladder([x, y, z]) {
                to.push([x, y + 1, z]);
            }
            to.push([x, y - 1, z]);
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                if thin([x, y + 2, z]) {
                    to.push([x + dx, y + 1, z + dz]);
                }
                if thin([x + dx, y + 1, z + dz]) {
                    to.push([x + dx, y, z + dz]);
                    // Down as far as the way is open.
                    to.extend((1..4).take_while(|d| thin([x + dx, y + 1 - d, z + dz])).map(|d| [x + dx, y - d, z + dz]));
                }
                // Over a gap of one block, at the same height.
                if [y, y + 1, y + 2].iter().all(|&h| thin([x + dx, h, z + dz])) && thin([x, y + 2, z]) {
                    to.push([x + 2 * dx, y, z + 2 * dz]);
                    to.push([x + 2 * dx, y + 1, z + 2 * dz]);
                }
            }
            for at in to {
                if bounds.contains(at) && fits(at) && seen.insert(at) {
                    next.push(at);
                }
            }
        }
        seen
    }

    /// From outside, every chest of a lair can be walked to; one of them always lies in the boss's arena.
    #[test]
    fn a_lair_can_be_walked_from_its_gate_to_its_boss() {
        let gates = [
            ("chasm", [59, 1, 0]),
            ("citadel", [-65, 1, 0]),
            ("sanctuary", [43, 0, 3]),
            ("aurora_nest", [27, 1, 4]),
            ("void_nest", [59, 1, 0]),
            ("obsidian_nest", [-61, 1, 0]),
        ];
        let mut lost = vec![];
        for (name, gate) in gates {
            let layout = LAYOUTS.iter().find(|l| l.name == name).unwrap();
            for seed in 0..3 {
                let mut paper = Paper::default();
                draw(layout, &THEMES[2], seed, EVERYWHERE, &mut paper);
                let been = walk(&paper, layout.bounds(CENTER), std::array::from_fn(|i| CENTER[i] + gate[i]));
                let chests: Vec<_> = paper.things.iter().filter(|(_, what)| what.starts_with("chests/")).collect();
                assert!(chests.len() >= 5, "{name} has {} chests", chests.len());
                for (at, what) in chests {
                    let beside = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|(dx, dz)| (-1..=1).any(|dy| been.contains(&[at[0] + dx, at[1] + dy, at[2] + dz])));
                    if !beside {
                        lost.push(format!(
                            "{name} {seed}: {} at {:?} ({} places reached)",
                            what.split(' ').next().unwrap(),
                            [0, 1, 2].map(|i| at[i] - CENTER[i]),
                            been.len()
                        ));
                    }
                }
            }
        }
        assert!(lost.is_empty(), "{lost:#?}");
    }

    #[test]
    fn every_block_is_known_to_the_palette() {
        for layout in &LAYOUTS {
            for theme in &THEMES {
                for seed in 0..3 {
                    let mut paper = Paper::default();
                    draw(layout, theme, seed, EVERYWHERE, &mut paper);
                    for block in paper.blocks.values() {
                        let name = block.split('[').next().unwrap();
                        assert!(crate::world::BLOCKS.contains(&name), "{name} is missing from BLOCKS");
                    }
                }
            }
        }
    }
}
