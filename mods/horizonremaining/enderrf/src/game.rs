//! Thin helpers bridging pure `rules` types and Horizon host traits.

use crate::rules::{
    DeviceKind, EnderNetwork, Frequency, NBT_FREQ, NBT_INVERT_REDSTONE, NBT_OUTPUT_MODE, NBT_OWNER,
    NBT_ROT, PressureState, TileState,
};
use mod_api::*;

/// Send an action-bar message to a player (`displayClientMessage(..., true)`).
pub fn action_bar(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    let msg = text.into();
    if let Some(p) = host.player(player) {
        if p.action_bar(host, Text::literal(msg.clone())).is_err() {
            let _ = p.tell(host, Text::literal(msg));
        }
    }
}

/// Resolve a block key to its namespaced block id (empty string if unknown).
pub fn block_name(host: &dyn Host, block: Option<BlockKey>) -> String {
    block.map(|b| b.id(host)).unwrap_or_default()
}

/// Resolve an item stack to its namespaced item id.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Map a cardinal offset index (`0..6`, matching `rules::ALL_OFFSETS`) to Horizon `Direction`.
pub fn direction_from_index(idx: usize) -> Direction {
    match idx {
        0 => Direction::Down,
        1 => Direction::Up,
        2 => Direction::North,
        3 => Direction::South,
        4 => Direction::West,
        _ => Direction::East,
    }
}

/// Opposite cardinal direction (the face on the adjacent block receiving the transfer).
pub fn opposite_direction(dir: Direction) -> Direction {
    match dir {
        Direction::Down => Direction::Up,
        Direction::Up => Direction::Down,
        Direction::North => Direction::South,
        Direction::South => Direction::North,
        Direction::West => Direction::East,
        Direction::East => Direction::West,
    }
}

/// Read a `TileState` from an NBT compound (using upstream `rot`, `ir`, `output_mode` keys).
pub fn load_tile_state(nbt: &Compound) -> TileState {
    let rotation = match nbt.get(&NBT_ROT.into()) {
        Some(Tag::Int(v)) => (*v).rem_euclid(4),
        _ => 0,
    };
    let invert_redstone = matches!(
        nbt.get(&NBT_INVERT_REDSTONE.into()),
        Some(Tag::Byte(b)) if *b != 0
    );
    let output_mode = matches!(
        nbt.get(&NBT_OUTPUT_MODE.into()),
        Some(Tag::Byte(b)) if *b != 0
    );
    let freq_str = match nbt.get(&NBT_FREQ.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    };
    let owner = match nbt.get(&NBT_OWNER.into()) {
        Some(Tag::String(s)) => {
            let owned = s.to_string_lossy();
            if owned.is_empty() { None } else { Some(owned) }
        }
        _ => None,
    };
    let mut frequency = Frequency::parse(&freq_str).unwrap_or_default();
    frequency.owner = owner;
    TileState {
        frequency,
        rotation,
        pressure: PressureState::new(output_mode, invert_redstone),
    }
}

/// Read a `TileState` from a `BlockEntityDataView`.
pub fn load_tile_state_from_view(view: &BlockEntityDataView<'_>) -> TileState {
    load_tile_state(view.nbt())
}

/// Write a `TileState` into an NBT compound patch (upstream keys + frequency).
pub fn encode_tile_state(state: &TileState) -> Compound {
    let mut tag = Compound::new();
    tag.insert(NBT_ROT.into(), Tag::Int(state.rotation.rem_euclid(4)));
    tag.insert(
        NBT_INVERT_REDSTONE.into(),
        Tag::Byte(i8::from(state.pressure.invert_redstone)),
    );
    tag.insert(
        NBT_OUTPUT_MODE.into(),
        Tag::Byte(i8::from(state.pressure.a_pressure)),
    );
    tag.insert(
        NBT_FREQ.into(),
        Tag::String(state.frequency.colors_string().as_str().into()),
    );
    let owner = state.frequency.owner.as_deref().unwrap_or("");
    tag.insert(NBT_OWNER.into(), Tag::String(owner.into()));
    tag
}

/// Build the client sync update tag for a battery or flask block entity.
pub fn build_update_tag(
    entity: &ModBlockEntity,
    kind: DeviceKind,
    net: &EnderNetwork,
) -> Compound {
    let state = load_tile_state(&entity.nbt);
    let mut tag = encode_tile_state(&state);
    match kind {
        DeviceKind::Battery => {
            let energy = net.energy_stored(&state.frequency);
            tag.insert("energy".into(), Tag::Int(energy as i32));
        }
        DeviceKind::Flask => {
            if let Some(stack) = net.chemical_stored(&state.frequency) {
                tag.insert("chem_id".into(), Tag::String(stack.id.as_str().into()));
                tag.insert("chem_amount".into(), Tag::Long(stack.amount as i64));
            } else {
                tag.insert("chem_id".into(), Tag::String("".into()));
                tag.insert("chem_amount".into(), Tag::Long(0));
            }
        }
    }
    tag
}

/// Convert a block entity reference's saved NBT into a `TileState`.
pub fn load_tile_from_ref(host: &dyn Host, be: BlockEntityRef) -> TileState {
    be.data(host)
        .map(|nbt| load_tile_state(&nbt))
        .unwrap_or_default()
}

/// Persist a `TileState` patch onto a `BlockEntityRef`.
pub fn save_tile_to_ref(host: &mut dyn ServerHost, be: BlockEntityRef, state: &TileState) -> bool {
    be.merge_data(host, encode_tile_state(state)).unwrap_or(false)
}

/// Merge every entry of `patch` directly into `dst` (used inside `block_entity_tick` so
/// server NBT persists across ticks instead of relying on one-shot client update fields).
pub fn merge_into_compound(dst: &mut Compound, patch: &Compound) {
    for (k, v) in patch {
        dst.insert(k.clone(), v.clone());
    }
}

/// Request a client block-entity sync packet (no-op under `FakeHost` unit tests, which run in `ModPhase::Packages`).
#[cfg(not(test))]
pub fn sync_block_entity(host: &mut dyn ServerHost, pos: [i32; 3]) {
    host.block_entity_sync(pos);
}

#[cfg(test)]
pub fn sync_block_entity(_host: &mut dyn ServerHost, _pos: [i32; 3]) {}
