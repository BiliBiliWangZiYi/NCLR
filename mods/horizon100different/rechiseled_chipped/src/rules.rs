//! Pure domain rules for Rechiseled: Chipped (`rechiseled_chipped`).
//!
//! Zero Horizon types and zero external dependencies so everything here is
//! unit-tested directly in `tests/logic`.
//!
//! Models the exact behavior of the upstream 1.21.1 mod (`ChippedData`, `Recipes`,
//! `MixinChippedModBlocks`, and `data/rechiseled_chipped/chiseling_recipes/*.json`),
//! plus clean-room scrollbar/pagination math for large chiseling palettes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "rechiseled_chipped";

/// Recipe type emitted by Rechiseled and consumed by `rechiseled_chipped`.
pub const RECIPE_TYPE: &str = "rechiseled:chiseling";

/// Namespace of Chipped palette blocks.
pub const CHIPPED_NAMESPACE: &str = "chipped";

/// Namespace of Rechiseled.
pub const RECHISELED_NAMESPACE: &str = "rechiseled";

/// Jar path prefix containing the 275 upstream chiseling recipe definitions.
pub const RECIPES_PREFIX: &str = "data/rechiseled_chipped/chiseling_recipes";

/// Number of recipe groups shipped in the upstream 1.21.1 (v1.3 / 2.0-1.21.1) jar.
pub const UPSTREAM_RECIPE_COUNT: usize = 275;

/// Number of unique `minecraft:` base items in the upstream jar (273; torch and redstone_torch appear twice).
pub const UPSTREAM_UNIQUE_BASES: usize = 273;

/// Number of unique `chipped:` variant items in the upstream jar.
pub const UPSTREAM_UNIQUE_CHIPPED_ITEMS: usize = 6865;

/// Validate a Minecraft/Horizon resource location (`namespace:path` or bare path).
pub fn is_valid_id(id: &str) -> bool {
    if id.is_empty() {
        return false;
    }
    let (ns, path) = match id.split_once(':') {
        Some((ns, path)) => {
            if path.contains(':') || ns.is_empty() || path.is_empty() {
                return false;
            }
            if !ns
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.'))
            {
                return false;
            }
            (ns, path)
        }
        None => ("minecraft", id),
    };
    let _ = ns;
    if path.starts_with('/') || path.ends_with('/') || path.contains("//") {
        return false;
    }
    path.split('/').all(|seg| {
        !seg.is_empty()
            && seg != "."
            && seg != ".."
            && seg
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.'))
    })
}

/// Normalize a block/item id to include an explicit namespace (`minecraft:` if omitted).
pub fn normalize_id(id: &str) -> Option<String> {
    if !is_valid_id(id) {
        return None;
    }
    if id.contains(':') {
        Some(id.to_owned())
    } else {
        Some(format!("minecraft:{id}"))
    }
}

/// Extract the path component of a resource location (`namespace:path` -> `path`).
pub fn id_path(id: &str) -> &str {
    match id.split_once(':') {
        Some((_, path)) => path,
        None => id,
    }
}

/// Extract the namespace component of a resource location (`namespace:path` -> `namespace`).
pub fn id_namespace(id: &str) -> &str {
    match id.split_once(':') {
        Some((ns, _)) => ns,
        None => "minecraft",
    }
}

/// Compute the Rechiseled chiseling config id for a Chipped palette base block.
///
/// Matches `ChippedData.rechiseledLocation(BuiltInRegistries.BLOCK.getKey(base).getPath())`.
pub fn rechiseled_location(base_block_id: &str) -> Option<String> {
    let norm = normalize_id(base_block_id)?;
    let path = id_path(&norm);
    Some(format!("{MOD_ID}:{path}"))
}

/// Extract the recipe id (`rechiseled_chipped:<name>`) from a jar entry path under
/// `data/rechiseled_chipped/chiseling_recipes/<name>.json`.
pub fn parse_jar_recipe_id(entry_path: &str) -> Option<String> {
    let rest = entry_path.strip_prefix(&format!("{RECIPES_PREFIX}/"))?;
    let name = rest.strip_suffix(".json")?;
    let id = format!("{MOD_ID}:{name}");
    is_valid_id(&id).then_some(id)
}

