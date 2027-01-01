//! Copper golems bring food to the troughs.
//!
//! The game lets a golem visit chests only. So when one holds food that a trough around takes, its
//! own mind is switched off, it is led to the trough, and then it gets its mind back.
use std::{collections::HashMap, sync::Mutex};

use mod_api::*;

use crate::{animals, feeding};

pub const GOLEM: &str = "minecraft:copper_golem";
/// Marks a golem that is being led, so that one saved on the way gets its mind back.
const MARK: &str = "animal_feeding_trough.led";
const STEP: i64 = 20;
const PATIENCE: i64 = 1200;
const STUCK: u32 = 5;
/// How long a golem stands at the trough before it lets go.
const PUTTING: i64 = 30;
/// For how long a golem that could not get to a trough is left alone.
const REST: i64 = 1200;

struct Trip { level: LevelRef, pos: [i32; 3], since: i64, step: i64, was: [f64; 3], stuck: u32, there: Option<i64> }

#[derive(Default)]
struct State { asks: Vec<(LevelRef, EntityRef)>, joined: Vec<(LevelRef, EntityRef)>, trips: HashMap<EntityRef, Trip>, rests: HashMap<EntityRef, i64> }

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(run: impl FnOnce(&mut State) -> R) -> R { run(STATE.lock().unwrap_or_else(|broken| broken.into_inner()).get_or_insert_default()) }

pub fn forget() { with(|state| *state = State::default()); }

/// Never runs; a golem with something in its hand only tells about itself when it is asked to start.
#[derive(Default)]
pub struct Carrier { wait: i32 }

impl Behavior for Carrier {
    fn name(&self) -> &'static str { "CarryToTrough" }

    fn check_extra_start_conditions(&mut self, cx: &mut BehaviorCx<'_>) -> bool {
        self.wait -= 1;
        if self.wait > 0 { return false; }
        self.wait = 5;
        let host = cx.host();
        if cx.mob().living().hand_item(host, Hand::Main).is_some() && let Some(level) = host.level(host.dimension()) {
            let golem = cx.mob().entity();
            with(|state| state.asks.push((level, golem)));
        }
        false
    }
}

/// A golem came back with its chunk.
pub fn joined(host: &dyn Host, golem: u32) {
    if let (Some(level), Some(golem)) = (host.level(host.dimension()), host.entity(golem)) { with(|state| state.joined.push((level, golem))); }
}

fn release(host: &mut dyn ServerHost, golem: EntityRef) {
    with(|state| state.trips.remove(&golem));
    let Some(mob) = host.mob(golem) else { return };
    mob.stop(host);
    mob.set_navigation_ticks(host, false);
    mob.set_no_ai(host, false);
    golem.remove_tag(host, MARK);
}

pub fn release_all(host: &mut dyn ServerHost) {
    let led: Vec<_> = with(|state| state.trips.keys().copied().collect());
    for golem in led { release(host, golem); }
}

fn most(host: &dyn Host, stack: &ItemStack) -> u32 { host.max_stack_size(stack.item()).unwrap_or(64) }

fn is_any_food(host: &dyn Host, item: ItemKey) -> bool { animals::KINDS.iter().filter_map(|kind| animals::eater(kind)).any(|one| feeding::is_food(host, item, one.food)) }

fn set_out(host: &mut dyn ServerHost, level: LevelRef, time: i64, golem: EntityRef) {
    if with(|state| state.trips.contains_key(&golem) || state.rests.contains_key(&golem)) { return; }
    let (Some(mob), Some(at)) = (host.mob(golem), golem.position(&*host)) else { return };
    let Some(carried) = mob.living().hand_item(&*host, Hand::Main) else { return };
    if !is_any_food(&*host, carried.item()) { return; }
    let Some(pos) = feeding::room(level, at, &carried, most(&*host, &carried)) else { return };
    // On a lead it carries nothing around, as in the game.
    if golem.nbt(host).is_none_or(|data| data.get(&"leash".into()).is_some()) { return; }
    golem.add_tag(host, MARK);
    if !mob.set_no_ai(host, true) || !mob.set_navigation_ticks(host, true) { release(host, golem); return; }
    with(|state| state.trips.insert(golem, Trip { level, pos, since: time, step: i64::MIN, was: [f64::MAX; 3], stuck: 0, there: None }));
}

