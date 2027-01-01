//! Pure domain rules for Refined Storage - Curios Integration (`refinedstorage_curios_integration`).
//!
//! Zero Horizon types live in this module so every rule, codec, and state transition is unit-tested
//! standalone in `tests/logic/`.
//!
//! Mirrors the upstream MIT mod `com.refinedmods.refinedstorage.curios` (v1.0.0) and its data:
//! - `data/refinedstorage_curios_integration/curios/slots/refinedstorage_curios_integration.json`
//! - `data/refinedstorage_curios_integration/curios/entities/refinedstorage_curios_integration.json`
//! - `data/curios/tags/item/refinedstorage_curios_integration.json`
//! - `assets/refinedstorage_curios_integration/lang/en_us.json`

use std::collections::{BTreeMap, HashMap};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "refinedstorage_curios_integration";

/// Upstream Curios slot identifier (matches both the slot JSON filename and `CuriosSlotReferenceProvider`).
pub const SLOT_IDENTIFIER: &str = "refinedstorage_curios_integration";

/// Upstream slot sort order (`order: 5` in `curios/slots/refinedstorage_curios_integration.json`).
pub const SLOT_ORDER: i32 = 5;

/// Upstream slot count per player (`size: 2` in `curios/slots/refinedstorage_curios_integration.json`).
pub const SLOT_SIZE: usize = 2;

/// Upstream slot icon texture (`icon: "refinedstorage_curios_integration:slot/curios"`).
pub const SLOT_ICON: &str = "refinedstorage_curios_integration:slot/curios";

/// Upstream factory registry ID (`refinedstorage_curios_integration:curios`) and Horizon `PlaceProvider` name.
pub const FACTORY_ID: &str = "refinedstorage_curios_integration:curios";

/// Upstream item tag ID (`data/curios/tags/item/refinedstorage_curios_integration.json`).
pub const ITEM_TAG: &str = "curios:refinedstorage_curios_integration";

/// Datapack overlay key for `Hooks::data_pack_files` so we contribute the tag without claiming
/// ownership of the foreign `curios` namespace in `horizon-mod.toml`.
pub const ITEM_TAG_PACK_KEY: &str = "tags/curios:item/refinedstorage_curios_integration";

/// Upstream localization key and display label.
pub const LANG_KEY: &str = "curios.identifier.refinedstorage_curios_integration";
pub const LANG_DISPLAY: &str = "Refined Storage";

/// Required upstream items in `data/curios/tags/item/refinedstorage_curios_integration.json`.
pub const REQUIRED_ITEMS: &[&str] = &[
    "refinedstorage:portable_grid",
    "refinedstorage:creative_portable_grid",
    "refinedstorage:wireless_grid",
    "refinedstorage:creative_wireless_grid",
];

/// Optional upstream items in `data/curios/tags/item/refinedstorage_curios_integration.json`.
pub const OPTIONAL_ITEMS: &[&str] = &[
    "refinedstorage_quartz_arsenal:wireless_crafting_grid",
    "refinedstorage_quartz_arsenal:creative_wireless_crafting_grid",
];

/// All 6 canonical eligible items from `data/curios/tags/item/refinedstorage_curios_integration.json`.
pub const ELIGIBLE_ITEMS: &[&str] = &[
    "refinedstorage:portable_grid",
    "refinedstorage:creative_portable_grid",
    "refinedstorage:wireless_grid",
    "refinedstorage:creative_wireless_grid",
    "refinedstorage_quartz_arsenal:wireless_crafting_grid",
    "refinedstorage_quartz_arsenal:creative_wireless_crafting_grid",
];

/// Eligible entity types from `data/refinedstorage_curios_integration/curios/entities/refinedstorage_curios_integration.json`.
pub const ELIGIBLE_ENTITIES: &[&str] = &["player"];

/// Maximum byte length allowed for UTF-8 strings in Minecraft's `ByteBufCodecs.STRING_UTF8`.
pub const MAX_UTF8_STRING_BYTES: usize = 32_767 * 3;

/// Returns whether `id` is a valid lowercase resource/mod identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Returns whether `item_id` is one of the 6 canonical items listed in the upstream Curios tag.
pub fn is_eligible_item_id(item_id: &str) -> bool {
    ELIGIBLE_ITEMS.contains(&item_id)
}

