//! Pure domain rules for Rechiseled (zero Horizon types; unit-tested in `tests/logic`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::OnceLock;

#[path = "recipes_data.rs"]
pub mod recipes_data;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "rechiseled";

/// The chisel item identifier.
pub const CHISEL_ITEM: &str = "rechiseled:chisel";

/// NBT component key used to persist chisel selection state on the item stack.
pub const STATE_COMPONENT: &str = "rechiseled:state";

/// Number of variant display slots in the 9x6 chisel chest menu (rows 1..6).
pub const MENU_VARIANT_SLOTS: usize = 45;

/// Default maximum stack size for block items.
pub const DEFAULT_MAX_STACK: u32 = 64;

/// Default planar radius for non-sneaking in-world chiseling (1 => 3x3 face).
pub const DEFAULT_CHISEL_RADIUS: i32 = 1;

/// Default max blocks chiseled in a single non-sneaking click (3x3 = 9).
pub const DEFAULT_CHISEL_MAX_BLOCKS: usize = 9;

/// Shape category within a Rechiseled chiseling recipe entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockShape {
    Block,
    Slab,
    Stairs,
}

impl BlockShape {
    pub const ALL: [BlockShape; 3] = [BlockShape::Block, BlockShape::Slab, BlockShape::Stairs];

    pub fn next(self) -> BlockShape {
        match self {
            BlockShape::Block => BlockShape::Slab,
            BlockShape::Slab => BlockShape::Stairs,
            BlockShape::Stairs => BlockShape::Block,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            BlockShape::Block => "block",
            BlockShape::Slab => "slab",
            BlockShape::Stairs => "stairs",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            BlockShape::Block => "Block",
            BlockShape::Slab => "Slab",
            BlockShape::Stairs => "Stairs",
        }
    }

    pub fn from_str_lossy(s: &str) -> BlockShape {
        match s {
            "slab" | "1" => BlockShape::Slab,
            "stairs" | "2" => BlockShape::Stairs,
            _ => BlockShape::Block,
        }
    }

    /// Blockstate properties preserved when replacing a block of this shape in-world.
    pub fn preserved_properties(self) -> &'static [&'static str] {
        match self {
            BlockShape::Block => &["axis"],
            BlockShape::Slab => &["type", "waterlogged"],
            BlockShape::Stairs => &["facing", "half", "shape", "waterlogged"],
        }
    }
}

/// An item paired with its conversion worth in thousandths (1000 = 1.0, 500 = 0.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemWithWorth {
    pub item: &'static str,
    pub worth_milli: u32,
}

/// Lookup result locating an item inside the chiseling catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecipeMatch {
    pub family_idx: usize,
    pub entry_idx: usize,
    pub shape: BlockShape,
    pub connecting: bool,
    pub worth_milli: u32,
}

/// A variant row displayed in the chisel menu for a given `(family, shape, connecting)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayVariant {
    pub entry_idx: usize,
    pub item: &'static str,
    pub worth_milli: u32,
    pub is_connecting: bool,
}

/// Result of converting `source_count` items into a target variant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionResult {
    pub output_item: &'static str,
    pub output_count: u32,
    pub consumed_source: u32,
    pub remainder_count: u32,
}

/// Fast read-only index over all 44 Rechiseled chiseling families.
pub struct RecipeIndex {
    by_item: HashMap<&'static str, RecipeMatch>,
    family_by_id: HashMap<&'static str, usize>,
    rechiseled_count: usize,
}

