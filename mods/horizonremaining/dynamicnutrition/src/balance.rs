//! The arithmetic of eating and burning: how much a repeated meal is worth, which nutrients pay for
//! the food a player burns, how long a meal lasts, and ketosis.
use crate::nutrient::{ALL, CARBOHYDRATES, COUNT, FAT, MAX, MINERALS, PROTEIN, VITAMINS, Values, total};

/// How much of the drop in food and saturation is charged to nutrition.
const DECAY_RATE: f32 = 0.55;
/// An almost empty nutrient still falls at this share of the speed of a full one.
const DECAY_FLOOR: f32 = 0.25;

/// What the player is doing, one bit each.
pub mod activity {
    pub const RUNNING: u8 = 1;
    pub const FIGHTING: u8 = 2;
    pub const COLD: u8 = 4;
    pub const HOT: u8 = 8;
    pub const SWIMMING: u8 = 16;
    pub const LABOUR: u8 = 32;
    pub const HEALING: u8 = 64;
    pub const KETOSIS: u8 = 128;
}

/// What each nutrient loses when this many food points are burned.
pub fn decay(levels: &[f32; COUNT], burned: f32, doing: u8, activity_percent: i32) -> [f32; COUNT] {
    std::array::from_fn(|n| {
        let level = DECAY_FLOOR + (1.0 - DECAY_FLOOR) * (levels[n] / MAX);
        burned * DECAY_RATE * ALL[n].decay_rate * level * share(n, doing, activity_percent)
    })
}

/// How much more, or less, a nutrient pays for what the player is doing. The five together always
/// pay the same.
fn share(nutrient: usize, doing: u8, percent: i32) -> f32 {
    if doing == 0 {
        return 1.0;
    }
    let (plain, tilted) = ALL.iter().enumerate().fold((0.0, 0.0), |(plain, tilted), (n, all)| {
        (plain + all.decay_rate, tilted + all.decay_rate * tilt(n, doing, percent))
    });
    tilt(nutrient, doing, percent) * plain / tilted
}

fn tilt(nutrient: usize, doing: u8, percent: i32) -> f32 {
    use activity::*;
    let when = |flag, by| if doing & flag != 0 { by } else { 1.0_f32 };
    let by = match nutrient {
        CARBOHYDRATES => when(RUNNING, 2.0) * when(SWIMMING, 2.0),
        PROTEIN => when(FIGHTING, 3.0),
        FAT => when(COLD, 2.0) * when(SWIMMING, 2.0),
        VITAMINS => when(HOT, 2.0) * when(HEALING, 2.0),
        MINERALS => when(LABOUR, 3.0) * when(HOT, 1.5),
        _ => 1.0,
    };
    let scaled = 1.0 + (by - 1.0) * percent as f32 / 100.0;
    match nutrient {
        CARBOHYDRATES => scaled * when(KETOSIS, 0.25),
        FAT => scaled * when(KETOSIS, 2.5),
        _ => scaled,
    }
}

/// How long a food keeps a player full, against its plain saturation: protein and fat last longer,
/// carbohydrates run out sooner.
pub fn satiety(values: &Values, ketosis: bool) -> f32 {
    let all = total(values);
    if all <= 0 {
        return 1.0;
    }
    let of = |n: usize| values[n] as f32;
    let others = of(VITAMINS) + of(MINERALS);
    let factor = (of(CARBOHYDRATES) * 0.6 + of(PROTEIN) * 1.4 + of(FAT) * 1.4 + others) / all as f32;
    if ketosis { factor * 1.15 } else { factor }
}

pub fn satiety_at(factor: f32, percent: i32) -> f32 {
    1.0 + (factor - 1.0) * percent as f32 / 100.0
}

/// Seconds of few carbohydrates, with fat to burn, before the body turns to fat.
pub const KETOSIS_SECONDS: i32 = 1200;
const FAT_TO_START: f32 = 20.0;
const CARBOHYDRATES_TO_END: f32 = 10.0;

/// The seconds counted towards ketosis, one second on.
pub fn ketosis(seconds: i32, levels: &[f32; COUNT], enabled: bool) -> i32 {
    let (carbs, fat) = (levels[CARBOHYDRATES], levels[FAT]);
    let low = ALL[CARBOHYDRATES].low;
    let on = if !enabled {
        false
    } else if seconds >= KETOSIS_SECONDS {
        return if carbs >= low + CARBOHYDRATES_TO_END || fat < ALL[FAT].low { 0 } else { seconds };
    } else {
        carbs < low && fat >= FAT_TO_START
    };
    if on { seconds + 1 } else { 0 }
}

