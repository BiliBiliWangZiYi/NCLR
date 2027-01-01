//! Thin helpers bridging pure `rules` and Horizon host traits.

use crate::rules::{
    self, CollectorConfig, CollectorKind, CollectorState, Facing, FilterEntry, FILTER_SLOTS,
    NBT_FILTER_DURABILITY, NBT_FILTER_ID_PREFIX, NBT_FILTER_SIG_PREFIX, NBT_FILTER_WHITELIST,
    NBT_RANGE_X, NBT_RANGE_Y, NBT_RANGE_Z, NBT_SHOW_AREA,
};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

/// Lock a mutex cleanly, recovering from poison instead of cascading panics.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Extract an integer from an NBT compound.
pub fn nbt_int(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(i32::from(*v)),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

/// Extract a boolean from an NBT compound (supports both `Byte` and `Int` encodings).
pub fn nbt_bool(nbt: &Compound, key: &str) -> Option<bool> {
    match nbt.get(&key.into()) {
        Some(Tag::Byte(v)) => Some(*v != 0),
        Some(Tag::Int(v)) => Some(*v != 0),
        _ => None,
    }
}

/// Extract a string from an NBT compound.
pub fn nbt_str(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(v)) => Some(v.to_string_lossy()),
        _ => None,
    }
}

/// Format an NBT `Tag` deterministically with sorted compound keys.
fn format_tag_canonical(tag: &Tag, out: &mut String) {
    match tag {
        Tag::Compound(c) => {
            let mut keys: Vec<String> = c.keys().map(|k| k.to_string_lossy()).collect();
            keys.sort();
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(k);
                out.push(':');
                if let Some(v) = c.get(&k.as_str().into()) {
                    format_tag_canonical(v, out);
                }
            }
            out.push('}');
        }
        Tag::List(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                format_tag_canonical(item, out);
            }
            out.push(']');
        }
        _ => {
            use std::fmt::Write;
            let _ = write!(out, "{tag:?}");
        }
    }
}

/// Build a canonical deterministic signature for an item stack's damage and component patch.
///
/// Matches Horizon's `ItemStack::same_components` semantics (`damage` is stored separately from
/// `components` on `ItemStack`, so both must be encoded here).
pub fn item_components_sig(stack: &ItemStack) -> String {
    let dmg = stack.damage();
    let patch_nbt = stack
        .components()
        .map(Components::as_nbt)
        .filter(|c| !c.is_empty());
    if dmg == 0 && patch_nbt.is_none() {
        return String::new();
    }
    let mut out = String::new();
    if dmg != 0 {
        use std::fmt::Write;
        let _ = write!(out, "dmg={dmg}");
    }
    if let Some(c) = patch_nbt {
        if !out.is_empty() {
            out.push(';');
        }
        let mut keys: Vec<String> = c.keys().map(|k| k.to_string_lossy()).collect();
        keys.sort();
        for (i, k) in keys.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(k);
            out.push('=');
            if let Some(v) = c.get(&k.as_str().into()) {
                format_tag_canonical(v, &mut out);
            }
        }
    }
    out
}

/// Read the 9 declared internal filter container slots from a loaded block entity.
#[cfg(not(test))]
pub fn read_be_items(host: &dyn Host, be: BlockEntityRef) -> Vec<Option<ItemStack>> {
    (0..FILTER_SLOTS)
        .map(|slot| be.item_slot(host, slot as u32).ok().flatten())
        .collect()
}

/// `FakeHost` leaves `Backend::block_entity_item_slot` unimplemented in SDK `0342a42`.
#[cfg(test)]
pub fn read_be_items(_host: &dyn Host, _be: BlockEntityRef) -> Vec<Option<ItemStack>> {
    Vec::new()
}

/// Clear a single declared internal filter container slot on a loaded block entity.
#[cfg(not(test))]
pub fn clear_be_item_slot(host: &mut dyn ServerHost, be: BlockEntityRef, slot: usize) {
    let _ = host.transaction(|host, tx| be.set_item_slot(host, tx, slot as u32, None));
}

/// `FakeHost` leaves `BackendMut::block_entity_set_item_slot` unimplemented in SDK `0342a42`.
#[cfg(test)]
pub fn clear_be_item_slot(_host: &mut dyn ServerHost, _be: BlockEntityRef, _slot: usize) {}

/// Queue a block-entity client sync packet on live hosts.
#[cfg(not(test))]
pub fn sync_be(host: &mut dyn ServerHost, pos: [i32; 3]) {
    host.block_entity_sync(pos);
}

/// `FakeHost` leaves `ServerHost::block_entity_sync` unimplemented in SDK `0342a42`.
#[cfg(test)]
pub fn sync_be(_host: &mut dyn ServerHost, _pos: [i32; 3]) {}