/// A single Chipped palette registry captured at startup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChippedPalette {
    /// Base block id (e.g. `minecraft:acacia_planks`).
    pub base_block: String,
    /// Item id representing the base block (e.g. `minecraft:torch` for both `torch` and `wall_torch`).
    pub base_item: String,
    /// Variant item ids in registration order.
    pub entries: Vec<String>,
    /// True when registered from the second half of a standing/wall torch pair.
    pub is_wall_variant: bool,
}

impl ChippedPalette {
    /// Build a standard palette where `base_item` equals `base_block`.
    pub fn new(base_block: impl Into<String>, entries: Vec<String>) -> Self {
        let base_block = base_block.into();
        let base_item = base_block.clone();
        Self {
            base_block,
            base_item,
            entries,
            is_wall_variant: false,
        }
    }

    /// Build a wall-torch palette whose block id differs from its item id.
    pub fn wall_variant(
        base_block: impl Into<String>,
        base_item: impl Into<String>,
        entries: Vec<String>,
    ) -> Self {
        Self {
            base_block: base_block.into(),
            base_item: base_item.into(),
            entries,
            is_wall_variant: true,
        }
    }
}

/// Clean-room equivalent of `xyz.iwolfking.rechiseled_chipped.data.ChippedData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChippedDataRegistry {
    /// Deterministic map from base block id -> `rechiseled_chipped:<path>`.
    pub configs: BTreeMap<String, String>,
    /// Captured Chipped block palette registries in insertion order (deduplicated).
    pub registries: Vec<ChippedPalette>,
}

impl ChippedDataRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a base block's chiseling config location (`ChippedData.addEntry`).
    /// Returns `true` if newly inserted, `false` if already present or invalid.
    pub fn add_entry(&mut self, base_block: &str) -> bool {
        let Some(norm) = normalize_id(base_block) else {
            return false;
        };
        if self.configs.contains_key(&norm) {
            return false;
        }
        let Some(loc) = rechiseled_location(&norm) else {
            return false;
        };
        self.configs.insert(norm, loc);
        true
    }

    /// Record a palette registry (`ChippedData.addRegistry`), skipping duplicates.
    /// Returns `true` if newly inserted.
    pub fn add_registry(&mut self, mut palette: ChippedPalette) -> bool {
        let (Some(base_block), Some(base_item)) = (
            normalize_id(&palette.base_block),
            normalize_id(&palette.base_item),
        ) else {
            return false;
        };
        palette.base_block = base_block;
        palette.base_item = base_item;
        palette.entries = palette
            .entries
            .into_iter()
            .filter_map(|e| normalize_id(&e))
            .collect();
        if self.registries.iter().any(|r| r == &palette) {
            return false;
        }
        self.registries.push(palette);
        true
    }

    /// Mirror `MixinChippedModBlocks.catchChippedTorchRegistry`: record both the standing
    /// torch registry and the wall torch registry sharing the same item id.
    pub fn add_torch_pair(&mut self, standing: ChippedPalette, wall: ChippedPalette) {
        self.add_entry(&standing.base_block);
        self.add_registry(standing);
        self.add_registry(wall.clone());
        self.add_entry(&wall.base_block);
    }

    /// Convert captured palettes into `ChiselingRecipe` definitions (`Recipes.init()`).
    pub fn to_recipes(&self) -> Vec<ChiselingRecipe> {
        let mut out = Vec::with_capacity(self.registries.len());
        for palette in &self.registries {
            let Some(config_id) = self.configs.get(&palette.base_block) else {
                continue;
            };
            let mut entries = Vec::with_capacity(1 + palette.entries.len());
            entries.push(ChiselingEntry::item(palette.base_item.clone()));
            for entry in &palette.entries {
                entries.push(ChiselingEntry::item(entry.clone()));
            }
            out.push(ChiselingRecipe {
                id: config_id.clone(),
                entries,
                overwrite: false,
            });
        }
        out
    }
}

/// One entry inside a `rechiseled:chiseling` recipe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChiselingEntry {
    /// Primary item/block id (`item` in v1.x / `rechiseled_chipped`, `block` in Rechiseled 1.2.6).
    pub item: String,
    /// Optional connected-texture variant id (`connecting_item` or `connecting_block`).
    pub connecting_item: Option<String>,
    /// Optional slab variant id (from newer Rechiseled 1.2.6 recipes).
    pub slab: Option<String>,
    /// Optional stairs variant id (from newer Rechiseled 1.2.6 recipes).
    pub stairs: Option<String>,
}

