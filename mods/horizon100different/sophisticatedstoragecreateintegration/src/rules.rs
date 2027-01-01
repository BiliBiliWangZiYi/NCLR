//! Pure domain rules for Sophisticated Storage Create Integration
//! (`sophisticatedstoragecreateintegration`).
//!
//! Zero Horizon types and zero external dependencies; unit-tested in `tests/logic`.
//! Every rule here is a clean-room Rust implementation matching the exact behavior
//! of `sophisticatedstoragecreateintegration-1.21.1-0.1.23.246.jar`.

use std::collections::BTreeMap;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "sophisticatedstoragecreateintegration";

/// Upstream network protocol version string from `neoforge.mods.toml`.
pub const NETWORK_PROTOCOL_VERSION: &str = "0.1.23";

/// Owned custom-payload channel for requesting a mounted storage menu open (C2S).
///
/// Upstream registers `sophisticatedcore:open_mounted_storage_inventory`; in Horizon
/// we declare it under our own namespace so we never claim a foreign mod's namespace.
pub const CHANNEL_OPEN_MOUNTED_STORAGE: &str =
    "sophisticatedstoragecreateintegration:open_mounted_storage_inventory";

/// Owned custom-payload channel for syncing mounted storage openness (S2C).
pub const CHANNEL_STORAGE_OPENNESS: &str =
    "sophisticatedstoragecreateintegration:storage_openness";

/// Menu type IDs registered upstream by `ModContent`.
pub const MENU_MOUNTED_STORAGE: &str = "sophisticatedstoragecreateintegration:mounted_storage";
pub const MENU_MOUNTED_STORAGE_SETTINGS: &str =
    "sophisticatedstoragecreateintegration:mounted_storage_settings";
pub const MENU_MOUNTED_LIMITED_BARREL: &str =
    "sophisticatedstoragecreateintegration:mounted_limited_barrel";
pub const MENU_MOUNTED_LIMITED_BARREL_SETTINGS: &str =
    "sophisticatedstoragecreateintegration:mounted_limited_barrel_settings";

/// Exact chest block IDs registered with `SophisticatedChestBlockTransformer` in `ModContent.onModSetup`.
pub const CHEST_TRANSFORMER_BLOCKS: [&str; 6] = [
    "sophisticatedstorage:chest",
    "sophisticatedstorage:copper_chest",
    "sophisticatedstorage:iron_chest",
    "sophisticatedstorage:gold_chest",
    "sophisticatedstorage:diamond_chest",
    "sophisticatedstorage:netherite_chest",
];

/// Wooden storage block entity types registered with `SophisticatedStorageSafeNbtWriter.Wooden`.
pub const SAFE_NBT_WOODEN_BE_TYPES: [&str; 3] = [
    "sophisticatedstorage:chest",
    "sophisticatedstorage:barrel",
    "sophisticatedstorage:limited_barrel",
];

/// Non-wooden storage block entity types registered with base `SophisticatedStorageSafeNbtWriter`.
pub const SAFE_NBT_BASE_BE_TYPES: [&str; 1] = ["sophisticatedstorage:shulker_box"];

/// All 42 `StorageBlockBase` block IDs from `sophisticatedstorage` 1.6.10 recognized by movement checks.
///
/// Verified directly against `sophisticatedstorage-1.21.1-1.6.10.2206.jar`:
/// 6 chests, 6 barrels, 24 limited barrels (`limited_barrel_{1..4}` and
/// `limited_<tier>_barrel_{1..4}`), and 6 shulker boxes. Non-`StorageBlockBase`
/// blocks (`controller`, `storage_io`, `storage_input`, `storage_output`,
/// `storage_link`, `decoration_table`, `*_storage_connector`) are intentionally excluded.
pub const KNOWN_STORAGE_BLOCKS: [&str; 42] = [
    "sophisticatedstorage:chest",
    "sophisticatedstorage:copper_chest",
    "sophisticatedstorage:iron_chest",
    "sophisticatedstorage:gold_chest",
    "sophisticatedstorage:diamond_chest",
    "sophisticatedstorage:netherite_chest",
    "sophisticatedstorage:barrel",
    "sophisticatedstorage:copper_barrel",
    "sophisticatedstorage:iron_barrel",
    "sophisticatedstorage:gold_barrel",
    "sophisticatedstorage:diamond_barrel",
    "sophisticatedstorage:netherite_barrel",
    "sophisticatedstorage:limited_barrel_1",
    "sophisticatedstorage:limited_barrel_2",
    "sophisticatedstorage:limited_barrel_3",
    "sophisticatedstorage:limited_barrel_4",
    "sophisticatedstorage:limited_copper_barrel_1",
    "sophisticatedstorage:limited_copper_barrel_2",
    "sophisticatedstorage:limited_copper_barrel_3",
    "sophisticatedstorage:limited_copper_barrel_4",
    "sophisticatedstorage:limited_iron_barrel_1",
    "sophisticatedstorage:limited_iron_barrel_2",
    "sophisticatedstorage:limited_iron_barrel_3",
    "sophisticatedstorage:limited_iron_barrel_4",
    "sophisticatedstorage:limited_gold_barrel_1",
    "sophisticatedstorage:limited_gold_barrel_2",
    "sophisticatedstorage:limited_gold_barrel_3",
    "sophisticatedstorage:limited_gold_barrel_4",
    "sophisticatedstorage:limited_diamond_barrel_1",
    "sophisticatedstorage:limited_diamond_barrel_2",
    "sophisticatedstorage:limited_diamond_barrel_3",
    "sophisticatedstorage:limited_diamond_barrel_4",
    "sophisticatedstorage:limited_netherite_barrel_1",
    "sophisticatedstorage:limited_netherite_barrel_2",
    "sophisticatedstorage:limited_netherite_barrel_3",
    "sophisticatedstorage:limited_netherite_barrel_4",
    "sophisticatedstorage:shulker_box",
    "sophisticatedstorage:copper_shulker_box",
    "sophisticatedstorage:iron_shulker_box",
    "sophisticatedstorage:gold_shulker_box",
    "sophisticatedstorage:diamond_shulker_box",
    "sophisticatedstorage:netherite_shulker_box",
];

