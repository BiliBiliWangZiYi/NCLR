//! How large each structure of the Crystal Hollows is, the same in every lobby, and where its middle
//! is, learnt by walking in it: Hypixel only says that one is inside.

use crate::ui::World;
use std::collections::BTreeMap;

type Block = [i32; 3];
const FILE: &str = "rooms.txt";
/// The structures the scoreboard names, the first of `hollows::PLACES`.
const NAMED: usize = 7;
/// Farther in one look, the player was sent there: the scoreboard needs a moment to follow.
const JUMP: i32 = 25;
const SETTLES: u64 = 2000;
/// Longer after a warp, which is farther than any item takes one.
const WARPED: i32 = 65;
const ARRIVES: u64 = 5000;
/// How wide each of `hollows::PLACES` is, in blocks. The Mines of Divan, the Queen's Den, the City and
/// Khazad-dûm as they were walked; the others about so.
const SIZES: [i32; crate::hollows::PLACES.len()] = [100, 73, 85, 108, 81, 50, 70, 30, 48, 30, 30, 30];
/// Farther from what is known of a structure, it is another one of its kind.
const APART: i32 = 60;
/// None is larger.
const MOST: i32 = 160;
/// Walked less than this from side to side, its middle isn't known.
const ENOUGH: i32 = 15;

fn flat(a: Block, b: Block) -> i32 {
    (a[0] - b[0]).abs().max((a[2] - b[2]).abs())
}
#[derive(Clone, Copy)]
struct Room {
    low: Block,
    high: Block,
}
impl Room {
    fn wide(&self) -> [i32; 2] {
        [self.high[0] - self.low[0] + 1, self.high[2] - self.low[2] + 1]
    }
    fn with(&self, at: Block) -> Self {
        Self { low: std::array::from_fn(|n| self.low[n].min(at[n])), high: std::array::from_fn(|n| self.high[n].max(at[n])) }
    }
}

#[derive(Default)]
pub struct Rooms {
    read: bool,
    changed: bool,
    saved: u64,
    /// The largest each was ever seen: they are built alike in every lobby.
    sizes: [i32; NAMED],
    here: BTreeMap<(String, usize), Room>,
    last: Option<Block>,
    still: u64,
    /// Where the player was at the last look, and in what.
    waits: Option<(usize, Block)>,
}
impl Rooms {
    pub fn load(&mut self, world: &dyn World) {
        if !std::mem::replace(&mut self.read, true) {
            let text = world.load(FILE).unwrap_or_default();
            for (size, kept) in self.sizes.iter_mut().zip(text.split_whitespace()) {
                *size = kept.parse().unwrap_or(0).clamp(0, MOST);
            }
        }
    }
    /// Keeps the sizes, at most every few seconds.
    pub fn save(&mut self, world: &dyn World, now: u64) {
        if self.changed && now.saturating_sub(self.saved) >= 5000 {
            (self.changed, self.saved) = (false, now);
            world.keep(FILE, &self.sizes.map(|n| n.to_string()).join(" "));
        }
    }
    /// The world was left.
    pub fn leave(&mut self) {
        (self.last, self.waits, self.still) = (None, None, 0);
    }
    /// The structure the player at `at` is in, by the scoreboard, that says `inside`: none while it
    /// may still tell of where they were before a warp.
    pub fn trust(&mut self, inside: Option<usize>, at: Block, now: u64) -> Option<usize> {
        let away = self.last.replace(at).map_or(JUMP + 1, |last| flat(last, at).max((last[1] - at[1]).abs()));
        if away > JUMP {
            self.still = self.still.max(now + if away > WARPED { ARRIVES } else { SETTLES });
        }
        let nucleus = crate::hollows::region(at.map(f64::from)) == crate::hollows::Region::Nucleus;
        inside.filter(|_| now >= self.still && !nucleus)
    }
    /// The player is at `at`, in the structure `inside`: that one and its middle, once known.
    pub fn walk(&mut self, lobby: &str, inside: Option<usize>, at: Block) -> Option<(usize, Block)> {
        // A step counts once the next is inside too: the scoreboard is late when one goes out.
        let before = std::mem::replace(&mut self.waits, inside.filter(|n| *n < NAMED).map(|n| (n, at)));
        let (which, step) = before.filter(|b| inside == Some(b.0) && !lobby.is_empty())?;
        let new = Room { low: step, high: step };
        let room = self.here.entry((lobby.to_owned(), which)).or_insert(new);
        let near: Block = std::array::from_fn(|n| step[n].clamp(room.low[n], room.high[n]));
        if flat(near, step) > APART {
            *room = new;
        }
        let more = room.with(step);
        if more.wide().iter().all(|n| *n <= MOST) {
            *room = more;
        }
        let [x, z] = room.wide();
        if x.max(z) > self.sizes[which] {
            (self.sizes[which], self.changed) = (x.max(z), true);
        }
        (x.min(z) >= ENOUGH).then(|| (which, std::array::from_fn(|n| (room.low[n] + room.high[n]).div_euclid(2))))
    }
    /// How wide a structure was ever walked, in blocks.
    #[cfg(test)]
    pub fn walked(&self, which: usize) -> i32 {
        self.sizes[which]
    }
}
/// How wide a structure is, in blocks, been there or not.
pub fn size(which: usize) -> i32 {
    SIZES[which]
}
