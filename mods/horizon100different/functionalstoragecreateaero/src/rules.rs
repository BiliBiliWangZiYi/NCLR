//! Pure domain rules for Functional Storage Create & Aero (zero Horizon types; unit-tested in `tests/logic`).
//!
//! Mirrors the exact math, slot validation, hit resolution, mixin gating, and Sable assembly link
//! tracking from `functionalstoragecreateaero-1.0.0.jar` (MIT).

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "functionalstoragecreateaero";

/// Mounted item storage registry identifier matching upstream `DRAWER_STORAGE_TYPE`.
pub const DRAWER_STORAGE_TYPE_ID: &str = "functionalstoragecreateaero:functional_drawer";

/// Mounted fluid storage registry identifier matching upstream `FLUID_DRAWER_STORAGE_TYPE`.
pub const FLUID_DRAWER_STORAGE_TYPE_ID: &str = "functionalstoragecreateaero:functional_fluid_drawer";

/// AABB inflation margin applied by `DrawerHitResolver.resolve`.
pub const HIT_AABB_INFLATE: f64 = 0.01;

/// Raytrace reach used by `DrawerHitResolver.raytrace`.
pub const RAYTRACE_DISTANCE: f64 = 32.0;

/// Ray extension past block hit used by `TitaniumClientMixin`.
pub const HIGHLIGHT_RAY_EXTEND: f64 = 2.0;

/// Minimum squared camera-to-hit distance before skipping sublevel outline raycast.
pub const HIGHLIGHT_MIN_DIST_SQR: f64 = 1.0e-8;

/// Alpha of the sublevel per-slot highlight outline rendered by `TitaniumClientMixin`.
pub const HIGHLIGHT_ALPHA: f32 = 0.5;

/// Base unit capacity for a 2-tier (simple) compacting drawer before multiplier scaling.
pub const COMPACTING_TWO_TIER_BASE: f64 = 576.0;

/// Base unit capacity for a 3-tier compacting drawer before multiplier scaling.
pub const COMPACTING_THREE_TIER_BASE: f64 = 5184.0;

/// Exact 44 Functional Storage drawer blocks removed from `c:relocation_not_supported`.
pub const RELOCATABLE_DRAWERS: [&str; 44] = [
    "functionalstorage:oak_4",
    "functionalstorage:spruce_4",
    "functionalstorage:birch_4",
    "functionalstorage:jungle_4",
    "functionalstorage:acacia_4",
    "functionalstorage:dark_oak_4",
    "functionalstorage:crimson_4",
    "functionalstorage:warped_4",
    "functionalstorage:mangrove_4",
    "functionalstorage:cherry_4",
    "functionalstorage:framed_4",
    "functionalstorage:oak_2",
    "functionalstorage:spruce_2",
    "functionalstorage:birch_2",
    "functionalstorage:jungle_2",
    "functionalstorage:acacia_2",
    "functionalstorage:dark_oak_2",
    "functionalstorage:crimson_2",
    "functionalstorage:warped_2",
    "functionalstorage:mangrove_2",
    "functionalstorage:cherry_2",
    "functionalstorage:framed_2",
    "functionalstorage:oak_1",
    "functionalstorage:spruce_1",
    "functionalstorage:birch_1",
    "functionalstorage:jungle_1",
    "functionalstorage:acacia_1",
    "functionalstorage:dark_oak_1",
    "functionalstorage:crimson_1",
    "functionalstorage:warped_1",
    "functionalstorage:mangrove_1",
    "functionalstorage:cherry_1",
    "functionalstorage:framed_1",
    "functionalstorage:compacting_drawer",
    "functionalstorage:compacting_framed_drawer",
    "functionalstorage:fluid_1",
    "functionalstorage:fluid_2",
    "functionalstorage:fluid_4",
    "functionalstorage:framed_fluid_1",
    "functionalstorage:framed_fluid_2",
    "functionalstorage:framed_fluid_4",
    "functionalstorage:ender_drawer",
    "functionalstorage:simple_compacting_drawer",
    "functionalstorage:framed_simple_compacting_drawer",
];

/// Fluid drawer block IDs supported by `FunctionalFluidDrawerMountedStorageType`.
pub const FLUID_DRAWERS: [&str; 6] = [
    "functionalstorage:fluid_1",
    "functionalstorage:fluid_2",
    "functionalstorage:fluid_4",
    "functionalstorage:framed_fluid_1",
    "functionalstorage:framed_fluid_2",
    "functionalstorage:framed_fluid_4",
];

/// Check whether a namespaced identifier uses valid Horizon characters.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Returns true if `block_id` is one of the 44 drawers removed from `c:relocation_not_supported`.
pub fn is_relocatable_drawer(block_id: &str) -> bool {
    RELOCATABLE_DRAWERS.contains(&block_id)
}

/// Returns true if `block_id` is a fluid drawer block.
pub fn is_mountable_fluid_drawer(block_id: &str) -> bool {
    FLUID_DRAWERS.contains(&block_id)
}

