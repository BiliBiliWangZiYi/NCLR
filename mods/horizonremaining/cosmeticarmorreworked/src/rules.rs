//! Pure domain rules for CosmeticArmorReworked (zero Horizon types; unit-tested in `tests/logic`).
//!
//! Clean-room Rust port matching the original 1.21.1-v1-neoforge mechanics:
//! - Per-player cosmetic armor inventory (`MIN_SLOTS = 11`: 0=feet, 1=legs, 2=chest, 3=head, 4..10 reserved)
//! - Per-slot `is_skin_armor` visibility flags (hides vanilla armor rendering so skin shows)
//! - Per-player compatibility hidden flags (`modid` -> set of `identifier`)
//! - Config defaults matching `ModConfigs` verbatim
//! - Death drop splitting/offset/velocity rules matching `InventoryManager.handlePlayerDrops`
//! - `/clearcosarmor` and `/coshat` semantics + exact message formatting
//! - Deterministic text persistence format & compact binary network sync codec
//! - Client visibility cache tracking `disabled` (PVP toggle) and synced slot masks

use std::collections::{BTreeMap, BTreeSet};

/// Mod identifier used in Horizon namespaces and payload channels.
pub const MOD_ID: &str = "cosmeticarmorreworked";

/// Server -> client play payload channel for syncing skin-armor masks, cosmetic slots, and compat flags.
pub const SYNC_CHANNEL: &str = "cosmeticarmorreworked:sync";

/// Client -> server play payload channel for opening the cosmetic armor menu and toggling PVP visibility.
pub const C2S_CHANNEL: &str = "cosmeticarmorreworked:c2s";

/// Key mapping identifier registered under `cosmeticarmorreworked` in Options > Controls.
pub const KEY_OPEN_COSARMOR: &str = "open_cosarmor";

/// Widget id for the "open cosmetic armor inventory" button on survival/creative screens.
pub const WIDGET_OPEN_GUI: &str = "cosarmor:open";

/// Widget id for the "toggle cosmetic armor locally" button on the survival inventory screen.
pub const WIDGET_TOGGLE_PVP: &str = "cosarmor:toggle";

/// Chest menu row count and slot layout for `/cosarmor gui`.
pub const MENU_ROWS: u8 = 1;
pub const MENU_SLOTS: usize = 9;
pub const MENU_VIS_OFFSET: usize = 4;
pub const MENU_PVP_SLOT: usize = 8;

/// Minimum number of slots in a player's cosmetic armor inventory (matches `InventoryCosArmor.MINSIZE`).
pub const MIN_SLOTS: usize = 11;

/// Standard humanoid armor slot count (0=feet, 1=legs, 2=chest, 3=head).
pub const ARMOR_SLOTS: usize = 4;

/// Slot index constants matching NeoForge `EquipmentSlot.getIndex()`.
pub const SLOT_FEET: usize = 0;
pub const SLOT_LEGS: usize = 1;
pub const SLOT_CHEST: usize = 2;
pub const SLOT_HEAD: usize = 3;

/// Check whether a string is a valid Horizon lowercase identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// The four humanoid armor slots supported by cosmetic armor rendering and commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArmorSlot {
    Feet,
    Legs,
    Chest,
    Head,
}

impl ArmorSlot {
    /// All four armor slots in canonical index order (0..4).
    pub const ALL: [Self; ARMOR_SLOTS] = [Self::Feet, Self::Legs, Self::Chest, Self::Head];

    /// Index into `CosArmorInventory.slots` / `skin_armor` (`0..4`).
    pub const fn index(self) -> usize {
        match self {
            Self::Feet => SLOT_FEET,
            Self::Legs => SLOT_LEGS,
            Self::Chest => SLOT_CHEST,
            Self::Head => SLOT_HEAD,
        }
    }

    /// Corresponding bit in a 4-bit skin-armor mask.
    pub const fn mask_bit(self) -> u8 {
        1u8 << (self.index() as u8)
    }

    /// Corresponding vanilla `Inventory` slot index (`36=feet..=39=head`).
    pub const fn vanilla_inventory_slot(self) -> u32 {
        36 + self.index() as u32
    }

    /// Canonical lowercase name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Feet => "feet",
            Self::Legs => "legs",
            Self::Chest => "chest",
            Self::Head => "head",
        }
    }

    /// Construct from a slot index (`0..4`).
    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            SLOT_FEET => Some(Self::Feet),
            SLOT_LEGS => Some(Self::Legs),
            SLOT_CHEST => Some(Self::Chest),
            SLOT_HEAD => Some(Self::Head),
            _ => None,
        }
    }

    /// Parse a user-supplied slot name (accepts common aliases).
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "feet" | "boots" | "boot" => Some(Self::Feet),
            "legs" | "leggings" | "pants" => Some(Self::Legs),
            "chest" | "chestplate" | "body" => Some(Self::Chest),
            "head" | "helmet" | "hat" => Some(Self::Head),
            _ => None,
        }
    }
}

/// Configuration defaults matching `lain.mods.cos.impl.ModConfigs` verbatim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    // Common
    pub keep_through_death: bool,
    pub disable_recipe_book: bool,
    pub disable_cos_hat_command: bool,
    // Client
    pub gui_button_hidden: bool,
    pub gui_button_left: i32,
    pub gui_button_top: i32,
    pub toggle_button_hidden: bool,
    pub toggle_button_left: i32,
    pub toggle_button_top: i32,
    pub creative_gui_button_hidden: bool,
    pub creative_gui_button_left: i32,
    pub creative_gui_button_top: i32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            keep_through_death: false,
            disable_recipe_book: false,
            disable_cos_hat_command: false,
            gui_button_hidden: false,
            gui_button_left: 65,
            gui_button_top: 67,
            toggle_button_hidden: false,
            toggle_button_left: 59,
            toggle_button_top: 72,
            creative_gui_button_hidden: false,
            creative_gui_button_left: 95,
            creative_gui_button_top: 38,
        }
    }
}

