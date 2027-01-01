//! Pure domain rules, item tables, anvil wear state machine, wheel geometry,
//! and wire codec for Crafting On A Stick.
//!
//! Zero Horizon types — unit-tested directly in `tests/logic`.

use std::f32::consts::{PI, TAU};

/// Mod identifier and namespace used in Horizon.
pub const MOD_ID: &str = "crafting_on_a_stick";

/// Network channel for requesting that the server open a stick workstation.
pub const CHANNEL_OPEN: &str = "crafting_on_a_stick:sb_open";

/// Key mapping identifier registered under this mod.
pub const KEY_OPEN_WHEEL: &str = "open_wheel";

/// Setting key: whether closing a portable crafting table saves its 3x3 grid into the item.
pub const SETTING_STORE_ITEMS: &str = "store_items";

/// Setting key: wheel layout (`"round"` or `"list"`).
pub const SETTING_WHEEL_TYPE: &str = "wheel_type";

/// Number of crafting grid slots persisted on `crafting_on_a_stick:crafting_table`.
pub const CRAFTING_GRID_SLOTS: usize = 9;

/// Vanilla anvil damage chance per use (matches NeoForge `CommonHooks.onAnvilRepair` default).
pub const ANVIL_BREAK_CHANCE: f32 = 0.12;

/// Current binary protocol version for `crafting_on_a_stick:sb_open`.
pub const PAYLOAD_VERSION: u8 = 1;

/// Maximum UTF-8 byte length accepted for an item ID inside `sb_open`.
pub const MAX_PAYLOAD_ID_LEN: usize = 128;

/// All 3 anvil stick IDs (used for `stillValid` keep list and damage transitions).
pub const ANVIL_KEEP_IDS: [&str; 3] = [
    "crafting_on_a_stick:anvil",
    "crafting_on_a_stick:chipped_anvil",
    "crafting_on_a_stick:damaged_anvil",
];

/// Workstation types opened by sticks (all 7 supported by Horizon `PlayerRef::open_station`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StationKind {
    CraftingTable,
    Loom,
    Grindstone,
    CartographyTable,
    Stonecutter,
    SmithingTable,
    Anvil,
}

/// Wear tiers for portable anvils.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AnvilTier {
    Intact,
    Chipped,
    Damaged,
}

impl AnvilTier {
    /// Returns the next more-damaged anvil item ID, or `None` if a damaged anvil breaks.
    pub const fn degraded_item_id(self) -> Option<&'static str> {
        match self {
            Self::Intact => Some("crafting_on_a_stick:chipped_anvil"),
            Self::Chipped => Some("crafting_on_a_stick:damaged_anvil"),
            Self::Damaged => None,
        }
    }

    /// Returns the item ID corresponding to this tier.
    pub const fn item_id(self) -> &'static str {
        match self {
            Self::Intact => "crafting_on_a_stick:anvil",
            Self::Chipped => "crafting_on_a_stick:chipped_anvil",
            Self::Damaged => "crafting_on_a_stick:damaged_anvil",
        }
    }
}

/// Static metadata describing one of the 9 Crafting On A Stick items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StickDef {
    /// Registry path without namespace (e.g. `"crafting_table"`).
    pub path: &'static str,
    /// Full namespaced item ID (e.g. `"crafting_on_a_stick:crafting_table"`).
    pub item_id: &'static str,
    /// Vanilla workstation block ID used in recipes.
    pub vanilla_block: &'static str,
    /// Vanilla menu type ID passed to `PlayerRef::open_station`.
    pub menu_id: &'static str,
    /// Short English label for clean-room UI and command feedback.
    pub label: &'static str,
    /// Workstation category.
    pub station: StationKind,
    /// Whether closing this station saves its input slots onto the item (`minecraft:container`).
    /// Upstream only overrides `removed()` for Crafting Table.
    pub stores_items: bool,
    /// Item IDs that keep the menu open (`stillValid`).
    pub keep_ids: &'static [&'static str],
    /// Representative item ID shown in the quick-open wheel (all anvils collapse to `anvil`).
    pub wheel_rep: &'static str,
    /// Anvil damage tier, if this item is an anvil on a stick.
    pub anvil_tier: Option<AnvilTier>,
}