/// Returns true if `block_id` can be mounted as an item drawer (`EnderDrawerTile` is excluded upstream).
pub fn is_mountable_item_drawer(block_id: &str, is_ender: bool) -> bool {
    if is_ender || block_id == "functionalstorage:ender_drawer" {
        return false;
    }
    is_relocatable_drawer(block_id) && !is_mountable_fluid_drawer(block_id)
}

/// Mirrors `FunctionalStorageCreateAeroMixinPlugin.shouldApplyMixin`:
/// Sable-specific mixins load only when `sable` is present; core mixins always apply.
pub fn should_apply_sable_compat(sable_loaded: bool, mixin_class_name: &str) -> bool {
    let requires_sable = mixin_class_name.ends_with("TitaniumLocatorMixin")
        || mixin_class_name.ends_with("TitaniumClientMixin")
        || mixin_class_name.ends_with("SableAssemblyMixin")
        || mixin_class_name.ends_with("StorageControllerAssemblyMixin");
    if requires_sable {
        sable_loaded
    } else {
        true
    }
}

/// Exact port of `FunctionalDrawerMountedStorage.clampToInt(double)`.
pub fn clamp_f64_to_i32(value: f64) -> i32 {
    if value <= 0.0 || value.is_nan() {
        0
    } else if value >= i32::MAX as f64 {
        i32::MAX
    } else {
        value as i32
    }
}

/// Exact port of `FunctionalDrawerMountedStorage.clampToInt(long)`.
pub fn clamp_i64_to_i32(value: i64) -> i32 {
    if value <= 0 {
        0
    } else if value >= i32::MAX as i64 {
        i32::MAX
    } else {
        value as i32
    }
}

/// Pure-Rust representation of an item stack used in drawer storage simulation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemStackData {
    pub id: String,
    pub count: i32,
    pub max_stack_size: i32,
    /// Canonical component signature (`""` for plain items); mirrors `isSameItemSameComponents`.
    pub components: String,
}

impl ItemStackData {
    /// An empty stack sentinel.
    pub fn empty() -> Self {
        Self {
            id: String::new(),
            count: 0,
            max_stack_size: 64,
            components: String::new(),
        }
    }

    /// Construct a plain item stack with default max stack size 64.
    pub fn new(id: impl Into<String>, count: i32) -> Self {
        Self::with_max_and_components(id, count, 64, "")
    }

    /// Construct an item stack with explicit max stack size and component signature.
    pub fn with_max_and_components(
        id: impl Into<String>,
        count: i32,
        max_stack_size: i32,
        components: impl Into<String>,
    ) -> Self {
        let id = id.into();
        let components = components.into();
        if count <= 0 || id.is_empty() {
            Self::empty()
        } else {
            Self {
                id,
                count,
                max_stack_size: max_stack_size.max(1),
                components,
            }
        }
    }

    /// True if this stack represents no item.
    pub fn is_empty(&self) -> bool {
        self.id.is_empty() || self.count <= 0
    }

    /// Returns a normalized single-item prototype copy (matching upstream `normalized`).
    pub fn normalized(&self) -> Self {
        if self.is_empty() {
            Self::empty()
        } else {
            Self {
                id: self.id.clone(),
                count: 1,
                max_stack_size: self.max_stack_size,
                components: self.components.clone(),
            }
        }
    }

    /// Copy with a new count (returns empty if `count <= 0` or self is empty).
    pub fn copy_with_count(&self, count: i32) -> Self {
        if self.is_empty() || count <= 0 {
            Self::empty()
        } else {
            Self {
                id: self.id.clone(),
                count,
                max_stack_size: self.max_stack_size,
                components: self.components.clone(),
            }
        }
    }

    /// Exact match on item id and components (mirrors `ItemStack.isSameItemSameComponents`).
    pub fn same_item_same_components(&self, other: &Self) -> bool {
        !self.is_empty()
            && !other.is_empty()
            && self.id == other.id
            && self.components == other.components
    }
}

/// Pure-Rust port of `FunctionalDrawerMountedStorage` (BigInventory & CompactingInventory modes).
#[derive(Clone, Debug, PartialEq)]
pub struct MountedDrawerStorage {
    items: Vec<ItemStackData>,
    amounts: Vec<i32>,
    needed: Vec<i32>,
    parent: ItemStackData,
    multiplier: f32,
    compacting: bool,
    voided: bool,
    locked: bool,
    creative: bool,
    dirty: bool,
}

impl MountedDrawerStorage {
    /// Construct from a `BigInventoryHandler` snapshot.
    pub fn new_big(
        items: Vec<ItemStackData>,
        amounts: Vec<i32>,
        multiplier: f32,
        voided: bool,
        locked: bool,
        creative: bool,
    ) -> Self {
        let len = items.len();
        let norm_items: Vec<ItemStackData> = items.into_iter().map(|s| s.normalized()).collect();
        let mut norm_amounts = Vec::with_capacity(len);
        for i in 0..len {
            norm_amounts.push(amounts.get(i).copied().unwrap_or(0).max(0));
        }
        Self {
            items: norm_items,
            amounts: norm_amounts,
            needed: vec![1; len],
            parent: ItemStackData::empty(),
            multiplier,
            compacting: false,
            voided,
            locked,
            creative,
            dirty: false,
        }
    }

