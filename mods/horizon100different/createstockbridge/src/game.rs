//! Thin helpers bridging `rules.rs` and Horizon host traits / NBT storage.

use crate::rules::{self, BridgeState};
use mod_api::*;
use std::sync::{Mutex, MutexGuard};

/// Lock a mutex, recovering cleanly from poisoning.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Convert a `DimensionKey` into its canonical dimension id string.
pub fn dim_string(key: DimensionKey) -> String {
    match key {
        DimensionKey::OVERWORLD => "minecraft:overworld".to_owned(),
        DimensionKey::NETHER => "minecraft:the_nether".to_owned(),
        DimensionKey::END => "minecraft:the_end".to_owned(),
        other => format!("dimension:{other:?}"),
    }
}

/// Convert a `LevelDimension` into its canonical dimension id string.
pub fn level_dim_string(dim: LevelDimension) -> String {
    match dim {
        LevelDimension::Overworld => "minecraft:overworld".to_owned(),
        LevelDimension::Nether => "minecraft:the_nether".to_owned(),
        LevelDimension::End => "minecraft:the_end".to_owned(),
        LevelDimension::Custom(k) => k.to_string(),
    }
}

/// Resolve an item stack's registry id using the host's item key lookup.
pub fn stack_item_id(host: &dyn Host, stack: &ItemStack) -> String {
    let key = stack.item();
    host.item_ids()
        .into_iter()
        .find(|id| host.item_key(id) == Some(key))
        .map(|id| id.to_string())
        .unwrap_or_default()
}

/// Create a plain `ItemStack` from a registry id and count.
pub fn make_stack(host: &dyn Host, item_id: &str, count: u32) -> Option<ItemStack> {
    let ident = Identifier::parse(item_id).ok()?;
    let key = host.item_key(&ident)?;
    ItemStack::new(key, count)
}

/// Read a string tag from an NBT compound.
pub fn nbt_get_str(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Read an int tag from an NBT compound.
pub fn nbt_get_i32(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        _ => None,
    }
}

/// Read a long tag from an NBT compound.
pub fn nbt_get_i64(nbt: &Compound, key: &str) -> Option<i64> {
    match nbt.get(&key.into()) {
        Some(Tag::Long(v)) => Some(*v),
        _ => None,
    }
}

/// Read a byte tag from an NBT compound.
pub fn nbt_get_u8(nbt: &Compound, key: &str) -> Option<u8> {
    match nbt.get(&key.into()) {
        Some(Tag::Byte(v)) => Some((*v).max(0) as u8),
        _ => None,
    }
}

/// Put a string tag into an NBT compound.
pub fn nbt_put_str(nbt: &mut Compound, key: &str, value: &str) {
    nbt.insert(key.into(), Tag::String(value.into()));
}

/// Put an int tag into an NBT compound.
pub fn nbt_put_i32(nbt: &mut Compound, key: &str, value: i32) {
    nbt.insert(key.into(), Tag::Int(value));
}

/// Put a long tag into an NBT compound.
pub fn nbt_put_i64(nbt: &mut Compound, key: &str, value: i64) {
    nbt.insert(key.into(), Tag::Long(value));
}

/// Put a byte tag into an NBT compound.
pub fn nbt_put_u8(nbt: &mut Compound, key: &str, value: u8) {
    nbt.insert(key.into(), Tag::Byte(value as i8));
}

/// Decode a `BridgeState` from a block entity's NBT compound.
pub fn read_bridge_nbt(nbt: &Compound) -> BridgeState {
    let mut state = BridgeState::default();
    if let Some(freq_s) = nbt_get_str(nbt, "freq")
        && let Some(freq) = rules::parse_freq_id(&freq_s)
    {
        state.freq_id = freq;
    }
    if let Some(addr) = nbt_get_str(nbt, "address") {
        state.set_address(&addr);
    }
    if let Some(prio) = nbt_get_i32(nbt, "priority") {
        state.set_priority(prio);
    }
    if let Some(redstone) = nbt_get_u8(nbt, "redstone") {
        state.set_redstone_power(redstone);
    }
    if let Some(online) = nbt_get_u8(nbt, "online") {
        state.online = online != 0;
    }
    if let Some(Tag::List(list)) = nbt.get(&"requests".into()) {
        for tag in list.iter() {
            if let Tag::Compound(entry) = tag
                && let (Some(item), Some(cnt)) = (nbt_get_str(entry, "item"), nbt_get_i64(entry, "cnt"))
                && cnt > 0
            {
                *state.item_requests.entry(item).or_insert(0) += cnt;
            }
        }
    }
    if let Some(Tag::List(list)) = nbt.get(&"stock".into()) {
        for tag in list.iter() {
            if let Tag::Compound(entry) = tag
                && let (Some(item), Some(cnt)) = (nbt_get_str(entry, "item"), nbt_get_i64(entry, "cnt"))
                && cnt > 0
            {
                *state.local_stock.entry(item).or_insert(0) += cnt;
            }
        }
    }
    state
}