impl Config {
    /// Encode config to a simple deterministic `key=value` text file.
    pub fn encode(&self) -> String {
        format!(
            "CosArmorKeepThroughDeath={}\n\
             CosArmorDisableRecipeBook={}\n\
             CosArmorDisableCosHatCommand={}\n\
             CosArmorGuiButton_Hidden={}\n\
             CosArmorGuiButton_Left={}\n\
             CosArmorGuiButton_Top={}\n\
             CosArmorToggleButton_Hidden={}\n\
             CosArmorToggleButton_Left={}\n\
             CosArmorToggleButton_Top={}\n\
             CosArmorCreativeGuiButton_Hidden={}\n\
             CosArmorCreativeGuiButton_Left={}\n\
             CosArmorCreativeGuiButton_Top={}\n",
            self.keep_through_death,
            self.disable_recipe_book,
            self.disable_cos_hat_command,
            self.gui_button_hidden,
            self.gui_button_left,
            self.gui_button_top,
            self.toggle_button_hidden,
            self.toggle_button_left,
            self.toggle_button_top,
            self.creative_gui_button_hidden,
            self.creative_gui_button_left,
            self.creative_gui_button_top,
        )
    }

    /// Decode config from `key=value` text; unknown or malformed lines fall back to defaults.
    pub fn decode(text: &str) -> Self {
        let mut cfg = Self::default();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim();
            match key {
                "CosArmorKeepThroughDeath" => {
                    if let Ok(b) = val.parse() {
                        cfg.keep_through_death = b;
                    }
                }
                "CosArmorDisableRecipeBook" => {
                    if let Ok(b) = val.parse() {
                        cfg.disable_recipe_book = b;
                    }
                }
                "CosArmorDisableCosHatCommand" => {
                    if let Ok(b) = val.parse() {
                        cfg.disable_cos_hat_command = b;
                    }
                }
                "CosArmorGuiButton_Hidden" => {
                    if let Ok(b) = val.parse() {
                        cfg.gui_button_hidden = b;
                    }
                }
                "CosArmorGuiButton_Left" => {
                    if let Ok(n) = val.parse() {
                        cfg.gui_button_left = n;
                    }
                }
                "CosArmorGuiButton_Top" => {
                    if let Ok(n) = val.parse() {
                        cfg.gui_button_top = n;
                    }
                }
                "CosArmorToggleButton_Hidden" => {
                    if let Ok(b) = val.parse() {
                        cfg.toggle_button_hidden = b;
                    }
                }
                "CosArmorToggleButton_Left" => {
                    if let Ok(n) = val.parse() {
                        cfg.toggle_button_left = n;
                    }
                }
                "CosArmorToggleButton_Top" => {
                    if let Ok(n) = val.parse() {
                        cfg.toggle_button_top = n;
                    }
                }
                "CosArmorCreativeGuiButton_Hidden" => {
                    if let Ok(b) = val.parse() {
                        cfg.creative_gui_button_hidden = b;
                    }
                }
                "CosArmorCreativeGuiButton_Left" => {
                    if let Ok(n) = val.parse() {
                        cfg.creative_gui_button_left = n;
                    }
                }
                "CosArmorCreativeGuiButton_Top" => {
                    if let Ok(n) = val.parse() {
                        cfg.creative_gui_button_top = n;
                    }
                }
                _ => {}
            }
        }
        cfg
    }
}

/// Lowercase hexadecimal encoder for persisting opaque NBT/component bytes.
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

/// Lowercase/uppercase hexadecimal decoder; returns `None` on odd length or invalid hex.
pub fn hex_decode(hex: &str) -> Option<Vec<u8>> {
    let bytes = hex.as_bytes();
    if bytes.len() % 2 != 0 {
        return None;
    }
    let nibble = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i < bytes.len() {
        let hi = nibble(bytes[i])?;
        let lo = nibble(bytes[i + 1])?;
        out.push((hi << 4) | lo);
        i += 2;
    }
    Some(out)
}

/// A stored item stack representation independent of Horizon types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredItem {
    /// Namespaced item identifier (e.g. `minecraft:diamond_helmet`).
    pub id: String,
    /// Stack count (`>= 1`).
    pub count: u32,
    /// Optional hex-encoded full stack NBT payload for preserving enchantments/trims/components.
    pub nbt_hex: Option<String>,
}

impl StoredItem {
    /// Construct a plain stored item without extra NBT.
    pub fn plain(id: impl Into<String>, count: u32) -> Option<Self> {
        if count == 0 {
            return None;
        }
        let id = id.into();
        if id.is_empty() {
            return None;
        }
        Some(Self { id, count, nbt_hex: None })
    }

    /// Construct a stored item with an optional hex-encoded NBT blob.
    pub fn with_nbt(id: impl Into<String>, count: u32, nbt_hex: Option<String>) -> Option<Self> {
        let mut item = Self::plain(id, count)?;
        item.nbt_hex = nbt_hex;
        Some(item)
    }