/// Pitch of `NOTE_BLOCK_BASS` played when refusing packing tape on linked storage.
pub const PACKING_TAPE_LINKED_SOUND_PITCH: f32 = 0.7;

/// Check whether `id` is a valid Horizon identifier segment or namespaced id.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Result of Create's `BlockMovementChecks.MovementAllowedCheck`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovementCheckResult {
    Success,
    Pass,
}

/// Mirrors `ModContent.onModSetup` movement-allowed check lambda.
/// Returns `Success` for Sophisticated Storage blocks (chests, barrels, limited barrels, shulker boxes).
pub fn check_movement_allowed(block_id: &str) -> MovementCheckResult {
    if KNOWN_STORAGE_BLOCKS.contains(&block_id) || limited_barrel_slots(block_id).is_some() {
        MovementCheckResult::Success
    } else {
        MovementCheckResult::Pass
    }
}

/// Parses slot count (`1..=4`) from a limited barrel ID:
/// `sophisticatedstorage:limited_barrel_<1..=4>` or
/// `sophisticatedstorage:limited_<tier>_barrel_<1..=4>`.
pub fn limited_barrel_slots(block_id: &str) -> Option<i32> {
    let path = block_id.strip_prefix("sophisticatedstorage:limited_")?;
    let suffix = if let Some(n) = path.strip_prefix("barrel_") {
        n
    } else {
        const TIERS: [&str; 5] = ["copper", "iron", "gold", "diamond", "netherite"];
        TIERS.iter().find_map(|tier| {
            path.strip_prefix(tier)
                .and_then(|rest| rest.strip_prefix("_barrel_"))
        })?
    };
    match suffix {
        "1" => Some(1),
        "2" => Some(2),
        "3" => Some(3),
        "4" => Some(4),
        _ => None,
    }
}

/// Whether a block ID uses `SophisticatedChestBlockTransformer`.
pub fn has_chest_transformer(block_id: &str) -> bool {
    CHEST_TRANSFORMER_BLOCKS.contains(&block_id)
}

/// High-level storage item hierarchy matching `MountedSophisticatedStorage`'s mapper registration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageKind {
    Chest,
    Barrel,
    LimitedBarrel,
    ShulkerBox,
}

impl StorageKind {
    /// Classify a `sophisticatedstorage:*` block ID, if recognized.
    pub fn from_block_id(block_id: &str) -> Option<Self> {
        if check_movement_allowed(block_id) != MovementCheckResult::Success {
            return None;
        }
        if limited_barrel_slots(block_id).is_some() {
            Some(Self::LimitedBarrel)
        } else if block_id.contains("barrel") {
            Some(Self::Barrel)
        } else if block_id.contains("shulker_box") {
            Some(Self::ShulkerBox)
        } else if block_id.contains("chest") {
            Some(Self::Chest)
        } else {
            None
        }
    }

    /// Mirrors `WoodStorageBlockEntity` check in `SophisticatedStorageSafeNbtWriter.Wooden`.
    pub fn is_wooden(self) -> bool {
        !matches!(self, Self::ShulkerBox)
    }

    /// Mirrors `BarrelBlockItem` check for barrel-specific NBT/component mappers.
    pub fn is_barrel(self) -> bool {
        matches!(self, Self::Barrel | Self::LimitedBarrel)
    }

    /// Returns the menu ID opened for this storage kind.
    pub fn menu_id(self) -> &'static str {
        match self {
            Self::LimitedBarrel => MENU_MOUNTED_LIMITED_BARREL,
            Self::Chest | Self::Barrel | Self::ShulkerBox => MENU_MOUNTED_STORAGE,
        }
    }

    /// Returns the settings menu ID for this storage kind.
    pub fn settings_menu_id(self) -> &'static str {
        match self {
            Self::LimitedBarrel => MENU_MOUNTED_LIMITED_BARREL_SETTINGS,
            Self::Chest | Self::Barrel | Self::ShulkerBox => MENU_MOUNTED_STORAGE_SETTINGS,
        }
    }

    /// Short canonical label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Chest => "chest",
            Self::Barrel => "barrel",
            Self::LimitedBarrel => "limited_barrel",
            Self::ShulkerBox => "shulker_box",
        }
    }
}

