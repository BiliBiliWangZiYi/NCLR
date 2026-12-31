//! Pure domain rules for IntegratedTerminals (zero Horizon types; unit-tested in `tests/logic`).
//!
//! Mirrors IntegratedTerminals 1.11.1 (`org.cyclops.integratedterminals`) constants,
//! ingredient query syntax, sorters, button state machines, crafting grid balancing,
//! crafting job status/planning/cycle detection, and network storage accounting.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "integratedterminals";

/// Registered block IDs.
pub const BLOCK_CHORUS_GLASS: &str = "integratedterminals:chorus_glass";
pub const BLOCK_MENRIL_GLASS: &str = "integratedterminals:menril_glass";
pub const BLOCK_PART_TERMINAL_STORAGE: &str = "integratedterminals:part_terminal_storage";
pub const BLOCK_PART_TERMINAL_CRAFTING_JOB: &str = "integratedterminals:part_terminal_crafting_job";

/// Registered item IDs.
pub const ITEM_TERMINAL_STORAGE_PORTABLE: &str = "integratedterminals:terminal_storage_portable";

/// Registered data component IDs.
pub const COMPONENT_GROUP_ID: &str = "integratedterminals:group_id";
pub const COMPONENT_ENDER_UPGRADED: &str = "integratedterminals:ender_upgraded";

/// Registered special crafting recipe kind ID.
pub const RECIPE_ENDER_UPGRADE: &str =
    "integratedterminals:crafting_special_terminal_storage_portable_ender_upgrade";

/// Exact `GeneralConfig` defaults extracted from IntegratedTerminals 1.11.1 bytecode.
pub mod config {
    pub const TERMINAL_STORAGE_PACKET_MAX_INSTANCES: usize = 512;
    pub const TERMINAL_STORAGE_PACKET_MAX_RECIPES: usize = 128;
    pub const TERMINAL_STORAGE_DEFAULT_TO_CRAFTING_PLAN_GRAPH: bool = true;
    pub const TERMINAL_STORAGE_CRAFTING_PLAN_TREE_LIST_ENABLED: bool = false;
    pub const TERMINAL_STORAGE_MAX_TREE_PLAN_SIZE: usize = 64;
    pub const TERMINAL_STORAGE_TAB_ENDER_CHEST_ENABLED: bool = true;
    pub const TERMINAL_STORAGE_ENDER_PARTICLES: bool = false;

    pub const GUI_STORAGE_ITEM_INITIAL_QUANTITY: u64 = 64;
    pub const GUI_STORAGE_ITEM_INCREMENTAL_QUANTITY: u64 = 1;
    pub const GUI_STORAGE_FLUID_INITIAL_QUANTITY: u64 = 100_000;
    pub const GUI_STORAGE_FLUID_INCREMENTAL_QUANTITY: u64 = 1_000;
    pub const GUI_STORAGE_ENERGY_INITIAL_QUANTITY: u64 = 100_000;
    pub const GUI_STORAGE_ENERGY_INCREMENTAL_QUANTITY: u64 = 1_000;
    pub const GUI_TERMINAL_CRAFTING_JOBS_UPDATE_FREQUENCY_MS: u32 = 1_000;

    pub const CRAFTING_JOB_FINISHED_TOAST: bool = true;
    pub const CRAFTING_PLANNER_THREADS: usize = 2;
    pub const CRAFTING_PLANNER_ENABLE_MULTITHREADING: bool = false;
    pub const PACKET_SERIALIZATION_ENABLE_MULTITHREADING: bool = true;
    pub const PACKET_DESERIALIZATION_ENABLE_MULTITHREADING: bool = true;

    /// Base energy consumption in FE/t for a Crafting Job Terminal part.
    pub const TERMINAL_CRAFTING_BASE_CONSUMPTION: u64 = 1;
    /// Base energy consumption in FE/t for a Storage Terminal part.
    pub const TERMINAL_STORAGE_BASE_CONSUMPTION: u64 = 2;

    pub const SYNC_ITEM_STORAGE_AND_CRAFTING_TAB_STATES: bool = true;
    pub const GUI_STORAGE_PREDICT_INTERACTIONS: bool = true;
    pub const GUI_STORAGE_SIMULATED_LATENCY_MS: u32 = 0;
    pub const SHIFT_CLICK_CRAFTING_RESULT_LIMIT: bool = false;

