//! Pure domain rules for Create Stock Bridge (`createstockbridge`).
//!
//! Zero Horizon types — unit-tested directly in `tests/logic`.
//! Matches constants and state transitions from `createstockbridge-1.21.1-0.2.0.jar`:
//! - `AbstractAEStockBridgeBlockEntity`: priority=100, idle_power=4.0 AE/t, crafting_tracker=8, sync=20t
//! - `AbstractStockBridgeBlockEntity`: lazy_tick=10t, redstone==15 disables packager, `preparePackages` batching
//! - `BridgeBehaviour`: `requestItem` clamps to `maxStackSize * 9` and available stock, skips own inventory
//! - `StockBridgeInventory`: 9 insert slots (0..9) + 9 extract slots (9..18)
//! - `VirtualPattern`: `pushPattern` sums input counts and queues under result item key

use std::collections::BTreeMap;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "createstockbridge";
/// Optional cross-mod dependency id for Applied Energistics 2.
pub const AE2_MOD_ID: &str = "ae2";
/// Optional cross-mod dependency id for Create.
pub const CREATE_MOD_ID: &str = "create";
/// Block id for the AE Stock Bridge.
pub const AE_BRIDGE_BLOCK: &str = "createstockbridge:ae_bridge";
/// Block entity type id for the AE Stock Bridge.
pub const AE_BRIDGE_BE: &str = "createstockbridge:ae_bridge";
/// Item id for virtual AE request patterns.
pub const REQUEST_PATTERN_ITEM: &str = "createstockbridge:request_pattern";
/// Data-pack overlay key for the conditional `ae_bridge` shaped recipe.
pub const AE_BRIDGE_RECIPE_KEY: &str = "recipe/createstockbridge:ae_bridge";
/// Data-pack overlay key for the conditional `ae_bridge` unlock advancement.
pub const AE_BRIDGE_ADVANCEMENT_KEY: &str =
    "advancement/createstockbridge:recipes/misc/ae_bridge";

/// Default AE2 storage/pattern priority (`AbstractAEStockBridgeBlockEntity`: `bipush 100`).
pub const DEFAULT_PRIORITY: i32 = 100;
/// Idle AE2 grid power draw in AE/t (`AbstractAEStockBridgeBlockEntity`: `ldc2_w 4.0d`).
pub const IDLE_POWER_USAGE: f64 = 4.0;
/// Create SmartBlockEntity lazy tick rate (`AbstractStockBridgeBlockEntity`: `bipush 10`).
pub const LAZY_TICK_RATE: i32 = 10;
/// Server sync tick interval (`AbstractAEStockBridgeBlockEntity`: `ldc2_w 20l`).
pub const SYNC_INTERVAL_TICKS: i64 = 20;
/// MultiCraftingTracker slot count (`AbstractAEStockBridgeBlockEntity`: `bipush 8`).
pub const CRAFTING_TRACKER_SLOTS: usize = 8;
/// Insert buffer slot count (`StockBridgeInventory`: `SimpleContainer(9)`).
pub const INSERT_SLOTS: usize = 9;
/// Extract buffer slot count (`StockBridgeInventory`: `SimpleContainer(9)`).
pub const EXTRACT_SLOTS: usize = 9;
/// Total container slots (`0..9` insert, `9..18` extract).
pub const TOTAL_SLOTS: usize = INSERT_SLOTS + EXTRACT_SLOTS;
/// Maximum redstone signal strength; at 15 the adjacent packager link is disabled.
pub const MAX_REDSTONE_POWER: u8 = 15;
/// Maximum number of stacks requested per `BridgeBehaviour.requestItem` call (`maxStackSize * 9`).
pub const MAX_REQUEST_STACKS: i32 = 9;
/// Maximum package address length enforced when sanitizing user input.
pub const MAX_ADDRESS_LEN: usize = 64;
/// Default stack size fallback when an item's max stack size is unknown.
pub const DEFAULT_MAX_STACK_SIZE: i32 = 64;

/// A block coordinate tagged by dimension id.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BridgePos {
    pub dimension: String,
    pub pos: [i32; 3],
}

impl BridgePos {
    pub fn new(dimension: impl Into<String>, pos: [i32; 3]) -> Self {
        Self {
            dimension: dimension.into(),
            pos,
        }
    }
}

/// Validates a namespaced or plain resource identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Sanitizes a package recipe address (trims whitespace and caps length).
pub fn sanitize_address(raw: &str) -> String {
    let trimmed = raw.trim();
    trimmed.chars().take(MAX_ADDRESS_LEN).collect()
}