    /// Construct from a `CompactingInventoryHandler` snapshot.
    #[allow(clippy::too_many_arguments)]
    pub fn new_compacting(
        items: Vec<ItemStackData>,
        amount: i32,
        needed: Vec<i32>,
        parent: ItemStackData,
        multiplier: f32,
        voided: bool,
        locked: bool,
        creative: bool,
    ) -> Self {
        let len = items.len();
        let norm_items: Vec<ItemStackData> = items.into_iter().map(|s| s.normalized()).collect();
        let mut norm_needed = Vec::with_capacity(len);
        for i in 0..len {
            norm_needed.push(needed.get(i).copied().unwrap_or(1).max(1));
        }
        Self {
            items: norm_items,
            amounts: vec![amount.max(0)],
            needed: norm_needed,
            parent: parent.normalized(),
            multiplier,
            compacting: true,
            voided,
            locked,
            creative,
            dirty: false,
        }
    }

    pub fn is_compacting(&self) -> bool {
        self.compacting
    }

    pub fn is_voided(&self) -> bool {
        self.voided
    }

    pub fn is_locked(&self) -> bool {
        self.locked
    }

    pub fn is_creative(&self) -> bool {
        self.creative
    }

    pub fn parent(&self) -> &ItemStackData {
        &self.parent
    }

    pub fn multiplier(&self) -> f32 {
        self.multiplier
    }

    /// Total slot count including the trailing virtual void slot when `voided` is true.
    pub fn slot_count(&self) -> usize {
        self.items.len() + usize::from(self.voided)
    }

    pub fn is_physical_slot(&self, slot: usize) -> bool {
        slot < self.items.len()
    }

    pub fn is_void_slot(&self, slot: usize) -> bool {
        self.voided && slot == self.items.len()
    }

    pub fn is_compacting_setup(&self) -> bool {
        self.items.iter().any(|s| !s.is_empty())
    }

    pub fn compacting_amount(&self) -> i32 {
        self.amounts.first().copied().unwrap_or(0)
    }

    fn set_compacting_amount(&mut self, value: i32) {
        let clamped = value.max(0);
        if self.amounts.is_empty() {
            self.amounts.push(clamped);
        } else {
            self.amounts[0] = clamped;
        }
    }

    pub fn compacting_needed(&self, slot: usize) -> i32 {
        self.needed.get(slot).copied().unwrap_or(1).max(1)
    }

    /// Exact port of `bigSlotLimit(maxStackSize)`.
    pub fn big_slot_limit(&self, max_stack_size: i32) -> i32 {
        clamp_f64_to_i32(((self.multiplier * max_stack_size as f32) as f64).floor())
    }

    /// Exact port of `compactingTotalCapacity()`.
    pub fn compacting_total_capacity(&self) -> f64 {
        let non_empty = self.items.iter().filter(|s| !s.is_empty()).count();
        let base = if non_empty == 2 {
            COMPACTING_TWO_TIER_BASE
        } else {
            COMPACTING_THREE_TIER_BASE
        };
        base * self.multiplier as f64
    }

    /// Exact port of `getSlotLimit(slot)`.
    pub fn slot_limit(&self, slot: usize) -> i32 {
        if self.creative || self.is_void_slot(slot) {
            return i32::MAX;
        }
        if !self.is_physical_slot(slot) {
            return 0;
        }
        if self.compacting {
            let needed = self.compacting_needed(slot) as f64;
            clamp_f64_to_i32((self.compacting_total_capacity() / needed).floor())
        } else {
            let item = &self.items[slot];
            let max_stack = if item.is_empty() {
                64
            } else {
                item.max_stack_size
            };
            self.big_slot_limit(max_stack)
        }
    }

    /// Exact port of `getStackInSlot(slot)`.
    ///
    /// Upstream returns `Integer.MAX_VALUE` as the count when `creative` is true
    /// (for any non-empty physical slot), regardless of the stored internal amount.
    pub fn stack_in_slot(&self, slot: usize) -> ItemStackData {
        if !self.is_physical_slot(slot) || self.items[slot].is_empty() {
            return ItemStackData::empty();
        }
        let count = if self.creative {
            i32::MAX
        } else if self.compacting {
            self.compacting_amount() / self.compacting_needed(slot)
        } else {
            self.amounts[slot]
        };
        if count <= 0 {
            return ItemStackData::empty();
        }
        self.items[slot].copy_with_count(count)
    }

    /// Raw internal stored amount for a physical slot (before creative `i32::MAX` display).
    pub fn stored_amount(&self, slot: usize) -> i32 {
        if !self.is_physical_slot(slot) {
            return 0;
        }
        if self.compacting {
            self.compacting_amount()
        } else {
            self.amounts[slot]
        }
    }