/// All 9 items added by Crafting On A Stick 1.21.0.6.
pub const STICKS: [StickDef; 9] = [
    StickDef {
        path: "crafting_table",
        item_id: "crafting_on_a_stick:crafting_table",
        vanilla_block: "minecraft:crafting_table",
        menu_id: "minecraft:crafting",
        label: "Crafting Table on a Stick",
        station: StationKind::CraftingTable,
        stores_items: true,
        keep_ids: &["crafting_on_a_stick:crafting_table"],
        wheel_rep: "crafting_on_a_stick:crafting_table",
        anvil_tier: None,
    },
    StickDef {
        path: "loom",
        item_id: "crafting_on_a_stick:loom",
        vanilla_block: "minecraft:loom",
        menu_id: "minecraft:loom",
        label: "Loom on a Stick",
        station: StationKind::Loom,
        stores_items: false,
        keep_ids: &["crafting_on_a_stick:loom"],
        wheel_rep: "crafting_on_a_stick:loom",
        anvil_tier: None,
    },
    StickDef {
        path: "grindstone",
        item_id: "crafting_on_a_stick:grindstone",
        vanilla_block: "minecraft:grindstone",
        menu_id: "minecraft:grindstone",
        label: "Grindstone on a Stick",
        station: StationKind::Grindstone,
        stores_items: false,
        keep_ids: &["crafting_on_a_stick:grindstone"],
        wheel_rep: "crafting_on_a_stick:grindstone",
        anvil_tier: None,
    },
    StickDef {
        path: "cartography_table",
        item_id: "crafting_on_a_stick:cartography_table",
        vanilla_block: "minecraft:cartography_table",
        menu_id: "minecraft:cartography_table",
        label: "Cartography Table on a Stick",
        station: StationKind::CartographyTable,
        stores_items: false,
        keep_ids: &["crafting_on_a_stick:cartography_table"],
        wheel_rep: "crafting_on_a_stick:cartography_table",
        anvil_tier: None,
    },
    StickDef {
        path: "stonecutter",
        item_id: "crafting_on_a_stick:stonecutter",
        vanilla_block: "minecraft:stonecutter",
        menu_id: "minecraft:stonecutter",
        label: "Stonecutter on a Stick",
        station: StationKind::Stonecutter,
        stores_items: false,
        keep_ids: &["crafting_on_a_stick:stonecutter"],
        wheel_rep: "crafting_on_a_stick:stonecutter",
        anvil_tier: None,
    },
    StickDef {
        path: "smithing_table",
        item_id: "crafting_on_a_stick:smithing_table",
        vanilla_block: "minecraft:smithing_table",
        menu_id: "minecraft:smithing",
        label: "Smithing Table on a Stick",
        station: StationKind::SmithingTable,
        stores_items: false,
        keep_ids: &["crafting_on_a_stick:smithing_table"],
        wheel_rep: "crafting_on_a_stick:smithing_table",
        anvil_tier: None,
    },
    StickDef {
        path: "anvil",
        item_id: "crafting_on_a_stick:anvil",
        vanilla_block: "minecraft:anvil",
        menu_id: "minecraft:anvil",
        label: "Anvil on a Stick",
        station: StationKind::Anvil,
        stores_items: false,
        keep_ids: &ANVIL_KEEP_IDS,
        wheel_rep: "crafting_on_a_stick:anvil",
        anvil_tier: Some(AnvilTier::Intact),
    },
    StickDef {
        path: "chipped_anvil",
        item_id: "crafting_on_a_stick:chipped_anvil",
        vanilla_block: "minecraft:chipped_anvil",
        menu_id: "minecraft:anvil",
        label: "Chipped Anvil on a Stick",
        station: StationKind::Anvil,
        stores_items: false,
        keep_ids: &ANVIL_KEEP_IDS,
        wheel_rep: "crafting_on_a_stick:anvil",
        anvil_tier: Some(AnvilTier::Chipped),
    },
    StickDef {
        path: "damaged_anvil",
        item_id: "crafting_on_a_stick:damaged_anvil",
        vanilla_block: "minecraft:damaged_anvil",
        menu_id: "minecraft:anvil",
        label: "Damaged Anvil on a Stick",
        station: StationKind::Anvil,
        stores_items: false,
        keep_ids: &ANVIL_KEEP_IDS,
        wheel_rep: "crafting_on_a_stick:anvil",
        anvil_tier: Some(AnvilTier::Damaged),
    },
];

/// Validate a Horizon namespace or identifier string.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// Look up a stick definition by its full item ID (`crafting_on_a_stick:<path>`).
pub fn lookup_stick(item_id: &str) -> Option<&'static StickDef> {
    STICKS.iter().find(|s| s.item_id == item_id)
}

/// Resolve a stick definition from either a full item ID (`crafting_on_a_stick:loom`)
/// or a bare path (`loom`) or vanilla block ID (`minecraft:loom`).
pub fn resolve_station_arg(arg: &str) -> Option<&'static StickDef> {
    STICKS
        .iter()
        .find(|s| s.item_id == arg || s.path == arg || s.vanilla_block == arg)
}