/// Computes Minecraft's `BlockPos.hashCode()` for deterministic sync staggering.
pub fn pos_hash(pos: [i32; 3]) -> i32 {
    let (x, y, z) = (pos[0], pos[1], pos[2]);
    let yz = y.wrapping_add(z.wrapping_mul(31));
    yz.wrapping_mul(31).wrapping_add(x)
}

/// Exact stagger condition from `AbstractAEStockBridgeBlockEntity.tick()`:
/// `gameTime % 20 == abs(worldPosition.hashCode()) % 20`.
pub fn should_sync_tick(game_time: i64, pos: [i32; 3]) -> bool {
    let hash_mod = i64::from(pos_hash(pos).wrapping_abs() % (SYNC_INTERVAL_TICKS as i32));
    game_time.rem_euclid(SYNC_INTERVAL_TICKS) == hash_mod
}

/// Exact clamp formula from `BridgeBehaviour.requestItem()`:
/// `min(clamp(requested, 0, max_stack_size * 9), available_stock)`.
pub fn clamp_request_amount(requested: i32, max_stack_size: i32, available_stock: i32) -> i32 {
    if requested <= 0 || available_stock <= 0 || max_stack_size <= 0 {
        return 0;
    }
    let cap = max_stack_size.saturating_mul(MAX_REQUEST_STACKS);
    requested.clamp(0, cap).min(available_stock)
}

/// Generates a deterministic non-zero frequency id from a bridge position (used by `/stockbridge bind <pos> new`).
pub fn derive_freq_id(dim: &str, pos: [i32; 3]) -> u128 {
    // FNV-1a 128-bit hash
    let mut hash: u128 = 0x6c62272e07bb0142_62b821756295c58d;
    let prime: u128 = 0x0000000001000000_000000000000013b;
    for b in dim.bytes() {
        hash ^= u128::from(b);
        hash = hash.wrapping_mul(prime);
    }
    for coord in pos {
        for b in coord.to_le_bytes() {
            hash ^= u128::from(b);
            hash = hash.wrapping_mul(prime);
        }
    }
    if hash == 0 { 1 } else { hash }
}

/// Formats a `u128` frequency id as a standard lowercase UUID string.
pub fn format_uuid(id: u128) -> String {
    let hex = format!("{id:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// Parses a UUID string (with or without hyphens) or hex/decimal frequency string into `u128`.
pub fn parse_freq_id(raw: &str) -> Option<u128> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let stripped: String = s.chars().filter(|&c| c != '-').collect();
    if stripped.len() == 32 && stripped.bytes().all(|b| b.is_ascii_hexdigit()) {
        return u128::from_str_radix(&stripped, 16).ok();
    }
    if let Ok(dec) = s.parse::<u128>() {
        return Some(dec);
    }
    None
}

/// A single item stack inside `StockBridgeInventory`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotStack {
    pub item_id: String,
    pub count: i32,
}

impl SlotStack {
    pub fn new(item_id: impl Into<String>, count: i32) -> Self {
        Self {
            item_id: item_id.into(),
            count,
        }
    }
}

/// A packaging request passed between the bridge and Create's packager/stock system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackagingRequest {
    pub item_id: String,
    pub count: i32,
    pub address: String,
    pub order_id: i32,
}

impl PackagingRequest {
    pub fn new(item_id: impl Into<String>, count: i32, address: impl Into<String>, order_id: i32) -> Self {
        Self {
            item_id: item_id.into(),
            count,
            address: address.into(),
            order_id,
        }
    }
}

/// Clean-room model of `StockBridgeInventory`: 9 insert slots (`0..9`) + 9 extract slots (`9..18`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StockBridgeInventory {
    pub insert: [Option<SlotStack>; INSERT_SLOTS],
    pub extract: [Option<SlotStack>; EXTRACT_SLOTS],
}

impl Default for StockBridgeInventory {
    fn default() -> Self {
        Self {
            insert: std::array::from_fn(|_| None),
            extract: std::array::from_fn(|_| None),
        }
    }
}

impl StockBridgeInventory {
    /// Returns true if all 9 insert slots are empty (`StockBridgeInventory.isInsertEmpty()`).
    pub fn is_insert_empty(&self) -> bool {
        self.insert.iter().all(Option::is_none)
    }

    /// Returns true if at least one of the 9 extract slots is empty (`AEStockBridgeBlockEntity.hasInventorySpace()`).
    pub fn has_extract_space(&self) -> bool {
        self.extract.iter().any(Option::is_none)
    }

