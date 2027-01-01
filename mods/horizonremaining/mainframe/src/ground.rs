//! The ground around the computers, as Network's map shows it. Each chunk within reach of a computer's own devices is
//! looked at from above, kept, and sent to whoever has that map open. What was seen once stays known until the world
//! closes, so a turtle leaves behind it the land it went through. Nothing here needs the game: see `sample` in lib.rs.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use mod_api::{PayloadCodec, VarInt};

/// The most chunks looked at in one tick, and the most sent to one player.
const LOOKS: usize = 6;
const SENDS: usize = 16;
/// How many ticks until a chunk is looked at again.
const FRESH: u64 = 100;
/// The most chunks one computer's map has.
const MAX_KNOWN: usize = 6000;

/// A column that is rock right where a map under a ceiling looks: a map colour the game has none for.
pub const WALL: u8 = 63;

/// Land within `reach` blocks of a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disc {
    pub x: i32,
    pub z: i32,
    pub reach: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chunk {
    pub dimension: &'static str,
    /// Where to look down from, in a dimension with a ceiling.
    pub under: Option<i32>,
    pub x: i32,
    pub z: i32,
}

/// 256 columns, `x + z * 16`: the game's map colour (water's depth in the two bits above), and the height.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Land {
    pub colours: Vec<u8>,
    pub heights: Vec<i16>,
}

#[derive(PayloadCodec, Clone, Debug, Default)]
pub struct Tiles {
    pub computer: VarInt,
    pub all: Vec<Tile>,
}

#[derive(PayloadCodec, Clone, Debug, Default)]
pub struct Tile {
    pub dimension: String,
    pub x: VarInt,
    pub z: VarInt,
    pub colours: Vec<VarInt>,
    /// The lowest height, and each one over it.
    pub floor: VarInt,
    pub heights: Vec<VarInt>,
}

struct Seen {
    land: Land,
    /// When it last changed, and was last looked at.
    changed: u64,
    looked: u64,
}

/// A player with a computer's map open, and what that map covers.
pub struct Viewer {
    pub player: u128,
    pub computer: u32,
    pub dimension: &'static str,
    pub under: Option<i32>,
    pub discs: Vec<Disc>,
}

#[derive(Default)]
pub struct Ground {
    seen: HashMap<Chunk, Seen>,
    /// The chunks each computer's map has.
    known: HashMap<u32, HashSet<Chunk>>,
    /// Each chunk a player has of a computer's map, as it was at that tick.
    sent: HashMap<(u128, u32), HashMap<Chunk, u64>>,
}

pub static GROUND: Mutex<Option<Ground>> = Mutex::new(None);

