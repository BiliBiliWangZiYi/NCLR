//! The village's blocks as a pure function of the ground's height around the
//! world spawn, so it can be tested without a world. Later entries for the
//! same position replace earlier ones.
use std::collections::{HashMap, HashSet};

pub type Pos = [i32; 3];

/// One block to set. A `soft` one (snow, the extra spruces) only replaces air,
/// so it never covers a player's or the terrain's own blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub pos: Pos,
    pub state: &'static str,
    pub soft: bool,
}

/// How far the snow reaches from the spawn.
pub const RADIUS: i32 = 64;
/// Half the plaza's side.
const PLAZA: i32 = 11;
const AIR: &str = "minecraft:air";
const LEAVES: &str = "minecraft:spruce_leaves[persistent=true]";
const LOG: &str = "minecraft:spruce_log";
const PLANKS: &str = "minecraft:spruce_planks";
const SNOW: &str = "minecraft:snow";
const HANGING_LANTERN: &str = "minecraft:lantern[hanging=true]";

#[derive(Clone, Copy)]
enum Front {
    South,
    East,
    West,
}

impl Front {
    /// A house's local `(lx, lz)` (door on the local `-z` side) in world offsets.
    fn rotate(self, lx: i32, lz: i32) -> (i32, i32) {
        match self {
            Front::South => (-lx, -lz),
            Front::East => (-lz, lx),
            Front::West => (lz, -lx),
        }
    }

    fn door(self, upper: bool) -> &'static str {
        match (self, upper) {
            (Front::South, false) => "minecraft:spruce_door[facing=south,half=lower]",
            (Front::South, true) => "minecraft:spruce_door[facing=south,half=upper]",
            (Front::East, false) => "minecraft:spruce_door[facing=east,half=lower]",
            (Front::East, true) => "minecraft:spruce_door[facing=east,half=upper]",
            (Front::West, false) => "minecraft:spruce_door[facing=west,half=lower]",
            (Front::West, true) => "minecraft:spruce_door[facing=west,half=upper]",
        }
    }
}

/// A small, stable hash for the decorations' choices.
fn hash(a: i32, b: i32, c: i32) -> u32 {
    let mut h = (a as u32).wrapping_mul(0x9E37_79B1)
        ^ (b as u32).wrapping_mul(0x85EB_CA77)
        ^ (c as u32).wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^ (h >> 13)
}

struct Plan<'a> {
    out: Vec<Placed>,
    index: HashMap<Pos, usize>,
    taken: HashSet<(i32, i32)>,
    ground: &'a dyn Fn(i32, i32) -> i32,
}