    /// Split up to `amount` items off this stack, returning the split portion.
    pub fn split(&mut self, amount: u32) -> Option<Self> {
        if amount == 0 || self.count == 0 {
            return None;
        }
        let taken = amount.min(self.count);
        self.count -= taken;
        Some(Self {
            id: self.id.clone(),
            count: taken,
            nbt_hex: self.nbt_hex.clone(),
        })
    }
}

/// Result of resolving what armor should be displayed in a slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DisplayArmor<'a> {
    /// Show the player's normal functional armor (either mod disabled or no cosmetic override).
    Real(&'a StoredItem),
    /// Hide armor completely so the player's skin renders (`isSkinArmor == true`).
    HiddenSkin,
    /// Display the cosmetic armor piece in place of the real armor piece.
    Cosmetic(&'a StoredItem),
    /// Both cosmetic and real slots are empty.
    Empty,
}

/// A deterministic xorshift64 PRNG for testable death-drop splitting and scatter math.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    /// Seed the generator; a zero seed is replaced with a fixed non-zero constant.
    pub fn new(seed: u64) -> Self {
        Self { state: if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed } }
    }

    /// Advance and return the next 64-bit unsigned value.
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Uniform float in `[0.0, 1.0)`.
    pub fn next_float(&mut self) -> f32 {
        let bits = (self.next_u64() >> 40) as u32;
        bits as f32 / ((1u32 << 24) as f32)
    }

    /// Uniform integer in `[0, bound)`.
    pub fn next_int(&mut self, bound: u32) -> u32 {
        if bound <= 1 {
            return 0;
        }
        (self.next_u64() % u64::from(bound)) as u32
    }

    /// Approximate standard normal sample using the Irwin-Hall sum of 12 uniforms.
    pub fn next_gaussian(&mut self) -> f64 {
        let mut sum = 0.0f64;
        for _ in 0..12 {
            sum += f64::from(self.next_float());
        }
        sum - 6.0
    }
}

/// A spawned world drop produced from a cosmetic armor slot on player death.
#[derive(Clone, Debug, PartialEq)]
pub struct DropSpec {
    pub item: StoredItem,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub pickup_delay: u32,
}

/// Per-player cosmetic armor inventory (`CAStacksBase` + `InventoryCosArmor`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CosArmorInventory {
    slots: Vec<Option<StoredItem>>,
    skin_armor: Vec<bool>,
    hidden: BTreeMap<String, BTreeSet<String>>,
    dirty: bool,
}

impl Default for CosArmorInventory {
    fn default() -> Self {
        Self::new()
    }
}

impl CosArmorInventory {
    /// Create an empty cosmetic armor inventory with `MIN_SLOTS` (11) slots.
    pub fn new() -> Self {
        Self {
            slots: vec![None; MIN_SLOTS],
            skin_armor: vec![false; MIN_SLOTS],
            hidden: BTreeMap::new(),
            dirty: false,
        }
    }

    /// Number of slots (always `>= MIN_SLOTS`).
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Whether every slot is empty.
    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    /// Whether the inventory has unsaved mutations.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Clear the dirty flag after flushing to disk.
    pub fn mark_clean(&mut self) {
        self.dirty = false;
    }

    /// Resize the inventory, enforcing `MIN_SLOTS` (matches `InventoryCosArmor.setSize`).
    pub fn set_size(&mut self, size: usize) {
        let clamped = size.max(MIN_SLOTS);
        self.slots.resize(clamped, None);
        self.skin_armor.resize(clamped, false);
        self.dirty = true;
    }

    /// Read the stack in `slot`.
    pub fn get_slot(&self, slot: usize) -> Option<&StoredItem> {
        self.slots.get(slot).and_then(Option::as_ref)
    }

    /// Replace the stack in `slot`, returning the previous value.
    pub fn set_slot(&mut self, slot: usize, item: Option<StoredItem>) -> Option<StoredItem> {
        if slot >= self.slots.len() {
            return None;
        }
        let normalized = item.filter(|s| s.count > 0 && !s.id.is_empty());
        let old = std::mem::replace(&mut self.slots[slot], normalized);
        if old != self.slots[slot] {
            self.dirty = true;
        }
        old
    }

    /// Whether `slot` hides armor rendering so the player's skin shows.
    pub fn is_skin_armor(&self, slot: usize) -> bool {
        self.skin_armor.get(slot).copied().unwrap_or(false)
    }

    /// Set whether `slot` hides armor rendering (`isSkinArmor`). Returns `true` if changed.
    pub fn set_skin_armor(&mut self, slot: usize, value: bool) -> bool {
        let Some(flag) = self.skin_armor.get_mut(slot) else {
            return false;
        };
        if *flag == value {
            return false;
        }
        *flag = value;
        self.dirty = true;
        true
    }

    /// 4-bit mask of `is_skin_armor` for slots `0..4` (bit `i` = slot `i`).
    pub fn skin_armor_mask(&self) -> u8 {
        let mut mask = 0u8;
        for slot in ArmorSlot::ALL {
            if self.is_skin_armor(slot.index()) {
                mask |= slot.mask_bit();
            }
        }
        mask
    }

    /// Apply a 4-bit `is_skin_armor` mask to slots `0..4`.
    pub fn set_skin_armor_mask(&mut self, mask: u8) -> bool {
        let mut changed = false;
        for slot in ArmorSlot::ALL {
            changed |= self.set_skin_armor(slot.index(), (mask & slot.mask_bit()) != 0);
        }
        changed
    }