/// How eating the same thing again is worth less.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Variety {
    pub enabled: bool,
    pub window: i32,
    pub penalty_percent: i32,
    pub floor_percent: i32,
}

impl Variety {
    /// What `item` is worth now, given the last meals, the newest last. One repeat is free.
    pub fn multiplier(&self, meals: &[String], item: &str) -> f32 {
        if !self.enabled {
            return 1.0;
        }
        let window = self.window.max(1) as usize;
        let recent = &meals[meals.len().saturating_sub(window)..];
        let repeats = recent.iter().filter(|meal| *meal == item).count().saturating_sub(1);
        let share = |percent: i32| percent.clamp(1, 100) as f32 / 100.0;
        match repeats {
            0 => 1.0,
            _ => (1.0 - share(self.penalty_percent) * repeats as f32).max(share(self.floor_percent)),
        }
    }
}

/// How good a food is for a player at these levels: what fills a gap counts, the more the emptier
/// the nutrient is, and what would spill over the top counts against it.
pub fn score(levels: &[f32; COUNT], values: &Values, multiplier: f32) -> f32 {
    (0..COUNT).fold(0.0, |score, n| {
        let (level, target) = (levels[n], ALL[n].target);
        let gain = values[n] as f32 * multiplier;
        let room = (target - level).max(0.0);
        let useful = gain.min(room);
        let waste = (level + gain - MAX).max(0.0);
        score + useful * (1.0 + room / target) + (gain - useful) * 0.05 - waste * 0.25
    })
}

/// A player's hunger at the end of a tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hunger {
    pub level: i32,
    pub saturation: f32,
    pub exhaustion: f32,
}

/// What the game charges for each point of food or saturation.
const POINT: f32 = 4.0;

/// Watches the hunger bar, to change how fast it drains and how much a meal saturates: the game has
/// no place to ask for either.
#[derive(Clone, Debug, Default)]
pub struct Stomach {
    before: Option<Hunger>,
    /// Exhaustion taken back that the game had not charged yet.
    owed: f32,
    /// For the meal just eaten.
    factor: Option<f32>,
}

impl Stomach {
    pub fn eat(&mut self, factor: f32) {
        self.factor = Some(factor);
    }