/// Returns whether `entity_id` is eligible to carry Refined Storage Curios slots (`player` / `minecraft:player`).
pub fn is_eligible_entity_id(entity_id: &str) -> bool {
    let bare = entity_id.strip_prefix("minecraft:").unwrap_or(entity_id);
    ELIGIBLE_ENTITIES.contains(&bare)
}

/// Returns whether `index` is a valid slot index for the upstream `size: 2` slot group.
pub fn is_valid_slot_index(index: i32) -> bool {
    index >= 0 && (index as usize) < SLOT_SIZE
}

/// Returns whether a slot index is disabled inside `CuriosSlotReference`.
///
/// Mirrors `CuriosSlotReference#isDisabledSlot(int)`, which always returns `false`.
pub fn is_disabled_slot(_slot_index: i32) -> bool {
    false
}

/// Curios slot type definition matching `curios/slots/refinedstorage_curios_integration.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotDefinition {
    pub identifier: String,
    pub order: i32,
    pub size: usize,
    pub icon: String,
}

impl SlotDefinition {
    /// Upstream default definition (`order: 5`, `size: 2`, `icon: refinedstorage_curios_integration:slot/curios`).
    pub fn upstream_default() -> Self {
        Self {
            identifier: SLOT_IDENTIFIER.to_owned(),
            order: SLOT_ORDER,
            size: SLOT_SIZE,
            icon: SLOT_ICON.to_owned(),
        }
    }

    /// Validates identifier, icon namespace, and positive slot size.
    pub fn validate(&self) -> Result<(), &'static str> {
        if !is_valid_id(&self.identifier) {
            return Err("invalid slot identifier");
        }
        if self.size == 0 {
            return Err("slot size must be at least 1");
        }
        if !is_valid_id(&self.icon) || !self.icon.contains(':') {
            return Err("slot icon must be a namespaced resource id");
        }
        Ok(())
    }
}

/// Curios entity binding matching `curios/entities/refinedstorage_curios_integration.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntityBinding {
    pub entities: Vec<String>,
    pub slots: Vec<String>,
}

impl EntityBinding {
    /// Upstream default binding (`entities: ["player"]`, `slots: ["refinedstorage_curios_integration"]`).
    pub fn upstream_default() -> Self {
        Self {
            entities: ELIGIBLE_ENTITIES.iter().map(|s| (*s).to_owned()).collect(),
            slots: vec![SLOT_IDENTIFIER.to_owned()],
        }
    }

    /// Checks whether `entity_id` receives `slot_identifier` under this binding.
    pub fn grants_slot(&self, entity_id: &str, slot_identifier: &str) -> bool {
        let bare = entity_id.strip_prefix("minecraft:").unwrap_or(entity_id);
        self.entities
            .iter()
            .any(|e| e.strip_prefix("minecraft:").unwrap_or(e.as_str()) == bare)
            && self.slots.iter().any(|s| s == slot_identifier)
    }
}

/// Pure-Rust error type for `CuriosSlotReferenceFactory` stream encoding/decoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CodecError {
    /// VarInt exceeded 5 bytes.
    VarIntTooLong,
    /// Input buffer ended before the full value could be decoded.
    UnexpectedEof,
    /// Decoded string byte length was negative.
    NegativeLength(i32),
    /// String byte length exceeded `MAX_UTF8_STRING_BYTES`.
    LengthTooLarge(usize),
    /// String bytes were not valid UTF-8.
    InvalidUtf8,
    /// Extra unread bytes remained when exact decoding was requested.
    TrailingBytes(usize),
}

/// Pure-Rust mirror of `com.refinedmods.refinedstorage.curios.CuriosSlotReference`.
///
/// Matches the upstream Java record `(String identifier, int index)` and its `StreamCodec`
/// (`ByteBufCodecs.STRING_UTF8`, `ByteBufCodecs.INT`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CuriosSlotReference {
    pub identifier: String,
    pub index: i32,
}