// ---------------------------------------------------------------------------
// SophisticatedChestBlockTransformer
// ---------------------------------------------------------------------------

/// Horizontal facing directions for chests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    North,
    East,
    South,
    West,
}

impl Direction {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "north" => Some(Self::North),
            "east" => Some(Self::East),
            "south" => Some(Self::South),
            "west" => Some(Self::West),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::East => "east",
            Self::South => "south",
            Self::West => "west",
        }
    }

    pub fn rotate_cw(self) -> Self {
        match self {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
        }
    }

    pub fn rotate_ccw(self) -> Self {
        match self {
            Self::North => Self::West,
            Self::West => Self::South,
            Self::South => Self::East,
            Self::East => Self::North,
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Self::North => Self::South,
            Self::South => Self::North,
            Self::East => Self::West,
            Self::West => Self::East,
        }
    }

    /// Step delta `[dx, dy, dz]`.
    pub fn step(self) -> [i32; 3] {
        match self {
            Self::North => [0, 0, -1],
            Self::South => [0, 0, 1],
            Self::East => [1, 0, 0],
            Self::West => [-1, 0, 0],
        }
    }
}

/// Rotation axis from Create's `StructureTransform`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

/// Vanilla `Rotation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rotation {
    None,
    Clockwise90,
    Clockwise180,
    CounterClockwise90,
}

impl Rotation {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "none" | "0" => Some(Self::None),
            "clockwise_90" | "cw90" | "90" => Some(Self::Clockwise90),
            "clockwise_180" | "180" => Some(Self::Clockwise180),
            "counterclockwise_90" | "ccw90" | "270" => Some(Self::CounterClockwise90),
            _ => None,
        }
    }

    pub fn rotate(self, dir: Direction) -> Direction {
        match self {
            Self::None => dir,
            Self::Clockwise90 => dir.rotate_cw(),
            Self::Clockwise180 => dir.opposite(),
            Self::CounterClockwise90 => dir.rotate_ccw(),
        }
    }
}

/// Vanilla `Mirror`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mirror {
    None,
    LeftRight,
    FrontBack,
}

impl Mirror {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "left_right" | "lr" => Some(Self::LeftRight),
            "front_back" | "fb" => Some(Self::FrontBack),
            _ => None,
        }
    }

    /// Mirrors vanilla `Mirror.getRotation(Direction)`.
    pub fn get_rotation(self, facing: Direction) -> Rotation {
        match (self, facing) {
            (Self::LeftRight, Direction::North | Direction::South) => Rotation::Clockwise180,
            (Self::FrontBack, Direction::East | Direction::West) => Rotation::Clockwise180,
            _ => Rotation::None,
        }
    }
}

/// Vanilla `ChestType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChestType {
    Single,
    Left,
    Right,
}

impl ChestType {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "single" => Some(Self::Single),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Self::Single => Self::Single,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// Chest block state properties transformed by `SophisticatedChestBlockTransformer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChestState {
    pub facing: Direction,
    pub chest_type: ChestType,
}

/// Subset of Create's `StructureTransform` used by `SophisticatedChestBlockTransformer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StructureTransform {
    pub mirror: Option<Mirror>,
    pub rotation_axis: Axis,
    pub rotation: Option<Rotation>,
}

/// Exact port of `SophisticatedChestBlockTransformer.transform`.
///
/// 1. If `mirror` is present, rotate `facing` by `mirror.get_rotation(facing)`,
///    then flip `LEFT <-> RIGHT` (leaving `SINGLE` unchanged).
/// 2. If `rotation_axis == Axis::Y` and `rotation` is present, rotate `facing` by `rotation`.
pub fn transform_chest_state(mut state: ChestState, t: StructureTransform) -> ChestState {
    if let Some(mirror) = t.mirror {
        let rot = mirror.get_rotation(state.facing);
        state.facing = rot.rotate(state.facing);
        if state.chest_type != ChestType::Single {
            state.chest_type = state.chest_type.opposite();
        }
    }
    if t.rotation_axis == Axis::Y
        && let Some(rotation) = t.rotation
    {
        state.facing = rotation.rotate(state.facing);
    }
    state
}

/// Mirrors vanilla `ChestBlock.getConnectedDirection` used by `MountedSophisticatedStorage.handleInteraction`
/// and `openMenu` to redirect clicks on the `LEFT` half of a double chest to its connected `RIGHT` half.
pub fn connected_chest_pos(pos: [i32; 3], state: ChestState) -> [i32; 3] {
    if state.chest_type != ChestType::Left {
        return pos;
    }
    double_chest_partner_pos(pos, state.facing, state.chest_type)
}

