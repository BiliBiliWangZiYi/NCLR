//! Pure domain rules and state machine for ME Requester (`merequester`).
//!
//! Zero Horizon types and zero external crate dependencies; unit-tested directly
//! in `tests/logic/`.

use std::collections::BTreeMap;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "merequester";

/// Block / block-item identifier for the ME Requester block.
pub const REQUESTER_BLOCK: &str = "merequester:requester";
/// Item identifier for the ME Requester block item.
pub const REQUESTER_ITEM: &str = "merequester:requester";
/// Item identifier for the ME Requester Terminal.
pub const REQUESTER_TERMINAL_ITEM: &str = "merequester:requester_terminal";
/// Item identifier for the Wireless ME Requester Terminal (ae2wtlib compat).
pub const WIRELESS_REQUESTER_TERMINAL_ITEM: &str = "merequester:wireless_requester_terminal";
/// Data component identifier for exported requester settings.
pub const EXPORTED_REQUESTS_COMPONENT: &str = "merequester:exported_requests";

/// Default number of request slots per ME Requester (`Config.CommonConfig.requests`).
pub const DEFAULT_REQUEST_SLOTS: usize = 5;
/// Minimum configurable request slots per ME Requester.
pub const MIN_REQUEST_SLOTS: usize = 1;
/// Maximum configurable request slots per ME Requester.
pub const MAX_REQUEST_SLOTS: usize = 64;
/// Default idle power drain in AE/tick (`Config.CommonConfig.idleEnergy`).
pub const DEFAULT_IDLE_ENERGY: f64 = 5.0;
/// Default channel requirement (`Config.CommonConfig.requireChannel`).
pub const DEFAULT_REQUIRE_CHANNEL: bool = true;

/// AE2 `TickingRequest` min tick interval for `RequesterBlockEntity`.
pub const MIN_TICK_INTERVAL: u32 = 1;
/// AE2 `TickingRequest` max tick interval for `RequesterBlockEntity`.
pub const MAX_TICK_INTERVAL: u32 = 20;

/// Checks whether a namespaced or local identifier matches Horizon syntax rules.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Common configuration matching `com.almostreliable.merequester.core.Config$CommonConfig`.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Number of request rows a single ME Requester holds (`1..=64`, default `5`).
    pub requests: usize,
    /// Idle power draw in AE/tick (`>= 0.0`, default `5.0`).
    pub idle_energy: f64,
    /// Whether the ME Requester requires an ME network channel (default `true`).
    pub require_channel: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            requests: DEFAULT_REQUEST_SLOTS,
            idle_energy: DEFAULT_IDLE_ENERGY,
            require_channel: DEFAULT_REQUIRE_CHANNEL,
        }
    }
}

impl Config {
    /// Returns a validated copy with fields clamped into upstream bounds.
    pub fn validated(&self) -> Self {
        let energy = if self.idle_energy.is_finite() && self.idle_energy >= 0.0 {
            self.idle_energy
        } else {
            DEFAULT_IDLE_ENERGY
        };
        Self {
            requests: self.requests.clamp(MIN_REQUEST_SLOTS, MAX_REQUEST_SLOTS),
            idle_energy: energy,
            require_channel: self.require_channel,
        }
    }
}

/// Cardinal facing matching Minecraft `Direction`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Facing {
    #[default]
    North,
    East,
    South,
    West,
    Up,
    Down,
}

impl Facing {
    /// Lowercase blockstate property value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::East => "east",
            Self::South => "south",
            Self::West => "west",
            Self::Up => "up",
            Self::Down => "down",
        }
    }

    /// Parses a blockstate property value.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "north" => Some(Self::North),
            "east" => Some(Self::East),
            "south" => Some(Self::South),
            "west" => Some(Self::West),
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            _ => None,
        }
    }
}

/// Orientation rule matching `FacingWithVerticalSpin`:
/// horizontal faces reset `spin` to `0`; `Up` and `Down` keep `spin & 3`.
pub fn apply_vertical_spin(facing: Facing, spin: u8) -> (Facing, u8) {
    match facing {
        Facing::Up | Facing::Down => (facing, spin & 3),
        _ => (facing, 0),
    }
}

/// AE2 `TickRateModulation` priority ordering used by `RequesterBlockEntity.handleRequests`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TickRateModulation {
    #[default]
    Idle = 0,
    Slower = 1,
    Same = 2,
    Urgent = 3,
}

impl TickRateModulation {
    /// Server tick interval mapped into `[MIN_TICK_INTERVAL, MAX_TICK_INTERVAL]`.
    pub fn interval_ticks(self) -> u32 {
        match self {
            Self::Urgent => 1,
            Self::Same => 5,
            Self::Slower => 10,
            Self::Idle => 20,
        }
    }

    /// Lowercase name for diagnostics.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Slower => "slower",
            Self::Same => "same",
            Self::Urgent => "urgent",
        }
    }
}

/// Status enum matching `com.almostreliable.merequester.requester.status.RequestStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RequestStatus {
    #[default]
    Idle = 0,
    Missing = 1,
    Cpu = 2,
    Request = 3,
    Plan = 4,
    Link = 5,
    Export = 6,
}