impl Plan<'_> {
    fn put(&mut self, pos: Pos, state: &'static str, soft: bool) {
        let placed = Placed { pos, state, soft };
        match self.index.get(&pos) {
            Some(&i) => self.out[i] = placed,
            None => {
                self.index.insert(pos, self.out.len());
                self.out.push(placed);
            }
        }
    }

    fn hard(&mut self, x: i32, y: i32, z: i32, state: &'static str) {
        self.put([x, y, z], state, false);
    }

    fn g(&self, x: i32, z: i32) -> i32 {
        (self.ground)(x, z)
    }

    /// Fills under `top` down to the ground with `fill`, and clears the
    /// terrain above `top` up to `clear_to` (at least the ground's height).
    fn level_column(&mut self, x: i32, z: i32, top: i32, fill: &'static str, clear_to: i32) {
        let g = self.g(x, z);
        for y in g + 1..top {
            self.hard(x, y, z, fill);
        }
        for y in top + 1..=clear_to.max(g) {
            self.hard(x, y, z, AIR);
        }
        self.taken.insert((x, z));
    }

    fn plaza(&mut self, sx: i32, sz: i32, y0: i32) {
        for dx in -PLAZA..=PLAZA {
            for dz in -PLAZA..=PLAZA {
                let (x, z) = (sx + dx, sz + dz);
                self.level_column(x, z, y0, "minecraft:cobblestone", y0 + 5);
                let top = if dx.abs().max(dz.abs()) == PLAZA {
                    "minecraft:stone_bricks"
                } else if (dx + dz).rem_euclid(2) == 0 {
                    "minecraft:cobblestone"
                } else {
                    "minecraft:polished_andesite"
                };
                self.hard(x, y0, z, top);
            }
        }
        // Light garlands: spruce posts round the plaza, each crowned with a
        // froglight or a lantern, in turn.
        let lights = [
            "minecraft:pearlescent_froglight",
            "minecraft:verdant_froglight",
            "minecraft:ochre_froglight",
            "minecraft:sea_lantern",
        ];
        let mut n = 0;
        for dx in -PLAZA..=PLAZA {
            for dz in -PLAZA..=PLAZA {
                if dx.abs().max(dz.abs()) != PLAZA || (dx + dz).rem_euclid(4) != 0 {
                    continue;
                }
                let (x, z) = (sx + dx, sz + dz);
                for y in y0 + 1..=y0 + 2 {
                    self.hard(x, y, z, "minecraft:spruce_fence");
                }
                self.hard(x, y0 + 3, z, lights[n % lights.len()]);
                self.hard(x, y0 + 4, z, "minecraft:lantern");
                n += 1;
            }
        }
    }

    /// The big decorated spruce in the middle of the plaza, gifts at its foot.
    fn christmas_tree(&mut self, sx: i32, sz: i32, y0: i32) {
        const TRUNK: i32 = 16;
        for y in y0 + 1..=y0 + TRUNK {
            self.hard(sx, y, sz, LOG);
        }
        for h in 0..=13 {
            let mut r = 5 - h * 5 / 13;
            if h % 3 == 2 && r > 1 {
                r -= 1;
            }
            let y = y0 + 3 + h;
            for dx in -r..=r {
                for dz in -r..=r {
                    let d2 = dx * dx + dz * dz;
                    if (dx, dz) == (0, 0) || d2 > r * r + r {
                        continue;
                    }
                    let edge = d2 > (r - 1) * (r - 1);
                    let state = match (edge, hash(dx, y, dz) % 9) {
                        (true, 0) => "minecraft:red_wool",
                        (true, 1) => "minecraft:yellow_wool",
                        (true, 2) if h % 3 == 0 => "minecraft:lantern",
                        _ => LEAVES,
                    };
                    self.hard(sx + dx, y, sz + dz, state);
                }
            }
        }
        // The star: glowstone heart, gold arms and tip.
        let top = y0 + TRUNK + 1;
        self.hard(sx, top, sz, "minecraft:glowstone");
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            self.hard(sx + dx, top, sz + dz, "minecraft:gold_block");
        }
        self.hard(sx, top + 1, sz, "minecraft:gold_block");
        let gifts: [(i32, i32, &str, i32); 8] = [
            (3, 1, "minecraft:red_wool", 2),
            (-3, 2, "minecraft:lime_wool", 1),
            (2, -3, "minecraft:light_blue_wool", 1),
            (-2, -3, "minecraft:purple_wool", 2),
            (1, 3, "minecraft:white_wool", 1),
            (-3, -1, "minecraft:magenta_wool", 1),
            (3, -2, "minecraft:yellow_wool", 1),
            (-1, 3, "minecraft:red_concrete", 1),
        ];
        for (dx, dz, state, height) in gifts {
            for y in 1..=height {
                self.hard(sx + dx, y0 + y, sz + dz, state);
            }
        }
    }

    /// A spruce chalet with its door towards the plaza.
    fn chalet(&mut self, cx: i32, cz: i32, front: Front) {
        let b = self.g(cx, cz);
        let at = |lx: i32, lz: i32| {
            let (dx, dz) = front.rotate(lx, lz);
            (cx + dx, cz + dz)
        };
        for lx in -4i32..=4 {
            for lz in -4..=4 {
                let (x, z) = at(lx, lz);
                self.level_column(x, z, b, "minecraft:cobblestone", b + 3);
                let floor = if lx.abs().max(lz.abs()) == 4 {
                    "minecraft:cobblestone"
                } else {
                    PLANKS
                };
                self.hard(x, b, z, floor);
            }
        }
        for lx in -3i32..=3 {
            for lz in -3..=3 {
                let (x, z) = at(lx, lz);
                let wall = lx.abs() == 3 || lz.abs() == 3;
                for y in b + 1..=b + 3 {
                    let state = if !wall {
                        AIR
                    } else if lx.abs() == 3 && lz.abs() == 3 {
                        LOG
                    } else if (lx, lz) == (0, -3) && y == b + 1 {
                        front.door(false)
                    } else if (lx, lz) == (0, -3) && y == b + 2 {
                        front.door(true)
                    } else if y == b + 2
                        && matches!((lx, lz), (2, -3) | (-2, -3) | (3, 0) | (-3, 0) | (0, 3))
                    {
                        "minecraft:glass"
                    } else {
                        PLANKS
                    };
                    self.hard(x, y, z, state);
                }
            }
        }
        // A stepped roof, two rings thick per layer so it meets the walls.
        for k in 0..=3 {
            for lx in -4i32..=4 {
                for lz in -4i32..=4 {
                    let ring = lx.abs().max(lz.abs());
                    if ring == 4 - k || ring == 3 - k {
                        let (x, z) = at(lx, lz);
                        self.hard(x, b + 4 + k, z, PLANKS);
                    }
                }
            }
        }
        for lx in -4i32..=4 {
            for lz in -4i32..=4 {
                let ring = lx.abs().max(lz.abs());
                let roof_top = if ring == 4 { b + 4 } else { b + 7 - ring };
                let (x, z) = at(lx, lz);
                self.put([x, roof_top + 1, z], SNOW, true);
            }
        }
        // Brick chimney from the hearth through the roof, a campfire on top.
        let (hx, hz) = at(2, 2);
        for y in b + 1..=b + 8 {
            self.hard(hx, y, hz, "minecraft:bricks");
        }
        self.hard(hx, b + 9, hz, "minecraft:campfire");
        let (lx, lz) = at(0, -4);
        self.hard(lx, b + 3, lz, HANGING_LANTERN);
        let (ix, iz) = at(-2, 2);
        self.hard(ix, b + 1, iz, "minecraft:lantern");
        let (rx, rz) = at(0, 0);
        self.hard(rx, b + 1, rz, "minecraft:red_carpet");
    }

    /// A stone platform with a shelter, a bench and a sign; the track bed
    /// south of it is left for the players' rails.
    fn station(&mut self, cx: i32, cz: i32) {
        let b = self.g(cx, cz) + 1;
        for dx in -8..=8 {
            for dz in -2..=4 {
                let (x, z) = (cx + dx, cz + dz);
                if dz <= 2 {
                    self.level_column(x, z, b, "minecraft:stone_bricks", b + 4);
                    let top = if dz == 2 {
                        "minecraft:smooth_stone"
                    } else {
                        "minecraft:stone_bricks"
                    };
                    self.hard(x, b, z, top);
                } else {
                    self.level_column(x, z, b - 1, "minecraft:stone_bricks", b + 3);
                    self.hard(x, b - 1, z, "minecraft:gravel");
                }
            }
        }
        for (dx, dz) in [(-3, -2), (3, -2), (-3, 1), (3, 1)] {
            for y in b + 1..=b + 3 {
                self.hard(cx + dx, y, cz + dz, "minecraft:spruce_fence");
            }
        }
        for dx in -2i32..=2 {
            for y in b + 1..=b + 3 {
                let state = if y == b + 2 && dx.abs() <= 1 {
                    "minecraft:glass"
                } else {
                    PLANKS
                };
                self.hard(cx + dx, y, cz - 2, state);
            }
        }
        for dx in -4..=4 {
            for dz in -3..=2 {
                self.hard(cx + dx, b + 4, cz + dz, PLANKS);
                self.put([cx + dx, b + 5, cz + dz], SNOW, true);
            }
        }
        for dx in -1..=1 {
            self.hard(
                cx + dx,
                b + 1,
                cz - 1,
                "minecraft:spruce_stairs[facing=north]",
            );
        }
        self.hard(cx, b + 3, cz, HANGING_LANTERN);
        self.hard(cx + 6, b + 1, cz, "minecraft:spruce_sign[rotation=0]");
    }

    /// A cobbled path from the plaza to the station, lit by lantern posts.
    fn path(&mut self, sx: i32, z_from: i32, z_to: i32) {
        for z in z_from..=z_to {
            for x in sx - 1..=sx + 1 {
                let g = self.g(x, z);
                self.hard(x, g, z, "minecraft:cobblestone");
                self.hard(x, g + 1, z, AIR);
                self.taken.insert((x, z));
            }
            if (z - z_from) % 6 == 3 {
                let g = self.g(sx + 2, z);
                self.hard(sx + 2, g + 1, z, "minecraft:spruce_fence");
                self.hard(sx + 2, g + 2, z, "minecraft:lantern");
                self.taken.insert((sx + 2, z));
            }
        }
    }

    fn snow(&mut self, sx: i32, sz: i32) {
        for dx in -RADIUS..=RADIUS {
            for dz in -RADIUS..=RADIUS {
                let (x, z) = (sx + dx, sz + dz);
                if dx * dx + dz * dz > RADIUS * RADIUS || self.taken.contains(&(x, z)) {
                    continue;
                }
                let g = self.g(x, z);
                self.put([x, g + 1, z], SNOW, true);
            }
        }
    }

    fn near_taken(&self, x: i32, z: i32, margin: i32) -> bool {
        (-margin..=margin)
            .any(|dx| (-margin..=margin).any(|dz| self.taken.contains(&(x + dx, z + dz))))
    }

    /// A few extra spruces scattered in the snow, away from the buildings.
    fn spruces(&mut self, sx: i32, sz: i32) {
        for dx in (-RADIUS + 4..=RADIUS - 4).step_by(7) {
            for dz in (-RADIUS + 4..=RADIUS - 4).step_by(7) {
                let d2 = dx * dx + dz * dz;
                let (x, z) = (
                    sx + dx + (hash(dx, 0, dz) % 3) as i32 - 1,
                    sz + dz + (hash(dz, 1, dx) % 3) as i32 - 1,
                );
                if !(26 * 26..=58 * 58).contains(&d2)
                    || hash(dx, 7, dz) % 3 != 0
                    || self.near_taken(x, z, 4)
                {
                    continue;
                }
                let g = self.g(x, z);
                let height = 6 + (hash(x, 3, z) % 3) as i32;
                for y in g + 1..=g + height {
                    self.put([x, y, z], LOG, true);
                }
                for h in 2..=height {
                    let r = if h == height {
                        0
                    } else if (height - h) % 2 == 0 {
                        1
                    } else {
                        2
                    };
                    for lx in -r..=r {
                        for lz in -r..=r {
                            if (lx, lz) != (0, 0) && lx * lx + lz * lz <= r * r + 1 {
                                self.put([x + lx, g + h, z + lz], LEAVES, true);
                            }
                        }
                    }
                }
                self.put([x, g + height + 1, z], LEAVES, true);
            }
        }
    }
}