impl CuriosSlotReference {
    /// Create a new slot reference for `(identifier, index)`.
    pub fn new(identifier: impl Into<String>, index: i32) -> Self {
        Self {
            identifier: identifier.into(),
            index,
        }
    }

    /// Create a slot reference targeting the default Refined Storage Curios slot identifier.
    pub fn for_rs(index: i32) -> Self {
        Self::new(SLOT_IDENTIFIER, index)
    }

    /// Mirrors `CuriosSlotReference#isDisabledSlot(int)` (always `false` upstream).
    pub fn is_disabled_slot(&self, slot_index: i32) -> bool {
        is_disabled_slot(slot_index)
    }

    /// Registry ID of the factory backing this reference (`refinedstorage_curios_integration:curios`).
    pub fn factory_id(&self) -> &'static str {
        FACTORY_ID
    }

    /// Encodes `(identifier, index)` matching `CuriosSlotReferenceFactory.STREAM_CODEC`:
    /// - `ByteBufCodecs.STRING_UTF8`: VarInt byte length + UTF-8 bytes
    /// - `ByteBufCodecs.INT`: big-endian signed 32-bit integer
    pub fn encode_stream(&self) -> Result<Vec<u8>, CodecError> {
        let bytes = self.identifier.as_bytes();
        if bytes.len() > MAX_UTF8_STRING_BYTES {
            return Err(CodecError::LengthTooLarge(bytes.len()));
        }
        let mut out = Vec::with_capacity(5 + bytes.len() + 4);
        write_varint(&mut out, bytes.len() as i32);
        out.extend_from_slice(bytes);
        out.extend_from_slice(&self.index.to_be_bytes());
        Ok(out)
    }

    /// Decodes a `CuriosSlotReference` from the start of `input`, returning `(value, bytes_read)`.
    pub fn decode_stream(input: &[u8]) -> Result<(Self, usize), CodecError> {
        let (len, mut pos) = read_varint(input)?;
        if len < 0 {
            return Err(CodecError::NegativeLength(len));
        }
        let len = len as usize;
        if len > MAX_UTF8_STRING_BYTES {
            return Err(CodecError::LengthTooLarge(len));
        }
        let end = pos.checked_add(len).ok_or(CodecError::UnexpectedEof)?;
        if input.len() < end {
            return Err(CodecError::UnexpectedEof);
        }
        let identifier = std::str::from_utf8(&input[pos..end])
            .map_err(|_| CodecError::InvalidUtf8)?
            .to_owned();
        pos = end;
        let idx_end = pos.checked_add(4).ok_or(CodecError::UnexpectedEof)?;
        if input.len() < idx_end {
            return Err(CodecError::UnexpectedEof);
        }
        let index = i32::from_be_bytes([
            input[pos],
            input[pos + 1],
            input[pos + 2],
            input[pos + 3],
        ]);
        Ok((Self { identifier, index }, idx_end))
    }

    /// Decodes a `CuriosSlotReference`, rejecting any trailing bytes.
    pub fn decode_stream_exact(input: &[u8]) -> Result<Self, CodecError> {
        let (value, read) = Self::decode_stream(input)?;
        if read != input.len() {
            return Err(CodecError::TrailingBytes(input.len() - read));
        }
        Ok(value)
    }

    /// Concise human-readable form for commands and diagnostics.
    pub fn display_string(&self) -> String {
        format!("{}:{}[{}]", FACTORY_ID, self.identifier, self.index)
    }
}

fn write_varint(out: &mut Vec<u8>, value: i32) {
    let mut v = value as u32;
    loop {
        if (v & !0x7F) == 0 {
            out.push(v as u8);
            return;
        }
        out.push(((v & 0x7F) | 0x80) as u8);
        v >>= 7;
    }
}

fn read_varint(input: &[u8]) -> Result<(i32, usize), CodecError> {
    let mut value: u32 = 0;
    let mut shift: u32 = 0;
    for (idx, &byte) in input.iter().enumerate() {
        value |= ((byte & 0x7F) as u32) << shift;
        if (byte & 0x80) == 0 {
            return Ok((value as i32, idx + 1));
        }
        shift += 7;
        if shift >= 35 {
            return Err(CodecError::VarIntTooLong);
        }
    }
    Err(CodecError::UnexpectedEof)
}