/// Computes the partner half position of a double chest, matching `MountedSophisticatedStorage.unmount`:
/// `LEFT` partners clockwise of `facing`, `RIGHT` partners counter-clockwise of `facing`.
/// For `ChestType::Single`, returns `pos` unchanged.
pub fn double_chest_partner_pos(pos: [i32; 3], facing: Direction, chest_type: ChestType) -> [i32; 3] {
    let dir = match chest_type {
        ChestType::Single => return pos,
        ChestType::Left => facing.rotate_cw(),
        ChestType::Right => facing.rotate_ccw(),
    };
    let [dx, dy, dz] = dir.step();
    [pos[0] + dx, pos[1] + dy, pos[2] + dz]
}

// ---------------------------------------------------------------------------
// NBT <-> DataComponent Mappers (MountedSophisticatedStorage.NBT_TO_COMPONENT_MAPPERS)
// ---------------------------------------------------------------------------

/// Supported vanilla wood types for `WoodStorageBlockItem` mapper fallback.
pub const WOOD_TYPES: [&str; 12] = [
    "oak", "spruce", "birch", "acacia", "cherry", "jungle", "dark_oak", "crimson", "warped",
    "mangrove", "bamboo", "pale_oak",
];

/// Typed value stored in our pure-Rust NBT/component mirror.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TagValue {
    Bool(bool),
    String(String),
    SlotColors(BTreeMap<String, u8>),
    Materials(BTreeMap<String, String>),
}

/// Exact mapping entry registered in `MountedSophisticatedStorage.<clinit>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NbtMapperSpec {
    pub nbt_key: &'static str,
    pub component_key: &'static str,
    pub scope: MapperScope,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapperScope {
    /// Applies to all `StorageBlockItem` subclasses (chest, barrel, limited barrel, shulker box).
    Storage,
    /// Applies to `BarrelBlockItem` subclasses (barrel, limited barrel).
    Barrel,
    /// Applies to `WoodStorageBlockItem` subclasses (chest, barrel, limited barrel).
    Wood,
}

impl MapperScope {
    pub fn applies_to(self, kind: StorageKind) -> bool {
        match self {
            Self::Storage => true,
            Self::Barrel => kind.is_barrel(),
            Self::Wood => kind.is_wooden(),
        }
    }
}

/// All 11 exact NBT-to-DataComponent mappers from `MountedSophisticatedStorage.<clinit>`.
pub const NBT_COMPONENT_MAPPERS: [NbtMapperSpec; 11] = [
    NbtMapperSpec { nbt_key: "displayName", component_key: "minecraft:custom_name", scope: MapperScope::Storage },
    NbtMapperSpec { nbt_key: "locked", component_key: "sophisticatedstorage:locked", scope: MapperScope::Storage },
    NbtMapperSpec { nbt_key: "showLock", component_key: "sophisticatedstorage:lock_visible", scope: MapperScope::Storage },
    NbtMapperSpec { nbt_key: "showTier", component_key: "sophisticatedstorage:shows_tier", scope: MapperScope::Storage },
    NbtMapperSpec { nbt_key: "showUpgrades", component_key: "sophisticatedstorage:upgrades_visible", scope: MapperScope::Storage },
    NbtMapperSpec { nbt_key: "showCounts", component_key: "sophisticatedstorage:counts_visible", scope: MapperScope::Barrel },
    NbtMapperSpec { nbt_key: "showFillLevels", component_key: "sophisticatedstorage:fill_levels_visible", scope: MapperScope::Barrel },
    NbtMapperSpec { nbt_key: "slotColors", component_key: "sophisticatedstorage:slot_colors", scope: MapperScope::Barrel },
    NbtMapperSpec { nbt_key: "woodType", component_key: "sophisticatedstorage:wood_type", scope: MapperScope::Wood },
    NbtMapperSpec { nbt_key: "packed", component_key: "sophisticatedstorage:packed", scope: MapperScope::Wood },
    NbtMapperSpec { nbt_key: "materials", component_key: "sophisticatedstorage:barrel_materials", scope: MapperScope::Barrel },
];

/// Normalize wood type matching upstream `lambda$static$8`: unknown names fall back to `"acacia"`.
pub fn normalize_wood_type(name: &str) -> &'static str {
    WOOD_TYPES
        .iter()
        .copied()
        .find(|w| *w == name)
        .unwrap_or("acacia")
}

/// Convert storage block-entity NBT entries to item DataComponents for `kind`.
pub fn map_nbt_to_components(
    kind: StorageKind,
    nbt: &BTreeMap<String, TagValue>,
) -> BTreeMap<String, TagValue> {
    let mut components = BTreeMap::new();
    for spec in NBT_COMPONENT_MAPPERS {
        if !spec.scope.applies_to(kind) {
            continue;
        }
        if let Some(value) = nbt.get(spec.nbt_key) {
            let mapped = if spec.nbt_key == "woodType" {
                match value {
                    TagValue::String(s) => TagValue::String(normalize_wood_type(s).to_owned()),
                    other => other.clone(),
                }
            } else {
                value.clone()
            };
            components.insert(spec.component_key.to_owned(), mapped);
        }
    }
    components
}