    fn is_void_valid(&self, stack: &ItemStackData) -> bool {
        self.items
            .iter()
            .any(|existing| existing.same_item_same_components(stack))
    }

    /// Exact port of `isItemValid(slot, stack)`.
    pub fn is_item_valid(&self, slot: usize, stack: &ItemStackData, denylisted: bool) -> bool {
        if stack.is_empty() || denylisted {
            return false;
        }
        if self.is_void_slot(slot) {
            return self.is_void_valid(stack);
        }
        self.is_physical_slot(slot) && (!self.compacting || self.is_compacting_setup())
    }

    fn matches_slot(&self, slot: usize, stack: &ItemStackData) -> bool {
        let existing = &self.items[slot];
        if self.compacting {
            existing.same_item_same_components(stack)
        } else if existing.is_empty() {
            !self.locked
        } else {
            existing.same_item_same_components(stack)
        }
    }

    /// Exact port of `insertItem(slot, stack, simulate)`. Returns the leftover remainder.
    ///
    /// Matches upstream bytecode:
    /// 1. Empty or denylisted stacks are returned unchanged.
    /// 2. Void slot matching an existing item, OR creative drawer already holding that item
    ///    in any slot, discards the input and returns empty without dirtying.
    /// 3. Non-physical slots or `matches_slot` mismatches return the input unchanged.
    /// 4. Otherwise delegates to `insert_compacting` or `insert_big` (even when `creative`
    ///    is true and the slot is not yet populated with that item).
    pub fn insert(
        &mut self,
        slot: usize,
        stack: &ItemStackData,
        simulate: bool,
        denylisted: bool,
    ) -> ItemStackData {
        if stack.is_empty() || denylisted {
            return stack.clone();
        }
        if (self.is_void_slot(slot) && self.is_void_valid(stack))
            || (self.creative && self.is_void_valid(stack))
        {
            return ItemStackData::empty();
        }
        if !self.is_physical_slot(slot) || !self.matches_slot(slot, stack) {
            return stack.clone();
        }
        if self.compacting {
            self.insert_compacting(slot, stack, simulate)
        } else {
            self.insert_big(slot, stack, simulate)
        }
    }

    fn insert_big(
        &mut self,
        slot: usize,
        stack: &ItemStackData,
        simulate: bool,
    ) -> ItemStackData {
        let current = self.amounts[slot];
        let limit = self.big_slot_limit(stack.max_stack_size);
        let insertable = (limit - current).max(0).min(stack.count);
        if !simulate && insertable > 0 {
            if self.items[slot].is_empty() {
                self.items[slot] = stack.normalized();
            }
            self.amounts[slot] = current + insertable;
            self.dirty = true;
        }
        if insertable == stack.count || self.voided {
            ItemStackData::empty()
        } else {
            stack.copy_with_count(stack.count - insertable)
        }
    }

    fn insert_compacting(
        &mut self,
        slot: usize,
        stack: &ItemStackData,
        simulate: bool,
    ) -> ItemStackData {
        let needed = self.compacting_needed(slot) as i64;
        let current = self.compacting_amount() as i64;
        let total_cap = self.compacting_total_capacity().floor() as i64;
        let space_units = (total_cap - current).max(0);
        let accepted_items = (space_units / needed).min(stack.count as i64);
        let accepted_units = accepted_items * needed;
        if !simulate && accepted_units > 0 {
            self.set_compacting_amount(clamp_i64_to_i32(current + accepted_units));
            self.dirty = true;
        }
        let accepted_i32 = accepted_items as i32;
        if accepted_i32 == stack.count || self.voided {
            ItemStackData::empty()
        } else {
            stack.copy_with_count(stack.count - accepted_i32)
        }
    }

    /// Exact port of `extractItem(slot, maxExtract, simulate)`.
    pub fn extract(&mut self, slot: usize, max_extract: i32, simulate: bool) -> ItemStackData {
        if !self.is_physical_slot(slot) || max_extract <= 0 || self.items[slot].is_empty() {
            return ItemStackData::empty();
        }
        if self.compacting {
            self.extract_compacting(slot, max_extract, simulate)
        } else {
            self.extract_big(slot, max_extract, simulate)
        }
    }

    fn extract_big(&mut self, slot: usize, max_extract: i32, simulate: bool) -> ItemStackData {
        let current = self.amounts[slot];
        let extracted = max_extract.min(current).min(self.slot_limit(slot));
        if extracted <= 0 {
            return ItemStackData::empty();
        }
        let result = self.items[slot].copy_with_count(extracted);
        if !simulate && !self.creative {
            let next = current - extracted;
            self.amounts[slot] = next;
            if next == 0 && !self.locked {
                self.items[slot] = ItemStackData::empty();
            }
            self.dirty = true;
        }
        result
    }