impl RequestStatus {
    /// Translates internal state into client-visible status (`REQUEST | PLAN => IDLE`).
    pub fn translate_to_client(self) -> Self {
        match self {
            Self::Request | Self::Plan => Self::Idle,
            other => other,
        }
    }

    /// Returns true if editing this request row is locked (`LINK` or `EXPORT`).
    pub fn locks_request(self) -> bool {
        matches!(self, Self::Link | Self::Export)
    }

    /// Serialized lowercase name matching `RequestStatus.getSerializedName`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Missing => "missing",
            Self::Cpu => "cpu",
            Self::Request => "request",
            Self::Plan => "plan",
            Self::Link => "link",
            Self::Export => "export",
        }
    }

    /// Numeric ordinal id matching `BY_ID` / `STREAM_CODEC` (out-of-bounds falls back to `Idle`).
    pub fn from_id(id: u32) -> Self {
        match id {
            1 => Self::Missing,
            2 => Self::Cpu,
            3 => Self::Request,
            4 => Self::Plan,
            5 => Self::Link,
            6 => Self::Export,
            _ => Self::Idle,
        }
    }

    /// Parses a serialized status name.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "idle" => Some(Self::Idle),
            "missing" => Some(Self::Missing),
            "cpu" => Some(Self::Cpu),
            "request" => Some(Self::Request),
            "plan" => Some(Self::Plan),
            "link" => Some(Self::Link),
            "export" => Some(Self::Export),
            _ => None,
        }
    }

    /// Human-readable status color matching the in-game guide.
    pub fn color_label(self) -> &'static str {
        match self.translate_to_client() {
            Self::Idle => "green",
            Self::Missing => "red",
            Self::Cpu => "red",
            Self::Link => "yellow",
            Self::Export => "purple",
            Self::Request | Self::Plan => "green",
        }
    }
}

/// Errors returned when submitting a crafting plan to the network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmitError {
    NoCpuFound,
    NoSuitableCpuFound,
    CpuBusy,
    CpuOffline,
    CpuTooSmall,
    Other,
}

impl SubmitError {
    /// Matches `PlanState.CPU_ERROR_CODES`.
    pub fn is_cpu_error(self) -> bool {
        matches!(
            self,
            Self::NoCpuFound
                | Self::NoSuitableCpuFound
                | Self::CpuBusy
                | Self::CpuOffline
                | Self::CpuTooSmall
        )
    }
}

/// Outcome of polling an async crafting calculation (`Future<ICraftingPlan>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanPoll {
    Pending,
    Cancelled,
    Failed,
    Ready(CraftingPlan),
}

/// Calculated crafting plan matching the fields ME Requester reads from `ICraftingPlan`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CraftingPlan {
    pub key: String,
    pub final_output: i64,
    pub missing_items: Vec<(String, i64)>,
}

/// Result of submitting a crafting plan to a CPU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubmitResult {
    Submitted { link_id: u64 },
    Failed(SubmitError),
}

/// Status of an active crafting link (`ICraftingLink`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkPoll {
    Running,
    Done,
    Canceled,
}

/// Abstract AE2-equivalent network interface for the pure requester state machine.
pub trait NetworkAdapter {
    /// Starts crafting calculation for `amount` of `key`; returns a plan handle id.
    fn begin_calculation(&mut self, key: &str, amount: i64) -> u64;
    /// Polls an in-flight calculation handle.
    fn poll_calculation(&mut self, plan_id: u64) -> PlanPoll;
    /// Submits a ready crafting plan and returns a crafting link id or error code.
    fn submit_job(&mut self, plan: &CraftingPlan) -> SubmitResult;
    /// Polls an active crafting link.
    fn poll_link(&mut self, link_id: u64) -> LinkPoll;
    /// Inserts up to `amount` of `key` into ME storage; returns amount actually inserted.
    fn powered_insert(&mut self, key: &str, amount: i64) -> i64;
    /// Queries current stored amount of `key` in the network.
    fn stored_amount(&self, key: &str) -> i64;
}

/// Errors produced when validating request edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestEditError {
    InvalidSlot,
    Locked,
    InvalidKey,
}

/// Serialized component matching `Request$Component` (`merequester:exported_requests`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestComponent {
    pub state: bool,
    pub key: Option<String>,
    pub amount: i64,
    pub batch: i64,
}

/// One configured request row matching `com.almostreliable.merequester.requester.Request`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    state: bool,
    key: Option<String>,
    amount: i64,
    batch: i64,
    client_status: RequestStatus,
}

impl Default for Request {
    fn default() -> Self {
        Self {
            state: true,
            key: None,
            amount: 0,
            batch: 1,
            client_status: RequestStatus::Idle,
        }
    }
}

impl Request {
    pub fn state(&self) -> bool {
        self.state
    }

    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    pub fn batch(&self) -> i64 {
        self.batch
    }

    pub fn client_status(&self) -> RequestStatus {
        self.client_status
    }

    /// True iff enabled, has a target key, and target amount is positive.
    pub fn is_requesting(&self) -> bool {
        self.state && self.key.is_some() && self.amount > 0
    }