    pub const GUI_STORAGE_SCALE_SMALL: (usize, usize) = (5, 9);
    pub const GUI_STORAGE_SCALE_MEDIUM: (usize, usize) = (7, 10);
    pub const GUI_STORAGE_SCALE_LARGE: (usize, usize) = (9, 11);
    pub const GUI_STORAGE_SCALE_HEIGHT_COLUMNS: usize = 9;
    pub const GUI_STORAGE_SCALE_WIDTH_ROWS: usize = 5;
    pub const GUI_STORAGE_SCALE_MAX: (usize, usize) = (20, 32);

    pub const GUI_STORAGE_FORCE_CRAFTING_GRID_CENTER: bool = false;
    pub const GUI_STORAGE_PAUSE_SORTING_WHILE_SHIFTING: bool = true;
    pub const GUI_STORAGE_TOOLTIP_CHANNELS: bool = true;

    /// Menril Glass light emission level (`BlockMenrilGlassConfig`).
    pub const MENRIL_GLASS_LIGHT_LEVEL: u8 = 3;
    /// Glass hardness (`BlockChorusGlassConfig` / `BlockMenrilGlassConfig`).
    pub const GLASS_HARDNESS: f32 = 0.3;
    /// Ender particle spawn interval in server ticks (`PartTypeTerminalStorage.PARTICLE_INTERVAL`).
    pub const ENDER_PARTICLE_INTERVAL_TICKS: u64 = 5;
}

/// Validates a namespaced or bare lowercase identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Extracts the namespace portion of a `ns:path` ID, defaulting to `"minecraft"`.
pub fn namespace_of(id: &str) -> &str {
    id.split_once(':').map_or("minecraft", |(ns, _)| ns)
}

/// Derives a readable display name from a namespaced ID when no localized name is supplied.
pub fn display_name_of(id: &str) -> String {
    let path = id.split_once(':').map_or(id, |(_, p)| p);
    let mut out = String::with_capacity(path.len());
    for (i, word) in path.split('_').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            for c in first.to_uppercase() {
                out.push(c);
            }
            out.extend(chars);
        }
    }
    out
}

/// Sort direction matching `TerminalButtonSort`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SortOrder {
    #[default]
    Ascending,
    Descending,
}

impl SortOrder {
    pub fn flip(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "asc" | "ascending" => Some(Self::Ascending),
            "desc" | "descending" => Some(Self::Descending),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ascending => "ascending",
            Self::Descending => "descending",
        }
    }
}

/// Ingredient sort key matching the 6 upstream sorters (`ItemStack{Id,Name,Quantity}Sorter`
/// and `FluidStack{Id,Name,Quantity}Sorter`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SortMode {
    Id,
    Name,
    #[default]
    Quantity,
}

impl SortMode {
    pub fn next(self) -> Self {
        match self {
            Self::Id => Self::Name,
            Self::Name => Self::Quantity,
            Self::Quantity => Self::Id,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "id" => Some(Self::Id),
            "name" => Some(Self::Name),
            "qty" | "quantity" | "amount" => Some(Self::Quantity),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::Name => "name",
            Self::Quantity => "quantity",
        }
    }
}

/// Crafting filter button matching `TerminalButtonFilterCrafting.FilterType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CraftingFilter {
    #[default]
    All,
    AllCraftableFirst,
    Storage,
    Craftable,
}

impl CraftingFilter {
    pub fn next(self) -> Self {
        match self {
            Self::All => Self::AllCraftableFirst,
            Self::AllCraftableFirst => Self::Storage,
            Self::Storage => Self::Craftable,
            Self::Craftable => Self::All,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "all" | "both" => Some(Self::All),
            "craftable_first" | "all_craftable_first" => Some(Self::AllCraftableFirst),
            "storage" | "stored" => Some(Self::Storage),
            "craftable" => Some(Self::Craftable),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::AllCraftableFirst => "all_craftable_first",
            Self::Storage => "storage",
            Self::Craftable => "craftable",
        }
    }

    /// Returns whether an ingredient entry passes this filter.
    pub fn matches(self, quantity: u64, craftable: bool) -> bool {
        match self {
            Self::All | Self::AllCraftableFirst => quantity > 0 || craftable,
            Self::Storage => quantity > 0,
            Self::Craftable => craftable,
        }
    }

