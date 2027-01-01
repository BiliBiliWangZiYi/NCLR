//! Thin helpers bridging rules and Horizon host traits.

use mod_api::*;

/// Lock a mutex, recovering cleanly from poisoning.
pub fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Look up the registry ID of a block at `pos` in the current dimension.
pub fn block_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> String {
    level
        .block(host, pos)
        .map(|k| k.id(host))
        .unwrap_or_else(|| "minecraft:air".to_string())
}

/// Look up an item's registry ID.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Read an item key by registry ID.
pub fn find_item(host: &dyn Host, id: &str) -> Option<ItemKey> {
    host.item_keys().into_iter().find(|k| k.id(host) == id)
}

/// Give `count` of `item_id` to `player` if present and the item exists.
pub fn give_item(host: &mut dyn ServerHost, player: u128, item_id: &str, count: u32) -> bool {
    let Some(item_key) = find_item(host, item_id) else {
        return false;
    };
    let Some(stack) = ItemStack::new(item_key, count) else {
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
        .transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &resource, count)))
        .unwrap_or(0);
    went > 0
}

/// Consume one item from `player`'s `hand` (no-op in creative).
pub fn consume_one(host: &mut dyn ServerHost, player: u128, hand: Hand) -> bool {
    if host
        .player(player)
        .and_then(|p| p.is_creative(host))
        == Some(true)
    {
        return true;
    }
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return false;
    };
    let Some(living) = host.living(entity) else {
        return false;
    };
    let Some(held) = living.hand_item(host, hand) else {
        return false;
    };
    let left = held.shrink(1);
    living.set_hand_item(host, hand, left).is_ok_and(|c| c)
}

/// Set a block state by id at `pos`.
#[allow(dead_code)]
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

/// Read a string key from an NBT compound.
pub fn nbt_str(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Read an i32 key from an NBT compound.
pub fn nbt_i32(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(i32::from(*v)),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

/// Read a bool key from an NBT compound.
pub fn nbt_bool(nbt: &Compound, key: &str) -> Option<bool> {
    match nbt.get(&key.into()) {
        Some(Tag::Byte(v)) => Some(*v != 0),
        _ => None,
    }
}

/// Read an f32 key from an NBT compound.
pub fn nbt_f32(nbt: &Compound, key: &str) -> Option<f32> {
    match nbt.get(&key.into()) {
        Some(Tag::Float(v)) => Some(f32::from_bits(*v)),
        Some(Tag::Double(v)) => Some(f64::from_bits(*v) as f32),
        _ => None,
    }
}

/// Play a sound at block center `pos`.
pub fn play_sound(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], sound: &str) {
    let at = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ];
    let _ = level.play_sound(host, sound, at, SoundSource::Blocks, 0.7, 0.9);
}

/// Get horizontal facing property at `pos` (defaults to `"north"`).
pub fn facing_property(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> String {
    level
        .block_property(host, pos, "facing")
        .unwrap_or_else(|| "north".to_string())
}

/// Update a single blockstate property on the server when the block declares it.
pub fn set_block_prop(host: &mut dyn ServerHost, pos: [i32; 3], key: &str, value: &str) -> bool {
    host.set_block_property(pos, key, value)
}

/// Compute horizontal facing toward the placing player from `PlacementContext::yaw` (degrees).
pub fn placement_facing(ctx: &PlacementContext) -> &'static str {
    let yaw = ctx.yaw.rem_euclid(360.0);
    if !(45.0..315.0).contains(&yaw) {
        // Player looks south (+Z), so block front faces north (-Z).
        "north"
    } else if yaw < 135.0 {
        // Player looks west (-X), so block front faces east (+X).
        "east"
    } else if yaw < 225.0 {
        // Player looks north (-Z), so block front faces south (+Z).
        "south"
    } else {
        // Player looks east (+X), so block front faces west (-X).
        "west"
    }
}

/// Compute `facing` state override for horizontal-facing blocks.
pub fn state_with_horizontal_facing(
    level: &dyn LevelHost,
    event: &StateForPlacementEvent<'_>,
) -> Option<Option<BlockState>> {
    let facing = placement_facing(event.context);
    level
        .state_with_property(event.state, "facing", facing)
        .map(Some)
}