/// Moves everything the golem carries into the trough.
///
/// The game keeps what a golem carries twice, and emptying the hand clears one of the two; the other
/// goes away when its data is loaded again. The golem gives before the trough takes, so that nothing
/// is ever there twice.
fn put(host: &mut dyn ServerHost, mob: MobRef, level: LevelRef, pos: [i32; 3], carried: ItemStack) {
    let (most, golem) = (most(&*host, &carried), mob.entity());
    if feeding::room(level, pos.map(f64::from), &carried, most) != Some(pos) || mob.living().set_hand_item(host, Hand::Main, None).is_err() { return; }
    let gave = golem.merge_nbt(host, Compound::from([("NoAI".into(), Tag::Byte(0))]));
    let took = gave && feeding::edit(host, level, pos, |there| {
        let had = match &there { Some(there) if !there.is_stackable_with(&carried) => return None, Some(there) => there.count(), None => 0 };
        let mut new = carried.clone();
        if had + carried.count() > most { return None; }
        new.set_count(had + carried.count()).ok()?;
        Some(Some(new))
    });
    if took { golem.play_sound(host, "minecraft:entity.copper_golem.item_drop", 1.0, 1.0); }
    else if let Some(mob) = host.mob(golem) { let _ = mob.living().set_hand_item(host, Hand::Main, Some(carried)); }
}
/// One tick of a golem on its way. False when the trip is over; then `Some` says for how long to rest.
fn lead(host: &mut dyn ServerHost, time: i64, golem: EntityRef, trip: &mut Trip) -> Result<(), Option<i64>> {
    let (Some(mob), Some(at)) = (host.mob(golem), golem.position(&*host)) else { return Err(None) };
    let Some(carried) = mob.living().hand_item(&*host, Hand::Main) else { return Err(None) };
    let middle = trip.pos.map(|axis| f64::from(axis) + 0.5);
    mob.look_at(host, middle);
    if let Some(since) = trip.there {
        if time - since < PUTTING { return Ok(()); }
        put(host, mob, trip.level, trip.pos, carried);
        return Err(None);
    }
    if (at[0] - middle[0]).hypot(at[2] - middle[2]) < 1.5 && (at[1] + 0.5 - middle[1]).abs() < 1.5 {
        mob.stop(host);
        trip.there = Some(time);
        return Ok(());
    }
    if trip.step > time { return Ok(()); }
    trip.step = time + STEP;
    // Someone may have filled or broken it meanwhile.
    let most = most(&*host, &carried);
    if feeding::room(trip.level, middle, &carried, most) != Some(trip.pos) { return Err(None); }
    let still = (0..3).all(|axis| (at[axis] - trip.was[axis]).abs() < 0.05);
    trip.stuck = if still { trip.stuck + 1 } else { 0 };
    trip.was = at;
    if trip.stuck >= STUCK || time - trip.since > PATIENCE { return Err(Some(REST)); }
    let to = [middle[0], f64::from(trip.pos[1]) + 1.0, middle[2]];
    let close = still && (at[0] - to[0]).hypot(at[2] - to[2]) < 4.0;
    if !close || mob.move_to_path(host, vec![PathNode::new(to)], 1.0).is_err() { mob.move_to(host, to, 1.0); }
    Ok(())
}

pub fn tick(host: &mut dyn ServerHost, level: LevelRef, time: i64) {
    let (asks, joined, trips) = with(|state| {
        state.rests.retain(|_, until| *until > time);
        (
            state.asks.extract_if(.., |(place, _)| *place == level).collect::<Vec<_>>(),
            state.joined.extract_if(.., |(place, _)| *place == level).collect::<Vec<_>>(),
            state.trips.extract_if(|_, trip| trip.level == level).collect::<Vec<_>>(),
        )
    });
    for (golem, mut trip) in trips {
        match lead(host, time, golem, &mut trip) {
            Ok(()) => { with(|state| state.trips.insert(golem, trip)); }
            Err(rest) => {
                release(host, golem);
                if let Some(rest) = rest { with(|state| state.rests.insert(golem, time + rest)); }
            }
        }
    }
    for (_, golem) in joined {
        if !with(|state| state.trips.contains_key(&golem)) && golem.tags(&*host).is_some_and(|tags| tags.iter().any(|tag| tag == MARK)) { release(host, golem); }
    }
    for (_, golem) in asks { set_out(host, level, time, golem); }
}