    /// Clears key, amount, and resets batch to `1` while keeping `state` unchanged.
    pub fn reset_slot(&mut self) {
        self.key = None;
        self.amount = 0;
        self.batch = 1;
    }

    /// Updates enable/disable flag.
    pub fn update_state(&mut self, state: bool) -> bool {
        let changed = self.state != state;
        self.state = state;
        changed
    }

    /// Updates target key; passing `None` resets the slot.
    pub fn update_key(&mut self, key: Option<String>) -> Result<bool, RequestEditError> {
        match key {
            None => {
                let changed = self.key.is_some() || self.amount != 0 || self.batch != 1;
                self.reset_slot();
                Ok(changed)
            }
            Some(k) => {
                if !is_valid_id(&k) {
                    return Err(RequestEditError::InvalidKey);
                }
                let changed = self.key.as_deref() != Some(k.as_str());
                self.key = Some(k);
                Ok(changed)
            }
        }
    }

    /// Updates threshold amount; if key is absent or `amount <= 0`, resets slot.
    pub fn update_amount(&mut self, amount: i64) -> bool {
        if self.key.is_none() || amount <= 0 {
            let changed = self.key.is_some() || self.amount != 0 || self.batch != 1;
            self.reset_slot();
            return changed;
        }
        let changed = self.amount != amount;
        self.amount = amount;
        changed
    }

    /// Updates batch size (clamped to `>= 1`, matching `Mth.clamp(batch, 1, batch)`).
    pub fn update_batch(&mut self, batch: i64) -> bool {
        let clamped = batch.max(1);
        let changed = self.batch != clamped;
        self.batch = clamped;
        changed
    }

    /// Sets cached client-facing status (always translated via `translate_to_client`).
    pub fn set_client_status(&mut self, status: RequestStatus) {
        self.client_status = status.translate_to_client();
    }

    /// Exports this request into `RequestComponent`.
    pub fn to_component(&self) -> RequestComponent {
        RequestComponent {
            state: self.state,
            key: self.key.clone(),
            amount: self.amount,
            batch: self.batch,
        }
    }

    /// Applies an exported `RequestComponent`.
    pub fn apply_component(&mut self, c: &RequestComponent) {
        self.state = c.state;
        self.key = c.key.clone().filter(|k| is_valid_id(k));
        if self.key.is_none() || c.amount <= 0 {
            self.reset_slot();
        } else {
            self.amount = c.amount;
            self.batch = c.batch.max(1);
        }
    }
}

/// Errors produced by `StorageSlot::update_buffer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageError {
    KeyMismatch,
}

/// Per-slot buffer/accounting matching `StorageManager$Storage`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StorageSlot {
    pub buffer_key: Option<String>,
    pub buffer_amount: i64,
    pub pending_amount: i64,
    pub known_amount: i64,
    pub total_amount: i64,
}

impl StorageSlot {
    /// Returns buffered amount (`0` when `buffer_key` is `None`).
    pub fn get_buffer_amount(&self) -> i64 {
        if self.buffer_key.is_none() {
            0
        } else {
            self.buffer_amount
        }
    }

    /// Updates buffer when crafted items arrive (`insertCraftedItems`).
    pub fn update_buffer(&mut self, key: &str, amount: i64) -> Result<(), StorageError> {
        if let Some(existing) = self.buffer_key.as_deref()
            && existing != key
        {
            return Err(StorageError::KeyMismatch);
        }
        self.buffer_key = Some(key.to_string());
        self.buffer_amount = self.buffer_amount.saturating_add(amount);
        Ok(())
    }

    /// Applies an exported amount and returns true if more export ticks are needed.
    /// Exact port of `StorageManager$Storage.compute(long)`.
    pub fn compute_exported(&mut self, exported: i64) -> bool {
        self.pending_amount = self.pending_amount.saturating_add(exported);
        self.buffer_amount = self.get_buffer_amount().saturating_sub(exported);
        self.total_amount = self.total_amount.saturating_sub(exported);
        if self.buffer_amount == 0 {
            self.buffer_key = None;
        }
        self.buffer_amount > 0 || self.total_amount > 0
    }

    /// Clears transient tracking when the request configuration changes.
    pub fn clear(&mut self) {
        self.buffer_key = None;
        self.buffer_amount = 0;
        self.pending_amount = 0;
        self.known_amount = 0;
        self.total_amount = 0;
    }
}

/// Active state-machine node matching all 7 `StatusState` implementations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SlotState {
    Idle,
    Request,
    Plan {
        plan_id: u64,
    },
    Missing {
        simulated_plan: Option<u64>,
    },
    Cpu {
        simulated_plan: Option<u64>,
    },
    Link {
        link_id: u64,
    },
    Export,
}

impl Default for SlotState {
    fn default() -> Self {
        Self::Idle
    }
}

impl SlotState {
    /// Returns the `RequestStatus` discriminant.
    pub fn status(&self) -> RequestStatus {
        match self {
            Self::Idle => RequestStatus::Idle,
            Self::Request => RequestStatus::Request,
            Self::Plan { .. } => RequestStatus::Plan,
            Self::Missing { .. } => RequestStatus::Missing,
            Self::Cpu { .. } => RequestStatus::Cpu,
            Self::Link { .. } => RequestStatus::Link,
            Self::Export => RequestStatus::Export,
        }
    }