    /// Number of occupied insert slots.
    pub fn insert_used(&self) -> usize {
        self.insert.iter().filter(|s| s.is_some()).count()
    }

    /// Number of occupied extract slots.
    pub fn extract_used(&self) -> usize {
        self.extract.iter().filter(|s| s.is_some()).count()
    }

    /// Inserts items into the first matching or empty extract slot, returning any remainder that did not fit.
    pub fn push_extract(&mut self, item_id: &str, mut count: i32, max_stack_size: i32) -> i32 {
        if count <= 0 || max_stack_size <= 0 {
            return count.max(0);
        }
        // First merge into existing stacks of the same item.
        for slot in self.extract.iter_mut().flatten() {
            if slot.item_id == item_id && slot.count < max_stack_size {
                let take = (max_stack_size - slot.count).min(count);
                slot.count += take;
                count -= take;
                if count == 0 {
                    return 0;
                }
            }
        }
        // Then fill empty slots.
        for slot in &mut self.extract {
            if slot.is_none() {
                let take = count.min(max_stack_size);
                *slot = Some(SlotStack::new(item_id, take));
                count -= take;
                if count == 0 {
                    return 0;
                }
            }
        }
        count
    }

    /// Inserts items into the first matching or empty insert slot, returning any remainder.
    pub fn push_insert(&mut self, item_id: &str, mut count: i32, max_stack_size: i32) -> i32 {
        if count <= 0 || max_stack_size <= 0 {
            return count.max(0);
        }
        for slot in self.insert.iter_mut().flatten() {
            if slot.item_id == item_id && slot.count < max_stack_size {
                let take = (max_stack_size - slot.count).min(count);
                slot.count += take;
                count -= take;
                if count == 0 {
                    return 0;
                }
            }
        }
        for slot in &mut self.insert {
            if slot.is_none() {
                let take = count.min(max_stack_size);
                *slot = Some(SlotStack::new(item_id, take));
                count -= take;
                if count == 0 {
                    return 0;
                }
            }
        }
        count
    }

    /// Drains all insert slots into `(item_id, count)` pairs (mirrors `AEStockBridgeBlockEntity.tick()`).
    pub fn drain_insert(&mut self) -> Vec<SlotStack> {
        let mut out = Vec::new();
        for slot in &mut self.insert {
            if let Some(stack) = slot.take()
                && stack.count > 0
            {
                out.push(stack);
            }
        }
        out
    }

    /// Returns whether a container slot index belongs to the insert buffer (`0..9`).
    pub const fn is_insert_slot(slot: usize) -> bool {
        slot < INSERT_SLOTS
    }

    /// Returns whether a container slot index belongs to the extract buffer (`9..18`).
    pub const fn is_extract_slot(slot: usize) -> bool {
        slot >= INSERT_SLOTS && slot < TOTAL_SLOTS
    }
}

/// Complete domain state for one AE Stock Bridge block entity.
#[derive(Clone, Debug, PartialEq)]
pub struct BridgeState {
    pub freq_id: u128,
    pub recipe_address: String,
    pub priority: i32,
    pub redstone_power: u8,
    pub online: bool,
    pub active_crafting_jobs: usize,
    pub item_requests: BTreeMap<String, i64>,
    pub remote_summary: BTreeMap<String, i64>,
    pub local_stock: BTreeMap<String, i64>,
    pub inventory: StockBridgeInventory,
    pub pulse_pending: bool,
}

impl Default for BridgeState {
    fn default() -> Self {
        Self {
            freq_id: 0,
            recipe_address: String::new(),
            priority: DEFAULT_PRIORITY,
            redstone_power: 0,
            online: true,
            active_crafting_jobs: 0,
            item_requests: BTreeMap::new(),
            remote_summary: BTreeMap::new(),
            local_stock: BTreeMap::new(),
            inventory: StockBridgeInventory::default(),
            pulse_pending: false,
        }
    }
}

impl BridgeState {
    /// Creates a new bridge state bound to an optional frequency id.
    pub fn new(freq_id: u128) -> Self {
        Self {
            freq_id,
            ..Self::default()
        }
    }

    /// Matches `AEStockBridgeBlock.POWERED`: true when adjacent redstone signal > 0.
    pub fn is_powered(&self) -> bool {
        self.redstone_power > 0
    }