    /// Query a compatibility hidden flag (`modid`, `identifier`).
    pub fn is_hidden(&self, modid: &str, identifier: &str) -> bool {
        self.hidden.get(modid).is_some_and(|set| set.contains(identifier))
    }

    /// Set or clear a compatibility hidden flag (`CAStacksBase.setHidden`).
    /// Returns `true` only when the flag actually changed.
    pub fn set_hidden(&mut self, modid: &str, identifier: &str, hidden: bool) -> bool {
        if modid.is_empty() || identifier.is_empty() {
            return false;
        }
        let changed = if hidden {
            self.hidden.entry(modid.to_owned()).or_default().insert(identifier.to_owned())
        } else if let Some(set) = self.hidden.get_mut(modid) {
            let removed = set.remove(identifier);
            if set.is_empty() {
                self.hidden.remove(modid);
            }
            removed
        } else {
            false
        };
        if changed {
            self.dirty = true;
        }
        changed
    }

    /// Iterate over all active compatibility hidden flags in deterministic order.
    pub fn for_each_hidden(&self, mut f: impl FnMut(&str, &str)) {
        for (modid, ids) in &self.hidden {
            for id in ids {
                f(modid, id);
            }
        }
    }

        /// Remove every item from every slot and return the total item count removed (`/clearcosarmor`).
    pub fn clear_all(&mut self) -> u32 {
        self.drain_all_for_clear().1
    }

    /// Same as [`Self::clear_all`], also returning the drained `(slot_index, old_item)` pairs
    /// so the host can emit `mod_slot_changed` events and broadcast clears to clients.
    pub fn drain_all_for_clear(&mut self) -> (Vec<(usize, StoredItem)>, u32) {
        let mut cleared = Vec::new();
        let mut removed = 0u32;
        for (idx, slot) in self.slots.iter_mut().enumerate() {
            if let Some(item) = slot.take() {
                removed = removed.saturating_add(item.count);
                cleared.push((idx, item));
            }
        }
        if removed > 0 {
            self.dirty = true;
        }
        (cleared, removed)
    }

    /// Swap the player's main-hand item with cosmetic head slot `3` (`/coshat`).
    /// Returns the new main-hand item that should be placed back into the player's hand.
    pub fn swap_head_with(&mut self, main_hand: Option<StoredItem>) -> Option<StoredItem> {
        self.set_slot(SLOT_HEAD, main_hand)
    }

    /// Resolve which armor should render for `slot`, matching `PlayerRenderHandler` precedence:
    /// 1. If client PVP toggle `disabled` is true -> real armor (or empty).
    /// 2. Else if `is_skin_armor[slot]` is true -> `HiddenSkin` (no armor rendered).
    /// 3. Else if cosmetic slot is non-empty -> `Cosmetic(stack)`.
    /// 4. Else -> real armor (or empty).
    pub fn resolve_display<'a>(
        &'a self,
        slot: usize,
        real_armor: Option<&'a StoredItem>,
        client_disabled: bool,
    ) -> DisplayArmor<'a> {
        if client_disabled {
            return real_armor.map_or(DisplayArmor::Empty, DisplayArmor::Real);
        }
        if self.is_skin_armor(slot) {
            return DisplayArmor::HiddenSkin;
        }
        if let Some(cos) = self.get_slot(slot) {
            return DisplayArmor::Cosmetic(cos);
        }
        real_armor.map_or(DisplayArmor::Empty, DisplayArmor::Real)
    }

    /// Whether cosmetic armor should drop on player death (`InventoryManager.handlePlayerDrops`).
    pub fn should_drop_on_death(keep_inventory_gamerule: bool, config: &Config) -> bool {
        !keep_inventory_gamerule && !config.keep_through_death
    }

    /// Drain all non-empty cosmetic armor stacks into `DropSpec` entries using the original
    /// split size (`10..=30`), offset (`x/z: 0.125..=0.875`, `y: 0.0..=0.75`), and Gaussian
    /// velocity `(g*0.05, g*0.05+0.2, g*0.05)`.
    pub fn take_death_drops(&mut self, origin: [f64; 3], rng: &mut Rng) -> Vec<DropSpec> {
        self.drain_all_for_death(origin, rng).1
    }

    /// Same as [`Self::take_death_drops`], also returning the drained `(slot_index, old_item)`
    /// pairs so the host can emit accurate `mod_slot_changed` events and clear client caches.
    pub fn drain_all_for_death(
        &mut self,
        origin: [f64; 3],
        rng: &mut Rng,
    ) -> (Vec<(usize, StoredItem)>, Vec<DropSpec>) {
        let mut cleared = Vec::new();
        let mut drops = Vec::new();
        for (idx, slot) in self.slots.iter_mut().enumerate() {
            let Some(mut remaining) = slot.take() else {
                continue;
            };
            cleared.push((idx, remaining.clone()));
            let ox = f64::from(rng.next_float() * 0.75 + 0.125);
            let oy = f64::from(rng.next_float() * 0.75);
            let oz = f64::from(rng.next_float() * 0.75 + 0.125);
            let position = [origin[0] + ox, origin[1] + oy, origin[2] + oz];
            while let Some(chunk) = remaining.split(rng.next_int(21) + 10) {
                let velocity = [
                    rng.next_gaussian() * 0.050_000_000_745_058_06,
                    rng.next_gaussian() * 0.050_000_000_745_058_06 + 0.200_000_002_980_232_24,
                    rng.next_gaussian() * 0.050_000_000_745_058_06,
                ];
                drops.push(DropSpec {
                    item: chunk,
                    position,
                    velocity,
                    pickup_delay: 10,
                });
            }
            self.dirty = true;
        }
        (cleared, drops)
    }

    /// Encode this inventory into a deterministic, line-oriented text format.
    pub fn encode(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("size={}\n", self.slots.len()));
        for (idx, skin) in self.skin_armor.iter().enumerate() {
            if *skin {
                out.push_str(&format!("skin={idx}\n"));
            }
        }
        for (idx, slot) in self.slots.iter().enumerate() {
            if let Some(item) = slot {
                let nbt = item.nbt_hex.as_deref().unwrap_or("");
                out.push_str(&format!("item={idx}|{}|{}|{nbt}\n", item.id, item.count));
            }
        }
        self.for_each_hidden(|modid, id| {
            out.push_str(&format!("hidden={modid}|{id}\n"));
        });
        out
    }

    /// Decode an inventory from the text format written by [`Self::encode`].
    /// Malformed lines are skipped safely instead of panicking.
    pub fn decode(text: &str) -> Self {
        let mut inv = Self::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(v) = line.strip_prefix("size=") {
                if let Ok(n) = v.parse::<usize>() {
                    // Cap defensively against corrupt files while still honoring >= MIN_SLOTS.
                    inv.set_size(n.min(256));
                }
            } else if let Some(v) = line.strip_prefix("skin=") {
                if let Ok(idx) = v.parse::<usize>() {
                    inv.set_skin_armor(idx, true);
                }
            } else if let Some(v) = line.strip_prefix("item=") {
                let mut parts = v.splitn(4, '|');
                let (Some(idx_s), Some(id), Some(count_s)) = (parts.next(), parts.next(), parts.next()) else {
                    continue;
                };
                let nbt = parts.next().filter(|s| !s.is_empty()).map(str::to_owned);
                if let (Ok(idx), Ok(count)) = (idx_s.parse::<usize>(), count_s.parse::<u32>()) {
                    if let Some(item) = StoredItem::with_nbt(id, count, nbt) {
                        inv.set_slot(idx, Some(item));
                    }
                }
            } else if let Some(v) = line.strip_prefix("hidden=") {
                if let Some((modid, id)) = v.split_once('|') {
                    inv.set_hidden(modid, id, true);
                }
            }
        }
        inv.mark_clean();
        inv
    }
}