    /// Returns the tick rate modulation requested by this state.
    pub fn tick_rate(&self, net: &mut dyn NetworkAdapter) -> TickRateModulation {
        match self {
            Self::Idle | Self::Missing { .. } | Self::Cpu { .. } => TickRateModulation::Idle,
            Self::Request => TickRateModulation::Slower,
            Self::Plan { plan_id } => match net.poll_calculation(*plan_id) {
                PlanPoll::Ready(_) => TickRateModulation::Urgent,
                PlanPoll::Pending | PlanPoll::Cancelled | PlanPoll::Failed => {
                    TickRateModulation::Slower
                }
            },
            Self::Link { .. } => TickRateModulation::Same,
            Self::Export => TickRateModulation::Urgent,
        }
    }

    /// Tick rate without polling the network (used for passive inspection).
    pub fn nominal_tick_rate(&self) -> TickRateModulation {
        match self {
            Self::Idle | Self::Missing { .. } | Self::Cpu { .. } => TickRateModulation::Idle,
            Self::Request | Self::Plan { .. } => TickRateModulation::Slower,
            Self::Link { .. } => TickRateModulation::Same,
            Self::Export => TickRateModulation::Urgent,
        }
    }
}

/// Computes `RequesterBlockEntity.getSortValue()` for terminal ordering.
pub fn sort_value(pos: [i32; 3]) -> i64 {
    let x = i64::from(pos[0]);
    let y = i64::from(pos[1]);
    let z = i64::from(pos[2]);
    (z << 24) ^ (x << 8) ^ y
}

/// One placed ME Requester block entity's complete state.
#[derive(Clone, Debug, PartialEq)]
pub struct Requester {
    pub dimension: String,
    pub pos: [i32; 3],
    pub custom_name: Option<String>,
    pub facing: Facing,
    pub spin: u8,
    pub online: bool,
    pub has_channel: bool,
    pub tick_rate: TickRateModulation,
    pub tick_cooldown: u32,
    requests: Vec<Request>,
    storage: Vec<StorageSlot>,
    states: Vec<SlotState>,
}

impl Requester {
    /// Creates a new ME Requester with `config.requests` slots.
    pub fn new(dimension: impl Into<String>, pos: [i32; 3], config: &Config) -> Self {
        let cfg = config.validated();
        let n = cfg.requests;
        Self {
            dimension: dimension.into(),
            pos,
            custom_name: None,
            facing: Facing::North,
            spin: 0,
            online: true,
            has_channel: true,
            tick_rate: TickRateModulation::Idle,
            tick_cooldown: 0,
            requests: (0..n).map(|_| Request::default()).collect(),
            storage: (0..n).map(|_| StorageSlot::default()).collect(),
            states: (0..n).map(|_| SlotState::Idle).collect(),
        }
    }

    /// Sets orientation using `FacingWithVerticalSpin`.
    pub fn set_orientation(&mut self, facing: Facing, spin: u8) {
        let (f, s) = apply_vertical_spin(facing, spin);
        self.facing = f;
        self.spin = s;
    }

    /// Display name used to group requesters in the ME Requester Terminal.
    pub fn terminal_name(&self) -> &str {
        self.custom_name
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("ME Requester")
    }

    /// Number of request rows.
    pub fn slot_count(&self) -> usize {
        self.requests.len()
    }

    pub fn request(&self, slot: usize) -> Option<&Request> {
        self.requests.get(slot)
    }

    pub fn storage(&self, slot: usize) -> Option<&StorageSlot> {
        self.storage.get(slot)
    }

    pub fn slot_state(&self, slot: usize) -> Option<&SlotState> {
        self.states.get(slot)
    }

    /// True iff any slot has a non-idle client-facing status (`Missing | Cpu | Link | Export`).
    pub fn is_active(&self) -> bool {
        self.states
            .iter()
            .any(|s| s.status().translate_to_client() != RequestStatus::Idle)
    }

    /// Sort key matching `RequesterBlockEntity.getSortValue()`.
    pub fn sort_value(&self) -> i64 {
        sort_value(self.pos)
    }

    /// Exact port of `StorageManager.computeAmountToCraft(int)`.
    pub fn compute_amount_to_craft(&self, slot: usize) -> i64 {
        let (Some(req), Some(st)) = (self.requests.get(slot), self.storage.get(slot)) else {
            return 0;
        };
        if req.key().is_none() {
            return 0;
        }
        let total = st.known_amount.saturating_add(st.pending_amount);
        if total < req.amount() {
            req.batch()
        } else {
            0
        }
    }

    /// Updates `known_amount` and resets `pending_amount` for all slots whose key matches `key`
    /// (`IStorageWatcherNode.onStackChange`).
    pub fn on_storage_changed(&mut self, key: &str, new_amount: i64) {
        let clamped = new_amount.max(0);
        for (req, st) in self.requests.iter().zip(self.storage.iter_mut()) {
            if req.key() == Some(key) {
                st.known_amount = clamped;
                st.pending_amount = 0;
            }
        }
    }