    /// Matches `AbstractStockBridgeBlockEntity.getPackager()`: disabled when redstone power == 15.
    pub fn is_packager_enabled(&self) -> bool {
        self.redstone_power < MAX_REDSTONE_POWER
    }

    /// Updates adjacent redstone signal strength (clamped to `0..=15`).
    pub fn set_redstone_power(&mut self, power: u8) {
        self.redstone_power = power.min(MAX_REDSTONE_POWER);
    }

    /// Sets the package address used when requesting items from Create (`BridgeBehaviour.recipeAddress`).
    pub fn set_address(&mut self, raw: &str) {
        self.recipe_address = sanitize_address(raw);
    }

    /// Sets the AE2 storage/pattern priority.
    pub fn set_priority(&mut self, priority: i32) {
        self.priority = priority;
    }

    /// Idle AE2 energy usage when online (`4.0` AE/t).
    pub fn idle_power_usage(&self) -> f64 {
        if self.online { IDLE_POWER_USAGE } else { 0.0 }
    }

    /// Adds a virtual crafting pattern request (`AbstractAEStockBridgeBlockEntity.pushPattern`).
    /// Sums all `input_counts` and queues them under `result_item`. Returns `false` if invalid/zero.
    pub fn push_pattern(&mut self, result_item: &str, input_counts: &[i64]) -> bool {
        if !is_valid_id(result_item) {
            return false;
        }
        let total: i64 = input_counts.iter().copied().filter(|&v| v > 0).sum();
        if total <= 0 {
            return false;
        }
        *self.item_requests.entry(result_item.to_owned()).or_insert(0) += total;
        true
    }

    /// Runs `AbstractStockBridgeBlockEntity.preparePackages`:
    /// accepts consecutive requests that match the first request's `address` and `order_id`
    /// while the extract buffer has at least one empty slot.
    pub fn prepare_packages(&self, requests: &[PackagingRequest]) -> Vec<PackagingRequest> {
        let Some(first) = requests.first() else {
            return Vec::new();
        };
        let mut accepted = Vec::new();
        let mut simulated_free = self.inventory.extract.iter().filter(|s| s.is_none()).count();
        for req in requests {
            if req.address != first.address || req.order_id != first.order_id {
                break;
            }
            if simulated_free == 0 {
                break;
            }
            accepted.push(req.clone());
            simulated_free -= 1;
        }
        accepted
    }

    /// Handles a request coming from Create into AE (`AEStockBridgeBlockEntity.processRequest`).
    pub fn process_create_request(
        &self,
        item_id: &str,
        amount: i32,
        address: &str,
        order_id: i32,
    ) -> Option<PackagingRequest> {
        if !self.online || !self.is_packager_enabled() || amount <= 0 {
            return None;
        }
        let available = self.local_stock.get(item_id).copied().unwrap_or(0);
        if available <= 0 {
            return None;
        }
        let take = available.min(i64::from(amount)) as i32;
        Some(PackagingRequest::new(item_id, take, address, order_id))
    }

    /// Processes queued AE pattern requests during a sync tick (`AbstractAEStockBridgeBlockEntity.tick()`).
    /// Subtracts fulfilled quantities from `item_requests`, removes zero entries, and sets `pulse_pending`.
    pub fn process_sync_tick<F>(
        &mut self,
        network_stock: &BTreeMap<String, i64>,
        max_stack_of: F,
    ) -> Vec<PackagingRequest>
    where
        F: Fn(&str) -> i32,
    {
        self.remote_summary = network_stock.clone();
        if !self.online || self.item_requests.is_empty() {
            return Vec::new();
        }
        let mut dispatched = Vec::new();
        let mut fulfilled: Vec<(String, i64)> = Vec::new();
        for (item_id, &want) in &self.item_requests {
            let stock = network_stock.get(item_id).copied().unwrap_or(0);
            let stock_i32 = stock.clamp(0, i64::from(i32::MAX)) as i32;
            let want_i32 = want.clamp(0, i64::from(i32::MAX)) as i32;
            let sent = clamp_request_amount(want_i32, max_stack_of(item_id), stock_i32);
            if sent > 0 {
                dispatched.push(PackagingRequest::new(
                    item_id,
                    sent,
                    self.recipe_address.clone(),
                    0,
                ));
            }
            fulfilled.push((item_id.clone(), i64::from(sent)));
        }
        if !fulfilled.is_empty() {
            for (item_id, sent) in fulfilled {
                if let Some(entry) = self.item_requests.get_mut(&item_id) {
                    *entry = (*entry - sent).max(0);
                }
            }
            self.pulse_pending = dispatched.iter().any(|r| r.count > 0);
        }
        self.item_requests.retain(|_, &mut v| v > 0);
        dispatched
    }

