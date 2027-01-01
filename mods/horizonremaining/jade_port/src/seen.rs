//! What Java's client knows of a living entity by itself (synced data, attributes, equipment), for
//! servers without Jade: Horizon's client keeps it for the local player only.
use crate::accessor::{EntityAcc, SLOTS, put, put_item};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// Final values of the first two, base values of the others.
pub const ATTRIBUTES: [(&str, &str); 4] = [
    ("max", "minecraft:max_health"),
    ("armor", "minecraft:armor"),
    ("jump", "minecraft:jump_strength"),
    ("speed", "minecraft:movement_speed"),
];

#[derive(Default)]
struct Seen {
    health: Option<f32>,
    frozen: i32,
    attributes: [Option<f64>; 4],
}

/// What the game holds of the entity looked at (`src/game/tick.rs`).
#[derive(Default)]
pub struct Held {
    pub id: u32,
    pub baby: bool,
    pub equipment: Vec<Option<ItemStack>>,
}

#[derive(Default)]
struct State {
    seen: HashMap<i32, Seen>,
    wanted: Option<u32>,
    held: Held,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(&mut STATE.lock().unwrap_or_else(|e| e.into_inner()))
}

pub fn clear() {
    with(|s| *s = State::default());
}
pub fn forget(id: i32) {
    with(|s| s.seen.remove(&id));
}
pub fn health(id: i32, health: f32) {
    with(|s| s.seen.entry(id).or_default().health = Some(health));
}
pub fn frozen(id: i32, ticks: i32) {
    with(|s| s.seen.entry(id).or_default().frozen = ticks);
}
pub fn attribute(id: i32, index: usize, value: f64) {
    with(|s| s.seen.entry(id).or_default().attributes[index] = Some(value));
}
/// The entity a tooltip asked for since the last call.
pub fn wanted() -> Option<u32> {
    with(|s| s.wanted.take())
}
pub fn hold(held: Held) {
    with(|s| s.held = held);
}

/// `living_view` out of the client's own knowledge.
pub fn view(host: &dyn Host, e: &EntityAcc) -> Tag {
    let id = e.entity.id();
    let mut c = Compound::new();
    with(|s| {
        s.wanted = Some(id);
        let none = Seen::default();
        let seen = s.seen.get(&(id as i32)).unwrap_or(&none);
        for (i, (key, name)) in ATTRIBUTES.into_iter().enumerate() {
            let value = seen.attributes[i].or_else(|| host.entity_type_default_attribute(&e.kind, name));
            if let Some(v) = value {
                put(&mut c, key, Tag::Double(v.to_bits()));
            }
        }
        if let Some(v) = seen.health {
            put(&mut c, "health", Tag::Double(f64::from(v).to_bits()));
        }
        put(&mut c, "frozen", Tag::Int(seen.frozen));
        put(&mut c, "alive", Tag::Byte(i8::from(seen.health.is_none_or(|v| v > 0.0))));
        if s.held.id == id {
            put(&mut c, "baby", Tag::Byte(i8::from(s.held.baby)));
            for ((_, name), stack) in SLOTS.into_iter().zip(&s.held.equipment) {
                if let Some(stack) = stack {
                    put(&mut c, name, put_item(host, Some(stack), stack.count().into()));
                }
            }
        }
    });
    Tag::Compound(c)
}
