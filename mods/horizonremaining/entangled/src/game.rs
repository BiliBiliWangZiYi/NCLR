//! Thin Horizon host helpers bridging pure `rules` logic and Horizon 26.4.1 host traits.

use crate::rules::{
    self, BINDER_TARGET_COMPONENT, BLOCK_BINDING_COMPONENT, BLOCK_ID, BinderTarget, BindingState,
    INVALID_TARGETS_TAG,
};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

/// Lock a mutex recovering from poisoning so mod hooks never cascade-panic.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Custom NBT-backed data component wrapper.
pub struct NbtComponent(pub &'static str);

impl Component for NbtComponent {
    type Value = Tag;
    fn id(&self) -> &str {
        self.0
    }
    fn decode(&self, value: &Tag) -> Option<Tag> {
        Some(value.clone())
    }
    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// Construct a `Tag::String` from a `&str`.
pub fn tag_str(s: &str) -> Tag {
    Tag::String(s.into())
}

/// Read a string field from an NBT compound.
pub fn nbt_str(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Read an integer field from an NBT compound.
pub fn nbt_i32(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(i32::from(*v)),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

/// Read a boolean field from an NBT compound (`Byte` 0/1).
pub fn nbt_bool(nbt: &Compound, key: &str) -> Option<bool> {
    match nbt.get(&key.into()) {
        Some(Tag::Byte(v)) => Some(*v != 0),
        Some(Tag::Int(v)) => Some(*v != 0),
        _ => None,
    }
}

/// Read a compound component from an item stack.
pub fn get_compound_component(stack: &ItemStack, id: &'static str) -> Option<Compound> {
    match stack.get(&NbtComponent(id))? {
        Tag::Compound(c) => Some(c),
        _ => None,
    }
}

/// Write a compound component to an item stack.
pub fn set_compound_component(stack: &mut ItemStack, id: &'static str, value: Compound) {
    let _ = stack.set(&NbtComponent(id), Tag::Compound(value));
}

/// Remove a component from an item stack.
pub fn remove_component(stack: &mut ItemStack, id: &'static str) {
    let _ = stack.remove(&NbtComponent(id));
}

/// Read the binder's selected target from `entangled:binder_target`.
pub fn read_binder_target(stack: &ItemStack) -> Option<BinderTarget> {
    let c = get_compound_component(stack, BINDER_TARGET_COMPONENT)?;
    let dimension = nbt_str(&c, rules::nbt_keys::DIMENSION)?;
    let x = nbt_i32(&c, "x").or_else(|| nbt_i32(&c, rules::nbt_keys::BOUND_X))?;
    let y = nbt_i32(&c, "y").or_else(|| nbt_i32(&c, rules::nbt_keys::BOUND_Y))?;
    let z = nbt_i32(&c, "z").or_else(|| nbt_i32(&c, rules::nbt_keys::BOUND_Z))?;
    let block_id = nbt_str(&c, rules::nbt_keys::BLOCK_ID);
    Some(BinderTarget {
        dimension,
        pos: [x, y, z],
        block_id,
    })
}

/// Write a binder's selected target to `entangled:binder_target`.
pub fn write_binder_target(stack: &mut ItemStack, target: &BinderTarget) {
    let mut c = Compound::new();
    c.insert(rules::nbt_keys::DIMENSION.into(), tag_str(&target.dimension));
    c.insert("x".into(), Tag::Int(target.pos[0]));
    c.insert("y".into(), Tag::Int(target.pos[1]));
    c.insert("z".into(), Tag::Int(target.pos[2]));
    if let Some(id) = &target.block_id {
        c.insert(rules::nbt_keys::BLOCK_ID.into(), tag_str(id));
    }
    set_compound_component(stack, BINDER_TARGET_COMPONENT, c);
}

/// Clear a binder's target selection.
pub fn clear_binder_target(stack: &mut ItemStack) {
    remove_component(stack, BINDER_TARGET_COMPONENT);
}

/// Read an Entangled Block's binding state from a block entity NBT compound or item component.
pub fn read_binding(data: &Compound) -> BindingState {
    let mut state = BindingState::default();
    let bound = nbt_bool(data, rules::nbt_keys::BOUND).unwrap_or(false);
    if !bound {
        return state;
    }
    state.bound = true;
    state.valid = nbt_bool(data, rules::nbt_keys::VALID).unwrap_or(true);
    let x = nbt_i32(data, rules::nbt_keys::BOUND_X).unwrap_or(0);
    let y = nbt_i32(data, rules::nbt_keys::BOUND_Y).unwrap_or(0);
    let z = nbt_i32(data, rules::nbt_keys::BOUND_Z).unwrap_or(0);
    state.target_pos = Some([x, y, z]);
    state.target_dimension = nbt_str(data, rules::nbt_keys::DIMENSION);
    state.cached_block_id = nbt_str(data, rules::nbt_keys::BLOCK_ID);
    for i in 0..6 {
        let rk = rules::nbt_keys::redstone_key(i);
        let dk = rules::nbt_keys::direct_redstone_key(i);
        state.redstone.weak[i] = rules::RedstoneCache::clamp_signal(nbt_i32(data, &rk).unwrap_or(0));
        state.redstone.direct[i] =
            rules::RedstoneCache::clamp_signal(nbt_i32(data, &dk).unwrap_or(0));
    }
    state.redstone.analog = nbt_i32(data, rules::nbt_keys::ANALOG).unwrap_or(-1);
    state
}

/// Serialize an Entangled Block's binding state into an NBT compound.
pub fn write_binding(state: &BindingState) -> Compound {
    let mut c = Compound::new();
    if !state.bound {
        c.insert(rules::nbt_keys::BOUND.into(), Tag::Byte(0));
        return c;
    }
    c.insert(rules::nbt_keys::BOUND.into(), Tag::Byte(1));
    c.insert(rules::nbt_keys::VALID.into(), Tag::Byte(i8::from(state.valid)));
    if let Some([x, y, z]) = state.target_pos {
        c.insert(rules::nbt_keys::BOUND_X.into(), Tag::Int(x));
        c.insert(rules::nbt_keys::BOUND_Y.into(), Tag::Int(y));
        c.insert(rules::nbt_keys::BOUND_Z.into(), Tag::Int(z));
    }
    if let Some(dim) = &state.target_dimension {
        c.insert(rules::nbt_keys::DIMENSION.into(), tag_str(dim));
    }
    if let Some(id) = &state.cached_block_id {
        c.insert(rules::nbt_keys::BLOCK_ID.into(), tag_str(id));
    }
    for i in 0..6 {
        let rk = rules::nbt_keys::redstone_key(i);
        let dk = rules::nbt_keys::direct_redstone_key(i);
        c.insert(rk.as_str().into(), Tag::Int(i32::from(state.redstone.weak[i])));
        c.insert(dk.as_str().into(), Tag::Int(i32::from(state.redstone.direct[i])));
    }
    c.insert(rules::nbt_keys::ANALOG.into(), Tag::Int(state.redstone.analog));
    c
}

/// Read an optional carried binding on an `entangled:block` item stack.
pub fn read_item_binding(stack: &ItemStack) -> Option<BindingState> {
    let c = get_compound_component(stack, BLOCK_BINDING_COMPONENT)?;
    let state = read_binding(&c);
    if state.bound && state.target_dimension.is_some() && state.target_pos.is_some() {
        Some(state)
    } else {
        None
    }
}

/// Send an action-bar / status message to a player.
pub fn tell_status(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    let msg = text.into();
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, Text::literal(msg));
    }
}

/// Replace what `player` holds in `hand`.
pub fn set_hand_item(host: &mut dyn ServerHost, player: u128, hand: Hand, stack: ItemStack) {
    if let Some(entity) = host.player(player).map(PlayerRef::entity)
        && let Some(living) = host.living(entity)
    {
        let _ = living.set_hand_item(host, hand, Some(stack));
    }
}

/// Map a Horizon `Direction` to MC 3D direction index `0..6`.
pub fn dir_to_idx(d: Direction) -> usize {
    match d {
        Direction::Down => 0,
        Direction::Up => 1,
        Direction::North => 2,
        Direction::South => 3,
        Direction::West => 4,
        Direction::East => 5,
    }
}

/// Map MC 3D direction index `0..6` to a Horizon `Direction`.
#[cfg(test)]
pub fn idx_to_dir(i: usize) -> Direction {
    match i {
        0 => Direction::Down,
        1 => Direction::Up,
        2 => Direction::North,
        3 => Direction::South,
        4 => Direction::West,
        _ => Direction::East,
    }
}

/// All six canonical directions in MC 3D index order.
pub const ALL_DIRS: [Direction; 6] = [
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
    Direction::West,
    Direction::East,
];

/// Look up an item's canonical registry name (e.g. `"entangled:item"`).
pub fn item_id(host: &dyn Host, item: ItemKey) -> String {
    item.id(host).to_string()
}

/// Look up a block's canonical registry name (e.g. `"minecraft:chest"`).
pub fn block_id(host: &dyn Host, block: BlockKey) -> String {
    block.id(host).to_string()
}

/// Look up an `ItemKey` by string id (`"entangled:block"`).
pub fn find_item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    let parsed = Identifier::parse(id).ok()?;
    host.item_key(&parsed)
}

/// Check if the block at `pos` in `level` is `entangled:block`.
pub fn is_entangled_block_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    level
        .block(host, pos)
        .map(|k| block_id(host, k) == BLOCK_ID)
        .unwrap_or(false)
}