    /// Consumes and returns the pending redstone/visual pulse flag.
    pub fn take_pulse(&mut self) -> bool {
        std::mem::take(&mut self.pulse_pending)
    }

    /// Records inserted stacks into this bridge's simulated local AE stock buffer.
    pub fn ingest_local_stock(&mut self, item_id: &str, count: i64) {
        if count <= 0 || !is_valid_id(item_id) {
            return;
        }
        *self.local_stock.entry(item_id.to_owned()).or_insert(0) += count;
    }

    /// Extracts up to `count` of `item_id` from this bridge's simulated local AE stock buffer.
    pub fn extract_local_stock(&mut self, item_id: &str, count: i64) -> i64 {
        if count <= 0 {
            return 0;
        }
        let Some(avail) = self.local_stock.get_mut(item_id) else {
            return 0;
        };
        let taken = (*avail).min(count);
        *avail -= taken;
        if *avail == 0 {
            self.local_stock.remove(item_id);
        }
        taken
    }

    /// Generates available virtual patterns from the remote stock summary (non-zero entries).
    pub fn available_patterns(&self) -> Vec<String> {
        self.remote_summary
            .iter()
            .filter(|(_, count)| **count > 0)
            .map(|(item_id, _)| item_id.clone())
            .collect()
    }
}

/// Summary returned by `BridgeNetwork::aggregate_summary` (matches `BridgeBehaviour.getItems()`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StockSummary {
    pub contributing_links: usize,
    pub items: BTreeMap<String, i64>,
}

/// Clean-room registry modeling Create's `GlobalLogisticsManager` across loaded AE Stock Bridges.
#[derive(Clone, Debug, Default)]
pub struct BridgeNetwork {
    bridges: BTreeMap<BridgePos, BridgeState>,
}

impl BridgeNetwork {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers or updates a bridge's state snapshot in the network registry.
    pub fn upsert(&mut self, pos: BridgePos, state: BridgeState) {
        self.bridges.insert(pos, state);
    }

    /// Removes an unloaded/broken bridge from the network registry.
    pub fn remove(&mut self, pos: &BridgePos) -> Option<BridgeState> {
        self.bridges.remove(pos)
    }

    /// Removes a bridge by coordinate matching `freq_id`, or removes the unique entry at `pos`.
    /// Used by lifecycle callbacks (`pre_remove_side_effects`, `on_chunk_unloaded`) that do not
    /// receive a dimension key. Returns how many entries were removed.
    pub fn remove_at_pos_matching(&mut self, pos: [i32; 3], freq_id: u128) -> usize {
        let exact: Vec<BridgePos> = self
            .bridges
            .iter()
            .filter(|(k, v)| k.pos == pos && v.freq_id == freq_id)
            .map(|(k, _)| k.clone())
            .collect();
        if !exact.is_empty() {
            let n = exact.len();
            for k in exact {
                self.bridges.remove(&k);
            }
            return n;
        }
        let at_pos: Vec<BridgePos> = self
            .bridges
            .keys()
            .filter(|k| k.pos == pos)
            .cloned()
            .collect();
        if at_pos.len() == 1 {
            self.bridges.remove(&at_pos[0]);
            return 1;
        }
        0
    }

    /// Looks up a bridge state immutably.
    pub fn get(&self, pos: &BridgePos) -> Option<&BridgeState> {
        self.bridges.get(pos)
    }

    /// Looks up a bridge state mutably.
    pub fn get_mut(&mut self, pos: &BridgePos) -> Option<&mut BridgeState> {
        self.bridges.get_mut(pos)
    }

    /// Total number of registered bridges.
    pub fn bridge_count(&self) -> usize {
        self.bridges.len()
    }

