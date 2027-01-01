//! Thin helpers bridging pure rules and Horizon 0342a42 host traits.

use crate::rules::SingleSlotBuffer;
use mod_api::*;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Cached mapping between Horizon keys and string IDs (registries are fixed per session).
pub struct Names {
    items: HashMap<ItemKey, &'static str>,
    item_keys: HashMap<&'static str, ItemKey>,
    blocks: HashMap<BlockKey, &'static str>,
}

static NAMES: OnceLock<Names> = OnceLock::new();

pub fn ensure_names(host: &dyn Host) -> &'static Names {
    NAMES.get_or_init(|| {
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let items: HashMap<ItemKey, &'static str> = host
            .item_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        let item_keys = items.iter().map(|(k, n)| (*n, *k)).collect();
        let blocks: HashMap<BlockKey, &'static str> = host
            .block_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        Names {
            items,
            item_keys,
            blocks,
        }
    })
}

/// Look up an item ID string from its key.
pub fn item_name(host: &dyn Host, item: ItemKey) -> &'static str {
    ensure_names(host).items.get(&item).copied().unwrap_or("")
}

/// Look up an item ID string where no `Host` is available (once initialized).
pub fn known_item_name(item: ItemKey) -> &'static str {
    NAMES
        .get()
        .and_then(|n| n.items.get(&item).copied())
        .unwrap_or("")
}

/// Look up an `ItemKey` where no `Host` is available (once initialized).
pub fn known_item_key(id: &str) -> Option<ItemKey> {
    NAMES.get().and_then(|n| n.item_keys.get(id).copied())
}

/// Look up an item ID string from a stack.
pub fn stack_id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    item_name(host, stack.item())
}

/// Look up an `ItemKey` from its string ID.
pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    ensure_names(host).item_keys.get(id).copied()
}

/// Look up a block ID string from its key.
pub fn block_name(host: &dyn Host, block: BlockKey) -> &'static str {
    ensure_names(host).blocks.get(&block).copied().unwrap_or("")
}

/// Look up a block ID string from a `BlockState`.
pub fn block_name_of_state(host: &dyn Host, state: BlockState) -> &'static str {
    block_name(host, state.block())
}

/// Construct a plain `ItemStack` by ID and count.
pub fn make_stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    if count == 0 {
        return None;
    }
    ItemStack::new(item_key(host, id)?, count)
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Count how many of `item_id` a player holds in their inventory.
pub fn count_player_item(host: &mut dyn ServerHost, player: u128, item_id: &str) -> u32 {
    let Some(target) = item_key(host, item_id) else {
        return 0;
    };
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return 0;
    };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else {
        return 0;
    };
    let mut total = 0u32;
    let count = items.size(host);
    for slot in 0..count {
        if let Some(res) = items.resource(host, slot)
            && res.item() == target
        {
            total = total.saturating_add(items.amount(host, slot));
        }
    }
    total
}

/// Extract exactly `count` of `item_id` from a player's inventory transactionally.
/// Returns `true` if the full amount was removed.
pub fn take_player_item(host: &mut dyn ServerHost, player: u128, item_id: &str, count: u32) -> bool {
    if count == 0 {
        return true;
    }
    let Some(stack) = make_stack(host, item_id, 1) else {
        return false;
    };
    let resource = ItemResource::of(&stack);
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return false;
    };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else {
        return false;
    };
    let extracted = host
        .transaction(|host, tx| {
            let mut left = count;
            let slots = items.size(host);
            for slot in 0..slots {
                if left == 0 {
                    break;
                }
                let taken = items.extract(host, tx, slot, &resource, left);
                left = left.saturating_sub(taken);
            }
            if left == 0 {
                Ok(count)
            } else {
                Err(())
            }
        })
        .unwrap_or(0);
    extracted == count
}

/// Give `count` of `item_id` to a player via `ENTITY_ITEMS` transactionally. Returns leftover count.
pub fn give_player_item(host: &mut dyn ServerHost, player: u128, item_id: &str, count: u32) -> u32 {
    if count == 0 {
        return 0;
    }
    let Some(stack) = make_stack(host, item_id, count) else {
        return count;
    };
    let resource = ItemResource::of(&stack);
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return count;
    };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else {
        return count;
    };
    let inserted = host
        .transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &resource, count)))
        .unwrap_or(0);
    count.saturating_sub(inserted)
}

/// Read an integer tag from a compound.
pub fn nbt_int(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(i32::from(*v)),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

/// Read a string tag from a compound.
pub fn nbt_str(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Read our single-slot buffer from block entity NBT (`SlotItem`, `SlotCount`, `TickTimer`).
pub fn read_slot_buffer(data: &Compound) -> (SingleSlotBuffer, i32) {
    let item_id = nbt_str(data, "SlotItem").filter(|s| !s.is_empty());
    let count = nbt_int(data, "SlotCount").unwrap_or(0).max(0) as u32;
    let timer = nbt_int(data, "TickTimer").unwrap_or(0);
    let buf = if item_id.is_some() && count > 0 {
        SingleSlotBuffer { item_id, count }
    } else {
        SingleSlotBuffer::empty()
    };
    (buf, timer)
}

/// Write our single-slot buffer back into a compound.
pub fn write_slot_buffer(data: &mut Compound, buf: &SingleSlotBuffer, timer: i32) {
    if let Some(id) = &buf.item_id
        && buf.count > 0
    {
        data.insert("SlotItem".into(), Tag::String(id.as_str().into()));
        data.insert("SlotCount".into(), Tag::Int(buf.count as i32));
    } else {
        data.insert("SlotItem".into(), Tag::String("".into()));
        data.insert("SlotCount".into(), Tag::Int(0));
    }
    data.insert("TickTimer".into(), Tag::Int(timer));
}

/// Set a block at `pos` to `target_block_id` and apply an integer property (e.g. `moisture`).
pub fn set_block_with_int_prop(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    target_block_id: &str,
    prop: &str,
    value: i32,
) -> bool {
    let Some(base) = host.block_state_id(target_block_id) else {
        return false;
    };
    let ok = level
        .set_block(
            host,
            pos,
            base,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        )
        .unwrap_or(false);
    if ok {
        let _ = host.set_block_property(pos, prop, &value.to_string());
    }
    ok
}
