//! Half blocks: a block, its slab and its stairs, and which of their states looks most like eight
//! small cubes.
use crate::world::states::States;

/// The bit of a small cube: x, y, z are 0 or 1.
pub fn bit(x: i32, y: i32, z: i32) -> u8 {
    1 << (y << 2 | z << 1 | x)
}
pub struct Fine {
    /// The best state for each set of small cubes; None is air.
    best: Vec<Option<u32>>,
    /// The best one has just these cubes.
    exact: Vec<bool>,
    /// Each set of small cubes there is a state of, with that state; nothing first.
    pub sets: Vec<(u8, Option<u32>)>,
}
/// The small cubes of a slab, a stair or a full block.
pub fn cubes(states: &States, s: u32) -> Option<u8> {
    let get = |k| states.get(s, k);
    let (low, high) = (0x0f, 0xf0);
    match (get("type"), get("half"), get("facing")) {
        (Some("bottom"), None, None) => Some(low),
        (Some("top"), None, None) => Some(high),
        (Some("double"), None, None) => Some(0xff),
        (None, Some(half), Some(facing)) => {
            let ahead: [i32; 2] = match facing {
                "east" => [1, 0],
                "west" => [-1, 0],
                "south" => [0, 1],
                "north" => [0, -1],
                _ => return None,
            };
            let left = [ahead[1], -ahead[0]];
            let on = |x: i32, z: i32, d: [i32; 2]| (x * 2 - 1) * d[0] + (z * 2 - 1) * d[1] > 0;
            let shape = get("shape").unwrap_or("straight");
            let y = i32::from(half == "bottom");
            let mut all = if half == "bottom" { low } else { high };
            for (x, z) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (a, l) = (on(x, z, ahead), on(x, z, left));
                let step = match shape {
                    "outer_left" => a && l,
                    "outer_right" => a && !l,
                    "inner_left" => a || l,
                    "inner_right" => a || !l,
                    _ => a,
                };
                if step {
                    all |= bit(x, y, z);
                }
            }
            Some(all)
        }
        _ => None,
    }
}
impl Fine {
    /// None if the block has neither slab nor stairs.
    pub fn of(states: &States, state: u32) -> Option<Self> {
        let id = states.of(state)?.id.strip_prefix("minecraft:")?;
        let stem = id.strip_suffix("_planks").or_else(|| id.strip_suffix("_block")).unwrap_or(id);
        let stem = stem.strip_suffix("_slab").or_else(|| stem.strip_suffix("_stairs")).unwrap_or(stem);
        // stone_bricks: stone_brick_stairs.
        let one = stem.strip_suffix('s').unwrap_or(stem);
        let find = |what: &str| [stem, one].iter().find_map(|n| states.block(&format!("{n}_{what}")));
        let (slab, stairs) = (find("slab"), find("stairs"));
        let mut all: Vec<(u8, u32)> = [slab, stairs].into_iter().flatten().flat_map(|b| &b.states).filter(|s| states.get(**s, "waterlogged") != Some("true")).filter_map(|s| Some((cubes(states, *s)?, *s))).collect();
        if all.is_empty() {
            return None;
        }
        // The block itself, if it is a whole one; a slab or stair has its block looked up.
        let full = if stem == id || !id.ends_with("_slab") && !id.ends_with("_stairs") { Some(state) } else { [stem.to_owned(), format!("{stem}s"), format!("{stem}_planks"), format!("{stem}_block")].iter().find_map(|n| states.block(n)).map(|b| b.default) };
        all.retain(|c| c.0 != 0xff);
        all.extend(full.map(|f| (0xff, f)));
        let best = (0..=255u8)
            .map(|want| {
                let near = all.iter().map(|(c, s)| ((c ^ want).count_ones() * 2 + u32::from(c & !want != 0), *s)).min_by_key(|c| c.0)?;
                (near.0 < want.count_ones() * 2).then_some(near.1)
            })
            .collect();
        let exact = (0..=255u8).map(|want| want == 0 || all.iter().any(|c| c.0 == want)).collect();
        let mut sets: Vec<(u8, Option<u32>)> = vec![(0, None)];
        for (c, s) in &all {
            if !sets.iter().any(|a| a.0 == *c) {
                sets.push((*c, Some(*s)));
            }
        }
        Some(Self { best, exact, sets })
    }
    pub fn state(&self, cubes: u8) -> Option<u32> {
        self.best[usize::from(cubes)]
    }
    /// Slabs and stairs only where they fit: elsewhere a whole block if `most` of it is there.
    /// An upright side in the middle of blocks would get teeth of stairs otherwise.
    pub fn even(&self, cubes: u8, most: bool) -> Option<u32> {
        if self.exact[usize::from(cubes)] {
            self.state(cubes)
        } else if most {
            self.state(0xff)
        } else {
            None
        }
    }
}