/// Read `CollectorState` from a block entity's NBT compound and optional container slots.
///
/// Real container slots (on the advanced collector) take precedence over command-written
/// NBT filter entries for the corresponding slot index.
pub fn read_state(
    host: &dyn Host,
    nbt: &Compound,
    items: &[Option<ItemStack>],
    kind: CollectorKind,
    cfg: CollectorConfig,
) -> CollectorState {
    let mut state = CollectorState::with_config(kind, cfg);
    if let Some(rx) = nbt_int(nbt, NBT_RANGE_X) {
        state.set_range_x(rx, cfg);
    }
    if let Some(ry) = nbt_int(nbt, NBT_RANGE_Y) {
        state.set_range_y(ry, cfg);
    }
    if let Some(rz) = nbt_int(nbt, NBT_RANGE_Z) {
        state.set_range_z(rz, cfg);
    }
    if let Some(wl) = nbt_bool(nbt, NBT_FILTER_WHITELIST) {
        state.filter_whitelist = wl;
    }
    if let Some(dur) = nbt_bool(nbt, NBT_FILTER_DURABILITY) {
        state.filter_durability = dur;
    }
    if let Some(show) = nbt_bool(nbt, NBT_SHOW_AREA) {
        state.show_area = show;
    }
    for slot in 0..FILTER_SLOTS {
        if let Some(Some(stack)) = items.get(slot)
            && stack.count() > 0
        {
            let id = stack.item().id(host);
            let sig = item_components_sig(stack);
            state.filter[slot] = Some(FilterEntry::new(id, sig));
            continue;
        }
        let id_key = format!("{NBT_FILTER_ID_PREFIX}{slot}");
        if let Some(item_id) = nbt_str(nbt, &id_key)
            && !item_id.is_empty()
        {
            let sig_key = format!("{NBT_FILTER_SIG_PREFIX}{slot}");
            let sig = nbt_str(nbt, &sig_key).unwrap_or_default();
            state.filter[slot] = Some(FilterEntry::new(item_id, sig));
        }
    }
    state
}

/// Write only range and toggle settings to NBT without touching filter slot entries.
///
/// Use this from `menu_button` and settings commands so real container filter items are never
/// shadowed into `filterId*` NBT keys (which would leave ghost filters when the item is removed).
pub fn write_settings(nbt: &mut Compound, state: &CollectorState) {
    nbt.insert(NBT_RANGE_X.into(), Tag::Int(state.range_x));
    nbt.insert(NBT_RANGE_Y.into(), Tag::Int(state.range_y));
    nbt.insert(NBT_RANGE_Z.into(), Tag::Int(state.range_z));
    nbt.insert(NBT_FILTER_WHITELIST.into(), Tag::Byte(i8::from(state.filter_whitelist)));
    nbt.insert(NBT_FILTER_DURABILITY.into(), Tag::Byte(i8::from(state.filter_durability)));
    nbt.insert(NBT_SHOW_AREA.into(), Tag::Byte(i8::from(state.show_area)));
}

/// Write `CollectorState` fields (including all 9 filter slots) into a block entity's NBT compound.
#[cfg_attr(not(test), allow(dead_code))]
pub fn write_state(nbt: &mut Compound, state: &CollectorState) {
    write_settings(nbt, state);
    for slot in 0..FILTER_SLOTS {
        let id_key = format!("{NBT_FILTER_ID_PREFIX}{slot}");
        let sig_key = format!("{NBT_FILTER_SIG_PREFIX}{slot}");
        let id_j = id_key.as_str().into();
        let sig_j = sig_key.as_str().into();
        match &state.filter[slot] {
            Some(entry) => {
                nbt.insert(id_j, Tag::String(entry.item_id.as_str().into()));
                if entry.components_sig.is_empty() {
                    nbt.remove(&sig_j);
                } else {
                    nbt.insert(sig_j, Tag::String(entry.components_sig.as_str().into()));
                }
            }
            None => {
                nbt.remove(&id_j);
                nbt.remove(&sig_j);
            }
        }
    }
}

/// Write a single NBT filter entry without touching real container slots.
pub fn write_nbt_filter_slot(nbt: &mut Compound, slot: usize, entry: Option<FilterEntry>) -> bool {
    if slot >= FILTER_SLOTS {
        return false;
    }
    let id_key = format!("{NBT_FILTER_ID_PREFIX}{slot}");
    let sig_key = format!("{NBT_FILTER_SIG_PREFIX}{slot}");
    let id_j = id_key.as_str().into();
    let sig_j = sig_key.as_str().into();
    match entry {
        Some(e) => {
            nbt.insert(id_j, Tag::String(e.item_id.as_str().into()));
            if e.components_sig.is_empty() {
                nbt.remove(&sig_j);
            } else {
                nbt.insert(sig_j, Tag::String(e.components_sig.as_str().into()));
            }
        }
        None => {
            nbt.remove(&id_j);
            nbt.remove(&sig_j);
        }
    }
    true
}