/// Convert item DataComponents back to storage block-entity NBT entries on `unmount`.
pub fn map_components_to_nbt(
    kind: StorageKind,
    components: &BTreeMap<String, TagValue>,
) -> BTreeMap<String, TagValue> {
    let mut nbt = BTreeMap::new();
    apply_components_to_nbt(kind, &mut nbt, components);
    nbt
}

/// Exact port of `MountedSophisticatedStorage.setNbtValueFromComponent` over all applicable mappers:
/// present components write their normalized NBT key, while absent components **remove** stale keys.
pub fn apply_components_to_nbt(
    kind: StorageKind,
    nbt: &mut BTreeMap<String, TagValue>,
    components: &BTreeMap<String, TagValue>,
) {
    for spec in NBT_COMPONENT_MAPPERS {
        if !spec.scope.applies_to(kind) {
            continue;
        }
        if let Some(value) = components.get(spec.component_key) {
            let mapped = if spec.nbt_key == "woodType" {
                match value {
                    TagValue::String(s) => TagValue::String(normalize_wood_type(s).to_owned()),
                    other => other.clone(),
                }
            } else {
                value.clone()
            };
            nbt.insert(spec.nbt_key.to_owned(), mapped);
        } else {
            nbt.remove(spec.nbt_key);
        }
    }
}

// ---------------------------------------------------------------------------
// SophisticatedStorageSafeNbtWriter
// ---------------------------------------------------------------------------

/// Safe schematic NBT payload produced by `SophisticatedStorageSafeNbtWriter`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SafeSchematicNbt {
    pub main_color: i32,
    pub accent_color: i32,
    pub wood_type: Option<String>,
}

/// Strips all inventory, upgrade, UUID, and secret tags for Create schematic saving.
/// Matches `SophisticatedStorageSafeNbtWriter` and `$Wooden`.
pub fn write_safe_nbt(
    kind: StorageKind,
    main_color: i32,
    accent_color: i32,
    wood_type: Option<&str>,
) -> SafeSchematicNbt {
    SafeSchematicNbt {
        main_color,
        accent_color,
        wood_type: if kind.is_wooden() {
            wood_type.map(|w| normalize_wood_type(w).to_owned())
        } else {
            None
        },
    }
}

impl SafeSchematicNbt {
    /// Deterministic JSON representation mirroring Create's saved tag shape:
    /// `{ "storageWrapper": { "mainColor": .., "accentColor": .. }, "woodType": .. }`.
    pub fn to_json(&self) -> String {
        match &self.wood_type {
            Some(wood) => format!(
                "{{\"storageWrapper\":{{\"mainColor\":{},\"accentColor\":{}}},\"woodType\":\"{}\"}}",
                self.main_color, self.accent_color, wood
            ),
            None => format!(
                "{{\"storageWrapper\":{{\"mainColor\":{},\"accentColor\":{}}}}}",
                self.main_color, self.accent_color
            ),
        }
    }
}

// ---------------------------------------------------------------------------
// MountedLinkedStorageEndpointAdapter
// ---------------------------------------------------------------------------

/// Compatibility result from `ILinkedStorageEndpointAdapter.getCompatibility`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkedCompatibility {
    Incompatible,
    Compatible,
    HasContents,
}

/// Canonical endpoint metadata stored on linked storages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedEndpointData {
    pub group_id: String,
    pub endpoint_id: String,
}

/// Subset of storage contents copied by `copyCanonicalContents`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanonicalContentsSummary {
    pub number_of_inventory_slots: i32,
    pub number_of_upgrade_slots: i32,
    pub sort_by: String,
}

/// Exact port of `MountedLinkedStorageEndpointAdapter.getCompatibility`.
pub fn check_linked_compatibility(
    is_link_candidate: bool,
    endpoint_compat_key: &str,
    descriptor_compat_key: &str,
    inventory_empty: bool,
    upgrades_empty: bool,
) -> LinkedCompatibility {
    if !is_link_candidate || endpoint_compat_key != descriptor_compat_key {
        return LinkedCompatibility::Incompatible;
    }
    if inventory_empty && upgrades_empty {
        LinkedCompatibility::Compatible
    } else {
        LinkedCompatibility::HasContents
    }
}

// ---------------------------------------------------------------------------
// MountedSophisticatedStorage.handleInteraction decision tree
// ---------------------------------------------------------------------------

/// Tool mode subset from `StorageToolItem.Mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageToolMode {
    Lock,
    Other,
}

/// Item held in player's main hand during contraption storage interaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeldItemAction {
    None,
    PackingTape,
    EnderLinker,
    StorageTierUpgrade,
    StorageTool(StorageToolMode),
    UpgradeItem,
    Paintbrush,
}