impl ChiselingEntry {
    /// Construct a plain item chiseling entry (used by all 275 `rechiseled_chipped` recipes).
    pub fn item(id: impl Into<String>) -> Self {
        Self {
            item: id.into(),
            connecting_item: None,
            slab: None,
            stairs: None,
        }
    }

    /// All distinct item ids represented by this entry (primary + optional connecting/slab/stairs).
    pub fn all_items(&self) -> Vec<&str> {
        let mut out = vec![self.item.as_str()];
        for opt in [&self.connecting_item, &self.slab, &self.stairs] {
            if let Some(id) = opt {
                if !out.contains(&id.as_str()) {
                    out.push(id.as_str());
                }
            }
        }
        out
    }
}

/// A parsed `rechiseled:chiseling` recipe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChiselingRecipe {
    /// Recipe id (`rechiseled_chipped:acacia_planks`, etc.).
    pub id: String,
    /// Ordered entries belonging to this chiseling group.
    pub entries: Vec<ChiselingEntry>,
    /// Whether this recipe replaces an earlier recipe with the same id instead of merging.
    pub overwrite: bool,
}

impl ChiselingRecipe {
    /// The first entry's item id, if any.
    pub fn base_item(&self) -> Option<&str> {
        self.entries.first().map(|e| e.item.as_str())
    }
}

/// Error returned by [`parse_chiseling_recipe_json`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecipeError {
    /// Input was not valid JSON or terminated unexpectedly.
    InvalidJson(String),
    /// Recipe `type` was present and not `rechiseled:chiseling`.
    WrongType(String),
    /// Required `entries` array was missing or empty.
    MissingEntries,
    /// An entry object had neither a valid `item` nor `block` string field.
    InvalidEntry(usize),
}

impl fmt::Display for RecipeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidJson(msg) => write!(f, "invalid json: {msg}"),
            Self::WrongType(t) => write!(f, "unexpected recipe type: {t}"),
            Self::MissingEntries => write!(f, "missing or empty entries array"),
            Self::InvalidEntry(i) => write!(f, "invalid entry at index {i}"),
        }
    }
}

/// Parse a `rechiseled:chiseling` recipe from raw UTF-8 JSON bytes.
pub fn parse_chiseling_recipe_bytes(
    recipe_id: &str,
    bytes: &[u8],
) -> Result<ChiselingRecipe, RecipeError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| RecipeError::InvalidJson(format!("invalid utf-8: {e}")))?;
    parse_chiseling_recipe_json(recipe_id, text)
}

/// Parse a `rechiseled:chiseling` recipe JSON document without external dependencies.
///
/// Supports both the legacy `{"item": "..."}` shape used by all 275 `rechiseled_chipped`
/// recipes and the newer `{"block": "...", "connecting_block": "...", "slab": "...", "stairs": "..."}`
/// shape used by Rechiseled 1.2.6.
pub fn parse_chiseling_recipe_json(
    recipe_id: &str,
    input: &str,
) -> Result<ChiselingRecipe, RecipeError> {
    let mut p = JsonParser::new(input);
    p.skip_ws();
    p.expect(b'{')?;
    let mut rtype: Option<String> = None;
    let mut overwrite = false;
    let mut entries: Option<Vec<ChiselingEntry>> = None;

    let mut first = true;
    loop {
        p.skip_ws();
        if p.consume(b'}') {
            break;
        }
        if !first {
            p.expect(b',')?;
            p.skip_ws();
        }
        first = false;
        let key = p.parse_string()?;
        p.skip_ws();
        p.expect(b':')?;
        p.skip_ws();
        match key.as_str() {
            "type" => {
                rtype = Some(p.parse_string()?);
            }
            "overwrite" => {
                overwrite = p.parse_bool()?;
            }
            "entries" => {
                entries = Some(p.parse_entries()?);
            }
            _ => {
                p.skip_value()?;
            }
        }
    }
    p.skip_ws();
    if !p.is_eof() {
        return Err(RecipeError::InvalidJson("trailing characters".into()));
    }
    if let Some(t) = rtype {
        if t != RECIPE_TYPE {
            return Err(RecipeError::WrongType(t));
        }
    }
    let entries = entries.ok_or(RecipeError::MissingEntries)?;
    if entries.is_empty() {
        return Err(RecipeError::MissingEntries);
    }
    Ok(ChiselingRecipe {
        id: recipe_id.to_owned(),
        entries,
        overwrite,
    })
}