/// Build the client-facing update tag carrying only range & preview flags.
pub fn build_update_tag(nbt: &Compound, kind: CollectorKind, cfg: CollectorConfig) -> Compound {
    let mut tag = Compound::new();
    let init = kind.initial_range(cfg);
    tag.insert(NBT_RANGE_X.into(), Tag::Int(nbt_int(nbt, NBT_RANGE_X).unwrap_or(init)));
    tag.insert(NBT_RANGE_Y.into(), Tag::Int(nbt_int(nbt, NBT_RANGE_Y).unwrap_or(init)));
    tag.insert(NBT_RANGE_Z.into(), Tag::Int(nbt_int(nbt, NBT_RANGE_Z).unwrap_or(init)));
    tag.insert(
        NBT_SHOW_AREA.into(),
        Tag::Byte(i8::from(nbt_bool(nbt, NBT_SHOW_AREA).unwrap_or(false))),
    );
    tag
}

/// Sync `ModBlockEntityView`'s `data` slots from `CollectorState`.
pub fn sync_data_slots(entity: &mut ModBlockEntityView<'_>, state: &CollectorState, cfg: CollectorConfig) {
    let slots = state.to_data_slots(cfg);
    if entity.data != slots {
        entity.data = slots.to_vec();
    }
}

/// Convert `rules::Facing` to Horizon `Direction`.
pub fn direction_from_facing(facing: Facing) -> Direction {
    match facing {
        Facing::Down => Direction::Down,
        Facing::Up => Direction::Up,
        Facing::North => Direction::North,
        Facing::South => Direction::South,
        Facing::West => Direction::West,
        Facing::East => Direction::East,
    }
}

/// Placement facing from clicked block face (`clicked_face.opposite()`).
pub fn facing_from_clicked(face: Direction) -> Facing {
    match face {
        Direction::Down => Facing::Up,
        Direction::Up => Facing::Down,
        Direction::North => Facing::South,
        Direction::South => Facing::North,
        Direction::West => Facing::East,
        Direction::East => Facing::West,
    }
}

/// Read the collector's `facing` block-state property at `pos`.
pub fn facing_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Facing {
    let Some(state) = level.block_state(host, pos) else {
        return Facing::Down;
    };
    state
        .property(&host.block_states(), rules::FACING_PROPERTY)
        .ok()
        .flatten()
        .and_then(Facing::parse)
        .unwrap_or(Facing::Down)
}

/// Identify which collector tier sits at `pos`, if any.
pub fn kind_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<CollectorKind> {
    let block = level.block(host, pos)?;
    CollectorKind::from_block_id(&block.id(host))
}

/// Perform one collection pass matching `CollectorBlockEntity.update()`:
/// - looks up the output item capability at `pos + facing.offset()`
/// - queries living item entities overlapping `state.affected_area(pos)`
/// - filters each item stack against `state.matches_filter`
/// - inserts via `insert_any` in a transaction
/// - discards fully collected entities or shrinks partially collected entities
///
/// Returns the total number of items collected during this tick.
pub fn collect_tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Facing,
    state: &CollectorState,
    cfg: CollectorConfig,
) -> u32 {
    let out_pos = facing.output_pos(pos);
    let side = direction_from_facing(facing.opposite());
    let Some(handler) = level
        .capability(host, &ITEMS, out_pos, Some(side))
        .or_else(|| level.capability(host, &ITEMS, out_pos, None))
    else {
        return 0;
    };
    if handler.size(host) == 0 {
        return 0;
    }

    let (min, max) = state.affected_area(pos);
    let Some(entities) = level.entities_in(host, min, max) else {
        return 0;
    };

    let mut total_collected = 0u32;
    for entity in entities {
        if entity.is_alive(host) != Some(true) {
            continue;
        }
        let Some(item_ent) = host.item_entity(entity) else {
            continue;
        };
        let Some(stack) = item_ent.stack(host) else {
            continue;
        };
        if stack.count() == 0 {
            continue;
        }
        let item_id = stack.item().id(host);
        let sig = item_components_sig(&stack);
        if !state.matches_filter(&item_id, &sig, cfg) {
            continue;
        }

        let resource = ItemResource::of(&stack);
        let count = stack.count();
        let inserted = host
            .transaction(|host, tx| Ok::<u32, ()>(handler.insert_any(host, tx, &resource, count)))
            .unwrap_or(0)
            .min(count);
        if inserted == 0 {
            continue;
        }
        total_collected += inserted;
        if inserted >= count {
            let _ = entity.discard(host);
        } else if let Some(left) = resource.to_stack(count - inserted) {
            let _ = item_ent.set_stack(host, left);
        }
    }
    total_collected
}