    fn extract_compacting(
        &mut self,
        slot: usize,
        max_extract: i32,
        simulate: bool,
    ) -> ItemStackData {
        let needed = self.compacting_needed(slot);
        let available = self.compacting_amount() / needed;
        let extracted = max_extract.min(available).min(self.slot_limit(slot));
        if extracted <= 0 {
            return ItemStackData::empty();
        }
        let result = self.items[slot].copy_with_count(extracted);
        if !simulate && !self.creative {
            let next = self.compacting_amount() - extracted * needed;
            self.set_compacting_amount(next);
            if self.compacting_amount() == 0 && !self.locked {
                for i in 0..self.items.len() {
                    self.items[i] = ItemStackData::empty();
                    self.needed[i] = 1;
                }
            }
            self.dirty = true;
        }
        result
    }

    /// Exact port of `setStackInSlot(slot, stack)` (including `setBigStack` / `setCompactingStack`).
    ///
    /// Upstream guards non-empty writes with `matchesSlot(slot, stack)`, clamps big amounts
    /// with `bigSlotLimit(maxStackSize)`, and always marks `dirty = true` for physical slots.
    pub fn set_stack_in_slot(&mut self, slot: usize, stack: ItemStackData) {
        if !self.is_physical_slot(slot) {
            return;
        }
        if self.compacting {
            if stack.is_empty() {
                self.set_compacting_amount(0);
                if !self.locked {
                    for i in 0..self.items.len() {
                        self.items[i] = ItemStackData::empty();
                        self.needed[i] = 1;
                    }
                }
            } else if self.matches_slot(slot, &stack) {
                let needed = self.compacting_needed(slot) as i64;
                let total_cap = self.compacting_total_capacity().floor() as i64;
                let next = (stack.count as i64 * needed).min(total_cap);
                self.set_compacting_amount(clamp_i64_to_i32(next));
            }
        } else if stack.is_empty() {
            self.amounts[slot] = 0;
            if !self.locked {
                self.items[slot] = ItemStackData::empty();
            }
        } else if self.matches_slot(slot, &stack) {
            self.items[slot] = stack.normalized();
            let limit = self.big_slot_limit(stack.max_stack_size);
            self.amounts[slot] = stack.count.min(limit);
        }
        self.dirty = true;
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn mark_clean(&mut self) {
        self.dirty = false;
    }
}

/// Pure-Rust representation of a fluid stack used in fluid drawer storage simulation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FluidStackData {
    pub id: String,
    pub amount: i32,
    pub components: String,
}

impl FluidStackData {
    pub fn empty() -> Self {
        Self {
            id: String::new(),
            amount: 0,
            components: String::new(),
        }
    }

    pub fn new(id: impl Into<String>, amount: i32) -> Self {
        Self::with_components(id, amount, "")
    }

    pub fn with_components(
        id: impl Into<String>,
        amount: i32,
        components: impl Into<String>,
    ) -> Self {
        let id = id.into();
        let components = components.into();
        if amount <= 0 || id.is_empty() {
            Self::empty()
        } else {
            Self {
                id,
                amount,
                components,
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.id.is_empty() || self.amount <= 0
    }

    pub fn normalized(&self) -> Self {
        if self.is_empty() {
            Self::empty()
        } else {
            Self {
                id: self.id.clone(),
                amount: 1,
                components: self.components.clone(),
            }
        }
    }

    pub fn copy_with_amount(&self, amount: i32) -> Self {
        if self.is_empty() || amount <= 0 {
            Self::empty()
        } else {
            Self {
                id: self.id.clone(),
                amount,
                components: self.components.clone(),
            }
        }
    }

    pub fn same_fluid_same_components(&self, other: &Self) -> bool {
        !self.is_empty()
            && !other.is_empty()
            && self.id == other.id
            && self.components == other.components
    }
}

/// Pure-Rust port of `FunctionalFluidDrawerMountedStorage`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MountedFluidDrawerStorage {
    fluids: Vec<FluidStackData>,
    amounts: Vec<i32>,
    filters: Vec<FluidStackData>,
    capacity: i32,
    voided: bool,
    locked: bool,
    creative: bool,
    dirty: bool,
}

impl MountedFluidDrawerStorage {
    pub fn new(
        fluids: Vec<FluidStackData>,
        amounts: Vec<i32>,
        filters: Vec<FluidStackData>,
        capacity: i32,
        voided: bool,
        locked: bool,
        creative: bool,
    ) -> Self {
        let len = fluids.len();
        let norm_fluids: Vec<FluidStackData> = fluids.into_iter().map(|f| f.normalized()).collect();
        let mut norm_amounts = Vec::with_capacity(len);
        let mut norm_filters = Vec::with_capacity(len);
        for i in 0..len {
            norm_amounts.push(amounts.get(i).copied().unwrap_or(0).max(0));
            norm_filters.push(
                filters
                    .get(i)
                    .map(|f| f.normalized())
                    .unwrap_or_else(FluidStackData::empty),
            );
        }
        Self {
            fluids: norm_fluids,
            amounts: norm_amounts,
            filters: norm_filters,
            capacity: capacity.max(0),
            voided,
            locked,
            creative,
            dirty: false,
        }
    }

    pub fn tanks(&self) -> usize {
        self.fluids.len()
    }