/// Format message matching `cos.command.clearcosarmor.success.single`.
pub fn format_clear_single(count: u32, player_name: &str) -> String {
    format!("Removed {count} items in cosmetic armor inventory from player {player_name}")
}

/// Format message matching `cos.command.clearcosarmor.success.multiple`.
pub fn format_clear_multiple(count: u32, player_count: usize) -> String {
    format!("Removed {count} items in cosmetic armor inventory from {player_count} players")
}

/// Pure-Rust check matching `ContainerCosArmor$3.mayPlace` (`stack.canEquip(slot, player)`).
pub fn can_equip_in_slot(equippable_slot: Option<&str>, slot: ArmorSlot) -> bool {
    matches!(equippable_slot, Some(eq) if eq == slot.name())
}

/// Enforce `ContainerCosArmor$3.getMaxStackSize() == 1` when equipping into a cosmetic armor slot.
///
/// - A single item (`count == 1`) swaps cleanly with any existing cosmetic item.
/// - A stack (`count > 1`) splits 1 off into an empty cosmetic slot, leaving the remainder in hand.
/// - A stack (`count > 1`) is rejected if the target cosmetic slot is already occupied.
pub fn plan_single_equip(
    mut hand: StoredItem,
    existing_cos: Option<StoredItem>,
) -> Result<(StoredItem, Option<StoredItem>), &'static str> {
    if hand.count == 0 {
        return Err("Cannot equip an empty item stack.");
    }
    if hand.count == 1 {
        return Ok((hand, existing_cos));
    }
    if existing_cos.is_some() {
        return Err("Hold a single item to swap with an occupied cosmetic slot.");
    }
    let one = hand.split(1).ok_or("Cannot equip an empty item stack.")?;
    Ok((one, (hand.count > 0).then_some(hand)))
}

/// Canonical upstream `assets/cosmeticarmorreworked/lang/en_us.json` translation keys.
pub const UPSTREAM_LANG_KEYS: [&str; 5] = [
    "cos.key.opencosarmorinventory",
    "cos.gui.buttoncos",
    "cos.gui.buttonnormal",
    "cos.command.clearcosarmor.success.single",
    "cos.command.clearcosarmor.success.multiple",
];

/// Network payload messages exchanged on `cosmeticarmorreworked:sync`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncMessage {
    /// Server -> client: update a player's 4-bit skin-armor hiding mask.
    SlotMask {
        player_uuid: u128,
        entity_id: u32,
        mask: u8,
    },
    /// Server -> client: update a player's compatibility hidden flag.
    HiddenFlag {
        player_uuid: u128,
        modid: String,
        identifier: String,
        hidden: bool,
    },
    /// Server -> client: toggle the client-side PVP disable flag (`PlayerRenderHandler.Disabled`).
    SetClientDisabled { disabled: bool },
    /// Server -> client: sync one cosmetic armor slot item (`0..4`, or `None` to clear).
    CosSlot {
        player_uuid: u128,
        entity_id: u32,
        slot: u8,
        item: Option<StoredItem>,
    },
    /// Server -> client: flip the client's local PVP disable flag (used by menu slot 8).
    ToggleClientDisabled,
}