/// Serialize a [`ChiselingRecipe`] back to valid `rechiseled:chiseling` JSON.
pub fn format_chiseling_recipe_json(recipe: &ChiselingRecipe) -> String {
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str(&format!("  \"type\": \"{}\",\n", escape_json(RECIPE_TYPE)));
    out.push_str("  \"entries\": [\n");
    for (idx, entry) in recipe.entries.iter().enumerate() {
        out.push_str("    {\n");
        let mut fields = vec![format!("\"item\": \"{}\"", escape_json(&entry.item))];
        if let Some(c) = &entry.connecting_item {
            fields.push(format!("\"connecting_item\": \"{}\"", escape_json(c)));
        }
        if let Some(s) = &entry.slab {
            fields.push(format!("\"slab\": \"{}\"", escape_json(s)));
        }
        if let Some(st) = &entry.stairs {
            fields.push(format!("\"stairs\": \"{}\"", escape_json(st)));
        }
        for (fi, f) in fields.iter().enumerate() {
            out.push_str("      ");
            out.push_str(f);
            if fi + 1 < fields.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("    }");
        if idx + 1 < recipe.entries.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  ],\n");
    out.push_str(&format!("  \"overwrite\": {}\n", recipe.overwrite));
    out.push('}');
    out
}

/// Summary statistics for a [`ChiselingIndex`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IndexStats {
    /// Number of distinct chiseling recipe groups.
    pub groups: usize,
    /// Number of unique base items (first entry of each recipe group).
    pub unique_bases: usize,
    /// Number of unique item ids indexed across all groups.
    pub unique_items: usize,
    /// Total deduplicated entries across all groups.
    pub total_entries: usize,
    /// Number of duplicate entries merged across overlapping recipes.
    pub duplicates_merged: usize,
    /// Number of unique items under the `chipped:` namespace.
    pub chipped_items: usize,
}

/// Merged, deterministic chiseling group index mirroring `Recipes.init()` and runtime lookups.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChiselingIndex {
    /// Ordered, deduplicated item list per group id.
    groups: BTreeMap<String, Vec<String>>,
    /// Base item (first item) recorded for each group.
    bases: BTreeMap<String, String>,
    /// Inverted index: item id -> sorted list of group ids containing it.
    item_to_groups: BTreeMap<String, Vec<String>>,
    /// Count of duplicate item insertions folded by merging.
    duplicates_merged: usize,
}

impl ChiselingIndex {
    /// Create an empty index.
    pub fn new() -> Self {
        Self::default()
    }

    /// Build an index from captured `ChippedDataRegistry` entries.
    pub fn from_chipped_data(data: &ChippedDataRegistry) -> Self {
        let mut idx = Self::new();
        for recipe in data.to_recipes() {
            idx.insert_recipe(recipe);
        }
        idx
    }

    /// Insert a recipe into the index, merging duplicates when `overwrite` is `false`
    /// and replacing any existing group with the same id when `overwrite` is `true`.
    ///
    /// Recipes sharing the same `base_item` (such as `torch` and `wall_torch` both using
    /// `minecraft:torch`, or `rechiseled:acacia_planks` and `rechiseled_chipped:acacia_planks`)
    /// are linked through `item_to_groups` so lookups return the unified palette.
    pub fn insert_recipe(&mut self, recipe: ChiselingRecipe) {
        if recipe.overwrite {
            self.remove_group(&recipe.id);
        }
        let group = self.groups.entry(recipe.id.clone()).or_default();
        if let Some(raw_base) = recipe.base_item() {
            if let Some(base) = normalize_id(raw_base) {
                self.bases.entry(recipe.id.clone()).or_insert(base);
            }
        }
        let mut inserted_for_group = Vec::new();
        for entry in &recipe.entries {
            let Some(item) = normalize_id(&entry.item) else {
                continue;
            };
            if group.contains(&item) {
                self.duplicates_merged += 1;
            } else {
                group.push(item.clone());
                inserted_for_group.push(item);
            }
            if let Some(conn) = &entry.connecting_item {
                if let Some(conn_norm) = normalize_id(conn) {
                    if group.contains(&conn_norm) {
                        self.duplicates_merged += 1;
                    } else {
                        group.push(conn_norm.clone());
                        inserted_for_group.push(conn_norm);
                    }
                }
            }
        }
        for item in inserted_for_group {
            let list = self.item_to_groups.entry(item).or_default();
            if !list.contains(&recipe.id) {
                list.push(recipe.id.clone());
                list.sort();
            }
        }
    }