impl HeldItemAction {
    /// Parse a CLI word into a held-item interaction action.
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "none" | "empty" => Some(Self::None),
            "packing_tape" => Some(Self::PackingTape),
            "ender_linker" => Some(Self::EnderLinker),
            "tier_upgrade" | "storage_tier_upgrade" => Some(Self::StorageTierUpgrade),
            "tool_lock" | "storage_tool_lock" => Some(Self::StorageTool(StorageToolMode::Lock)),
            "tool_other" | "storage_tool" => Some(Self::StorageTool(StorageToolMode::Other)),
            "upgrade" | "upgrade_item" => Some(Self::UpgradeItem),
            "paintbrush" | "paint" => Some(Self::Paintbrush),
            _ => None,
        }
    }
}

/// Input context for `resolve_interaction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InteractionContext {
    pub storage_kind: StorageKind,
    pub is_packed: bool,
    pub is_linked: bool,
    pub drop_packed_config: bool,
    pub local_pos: [i32; 3],
    pub chest_state: Option<ChestState>,
    pub held: HeldItemAction,
}

/// Deterministic outcome matching `MountedSophisticatedStorage.handleInteraction`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InteractionOutcome {
    /// Packed storage denies all interaction (returns `false`).
    DeniedPacked,
    /// Packing tape refused on linked storage (`drop_packed=true` shows disabled msg;
    /// `drop_packed=false` plays bass note pitch 0.7 and shows linked-storage refusal).
    DenyPackingLinked {
        target_pos: [i32; 3],
        play_bass_sound: bool,
        message_key: &'static str,
    },
    /// Redirected to `EnderLinkerItem.tryLinkInteractionTarget`.
    TryLink { target_pos: [i32; 3] },
    /// Redirected to `StorageHolderTierUpgradeHandler.upgrade`.
    /// Per upstream bytecode, a `PASS` result falls straight through to `OpenMenu`.
    TryTierUpgrade {
        target_pos: [i32; 3],
        update_aux_half: bool,
    },
    /// Redirected to `StorageHolderToolHandler.tryStorageToolInteract`.
    TryTool {
        target_pos: [i32; 3],
        refresh_render: bool,
    },
    /// Redirected to `StorageBlockBase.tryAddSingleUpgrade`.
    TryAddUpgrade { target_pos: [i32; 3] },
    /// Redirected to `PaintbrushItem.paint`.
    TryPaint {
        target_pos: [i32; 3],
        refresh_render: bool,
    },
    /// Opens mounted storage menu (`mounted_storage` or `mounted_limited_barrel`).
    OpenMenu {
        target_pos: [i32; 3],
        menu_id: &'static str,
    },
}

impl InteractionOutcome {
    /// Concise deterministic summary for `/ssci interact`.
    pub fn as_summary(&self) -> String {
        match self {
            Self::DeniedPacked => "DeniedPacked".to_owned(),
            Self::DenyPackingLinked {
                target_pos,
                play_bass_sound,
                message_key,
            } => format!(
                "DenyPackingLinked target={target_pos:?} play_bass_sound={play_bass_sound} message_key={message_key}"
            ),
            Self::TryLink { target_pos } => format!("TryLink target={target_pos:?}"),
            Self::TryTierUpgrade {
                target_pos,
                update_aux_half,
            } => format!("TryTierUpgrade target={target_pos:?} update_aux_half={update_aux_half}"),
            Self::TryTool {
                target_pos,
                refresh_render,
            } => format!("TryTool target={target_pos:?} refresh_render={refresh_render}"),
            Self::TryAddUpgrade { target_pos } => format!("TryAddUpgrade target={target_pos:?}"),
            Self::TryPaint {
                target_pos,
                refresh_render,
            } => format!("TryPaint target={target_pos:?} refresh_render={refresh_render}"),
            Self::OpenMenu {
                target_pos,
                menu_id,
            } => format!("OpenMenu target={target_pos:?} menu={menu_id}"),
        }
    }
}

/// Exact port of `MountedSophisticatedStorage.handleInteraction` priority order.
pub fn resolve_interaction(ctx: InteractionContext) -> InteractionOutcome {
    if ctx.is_packed {
        return InteractionOutcome::DeniedPacked;
    }
    let target_pos = match ctx.chest_state {
        Some(cs) if ctx.storage_kind == StorageKind::Chest => connected_chest_pos(ctx.local_pos, cs),
        _ => ctx.local_pos,
    };
    let is_double_chest = ctx
        .chest_state
        .is_some_and(|cs| ctx.storage_kind == StorageKind::Chest && cs.chest_type != ChestType::Single);

    match ctx.held {
        HeldItemAction::PackingTape if ctx.is_linked => {
            if ctx.drop_packed_config {
                InteractionOutcome::DenyPackingLinked {
                    target_pos,
                    play_bass_sound: false,
                    message_key: "gui.sophisticatedstorage.status.packing_tape_disabled",
                }
            } else {
                InteractionOutcome::DenyPackingLinked {
                    target_pos,
                    play_bass_sound: true,
                    message_key: "gui.sophisticatedstorage.status.packing_tape_linked_storage",
                }
            }
        }
        HeldItemAction::EnderLinker => InteractionOutcome::TryLink { target_pos },
        HeldItemAction::StorageTierUpgrade => InteractionOutcome::TryTierUpgrade {
            target_pos,
            update_aux_half: is_double_chest,
        },
        HeldItemAction::StorageTool(mode) => InteractionOutcome::TryTool {
            target_pos,
            refresh_render: mode == StorageToolMode::Lock,
        },
        HeldItemAction::UpgradeItem => InteractionOutcome::TryAddUpgrade { target_pos },
        HeldItemAction::Paintbrush => InteractionOutcome::TryPaint {
            target_pos,
            refresh_render: true,
        },
        HeldItemAction::None | HeldItemAction::PackingTape => InteractionOutcome::OpenMenu {
            target_pos,
            menu_id: ctx.storage_kind.menu_id(),
        },
    }
}