    /// Returns any crafted items currently sitting in export buffers (key, amount) for block drops.
    /// Intentionally excludes `pending_amount` (already inserted into ME storage) to avoid item dupes.
    pub fn drain_drops(&self) -> Vec<(String, i64)> {
        let mut drops = Vec::new();
        for st in &self.storage {
            let amt = st.get_buffer_amount();
            if amt > 0
                && let Some(key) = st.buffer_key.as_ref()
            {
                drops.push((key.clone(), amt));
            }
        }
        drops
    }

    /// Configures a request slot unless locked in `LINK` or `EXPORT`.
    pub fn configure_slot(
        &mut self,
        slot: usize,
        state: bool,
        key: Option<String>,
        amount: i64,
        batch: i64,
    ) -> Result<(), RequestEditError> {
        if slot >= self.requests.len() {
            return Err(RequestEditError::InvalidSlot);
        }
        if self.states[slot].status().locks_request() {
            return Err(RequestEditError::Locked);
        }
        let req = &mut self.requests[slot];
        req.update_state(state);
        req.update_key(key)?;
        req.update_amount(amount);
        req.update_batch(batch);
        self.storage[slot].clear();
        self.states[slot] = SlotState::Idle;
        req.set_client_status(RequestStatus::Idle);
        Ok(())
    }

    /// Toggles a request row's enable switch (allowed unless locked).
    pub fn toggle_slot(&mut self, slot: usize, enabled: bool) -> Result<(), RequestEditError> {
        if slot >= self.requests.len() {
            return Err(RequestEditError::InvalidSlot);
        }
        if self.states[slot].status().locks_request() {
            return Err(RequestEditError::Locked);
        }
        self.requests[slot].update_state(enabled);
        self.storage[slot].clear();
        if !enabled {
            self.states[slot] = SlotState::Idle;
            self.requests[slot].set_client_status(RequestStatus::Idle);
        }
        Ok(())
    }

    /// Clears a request row unless locked.
    pub fn clear_slot(&mut self, slot: usize) -> Result<(), RequestEditError> {
        if slot >= self.requests.len() {
            return Err(RequestEditError::InvalidSlot);
        }
        if self.states[slot].status().locks_request() {
            return Err(RequestEditError::Locked);
        }
        self.requests[slot].reset_slot();
        self.storage[slot].clear();
        self.states[slot] = SlotState::Idle;
        self.requests[slot].set_client_status(RequestStatus::Idle);
        Ok(())
    }

    /// Delivers crafted items into the matching `LinkState` slot (`insertCraftedItems`).
    pub fn insert_crafted_items(
        &mut self,
        link_id: u64,
        key: &str,
        amount: i64,
        simulate: bool,
    ) -> Result<i64, StorageError> {
        for (i, state) in self.states.iter().enumerate() {
            if let SlotState::Link { link_id: active } = state
                && *active == link_id
            {
                if !simulate {
                    self.storage[i].update_buffer(key, amount)?;
                }
                return Ok(amount);
            }
        }
        Err(StorageError::KeyMismatch)
    }

    /// Exports all request settings for `merequester:exported_requests`.
    pub fn export_requests(&self) -> Vec<RequestComponent> {
        self.requests.iter().map(Request::to_component).collect()
    }

    /// Imports request settings into non-locked slots.
    pub fn import_requests(&mut self, items: &[RequestComponent]) {
        for (i, comp) in items.iter().enumerate().take(self.requests.len()) {
            if !self.states[i].status().locks_request() {
                self.requests[i].apply_component(comp);
                self.storage[i].clear();
                self.states[i] = SlotState::Idle;
                self.requests[i].set_client_status(RequestStatus::Idle);
            }
        }
    }

    /// Advances all request slots by one step (useful for deterministic unit tests).
    /// Returns `true` if any slot changed state.
    pub fn handle_requests(
        &mut self,
        net: &mut dyn NetworkAdapter,
        config: &Config,
    ) -> bool {
        self.handle_requests_inner(net, config, false)
    }

    /// Advances all request slots, recursively chaining non-`Idle` state transitions within the
    /// same tick to match `RequesterBlockEntity.handleRequest(int)`.
    pub fn handle_requests_chained(
        &mut self,
        net: &mut dyn NetworkAdapter,
        config: &Config,
    ) -> bool {
        self.handle_requests_inner(net, config, true)
    }

