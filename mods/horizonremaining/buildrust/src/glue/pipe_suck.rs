//! The obsidian pipe picking things up from the ground (`PipeItemsObsidian`).

use super::pipes::At;
use bc::Stack;
use bc::power::{Config, Power};
use bc::transport::items::{ItemPipe, NORMAL_SPEED};
use bc::transport::suck;
use mod_api::*;
use rekkit_hooks::{Game, bridge};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;

/// `entitiesDropped`: what each pipe dropped itself lately, and leaves on the ground.
static DROPPED: Mutex<BTreeMap<[i32; 3], VecDeque<EntityRef>>> = Mutex::new(BTreeMap::new());

pub fn forget(pos: [i32; 3]) {
    if let Ok(mut dropped) = DROPPED.lock() {
        dropped.remove(&pos);
    }
}

pub fn drop_item(game: &mut Game, pos: [i32; 3], stack: &Stack) {
    let Some(stack) = game.engine(&bridge::engine_stack(stack)) else {
        return;
    };
    let middle = pos.map(|c| f64::from(c) + 0.5);
    let level = game.level;
    let [x, y, z] = middle;
    let item = level.spawn_item(game.host, x, y, z, stack, 10);
    if let (Ok(Some(item)), Ok(mut dropped)) = (item, DROPPED.lock()) {
        let own = dropped.entry(pos).or_default();
        own.push_back(item);
        if own.len() > suck::REMEMBERED {
            own.pop_front();
        }
    }
}

/// What touches the pipe comes in for nothing; its MJ pulls the nearest thing in front of its mouth.
pub fn tick(game: &mut Game, at: &At, config: &Config, power: &mut Power, items: &mut ItemPipe) {
    let Some(mouth) = suck::mouth(at.joined) else {
        return;
    };
    let corner = at.pos.map(f64::from);
    for entity in within(game, corner, corner.map(|c| c + 1.0)) {
        pull(game, at, entity, 0, power, items, mouth);
    }
    if !power.works(config) {
        return;
    }
    for distance in 1..=suck::REACH {
        let (a, b) = suck::area(mouth, distance);
        let low = std::array::from_fn(|i| corner[i] + f64::from(a[i].min(b[i])));
        let high = std::array::from_fn(|i| corner[i] + f64::from(a[i].max(b[i])));
        for entity in within(game, low, high) {
            if pull(game, at, entity, distance, power, items, mouth)
                || distance == 1 && unload(game, entity, power, items, mouth)
            {
                return;
            }
        }
    }
    power.spend(suck::IDLE_MJ, suck::IDLE_MJ);
}

fn within(game: &Game, low: [f64; 3], high: [f64; 3]) -> Vec<EntityRef> {
    let found = game.level.entities_in(game.host, low, high);
    found.unwrap_or_default()
}

fn is_own(pos: [i32; 3], entity: EntityRef) -> bool {
    let dropped = DROPPED.lock();
    dropped.is_ok_and(|all| all.get(&pos).is_some_and(|own| own.contains(&entity)))
}

/// `canSuck` and `pullItemIntoPipe`: a dropped item or an arrow.
fn pull(
    game: &mut Game,
    at: &At,
    entity: EntityRef,
    distance: i32,
    power: &mut Power,
    items: &mut ItemPipe,
    mouth: bc::Direction,
) -> bool {
    if !suck::can(power, distance) || is_own(at.pos, entity) {
        return false;
    }
    let (stack, speed) = if let Some(item) = game.host.item_entity(entity) {
        let Some(lying) = item.stack(game.host) else {
            return false;
        };
        let mut stack = bridge::stack(&game.stack(&lying));
        let taken = suck::take(power, stack.count, distance);
        if taken == 0 {
            return false;
        }
        let motion = entity.velocity(game.host).unwrap_or_default();
        if taken == stack.count {
            entity.discard(game.host);
        } else {
            let mut left = stack.clone();
            left.count -= taken;
            let Some(left) = game.engine(&bridge::engine_stack(&left)) else {
                return false;
            };
            if let Err(error) = item.set_stack(game.host, left) {
                log::error!("an item under a pipe kept its size: {error:?}");
                return false;
            }
        }
        stack.count = taken;
        (stack, suck::speed(motion))
    } else if is_arrow(game, entity) {
        power.spend(distance as f32, distance as f32);
        entity.discard(game.host);
        (Stack::new("minecraft:arrow", 1), NORMAL_SPEED)
    } else {
        return false;
    };
    pop(game, at.pos);
    items.enter(stack, mouth, speed);
    true
}

fn is_arrow(game: &Game, entity: EntityRef) -> bool {
    let kind = entity.kind(game.host);
    kind.is_some_and(|kind| kind.id(game.host) == "minecraft:arrow")
}

/// An item out of a chest minecart in front of the mouth, for 1 MJ.
fn unload(
    game: &mut Game,
    cart: EntityRef,
    power: &mut Power,
    items: &mut ItemPipe,
    mouth: bc::Direction,
) -> bool {
    let kind = cart.kind(game.host);
    if kind.is_none_or(|kind| kind.id(game.host) != "minecraft:chest_minecart") {
        return false;
    }
    let Some(stack) = game.take_from_entity(cart, || power.spend(1.0, 1.0) == 1.0) else {
        return false;
    };
    items.enter(bridge::stack(&stack), mouth, NORMAL_SPEED);
    true
}

fn pop(game: &mut Game, pos: [i32; 3]) {
    let middle = pos.map(|c| f64::from(c) + 0.5);
    let roll = (game.game_time() * 31 + i64::from(pos[0])).rem_euclid(15) as f32 / 10.0 - 0.7;
    game.play_sound(
        "minecraft:entity.item.pickup",
        middle,
        0.2,
        (roll * 0.7 + 1.0) * 2.0,
    );
}