// ---------------------------------------------------------------------------
// MountedStorageHolder lifecycle state & registry
// ---------------------------------------------------------------------------

/// Key identifying a mounted storage block on a contraption entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MountedKey {
    pub contraption_entity_id: i32,
    pub local_pos: [i32; 3],
}

/// Runtime state mirroring `MountedStorageHolder`.
#[derive(Clone, Debug, PartialEq)]
pub struct MountedStorageState {
    pub block_id: String,
    pub kind: StorageKind,
    pub world_pos: [f64; 3],
    pub should_be_open: bool,
    pub cleared_nbt: bool,
    pub dirty: bool,
    pub refresh_client_block_render: bool,
    pub is_packed: bool,
    pub main_color: i32,
    pub accent_color: i32,
    pub wood_type: Option<String>,
    pub storage_uuid: Option<String>,
    pub linked_endpoint: Option<LinkedEndpointData>,
    pub is_primary_endpoint: bool,
    pub is_double_chest_main: bool,
    pub slot_count: i32,
    pub upgrade_slot_count: i32,
    pub sort_by: String,
    pub inventory_empty: bool,
    pub upgrades_empty: bool,
}

impl MountedStorageState {
    pub fn new(block_id: &str, kind: StorageKind, local_pos: [i32; 3]) -> Self {
        let (slot_count, upgrade_slot_count) = match kind {
            StorageKind::LimitedBarrel => (limited_barrel_slots(block_id).unwrap_or(4), 1),
            StorageKind::Chest | StorageKind::Barrel | StorageKind::ShulkerBox => (27, 1),
        };
        Self {
            block_id: block_id.to_owned(),
            kind,
            world_pos: [local_pos[0] as f64, local_pos[1] as f64, local_pos[2] as f64],
            should_be_open: false,
            cleared_nbt: false,
            dirty: false,
            refresh_client_block_render: false,
            is_packed: false,
            main_color: -1,
            accent_color: -1,
            wood_type: if kind.is_wooden() {
                Some("oak".to_owned())
            } else {
                None
            },
            storage_uuid: None,
            linked_endpoint: None,
            is_primary_endpoint: false,
            is_double_chest_main: true,
            slot_count,
            upgrade_slot_count,
            sort_by: "name".to_owned(),
            inventory_empty: true,
            upgrades_empty: true,
        }
    }

    /// Mirrors `MountedStorageHolder.isLinkedStorageLinkCandidate`:
    /// requires a live entity, not packed, and a recognized `StorageBlockItem` block ID.
    pub fn is_linked_link_candidate(&self, entity_alive: bool) -> bool {
        entity_alive && !self.is_packed && StorageKind::from_block_id(&self.block_id).is_some()
    }

    /// Mirrors `MountedSophisticatedStorage.getExternalItemHandler`:
    /// auxiliary (non-main) double-chest halves expose `NoopStorageWrapper` so Create
    /// contraptions do not double-count shared chest slots.
    pub fn has_external_item_handler(&self) -> bool {
        !(self.kind == StorageKind::Chest && !self.is_double_chest_main)
    }

    /// Mirrors `MountedSophisticatedStorage.onContraptionDestroyed`:
    /// returns `(detached_linked_endpoint, removed_storage_uuid)` for cleanup.
    pub fn on_contraption_destroyed(&mut self) -> (Option<LinkedEndpointData>, Option<String>) {
        self.is_primary_endpoint = false;
        (self.linked_endpoint.take(), self.storage_uuid.take())
    }

    /// Mirrors `SophisticatedStorageMovementBehaviour.tick`: clears cached NBT once mounted.
    pub fn tick_movement(&mut self) {
        self.cleared_nbt = true;
    }

    /// Mirrors `SophisticatedStorageMovementBehaviour.visitNewPosition`.
    pub fn visit_new_position(&mut self, block_pos: [i32; 3]) {
        self.world_pos = [block_pos[0] as f64, block_pos[1] as f64, block_pos[2] as f64];
    }

    /// Mirrors `MountedLinkedStorageEndpointAdapter.copyCanonicalContents`.
    pub fn canonical_contents(&self) -> CanonicalContentsSummary {
        CanonicalContentsSummary {
            number_of_inventory_slots: self.slot_count,
            number_of_upgrade_slots: self.upgrade_slot_count,
            sort_by: self.sort_by.clone(),
        }
    }