    fn valid_tank(&self, tank: usize) -> bool {
        tank < self.fluids.len()
    }

    pub fn is_voided(&self) -> bool {
        self.voided
    }

    pub fn is_locked(&self) -> bool {
        self.locked
    }

    pub fn is_creative(&self) -> bool {
        self.creative
    }

    pub fn capacity(&self) -> i32 {
        self.capacity
    }

    /// Raw internal stored amount for a tank (before creative `i32::MAX` display).
    pub fn stored_amount(&self, tank: usize) -> i32 {
        if self.valid_tank(tank) {
            self.amounts[tank]
        } else {
            0
        }
    }

    /// Configured filter fluid for a tank, if valid.
    pub fn filter_in_tank(&self, tank: usize) -> FluidStackData {
        if self.valid_tank(tank) {
            self.filters[tank].clone()
        } else {
            FluidStackData::empty()
        }
    }

    /// Exact port of `getFluidInTank(tank)`.
    ///
    /// Upstream returns `Integer.MAX_VALUE` as the amount for non-empty creative tanks.
    pub fn fluid_in_tank(&self, tank: usize) -> FluidStackData {
        if !self.valid_tank(tank) || self.fluids[tank].is_empty() {
            FluidStackData::empty()
        } else {
            let amount = if self.creative {
                i32::MAX
            } else {
                self.amounts[tank]
            };
            self.fluids[tank].copy_with_amount(amount)
        }
    }

    /// Exact port of `getTankCapacity(tank)`.
    pub fn tank_capacity(&self, tank: usize) -> i32 {
        if !self.valid_tank(tank) {
            0
        } else if self.creative {
            i32::MAX
        } else {
            self.capacity
        }
    }

    /// Exact port of `isFluidValid(tank, fluid)`.
    pub fn is_fluid_valid(&self, tank: usize, fluid: &FluidStackData, denylisted: bool) -> bool {
        if !self.valid_tank(tank) || fluid.is_empty() || denylisted {
            return false;
        }
        if self.locked {
            let filter = &self.filters[tank];
            !filter.is_empty() && filter.same_fluid_same_components(fluid)
        } else {
            true
        }
    }

    /// Exact port of `fillTank(tank, resource, action)`.
    pub fn fill_tank(
        &mut self,
        tank: usize,
        resource: &FluidStackData,
        simulate: bool,
        denylisted: bool,
    ) -> i32 {
        if !self.is_fluid_valid(tank, resource, denylisted) {
            return 0;
        }
        if !self.fluids[tank].is_empty()
            && !self.fluids[tank].same_fluid_same_components(resource)
        {
            return 0;
        }
        let mut accepted = if self.creative {
            resource.amount
        } else {
            (self.capacity - self.amounts[tank])
                .max(0)
                .min(resource.amount)
        };
        if self.voided && (!self.fluids[tank].is_empty() || self.locked) {
            accepted = resource.amount;
        }
        if !simulate && accepted > 0 {
            if self.fluids[tank].is_empty() {
                self.fluids[tank] = resource.normalized();
                if self.creative {
                    self.amounts[tank] = 1;
                }
            }
            if !self.creative {
                self.amounts[tank] = self.capacity.min(self.amounts[tank].saturating_add(accepted));
            }
            self.dirty = true;
        }
        accepted
    }

    /// Exact port of `fill(resource, action)`: two-pass single-tank fill.
    ///
    /// Pass 1 finds the first non-empty tank holding the same fluid & components and returns
    /// `fill_tank` for that tank alone. Pass 2 finds the first empty valid tank and returns
    /// `fill_tank` for that tank alone. Returns 0 if no tank matches.
    pub fn fill(&mut self, resource: &FluidStackData, simulate: bool, denylisted: bool) -> i32 {
        if resource.is_empty() || denylisted {
            return 0;
        }
        for tank in 0..self.tanks() {
            if !self.fluids[tank].is_empty()
                && self.fluids[tank].same_fluid_same_components(resource)
            {
                return self.fill_tank(tank, resource, simulate, false);
            }
        }
        for tank in 0..self.tanks() {
            if self.fluids[tank].is_empty() && self.is_fluid_valid(tank, resource, false) {
                return self.fill_tank(tank, resource, simulate, false);
            }
        }
        0
    }

    /// Exact port of `drainTank(tank, maxDrain, action)`.
    pub fn drain_tank(&mut self, tank: usize, max_drain: i32, simulate: bool) -> FluidStackData {
        if !self.valid_tank(tank) || self.fluids[tank].is_empty() || max_drain <= 0 {
            return FluidStackData::empty();
        }
        let drained = if self.creative {
            max_drain
        } else {
            max_drain.min(self.amounts[tank])
        };
        if drained <= 0 {
            return FluidStackData::empty();
        }
        let out = self.fluids[tank].copy_with_amount(drained);
        if !simulate && !self.creative {
            let next = self.amounts[tank] - drained;
            self.amounts[tank] = next;
            if next == 0 && !self.locked {
                self.fluids[tank] = FluidStackData::empty();
            }
            self.dirty = true;
        }
        out
    }

