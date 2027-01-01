//! What is still needed, in words: the player's side of wait mode.
use super::scx_cracker_lift::{Outlook, MOST_SEEDS};
use super::scx_cracker_storage::DataStorage;
use super::scx_cracker_time_machine::TimeMachine;
use super::scx_feature::{Feature, FeatureData};

pub struct Progress {
    pub structures: usize,
    pub dungeons: usize,
    outlook: Outlook,
    searched: bool,
    pub structure_seeds: usize,
    pub confirmed: Option<i64>,
    expected_wrong: f64,
}

/// The bits a structure gives, about.
const EACH: f64 = 8.9;

impl Progress {
    pub fn of(storage: &DataStorage) -> Progress {
        let data = storage.base_data();
        let dungeons: Vec<FeatureData> = data.iter().filter(|d| matches!(&*d.feature, Feature::Decorator(f) if f.is_dungeon())).cloned().collect();
        let places = TimeMachine::places(&data);
        let tm = storage.get_time_machine();
        let structure_seeds = tm.structure_seeds().len();
        Progress {
            structures: data.len() - dungeons.len(),
            dungeons: dungeons.len(),
            outlook: Outlook::of(&places),
            searched: tm.searched_with() == places.len() && !places.is_empty(),
            structure_seeds,
            confirmed: if tm.is_confirmed() { tm.world_seeds().into_iter().next() } else { None },
            expected_wrong: TimeMachine::expected_wrong(structure_seeds.max(1), &dungeons),
        }
    }

    /// How many more dungeons make a seed certain, at the chance an upper dungeon has.
    pub fn dungeons_needed(&self) -> u32 {
        let (mut wrong, mut n) = (self.expected_wrong, 0);
        while wrong > TimeMachine::CERTAIN_BELOW && n < 10 {
            // The deep ones say a little less, so count with those.
            wrong *= 4.0 / (16.0 * 16.0 * 58.0);
            n += 1;
        }
        n
    }

    /// What to look for next.
    pub fn next(&self) -> String {
        if self.confirmed.is_some() {
            return "The seed is found.".to_owned();
        }
        if self.structure_seeds == 0 {
            if self.searched {
                return "No seed fits yet. Keep exploring: another structure will help.".to_owned();
            }
            if self.outlook.seeds > MOST_SEEDS {
                let n = ((self.outlook.seeds / MOST_SEEDS).log2() / EACH).ceil().max(1.0) as u32;
                return format!("Need about {n} more structure{}. Shipwrecks, trial chambers, temples, igloos, witch huts, outposts, monuments and buried treasure all count.", if n == 1 { "" } else { "s" });
            }
            if !self.outlook.is_ready() {
                return "Need 1 more structure, any but a monument or buried treasure.".to_owned();
            }
            return "Searching for the seed...".to_owned();
        }
        if self.structure_seeds > TimeMachine::MOST_STRUCTURE_SEEDS {
            return format!("{} candidates are left, too many to go on. Find another structure, best a buried treasure or trial chambers.", self.structure_seeds);
        }
        let n = self.dungeons_needed();
        let dungeons = match n {
            0 => return "Checking the dungeons...".to_owned(),
            1 => "1 more dungeon".to_owned(),
            n => format!("{n} more dungeons"),
        };
        if self.structure_seeds > 1 {
            format!("{} candidates are left. Need {dungeons} to know which one is right.", self.structure_seeds)
        } else {
            format!("One candidate is left. Need {dungeons} to be sure of the full seed.")
        }
    }
}