const MSG_SLOT_MASK: u8 = 1;
const MSG_HIDDEN_FLAG: u8 = 2;
const MSG_SET_DISABLED: u8 = 3;
const MSG_COS_SLOT: u8 = 4;
const MSG_TOGGLE_DISABLED: u8 = 5;

impl SyncMessage {
    /// Encode to compact binary bytes (no external serializer dependency).
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            Self::SlotMask { player_uuid, entity_id, mask } => {
                out.push(MSG_SLOT_MASK);
                out.extend_from_slice(&player_uuid.to_le_bytes());
                out.extend_from_slice(&entity_id.to_le_bytes());
                out.push(*mask);
            }
            Self::HiddenFlag { player_uuid, modid, identifier, hidden } => {
                out.push(MSG_HIDDEN_FLAG);
                out.extend_from_slice(&player_uuid.to_le_bytes());
                write_str(&mut out, modid);
                write_str(&mut out, identifier);
                out.push(u8::from(*hidden));
            }
            Self::SetClientDisabled { disabled } => {
                out.push(MSG_SET_DISABLED);
                out.push(u8::from(*disabled));
            }
            Self::CosSlot { player_uuid, entity_id, slot, item } => {
                out.push(MSG_COS_SLOT);
                out.extend_from_slice(&player_uuid.to_le_bytes());
                out.extend_from_slice(&entity_id.to_le_bytes());
                out.push(*slot);
                match item {
                    None => out.push(0),
                    Some(it) => {
                        out.push(1);
                        write_str(&mut out, &it.id);
                        out.extend_from_slice(&it.count.to_le_bytes());
                        match &it.nbt_hex {
                            None => out.push(0),
                            Some(hex) => {
                                out.push(1);
                                write_str(&mut out, hex);
                            }
                        }
                    }
                }
            }
            Self::ToggleClientDisabled => {
                out.push(MSG_TOGGLE_DISABLED);
            }
        }
        out
    }

    /// Decode from binary bytes produced by [`Self::encode`].
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let (&tag, mut rest) = bytes.split_first()?;
        match tag {
            MSG_SLOT_MASK => {
                let uuid = read_u128(&mut rest)?;
                let entity_id = read_u32(&mut rest)?;
                let (&mask, tail) = rest.split_first()?;
                if !tail.is_empty() {
                    return None;
                }
                Some(Self::SlotMask { player_uuid: uuid, entity_id, mask })
            }
            MSG_HIDDEN_FLAG => {
                let uuid = read_u128(&mut rest)?;
                let modid = read_str(&mut rest)?;
                let identifier = read_str(&mut rest)?;
                let (&hidden_b, tail) = rest.split_first()?;
                if !tail.is_empty() || hidden_b > 1 {
                    return None;
                }
                Some(Self::HiddenFlag {
                    player_uuid: uuid,
                    modid,
                    identifier,
                    hidden: hidden_b != 0,
                })
            }
            MSG_SET_DISABLED => {
                let (&disabled_b, tail) = rest.split_first()?;
                if !tail.is_empty() || disabled_b > 1 {
                    return None;
                }
                Some(Self::SetClientDisabled { disabled: disabled_b != 0 })
            }
            MSG_COS_SLOT => {
                let uuid = read_u128(&mut rest)?;
                let entity_id = read_u32(&mut rest)?;
                let (&slot, tail) = rest.split_first()?;
                if usize::from(slot) >= ARMOR_SLOTS {
                    return None;
                }
                rest = tail;
                let (&present, tail) = rest.split_first()?;
                rest = tail;
                let item = match present {
                    0 => None,
                    1 => {
                        let id = read_str(&mut rest)?;
                        let count = read_u32(&mut rest)?;
                        let (&has_nbt, tail) = rest.split_first()?;
                        rest = tail;
                        let nbt_hex = match has_nbt {
                            0 => None,
                            1 => Some(read_str(&mut rest)?),
                            _ => return None,
                        };
                        Some(StoredItem::with_nbt(id, count, nbt_hex)?)
                    }
                    _ => return None,
                };
                if !rest.is_empty() {
                    return None;
                }
                Some(Self::CosSlot {
                    player_uuid: uuid,
                    entity_id,
                    slot,
                    item,
                })
            }
            MSG_TOGGLE_DISABLED => {
                if !rest.is_empty() {
                    return None;
                }
                Some(Self::ToggleClientDisabled)
            }
            _ => None,
        }
    }
}

/// Client -> server messages exchanged on `cosmeticarmorreworked:c2s`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientRequest {
    /// Request the server to open the cosmetic armor menu (`PayloadOpenCosArmorInventory`).
    OpenMenu,
    /// Inform the server that the player toggled their local PVP visibility flag (so menu slot 8 matches).
    ToggleDisabled,
    /// Inform the server of the player's explicit local PVP visibility flag (prevents hint desync).
    SetDisabled(bool),
}

const C2S_OPEN_MENU: u8 = 1;
const C2S_TOGGLE_DISABLED: u8 = 2;
const C2S_SET_DISABLED: u8 = 3;

impl ClientRequest {
    /// Encode to compact binary bytes.
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::OpenMenu => vec![C2S_OPEN_MENU],
            Self::ToggleDisabled => vec![C2S_TOGGLE_DISABLED],
            Self::SetDisabled(disabled) => vec![C2S_SET_DISABLED, u8::from(*disabled)],
        }
    }

    /// Decode from binary bytes produced by [`Self::encode`].
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        match bytes {
            [C2S_OPEN_MENU] => Some(Self::OpenMenu),
            [C2S_TOGGLE_DISABLED] => Some(Self::ToggleDisabled),
            [C2S_SET_DISABLED, b @ (0 | 1)] => Some(Self::SetDisabled(*b != 0)),
            _ => None,
        }
    }
}

