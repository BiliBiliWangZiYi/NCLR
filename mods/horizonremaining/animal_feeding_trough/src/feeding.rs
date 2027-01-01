//! What the troughs hold, and the meals. Animals cannot change the world in their own tick, so
//! they ask here, and at the end of the tick the meals are given out.
use std::{collections::HashMap, sync::Mutex};

use mod_api::*;

use crate::{is_trough, animals::{self, Eater, Food}, golems};

/// How long an animal in love stays so, as when a player feeds it.
const LOVE: i32 = 600;
const HEARTS: u8 = 18;
/// For how long an animal that can eat is not asked again.
const FRESH: i64 = 40;

struct Stock { stack: Option<ItemStack>, wet: bool, time: i64 }
struct Meal { level: LevelRef, animal: EntityRef, pos: [i32; 3], item: ItemKey }

#[derive(Default)]
struct State {
    /// What each ticking trough holds. One that went away stops telling.
    troughs: HashMap<(LevelRef, [i32; 3]), Stock>,
    /// Which animals can eat, and until when that is known.
    hunger: HashMap<EntityRef, (bool, i64)>,
    asks: Vec<(LevelRef, EntityRef)>,
    meals: Vec<Meal>,
    /// Troughs whose comparators must look again.
    signals: Vec<(LevelRef, [i32; 3])>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(run: impl FnOnce(&mut State) -> R) -> R { run(STATE.lock().unwrap_or_else(|broken| broken.into_inner()).get_or_insert_default()) }

pub fn forget() { with(|state| *state = State::default()); golems::forget(); }

pub fn stock(level: LevelRef, pos: [i32; 3], stack: Option<ItemStack>, wet: bool, time: i64) { with(|state| state.troughs.insert((level, pos), Stock { stack, wet, time })); }

pub fn signal(level: LevelRef, pos: [i32; 3]) { with(|state| state.signals.push((level, pos))); }

/// The nearest trough with food for an animal at `at`.
pub fn find(host: &dyn Host, level: LevelRef, eater: Eater, at: [f64; 3]) -> Option<([i32; 3], ItemKey)> {
    let mut near: Vec<_> = with(|state| state.troughs.iter().filter(|((place, _), stock)| *place == level && (stock.wet || !eater.swims))
        .filter_map(|((_, pos), stock)| Some((animals::sees(eater.sight, at, *pos)?, *pos, stock.stack.as_ref()?.item()))).collect());
    near.sort_by(|one, other| one.0.total_cmp(&other.0));
    near.into_iter().find(|(_, _, item)| is_food(host, *item, eater.food)).map(|(_, pos, item)| (pos, item))
}

/// The nearest trough around a golem that would take all it carries.
pub fn room(level: LevelRef, at: [f64; 3], carried: &ItemStack, most: u32) -> Option<[i32; 3]> {
    let far = |pos: &[i32; 3]| (0..3).map(|axis| (f64::from(pos[axis]) + 0.5 - at[axis]).powi(2)).sum::<f64>();
    with(|state| state.troughs.iter()
        .filter(|((place, pos), stock)| *place == level && animals::golem_sees(at, *pos) && stock.stack.as_ref().is_none_or(|there| there.is_stackable_with(carried) && there.count() + carried.count() <= most))
        .map(|((_, pos), _)| *pos).min_by(|one, other| far(one).total_cmp(&far(other))))
}

pub fn offers(level: LevelRef, pos: [i32; 3], item: ItemKey, wet: bool) -> bool {
    with(|state| state.troughs.get(&(level, pos)).is_some_and(|stock| stock.stack.as_ref().is_some_and(|stack| stack.item() == item) && (stock.wet || !wet)))
}

/// Whether an animal can eat now. Nothing when that is not known yet; the answer comes after this tick.
pub fn hungry(level: LevelRef, animal: EntityRef, time: i64) -> Option<bool> {
    with(|state| match state.hunger.get(&animal) {
        Some((can, until)) if *until > time => Some(*can),
        _ => { state.asks.push((level, animal)); None }
    })
}

pub fn eat(level: LevelRef, animal: EntityRef, pos: [i32; 3], item: ItemKey) { with(|state| state.meals.push(Meal { level, animal, pos, item })); }

fn number(data: &Compound, key: &str) -> i32 { match data.get(&key.into()) { Some(Tag::Int(value)) => *value, Some(Tag::Short(value)) => i32::from(*value), _ => 0 } }

/// For how many ticks the animal surely cannot eat; none when it can now.
fn busy(age: i32, love: i32, hurt: i32) -> Option<i64> {
    if hurt > 0 { return Some(100); }
    let wait = age.abs().max(love);
    // Breeding egg or a potion may change it sooner, so ask again from time to time.
    (wait > 0).then_some(i64::from(wait.min(200)))
}

/// Asks the animal itself and remembers the answer.
fn ask(host: &mut dyn ServerHost, animal: EntityRef, time: i64) -> bool {
    let Some(data) = animal.nbt(host) else { return false };
    let wait = busy(number(&data, "Age"), number(&data, "InLove"), number(&data, "HurtTime"));
    with(|state| state.hunger.insert(animal, (wait.is_none(), time + wait.unwrap_or(FRESH))));
    wait.is_none()
}

pub fn is_food(host: &dyn Host, item: ItemKey, food: Food) -> bool {
    match food {
        Food::One(name) => item.id(host) == name,
        Food::Tag(name) => {
            let tags = host.tags();
            Identifier::parse(name).ok().and_then(|id| tags.key(&id)).and_then(|tag| tags.is_in_tag(item, tag)) == Some(true)
        }
    }
}

/// Changes what the trough at `pos` holds, if there is one and `change` agrees.
pub fn edit(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], change: impl FnOnce(Option<ItemStack>) -> Option<Option<ItemStack>>) -> bool {
    if level.block_state(&*host, pos).is_none_or(|state| !is_trough(&state.block().id(&*host))) { return false; }
    let Some(entity) = host.block_entity(level, pos) else { return false };
    let Ok(stack) = entity.item_slot(&*host, 0) else { return false };
    let Some(new) = change(stack) else { return false };
    let done = host.transaction(|host, tx| if entity.set_item_slot(host, tx, 0, new).is_ok() { Ok(()) } else { Err(()) }).is_ok();
    if done { let _ = entity.set_changed(host); }
    done
}