impl RecipeIndex {
    /// Global singleton index built once from the generated ATM10A catalog.
    pub fn global() -> &'static RecipeIndex {
        static INDEX: OnceLock<RecipeIndex> = OnceLock::new();
        INDEX.get_or_init(RecipeIndex::build)
    }

    fn build() -> Self {
        let mut by_item = HashMap::new();
        let mut family_by_id = HashMap::new();
        let mut rechiseled_count = 0usize;

        let mut insert_slot = |item: Option<(&'static str, u32)>, m: RecipeMatch| {
            if let Some((id, worth)) = item {
                let entry = RecipeMatch { worth_milli: worth, ..m };
                if by_item.insert(id, entry).is_none() && id.starts_with("rechiseled:") {
                    rechiseled_count += 1;
                }
            }
        };

        for (family_idx, fam) in recipes_data::FAMILIES.iter().enumerate() {
            family_by_id.insert(fam.id, family_idx);
            for (entry_idx, e) in fam.entries.iter().enumerate() {
                insert_slot(
                    e.block,
                    RecipeMatch {
                        family_idx,
                        entry_idx,
                        shape: BlockShape::Block,
                        connecting: false,
                        worth_milli: 1000,
                    },
                );
                insert_slot(
                    e.connecting_block,
                    RecipeMatch {
                        family_idx,
                        entry_idx,
                        shape: BlockShape::Block,
                        connecting: true,
                        worth_milli: 1000,
                    },
                );
                insert_slot(
                    e.slab,
                    RecipeMatch {
                        family_idx,
                        entry_idx,
                        shape: BlockShape::Slab,
                        connecting: false,
                        worth_milli: 500,
                    },
                );
                insert_slot(
                    e.connecting_slab,
                    RecipeMatch {
                        family_idx,
                        entry_idx,
                        shape: BlockShape::Slab,
                        connecting: true,
                        worth_milli: 500,
                    },
                );
                insert_slot(
                    e.stairs,
                    RecipeMatch {
                        family_idx,
                        entry_idx,
                        shape: BlockShape::Stairs,
                        connecting: false,
                        worth_milli: 1000,
                    },
                );
                insert_slot(
                    e.connecting_stairs,
                    RecipeMatch {
                        family_idx,
                        entry_idx,
                        shape: BlockShape::Stairs,
                        connecting: true,
                        worth_milli: 1000,
                    },
                );
            }
        }

        Self { by_item, family_by_id, rechiseled_count }
    }

    pub fn family_count(&self) -> usize {
        recipes_data::FAMILIES.len()
    }

    pub fn entry_count(&self) -> usize {
        recipes_data::FAMILIES.iter().map(|f| f.entries.len()).sum()
    }

    pub fn item_count(&self) -> usize {
        self.by_item.len()
    }

    pub fn rechiseled_item_count(&self) -> usize {
        self.rechiseled_count
    }

    pub fn family(&self, idx: usize) -> Option<&'static recipes_data::RawFamily> {
        recipes_data::FAMILIES.get(idx)
    }

    pub fn family_index_by_id(&self, id: &str) -> Option<usize> {
        self.family_by_id.get(id).copied().or_else(|| {
            let prefixed = if id.contains(':') { id.to_string() } else { format!("rechiseled:{id}") };
            self.family_by_id.get(prefixed.as_str()).copied()
        })
    }

    pub fn lookup(&self, item_id: &str) -> Option<RecipeMatch> {
        self.by_item.get(item_id).copied()
    }

    /// Resolve a user/command item identifier against the index, tolerating bare names
    /// and Brigadier's default `minecraft:` prefix for `rechiseled:*` blocks.
    pub fn resolve_id(&self, raw: &str) -> Option<&'static str> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some((k, _)) = self.by_item.get_key_value(trimmed) {
            return Some(*k);
        }
        let bare = trimmed.strip_prefix("minecraft:").unwrap_or(trimmed);
        if !bare.contains(':') {
            let candidate = format!("rechiseled:{bare}");
            if let Some((k, _)) = self.by_item.get_key_value(candidate.as_str()) {
                return Some(*k);
            }
        }
        None
    }

    /// Resolve the item & worth for `(family_idx, entry_idx, shape, connecting)`.
    /// When `allow_fallback` is true, falls back to the opposite connecting flag if missing.
    pub fn entry_item(
        &self,
        family_idx: usize,
        entry_idx: usize,
        shape: BlockShape,
        connecting: bool,
        allow_fallback: bool,
    ) -> Option<ItemWithWorth> {
        let entry = recipes_data::FAMILIES.get(family_idx)?.entries.get(entry_idx)?;
        let (primary, fallback) = match shape {
            BlockShape::Block if connecting => (entry.connecting_block, entry.block),
            BlockShape::Block => (entry.block, entry.connecting_block),
            BlockShape::Slab if connecting => (entry.connecting_slab, entry.slab),
            BlockShape::Slab => (entry.slab, entry.connecting_slab),
            BlockShape::Stairs if connecting => (entry.connecting_stairs, entry.stairs),
            BlockShape::Stairs => (entry.stairs, entry.connecting_stairs),
        };
        let picked = primary.or(if allow_fallback { fallback } else { None })?;
        Some(ItemWithWorth { item: picked.0, worth_milli: picked.1 })
    }

    /// Build the list of variants for a given family, shape, and connecting preference.
    /// Entries without a connecting variant still appear with their base item (matching
    /// Rechiseled's behavior where vanilla blocks & mosaic stay visible in connecting mode).
    pub fn variants(&self, family_idx: usize, shape: BlockShape, connecting: bool) -> Vec<DisplayVariant> {
        let Some(fam) = recipes_data::FAMILIES.get(family_idx) else { return Vec::new() };
        let mut out = Vec::with_capacity(fam.entries.len());
        for (entry_idx, entry) in fam.entries.iter().enumerate() {
            let (preferred, fallback, pref_conn) = match shape {
                BlockShape::Block if connecting => (entry.connecting_block, entry.block, true),
                BlockShape::Block => (entry.block, entry.connecting_block, false),
                BlockShape::Slab if connecting => (entry.connecting_slab, entry.slab, true),
                BlockShape::Slab => (entry.slab, entry.connecting_slab, false),
                BlockShape::Stairs if connecting => (entry.connecting_stairs, entry.stairs, true),
                BlockShape::Stairs => (entry.stairs, entry.connecting_stairs, false),
            };
            if let Some((item, worth_milli)) = preferred {
                out.push(DisplayVariant { entry_idx, item, worth_milli, is_connecting: pref_conn });
            } else if let Some((item, worth_milli)) = fallback {
                out.push(DisplayVariant { entry_idx, item, worth_milli, is_connecting: !pref_conn });
            }
        }
        out
    }

    /// Compute the exact Rechiseled conversion result between `source_id` and a target entry.
    pub fn convert(
        &self,
        source_id: &str,
        source_count: u32,
        target_family_idx: usize,
        target_entry_idx: usize,
        target_shape: BlockShape,
        target_connecting: bool,
        max_stack: u32,
    ) -> Option<ConversionResult> {
        if source_count == 0 || max_stack == 0 {
            return None;
        }
        let src = self.lookup(source_id)?;
        if src.family_idx != target_family_idx {
            return None;
        }
        let target = self.entry_item(target_family_idx, target_entry_idx, target_shape, target_connecting, true)?;
        convert_by_worth(src.worth_milli, source_count, target.worth_milli, target.item, max_stack)
    }

    /// Compute conversion directly from source item ID to target item ID (same family).
    pub fn convert_to_id(
        &self,
        source_id: &str,
        source_count: u32,
        target_id: &str,
        max_stack: u32,
    ) -> Option<ConversionResult> {
        let src = self.lookup(source_id)?;
        let dst = self.lookup(target_id)?;
        if src.family_idx != dst.family_idx {
            return None;
        }
        self.convert(
            source_id,
            source_count,
            dst.family_idx,
            dst.entry_idx,
            dst.shape,
            dst.connecting,
            max_stack,
        )
    }

    /// Cycle an item forward/backward through variants in its own family and shape.
    pub fn cycle_variant(&self, item_id: &str, delta: i32) -> Option<&'static str> {
        let m = self.lookup(item_id)?;
        let variants = self.variants(m.family_idx, m.shape, m.connecting);
        if variants.len() <= 1 {
            return None;
        }
        let pos = variants.iter().position(|v| v.entry_idx == m.entry_idx)?;
        let len = variants.len() as i32;
        let next = ((pos as i32 + delta).rem_euclid(len)) as usize;
        Some(variants[next].item)
    }

    /// All family IDs sorted in catalog order.
    pub fn family_ids(&self) -> Vec<&'static str> {
        recipes_data::FAMILIES.iter().map(|f| f.id).collect()
    }
}