/// Classification of a click inside the 9-slot cosmetic armor chest menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    /// Swap cosmetic armor slot `0..4` with the player's currently selected hotbar slot.
    SwapSlot(usize),
    /// Unequip cosmetic armor slot `0..4` into the first empty player inventory slot.
    QuickUnequip(usize),
    /// Toggle `is_skin_armor` for slot `0..4`.
    ToggleVisibility(usize),
    /// Toggle the clicking player's local PVP disable flag.
    TogglePvpDisabled,
    /// Click does nothing (outside menu slots or unsupported click mode).
    Ignore,
}

/// Route a `menu_clicked(slot, button, mode)` event for the 9-slot cosmetic armor menu.
pub fn classify_menu_click(slot: i32, button: i32, mode: i32) -> MenuAction {
    if !(0..MENU_SLOTS as i32).contains(&slot) {
        return MenuAction::Ignore;
    }
    let idx = slot as usize;
    if idx < ARMOR_SLOTS {
        match (mode, button) {
            (0, 0) => MenuAction::SwapSlot(idx),
            (0, 1) => MenuAction::ToggleVisibility(idx),
            (1, _) => MenuAction::QuickUnequip(idx),
            _ => MenuAction::Ignore,
        }
    } else if idx < MENU_VIS_OFFSET + ARMOR_SLOTS {
        MenuAction::ToggleVisibility(idx - MENU_VIS_OFFSET)
    } else if idx == MENU_PVP_SLOT {
        MenuAction::TogglePvpDisabled
    } else {
        MenuAction::Ignore
    }
}

/// A pure-Rust specification for a button overlay added to survival/creative screens.
#[derive(Clone, Debug, PartialEq)]
pub struct ButtonSpec {
    pub id: &'static str,
    pub label: &'static str,
    /// `[x, y, width, height]` in GUI pixels.
    pub rect: [f32; 4],
}

/// Compute inventory/creative overlay buttons using exact `ModConfigs` offsets.
pub fn screen_button_rects(
    screen_id: &str,
    has_menu: bool,
    panel_rect: [f32; 4],
    cfg: &Config,
    client_disabled: bool,
) -> Vec<ButtonSpec> {
    let mut out = Vec::new();
    match screen_id {
        "inventory" if !has_menu => {
            if !cfg.gui_button_hidden {
                out.push(ButtonSpec {
                    id: WIDGET_OPEN_GUI,
                    label: "C",
                    rect: [
                        panel_rect[0] + cfg.gui_button_left as f32,
                        panel_rect[1] + cfg.gui_button_top as f32,
                        10.0,
                        10.0,
                    ],
                });
            }
            if !cfg.toggle_button_hidden {
                out.push(ButtonSpec {
                    id: WIDGET_TOGGLE_PVP,
                    label: if client_disabled { "X" } else { "V" },
                    // Matches upstream `GuiHandler.handleGuiInitPost` (`new GuiCosArmorToggleButton(..., 5, 5, ...)`).
                    rect: [
                        panel_rect[0] + cfg.toggle_button_left as f32,
                        panel_rect[1] + cfg.toggle_button_top as f32,
                        5.0,
                        5.0,
                    ],
                });
            }
        }
        "creative" => {
            if !cfg.creative_gui_button_hidden {
                out.push(ButtonSpec {
                    id: WIDGET_OPEN_GUI,
                    label: "C",
                    rect: [
                        panel_rect[0] + cfg.creative_gui_button_left as f32,
                        panel_rect[1] + cfg.creative_gui_button_top as f32,
                        10.0,
                        10.0,
                    ],
                });
            }
        }
        _ => {}
    }
    out
}

fn write_str(out: &mut Vec<u8>, s: &str) {
    let len = u16::try_from(s.len()).unwrap_or(u16::MAX);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&s.as_bytes()[..usize::from(len)]);
}

fn read_u128(slice: &mut &[u8]) -> Option<u128> {
    if slice.len() < 16 {
        return None;
    }
    let (head, tail) = slice.split_at(16);
    *slice = tail;
    let mut buf = [0u8; 16];
    buf.copy_from_slice(head);
    Some(u128::from_le_bytes(buf))
}

fn read_u32(slice: &mut &[u8]) -> Option<u32> {
    if slice.len() < 4 {
        return None;
    }
    let (head, tail) = slice.split_at(4);
    *slice = tail;
    let mut buf = [0u8; 4];
    buf.copy_from_slice(head);
    Some(u32::from_le_bytes(buf))
}

fn read_str(slice: &mut &[u8]) -> Option<String> {
    if slice.len() < 2 {
        return None;
    }
    let (len_bytes, tail) = slice.split_at(2);
    let len = usize::from(u16::from_le_bytes([len_bytes[0], len_bytes[1]]));
    if tail.len() < len {
        return None;
    }
    let (text, rest) = tail.split_at(len);
    *slice = rest;
    std::str::from_utf8(text).ok().map(str::to_owned)
}