    /// Remove a group by id and clean up the inverted index.
    pub fn remove_group(&mut self, id: &str) {
        if let Some(items) = self.groups.remove(id) {
            self.bases.remove(id);
            for item in items {
                if let Some(list) = self.item_to_groups.get_mut(&item) {
                    list.retain(|g| g != id);
                    if list.is_empty() {
                        self.item_to_groups.remove(&item);
                    }
                }
            }
        }
    }

    /// Return a new index keeping only items accepted by `is_available`, and dropping
    /// any group that ends up with fewer than 2 entries (no usable conversion target).
    pub fn filter_available(&self, is_available: impl Fn(&str) -> bool) -> Self {
        let mut out = Self::new();
        for (id, items) in &self.groups {
            let filtered: Vec<ChiselingEntry> = items
                .iter()
                .filter(|it| is_available(it))
                .cloned()
                .map(ChiselingEntry::item)
                .collect();
            if filtered.len() >= 2 {
                out.insert_recipe(ChiselingRecipe {
                    id: id.clone(),
                    entries: filtered,
                    overwrite: false,
                });
            }
        }
        out
    }

    /// List all group ids in deterministic sorted order.
    pub fn group_ids(&self) -> Vec<&str> {
        self.groups.keys().map(String::as_str).collect()
    }

    /// Look up the entries belonging to a specific group id.
    pub fn group(&self, id: &str) -> Option<&[String]> {
        self.groups.get(id).map(Vec::as_slice)
    }

    /// Return the normalized base item for a specific group id, if known.
    pub fn base_of_group(&self, id: &str) -> Option<&str> {
        self.bases.get(id).map(String::as_str)
    }

    /// Return the sorted group ids containing `item_id`.
    pub fn groups_for(&self, item_id: &str) -> Vec<&str> {
        let Some(norm) = normalize_id(item_id) else {
            return Vec::new();
        };
        self.item_to_groups
            .get(&norm)
            .map(|groups| groups.iter().map(String::as_str).collect())
            .unwrap_or_default()
    }

    /// Return the sorted group ids shared by both `from_item` and `to_item` (excluding self).
    pub fn shared_groups(&self, from_item: &str, to_item: &str) -> Vec<&str> {
        let (Some(from), Some(to)) = (normalize_id(from_item), normalize_id(to_item)) else {
            return Vec::new();
        };
        if from == to {
            return Vec::new();
        }
        let (Some(from_groups), Some(to_groups)) = (
            self.item_to_groups.get(&from),
            self.item_to_groups.get(&to),
        ) else {
            return Vec::new();
        };
        from_groups
            .iter()
            .filter(|g| to_groups.contains(*g))
            .map(String::as_str)
            .collect()
    }

    /// Return every unique variant reachable from `item_id` across all groups containing it.
    pub fn variants_for(&self, item_id: &str, include_self: bool) -> Vec<String> {
        let Some(norm) = normalize_id(item_id) else {
            return Vec::new();
        };
        let Some(groups) = self.item_to_groups.get(&norm) else {
            return Vec::new();
        };
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for gid in groups {
            if let Some(items) = self.groups.get(gid) {
                for it in items {
                    if !include_self && it == &norm {
                        continue;
                    }
                    if seen.insert(it.as_str()) {
                        out.push(it.clone());
                    }
                }
            }
        }
        out
    }

    /// Whether `from_item` can be chiseled into `to_item` (both belong to at least one shared group).
    pub fn can_chisel(&self, from_item: &str, to_item: &str) -> bool {
        let (Some(from), Some(to)) = (normalize_id(from_item), normalize_id(to_item)) else {
            return false;
        };
        if from == to {
            return false;
        }
        let Some(from_groups) = self.item_to_groups.get(&from) else {
            return false;
        };
        let Some(to_groups) = self.item_to_groups.get(&to) else {
            return false;
        };
        from_groups.iter().any(|g| to_groups.contains(g))
    }