    /// Ordering priority applied before the active ingredient sorter.
    /// Smaller values come first.
    pub fn order_rank(self, craftable: bool) -> u8 {
        match self {
            Self::All => u8::from(craftable),
            Self::AllCraftableFirst => u8::from(!craftable),
            Self::Storage | Self::Craftable => 0,
        }
    }
}

/// Crafting grid auto-refill source matching `TerminalButtonItemStackCraftingGridAutoRefill.AutoRefillType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AutoRefillType {
    Disabled,
    #[default]
    Storage,
    Player,
    StoragePlayer,
    PlayerStorage,
}

impl AutoRefillType {
    pub fn next(self) -> Self {
        match self {
            Self::Disabled => Self::Storage,
            Self::Storage => Self::Player,
            Self::Player => Self::StoragePlayer,
            Self::StoragePlayer => Self::PlayerStorage,
            Self::PlayerStorage => Self::Disabled,
        }
    }

    /// Source lookup order for refilling a slot after crafting.
    pub fn sources(self) -> &'static [RefillSource] {
        match self {
            Self::Disabled => &[],
            Self::Storage => &[RefillSource::Storage],
            Self::Player => &[RefillSource::Player],
            Self::StoragePlayer => &[RefillSource::Storage, RefillSource::Player],
            Self::PlayerStorage => &[RefillSource::Player, RefillSource::Storage],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefillSource {
    Storage,
    Player,
}

/// Terminal GUI grid scaling presets (`GeneralConfig.guiStorageScale*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GuiScale {
    #[default]
    Small,
    Medium,
    Large,
    Height,
    Width,
}

impl GuiScale {
    /// Returns `(rows, columns)` clamped to `GUI_STORAGE_SCALE_MAX` (20x32).
    pub fn dimensions(self, viewport_rows: usize, viewport_cols: usize) -> (usize, usize) {
        let (rows, cols) = match self {
            Self::Small => config::GUI_STORAGE_SCALE_SMALL,
            Self::Medium => config::GUI_STORAGE_SCALE_MEDIUM,
            Self::Large => config::GUI_STORAGE_SCALE_LARGE,
            Self::Height => (viewport_rows.max(1), config::GUI_STORAGE_SCALE_HEIGHT_COLUMNS),
            Self::Width => (config::GUI_STORAGE_SCALE_WIDTH_ROWS, viewport_cols.max(1)),
        };
        (
            rows.clamp(1, config::GUI_STORAGE_SCALE_MAX.0),
            cols.clamp(1, config::GUI_STORAGE_SCALE_MAX.1),
        )
    }

    pub fn next(self) -> Self {
        match self {
            Self::Small => Self::Medium,
            Self::Medium => Self::Large,
            Self::Large => Self::Height,
            Self::Height => Self::Width,
            Self::Width => Self::Small,
        }
    }
}

/// Search prefix mode matching `org.cyclops.integratedterminals.core.terminalstorage.query.SearchMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchMode {
    Default,
    Mod,
    Tooltip,
    Tag,
}

/// Parsed ingredient query AST mirroring `IngredientQuery{Leaf,Conjunctive,Disjunctive}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IngredientQuery {
    Leaf {
        mode: SearchMode,
        pattern: String,
        negated: bool,
    },
    Conjunctive(Vec<IngredientQuery>),
    Disjunctive(Vec<IngredientQuery>),
}

