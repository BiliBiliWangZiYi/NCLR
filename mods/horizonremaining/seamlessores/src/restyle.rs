//! Gives every ore the look of the stone it sits in. It runs last in each chunk, over what the game placed:
//! an ore stays where it is and stays the same ore, whichever feature, vein or data pack put it there.
use std::collections::{BTreeMap, HashMap};

use mod_api::{
    BlockKey, BlockState, BlockUpdateFlags, FeatureContext, FeatureError, FeatureType, HeightmapType, Registrar,
};

use crate::pairs::{self, ORES, PAIRS, STONES};
use crate::settings::{self, GEOLOGY, LUSH_CAVES, SULFUR_CAVES};

type Pos = [i32; 3];

/// What a block means to the ores beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Ore(usize),
    /// The raw metal of a large vein, which only the Sulfur Caves care about.
    Raw,
    /// A stone we have ores for.
    Stone(usize),
    /// Clay and moss, which take the ore they grow around.
    Soft(usize),
    /// Sulfur and cinnabar, which stay bare.
    Sulfur(usize),
    /// Air, water and what hangs on a wall: says nothing about the stone.
    Open,
    /// Any other block, the stones whose ores the game has included.
    Other,
}

const SOFT: [&str; 2] = ["minecraft:clay", "minecraft:moss_block"];
const SULFUR: [&str; 2] = ["minecraft:sulfur", "minecraft:cinnabar"];
const RAW: [&str; 2] = ["minecraft:raw_copper_block", "minecraft:raw_iron_block"];
const OPEN: [&str; 7] = [
    "minecraft:air",
    "minecraft:cave_air",
    "minecraft:water",
    "minecraft:lava",
    "minecraft:pointed_dripstone",
    "minecraft:glow_lichen",
    "minecraft:bubble_column",
];