    /// Compute the 1:1 chiseling output for `count` of `from_item` converted into `to_item`.
    pub fn convert(&self, from_item: &str, count: u32, to_item: &str) -> Option<(String, u32)> {
        if count == 0 || !self.can_chisel(from_item, to_item) {
            return None;
        }
        let to = normalize_id(to_item)?;
        Some((to, count))
    }

    /// Compute summary metrics for this index.
    pub fn stats(&self) -> IndexStats {
        let unique_bases: BTreeSet<&str> = self.bases.values().map(String::as_str).collect();
        let total_entries: usize = self.groups.values().map(Vec::len).sum();
        let chipped_items = self
            .item_to_groups
            .keys()
            .filter(|id| id_namespace(id) == CHIPPED_NAMESPACE)
            .count();
        IndexStats {
            groups: self.groups.len(),
            unique_bases: unique_bases.len(),
            unique_items: self.item_to_groups.len(),
            total_entries,
            duplicates_merged: self.duplicates_merged,
            chipped_items,
        }
    }

    /// Clear all loaded groups and counters.
    pub fn clear(&mut self) {
        self.groups.clear();
        self.bases.clear();
        self.item_to_groups.clear();
        self.duplicates_merged = 0;
    }

    /// Return a paginated slice of group ids (`page` is 1-based).
    pub fn paginate_groups(&self, page: usize, page_size: usize) -> Vec<&str> {
        if page == 0 || page_size == 0 {
            return Vec::new();
        }
        let start = (page - 1).saturating_mul(page_size);
        self.groups
            .keys()
            .skip(start)
            .take(page_size)
            .map(String::as_str)
            .collect()
    }
}

/// Geometry of a scrollbar thumb inside a track of height `track_height`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThumbMetrics {
    /// Distance in pixels from the top of the track to the top of the thumb.
    pub top: f32,
    /// Height of the thumb in pixels (minimum 12 px or full track if smaller).
    pub height: f32,
}

/// Clean-room scrollbar state for large chiseling variant grids (e.g. 79 mud variants).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScrollState {
    /// Number of grid columns per row.
    pub columns: usize,
    /// Number of rows visible simultaneously.
    pub visible_rows: usize,
    /// Total number of items in the list.
    pub total_items: usize,
    /// Current top visible row index.
    pub row_offset: usize,
}

impl ScrollState {
    /// Create a new clamped scroll state.
    pub fn new(columns: usize, visible_rows: usize, total_items: usize) -> Self {
        Self {
            columns: columns.max(1),
            visible_rows: visible_rows.max(1),
            total_items,
            row_offset: 0,
        }
    }

    /// Total number of rows needed for `total_items`.
    pub fn total_rows(&self) -> usize {
        self.total_items.div_ceil(self.columns)
    }

    /// Maximum valid `row_offset`.
    pub fn max_row_offset(&self) -> usize {
        self.total_rows().saturating_sub(self.visible_rows)
    }

    /// Whether a scrollbar is needed.
    pub fn needs_scrollbar(&self) -> bool {
        self.max_row_offset() > 0
    }

    /// Clamp `row_offset` into `[0, max_row_offset()]`.
    pub fn clamp(&mut self) {
        let max = self.max_row_offset();
        if self.row_offset > max {
            self.row_offset = max;
        }
    }

    /// Update `total_items` and re-clamp.
    pub fn set_total_items(&mut self, total_items: usize) {
        self.total_items = total_items;
        self.clamp();
    }

    /// Scroll by `delta_rows` (positive scrolls down, negative scrolls up) and clamp.
    pub fn scroll_by(&mut self, delta_rows: i32) {
        let next = (self.row_offset as i64).saturating_add(i64::from(delta_rows));
        let clamped = next.clamp(0, self.max_row_offset() as i64);
        self.row_offset = clamped as usize;
    }

    /// Range of item indices currently visible in the viewport.
    pub fn visible_range(&self) -> Range<usize> {
        let start = (self.row_offset.saturating_mul(self.columns)).min(self.total_items);
        let count = self.visible_rows.saturating_mul(self.columns);
        let end = start.saturating_add(count).min(self.total_items);
        start..end
    }

