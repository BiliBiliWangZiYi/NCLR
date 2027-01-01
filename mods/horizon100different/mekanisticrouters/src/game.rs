//! Thin helpers bridging pure `rules` and Horizon host traits / item NBT components.

use crate::rules::{
    ChemicalSettings, ModuleTarget, RefillSection, RefillSettings, TransferDirection,
};
use mod_api::*;
use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard};

/// Vanilla component holding arbitrary mod-defined NBT data on an `ItemStack`.
pub const CUSTOM_DATA: &str = "minecraft:custom_data";

/// Sub-compound key inside `minecraft:custom_data` owned by `mekanisticrouters`.
const KEY_ROOT: &str = "mekanisticrouters";
const KEY_DIRECTION: &str = "direction";
const KEY_MAX_TRANSFER: &str = "max_transfer";
const KEY_REGULATE_ABS: &str = "regulate_absolute";
const KEY_REFILL_SECTION: &str = "refill_section";
const KEY_OWNER_NAME: &str = "owner_name";
const KEY_OWNER_UUID: &str = "owner_uuid";
const KEY_TARGET_DIM: &str = "target_dim";
const KEY_TARGET_X: &str = "target_x";
const KEY_TARGET_Y: &str = "target_y";
const KEY_TARGET_Z: &str = "target_z";
const KEY_TARGET_FX: &str = "target_fx";
const KEY_TARGET_FY: &str = "target_fy";
const KEY_TARGET_FZ: &str = "target_fz";

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Raw NBT wrapper for reading/writing `minecraft:custom_data` whole.
pub struct Nbt(pub &'static str);

impl Component for Nbt {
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

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Resolve a player's `LivingRef` for hand writes.
pub fn living(host: &dyn Host, player: u128) -> Option<LivingRef> {
    let entity = host.player(player)?.entity();
    host.living(entity)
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

/// Get the `mekanisticrouters` sub-compound from a stack's `minecraft:custom_data`.
fn read_root(stack: &ItemStack) -> Compound {
    let Some(Tag::Compound(custom)) = stack.get(&Nbt(CUSTOM_DATA)) else {
        return Compound::new();
    };
    match custom.get(&KEY_ROOT.into()) {
        Some(Tag::Compound(root)) => root.clone(),
        _ => Compound::new(),
    }
}

/// Write back the `mekanisticrouters` sub-compound while preserving unrelated `custom_data`.
fn write_root(stack: &mut ItemStack, root: Compound) {
    let mut custom = match stack.get(&Nbt(CUSTOM_DATA)) {
        Some(Tag::Compound(c)) => c,
        _ => Compound::new(),
    };
    custom.insert(KEY_ROOT.into(), Tag::Compound(root));
    let _ = stack.set(&Nbt(CUSTOM_DATA), Tag::Compound(custom));
}

fn tag_str(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

fn tag_i32(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(i32::from(*v)),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

fn tag_bool(nbt: &Compound, key: &str) -> Option<bool> {
    match nbt.get(&key.into()) {
        Some(Tag::Byte(v)) => Some(*v != 0),
        Some(Tag::Int(v)) => Some(*v != 0),
        _ => None,
    }
}

/// Read `ChemicalSettings` from an item stack's custom data, falling back to upstream defaults.
pub fn read_chemical_settings(stack: &ItemStack) -> ChemicalSettings {
    let root = read_root(stack);
    let direction = tag_str(&root, KEY_DIRECTION)
        .and_then(|s| TransferDirection::parse(&s))
        .unwrap_or_default();
    let max_transfer = tag_i32(&root, KEY_MAX_TRANSFER)
        .map(|v| v.max(0) as u32)
        .unwrap_or(0);
    let regulate_absolute = tag_bool(&root, KEY_REGULATE_ABS).unwrap_or(false);
    ChemicalSettings {
        direction,
        max_transfer,
        regulate_absolute,
    }
}

/// Persist `ChemicalSettings` onto an item stack's custom data.
pub fn write_chemical_settings(stack: &mut ItemStack, settings: ChemicalSettings) {
    let mut root = read_root(stack);
    root.insert(
        KEY_DIRECTION.into(),
        Tag::String(settings.direction.as_str().into()),
    );
    root.insert(
        KEY_MAX_TRANSFER.into(),
        Tag::Int(settings.max_transfer.min(i32::MAX as u32) as i32),
    );
    root.insert(
        KEY_REGULATE_ABS.into(),
        Tag::Byte(i8::from(settings.regulate_absolute)),
    );
    write_root(stack, root);
}

/// Read `RefillSettings` from an item stack's custom data, falling back to `RefillSection::Armor`.
pub fn read_refill_settings(stack: &ItemStack) -> RefillSettings {
    let root = read_root(stack);
    let section = tag_str(&root, KEY_REFILL_SECTION)
        .and_then(|s| RefillSection::parse(&s))
        .unwrap_or_default();
    RefillSettings { section }
}

/// Persist `RefillSettings` onto an item stack's custom data.
pub fn write_refill_settings(stack: &mut ItemStack, settings: RefillSettings) {
    let mut root = read_root(stack);
    root.insert(
        KEY_REFILL_SECTION.into(),
        Tag::String(settings.section.as_str().into()),
    );
    write_root(stack, root);
}

/// Read the owner name and UUID bound to a Chemical Refill Module.
pub fn read_owner(stack: &ItemStack) -> Option<(String, String)> {
    let root = read_root(stack);
    let name = tag_str(&root, KEY_OWNER_NAME)?;
    let uuid = tag_str(&root, KEY_OWNER_UUID).unwrap_or_default();
    Some((name, uuid))
}

/// Bind an owner onto a Chemical Refill Module.
pub fn write_owner(stack: &mut ItemStack, name: &str, uuid: u128) {
    let mut root = read_root(stack);
    root.insert(KEY_OWNER_NAME.into(), Tag::String(name.into()));
    let uuid_hex = format!("{uuid:032x}");
    root.insert(
        KEY_OWNER_UUID.into(),
        Tag::String(uuid_hex.as_str().into()),
    );
    write_root(stack, root);
}

/// Read the bound block target on a Chemical Module Mk2.
pub fn read_target(stack: &ItemStack) -> Option<ModuleTarget> {
    let root = read_root(stack);
    let dimension = tag_str(&root, KEY_TARGET_DIM)?;
    let pos = [
        tag_i32(&root, KEY_TARGET_X)?,
        tag_i32(&root, KEY_TARGET_Y)?,
        tag_i32(&root, KEY_TARGET_Z)?,
    ];
    let face = [
        tag_i32(&root, KEY_TARGET_FX).unwrap_or(0),
        tag_i32(&root, KEY_TARGET_FY).unwrap_or(1),
        tag_i32(&root, KEY_TARGET_FZ).unwrap_or(0),
    ];
    Some(ModuleTarget {
        dimension,
        pos,
        face,
    })
}

/// Bind a block target onto a Chemical Module Mk2.
pub fn write_target(stack: &mut ItemStack, target: &ModuleTarget) {
    let mut root = read_root(stack);
    root.insert(
        KEY_TARGET_DIM.into(),
        Tag::String(target.dimension.as_str().into()),
    );
    root.insert(KEY_TARGET_X.into(), Tag::Int(target.pos[0]));
    root.insert(KEY_TARGET_Y.into(), Tag::Int(target.pos[1]));
    root.insert(KEY_TARGET_Z.into(), Tag::Int(target.pos[2]));
    root.insert(KEY_TARGET_FX.into(), Tag::Int(target.face[0]));
    root.insert(KEY_TARGET_FY.into(), Tag::Int(target.face[1]));
    root.insert(KEY_TARGET_FZ.into(), Tag::Int(target.face[2]));
    write_root(stack, root);
}

/// Return a canonical dimension identifier string.
pub fn dimension_id(dim: &str) -> String {
    dim.to_string()
}

/// Shared sneaking state tracked via `Hooks::player_toggle_sneak`.
#[derive(Default)]
pub struct SneakTracker {
    sneaking: Mutex<HashSet<u128>>,
}

impl SneakTracker {
    pub fn set(&self, player: u128, sneaking: bool) {
        let mut set = lock(&self.sneaking);
        if sneaking {
            set.insert(player);
        } else {
            set.remove(&player);
        }
    }

    pub fn is_sneaking(&self, player: u128) -> bool {
        lock(&self.sneaking).contains(&player)
    }
}
