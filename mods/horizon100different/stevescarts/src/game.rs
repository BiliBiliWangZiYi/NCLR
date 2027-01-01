//! Thin helpers bridging StevesCarts2 pure rules and Horizon 26.4.1 host traits.

use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Cached registry id lookup tables.
struct Names {
    items: HashMap<ItemKey, &'static str>,
    item_keys: HashMap<&'static str, ItemKey>,
    blocks: HashMap<BlockKey, &'static str>,
}

static NAMES: OnceLock<Names> = OnceLock::new();

fn names(host: &dyn Host) -> &'static Names {
    NAMES.get_or_init(|| {
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let items: HashMap<ItemKey, &'static str> = host
            .item_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        let item_keys = items.iter().map(|(k, n)| (*n, *k)).collect();
        let blocks = host
            .block_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        Names { items, item_keys, blocks }
    })
}

pub fn item_name(host: &dyn Host, item: ItemKey) -> &'static str {
    names(host).items.get(&item).copied().unwrap_or("")
}

pub fn stack_id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    item_name(host, stack.item())
}

pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    names(host).item_keys.get(id).copied()
}

pub fn block_name(host: &dyn Host, block: Option<BlockKey>) -> &'static str {
    block.and_then(|b| names(host).blocks.get(&b).copied()).unwrap_or("")
}

pub fn current_level(host: &dyn Host) -> Option<LevelRef> {
    host.level(host.dimension())
}

pub fn block_name_at(host: &dyn Host, pos: [i32; 3]) -> &'static str {
    let Some(level) = current_level(host) else {
        return "";
    };
    block_name(host, level.block(host, pos))
}

pub fn read_be_nbt(host: &dyn Host, pos: [i32; 3]) -> Option<Compound> {
    let level = current_level(host)?;
    host.block_entity(level, pos)?.data(host)
}

pub fn write_be_nbt(host: &mut dyn ServerHost, pos: [i32; 3], nbt: Compound) -> bool {
    let Some(level) = current_level(host) else {
        return false;
    };
    let Some(be) = host.block_entity(level, pos) else {
        return false;
    };
    be.replace_data(host, nbt).is_ok_and(|ok| ok)
}

pub fn is_day(host: &dyn Host) -> bool {
    current_level(host)
        .and_then(|lvl| lvl.day_time(host))
        .map(|t| (t.rem_euclid(24_000)) < 12_000)
        .unwrap_or(true)
}

pub fn is_sneaking(host: &dyn Host, player: u128) -> bool {
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return false;
    };
    entity.is_shift_key_down(host).unwrap_or(false)
}

pub fn update_neighbors(host: &mut dyn ServerHost, pos: [i32; 3]) {
    let Some(level) = current_level(host) else {
        return;
    };
    let Some(state) = level.block_state(host, pos) else {
        return;
    };
    let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::Neighbours);
}

pub fn make_stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(item_key(host, id)?, count)
}

/// Mod string data component stored verbatim as NBT string tag.
pub struct StrComponent(pub &'static str);

impl Component for StrComponent {
    type Value = String;

    fn id(&self) -> &str {
        self.0
    }

    fn decode(&self, value: &Tag) -> Option<String> {
        match value {
            Tag::String(s) => Some(s.to_string_lossy()),
            _ => None,
        }
    }

    fn encode(&self, value: String) -> Tag {
        Tag::String(value.as_str().into())
    }
}

pub fn get_str_component(stack: &ItemStack, id: &'static str) -> Option<String> {
    stack.get(&StrComponent(id))
}

pub fn set_str_component(stack: &mut ItemStack, id: &'static str, value: impl Into<String>) {
    let _ = stack.set(&StrComponent(id), value.into());
}

pub fn nbt_str(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

pub fn nbt_f32(nbt: &Compound, key: &str) -> Option<f32> {
    match nbt.get(&key.into()) {
        Some(Tag::Float(v)) => Some(f32::from_bits(*v)),
        Some(Tag::Double(v)) => Some(f64::from_bits(*v) as f32),
        Some(Tag::Int(v)) => Some(*v as f32),
        _ => None,
    }
}

pub fn nbt_i32(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(i32::from(*v)),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Return a player as a living entity handle.
pub fn living(host: &dyn Host, player: u128) -> Option<LivingRef> {
    let entity = host.player(player)?.entity();
    host.living(entity)
}

/// Give `stack` into `player`'s inventory using `ENTITY_ITEMS`. Returns leftover if full.
pub fn give(host: &mut dyn ServerHost, player: u128, stack: ItemStack) -> Option<ItemStack> {
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return Some(stack);
    };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else {
        return Some(stack);
    };
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let inserted = host
        .transaction(|host, tx| {
            let mut rem = count;
            for slot in 0..items.size(host) {
                if rem == 0 {
                    break;
                }
                let took = items.insert(host, tx, slot, &resource, rem);
                rem -= took.min(rem);
            }
            Ok::<u32, ()>(count - rem)
        })
        .unwrap_or(0);
    resource.to_stack(count - inserted.min(count))
}

/// Consume one item from `player`'s `hand` (unless creative).
pub fn consume_one(host: &mut dyn ServerHost, player: u128, hand: Hand) -> bool {
    let Some(liv) = living(host, player) else { return false };
    let Some(held) = liv.hand_item(host, hand) else { return false };
    if host.player(player).and_then(|p| p.is_creative(host)) == Some(true) {
        return true;
    }
    let left = held.shrink(1);
    liv.set_hand_item(host, hand, left).is_ok_and(|c| c)
}