/// Whether `item_id` is safe to persist inside a portable crafting table's `minecraft:container`.
///
/// Upstream checks `Item.canFitInsideContainerItems()` (disallowing nested shulker boxes and
/// bundles). Because Horizon 0342a42 does not expose that query on `ServerHost`, we guard
/// against known nested-container items and our own crafting table stick explicitly.
pub fn should_store_item_id(item_id: &str) -> bool {
    if item_id.is_empty() || item_id == "crafting_on_a_stick:crafting_table" {
        return false;
    }
    if item_id == "minecraft:shulker_box"
        || item_id.ends_with("_shulker_box")
        || item_id == "minecraft:bundle"
        || item_id.ends_with("_bundle")
    {
        return false;
    }
    true
}

/// Result of evaluating anvil wear after an anvil craft completes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnvilDamageOutcome {
    /// Player is in creative mode or the wear roll did not trigger.
    NoDamage,
    /// Roll triggered, but no anvil stick was found in the inventory.
    NoAnvilFound,
    /// An anvil stick at `slot` was degraded to `new_item_id`.
    Degraded {
        slot: usize,
        new_item_id: &'static str,
    },
    /// A damaged anvil stick at `slot` broke and must be removed.
    Broken { slot: usize },
}

impl AnvilDamageOutcome {
    /// Vanilla sound ID matching upstream level events (1029 destroy, 1030 use).
    pub const fn sound_id(self) -> &'static str {
        match self {
            Self::Broken { .. } => "minecraft:block.anvil.destroy",
            Self::NoDamage | Self::NoAnvilFound | Self::Degraded { .. } => {
                "minecraft:block.anvil.use"
            }
        }
    }
}

/// Compute which anvil stick (if any) takes wear after using a portable anvil.
///
/// Matches upstream `ModItems.damageAnvil` priority order exactly:
/// 1. `damaged_anvil` -> destroyed
/// 2. `chipped_anvil` -> `damaged_anvil`
/// 3. `anvil` -> `chipped_anvil`
///
/// `roll` must be in `[0.0, 1.0)`.
pub fn anvil_damage_plan(
    inventory_ids: &[&str],
    creative: bool,
    roll: f32,
) -> AnvilDamageOutcome {
    if creative || !(0.0..1.0).contains(&roll) || roll >= ANVIL_BREAK_CHANCE {
        return AnvilDamageOutcome::NoDamage;
    }
    for tier in [AnvilTier::Damaged, AnvilTier::Chipped, AnvilTier::Intact] {
        if let Some(slot) = inventory_ids.iter().position(|id| *id == tier.item_id()) {
            return match tier.degraded_item_id() {
                Some(new_item_id) => AnvilDamageOutcome::Degraded { slot, new_item_id },
                None => AnvilDamageOutcome::Broken { slot },
            };
        }
    }
    AnvilDamageOutcome::NoAnvilFound
}

/// Pick the first inventory slot matching a requested wheel representative item ID.
///
/// Matches upstream `SBOpen` behavior: scans inventory order and compares each stick's
/// `wheel_rep`, so requesting `"crafting_on_a_stick:anvil"` matches the first anvil tier
/// carried (`anvil`, `chipped_anvil`, or `damaged_anvil`).
pub fn find_matching_inventory_slot(inventory_ids: &[&str], requested_rep: &str) -> Option<(usize, &'static StickDef)> {
    let requested = lookup_stick(requested_rep)?;
    let target_rep = requested.wheel_rep;
    for (idx, id) in inventory_ids.iter().enumerate() {
        if let Some(def) = lookup_stick(id)
            && def.wheel_rep == target_rep
        {
            return Some((idx, def));
        }
    }
    None
}

/// Deduplicate stick items in a player's inventory into wheel entries, preserving first-seen
/// order and collapsing all anvil tiers into `crafting_on_a_stick:anvil`.
pub fn dedup_wheel_entries(inventory_ids: &[&str]) -> Vec<&'static StickDef> {
    let mut out: Vec<&'static StickDef> = Vec::new();
    for id in inventory_ids {
        let Some(def) = lookup_stick(id) else {
            continue;
        };
        let Some(rep) = lookup_stick(def.wheel_rep) else {
            continue;
        };
        if !out.iter().any(|existing| existing.item_id == rep.item_id) {
            out.push(rep);
        }
    }
    out
}

/// Wheel layout mode configured by the player (`COASConfig.Client.WHEEL_TYPE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WheelType {
    #[default]
    Round,
    List,
}