    /// Mirrors `MountedLinkedStorageEndpointAdapter.bindEndpoint`.
    /// Removes `storage_uuid`, attaches `endpoint`, sets `is_primary_endpoint`,
    /// and returns any evicted `storage_uuid` so callers can clean up `MountedStorageData`.
    pub fn bind_endpoint(
        &mut self,
        endpoint: LinkedEndpointData,
        is_primary: bool,
    ) -> Option<String> {
        let evicted = self.storage_uuid.take();
        self.linked_endpoint = Some(endpoint);
        self.is_primary_endpoint = is_primary;
        self.dirty = true;
        evicted
    }

    /// Produces safe schematic NBT matching `SophisticatedStorageSafeNbtWriter`.
    pub fn safe_nbt(&self) -> SafeSchematicNbt {
        write_safe_nbt(
            self.kind,
            self.main_color,
            self.accent_color,
            self.wood_type.as_deref(),
        )
    }
}

/// Deterministic registry of mounted storages on the server.
#[derive(Default, Debug)]
pub struct MountedStorageRegistry {
    entries: BTreeMap<MountedKey, MountedStorageState>,
}

impl MountedStorageRegistry {
    pub fn mount(&mut self, key: MountedKey, block_id: &str) -> Result<StorageKind, &'static str> {
        self.mount_with_options(key, block_id, false, None)
    }

    /// Mount with explicit auxiliary double-chest flag and optional `storage_uuid`.
    /// Per `MountedSophisticatedStorage.from`, auxiliary halves do not allocate a `storage_uuid`.
    pub fn mount_with_options(
        &mut self,
        key: MountedKey,
        block_id: &str,
        is_auxiliary_half: bool,
        storage_uuid: Option<String>,
    ) -> Result<StorageKind, &'static str> {
        let Some(kind) = StorageKind::from_block_id(block_id) else {
            return Err("block is not a recognized sophisticatedstorage block");
        };
        let mut entry = MountedStorageState::new(block_id, kind, key.local_pos);
        if kind == StorageKind::Chest && is_auxiliary_half {
            entry.is_double_chest_main = false;
            entry.storage_uuid = None;
        } else {
            entry.storage_uuid = storage_uuid;
        }
        self.entries.insert(key, entry);
        Ok(kind)
    }

    pub fn unmount(&mut self, key: MountedKey) -> Option<MountedStorageState> {
        self.entries.remove(&key)
    }

    pub fn get(&self, key: MountedKey) -> Option<&MountedStorageState> {
        self.entries.get(&key)
    }

    pub fn get_mut(&mut self, key: MountedKey) -> Option<&mut MountedStorageState> {
        self.entries.get_mut(&key)
    }

    pub fn entries(&self) -> impl Iterator<Item = (&MountedKey, &MountedStorageState)> {
        self.entries.iter()
    }

    pub fn set_openness(&mut self, key: MountedKey, open: bool) -> bool {
        let Some(entry) = self.entries.get_mut(&key) else {
            return false;
        };
        entry.should_be_open = open;
        entry.dirty = true;
        true
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

// ---------------------------------------------------------------------------
// Custom payload wire codecs (exact big-endian framing, zero dependencies)
// ---------------------------------------------------------------------------

/// `OpenMountedStorageInventoryPayload` (C2S): 16 bytes exact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenMountedStoragePayload {
    pub contraption_entity_id: i32,
    pub local_pos: [i32; 3],
}

impl OpenMountedStoragePayload {
    pub const WIRE_LEN: usize = 16;

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(Self::WIRE_LEN);
        out.extend_from_slice(&self.contraption_entity_id.to_be_bytes());
        for c in self.local_pos {
            out.extend_from_slice(&c.to_be_bytes());
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() != Self::WIRE_LEN {
            return Err("expected exactly 16 bytes for open_mounted_storage_inventory");
        }
        let contraption_entity_id = i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let x = i32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        let y = i32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        let z = i32::from_be_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        Ok(Self {
            contraption_entity_id,
            local_pos: [x, y, z],
        })
    }
}

/// `MountedStorageOpennessPayload` (S2C): 17 bytes exact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StorageOpennessPayload {
    pub contraption_entity_id: i32,
    pub local_pos: [i32; 3],
    pub should_be_open: bool,
}

impl StorageOpennessPayload {
    pub const WIRE_LEN: usize = 17;

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(Self::WIRE_LEN);
        out.extend_from_slice(&self.contraption_entity_id.to_be_bytes());
        for c in self.local_pos {
            out.extend_from_slice(&c.to_be_bytes());
        }
        out.push(u8::from(self.should_be_open));
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() != Self::WIRE_LEN {
            return Err("expected exactly 17 bytes for storage_openness");
        }
        let flag = match bytes[16] {
            0 => false,
            1 => true,
            _ => return Err("invalid boolean byte in storage_openness"),
        };
        let contraption_entity_id = i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let x = i32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        let y = i32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        let z = i32::from_be_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        Ok(Self {
            contraption_entity_id,
            local_pos: [x, y, z],
            should_be_open: flag,
        })
    }
}