/// Pure-Rust representation of a slot mutation failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SlotMutationError {
    /// Slot index was outside `0..SLOT_SIZE`.
    InvalidSlotIndex(i32),
    /// Item was not allowed in `curios:refinedstorage_curios_integration`.
    ItemNotEligible(String),
    /// Target slot already contains an item.
    SlotOccupied(usize),
    /// Target slot is empty.
    SlotEmpty(usize),
    /// A `mod_slot_will_change` listener cancelled the mutation.
    Cancelled,
    /// Attempted to equip a stack whose count was not 1.
    InvalidStackCount(u32),
    /// Failed to serialize or persist the slot attachment.
    PersistenceFailed(String),
}

/// Fixed-size slot container mirroring a player's `refinedstorage_curios_integration` Curios slots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotContainer<T> {
    slots: [Option<T>; SLOT_SIZE],
}

impl<T> Default for SlotContainer<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> SlotContainer<T> {
    /// Creates an empty 2-slot container.
    pub fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
        }
    }

    /// Reads the value at `index`, or `None` if empty or out of bounds.
    pub fn get(&self, index: usize) -> Option<&T> {
        self.slots.get(index).and_then(|s| s.as_ref())
    }

    /// Replaces slot `index` with `value`, returning the previous value.
    pub fn set(&mut self, index: usize, value: Option<T>) -> Result<Option<T>, SlotMutationError> {
        if index >= SLOT_SIZE {
            return Err(SlotMutationError::InvalidSlotIndex(index as i32));
        }
        Ok(std::mem::replace(&mut self.slots[index], value))
    }

    /// Takes the value from slot `index`, leaving it empty.
    pub fn take(&mut self, index: usize) -> Result<Option<T>, SlotMutationError> {
        self.set(index, None)
    }

    /// Equips `value` into empty slot `index`.
    pub fn equip(&mut self, index: usize, value: T) -> Result<(), SlotMutationError> {
        if index >= SLOT_SIZE {
            return Err(SlotMutationError::InvalidSlotIndex(index as i32));
        }
        if self.slots[index].is_some() {
            return Err(SlotMutationError::SlotOccupied(index));
        }
        self.slots[index] = Some(value);
        Ok(())
    }

    /// Removes and returns the value from occupied slot `index`.
    pub fn unequip(&mut self, index: usize) -> Result<T, SlotMutationError> {
        if index >= SLOT_SIZE {
            return Err(SlotMutationError::InvalidSlotIndex(index as i32));
        }
        self.slots[index].take().ok_or(SlotMutationError::SlotEmpty(index))
    }

    /// Number of non-empty slots.
    pub fn occupied_count(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }

    /// First empty slot index, if any.
    pub fn first_empty(&self) -> Option<usize> {
        self.slots.iter().position(|s| s.is_none())
    }

    /// Borrowed view of all slots as a slice.
    pub fn as_slice(&self) -> &[Option<T>] {
        &self.slots
    }

    /// Iterates `(index, &Option<T>)` in slot order.
    pub fn iter_indexed(&self) -> impl Iterator<Item = (usize, &Option<T>)> {
        self.slots.iter().enumerate()
    }
}

/// Pure-Rust mirror of `CuriosSlotReferenceProvider#find(Player, Set<Item>)`.
///
/// Iterates the slots in index order, keeps entries whose item id is in `allowed_items`,
/// and returns a `CuriosSlotReference(identifier, index)` for each match.
pub fn find_references<T, F>(
    slots: &[Option<T>],
    identifier: &str,
    allowed_items: &[&str],
    item_id_of: F,
) -> Vec<CuriosSlotReference>
where
    F: Fn(&T) -> &str,
{
    let mut out = Vec::new();
    for (index, entry) in slots.iter().enumerate() {
        if let Some(value) = entry {
            let id = item_id_of(value);
            if allowed_items.contains(&id) {
                out.push(CuriosSlotReference::new(identifier, index as i32));
            }
        }
    }
    out
}