impl WheelType {
    /// Setting option labels in order (index 0 = Round, index 1 = List).
    pub const OPTIONS: [&'static str; 2] = ["round", "list"];

    /// Parse from setting choice index.
    pub const fn from_choice_index(idx: u32) -> Self {
        match idx {
            1 => Self::List,
            _ => Self::Round,
        }
    }

    /// Parse from config string (`"round"` or `"list"`).
    pub fn from_name(name: &str) -> Self {
        if name.eq_ignore_ascii_case("list") {
            Self::List
        } else {
            Self::Round
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Round => "round",
            Self::List => "list",
        }
    }
}

/// Compute icon center positions arranged clockwise around `center` starting at the top (-90°).
pub fn round_wheel_positions(count: usize, center: [f32; 2], radius: f32) -> Vec<[f32; 2]> {
    if count == 0 {
        return Vec::new();
    }
    if count == 1 {
        return vec![center];
    }
    (0..count)
        .map(|i| {
            let angle = -PI / 2.0 + TAU * (i as f32) / (count as f32);
            [center[0] + angle.cos() * radius, center[1] + angle.sin() * radius]
        })
        .collect()
}

/// Hit-test a pointer position against a radial wheel with `count` equal wedges.
///
/// Wedge 0 is centered at the top (-90°), proceeding clockwise. Returns `None` if `count == 0`
/// or the pointer is inside `inner_r` or outside `outer_r`.
pub fn round_wheel_hit(
    count: usize,
    center: [f32; 2],
    inner_r: f32,
    outer_r: f32,
    mouse: [f32; 2],
) -> Option<usize> {
    if count == 0 || outer_r <= inner_r {
        return None;
    }
    let dx = mouse[0] - center[0];
    let dy = mouse[1] - center[1];
    let dist = (dx * dx + dy * dy).sqrt();
    if dist < inner_r || dist > outer_r {
        return None;
    }
    let sector = TAU / (count as f32);
    // Shift angle so sector 0 starts at -PI/2 - sector/2 and increases clockwise.
    let mut theta = dy.atan2(dx) + PI / 2.0 + sector / 2.0;
    theta = theta.rem_euclid(TAU);
    let idx = (theta / sector).floor() as usize;
    Some(idx.min(count - 1))
}

/// Compute row rectangles `[x, y, w, h]` for the vertical list wheel layout centered at `center`.
pub fn list_wheel_rects(
    count: usize,
    center: [f32; 2],
    row_w: f32,
    row_h: f32,
    gap: f32,
) -> Vec<[f32; 4]> {
    if count == 0 {
        return Vec::new();
    }
    let total_h = (count as f32) * row_h + ((count - 1) as f32) * gap;
    let start_x = center[0] - row_w / 2.0;
    let start_y = center[1] - total_h / 2.0;
    (0..count)
        .map(|i| [start_x, start_y + (i as f32) * (row_h + gap), row_w, row_h])
        .collect()
}

/// Hit-test a pointer position against the vertical list wheel layout.
pub fn list_wheel_hit(
    count: usize,
    center: [f32; 2],
    row_w: f32,
    row_h: f32,
    gap: f32,
    mouse: [f32; 2],
) -> Option<usize> {
    list_wheel_rects(count, center, row_w, row_h, gap)
        .into_iter()
        .position(|[x, y, w, h]| {
            mouse[0] >= x && mouse[0] <= x + w && mouse[1] >= y && mouse[1] <= y + h
        })
}

/// Encode a `crafting_on_a_stick:sb_open` payload carrying the selected representative item ID.
pub fn encode_open_payload(item_id: &str) -> Option<Vec<u8>> {
    let bytes = item_id.as_bytes();
    if bytes.is_empty() || bytes.len() > MAX_PAYLOAD_ID_LEN || !is_valid_id(item_id) {
        return None;
    }
    let mut out = Vec::with_capacity(2 + bytes.len());
    out.push(PAYLOAD_VERSION);
    out.push(bytes.len() as u8);
    out.extend_from_slice(bytes);
    Some(out)
}

/// Decode a `crafting_on_a_stick:sb_open` payload, validating version, length, and item membership.
pub fn decode_open_payload(bytes: &[u8]) -> Option<&'static StickDef> {
    if bytes.len() < 3 || bytes[0] != PAYLOAD_VERSION {
        return None;
    }
    let len = usize::from(bytes[1]);
    if len == 0 || len > MAX_PAYLOAD_ID_LEN || bytes.len() != 2 + len {
        return None;
    }
    let s = std::str::from_utf8(&bytes[2..]).ok()?;
    lookup_stick(s)
}

/// Minimal deterministic PRNG (xorshift64*) for anvil wear rolls.
#[derive(Clone, Copy, Debug)]
pub struct DeterministicRng {
    state: u64,
}

impl DeterministicRng {
    pub const fn new(seed: u64) -> Self {
        let state = if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        };
        Self { state }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Return a uniformly distributed float in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        // Use the top 24 bits for exact IEEE 754 f32 precision.
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }
}

/// Format a concise status line for `/coas status`.
pub fn format_status_summary(store_items: bool, owned_count: usize, wheel_type: WheelType) -> String {
    format!(
        "Crafting On A Stick ({MOD_ID}): {} items registered, {owned_count} unique station(s) carried, store_items={store_items}, wheel_type={}",
        STICKS.len(),
        wheel_type.as_str()
    )
}