fn take_one(mut stack: ItemStack) -> Option<Option<ItemStack>> {
    if stack.count() == 1 { return Some(None); }
    let count = stack.count() - 1;
    stack.set_count(count).ok()?;
    Some(Some(stack))
}

pub fn tick(host: &mut dyn ServerHost) {
    let Some(level) = host.level(host.dimension()) else { return };
    let Some(time) = level.game_time(&*host) else { return };
    let (signals, asks, meals) = with(|state| {
        if time % 20 == 0 {
            state.troughs.retain(|(place, _), stock| *place != level || (0..=2).contains(&(time - stock.time)));
            state.hunger.retain(|_, (_, until)| *until > time);
        }
        (
            state.signals.extract_if(.., |(place, _)| *place == level).collect::<Vec<_>>(),
            state.asks.extract_if(.., |(place, _)| *place == level).collect::<Vec<_>>(),
            state.meals.extract_if(.., |meal| meal.level == level).collect::<Vec<_>>(),
        )
    });
    for (level, pos) in signals {
        if let Some(block) = level.block_state(&*host, pos) { let _ = level.update_neighbors(host, pos, block, NeighbourUpdate::OutputSignal); }
    }
    for (_, animal) in asks { ask(host, animal, time); }
    for meal in meals {
        if !ask(host, meal.animal, time) { continue; }
        if !edit(host, level, meal.pos, |stack| stack.filter(|stack| stack.item() == meal.item).and_then(take_one)) { continue; }
        meal.animal.merge_nbt(host, Compound::from([("InLove".into(), Tag::Int(LOVE))]));
        meal.animal.broadcast_event(host, HEARTS);
        with(|state| state.hunger.insert(meal.animal, (false, time + 200)));
    }
    golems::tick(host, level, time);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animals_wait_until_they_can_eat() {
        assert_eq!([busy(0, 0, 0), busy(0, 0, 5), busy(0, 40, 0), busy(6000, 0, 0), busy(-24000, 0, 0)], [None, Some(100), Some(40), Some(200), Some(200)]);
    }
}