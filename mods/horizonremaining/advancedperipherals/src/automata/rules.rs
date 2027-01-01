//! What the automata cores cost, become and remember, without the game.

use std::collections::BTreeMap;

pub const MAX_POINTS: usize = 64;
/// The chance that an overpowered core breaks each time it works.
pub const BREAK_CHANCE: f32 = 0.002;

/// Something a core does in the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operation {
    pub name: &'static str,
    /// Its wait in milliseconds, at a rate of 1.
    pub wait: u64,
    pub fuel: u32,
}

const fn operation(name: &'static str, wait: u64, fuel: u32) -> Operation {
    Operation { name, wait, fuel }
}

pub const DIG: Operation = operation("dig", 1000, 1);
pub const USE_ON_BLOCK: Operation = operation("useOnBlock", 5000, 1);
pub const SUCK: Operation = operation("suck", 1000, 1);
pub const USE_ON_ANIMAL: Operation = operation("useOnAnimal", 2500, 10);
pub const CAPTURE: Operation = operation("captureAnimal", 50_000, 100);
/// Its fuel is for each block of the way.
pub const WARP: Operation = operation("warp", 1000, 1);

/// How many times its fuel an operation takes at `rate`: more than it gains in speed, from 3 on.
fn dearer(rate: u32) -> u32 {
    rate + rate.saturating_sub(2)
}

impl Operation {
    pub fn cost(self, times: u32, rate: u32) -> u32 {
        self.fuel.saturating_mul(times).saturating_mul(dearer(rate))
    }

    pub fn wait_at(self, rate: u32) -> u64 {
        self.wait / u64::from(rate.max(1))
    }
}

/// How far it is, going along the axes.
pub fn distance(a: [i32; 3], b: [i32; 3]) -> u32 {
    (0..3).map(|i| a[i].abs_diff(b[i])).fold(0, u32::saturating_add)
}

/// What a weak core has eaten: how many of each entity.
pub type Eaten = BTreeMap<String, i32>;

/// What a weak core becomes, and what for.
const SOULS: [(&str, &[(&str, i32)]); 2] = [
    ("advancedperipherals:end_automata_core", &[("minecraft:enderman", 10)]),
    ("advancedperipherals:husbandry_automata_core", &[("minecraft:cow", 3), ("minecraft:sheep", 3), ("minecraft:chicken", 3)]),
];

/// What a meal does to a core.
#[derive(Debug, PartialEq)]
pub enum Fed {
    /// It isn't for it, or it has had enough of them.
    Refused,
    /// It wants more.
    Hungry(Eaten),
    Becomes(&'static str),
}

/// Give a core that has `eaten` one more `entity`. A core on its way to one soul doesn't take what's for another.
pub fn feed(mut eaten: Eaten, entity: &str) -> Fed {
    *eaten.entry(entity.into()).or_default() += 1;
    let fits = |wants: &[(&str, i32)]| eaten.iter().all(|(e, n)| wants.iter().any(|(want, most)| e == want && n <= most));
    let Some((becomes, wants)) = SOULS.into_iter().find(|(_, wants)| fits(wants)) else { return Fed::Refused };
    if wants.iter().all(|(want, most)| eaten.get(*want) == Some(most)) { Fed::Becomes(becomes) } else { Fed::Hungry(eaten) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_faster_core_waits_less_and_burns_more() {
        // The guide: rate 3 takes 4 points, and rate 4 takes 6.
        assert_eq!([1, 2, 3, 4].map(|rate| DIG.cost(1, rate)), [1, 2, 4, 6]);
        assert_eq!(USE_ON_BLOCK.wait_at(2), 2500);
        assert_eq!(WARP.cost(30, 1), 30);
        assert_eq!(WARP.cost(u32::MAX, 4), u32::MAX);
    }

    #[test]
    fn the_way_is_along_the_axes() {
        assert_eq!(distance([0, 64, 0], [3, 60, -5]), 12);
        assert_eq!(distance([i32::MIN; 3], [i32::MAX; 3]), u32::MAX);
    }

    fn all(meals: &[&str]) -> Fed {
        let mut eaten = Eaten::new();
        for meal in meals {
            match feed(eaten, meal) {
                Fed::Hungry(so_far) => eaten = so_far,
                other => return other,
            }
        }
        Fed::Hungry(eaten)
    }

    #[test]
    fn ten_endermen_are_an_end_core() {
        assert!(matches!(all(&["minecraft:enderman"; 9]), Fed::Hungry(_)));
        assert_eq!(all(&["minecraft:enderman"; 10]), Fed::Becomes("advancedperipherals:end_automata_core"));
    }

    #[test]
    fn three_of_each_animal_are_a_husbandry_core() {
        let farm = ["minecraft:cow", "minecraft:sheep", "minecraft:chicken"].repeat(3);
        assert_eq!(all(&farm), Fed::Becomes("advancedperipherals:husbandry_automata_core"));
        assert_eq!(all(&["minecraft:cow"; 4]), Fed::Refused, "three cows are enough");
        assert_eq!(all(&["minecraft:cow", "minecraft:enderman"]), Fed::Refused, "one soul at a time");
        assert_eq!(all(&["minecraft:pig"]), Fed::Refused);
    }
}