    fn handle_requests_inner(
        &mut self,
        net: &mut dyn NetworkAdapter,
        config: &Config,
        chain: bool,
    ) -> bool {
        if !self.online || (config.require_channel && !self.has_channel) {
            self.tick_rate = TickRateModulation::Idle;
            return false;
        }
        let mut changed = false;
        let mut max_rate = TickRateModulation::Idle;
        for i in 0..self.states.len() {
            if let Some(key) = self.requests[i].key().map(str::to_string) {
                let live = net.stored_amount(&key).max(0);
                if self.storage[i].known_amount != live {
                    self.storage[i].known_amount = live;
                    // Matches StorageManager.onStackChange: once network storage reports the new
                    // total, previously exported items are no longer pending.
                    self.storage[i].pending_amount = 0;
                }
            }
            let initial = self.states[i].clone();
            let mut next = self.step_slot(i, &initial, net);
            if chain {
                // Match upstream recursive handleRequest(int) without looping infinitely on
                // BlockingState updating simulated_plan in place.
                let mut prev = initial.clone();
                let mut steps = 0usize;
                while steps < 8 && next.status() != RequestStatus::Idle {
                    let is_blocking_plan_poll = matches!(
                        (&prev, &next),
                        (
                            SlotState::Missing {
                                simulated_plan: None
                            },
                            SlotState::Missing {
                                simulated_plan: Some(_)
                            }
                        ) | (
                            SlotState::Cpu {
                                simulated_plan: None
                            },
                            SlotState::Cpu {
                                simulated_plan: Some(_)
                            }
                        )
                    );
                    if !is_blocking_plan_poll
                        && std::mem::discriminant(&next) == std::mem::discriminant(&prev)
                    {
                        break;
                    }
                    // Refresh known_amount if an Export just inserted items into the network.
                    if let Some(key) = self.requests[i].key().map(str::to_string) {
                        let live = net.stored_amount(&key).max(0);
                        if self.storage[i].known_amount != live {
                            self.storage[i].known_amount = live;
                            self.storage[i].pending_amount = 0;
                        }
                    }
                    self.states[i] = next.clone();
                    self.requests[i].set_client_status(next.status());
                    prev = next;
                    next = self.step_slot(i, &prev, net);
                    steps += 1;
                }
            }
            if next != initial {
                changed = true;
            }
            let rate = next.tick_rate(net);
            if rate > max_rate {
                max_rate = rate;
            }
            self.requests[i].set_client_status(next.status());
            self.states[i] = next;
        }
        self.tick_rate = max_rate;
        changed
    }

    /// Runs cooldown-gated tick logic (`tickingRequest`), chaining transitions like upstream.
    pub fn tick(&mut self, net: &mut dyn NetworkAdapter, config: &Config) -> bool {
        if self.tick_cooldown > 0 {
            self.tick_cooldown -= 1;
            return false;
        }
        let changed = self.handle_requests_chained(net, config);
        self.tick_cooldown = self
            .tick_rate
            .interval_ticks()
            .clamp(MIN_TICK_INTERVAL, MAX_TICK_INTERVAL)
            .saturating_sub(1);
        changed
    }

    fn step_slot(&mut self, slot: usize, current: &SlotState, net: &mut dyn NetworkAdapter) -> SlotState {
        match current {
            SlotState::Idle => self.handle_idle(slot),
            SlotState::Request => self.handle_request(slot, net),
            SlotState::Plan { plan_id } => self.handle_plan(slot, *plan_id, net),
            SlotState::Missing { simulated_plan } => {
                self.handle_blocking(slot, *simulated_plan, true, net)
            }
            SlotState::Cpu { simulated_plan } => {
                self.handle_blocking(slot, *simulated_plan, false, net)
            }
            SlotState::Link { link_id } => match net.poll_link(*link_id) {
                LinkPoll::Done => SlotState::Export,
                LinkPoll::Canceled => SlotState::Idle,
                LinkPoll::Running => SlotState::Link { link_id: *link_id },
            },
            SlotState::Export => self.handle_export(slot, net),
        }
    }

    fn handle_idle(&self, slot: usize) -> SlotState {
        if self.storage[slot].get_buffer_amount() > 0 {
            return SlotState::Export;
        }
        let req = &self.requests[slot];
        if req.is_requesting() && req.amount() > self.storage[slot].known_amount {
            return SlotState::Request;
        }
        SlotState::Idle
    }

    fn handle_request(&self, slot: usize, net: &mut dyn NetworkAdapter) -> SlotState {
        if !self.requests[slot].state() {
            return SlotState::Idle;
        }
        let amount = self.compute_amount_to_craft(slot);
        if amount <= 0 {
            return SlotState::Idle;
        }
        let Some(key) = self.requests[slot].key() else {
            return SlotState::Idle;
        };
        let plan_id = net.begin_calculation(key, amount);
        SlotState::Plan { plan_id }
    }

    fn handle_plan(&mut self, slot: usize, plan_id: u64, net: &mut dyn NetworkAdapter) -> SlotState {
        match net.poll_calculation(plan_id) {
            PlanPoll::Pending => SlotState::Plan { plan_id },
            PlanPoll::Cancelled | PlanPoll::Failed => SlotState::Idle,
            PlanPoll::Ready(plan) => {
                if !plan.missing_items.is_empty() {
                    return SlotState::Missing {
                        simulated_plan: None,
                    };
                }
                match net.submit_job(&plan) {
                    SubmitResult::Submitted { link_id } => {
                        self.storage[slot].total_amount = plan.final_output;
                        SlotState::Link { link_id }
                    }
                    SubmitResult::Failed(err) if err.is_cpu_error() => SlotState::Cpu {
                        simulated_plan: None,
                    },
                    SubmitResult::Failed(_) => SlotState::Idle,
                }
            }
        }
    }