/// Pure fixed-point worth conversion matching Rechiseled's integer ratio rules.
///
/// Guarantees `consumed_source * source_worth >= output_count * target_worth` and never
/// produces more than `max_stack` output items.
pub fn convert_by_worth(
    source_worth_milli: u32,
    source_count: u32,
    target_worth_milli: u32,
    output_item: &'static str,
    max_stack: u32,
) -> Option<ConversionResult> {
    if source_worth_milli == 0 || target_worth_milli == 0 || source_count == 0 || max_stack == 0 {
        return None;
    }
    let total_worth = u64::from(source_count) * u64::from(source_worth_milli);
    let raw_out = total_worth / u64::from(target_worth_milli);
    let out_count = raw_out.min(u64::from(max_stack));
    if out_count == 0 {
        return None;
    }
    let used_worth = out_count * u64::from(target_worth_milli);
    let consumed = used_worth.div_ceil(u64::from(source_worth_milli));
    if consumed > u64::from(source_count) {
        return None;
    }
    let consumed_source = consumed as u32;
    Some(ConversionResult {
        output_item,
        output_count: out_count as u32,
        consumed_source,
        remainder_count: source_count - consumed_source,
    })
}

/// Exact source items consumed when `inserted_output` target items were actually inserted
/// (rounds up so worth is never created out of thin air during partial inventory inserts).
pub fn partial_consumed_source(
    source_worth_milli: u32,
    target_worth_milli: u32,
    inserted_output: u32,
) -> u32 {
    if source_worth_milli == 0 || target_worth_milli == 0 || inserted_output == 0 {
        return 0;
    }
    let used_worth = u64::from(inserted_output) * u64::from(target_worth_milli);
    used_worth.div_ceil(u64::from(source_worth_milli)) as u32
}

/// Persisted selection & UI state for a chisel item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChiselState {
    pub family_idx: Option<usize>,
    pub entry_idx: usize,
    pub shape: BlockShape,
    pub connecting: bool,
    pub page: usize,
    pub selected_target: Option<String>,
}