/// Set the visual `state` property on an `entangled:block` at `pos` in `level`.
pub fn set_visual_state(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    visual: rules::BlockVisualState,
) -> bool {
    let spec = format!("{BLOCK_ID}[state={}]", visual.as_str());
    let Some(state) = host.block_state_id(&spec) else {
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

/// Read the block entity's `BindingState` at `pos` in `level`, only if the block is `entangled:block`.
pub fn read_binding_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<BindingState> {
    if !is_entangled_block_at(host, level, pos) {
        return None;
    }
    let entity = host.block_entity(level, pos)?;
    let data = entity.data(host)?;
    Some(read_binding(&data))
}

/// Notify neighbors of `pos` that redstone and/or comparator output changed without changing blockstate.
pub fn notify_neighbors(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    update_redstone: bool,
    update_analog: bool,
) {
    let Some(state) = level.block_state(host, pos) else {
        return;
    };
    if update_analog {
        let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::OutputSignal);
    }
    if update_redstone {
        let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::Neighbours);
    }
}

/// Write `state` to the block entity at `pos` in `level`, updating visual state and/or neighbors.
pub fn write_binding_at(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: &BindingState,
) -> bool {
    if !is_entangled_block_at(host, level, pos) {
        return false;
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let nbt = write_binding(state);
    let _ = entity.replace_data(host, nbt);
    let desired = state.visual_state();
    let current_val = level.block_property(host, pos, "state");
    if current_val.as_deref() != Some(desired.as_str()) {
        set_visual_state(host, level, pos, desired);
    } else {
        notify_neighbors(host, level, pos, true, true);
    }
    host.block_entity_sync(pos);
    true
}

/// Check whether `block_key` is valid as a binding target under `config`.
pub fn check_target_valid(
    host: &dyn Host,
    config: &rules::EntangledConfig,
    block_key: Option<BlockKey>,
) -> bool {
    let in_tag = block_key
        .and_then(|k| host.block_in_tag(k, INVALID_TARGETS_TAG))
        .unwrap_or(false);
    rules::is_valid_target(config.use_whitelist, in_tag)
}

/// Compute comparator analog output for a target block via `ITEMS`, `FLUIDS`, `ENERGY_LONG`, or `ENERGY`.
pub fn compute_target_analog(
    host: &mut dyn ServerHost,
    target_level: LevelRef,
    target_pos: [i32; 3],
) -> u8 {
    if let Some(items) = target_level.capability(host, &ITEMS, target_pos, None) {
        let size = items.size(host);
        if size > 0 {
            let mut slots = Vec::with_capacity(size.min(256));
            for i in 0..size.min(256) {
                let amount = items.amount(host, i);
                let cap = items
                    .resource(host, i)
                    .map(|r| items.capacity(host, i, &r))
                    .unwrap_or(0);
                slots.push((amount, cap));
            }
            return rules::container_comparator_signal(&slots);
        }
    }
    if let Some(fluids) = target_level.capability(host, &FLUIDS, target_pos, None) {
        let size = fluids.size(host);
        if size > 0 {
            let mut slots = Vec::with_capacity(size.min(64));
            for i in 0..size.min(64) {
                let amount = fluids.amount(host, i);
                let cap = fluids
                    .resource(host, i)
                    .map(|r| fluids.capacity(host, i, &r))
                    .unwrap_or(0);
                slots.push((amount, cap));
            }
            return rules::container_comparator_signal(&slots);
        }
    }
    if let Some(energy) = target_level.capability(host, &ENERGY, target_pos, None) {
        return rules::ratio_comparator_signal(
            u64::from(energy.amount(host)),
            u64::from(energy.capacity(host)),
        );
    }
    0
}

/// RAII recursion guard for capability forwarding through Entangled Blocks.
pub struct DepthGuard<'a> {
    depths: &'a Mutex<HashMap<([i32; 3], u64), rules::CallDepthTracker>>,
    key: ([i32; 3], u64),
}

