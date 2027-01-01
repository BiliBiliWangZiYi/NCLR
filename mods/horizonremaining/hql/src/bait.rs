//! The bait the player fishes with, and how much of it is left in the inventory and the sacks.
//! Hypixel takes the one favoured in the Bait Sack as long as there is some; what goes down after a
//! catch tells which it is.

use crate::data::{Data, plain};
use crate::ui::World;
use std::collections::BTreeMap;

/// The sack's name among those of `sacks.rs`.
pub const SACK: &str = "bait sack";
/// How long after the line was last out the player still fishes, how long a catch takes to cost a
/// bait of the inventory, and how late the sacks may tell of one; in milliseconds.
const FISHES: u64 = 10_000;
const COSTS: u64 = 3000;
const LATE: u64 = 45_000;

/// Whether what the item table calls `id` is a bait.
pub fn is(data: &Data, id: &str) -> bool {
    data.find(id).is_some_and(|i| data.item(i).lore.contains("§8Fishing Bait"))
}
/// Whether the menu of the sack says that this one is favoured: it says so of one alone.
pub fn favoured(items: &[(String, Vec<String>)]) -> Option<&str> {
    let says = |line: &String| {
        let line = plain(line).to_lowercase();
        ["favorite", "favourite", "favored", "favoured", "currently used", "selected"].iter().any(|w| line.contains(w)) && !line.contains("click")
    };
    let mut all = items.iter().filter(|(_, lines)| lines.iter().skip(1).any(says));
    let first = all.next()?;
    all.next().is_none().then_some(first.0.as_str())
}

#[derive(Default)]
pub struct Bait {
    file: String,
    /// The one last taken or favoured.
    used: Option<String>,
    favourite: Option<String>,
    had: BTreeMap<String, i64>,
    /// When the line was last out.
    fished: Option<u64>,
}
impl Bait {
    /// Goes by the profile whose file is `file`.
    pub fn at(&mut self, world: &dyn World, file: String) {
        if self.file != file {
            let used = world.load(&file).map(|text| text.trim().to_owned()).filter(|t| !t.is_empty());
            *self = Self { file, used, fished: self.fished, ..Self::default() };
        }
    }
    fn uses(&mut self, world: &dyn World, id: &str) {
        if self.used.as_deref() != Some(id) {
            self.used = Some(id.to_owned());
            world.keep(&self.file, id);
        }
    }
    fn since(&self, now: u64, most: u64) -> bool {
        self.fished.is_some_and(|at| now.saturating_sub(at) < most)
    }
    pub fn fishes(&self, now: u64) -> bool {
        self.since(now, FISHES)
    }
    pub fn favours(&mut self, world: &dyn World, id: &str) {
        // Said again each time the menu is open: news only once.
        if self.favourite.as_deref() != Some(id) {
            self.favourite = Some(id.to_owned());
            self.uses(world, id);
        }
    }
    /// The baits of the inventory, in its order; `out`: the line is out.
    pub fn carry(&mut self, world: &dyn World, now: u64, out: bool, baits: &[(String, i64)]) {
        if out {
            self.fished = Some(now);
        }
        let has: BTreeMap<String, i64> = baits.iter().cloned().collect();
        if self.since(now, COSTS) {
            // One or two at once: more is a stack put elsewhere.
            let took = |(id, n): (&String, &i64)| (1..=2).contains(&(n - has.get(id).unwrap_or(&0))).then(|| id.clone());
            if let Some(id) = self.had.iter().find_map(took) {
                self.uses(world, &id);
            }
        }
        self.had = has;
    }
    /// What the sacks say came or went.
    pub fn sacks(&mut self, world: &dyn World, data: &Data, now: u64, moved: &[(String, f64)]) {
        if self.since(now, LATE) && let Some((id, _)) = moved.iter().find(|m| m.1 < 0.0 && is(data, &m.0)) {
            self.uses(world, id);
        }
    }
    /// The bait in use and how many are left in all.
    pub fn now(&self, baits: &[(String, i64)], sack: &[(String, f64)]) -> Option<(String, f64)> {
        let left = |id: &str| -> f64 {
            baits.iter().filter(|b| b.0 == id).map(|b| b.1 as f64).sum::<f64>() + sack.iter().filter(|b| b.0 == id).map(|b| b.1).sum::<f64>()
        };
        let used = self.used.iter().chain(&self.favourite).find(|id| left(id) > 0.0);
        let id = used.or_else(|| baits.first().map(|b| &b.0)).or_else(|| sack.iter().find(|b| b.1 > 0.0).map(|b| &b.0))?;
        Some((id.clone(), left(id)))
    }
}
