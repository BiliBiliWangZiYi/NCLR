//! Thin helpers bridging pure Utilitarian rules and Horizon host traits.

use mod_api::*;
use std::sync::{Mutex, MutexGuard};

/// Lock a mutex, recovering cleanly if poisoned.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Look up a block state id and place it at `pos` with neighbor and client updates.
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else {
        return false;
    };
    level
        .set_block(
            host,
            pos,
            state,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        )
        .unwrap_or(false)
}

/// Check whether the block at `pos` in `level` is air (or empty).
pub fn is_air(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(key) = level.block(host, pos) else {
        return false;
    };
    let name = key.id(host);
    name.is_empty()
        || matches!(
            name.as_str(),
            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
        )
}

/// Return the registry string ID of a `BlockState` (`"namespace:path"`), or empty string.
pub fn block_id(host: &dyn Host, state: BlockState) -> String {
    state.block().id(host)
}

/// Return the registry string ID of a `BlockKey`.
pub fn block_key_name(host: &dyn Host, key: BlockKey) -> String {
    key.id(host)
}

/// Return the registry string ID of an `ItemKey`.
pub fn item_id(host: &dyn Host, key: ItemKey) -> String {
    key.id(host)
}

/// Look up an `ItemKey` by string id (`"namespace:path"`).
pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    let ident = Identifier::parse(id).ok()?;
    host.item_key(&ident)
}

/// Give `count` of `item_id_str` to `player` via `ENTITY_ITEMS` transaction.
pub fn give_item(host: &mut dyn ServerHost, player: u128, item_id_str: &str, count: u32) -> bool {
    let Some(key) = item_key(host, item_id_str) else {
        return false;
    };
    let Some(stack) = ItemStack::new(key, count) else {
        return false;
    };
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return false;
    };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else {
        return false;
    };
    let resource = ItemResource::of(&stack);
    let went = host
        .transaction(|host, tx| {
            let slots = items.size(host);
            let mut left = count;
            for slot in 0..slots {
                if left == 0 {
                    break;
                }
                let took = items.insert(host, tx, slot, &resource, left);
                left = left.saturating_sub(took);
            }
            Ok::<u32, ()>(count - left)
        })
        .unwrap_or(0);
    went > 0
}

/// Read a boolean custom component from an `ItemStack`.
pub struct BoolComponent(pub &'static str);

impl Component for BoolComponent {
    type Value = bool;
    fn id(&self) -> &str {
        self.0
    }
    fn decode(&self, value: &Tag) -> Option<bool> {
        match value {
            Tag::Byte(b) => Some(*b != 0),
            Tag::Int(i) => Some(*i != 0),
            _ => None,
        }
    }
    fn encode(&self, value: bool) -> Tag {
        Tag::Byte(i8::from(value))
    }
}

/// Read a boolean component value, defaulting to `false`.
pub fn get_bool_component(stack: &ItemStack, id: &'static str) -> bool {
    stack.get(&BoolComponent(id)).unwrap_or(false)
}

/// Write a boolean component value.
pub fn set_bool_component(stack: &mut ItemStack, id: &'static str, value: bool) {
    let _ = stack.set(&BoolComponent(id), value);
}

/// Notify neighbors around `pos` that its redstone/block state changed.
pub fn update_neighbors(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
) {
    let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::Neighbours);
}

/// Drop an item entity at the center of `pos`.
pub fn drop_item_at(
    host: &mut dyn ServerHost,
    dimension: &str,
    pos: [i32; 3],
    item_name: &str,
    count: u32,
) -> bool {
    let Some(key) = item_key(host, item_name) else {
        return false;
    };
    let Some(stack) = ItemStack::new(key, count) else {
        return false;
    };
    let Some(item_nbt) = stack.to_nbt(host) else {
        return false;
    };
    let mut nbt = Compound::new();
    nbt.insert("Item".into(), Tag::Compound(item_nbt));
    nbt.insert("PickupDelay".into(), Tag::Short(10));
    let at = [
        pos[0] as f64 + 0.5,
        pos[1] as f64 + 0.5,
        pos[2] as f64 + 0.5,
    ];
    host.summon(dimension, "minecraft:item", at, nbt).is_some()
}

/// Return true if `player` is currently sneaking (shift key held).
pub fn is_sneaking(host: &dyn ServerHost, player: u128) -> bool {
    host.player(player)
        .map(PlayerRef::entity)
        .is_some_and(|e| e.is_shift_key_down(host).unwrap_or(false))
}

/// Shrink the item in `player`'s `hand` by 1 (clears hand when count reaches 0).
pub fn shrink_hand_item(host: &mut dyn ServerHost, player: u128, hand: Hand, stack: &ItemStack) {
    let Some(living) = host.player(player).and_then(|p| host.living(p.entity())) else {
        return;
    };
    let left = stack.count().saturating_sub(1);
    let next = if left == 0 {
        None
    } else {
        ItemStack::new(stack.item(), left)
    };
    let _ = living.set_hand_item(host, hand, next);
}

/// Read an integer tag from an entity's NBT compound.
pub fn entity_nbt_int(host: &mut dyn ServerHost, entity: EntityRef, key: &str) -> Option<i32> {
    let nbt = entity.nbt(host)?;
    let val = nbt
        .iter()
        .find(|(k, _)| k.to_string().ok().as_deref() == Some(key))
        .map(|(_, v)| v)?;
    match val {
        Tag::Int(v) => Some(*v),
        Tag::Byte(v) => Some(*v as i32),
        Tag::Short(v) => Some(*v as i32),
        Tag::Long(v) => Some(*v as i32),
        _ => None,
    }
}

/// Consume 1 item from `slot` in `player`'s `ENTITY_ITEMS` capability inside a transaction.
pub fn consume_one_from_slot(host: &mut dyn ServerHost, player: u128, slot: usize) -> bool {
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return false;
    };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else {
        return false;
    };
    let Some(res) = items.resource(host, slot) else {
        return false;
    };
    host.transaction(|host, tx| {
        let extracted = items.extract(host, tx, slot, &res, 1);
        Ok::<bool, ()>(extracted > 0)
    })
    .unwrap_or(false)
}