/// How far a chunk's own ores and stones reach into the chunks beside it.
const SPILL: i32 = 8;
const SIDES: [Pos; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

fn beside(at: Pos) -> impl Iterator<Item = Pos> {
    SIDES.into_iter().map(move |side| [at[0] + side[0], at[1] + side[1], at[2] + side[2]])
}

pub struct Restyle {
    kinds: HashMap<BlockKey, Kind>,
    /// The blocks of `Stone`, `Soft` and `Sulfur`, by their number.
    stones: Vec<BlockKey>,
    soft: Vec<BlockKey>,
    sulfur: Vec<BlockKey>,
    /// For a stone and an ore: our block, and whether it could really form there.
    ours: HashMap<(usize, usize), (BlockKey, bool)>,
}

impl Restyle {
    pub fn new(registrar: &mut dyn Registrar) -> Self {
        let mut kinds = HashMap::new();
        let mut named = |ids: &[&str], kind: fn(usize) -> Kind| -> Vec<BlockKey> {
            let keys: Vec<_> = ids.iter().map(|id| registrar.block_key(id)).collect();
            kinds.extend(keys.iter().enumerate().map(|(at, key)| (*key, kind(at))));
            keys
        };
        named(&OPEN, |_| Kind::Open);
        named(&RAW, |_| Kind::Raw);
        let stones = named(STONES, Kind::Stone);
        let soft = named(&SOFT, Kind::Soft);
        let sulfur = named(&SULFUR, Kind::Sulfur);
        // An ore of ours in cinnabar belongs there: to the ores beside it, it is cinnabar.
        named(pairs::CINNABAR, |_| Kind::Sulfur(1));
        let mut ours = HashMap::new();
        for (ore, forms) in ORES.iter().enumerate() {
            for id in *forms {
                kinds.insert(registrar.block_key(id), Kind::Ore(ore));
            }
        }
        for &(id, stone, ore, real) in PAIRS {
            let block = registrar.block_key(id);
            kinds.insert(block, Kind::Ore(ore));
            ours.insert((stone, ore), (block, real));
        }
        Self { kinds, stones, soft, sulfur, ours }
    }

    fn kind(&self, block: BlockKey) -> Kind {
        self.kinds.get(&block).copied().unwrap_or(Kind::Other)
    }

    /// What an ore becomes in the rock around it. None leaves it.
    fn becomes(&self, ore: usize, rock: Kind) -> Option<BlockKey> {
        match rock {
            Kind::Stone(stone) if settings::STONES[stone].on() => {
                let (block, real) = *self.ours.get(&(stone, ore))?;
                Some(if real || !GEOLOGY.on() { block } else { self.stones[stone] })
            }
            Kind::Soft(soft) if LUSH_CAVES.on() => Some(self.soft[soft]),
            _ => None,
        }
    }
}

/// The stone that most sides of an ore touch, or `Other`. A tie leaves the ore as it is. None when no side
/// touches rock.
fn most(sides: impl Iterator<Item = Kind>) -> Option<Kind> {
    let mut counts: Vec<(Kind, u32)> = Vec::new();
    for kind in sides.filter(|kind| !matches!(kind, Kind::Ore(_) | Kind::Raw | Kind::Open)) {
        match counts.iter_mut().find(|(known, _)| *known == kind) {
            Some((_, count)) => *count += 1,
            None => counts.push((kind, 1)),
        }
    }
    let top = counts.iter().map(|(_, count)| *count).max()?;
    let mut first = counts.iter().filter(|(_, count)| *count == top);
    match (first.next(), first.next()) {
        (Some((kind, _)), None) => Some(*kind),
        _ => Some(Kind::Other),
    }
}

/// Which of `SULFUR` most sides of a block touch, if any.
fn most_sulfur(sides: impl Iterator<Item = Kind>) -> Option<usize> {
    let mut counts = [0; SULFUR.len()];
    for kind in sides {
        if let Kind::Sulfur(at) = kind {
            counts[at] += 1;
        }
    }
    (0..counts.len()).rev().max_by_key(|at| counts[*at]).filter(|at| counts[*at] > 0)
}

/// The stone each ore sits in. An ore inside a vein takes the stone of the ores around it, from the
/// outside in.
fn stones(ores: &[Pos], mut kind_at: impl FnMut(Pos) -> Kind) -> BTreeMap<Pos, Kind> {
    let mut settled = BTreeMap::new();
    let mut inside = Vec::new();
    for &at in ores {
        match most(beside(at).map(&mut kind_at)) {
            Some(kind) => {
                settled.insert(at, kind);
            }
            None => inside.push(at),
        }
    }
    while !inside.is_empty() {
        let found: Vec<(Pos, Kind)> = inside
            .iter()
            .filter_map(|&at| Some((at, most(beside(at).filter_map(|near| settled.get(&near).copied()))?)))
            .collect();
        if found.is_empty() {
            break;
        }
        settled.extend(found);
        inside.retain(|at| !settled.contains_key(at));
    }
    settled
}

impl FeatureType for Restyle {
    fn place(&self, context: &mut dyn FeatureContext, [x, _, z]: Pos) -> Result<bool, FeatureError> {
        let Some(bottom) = context.min_y() else {
            return Ok(false);
        };
        let sulfur = SULFUR_CAVES.on();
        let mut ores = Vec::new();
        let mut what = HashMap::new();
        // Most blocks are the same as the one below.
        let mut last: Option<(BlockState, Kind)> = None;
        for x in x - SPILL..x + 16 + SPILL {
            for z in z - SPILL..z + 16 + SPILL {
                let Some(top) = context.height(HeightmapType::OceanFloorWg, x, z) else {
                    return Ok(false);
                };
                for y in bottom..=top {
                    let Some(state) = context.block([x, y, z]) else {
                        return Ok(false);
                    };
                    let kind = match last {
                        Some((known, kind)) if known == state => kind,
                        _ => self.kind(state.block()),
                    };
                    last = Some((state, kind));
                    match kind {
                        Kind::Ore(_) => ores.push([x, y, z]),
                        Kind::Raw if sulfur => {}
                        _ => continue,
                    }
                    what.insert([x, y, z], (kind, state.block()));
                }
            }
        }
        let mut kind_at = |at| context.block(at).map_or(Kind::Other, |state| self.kind(state.block()));
        let mut changes = Vec::new();
        for (at, rock) in stones(&ores, &mut kind_at) {
            if let Some(&(Kind::Ore(ore), block)) = what.get(&at) {
                changes.extend(self.becomes(ore, rock).filter(|new| *new != block).map(|new| (at, new)));
            }
        }
        if sulfur {
            for &at in what.keys() {
                if let Some(kind) = most_sulfur(beside(at).map(&mut kind_at)) {
                    changes.push((at, self.sulfur[kind]));
                }
            }
        }
        let mut changed = false;
        for (at, block) in changes {
            let state = context.state(block);
            changed |= context.set_block(at, state, BlockUpdateFlags::CLIENTS);
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRANITE: Kind = Kind::Stone(0);

    #[test]
    fn the_most_common_stone_wins_and_a_tie_changes_nothing() {
        let ore = Kind::Ore(0);
        assert_eq!(most([GRANITE, Kind::Other, GRANITE, ore].into_iter()), Some(GRANITE));
        assert_eq!(most([GRANITE, Kind::Open, Kind::Open].into_iter()), Some(GRANITE));
        assert_eq!(most([GRANITE, Kind::Other].into_iter()), Some(Kind::Other));
        assert_eq!(most([GRANITE, Kind::Stone(1)].into_iter()), Some(Kind::Other));
        assert_eq!(most([ore, Kind::Open].into_iter()), None);
    }

    #[test]
    fn sulfur_counts_however_much_stone_there_is() {
        let [sulfur, cinnabar] = [0, 1].map(Kind::Sulfur);
        assert_eq!(most_sulfur([GRANITE, GRANITE, cinnabar].into_iter()), Some(1));
        assert_eq!(most_sulfur([sulfur, sulfur, cinnabar].into_iter()), Some(0));
        assert_eq!(most_sulfur([sulfur, cinnabar].into_iter()), Some(0));
        assert_eq!(most_sulfur([GRANITE, Kind::Open].into_iter()), None);
    }

    #[test]
    fn an_ore_inside_a_vein_takes_the_stone_around_it() {
        let cube: Vec<Pos> = (0..125).map(|i| [i / 25, i / 5 % 5, i % 5]).collect();
        let found = stones(&cube, |at| if cube.contains(&at) { Kind::Ore(0) } else { GRANITE });
        assert_eq!(found.len(), 125);
        assert!(found.values().all(|kind| *kind == GRANITE));
    }

    #[test]
    fn an_ore_that_floats_is_left_alone() {
        assert!(stones(&[[0; 3], [1, 0, 0]], |_| Kind::Open).is_empty());
    }
}