    fn handle_blocking(
        &mut self,
        slot: usize,
        simulated_plan: Option<u64>,
        is_missing: bool,
        net: &mut dyn NetworkAdapter,
    ) -> SlotState {
        if let Some(plan_id) = simulated_plan {
            return self.handle_plan(slot, plan_id, net);
        }
        let idle_next = self.handle_idle(slot);
        if matches!(idle_next, SlotState::Idle | SlotState::Export) {
            return SlotState::Idle;
        }
        let req_next = self.handle_request(slot, net);
        match req_next {
            SlotState::Idle => SlotState::Idle,
            SlotState::Plan { plan_id } => {
                if is_missing {
                    SlotState::Missing {
                        simulated_plan: Some(plan_id),
                    }
                } else {
                    SlotState::Cpu {
                        simulated_plan: Some(plan_id),
                    }
                }
            }
            other => other,
        }
    }

    fn handle_export(&mut self, slot: usize, net: &mut dyn NetworkAdapter) -> SlotState {
        let Some(key) = self.storage[slot].buffer_key.clone() else {
            return SlotState::Idle;
        };
        let to_export = self.storage[slot].get_buffer_amount();
        let inserted = net.powered_insert(&key, to_export).clamp(0, to_export.max(0));
        if self.storage[slot].compute_exported(inserted) {
            return SlotState::Export;
        }
        if inserted > 0 {
            SlotState::Request
        } else {
            SlotState::Idle
        }
    }

    /// True if requester name or any configured slot matches a case-insensitive search query.
    pub fn matches_query(&self, query: &str) -> bool {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return true;
        }
        if self.terminal_name().to_ascii_lowercase().contains(&q) {
            return true;
        }
        self.requests.iter().any(|r| {
            r.key()
                .is_some_and(|k| k.to_ascii_lowercase().contains(&q))
        })
    }

    /// Concise single-block status report for chat/command feedback.
    pub fn summary_line(&self) -> String {
        let active_slots = self
            .states
            .iter()
            .filter(|s| s.status().translate_to_client() != RequestStatus::Idle)
            .count();
        let configured = self.requests.iter().filter(|r| r.key().is_some()).count();
        format!(
            "{} @ ({}, {}, {}) [{} | {}]: {}/{} configured, {} active, tick={}",
            self.terminal_name(),
            self.pos[0],
            self.pos[1],
            self.pos[2],
            self.facing.as_str(),
            if self.is_active() { "active" } else { "idle" },
            configured,
            self.requests.len(),
            active_slots,
            self.tick_rate.as_str()
        )
    }
}

/// Terminal grouping and registry for all placed ME Requesters in a world.
#[derive(Clone, Debug, Default)]
pub struct RequesterRegistry {
    entries: BTreeMap<(String, [i32; 3]), Requester>,
}