pub fn with<R>(f: impl FnOnce(&mut Ground) -> R) -> R {
    f(GROUND.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

/// The chunks a disc touches, with how far each is from its middle.
fn chunks(disc: Disc) -> impl Iterator<Item = (i64, i32, i32)> {
    let side = move |at: i32| (at - disc.reach).div_euclid(16)..=(at + disc.reach).div_euclid(16);
    side(disc.x).flat_map(move |x| side(disc.z).map(move |z| (x, z))).filter_map(move |(x, z)| {
        let near = |at: i32, chunk: i32| i64::from(at - at.clamp(chunk * 16, chunk * 16 + 15)).pow(2);
        let far = near(disc.x, x) + near(disc.z, z);
        (far <= i64::from(disc.reach).pow(2)).then_some((far, x, z))
    })
}

impl Ground {
    /// Send a player the whole map again.
    pub fn forget(&mut self, player: u128, computer: u32) {
        self.sent.remove(&(player, computer));
    }

    /// Look at some more land with `look` (none where it isn't loaded), and what to send each viewer.
    pub fn step(&mut self, tick: u64, viewers: &[Viewer], mut look: impl FnMut(Chunk) -> Option<Land>) -> Vec<(u128, Tiles)> {
        self.sent.retain(|key, _| viewers.iter().any(|v| (v.player, v.computer) == *key));
        let (mut out, mut looks) = (Vec::new(), 0);
        for v in viewers {
            let mut near: Vec<_> = v.discs.iter().flat_map(|d| chunks(*d)).collect();
            near.sort_unstable();
            let mut met = HashSet::new();
            let known = self.known.entry(v.computer).or_default();
            for (_, x, z) in near {
                let chunk = Chunk { dimension: v.dimension, under: v.under, x, z };
                if !met.insert(chunk) {
                    continue;
                }
                let old = self.seen.get(&chunk);
                if looks < LOOKS && old.is_none_or(|s| tick >= s.looked + FRESH) {
                    looks += 1;
                    match (look(chunk), self.seen.get_mut(&chunk)) {
                        (Some(land), Some(s)) => {
                            s.looked = tick;
                            if s.land != land {
                                (s.land, s.changed) = (land, tick);
                            }
                        }
                        (Some(land), None) => {
                            self.seen.insert(chunk, Seen { land, changed: tick, looked: tick });
                        }
                        // It isn't loaded: that costs nothing, and mustn't keep others waiting.
                        (None, s) => {
                            looks -= 1;
                            if let Some(s) = s {
                                s.looked = tick;
                            }
                        }
                    }
                }
                if self.seen.contains_key(&chunk) && known.len() < MAX_KNOWN {
                    known.insert(chunk);
                }
            }
            let sent = self.sent.entry((v.player, v.computer)).or_default();
            let new = known.iter().filter(|c| c.dimension == v.dimension && c.under == v.under);
            let new = new.filter_map(|c| self.seen.get(c).map(|s| (*c, s))).filter(|(c, s)| sent.get(c).is_none_or(|at| *at < s.changed));
            let middle = v.discs.first().map_or([0, 0], |d| [d.x >> 4, d.z >> 4]);
            let mut new: Vec<_> = new.collect();
            new.sort_by_key(|(c, _)| ((c.x - middle[0]).pow(2) + (c.z - middle[1]).pow(2), c.x, c.z));
            new.truncate(SENDS);
            let all: Vec<Tile> = new.iter().map(|(c, s)| tile(*c, &s.land)).collect();
            sent.extend(new.iter().map(|(c, s)| (*c, s.changed)));
            if !all.is_empty() {
                out.push((v.player, Tiles { computer: VarInt(v.computer as i32), all }));
            }
        }
        out
    }
}

fn tile(c: Chunk, land: &Land) -> Tile {
    let floor = land.heights.iter().copied().min().unwrap_or(0);
    Tile {
        dimension: c.dimension.to_string(),
        x: VarInt(c.x),
        z: VarInt(c.z),
        colours: land.colours.iter().map(|&v| VarInt(v.into())).collect(),
        floor: VarInt(floor.into()),
        heights: land.heights.iter().map(|&h| VarInt(i32::from(h) - i32::from(floor))).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewer(discs: &[(i32, i32, i32)]) -> Viewer {
        let discs = discs.iter().map(|&(x, z, reach)| Disc { x, z, reach }).collect();
        Viewer { player: 7, computer: 1, dimension: "minecraft:overworld", under: None, discs }
    }
    fn land(colour: u8) -> Land {
        Land { colours: vec![colour; 256], heights: vec![-3; 256] }
    }
    fn at(out: &[(u128, Tiles)]) -> Vec<(i32, i32)> {
        let mut all: Vec<_> = out.iter().flat_map(|(_, t)| &t.all).map(|t| (t.x.0, t.z.0)).collect();
        all.sort_unstable();
        all
    }

    #[test]
    fn a_disc_covers_the_chunks_it_touches() {
        let of = |x, z, reach| chunks(Disc { x, z, reach }).map(|c| (c.1, c.2)).collect::<Vec<_>>();
        assert_eq!(of(8, 8, 7), [(0, 0)]);
        assert_eq!(of(0, 8, 1), [(-1, 0), (0, 0)]);
        assert_eq!(of(8, 8, 9), [(-1, 0), (0, -1), (0, 0), (0, 1), (1, 0)], "not the corners");
    }

    #[test]
    fn land_is_looked_at_a_little_each_tick_and_sent_when_it_changes() {
        let mut g = Ground::default();
        let all = [viewer(&[(8, 8, 9)])];
        let first = g.step(0, &all, |_| Some(land(1)));
        assert_eq!(at(&first), [(-1, 0), (0, -1), (0, 0), (0, 1), (1, 0)]);
        assert_eq!((first[0].1.all[0].floor.0, first[0].1.all[0].heights[9].0), (-3, 0));
        assert!(g.step(1, &all, |_| panic!("too soon")).is_empty());
        let changed = g.step(FRESH, &all, |c| Some(land(if c.x == 1 { 2 } else { 1 })));
        assert_eq!(at(&changed), [(1, 0)]);
        // A wide one takes some ticks.
        let wide = [viewer(&[(8, 8, 64)])];
        let mut looks = 0;
        g.step(FRESH + 1, &wide, |_| { looks += 1; Some(land(1)) });
        assert_eq!(looks, LOOKS);
        // Asked for again, all of it goes, in parts.
        g.forget(7, 1);
        assert_eq!(at(&g.step(FRESH + 2, &wide, |_| None)).len(), 5 + LOOKS);
    }

    #[test]
    fn where_a_turtle_went_stays_on_the_map() {
        let mut g = Ground::default();
        g.step(0, &[viewer(&[(8, 8, 1), (808, 8, 1)])], |_| Some(land(1)));
        g.step(1, &[], |_| None);
        // It's gone, and its land isn't loaded.
        assert_eq!(at(&g.step(2, &[viewer(&[(8, 8, 1)])], |_| None)), [(0, 0), (50, 0)]);
    }
}