impl IngredientQuery {
    /// Parses a terminal search bar query.
    ///
    /// - `|` separates disjunctive (OR) clauses.
    /// - Whitespace separates conjunctive (AND) terms inside a clause.
    /// - Leading `-` negates a term.
    /// - Prefixes: `@` = mod namespace, `#` = tag, `$` = tooltip.
    /// - Wildcards `*` and `?` are supported in leaf patterns (case-insensitive).
    pub fn parse(raw: &str) -> Self {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Self::Conjunctive(Vec::new());
        }
        let or_parts: Vec<IngredientQuery> = trimmed
            .split('|')
            .filter_map(|branch| {
                let terms: Vec<IngredientQuery> = branch
                    .split_whitespace()
                    .filter_map(Self::parse_term)
                    .collect();
                match terms.len() {
                    0 => None,
                    1 => terms.into_iter().next(),
                    _ => Some(Self::Conjunctive(terms)),
                }
            })
            .collect();
        match or_parts.len() {
            0 => Self::Conjunctive(Vec::new()),
            1 => or_parts.into_iter().next().unwrap_or(Self::Conjunctive(Vec::new())),
            _ => Self::Disjunctive(or_parts),
        }
    }

    fn parse_term(token: &str) -> Option<Self> {
        let (negated, rest) = if let Some(r) = token.strip_prefix('-') {
            (true, r)
        } else {
            (false, token)
        };
        if rest.is_empty() {
            return None;
        }
        let (mode, pattern) = if let Some(r) = rest.strip_prefix('@') {
            (SearchMode::Mod, r)
        } else if let Some(r) = rest.strip_prefix('#') {
            (SearchMode::Tag, r)
        } else if let Some(r) = rest.strip_prefix('$') {
            (SearchMode::Tooltip, r)
        } else {
            (SearchMode::Default, rest)
        };
        if pattern.is_empty() {
            return None;
        }
        Some(Self::Leaf {
            mode,
            pattern: pattern.to_ascii_lowercase(),
            negated,
        })
    }

    /// Evaluates this query against an ingredient entry.
    pub fn matches(&self, entry: &IngredientEntry) -> bool {
        match self {
            Self::Conjunctive(children) => children.iter().all(|c| c.matches(entry)),
            Self::Disjunctive(children) => children.iter().any(|c| c.matches(entry)),
            Self::Leaf {
                mode,
                pattern,
                negated,
            } => {
                let hit = match mode {
                    SearchMode::Default => {
                        contains_wildcard(&entry.name.to_ascii_lowercase(), pattern)
                            || contains_wildcard(&entry.id.to_ascii_lowercase(), pattern)
                    }
                    SearchMode::Mod => {
                        contains_wildcard(&namespace_of(&entry.id).to_ascii_lowercase(), pattern)
                    }
                    SearchMode::Tag => entry
                        .tags
                        .iter()
                        .any(|t| contains_wildcard(&t.to_ascii_lowercase(), pattern)),
                    SearchMode::Tooltip => entry
                        .tooltip
                        .iter()
                        .any(|l| contains_wildcard(&l.to_ascii_lowercase(), pattern)),
                };
                if *negated { !hit } else { hit }
            }
        }
    }
}

/// Case-insensitive substring matcher supporting `*` (any chars) and `?` (single char) wildcards.
pub fn contains_wildcard(haystack: &str, pattern: &str) -> bool {
    if !pattern.contains('*') && !pattern.contains('?') {
        return haystack.contains(pattern);
    }
    let h: Vec<char> = haystack.chars().collect();
    let p: Vec<char> = pattern.chars().collect();
    let mut dp = vec![vec![false; p.len() + 1]; h.len() + 1];
    dp[0][0] = true;
    for j in 1..=p.len() {
        if p[j - 1] == '*' {
            dp[0][j] = dp[0][j - 1];
        }
    }
    for i in 1..=h.len() {
        for j in 1..=p.len() {
            dp[i][j] = match p[j - 1] {
                '*' => dp[i][j - 1] || dp[i - 1][j],
                '?' => dp[i - 1][j - 1],
                c => dp[i - 1][j - 1] && h[i - 1] == c,
            };
        }
    }
    // Match full string when anchored wildcards are used, otherwise substring match via implicit *...*
    if dp[h.len()][p.len()] {
        return true;
    }
    for start in 0..=h.len() {
        let mut sub = vec![vec![false; p.len() + 1]; h.len() - start + 1];
        sub[0][0] = true;
        for j in 1..=p.len() {
            if p[j - 1] == '*' {
                sub[0][j] = sub[0][j - 1];
            }
        }
        for i in 1..=(h.len() - start) {
            for j in 1..=p.len() {
                sub[i][j] = match p[j - 1] {
                    '*' => sub[i][j - 1] || sub[i - 1][j],
                    '?' => sub[i - 1][j - 1],
                    c => sub[i - 1][j - 1] && h[start + i - 1] == c,
                };
            }
            if sub[i][p.len()] {
                return true;
            }
        }
    }
    false
}