impl RequesterRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, requester: Requester) {
        self.entries
            .insert((requester.dimension.clone(), requester.pos), requester);
    }

    pub fn remove(&mut self, dimension: &str, pos: [i32; 3]) -> Option<Requester> {
        self.entries.remove(&(dimension.to_string(), pos))
    }

    pub fn get(&self, dimension: &str, pos: [i32; 3]) -> Option<&Requester> {
        self.entries.get(&(dimension.to_string(), pos))
    }

    pub fn get_mut(&mut self, dimension: &str, pos: [i32; 3]) -> Option<&mut Requester> {
        self.entries.get_mut(&(dimension.to_string(), pos))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Requester> {
        self.entries.values()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Requester> {
        self.entries.values_mut()
    }

    /// Returns requesters grouped by `terminal_name()`, sorted within each group by `sort_value()`.
    pub fn grouped(&self, query: &str) -> BTreeMap<String, Vec<&Requester>> {
        let mut groups: BTreeMap<String, Vec<&Requester>> = BTreeMap::new();
        for req in self.entries.values() {
            if req.matches_query(query) {
                groups
                    .entry(req.terminal_name().to_string())
                    .or_default()
                    .push(req);
            }
        }
        for list in groups.values_mut() {
            list.sort_by_key(|r| (r.sort_value(), r.dimension.as_str(), r.pos));
        }
        groups
    }

    /// Deterministic line-based serialization format (no external serde dependency).
    pub fn encode(&self) -> String {
        let mut out = String::from("merequester_v1\n");
        for r in self.entries.values() {
            let name = escape_field(r.custom_name.as_deref().unwrap_or(""));
            out.push_str(&format!(
                "R\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                escape_field(&r.dimension),
                r.pos[0],
                r.pos[1],
                r.pos[2],
                name,
                r.facing.as_str(),
                r.spin,
                u8::from(r.online),
                u8::from(r.has_channel),
                r.requests.len()
            ));
            for (i, req) in r.requests.iter().enumerate() {
                let st = &r.storage[i];
                let key = escape_field(req.key().unwrap_or(""));
                let bkey = escape_field(st.buffer_key.as_deref().unwrap_or(""));
                out.push_str(&format!(
                    "S\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                    i,
                    u8::from(req.state()),
                    key,
                    req.amount(),
                    req.batch(),
                    bkey,
                    st.buffer_amount,
                    st.pending_amount,
                    st.known_amount,
                    st.total_amount
                ));
            }
        }
        out
    }

    /// Decodes output produced by [`Self::encode`].
    pub fn decode(data: &str, config: &Config) -> Self {
        let mut reg = Self::new();
        let mut lines = data.lines();
        if lines.next() != Some("merequester_v1") {
            return reg;
        }
        let mut current: Option<Requester> = None;
        for line in lines {
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.as_slice() {
                ["R", dim, x, y, z, name, facing, spin, online, chan, slots] => {
                    if let Some(r) = current.take() {
                        reg.insert(r);
                    }
                    let (Ok(x), Ok(y), Ok(z), Ok(spin), Ok(slots)) = (
                        x.parse::<i32>(),
                        y.parse::<i32>(),
                        z.parse::<i32>(),
                        spin.parse::<u8>(),
                        slots.parse::<usize>(),
                    ) else {
                        continue;
                    };
                    let mut cfg = config.validated();
                    cfg.requests = slots.clamp(MIN_REQUEST_SLOTS, MAX_REQUEST_SLOTS);
                    let mut r = Requester::new(unescape_field(dim), [x, y, z], &cfg);
                    let cname = unescape_field(name);
                    if !cname.is_empty() {
                        r.custom_name = Some(cname);
                    }
                    if let Some(f) = Facing::parse(facing) {
                        r.set_orientation(f, spin);
                    }
                    r.online = *online != "0";
                    r.has_channel = *chan != "0";
                    current = Some(r);
                }
                ["S", idx, state, key, amount, batch, bkey, bamt, pamt, kamt, tamt] => {
                    let Some(r) = current.as_mut() else { continue };
                    let Ok(i) = idx.parse::<usize>() else {
                        continue;
                    };
                    if i >= r.requests.len() {
                        continue;
                    }
                    let (Ok(amount), Ok(batch), Ok(bamt), Ok(pamt), Ok(kamt), Ok(tamt)) = (
                        amount.parse::<i64>(),
                        batch.parse::<i64>(),
                        bamt.parse::<i64>(),
                        pamt.parse::<i64>(),
                        kamt.parse::<i64>(),
                        tamt.parse::<i64>(),
                    ) else {
                        continue;
                    };
                    let k = unescape_field(key);
                    let key_opt = (!k.is_empty()).then_some(k);
                    let _ = r.configure_slot(i, *state != "0", key_opt, amount, batch);
                    let bk = unescape_field(bkey);
                    r.storage[i] = StorageSlot {
                        buffer_key: (!bk.is_empty()).then_some(bk),
                        buffer_amount: bamt,
                        pending_amount: pamt,
                        known_amount: kamt,
                        total_amount: tamt,
                    };
                }
                _ => {}
            }
        }
        if let Some(r) = current.take() {
            reg.insert(r);
        }
        reg
    }
}

fn escape_field(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn unescape_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Local deterministic standalone backend implementing [`NetworkAdapter`] when AE2 is absent.
/// Tracks virtual stock counts and immediately resolves calculations with either `Missing`
/// (when no crafting pattern is registered) or a simulated crafting job completion.
#[derive(Clone, Debug, Default)]
pub struct StandaloneNetwork {
    next_id: u64,
    pub stock: BTreeMap<String, i64>,
    pub patterns: BTreeMap<String, bool>,
    pub cpu_error: Option<SubmitError>,
    pub plans: BTreeMap<u64, PlanPoll>,
    pub links: BTreeMap<u64, LinkPoll>,
    pub insert_limit: Option<i64>,
}

impl StandaloneNetwork {
    pub fn new() -> Self {
        Self::default()
    }

    fn alloc_id(&mut self) -> u64 {
        self.next_id = self.next_id.saturating_add(1);
        self.next_id
    }
}

impl NetworkAdapter for StandaloneNetwork {
    fn begin_calculation(&mut self, key: &str, amount: i64) -> u64 {
        let id = self.alloc_id();
        let has_pattern = self.patterns.get(key).copied().unwrap_or(false);
        let plan = if has_pattern {
            CraftingPlan {
                key: key.to_string(),
                final_output: amount,
                missing_items: Vec::new(),
            }
        } else {
            CraftingPlan {
                key: key.to_string(),
                final_output: amount,
                missing_items: vec![(key.to_string(), amount)],
            }
        };
        self.plans.insert(id, PlanPoll::Ready(plan));
        id
    }

    fn poll_calculation(&mut self, plan_id: u64) -> PlanPoll {
        self.plans
            .get(&plan_id)
            .cloned()
            .unwrap_or(PlanPoll::Cancelled)
    }

    fn submit_job(&mut self, _plan: &CraftingPlan) -> SubmitResult {
        if let Some(err) = self.cpu_error {
            return SubmitResult::Failed(err);
        }
        let id = self.alloc_id();
        self.links.insert(id, LinkPoll::Running);
        SubmitResult::Submitted { link_id: id }
    }

    fn poll_link(&mut self, link_id: u64) -> LinkPoll {
        self.links.get(&link_id).copied().unwrap_or(LinkPoll::Canceled)
    }

    fn powered_insert(&mut self, key: &str, amount: i64) -> i64 {
        let cap = self.insert_limit.unwrap_or(amount).max(0);
        let inserted = amount.max(0).min(cap);
        *self.stock.entry(key.to_string()).or_insert(0) += inserted;
        inserted
    }

    fn stored_amount(&self, key: &str) -> i64 {
        self.stock.get(key).copied().unwrap_or(0)
    }
}