/// A small cube outside of the shape. It costs less than one inside is worth, so that a thin line
/// between two rows of blocks is drawn rather than left out.
const OUT: f32 = 0.6;
/// Blocks a shape covers in part, each made of the state that fits: as much of the shape as can be,
/// with sides as short as can be. A side that runs through the middle of blocks has no state that
/// fits; block by block it would get teeth, together its blocks choose alike.
pub struct Smooth {
    size: [usize; 3],
    /// For every small cube of a block: what it costs to be there; below 0 it is wanted.
    pub cost: Vec<[f32; 8]>,
    cubes: Vec<u8>,
}
impl Smooth {
    /// What a small cube costs of which `part` is covered; from `least` on it is wanted.
    pub fn price(part: f32, least: f32) -> f32 {
        if part < least { OUT * (1.0 - part / least) } else { (least - part) / (1.0 - least).max(0.01) }
    }
    pub fn new(size: [i32; 3]) -> Self {
        let size = size.map(|v| v.max(1) as usize);
        let n = size.iter().product();
        Self { size, cost: vec![[OUT; 8]; n], cubes: vec![0; n] }
    }
    pub fn at(&self, x: usize, y: usize, z: usize) -> usize {
        (y * self.size[2] + z) * self.size[0] + x
    }
    /// The states; `sets` are those of a block, and `flat` is the way the shape is the same all
    /// through: its front and back count as no sides.
    pub fn settle<'a>(mut self, sets: impl Fn(usize) -> &'a [(u8, Option<u32>)], flat: Option<usize>) -> Vec<Option<u32>> {
        /// What a side of a small cube costs, against a whole one covered or not.
        const SIDE: f32 = 0.2;
        /// What a single small cube costs that stands out of a side, or is missing in one.
        const TOOTH: f32 = 1.0;
        let price = |cost: &[f32; 8], c: u8| (0..8).filter(|i| c >> i & 1 == 1).map(|i| cost[i]).sum::<f32>();
        let step = [1, self.size[0] * self.size[2], self.size[0]];
        // The cubes of a block at its low side of an axis.
        let low = [0b0101_0101u8, 0b0000_1111, 0b0011_0011];
        let shift = [1, 4, 2];
        let mut now = vec![None; self.cubes.len()];
        for i in 0..self.cubes.len() {
            if self.cost[i].iter().all(|c| *c >= OUT) {
                continue;
            }
            // Whole blocks and slabs first: stairs come where they make a line smoother, not where a
            // straight one happens to run through the middle of blocks.
            let plain = |c: u8| [0, 0xff, 0x0f, 0xf0].contains(&c);
            let best = sets(i).iter().filter(|s| plain(s.0) && flat.is_none_or(|f| (s.0 ^ (s.0 >> shift[f])) & low[f] == 0)).min_by(|a, b| price(&self.cost[i], a.0).total_cmp(&price(&self.cost[i], b.0)));
            (self.cubes[i], now[i]) = best.copied().unwrap_or_default();
        }
        for _ in 0..12 {
            let mut moved = false;
            for i in 0..self.cubes.len() {
                let x = [i % self.size[0], i / step[1], i / self.size[0] % self.size[2]];
                // Wholly inside or outside there is nothing to choose.
                if self.cost[i].iter().all(|c| *c >= OUT) || self.cost[i].iter().all(|c| *c <= -0.99) && self.cubes[i] == 0xff {
                    continue;
                }
                // The small squares round the block, four more on each side, seen along `flat`.
                let near = flat.map(|f| {
                    let [u, v] = [(f + 1) % 3, (f + 2) % 3];
                    let mut all = [[false; 10]; 10];
                    for a in 0..5 {
                        for b in 0..5 {
                            let (to_u, to_v) = (x[u] + a, x[v] + b);
                            if (2..self.size[u] + 2).contains(&to_u) && (2..self.size[v] + 2).contains(&to_v) {
                                let c = self.cubes[i + a * step[u] + b * step[v] - 2 * step[u] - 2 * step[v]];
                                for (m, n) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                                    all[a * 2 + m][b * 2 + n] = c >> (m * shift[u] + n * shift[v]) & 1 == 1;
                                }
                            }
                        }
                    }
                    (all, [shift[u], shift[v]])
                });
                let teeth = |c: u8| {
                    let Some((mut all, [u, v])) = near else { return 0 };
                    for (a, b) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                        all[a + 4][b + 4] = c >> (a * u + b * v) & 1 == 1;
                    }
                    // One or two squares in a row that stand out of a side, or are missing in it.
                    let odd = |get: &dyn Fn(usize, usize) -> bool, a: usize, b: usize| {
                        let me = get(a, b);
                        if get(a, b - 1) == me {
                            return false;
                        }
                        let long = 1 + usize::from(get(a, b + 1) == me);
                        let side = |by: usize| (0..long).filter(|n| get(a + by - 1, b + n) == me).count();
                        let (w, e) = (side(0), side(2));
                        get(a, b + long) != me && (w == long && e == 0 || e == long && w == 0)
                    };
                    let (along, across) = (|a: usize, b: usize| all[a][b], |a: usize, b: usize| all[b][a]);
                    (3..7).flat_map(|a| (2..7).map(move |b| (a, b))).map(|(a, b)| usize::from(odd(&along, a, b)) + usize::from(odd(&across, a, b))).sum()
                };
                // Turned to nothing but the front: a step towards the reader is no line of a letter.
                let through = |c: u8| flat.is_none_or(|f| (c ^ (c >> shift[f])) & low[f] == 0);
                let total = |c: u8| {
                    let mut sides = 0;
                    for k in (0..3).filter(|k| flat != Some(*k)) {
                        let before = if x[k] > 0 { self.cubes[i - step[k]] } else { 0 };
                        let after = if x[k] + 1 < self.size[k] { self.cubes[i + step[k]] } else { 0 };
                        sides += ((c ^ (c >> shift[k])) & low[k]).count_ones();
                        sides += ((c ^ (before >> shift[k])) & low[k]).count_ones();
                        sides += (((c >> shift[k]) ^ after) & low[k]).count_ones();
                    }
                    price(&self.cost[i], c) + SIDE * sides as f32 + TOOTH * teeth(c) as f32
                };
                let old = total(self.cubes[i]);
                let best = sets(i).iter().filter(|s| through(s.0)).map(|s| (total(s.0), *s)).min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((v, (c, s))) = best && v < old - 1e-4 {
                    (self.cubes[i], now[i], moved) = (c, s, true);
                }
            }
            if !moved {
                break;
            }
        }
        now
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::world::states::{Block, State};
    /// Stone, its slab and its stairs.
    pub fn stones() -> States {
        let p = |of: &[(&str, &str)]| of.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect::<Vec<_>>();
        let mut states = vec![State { block: 0, properties: vec![], is: crate::world::states::is::AIR }, State { block: 1, properties: vec![], is: crate::world::states::is::SOLID }];
        for t in ["top", "bottom", "double"] {
            states.push(State { block: 2, properties: p(&[("type", t)]), is: 0 });
        }
        for f in ["north", "east", "south", "west"] {
            for h in ["bottom", "top"] {
                for s in ["straight", "inner_left", "inner_right", "outer_left", "outer_right"] {
                    states.push(State { block: 3, properties: p(&[("facing", f), ("half", h), ("shape", s)]), is: 0 });
                }
            }
        }
        let block = |id: &str, default| Block { id: format!("minecraft:{id}"), name: id.into(), default, states: vec![], item: true };
        States::new(states, vec![block("air", 0), block("stone", 1), block("stone_slab", 3), block("stone_stairs", 5)])
    }
    #[test]
    fn small_cubes_find_their_states() {
        let s = stones();
        let f = Fine::of(&s, 1).unwrap();
        let text = |c: u8| f.state(c).map(|v| s.text(v));
        assert_eq!((text(0), text(0xff).as_deref(), text(0x0f).as_deref()), (None, Some("minecraft:stone"), Some("minecraft:stone_slab[type=bottom]")));
        let east = 0x0f | bit(1, 1, 0) | bit(1, 1, 1);
        assert_eq!(text(east).as_deref(), Some("minecraft:stone_stairs[facing=east,half=bottom,shape=straight]"));
        // Left of east is north: z = 0.
        assert_eq!(text(0x0f | bit(1, 1, 0)).as_deref().map(|t| t.contains("outer")), Some(true));
        let seven = f.state(0xff & !bit(0, 1, 1)).unwrap();
        assert!(s.get(seven, "shape").unwrap().starts_with("inner"));
        let side = bit(0, 0, 0) | bit(0, 0, 1) | bit(0, 1, 0) | bit(0, 1, 1);
        assert_eq!((f.even(side, true), f.even(side, false), f.even(0x0f, false)), (f.state(0xff), None, f.state(0x0f)));
        assert!(Fine::of(&s, 0).is_none());
    }
}