/// Client-side state for `render_worn_equipment` hiding, synced cosmetic slots, and PVP toggle.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientCache {
    /// Matches `PlayerRenderHandler.Disabled` (reset to `false` on logout).
    pub disabled: bool,
    pub local_entity_id: Option<u32>,
    pub local_uuid: Option<u128>,
    masks_by_entity: BTreeMap<u32, u8>,
    masks_by_uuid: BTreeMap<u128, u8>,
    cos_by_entity: BTreeMap<u32, [Option<StoredItem>; ARMOR_SLOTS]>,
    cos_by_uuid: BTreeMap<u128, [Option<StoredItem>; ARMOR_SLOTS]>,
    entity_uuid: BTreeMap<u32, u128>,
    hidden_by_uuid: BTreeMap<u128, BTreeMap<String, BTreeSet<String>>>,
}

impl ClientCache {
    /// Create a fresh empty client cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Record local player identity on client login.
    pub fn on_login(&mut self, entity_id: u32, uuid: u128) {
        self.local_entity_id = Some(entity_id);
        self.local_uuid = Some(uuid);
    }

    /// Clear session state and reset `disabled = false` on disconnect (matches `handleLoggedOut`).
    pub fn on_logout(&mut self) {
        self.disabled = false;
        self.local_entity_id = None;
        self.local_uuid = None;
        self.masks_by_entity.clear();
        self.masks_by_uuid.clear();
        self.cos_by_entity.clear();
        self.cos_by_uuid.clear();
        self.entity_uuid.clear();
        self.hidden_by_uuid.clear();
    }

    fn bind_entity(&mut self, entity_id: u32, player_uuid: u128) {
        if let Some(&prev_uuid) = self.entity_uuid.get(&entity_id) {
            if prev_uuid != player_uuid {
                self.masks_by_entity.remove(&entity_id);
                self.cos_by_entity.remove(&entity_id);
            }
        }
        self.entity_uuid.insert(entity_id, player_uuid);
    }

    /// Apply an inbound server sync message.
    pub fn apply_sync(&mut self, msg: SyncMessage) {
        match msg {
            SyncMessage::SlotMask { player_uuid, entity_id, mask } => {
                let masked = mask & 0x0F;
                self.masks_by_uuid.insert(player_uuid, masked);
                if entity_id != 0 {
                    self.bind_entity(entity_id, player_uuid);
                    self.masks_by_entity.insert(entity_id, masked);
                } else if self.local_uuid == Some(player_uuid) {
                    if let Some(local_id) = self.local_entity_id {
                        self.bind_entity(local_id, player_uuid);
                        self.masks_by_entity.insert(local_id, masked);
                    }
                }
            }
            SyncMessage::HiddenFlag { player_uuid, modid, identifier, hidden } => {
                let map = self.hidden_by_uuid.entry(player_uuid).or_default();
                if hidden {
                    map.entry(modid).or_default().insert(identifier);
                } else if let Some(set) = map.get_mut(&modid) {
                    set.remove(&identifier);
                    if set.is_empty() {
                        map.remove(&modid);
                    }
                }
            }
            SyncMessage::SetClientDisabled { disabled } => {
                self.disabled = disabled;
            }
            SyncMessage::CosSlot { player_uuid, entity_id, slot, item } => {
                let idx = slot as usize;
                if idx < ARMOR_SLOTS {
                    self.cos_by_uuid
                        .entry(player_uuid)
                        .or_insert_with(|| std::array::from_fn(|_| None))[idx] = item.clone();
                    if entity_id != 0 {
                        self.bind_entity(entity_id, player_uuid);
                        self.cos_by_entity
                            .entry(entity_id)
                            .or_insert_with(|| std::array::from_fn(|_| None))[idx] = item;
                    } else if self.local_uuid == Some(player_uuid) {
                        if let Some(local_id) = self.local_entity_id {
                            self.bind_entity(local_id, player_uuid);
                            self.cos_by_entity
                                .entry(local_id)
                                .or_insert_with(|| std::array::from_fn(|_| None))[idx] = item;
                        }
                    }
                }
            }
            SyncMessage::ToggleClientDisabled => {
                self.disabled = !self.disabled;
            }
        }
    }

    /// Return the 4-bit skin-armor hiding mask to apply to `entity_id` this frame.
    /// Returns `0` when the PVP toggle `disabled` is active.
    pub fn hidden_mask_for_entity(&self, entity_id: u32) -> u8 {
        if self.disabled {
            return 0;
        }
        if let Some(&mask) = self.masks_by_entity.get(&entity_id) {
            return mask;
        }
        if self.local_entity_id == Some(entity_id) {
            if let Some(uuid) = self.local_uuid {
                return self.masks_by_uuid.get(&uuid).copied().unwrap_or(0);
            }
        }
        0
    }

    /// Return the synced cosmetic armor stack in `slot` for `entity_id`, if any and enabled.
    pub fn cos_slot_for_entity(&self, entity_id: u32, slot: usize) -> Option<&StoredItem> {
        if self.disabled || slot >= ARMOR_SLOTS {
            return None;
        }
        if let Some(arr) = self.cos_by_entity.get(&entity_id) {
            return arr[slot].as_ref();
        }
        if self.local_entity_id == Some(entity_id) {
            if let Some(uuid) = self.local_uuid {
                return self.cos_by_uuid.get(&uuid).and_then(|a| a[slot].as_ref());
            }
        }
        None
    }

    /// Query a synced compatibility hidden flag for `player_uuid`.
    pub fn is_hidden(&self, player_uuid: u128, modid: &str, identifier: &str) -> bool {
        self.hidden_by_uuid
            .get(&player_uuid)
            .and_then(|m| m.get(modid))
            .is_some_and(|s| s.contains(identifier))
    }
}