/// Encode a `BridgeState` into a block entity's NBT compound.
pub fn write_bridge_nbt(nbt: &mut Compound, state: &BridgeState) {
    nbt_put_str(nbt, "freq", &rules::format_uuid(state.freq_id));
    nbt_put_str(nbt, "address", &state.recipe_address);
    nbt_put_i32(nbt, "priority", state.priority);
    nbt_put_u8(nbt, "redstone", state.redstone_power);
    nbt_put_u8(nbt, "online", u8::from(state.online));

    let mut req_list = Vec::with_capacity(state.item_requests.len());
    for (item, &cnt) in &state.item_requests {
        if cnt > 0 {
            let mut c = Compound::new();
            nbt_put_str(&mut c, "item", item);
            nbt_put_i64(&mut c, "cnt", cnt);
            req_list.push(Tag::Compound(c));
        }
    }
    nbt.insert("requests".into(), Tag::List(req_list));

    let mut stock_list = Vec::with_capacity(state.local_stock.len());
    for (item, &cnt) in &state.local_stock {
        if cnt > 0 {
            let mut c = Compound::new();
            nbt_put_str(&mut c, "item", item);
            nbt_put_i64(&mut c, "cnt", cnt);
            stock_list.push(Tag::Compound(c));
        }
    }
    nbt.insert("stock".into(), Tag::List(stock_list));
}

/// Build the initial NBT compound for a newly placed AE Stock Bridge.
pub fn initial_bridge_nbt() -> Compound {
    let mut nbt = Compound::new();
    write_bridge_nbt(&mut nbt, &BridgeState::default());
    nbt
}

/// Build the client sync update tag for an AE Stock Bridge.
pub fn bridge_update_tag(nbt: &Compound) -> Compound {
    let state = read_bridge_nbt(nbt);
    let mut tag = Compound::new();
    nbt_put_str(&mut tag, "freq", &rules::format_uuid(state.freq_id));
    nbt_put_str(&mut tag, "address", &state.recipe_address);
    nbt_put_i32(&mut tag, "priority", state.priority);
    nbt_put_u8(&mut tag, "powered", u8::from(state.is_powered()));
    tag
}

/// Format a concise status readout for chat / command feedback.
pub fn format_bridge_summary(pos: [i32; 3], state: &BridgeState) -> String {
    let addr = if state.recipe_address.is_empty() {
        "<unset>"
    } else {
        state.recipe_address.as_str()
    };
    let freq = if state.freq_id == 0 {
        "<unbound>".to_owned()
    } else {
        rules::format_uuid(state.freq_id)
    };
    let total_stock: i64 = state.local_stock.values().copied().sum();
    let total_req: i64 = state.item_requests.values().copied().sum();
    let patterns = state.available_patterns().len();
    format!(
        "[AE Stock Bridge @ {},{},{}] addr={} prio={} freq={} redstone={} packager={} online={} stock={} req={} patterns={}",
        pos[0],
        pos[1],
        pos[2],
        addr,
        state.priority,
        freq,
        state.redstone_power,
        if state.is_packager_enabled() { "on" } else { "off" },
        if state.online { "yes" } else { "no" },
        total_stock,
        total_req,
        patterns,
    )
}

/// Format the virtual AE patterns exposed from the remote stock summary.
pub fn format_patterns_list(pos: [i32; 3], state: &BridgeState) -> String {
    let patterns = state.available_patterns();
    if patterns.is_empty() {
        return format!(
            "[AE Stock Bridge @ {},{},{}] no remote patterns available.",
            pos[0], pos[1], pos[2]
        );
    }
    let entries: Vec<String> = patterns
        .iter()
        .map(|id| {
            let cnt = state.remote_summary.get(id).copied().unwrap_or(0);
            format!("{id} x{cnt}")
        })
        .collect();
    format!(
        "[AE Stock Bridge @ {},{},{}] patterns ({}): {}",
        pos[0],
        pos[1],
        pos[2],
        entries.len(),
        entries.join(", ")
    )
}