impl Default for ChiselState {
    fn default() -> Self {
        Self {
            family_idx: None,
            entry_idx: 0,
            shape: BlockShape::Block,
            connecting: true,
            page: 0,
            selected_target: None,
        }
    }
}

impl ChiselState {
    /// Update state to target a specific item ID if it belongs to a known recipe family.
    pub fn select_item(&mut self, item_id: &str) -> bool {
        let Some(m) = RecipeIndex::global().lookup(item_id) else {
            return false;
        };
        if self.family_idx != Some(m.family_idx) {
            self.page = 0;
        }
        self.family_idx = Some(m.family_idx);
        self.entry_idx = m.entry_idx;
        self.shape = m.shape;
        self.connecting = m.connecting;
        self.selected_target = Some(item_id.to_string());
        true
    }

    /// Encode state deterministically for storage in an item data component.
    pub fn encode(&self) -> String {
        let fam = self.family_idx.map(|i| i.to_string()).unwrap_or_default();
        let conn = if self.connecting { '1' } else { '0' };
        let target = self.selected_target.as_deref().unwrap_or("");
        format!("{}|{}|{}|{}|{}|{}", fam, self.entry_idx, self.shape.as_str(), conn, self.page, target)
    }

    /// Decode a previously encoded state string.
    pub fn decode(raw: &str) -> Self {
        let mut parts = raw.splitn(6, '|');
        let family_idx = parts.next().and_then(|s| if s.is_empty() { None } else { s.parse::<usize>().ok() });
        let entry_idx = parts.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
        let shape = parts.next().map(BlockShape::from_str_lossy).unwrap_or(BlockShape::Block);
        let connecting = parts.next().map(|s| s != "0").unwrap_or(true);
        let page = parts.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
        let selected_target = parts.next().filter(|s| !s.is_empty()).map(ToString::to_string);
        Self { family_idx, entry_idx, shape, connecting, page, selected_target }
    }

    /// Total pages for the active family/shape/connecting variant list.
    pub fn page_count(&self, total_variants: usize) -> usize {
        if total_variants == 0 {
            1
        } else {
            total_variants.div_ceil(MENU_VARIANT_SLOTS)
        }
    }

    /// Clamp `page` into the valid range for `total_variants`.
    pub fn clamp_page(&mut self, total_variants: usize) {
        let max_page = self.page_count(total_variants).saturating_sub(1);
        if self.page > max_page {
            self.page = max_page;
        }
    }
}

/// Find chiselable block positions in the 2D plane perpendicular to `face` (4-connected BFS).
///
/// Mirrors Rechiseled's `ChiselItem.findChiselableBlocks`:
/// - When `sneaking` is true, returns only `[origin]`.
/// - Otherwise floods along the two tangent axes of `face`, within `[-max_radius, +max_radius]`
///   of `origin`, stopping at `max_blocks` matches.
pub fn find_chiselable_positions<F>(
    origin: [i32; 3],
    face: [i32; 3],
    sneaking: bool,
    max_radius: i32,
    max_blocks: usize,
    mut is_match: F,
) -> Vec<[i32; 3]>
where
    F: FnMut([i32; 3]) -> bool,
{
    if max_blocks == 0 || !is_match(origin) {
        return Vec::new();
    }
    if sneaking || max_radius <= 0 {
        return vec![origin];
    }

    let dirs: [[i32; 3]; 4] = if face[1] != 0 {
        // Horizontal plane (top/bottom face)
        [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
    } else if face[0] != 0 {
        // YZ plane (east/west face)
        [[0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]]
    } else {
        // XY plane (north/south face, default)
        [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0]]
    };

    let mut out = Vec::with_capacity(max_blocks.min(16));
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    visited.insert(origin);
    queue.push_back(origin);

    while let Some(pos) = queue.pop_front() {
        out.push(pos);
        if out.len() >= max_blocks {
            break;
        }
        for d in dirs {
            let next = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
            if (next[0] - origin[0]).abs() > max_radius
                || (next[1] - origin[1]).abs() > max_radius
                || (next[2] - origin[2]).abs() > max_radius
            {
                continue;
            }
            if !visited.insert(next) {
                continue;
            }
            if is_match(next) {
                queue.push_back(next);
            }
        }
    }

    out
}

/// Produce a readable display name derived purely from a block/item identifier
/// (clean-room alternative when upstream lang files are not loaded).
pub fn human_name(item_id: &str) -> String {
    let path = item_id.split_once(':').map(|(_, p)| p).unwrap_or(item_id);
    let (base, suffix) = if let Some(s) = path.strip_suffix("_connecting") {
        (s, " (Connecting)")
    } else {
        (path, "")
    };
    let words: Vec<String> = base
        .split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
            }
        })
        .collect();
    format!("{}{}", words.join(" "), suffix)
}

/// Validate a namespaced or path-like identifier string.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}