    /// Distinct non-zero frequency ids currently active across registered bridges.
    pub fn active_frequencies(&self) -> Vec<u128> {
        let mut out: Vec<u128> = self
            .bridges
            .values()
            .map(|b| b.freq_id)
            .filter(|&f| f != 0)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Exact `BridgeBehaviour.getItems()` aggregation: sums `local_stock` of all other online,
    /// packager-enabled bridges sharing `freq_id`, skipping `exclude_pos`.
    pub fn aggregate_summary(&self, freq_id: u128, exclude_pos: &BridgePos) -> StockSummary {
        let mut summary = StockSummary::default();
        if freq_id == 0 {
            return summary;
        }
        for (pos, bridge) in &self.bridges {
            if pos == exclude_pos || bridge.freq_id != freq_id || !bridge.online || !bridge.is_packager_enabled() {
                continue;
            }
            if !bridge.local_stock.is_empty() {
                summary.contributing_links += 1;
                for (item_id, &count) in &bridge.local_stock {
                    if count > 0 {
                        *summary.items.entry(item_id.clone()).or_insert(0) += count;
                    }
                }
            }
        }
        summary
    }

    /// Routes dispatched requests from `requester_pos` by pulling stock from peer bridges on the same `freq_id`
    /// ordered by highest priority first. Returns `(item_id, fulfilled_count)` pairs.
    pub fn fulfill_requests(
        &mut self,
        requester_pos: &BridgePos,
        freq_id: u128,
        requests: &[PackagingRequest],
    ) -> Vec<(String, i64)> {
        if freq_id == 0 || requests.is_empty() {
            return Vec::new();
        }
        let mut peers: Vec<(i32, BridgePos)> = self
            .bridges
            .iter()
            .filter(|(pos, b)| {
                *pos != requester_pos && b.freq_id == freq_id && b.online && b.is_packager_enabled()
            })
            .map(|(pos, b)| (b.priority, pos.clone()))
            .collect();
        // Higher priority first, deterministic tie-breaker by BridgePos.
        peers.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

        let mut fulfilled = Vec::new();
        for req in requests {
            let mut remaining = i64::from(req.count);
            if remaining <= 0 {
                continue;
            }
            for (_, peer_pos) in &peers {
                if let Some(peer) = self.bridges.get_mut(peer_pos) {
                    let took = peer.extract_local_stock(&req.item_id, remaining);
                    remaining -= took;
                    if remaining == 0 {
                        break;
                    }
                }
            }
            let got = i64::from(req.count) - remaining;
            if got > 0 {
                fulfilled.push((req.item_id.clone(), got));
            }
        }
        fulfilled
    }
}

/// Horizon 26.4.1 JSON for `data/createstockbridge/recipe/ae_bridge.json` (flattened keys).
/// Matches upstream `SBRecipes` shaped recipe: `bsb` / `eIe` / `iti`.
pub fn ae_bridge_recipe_json() -> String {
    r##"{
  "type": "minecraft:crafting_shaped",
  "category": "misc",
  "group": "create",
  "key": {
    "I": "ae2:interface",
    "b": "#c:plates/brass",
    "e": "ae2:engineering_processor",
    "i": "#c:plates/iron",
    "s": "create:stock_link",
    "t": "create:stock_ticker"
  },
  "pattern": [
    "bsb",
    "eIe",
    "iti"
  ],
  "result": {
    "count": 1,
    "id": "createstockbridge:ae_bridge"
  }
}
"##
    .to_owned()
}

/// Horizon 26.4.1 JSON for `data/createstockbridge/advancement/recipes/misc/ae_bridge.json`.
pub fn ae_bridge_advancement_json() -> String {
    r#"{
  "parent": "minecraft:recipes/root",
  "criteria": {
    "has_the_recipe": {
      "conditions": {
        "recipes": "createstockbridge:ae_bridge"
      },
      "trigger": "minecraft:recipe_unlocked"
    },
    "stuff": {
      "conditions": {
        "items": [
          {
            "items": [
              "create:stock_link",
              "ae2:interface"
            ]
          }
        ]
      },
      "trigger": "minecraft:inventory_changed"
    }
  },
  "requirements": [
    [
      "has_the_recipe",
      "stuff"
    ]
  ],
  "rewards": {
    "recipes": [
      "createstockbridge:ae_bridge"
    ]
  }
}
"#
    .to_owned()
}

/// Builds conditional data-pack overlays for `Hooks::data_pack_files`.
/// Emits the cross-mod `ae_bridge` recipe and advancement ONLY when both `ae2` and `create`
/// are loaded so standalone Horizon launches have zero invalid data file errors.
pub fn conditional_data_pack_files(ae2_loaded: bool, create_loaded: bool) -> Vec<(String, Vec<u8>)> {
    if !(ae2_loaded && create_loaded) {
        return Vec::new();
    }
    vec![
        (
            AE_BRIDGE_RECIPE_KEY.to_owned(),
            ae_bridge_recipe_json().into_bytes(),
        ),
        (
            AE_BRIDGE_ADVANCEMENT_KEY.to_owned(),
            ae_bridge_advancement_json().into_bytes(),
        ),
    ]
}