/// Ingredient kind supported by IntegratedTerminals storage tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum IngredientKind {
    Item,
    Fluid,
    Energy,
}

/// A single stored or craftable ingredient inside a network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IngredientEntry {
    pub kind: IngredientKind,
    pub id: String,
    pub name: String,
    pub quantity: u64,
    pub craftable: bool,
    pub tags: Vec<String>,
    pub tooltip: Vec<String>,
}

impl IngredientEntry {
    pub fn item(id: impl Into<String>, quantity: u64) -> Self {
        let id = id.into();
        let name = display_name_of(&id);
        Self {
            kind: IngredientKind::Item,
            id,
            name,
            quantity,
            craftable: false,
            tags: Vec::new(),
            tooltip: Vec::new(),
        }
    }

    pub fn fluid(id: impl Into<String>, mb: u64) -> Self {
        let id = id.into();
        let name = display_name_of(&id);
        Self {
            kind: IngredientKind::Fluid,
            id,
            name,
            quantity: mb,
            craftable: false,
            tags: Vec::new(),
            tooltip: Vec::new(),
        }
    }
}

/// Compares two ingredient entries using IntegratedTerminals' crafting filter + sort mode + order.
pub fn compare_entries(
    a: &IngredientEntry,
    b: &IngredientEntry,
    filter: CraftingFilter,
    mode: SortMode,
    order: SortOrder,
) -> Ordering {
    let rank_cmp = filter
        .order_rank(a.craftable)
        .cmp(&filter.order_rank(b.craftable));
    if rank_cmp != Ordering::Equal {
        return rank_cmp;
    }
    let ord = match mode {
        SortMode::Id => a.id.cmp(&b.id),
        SortMode::Name => a
            .name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.id.cmp(&b.id)),
        SortMode::Quantity => a.quantity.cmp(&b.quantity).then_with(|| a.id.cmp(&b.id)),
    };
    match order {
        SortOrder::Ascending => ord,
        SortOrder::Descending => ord.reverse(),
    }
}

/// A slot representation for crafting grid balancing and clearing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridSlot {
    pub id: String,
    pub count: u32,
}

/// Equally distributes identical items across occupied slots in a crafting grid,
/// matching `TerminalButtonItemStackCraftingGridBalance`.
pub fn balance_crafting_grid(slots: &mut [Option<GridSlot>]) {
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (idx, slot) in slots.iter().enumerate() {
        if let Some(s) = slot
            && s.count > 0
        {
            groups.entry(s.id.clone()).or_default().push(idx);
        }
    }
    for (_id, indices) in groups {
        if indices.len() <= 1 {
            continue;
        }
        let total: u32 = indices
            .iter()
            .filter_map(|&i| slots[i].as_ref().map(|s| s.count))
            .sum();
        let base = total / indices.len() as u32;
        let mut rem = total % indices.len() as u32;
        for idx in indices {
            if let Some(s) = slots[idx].as_mut() {
                s.count = base + u32::from(rem > 0);
                rem = rem.saturating_sub(1);
            }
        }
    }
}

/// Clears all occupied slots from a crafting grid and returns the total item counts to store.
pub fn clear_crafting_grid(slots: &mut [Option<GridSlot>]) -> Vec<(String, u64)> {
    let mut totals: BTreeMap<String, u64> = BTreeMap::new();
    for slot in slots.iter_mut() {
        if let Some(s) = slot.take()
            && s.count > 0
        {
            *totals.entry(s.id).or_default() += u64::from(s.count);
        }
    }
    totals.into_iter().collect()
}

/// Crafting job status matching `TerminalCraftingJobStatus.class` exact RGBA colors, validity,
/// and priority values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CraftingJobStatus {
    Error,
    Invalid,
    Unstarted,
    Queueing,
    PendingDependencies,
    PendingInputs,
    InvalidInputs,
    Crafting,
    Finished,
    PendingOutputStorage,
}

impl CraftingJobStatus {
    /// Exact packed RGBA color `(r, g, b, a)` from `TerminalCraftingJobStatus` static initializer.
    pub fn rgba(self) -> (u8, u8, u8, u8) {
        match self {
            Self::Error => (250, 0, 0, 150),
            Self::Invalid => (250, 10, 13, 150),
            Self::Unstarted => (225, 225, 225, 150),
            Self::Queueing => (243, 245, 150, 150),
            Self::PendingDependencies => (243, 245, 4, 150),
            Self::PendingInputs => (245, 172, 3, 150),
            Self::InvalidInputs => (245, 120, 3, 150),
            Self::Crafting => (43, 174, 231, 150),
            Self::Finished => (43, 231, 47, 150),
            Self::PendingOutputStorage => (245, 120, 3, 150),
        }
    }