/// Resolves a single `CuriosSlotReference` against a slot slice, mirroring `CuriosSlotReference#resolve`.
pub fn resolve_reference<'a, T>(
    reference: &CuriosSlotReference,
    expected_identifier: &str,
    slots: &'a [Option<T>],
) -> Option<&'a T> {
    if reference.identifier != expected_identifier || reference.index < 0 {
        return None;
    }
    slots.get(reference.index as usize).and_then(|s| s.as_ref())
}

/// Deterministic bidirectional table assigning compact `u64` `ItemPlace::Mod` keys to `(player_uuid, slot_index)`.
///
/// Necessary because player UUIDs are 128-bit while Horizon's `PlaceProvider` keys are 64-bit.
#[derive(Clone, Debug, Default)]
pub struct PlaceKeyTable {
    next_key: u64,
    by_slot: BTreeMap<(u128, usize), u64>,
    by_key: HashMap<u64, (u128, usize)>,
}

impl PlaceKeyTable {
    /// Creates an empty key table (first allocated key is `1`).
    pub fn new() -> Self {
        Self {
            next_key: 1,
            by_slot: BTreeMap::new(),
            by_key: HashMap::new(),
        }
    }

    /// Returns the existing key for `(player_uuid, slot_index)` or allocates the next deterministic key.
    pub fn key_for(&mut self, player_uuid: u128, slot_index: usize) -> Result<u64, SlotMutationError> {
        if slot_index >= SLOT_SIZE {
            return Err(SlotMutationError::InvalidSlotIndex(slot_index as i32));
        }
        if let Some(&existing) = self.by_slot.get(&(player_uuid, slot_index)) {
            return Ok(existing);
        }
        if self.next_key == 0 {
            self.next_key = 1;
        }
        let key = self.next_key;
        self.next_key = self.next_key.checked_add(1).unwrap_or(1);
        self.by_slot.insert((player_uuid, slot_index), key);
        self.by_key.insert(key, (player_uuid, slot_index));
        Ok(key)
    }

    /// Looks up `(player_uuid, slot_index)` for a previously allocated `key`.
    pub fn resolve(&self, key: u64) -> Option<(u128, usize)> {
        self.by_key.get(&key).copied()
    }

    /// Number of allocated slot keys.
    pub fn len(&self) -> usize {
        self.by_key.len()
    }

    /// Returns whether no keys have been allocated yet.
    pub fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }
}

/// Serializes the canonical `curios:refinedstorage_curios_integration` item tag JSON.
///
/// Marks all 6 upstream entries `"required": false` so standalone loads succeed when
/// `refinedstorage` / `refinedstorage_quartz_arsenal` are absent, while resolving identically
/// whenever those mods are present.
pub fn item_tag_json() -> String {
    let entries = ELIGIBLE_ITEMS
        .iter()
        .map(|id| format!("    {{\n      \"id\": \"{id}\",\n      \"required\": false\n    }}"))
        .collect::<Vec<_>>()
        .join(",\n");
    format!("{{\n  \"replace\": false,\n  \"values\": [\n{entries}\n  ]\n}}\n")
}

/// Formats a concise status summary line for `/rscurios status`.
pub fn format_status_header() -> String {
    format!(
        "{MOD_ID}: id={SLOT_IDENTIFIER} display=\"{LANG_DISPLAY}\" order={SLOT_ORDER} size={SLOT_SIZE} icon={SLOT_ICON} factory={FACTORY_ID} tag={ITEM_TAG}"
    )
}

/// Formats a player's 2 slot contents for `/rscurios status`.
pub fn format_slot_line(index: usize, entry: Option<(&str, u32)>) -> String {
    match entry {
        Some((item_id, count)) => format!("  slot[{index}]: {item_id} x{count}"),
        None => format!("  slot[{index}]: (empty)"),
    }
}

/// Formats the output of `CuriosSlotReferenceProvider::find` for `/rscurios find`.
pub fn format_reference_list(refs: &[CuriosSlotReference]) -> String {
    if refs.is_empty() {
        format!("{MOD_ID}: 0 matching slot references")
    } else {
        let joined = refs
            .iter()
            .map(CuriosSlotReference::display_string)
            .collect::<Vec<_>>()
            .join(", ");
        format!("{MOD_ID}: {} match(es): {joined}", refs.len())
    }
}