/// The chalets, from the spawn.
const CHALETS: [(i32, i32, Front); 5] = [
    (0, -22, Front::South),
    (22, 0, Front::West),
    (-22, 0, Front::East),
    (18, -19, Front::South),
    (-18, -19, Front::South),
];

/// Who lives in the first chalets: a village needs three people to have
/// visitors, jobs and guards.
const PROFESSIONS: [&str; 4] = ["farmer", "librarian", "fletcher", "shepherd"];

/// The villagers' professions and the block their feet are in, on the carpet
/// in the middle of their chalet.
pub fn villagers(
    ground: impl Fn(i32, i32) -> i32,
    (sx, sz): (i32, i32),
) -> Vec<(&'static str, Pos)> {
    PROFESSIONS
        .into_iter()
        .zip(CHALETS)
        .map(|(profession, (dx, dz, _))| {
            let (x, z) = (sx + dx, sz + dz);
            (profession, [x, ground(x, z) + 1, z])
        })
        .collect()
}

/// Every block of the village centred on `spawn` (x, z). `ground(x, z)` is the
/// height of the column's top solid block.
pub fn village_blocks(ground: impl Fn(i32, i32) -> i32, spawn: (i32, i32)) -> Vec<Placed> {
    let (sx, sz) = spawn;
    let mut plan = Plan {
        out: Vec::new(),
        index: HashMap::new(),
        taken: HashSet::new(),
        ground: &ground,
    };
    let y0 = plan.g(sx, sz);
    plan.plaza(sx, sz, y0);
    plan.christmas_tree(sx, sz, y0);
    for (dx, dz, front) in CHALETS {
        plan.chalet(sx + dx, sz + dz, front);
    }
    plan.path(sx, sz + PLAZA + 1, sz + 37);
    plan.station(sx, sz + 40);
    plan.snow(sx, sz);
    plan.spruces(sx, sz);
    plan.out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(_: i32, _: i32) -> i32 {
        64
    }

    #[test]
    fn the_tree_is_tall_and_the_chalets_have_doors() {
        let blocks = village_blocks(flat, (100, -40));
        let column: Vec<i32> = blocks
            .iter()
            .filter(|b| b.pos[0] == 100 && b.pos[2] == -40 && b.pos[1] > 64 && b.state != AIR)
            .map(|b| b.pos[1])
            .collect();
        let (low, high) = (column.iter().min().unwrap(), column.iter().max().unwrap());
        assert!(
            high - low + 1 >= 15,
            "tree is {} blocks tall",
            high - low + 1
        );
        assert!(
            blocks
                .iter()
                .any(|b| b.pos == [100, *high, -40] && b.state == "minecraft:gold_block")
        );
        let doors = blocks
            .iter()
            .filter(|b| {
                b.state.starts_with("minecraft:spruce_door") && b.state.contains("half=lower")
            })
            .count();
        assert!(doors >= 4, "{doors} doors");
    }

    #[test]
    fn every_villager_stands_inside_a_chalet() {
        let slope = |x: i32, _: i32| 64 + x.div_euclid(4);
        let blocks = village_blocks(slope, (100, -40));
        let state = |pos: Pos| blocks.iter().find(|b| b.pos == pos).map(|b| b.state);
        let villagers = villagers(slope, (100, -40));
        assert!(villagers.len() >= 3);
        for (_, [x, y, z]) in villagers {
            assert_eq!(state([x, y - 1, z]), Some(PLANKS));
            assert_eq!(state([x, y, z]), Some("minecraft:red_carpet"));
            assert_eq!(state([x, y + 1, z]), Some(AIR));
        }
    }

    #[test]
    fn no_rails_anywhere() {
        let blocks = village_blocks(flat, (0, 0));
        assert!(!blocks.is_empty());
        assert!(blocks.iter().all(|b| !b.state.contains("rail")));
    }

    #[test]
    fn blocks_follow_the_ground() {
        // A slope rising one block every four eastward.
        let slope = |x: i32, _z: i32| 70 + x.div_euclid(4);
        let blocks = village_blocks(slope, (0, 0));
        let snow: Vec<_> = blocks
            .iter()
            .filter(|b| b.state == SNOW && b.pos[0].abs() > 40)
            .collect();
        assert!(snow.len() > 100);
        assert!(
            snow.iter()
                .all(|b| b.pos[1] == slope(b.pos[0], b.pos[2]) + 1)
        );
        // The east chalet's floor sits on its own ground, not the plaza's.
        assert!(
            blocks
                .iter()
                .any(|b| b.pos == [22, slope(22, 0), 0] && b.state == PLANKS)
        );
        let raised = village_blocks(|_, _| 100, (0, 0));
        let low = village_blocks(flat, (0, 0));
        let star = |v: &[Placed]| {
            v.iter()
                .find(|b| b.pos[0] == 0 && b.pos[2] == 0 && b.state == "minecraft:glowstone")
                .unwrap()
                .pos[1]
        };
        assert_eq!(star(&raised) - star(&low), 36);
    }
}