    pub fn is_valid(self) -> bool {
        !matches!(self, Self::Error | Self::Invalid)
    }

    /// Sort priority from `TerminalCraftingJobStatus` (higher = more urgent).
    pub fn priority(self) -> u8 {
        match self {
            Self::Finished => 0,
            Self::Unstarted => 1,
            Self::Queueing | Self::PendingDependencies => 2,
            Self::Crafting => 3,
            Self::PendingInputs => 4,
            Self::Error | Self::Invalid | Self::InvalidInputs | Self::PendingOutputStorage => 5,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Invalid => "invalid",
            Self::Unstarted => "unstarted",
            Self::Queueing => "queueing",
            Self::PendingDependencies => "pending_dependencies",
            Self::PendingInputs => "pending_inputs",
            Self::InvalidInputs => "invalid_inputs",
            Self::Crafting => "crafting",
            Self::Finished => "finished",
            Self::PendingOutputStorage => "pending_output_storage",
        }
    }
}

/// A tracked crafting job in a network's Crafting Job Terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CraftingJob {
    pub id: u32,
    pub output_id: String,
    pub target_count: u64,
    pub crafted_count: u64,
    pub status: CraftingJobStatus,
    pub progress_ticks: u32,
    pub duration_ticks: u32,
    pub dependencies: Vec<String>,
}