/// Client-side cache of collector areas with `show_area == true`, drawn by `submit_custom_geometry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreviewBox {
    pub range_x: i32,
    pub range_y: i32,
    pub range_z: i32,
}

#[derive(Default)]
pub struct PreviewCache {
    entries: Mutex<HashMap<(String, [i32; 3]), PreviewBox>>,
    highlighted: Mutex<Option<((String, [i32; 3]), PreviewBox)>>,
}

impl PreviewCache {
    /// Update or remove a collector's preview box from an update tag.
    pub fn update(&self, dimension: &str, pos: [i32; 3], nbt: &Compound) {
        let show = nbt_bool(nbt, NBT_SHOW_AREA).unwrap_or(false);
        let mut map = lock(&self.entries);
        let key = (dimension.to_string(), pos);
        if !show {
            map.remove(&key);
            return;
        }
        let rx = nbt_int(nbt, NBT_RANGE_X).unwrap_or(3).max(1);
        let ry = nbt_int(nbt, NBT_RANGE_Y).unwrap_or(3).max(1);
        let rz = nbt_int(nbt, NBT_RANGE_Z).unwrap_or(3).max(1);
        map.insert(key, PreviewBox { range_x: rx, range_y: ry, range_z: rz });
    }

    /// Record the currently looked-at collector for one-frame highlight preview
    /// (matches `ItemCollectorsClient.onBlockHighlight`).
    pub fn set_highlight(&self, dimension: &str, pos: [i32; 3], rx: i32, ry: i32, rz: i32) {
        *lock(&self.highlighted) = Some((
            (dimension.to_string(), pos),
            PreviewBox { range_x: rx.max(1), range_y: ry.max(1), range_z: rz.max(1) },
        ));
    }

    /// Clear any active looked-at highlight box.
    pub fn clear_highlight(&self) {
        *lock(&self.highlighted) = None;
    }

    /// Remove a collector's preview box when unloaded or removed.
    #[allow(dead_code)]
    pub fn remove(&self, dimension: &str, pos: [i32; 3]) {
        lock(&self.entries).remove(&(dimension.to_string(), pos));
    }

    /// Clear cached boxes (e.g., on client disconnect/dimension change).
    #[allow(dead_code)]
    pub fn clear(&self) {
        lock(&self.entries).clear();
        *lock(&self.highlighted) = None;
    }

    /// Draw translucent box sides and wireframe edges for every active collector in `dimension`
    /// plus the currently highlighted collector (without double-drawing if `show_area` is on).
    pub fn draw(&self, dimension: &str, draw: &mut dyn WorldDrawContext) {
        let mut snapshot: Vec<([i32; 3], PreviewBox)> = lock(&self.entries)
            .iter()
            .filter(|((d, _), _)| d == dimension)
            .map(|((_, pos), b)| (*pos, *b))
            .collect();
        if let Some(((hdim, hpos), hbox)) = lock(&self.highlighted).take()
            && hdim == dimension
            && !snapshot.iter().any(|(pos, _)| *pos == hpos)
        {
            snapshot.push((hpos, hbox));
        }
        if snapshot.is_empty() {
            return;
        }
        let mut lines = Vec::new();
        let mut quads = Vec::new();
        for (pos, b) in snapshot {
            let min = [
                f64::from(pos[0] - b.range_x),
                f64::from(pos[1] - b.range_y),
                f64::from(pos[2] - b.range_z),
            ];
            let max = [
                f64::from(pos[0] + b.range_x + 1),
                f64::from(pos[1] + b.range_y + 1),
                f64::from(pos[2] + b.range_z + 1),
            ];
            let (imin, imax) = rules::inflate_box(min, max, 0.05);
            let rgb = rules::area_color(pos);
            let edge_argb = 0xFF00_0000 | rgb;
            let fill_argb = 0x4C00_0000 | rgb; // ~0.3 alpha matching CollectorBlockEntityRenderer
            for (a, c) in rules::box_edges(imin, imax) {
                lines.push(WorldLine::new(a, c, edge_argb, 2.0, WorldDepth::Tested));
            }
            for face in rules::box_faces(imin, imax) {
                quads.push(WorldQuad::new(face, fill_argb, WorldDepth::Tested));
            }
        }
        let _ = draw.quads(&quads);
        let _ = draw.lines(&lines);
    }
}