    /// Exact port of `drain(resource, action)`: drains from the first matching tank.
    pub fn drain_matching(&mut self, resource: &FluidStackData, simulate: bool) -> FluidStackData {
        if resource.is_empty() {
            return FluidStackData::empty();
        }
        for tank in 0..self.tanks() {
            if self.fluids[tank].same_fluid_same_components(resource) {
                return self.drain_tank(tank, resource.amount, simulate);
            }
        }
        FluidStackData::empty()
    }

    /// Exact port of `drain(maximum, action)`: drains from the first non-empty tank.
    pub fn drain_amount(&mut self, max_drain: i32, simulate: bool) -> FluidStackData {
        if max_drain <= 0 {
            return FluidStackData::empty();
        }
        for tank in 0..self.tanks() {
            if !self.fluids[tank].is_empty() {
                return self.drain_tank(tank, max_drain, simulate);
            }
        }
        FluidStackData::empty()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn mark_clean(&mut self) {
        self.dirty = false;
    }
}

/// Pure-Rust axis-aligned bounding box mirroring Minecraft's `AABB`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Aabb {
    pub const fn new(min: [f64; 3], max: [f64; 3]) -> Self {
        Self { min, max }
    }

    /// Inflate equally in all 3 axes (matches `AABB.inflate(double)`).
    pub fn inflate(self, margin: f64) -> Self {
        Self {
            min: [
                self.min[0] - margin,
                self.min[1] - margin,
                self.min[2] - margin,
            ],
            max: [
                self.max[0] + margin,
                self.max[1] + margin,
                self.max[2] + margin,
            ],
        }
    }

    /// Point containment matching `AABB.contains(Vec3)` (`>= min` and `< max`).
    pub fn contains(self, point: [f64; 3]) -> bool {
        point[0] >= self.min[0]
            && point[0] < self.max[0]
            && point[1] >= self.min[1]
            && point[1] < self.max[1]
            && point[2] >= self.min[2]
            && point[2] < self.max[2]
    }

    /// Slab ray-box intersection returning squared distance from `origin` to entry point, if hit.
    pub fn ray_clip_distance_sqr(self, origin: [f64; 3], end: [f64; 3]) -> Option<f64> {
        let dir = [
            end[0] - origin[0],
            end[1] - origin[1],
            end[2] - origin[2],
        ];
        let mut t_min = 0.0_f64;
        let mut t_max = 1.0_f64;
        for axis in 0..3 {
            if dir[axis].abs() < 1.0e-12 {
                if origin[axis] < self.min[axis] || origin[axis] > self.max[axis] {
                    return None;
                }
            } else {
                let inv = 1.0 / dir[axis];
                let mut t1 = (self.min[axis] - origin[axis]) * inv;
                let mut t2 = (self.max[axis] - origin[axis]) * inv;
                if t1 > t2 {
                    std::mem::swap(&mut t1, &mut t2);
                }
                t_min = t_min.max(t1);
                t_max = t_max.min(t2);
                if t_min > t_max {
                    return None;
                }
            }
        }
        let hit = [
            origin[0] + dir[0] * t_min,
            origin[1] + dir[1] * t_min,
            origin[2] + dir[2] * t_min,
        ];
        let dx = hit[0] - origin[0];
        let dy = hit[1] - origin[1];
        let dz = hit[2] - origin[2];
        Some(dx * dx + dy * dy + dz * dz)
    }
}

/// Canonical 4-slot (2x2) drawer front-face hitboxes on the north (`-Z`) face.
pub fn canonical_quad_drawer_shapes() -> [Vec<Aabb>; 4] {
    [
        // Top-left (slot 0), top-right (slot 1), bottom-left (slot 2), bottom-right (slot 3)
        vec![Aabb::new([0.5, 0.5, 0.0], [1.0, 1.0, 0.0625])],
        vec![Aabb::new([0.0, 0.5, 0.0], [0.5, 1.0, 0.0625])],
        vec![Aabb::new([0.5, 0.0, 0.0], [1.0, 0.5, 0.0625])],
        vec![Aabb::new([0.0, 0.0, 0.0], [0.5, 0.5, 0.0625])],
    ]
}

/// Exact port of `DrawerHitResolver.resolve`.
///
/// Subtracts `block_pos` from `hit_location` to obtain block-local coordinates, inflates each
/// slot's AABBs by `HIT_AABB_INFLATE` (`0.01`), and returns the first slot index containing the
/// point; falls back to `fallback_slot` when the hit position does not match or misses all boxes.
pub fn resolve_drawer_slot(
    hit_shapes: &[Vec<Aabb>],
    block_pos: [i32; 3],
    hit_pos: [i32; 3],
    hit_location: [f64; 3],
    fallback_slot: i32,
) -> i32 {
    if hit_pos != block_pos {
        return fallback_slot;
    }
    let local = [
        hit_location[0] - block_pos[0] as f64,
        hit_location[1] - block_pos[1] as f64,
        hit_location[2] - block_pos[2] as f64,
    ];
    for (slot_idx, boxes) in hit_shapes.iter().enumerate() {
        for aabb in boxes {
            if aabb.inflate(HIT_AABB_INFLATE).contains(local) {
                return slot_idx as i32;
            }
        }
    }
    fallback_slot
}

/// Exact port of the ray-selection logic in `TitaniumClientMixin.renderSubLevelBoundingBox`.
///
/// Given world-space `camera_pos`, `hit_location`, and `block_pos`, extends the ray by
/// `HIGHLIGHT_RAY_EXTEND` (`2.0`) blocks and returns the index of the closest intersected
/// block-local AABB, or `None` if camera distance² < `1e-8` or no box is hit.
pub fn closest_highlight_shape(
    local_shapes: &[Aabb],
    camera_pos: [f64; 3],
    hit_location: [f64; 3],
    block_pos: [i32; 3],
) -> Option<usize> {
    let delta = [
        hit_location[0] - camera_pos[0],
        hit_location[1] - camera_pos[1],
        hit_location[2] - camera_pos[2],
    ];
    let len_sqr = delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2];
    if len_sqr < HIGHLIGHT_MIN_DIST_SQR {
        return None;
    }
    let len = len_sqr.sqrt();
    let end = [
        hit_location[0] + (delta[0] / len) * HIGHLIGHT_RAY_EXTEND,
        hit_location[1] + (delta[1] / len) * HIGHLIGHT_RAY_EXTEND,
        hit_location[2] + (delta[2] / len) * HIGHLIGHT_RAY_EXTEND,
    ];
    let bx = block_pos[0] as f64;
    let by = block_pos[1] as f64;
    let bz = block_pos[2] as f64;
    let mut best: Option<(usize, f64)> = None;
    for (idx, local) in local_shapes.iter().enumerate() {
        let world_box = Aabb::new(
            [local.min[0] + bx, local.min[1] + by, local.min[2] + bz],
            [local.max[0] + bx, local.max[1] + by, local.max[2] + bz],
        );
        if let Some(dist_sqr) = world_box.ray_clip_distance_sqr(camera_pos, end) {
            if best.is_none_or(|(_, best_d)| dist_sqr < best_d) {
                best = Some((idx, dist_sqr));
            }
        }
    }
    best.map(|(idx, _)| idx)
}