impl CraftingJob {
    /// Advances a job by `ticks` ticks. Returns `true` if it transitioned to `Finished`.
    pub fn tick(&mut self, ticks: u32) -> bool {
        match self.status {
            CraftingJobStatus::Unstarted => {
                self.status = CraftingJobStatus::Queueing;
                false
            }
            CraftingJobStatus::Queueing => {
                self.status = if self.dependencies.is_empty() {
                    CraftingJobStatus::Crafting
                } else {
                    CraftingJobStatus::PendingDependencies
                };
                false
            }
            CraftingJobStatus::PendingDependencies => {
                self.status = CraftingJobStatus::Crafting;
                false
            }
            CraftingJobStatus::Crafting => {
                self.progress_ticks = self.progress_ticks.saturating_add(ticks);
                if self.progress_ticks >= self.duration_ticks {
                    self.progress_ticks = self.duration_ticks;
                    self.crafted_count = self.target_count;
                    self.status = CraftingJobStatus::Finished;
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    pub fn completion_pct(&self) -> u8 {
        if self.duration_ticks == 0 || self.status == CraftingJobStatus::Finished {
            return 100;
        }
        ((u64::from(self.progress_ticks) * 100) / u64::from(self.duration_ticks)).min(100) as u8
    }
}

/// Detects recursive cycles in a recipe dependency graph (returns `true` if cyclic).
pub fn has_recipe_cycle(root: &str, deps: &BTreeMap<String, Vec<String>>) -> bool {
    fn dfs(
        node: &str,
        deps: &BTreeMap<String, Vec<String>>,
        visiting: &mut BTreeSet<String>,
        visited: &mut BTreeSet<String>,
    ) -> bool {
        if visited.contains(node) {
            return false;
        }
        if !visiting.insert(node.to_string()) {
            return true;
        }
        if let Some(children) = deps.get(node) {
            for child in children {
                if dfs(child, deps, visiting, visited) {
                    return true;
                }
            }
        }
        visiting.remove(node);
        visited.insert(node.to_string());
        false
    }
    let mut visiting = BTreeSet::new();
    let mut visited = BTreeSet::new();
    dfs(root, deps, &mut visiting, &mut visited)
}

/// Flattens a hierarchical crafting plan into aggregated item totals.
pub fn flatten_plan(
    root: &str,
    count: u64,
    deps: &BTreeMap<String, Vec<(String, u64)>>,
) -> Result<BTreeMap<String, u64>, &'static str> {
    let simple: BTreeMap<String, Vec<String>> = deps
        .iter()
        .map(|(k, v)| (k.clone(), v.iter().map(|(id, _)| id.clone()).collect()))
        .collect();
    if has_recipe_cycle(root, &simple) {
        return Err("recursive_recipe");
    }
    fn accum(
        node: &str,
        qty: u64,
        deps: &BTreeMap<String, Vec<(String, u64)>>,
        out: &mut BTreeMap<String, u64>,
        nodes: &mut usize,
    ) -> Result<(), &'static str> {
        *nodes += 1;
        if *nodes > config::TERMINAL_STORAGE_MAX_TREE_PLAN_SIZE {
            return Err("plan_too_large");
        }
        *out.entry(node.to_string()).or_default() += qty;
        if let Some(children) = deps.get(node) {
            for (child, per_craft) in children {
                let needed = qty.saturating_mul(*per_craft);
                accum(child, needed, deps, out, nodes)?;
            }
        }
        Ok(())
    }
    let mut totals = BTreeMap::new();
    let mut nodes = 0usize;
    accum(root, count, deps, &mut totals, &mut nodes)?;
    Ok(totals)
}

/// A single IntegratedTerminals logical network view & backing store.
#[derive(Clone, Debug)]
pub struct NetworkState {
    pub id: i32,
    pub items: BTreeMap<String, IngredientEntry>,
    pub fluids: BTreeMap<String, IngredientEntry>,
    pub energy_stored: u64,
    pub sort_mode: SortMode,
    pub sort_order: SortOrder,
    pub crafting_filter: CraftingFilter,
    pub auto_refill: AutoRefillType,
    pub gui_scale: GuiScale,
    pub storage_terminals: u32,
    pub crafting_terminals: u32,
    pub ender_upgraded_terminals: u32,
    pub crafting_jobs: Vec<CraftingJob>,
    next_job_id: u32,
    pub energy_consumed_total: u64,
}

impl NetworkState {
    pub fn new(id: i32) -> Self {
        Self {
            id,
            items: BTreeMap::new(),
            fluids: BTreeMap::new(),
            energy_stored: 0,
            sort_mode: SortMode::Quantity,
            sort_order: SortOrder::Descending,
            crafting_filter: CraftingFilter::All,
            auto_refill: AutoRefillType::Storage,
            gui_scale: GuiScale::Small,
            storage_terminals: 0,
            crafting_terminals: 0,
            ender_upgraded_terminals: 0,
            crafting_jobs: Vec::new(),
            next_job_id: 1,
            energy_consumed_total: 0,
        }
    }

    /// Energy consumption rate in FE/t for all attached terminals.
    pub fn energy_consumption_per_tick(&self) -> u64 {
        u64::from(self.storage_terminals) * config::TERMINAL_STORAGE_BASE_CONSUMPTION
            + u64::from(self.crafting_terminals) * config::TERMINAL_CRAFTING_BASE_CONSUMPTION
    }

    /// Inserts `count` of `item_id` into the network and returns the new total.
    pub fn deposit_item(&mut self, item_id: &str, count: u64) -> u64 {
        if count == 0 {
            return self.items.get(item_id).map_or(0, |e| e.quantity);
        }
        let entry = self
            .items
            .entry(item_id.to_string())
            .or_insert_with(|| IngredientEntry::item(item_id, 0));
        entry.quantity = entry.quantity.saturating_add(count);
        entry.quantity
    }

    /// Extracts up to `count` of `item_id` from the network. Returns the actual extracted count.
    pub fn extract_item(&mut self, item_id: &str, count: u64) -> u64 {
        let Some(entry) = self.items.get_mut(item_id) else {
            return 0;
        };
        let taken = entry.quantity.min(count);
        entry.quantity -= taken;
        if entry.quantity == 0 && !entry.craftable {
            self.items.remove(item_id);
        }
        taken
    }

    /// Inserts `mb` of `fluid_id` into the network.
    pub fn deposit_fluid(&mut self, fluid_id: &str, mb: u64) -> u64 {
        if mb == 0 {
            return self.fluids.get(fluid_id).map_or(0, |e| e.quantity);
        }
        let entry = self
            .fluids
            .entry(fluid_id.to_string())
            .or_insert_with(|| IngredientEntry::fluid(fluid_id, 0));
        entry.quantity = entry.quantity.saturating_add(mb);
        entry.quantity
    }

    /// Queries, filters, and sorts items in this network.
    pub fn query_items(&self, raw_query: &str) -> Vec<&IngredientEntry> {
        let query = IngredientQuery::parse(raw_query);
        let mut results: Vec<&IngredientEntry> = self
            .items
            .values()
            .filter(|e| self.crafting_filter.matches(e.quantity, e.craftable) && query.matches(e))
            .collect();
        results.sort_by(|a, b| {
            compare_entries(a, b, self.crafting_filter, self.sort_mode, self.sort_order)
        });
        results.truncate(config::TERMINAL_STORAGE_PACKET_MAX_INSTANCES);
        results
    }

    /// Queues a crafting job in the network's Crafting Job Terminal.
    pub fn queue_job(&mut self, output_id: &str, count: u64, duration_ticks: u32) -> u32 {
        let id = self.next_job_id;
        self.next_job_id += 1;
        self.crafting_jobs.push(CraftingJob {
            id,
            output_id: output_id.to_string(),
            target_count: count.max(1),
            crafted_count: 0,
            status: CraftingJobStatus::Unstarted,
            progress_ticks: 0,
            duration_ticks: duration_ticks.max(1),
            dependencies: Vec::new(),
        });
        id
    }

    /// Cancels a crafting job by ID. Returns `true` if removed.
    pub fn cancel_job(&mut self, job_id: u32) -> bool {
        let before = self.crafting_jobs.len();
        self.crafting_jobs.retain(|j| j.id != job_id);
        self.crafting_jobs.len() != before
    }

    /// Returns crafting jobs sorted by descending urgency (`status.priority()`).
    pub fn jobs_sorted(&self) -> Vec<&CraftingJob> {
        let mut jobs: Vec<&CraftingJob> = self.crafting_jobs.iter().collect();
        jobs.sort_by(|a, b| b.status.priority().cmp(&a.status.priority()).then_with(|| a.id.cmp(&b.id)));
        jobs
    }

    /// Advances active crafting jobs and accounts for terminal energy drain.
    /// Returns IDs of jobs that finished on this tick.
    pub fn tick(&mut self, ticks: u32) -> Vec<(u32, String, u64)> {
        let drain = self.energy_consumption_per_tick().saturating_mul(u64::from(ticks));
        self.energy_consumed_total = self.energy_consumed_total.saturating_add(drain);
        self.energy_stored = self.energy_stored.saturating_sub(drain);

        let mut finished = Vec::new();
        for job in &mut self.crafting_jobs {
            if job.tick(ticks) {
                finished.push((job.id, job.output_id.clone(), job.target_count));
            }
        }
        finished
    }

    pub fn total_item_count(&self) -> u64 {
        self.items.values().map(|e| e.quantity).sum()
    }
}

/// Manages all IntegratedTerminals networks in a world.
#[derive(Clone, Debug, Default)]
pub struct NetworkRegistry {
    networks: BTreeMap<i32, NetworkState>,
    next_id: i32,
}

impl NetworkRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocates and registers a new network ID (starting at 1).
    pub fn create_network(&mut self) -> i32 {
        self.next_id += 1;
        let id = self.next_id;
        self.networks.insert(id, NetworkState::new(id));
        id
    }

    pub fn get(&self, id: i32) -> Option<&NetworkState> {
        self.networks.get(&id)
    }

    pub fn get_mut(&mut self, id: i32) -> Option<&mut NetworkState> {
        self.networks.get_mut(&id)
    }

    pub fn get_or_create(&mut self, id: i32) -> &mut NetworkState {
        if id > self.next_id {
            self.next_id = id;
        }
        self.networks.entry(id).or_insert_with(|| NetworkState::new(id))
    }

    pub fn count(&self) -> usize {
        self.networks.len()
    }

    pub fn total_energy_rate(&self) -> u64 {
        self.networks.values().map(NetworkState::energy_consumption_per_tick).sum()
    }

    pub fn tick_all(&mut self, ticks: u32) -> Vec<(i32, u32, String, u64)> {
        let mut finished = Vec::new();
        for (&net_id, net) in &mut self.networks {
            for (job_id, out, qty) in net.tick(ticks) {
                finished.push((net_id, job_id, out, qty));
            }
        }
        finished
    }
}