    /// Compute scrollbar thumb top offset and height inside `track_height`.
    pub fn thumb_metrics(&self, track_height: f32) -> ThumbMetrics {
        if track_height <= 0.0 {
            return ThumbMetrics { top: 0.0, height: 0.0 };
        }
        let total = self.total_rows();
        if total <= self.visible_rows || total == 0 {
            return ThumbMetrics {
                top: 0.0,
                height: track_height,
            };
        }
        let min_thumb = 12.0_f32.min(track_height);
        let raw_height = track_height * (self.visible_rows as f32 / total as f32);
        let height = raw_height.clamp(min_thumb, track_height);
        let travel = (track_height - height).max(0.0);
        let fraction = self.row_offset as f32 / self.max_row_offset() as f32;
        ThumbMetrics {
            top: travel * fraction.clamp(0.0, 1.0),
            height,
        }
    }

    /// Convert a pointer drag position `thumb_y` (relative to track top) into a row offset.
    pub fn row_offset_from_thumb_y(&self, track_height: f32, thumb_y: f32) -> usize {
        let max = self.max_row_offset();
        if max == 0 || track_height <= 0.0 {
            return 0;
        }
        let metrics = self.thumb_metrics(track_height);
        let travel = (track_height - metrics.height).max(0.0);
        if travel <= 0.0 {
            return 0;
        }
        let fraction = (thumb_y / travel).clamp(0.0, 1.0);
        (fraction * max as f32).round() as usize
    }
}

