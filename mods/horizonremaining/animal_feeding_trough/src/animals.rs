//! Which animals eat from a trough, what they eat and how they get there.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Food { Tag(&'static str), One(&'static str) }

/// How far an animal looks for a trough.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sight {
    /// Eight blocks to the sides, one up or down.
    Flat,
    /// Ten blocks all around.
    Round,
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// `priority` is one below the goal of following a player with food, as in the original.
pub struct Eater { pub food: Food, pub speed: f64, pub sight: Sight, pub swims: bool, pub priority: i32 }

/// Every animal that eats from a trough, and the golem that fills it.
pub const KINDS: [&str; 19] = [
    "minecraft:pig", "minecraft:cow", "minecraft:mooshroom", "minecraft:sheep", "minecraft:chicken", "minecraft:rabbit", "minecraft:horse", "minecraft:donkey",
    "minecraft:llama", "minecraft:trader_llama", "minecraft:panda", "minecraft:bee", "minecraft:turtle", "minecraft:goat", "minecraft:frog", "minecraft:camel",
    "minecraft:armadillo", "minecraft:axolotl", "minecraft:copper_golem",
];

/// Cats, ocelots, striders and tamed-only animals are left out, as in the original.
/// A mule is too: it never has young, so it would only waste the food.
pub fn eater(kind: &str) -> Option<Eater> {
    use Sight::{Flat, Round};
    let (food, speed, sight, priority) = match kind.strip_prefix("minecraft:")? {
        "pig" => ("minecraft:pig_food", 1.2, Flat, 5),
        "cow" | "mooshroom" => ("minecraft:cow_food", 1.25, Flat, 4),
        "sheep" => ("minecraft:sheep_food", 1.1, Flat, 4),
        "chicken" => ("minecraft:chicken_food", 1.0, Flat, 4),
        "rabbit" => ("minecraft:rabbit_food", 1.0, Flat, 4),
        "horse" | "donkey" => ("minecraft:horse_tempt_items", 1.25, Flat, 4),
        "llama" | "trader_llama" => ("minecraft:llama_tempt_items", 1.25, Flat, 6),
        "panda" => ("minecraft:panda_food", 1.0, Flat, 5),
        "bee" => ("minecraft:bee_food", 1.25, Flat, 4),
        // Before its walks to water and home, which last too long to wait for.
        "turtle" => ("minecraft:turtle_food", 1.1, Flat, 2),
        "goat" => ("minecraft:goat_food", 1.25, Round, 4),
        "frog" => ("minecraft:frog_food", 1.25, Round, 4),
        "camel" => ("minecraft:camel_food", 1.25, Round, 4),
        "armadillo" => ("minecraft:armadillo_food", 1.25, Round, 5),
        // The fish itself, not the bucket players feed it with.
        "axolotl" => return Some(Eater { food: Food::One("minecraft:tropical_fish"), speed: 0.5, sight: Round, swims: true, priority: 2 }),
        _ => return None,
    };
    Some(Eater { food: Food::Tag(food), speed, sight, swims: false, priority })
}

fn square(from: [f64; 3], to: [f64; 3]) -> f64 { (0..3).map(|axis| (from[axis] - to[axis]).powi(2)).sum() }

/// How far (squared) the trough at `pos` is from an animal at `at`; nothing when it is out of its sight.
pub fn sees(sight: Sight, at: [f64; 3], pos: [i32; 3]) -> Option<f64> {
    let far = square(at, pos.map(|axis| f64::from(axis) + 0.5));
    let seen = match sight {
        Sight::Flat => {
            let away: [i32; 3] = std::array::from_fn(|axis| (at[axis].floor() as i32 - pos[axis]).abs());
            away[0] <= 8 && away[1] <= 1 && away[2] <= 8
        }
        Sight::Round => far < 100.0,
    };
    seen.then_some(far)
}

/// Whether the animal is close enough to eat.
pub fn reaches(sight: Sight, at: [f64; 3], pos: [i32; 3]) -> bool {
    // Animals of the first kind aim at the top of the trough, the block above it.
    let up = if sight == Sight::Flat { 1.5 } else { 0.5 };
    square(at, [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + up, f64::from(pos[2]) + 0.5]) < 4.0
}

/// Whether a golem at `at` notices the trough at `pos`: as far as it looks for chests.
pub fn golem_sees(at: [f64; 3], pos: [i32; 3]) -> bool {
    let away: [i32; 3] = std::array::from_fn(|axis| (at[axis].floor() as i32 - pos[axis]).abs());
    away[0] <= 32 && away[1] <= 8 && away[2] <= 32
}

/// The look of a trough with `count` items.
pub fn level(count: u32) -> u32 { if count == 0 { 0 } else { (count / 16 + 1).min(4) } }

/// What a comparator reads from a trough with `count` items out of `most`.
pub fn signal(count: u32, most: u32) -> i32 { if count == 0 { 0 } else { (count * 14 / most.max(1)) as i32 + 1 } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_follow_the_count() {
        assert_eq!([0, 1, 15, 16, 32, 48, 63, 64].map(level), [0, 1, 1, 2, 3, 4, 4, 4]);
        assert_eq!([signal(0, 64), signal(1, 64), signal(32, 64), signal(63, 64), signal(64, 64), signal(16, 16)], [0, 1, 8, 14, 15, 15]);
    }

    #[test]
    fn only_animals_that_ate_in_the_original_eat() {
        assert_eq!(eater("minecraft:cow").map(|one| one.food), Some(Food::Tag("minecraft:cow_food")));
        assert!(eater("minecraft:axolotl").is_some_and(|one| one.swims));
        for kind in ["minecraft:cat", "minecraft:strider", "minecraft:mule", "minecraft:zombie", "other:cow", "cow"] { assert_eq!(eater(kind), None, "{kind}"); }
    }

    #[test]
    fn every_listed_animal_has_food() {
        let hungry: Vec<_> = KINDS.iter().filter(|kind| eater(kind).is_none()).collect();
        assert_eq!(hungry, [&"minecraft:copper_golem"]);
    }

    #[test]
    fn sight_has_the_shape_of_the_original() {
        let pos = [0, 64, 0];
        assert!(sees(Sight::Flat, [8.5, 65.0, -7.5], pos).is_some());
        assert_eq!([sees(Sight::Flat, [9.5, 64.0, 0.5], pos), sees(Sight::Flat, [0.5, 66.0, 0.5], pos)], [None, None]);
        assert!(sees(Sight::Round, [0.5, 70.0, 5.5], pos).is_some() && sees(Sight::Round, [8.5, 64.0, 8.5], pos).is_none());
        assert!(sees(Sight::Flat, [2.5, 64.0, 0.5], pos) < sees(Sight::Flat, [3.5, 64.0, 0.5], pos));
    }

    #[test]
    fn a_cow_beside_the_trough_reaches_it() {
        let pos = [0, 64, 0];
        assert!(reaches(Sight::Flat, [1.5, 64.0, 0.5], pos) && !reaches(Sight::Flat, [2.5, 64.0, 0.5], pos));
        assert!(reaches(Sight::Round, [2.3, 64.0, 0.5], pos) && !reaches(Sight::Round, [2.6, 64.0, 0.5], pos));
    }
}