impl<'a> DepthGuard<'a> {
    /// Attempt to enter forwarding for `(pos, dim_hash)`. Returns `None` at `MAX_CALL_DEPTH`.
    pub fn enter(
        depths: &'a Mutex<HashMap<([i32; 3], u64), rules::CallDepthTracker>>,
        dim: &str,
        pos: [i32; 3],
    ) -> Option<Self> {
        let key = (pos, fnv1a_64(dim.as_bytes()));
        let mut map = lock(depths);
        let tracker = map.entry(key).or_default();
        if !tracker.enter() {
            return None;
        }
        Some(Self { depths, key })
    }
}

impl Drop for DepthGuard<'_> {
    fn drop(&mut self) {
        let mut map = lock(self.depths);
        if let Some(tracker) = map.get_mut(&self.key) {
            tracker.exit();
            if tracker.depth() == 0 {
                map.remove(&self.key);
            }
        }
    }
}

/// Deterministic FNV-1a hash for compact dimension map keys.
fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Read the `entangled:block` target `(dimension, pos)` only if bound & valid.
pub fn resolve_bound_target(
    host: &mut dyn ServerHost,
    at: BlockSide,
) -> Option<(LevelRef, [i32; 3], String)> {
    let binding = read_binding_at(host, at.level, at.pos)?;
    if !binding.is_bound_and_valid() {
        return None;
    }
    let dim = binding.target_dimension?;
    let pos = binding.target_pos?;
    let target_level = host.level(&dim)?;
    Some((target_level, pos, dim))
}