// ---------------------------------------------------------------------------
// Minimal zero-dependency JSON parser for chiseling_recipes
// ---------------------------------------------------------------------------

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn consume(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, expected: u8) -> Result<(), RecipeError> {
        if self.consume(expected) {
            Ok(())
        } else {
            Err(RecipeError::InvalidJson(format!(
                "expected '{}' at byte {}",
                expected as char, self.pos
            )))
        }
    }

    fn parse_string(&mut self) -> Result<String, RecipeError> {
        self.expect(b'"')?;
        let mut out = String::new();
        while let Some(b) = self.bytes.get(self.pos).copied() {
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let esc = self
                        .bytes
                        .get(self.pos)
                        .copied()
                        .ok_or_else(|| RecipeError::InvalidJson("unterminated escape".into()))?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = self
                                .bytes
                                .get(self.pos..self.pos + 4)
                                .ok_or_else(|| RecipeError::InvalidJson("short \\u escape".into()))?;
                            let hex_str = std::str::from_utf8(hex)
                                .map_err(|_| RecipeError::InvalidJson("bad \\u escape".into()))?;
                            let code = u32::from_str_radix(hex_str, 16)
                                .map_err(|_| RecipeError::InvalidJson("bad \\u hex".into()))?;
                            self.pos += 4;
                            let ch = char::from_u32(code)
                                .ok_or_else(|| RecipeError::InvalidJson("invalid unicode".into()))?;
                            out.push(ch);
                        }
                        other => {
                            return Err(RecipeError::InvalidJson(format!(
                                "unknown escape '\\{}'",
                                other as char
                            )))
                        }
                    }
                }
                _ => {
                    if b < 0x80 {
                        out.push(b as char);
                    } else {
                        let start = self.pos - 1;
                        let s = std::str::from_utf8(&self.bytes[start..])
                            .map_err(|e| RecipeError::InvalidJson(e.to_string()))?;
                        let ch = s
                            .chars()
                            .next()
                            .ok_or_else(|| RecipeError::InvalidJson("bad utf-8".into()))?;
                        self.pos = start + ch.len_utf8();
                        out.push(ch);
                    }
                }
            }
        }
        Err(RecipeError::InvalidJson("unterminated string".into()))
    }

    fn parse_optional_string(&mut self) -> Result<Option<String>, RecipeError> {
        if self.bytes[self.pos..].starts_with(b"null") {
            self.pos += 4;
            Ok(None)
        } else {
            self.parse_string().map(Some)
        }
    }

    fn parse_bool(&mut self) -> Result<bool, RecipeError> {
        if self.bytes[self.pos..].starts_with(b"true") {
            self.pos += 4;
            Ok(true)
        } else if self.bytes[self.pos..].starts_with(b"false") {
            self.pos += 5;
            Ok(false)
        } else {
            Err(RecipeError::InvalidJson(format!(
                "expected boolean at byte {}",
                self.pos
            )))
        }
    }

    fn parse_entries(&mut self) -> Result<Vec<ChiselingEntry>, RecipeError> {
        self.expect(b'[')?;
        let mut entries = Vec::new();
        let mut first = true;
        loop {
            self.skip_ws();
            if self.consume(b']') {
                break;
            }
            if !first {
                self.expect(b',')?;
                self.skip_ws();
            }
            first = false;
            let idx = entries.len();
            entries.push(self.parse_entry(idx)?);
        }
        Ok(entries)
    }

    fn parse_entry(&mut self, index: usize) -> Result<ChiselingEntry, RecipeError> {
        self.expect(b'{')?;
        let mut item: Option<String> = None;
        let mut connecting_item: Option<String> = None;
        let mut slab: Option<String> = None;
        let mut stairs: Option<String> = None;
        let mut first = true;
        loop {
            self.skip_ws();
            if self.consume(b'}') {
                break;
            }
            if !first {
                self.expect(b',')?;
                self.skip_ws();
            }
            first = false;
            let key = self.parse_string()?;
            self.skip_ws();
            self.expect(b':')?;
            self.skip_ws();
            match key.as_str() {
                "item" | "block" => {
                    let val = self.parse_string()?;
                    if key == "item" || item.is_none() {
                        item = Some(val);
                    }
                }
                "connecting_item" | "connecting_block" => {
                    if let Some(val) = self.parse_optional_string()? {
                        if key == "connecting_item" || connecting_item.is_none() {
                            connecting_item = Some(val);
                        }
                    }
                }
                "slab" => {
                    if let Some(val) = self.parse_optional_string()? {
                        slab = Some(val);
                    }
                }
                "stairs" => {
                    if let Some(val) = self.parse_optional_string()? {
                        stairs = Some(val);
                    }
                }
                _ => {
                    self.skip_value()?;
                }
            }
        }
        let raw_item = item.ok_or(RecipeError::InvalidEntry(index))?;
        let norm_item = normalize_id(&raw_item).ok_or(RecipeError::InvalidEntry(index))?;
        Ok(ChiselingEntry {
            item: norm_item,
            connecting_item: connecting_item.and_then(|s| normalize_id(&s)),
            slab: slab.and_then(|s| normalize_id(&s)),
            stairs: stairs.and_then(|s| normalize_id(&s)),
        })
    }

    fn skip_value(&mut self) -> Result<(), RecipeError> {
        self.skip_ws();
        match self.peek() {
            Some(b'"') => {
                let _ = self.parse_string()?;
                Ok(())
            }
            Some(b't') | Some(b'f') => {
                let _ = self.parse_bool()?;
                Ok(())
            }
            Some(b'n') => {
                if self.bytes[self.pos..].starts_with(b"null") {
                    self.pos += 4;
                    Ok(())
                } else {
                    Err(RecipeError::InvalidJson("invalid null".into()))
                }
            }
            Some(b'{') => {
                self.pos += 1;
                let mut first = true;
                loop {
                    self.skip_ws();
                    if self.consume(b'}') {
                        return Ok(());
                    }
                    if !first {
                        self.expect(b',')?;
                        self.skip_ws();
                    }
                    first = false;
                    let _ = self.parse_string()?;
                    self.skip_ws();
                    self.expect(b':')?;
                    self.skip_value()?;
                }
            }
            Some(b'[') => {
                self.pos += 1;
                let mut first = true;
                loop {
                    self.skip_ws();
                    if self.consume(b']') {
                        return Ok(());
                    }
                    if !first {
                        self.expect(b',')?;
                    }
                    first = false;
                    self.skip_value()?;
                }
            }
            Some(b'-' | b'0'..=b'9') => {
                while let Some(b) = self.peek() {
                    if matches!(b, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                Ok(())
            }
            Some(other) => Err(RecipeError::InvalidJson(format!(
                "unexpected byte '{}' at {}",
                other as char, self.pos
            ))),
            None => Err(RecipeError::InvalidJson("unexpected eof".into())),
        }
    }
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}