    /// The hunger the player should have instead, if not what the game made it.
    pub fn tick(&mut self, now: Hunger, drain_percent: i32) -> Option<Hunger> {
        let factor = self.factor.take();
        let Some(before) = self.before.replace(now) else {
            return None;
        };
        let mut next = now;
        if let Some(factor) = factor
            && now.saturation > before.saturation
        {
            let gained = now.saturation - before.saturation;
            next.saturation =
                (now.saturation + gained * (factor - 1.0)).clamp(0.0, now.level as f32);
        }
        if drain_percent != 100 {
            // A point was charged when anything went down.
            let charged = now.exhaustion < before.exhaustion
                || now.saturation < before.saturation
                || now.level < before.level;
            let added = now.exhaustion - before.exhaustion + if charged { POINT } else { 0.0 };
            if added > 0.0 {
                let wanted = now.exhaustion + added * (drain_percent as f32 / 100.0 - 1.0) + self.owed;
                next.exhaustion = wanted.max(0.0);
                self.owed = wanted.min(0.0);
            }
        }
        self.before = Some(next);
        (next != now).then_some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_player_does_moves_the_cost_and_never_adds_to_it() {
        let levels = [50.0; COUNT];
        let sum = |doing| decay(&levels, 10.0, doing, 100).iter().sum::<f32>();
        for doing in 0..=255 {
            assert!((sum(doing) - sum(0)).abs() < 1e-3, "{doing}");
        }
        let (still, fighting) =
            (decay(&levels, 10.0, 0, 100), decay(&levels, 10.0, activity::FIGHTING, 100));
        assert!(fighting[PROTEIN] > still[PROTEIN] * 1.9 && fighting[FAT] < still[FAT]);
        assert_eq!(decay(&levels, 10.0, activity::FIGHTING, 0), still);
    }

    #[test]
    fn a_full_nutrient_falls_four_times_as_fast_as_an_empty_one() {
        let of = |level| decay(&[level; COUNT], 1.0, 0, 100)[VITAMINS];
        assert!((of(100.0) - 0.55).abs() < 1e-6 && (of(0.0) - 0.1375).abs() < 1e-6);
    }

    #[test]
    fn protein_keeps_a_player_full_and_sugar_does_not() {
        assert_eq!(satiety(&[10, 0, 0, 0, 0], false), 0.6);
        assert_eq!(satiety(&[0, 10, 10, 0, 0], false), 1.4);
        assert_eq!(satiety(&[0, 0, 0, 5, 5], false), 1.0);
        assert_eq!(satiety(&[0; COUNT], true), 1.0);
        assert_eq!([satiety_at(1.4, 50), satiety_at(0.6, 0)], [1.2, 1.0]);
    }

    #[test]
    fn ketosis_takes_twenty_minutes_and_ends_on_bread() {
        let levels = |carbs, fat| [carbs, 50.0, fat, 50.0, 50.0];
        assert_eq!(ketosis(5, &levels(21.0, 20.0), true), 6);
        assert_eq!(ketosis(5, &levels(22.0, 20.0), true), 0);
        assert_eq!(ketosis(5, &levels(21.0, 19.0), true), 0);
        assert_eq!(ketosis(KETOSIS_SECONDS, &levels(31.0, 8.0), true), KETOSIS_SECONDS);
        assert_eq!(ketosis(KETOSIS_SECONDS, &levels(32.0, 8.0), true), 0);
        assert_eq!(ketosis(KETOSIS_SECONDS, &levels(0.0, 7.0), true), 0);
        assert_eq!(ketosis(KETOSIS_SECONDS, &levels(0.0, 50.0), false), 0);
    }

    #[test]
    fn the_third_time_costs_and_the_floor_holds() {
        let variety = Variety { enabled: true, window: 8, penalty_percent: 20, floor_percent: 30 };
        let meals = |n: usize| vec!["a".to_owned(); n];
        let worth = |n| variety.multiplier(&meals(n), "a");
        assert_eq!([0, 1, 2, 3].map(worth), [1.0, 1.0, 0.8, 0.6]);
        assert_eq!(worth(32), 0.3);
        assert_eq!(variety.multiplier(&meals(8), "b"), 1.0);
        assert_eq!(Variety { window: 2, ..variety }.multiplier(&meals(8), "a"), 0.8);
        assert_eq!(Variety { enabled: false, ..variety }.multiplier(&meals(8), "a"), 1.0);
    }

    #[test]
    fn the_best_food_fills_the_emptiest_nutrient() {
        let mut levels = ALL.each_ref().map(|n| n.target);
        levels[FAT] = 0.0;
        let of = |values| score(&levels, &values, 1.0);
        assert!(of([0, 0, 10, 0, 0]) > of([20, 0, 5, 0, 0]));
        assert!(score(&[100.0; COUNT], &[10, 0, 0, 0, 0], 1.0) < 0.0);
    }

    /// Play the game's own hunger, which charges a point when exhaustion passes four.
    fn drained(percent: i32, ticks: i32, each: f32) -> f32 {
        let mut stomach = Stomach::default();
        let mut hunger = Hunger { level: 20, saturation: 20.0, exhaustion: 0.0 };
        for _ in 0..ticks {
            if hunger.exhaustion > POINT {
                hunger.exhaustion -= POINT;
                match hunger.saturation > 0.0 {
                    true => hunger.saturation = (hunger.saturation - 1.0).max(0.0),
                    false => hunger.level -= 1,
                }
            }
            hunger.exhaustion += each;
            hunger = stomach.tick(hunger, percent).unwrap_or(hunger);
        }
        (40.0 - hunger.level as f32 - hunger.saturation) * POINT + hunger.exhaustion + stomach.owed
    }

    #[test]
    fn hunger_drains_at_the_speed_asked_for() {
        for each in [0.01_f32, 0.3, 1.7, 6.0] {
            let ticks = (60.0 / each) as i32;
            let plain = drained(100, ticks, each);
            for percent in [10, 50, 200] {
                let got = drained(percent, ticks, each);
                // The first tick only starts the watch.
                let want = each + (plain - each) * percent as f32 / 100.0;
                assert!((got - want).abs() < 0.2, "{each} at {percent}: {got}, not {want}");
            }
        }
    }

    #[test]
    fn a_meal_saturates_by_its_makeup() {
        let mut stomach = Stomach::default();
        let at = |level, saturation| Hunger { level, saturation, exhaustion: 1.0 };
        stomach.tick(at(10, 2.0), 100);
        stomach.eat(1.4);
        assert_eq!(stomach.tick(at(18, 12.0), 100), Some(at(18, 16.0)));
        assert_eq!(stomach.tick(at(18, 16.0), 100), None);
        stomach.eat(1.4);
        // Never past the food level.
        assert_eq!(stomach.tick(at(20, 20.0), 100), None);
        // Saturation from elsewhere is left alone.
        let mut stomach = Stomach::default();
        stomach.tick(at(10, 2.0), 100);
        assert_eq!(stomach.tick(at(18, 12.0), 100), None);
    }
}