/// Pure-Rust deterministic port of `SableAssemblyContext`.
///
/// Tracks Storage Controller → connected drawer position mappings in insertion order while a
/// Sable sublevel assembly move is active, applying the assembly transform to every drawer pos.
#[derive(Clone, Debug, Default)]
pub struct SableAssemblyTracker {
    active: bool,
    controllers: Vec<([i32; 3], Vec<[i32; 3]>)>,
}

impl SableAssemblyTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Begin a new assembly move (replaces any prior context, matching `ThreadLocal.set`).
    pub fn begin(&mut self) {
        self.active = true;
        self.controllers.clear();
    }

    /// Record a controller moving to `new_controller_pos` along with its transformed drawer list.
    /// No-op when no assembly move is active.
    pub fn capture<F>(
        &mut self,
        new_controller_pos: [i32; 3],
        old_drawer_positions: &[[i32; 3]],
        transform: F,
    ) where
        F: Fn([i32; 3]) -> [i32; 3],
    {
        if !self.active {
            return;
        }
        let transformed: Vec<[i32; 3]> = old_drawer_positions.iter().copied().map(transform).collect();
        if let Some((_, existing)) = self
            .controllers
            .iter_mut()
            .find(|(pos, _)| *pos == new_controller_pos)
        {
            *existing = transformed;
        } else {
            self.controllers.push((new_controller_pos, transformed));
        }
    }

    /// End the active assembly move, returning all captured `(new_controller_pos, new_drawer_positions)`
    /// entries in deterministic insertion order and clearing the tracker.
    pub fn finish(&mut self) -> Vec<([i32; 3], Vec<[i32; 3]>)> {
        if !self.active {
            return Vec::new();
        }
        self.active = false;
        std::mem::take(&mut self.controllers)
    }
}

/// Counts summary of the 44 relocatable drawer entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawerCatalogCounts {
    pub total: usize,
    pub item_standard: usize,
    pub compacting: usize,
    pub fluid: usize,
    pub ender: usize,
}

/// Compute exact breakdown of `RELOCATABLE_DRAWERS`.
pub fn catalog_counts() -> DrawerCatalogCounts {
    let mut item_standard = 0;
    let mut compacting = 0;
    let mut fluid = 0;
    let mut ender = 0;
    for id in RELOCATABLE_DRAWERS {
        if id == "functionalstorage:ender_drawer" {
            ender += 1;
        } else if is_mountable_fluid_drawer(id) {
            fluid += 1;
        } else if id.contains("compacting") {
            compacting += 1;
        } else {
            item_standard += 1;
        }
    }
    DrawerCatalogCounts {
        total: RELOCATABLE_DRAWERS.len(),
        item_standard,
        compacting,
        fluid,
        ender,
    }
}
