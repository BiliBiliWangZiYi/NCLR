//! Thin helpers bridging `rules.rs` and Horizon host traits.

use crate::rules::{
    self, ChiselingIndex, ChiselingRecipe, IndexStats, CHIPPED_NAMESPACE, RECHISELED_NAMESPACE,
    RECIPE_TYPE,
};
use mod_api::*;

/// Parsed recipes gathered from `data/*/chiseling_recipes/*.json` via `ServerReloadListener`.
#[derive(Clone, Debug, Default)]
pub struct ReloadSnapshot {
    /// Whether the server reload listener has applied at least once.
    pub applied: bool,
    /// Number of `chiseling_recipes` JSON files presented by the reload context.
    pub seen: usize,
    /// Number of `chiseling_recipes` files that failed to parse.
    pub invalid: usize,
    /// Successfully parsed recipes in deterministic resource-ID order.
    pub recipes: Vec<ChiselingRecipe>,
}

/// Recipes and peer-mod state observed from the Horizon `Host`.
#[derive(Clone, Debug, Default)]
pub struct HostSnapshot {
    /// Whether `chipped` is loaded in this process.
    pub chipped_loaded: bool,
    /// Whether `rechiseled` is loaded in this process.
    pub rechiseled_loaded: bool,
    /// Number of `rechiseled:chiseling` recipes returned by `host.recipes_of_type`.
    pub recipes_seen: usize,
    /// Number of host recipes that failed to parse as valid chiseling JSON.
    pub recipes_invalid: usize,
    /// Number of registered items in the `chipped:` namespace visible on the host.
    pub chipped_items_registered: usize,
    /// Successfully parsed recipes from `host.recipes_of_type`.
    pub recipes: Vec<ChiselingRecipe>,
}

/// Combined runtime snapshot reported by `/rechiseled_chipped status`.
#[derive(Clone, Debug, Default)]
pub struct SyncSnapshot {
    /// Whether the `ServerReloadListener` for `chiseling_recipes` has applied.
    pub reload_applied: bool,
    /// Number of files seen by the `ServerReloadListener`.
    pub reload_seen: usize,
    /// Number of invalid files skipped by the `ServerReloadListener`.
    pub reload_invalid: usize,
    /// Whether `chipped` is loaded in this process.
    pub chipped_loaded: bool,
    /// Whether `rechiseled` is loaded in this process.
    pub rechiseled_loaded: bool,
    /// Number of `rechiseled:chiseling` recipes returned by `host.recipes_of_type`.
    pub recipes_seen: usize,
    /// Number of host recipes that failed to parse as valid chiseling JSON.
    pub recipes_invalid: usize,
    /// Number of registered items in the `chipped:` namespace visible on the host.
    pub chipped_items_registered: usize,
    /// Aggregated index stats after merging reload-listener and host recipes.
    pub stats: IndexStats,
}

/// Read all `data/*/chiseling_recipes/*.json` files from a `ServerReloadContext`.
pub fn load_from_reload_context(context: &ServerReloadContext) -> ReloadSnapshot {
    let mut seen = 0usize;
    let mut invalid = 0usize;
    let mut recipes = Vec::new();

    for id in context.list() {
        let Some(bytes) = context.read(id) else {
            continue;
        };
        seen += 1;
        let recipe_id = id.to_string();
        match rules::parse_chiseling_recipe_bytes(&recipe_id, bytes) {
            Ok(parsed) => recipes.push(parsed),
            Err(_) => invalid += 1,
        }
    }

    ReloadSnapshot {
        applied: true,
        seen,
        invalid,
        recipes,
    }
}

/// Inspect the host's loaded mods, items, and `rechiseled:chiseling` recipes.
pub fn collect_from_host(host: &dyn Host) -> HostSnapshot {
    let mods = host.loaded_mod_ids();
    let chipped_loaded = mods.iter().any(|m| m == CHIPPED_NAMESPACE);
    let rechiseled_loaded = mods.iter().any(|m| m == RECHISELED_NAMESPACE);
    let chipped_items_registered = host
        .item_ids()
        .iter()
        .filter(|id| id.namespace() == CHIPPED_NAMESPACE)
        .count();

    let mut recipes_seen = 0usize;
    let mut recipes_invalid = 0usize;
    let mut recipes = Vec::new();

    for recipe in host.recipes_of_type(RECIPE_TYPE).iter() {
        recipes_seen += 1;
        let raw = recipe.json.to_string();
        match rules::parse_chiseling_recipe_json(&recipe.id, &raw) {
            Ok(parsed) => recipes.push(parsed),
            Err(_) => recipes_invalid += 1,
        }
    }

    HostSnapshot {
        chipped_loaded,
        rechiseled_loaded,
        recipes_seen,
        recipes_invalid,
        chipped_items_registered,
        recipes,
    }
}

/// Rebuild a merged `ChiselingIndex` and combined `SyncSnapshot` from both sources.
pub fn merge_sources(
    reload: &ReloadSnapshot,
    host: &HostSnapshot,
) -> (ChiselingIndex, SyncSnapshot) {
    let mut index = ChiselingIndex::new();
    for recipe in &reload.recipes {
        index.insert_recipe(recipe.clone());
    }
    for recipe in &host.recipes {
        index.insert_recipe(recipe.clone());
    }
    let stats = index.stats();
    let snap = SyncSnapshot {
        reload_applied: reload.applied,
        reload_seen: reload.seen,
        reload_invalid: reload.invalid,
        chipped_loaded: host.chipped_loaded,
        rechiseled_loaded: host.rechiseled_loaded,
        recipes_seen: host.recipes_seen,
        recipes_invalid: host.recipes_invalid,
        chipped_items_registered: host.chipped_items_registered,
        stats,
    };
    (index, snap)
}

/// Send a feedback line to the current command source.
pub fn feedback(host: &mut dyn ServerHost, text: impl Into<String>) {
    let _ = host.commands().feedback(Text::literal(text.into()));
}

/// Format a concise single-line status report for `/rechiseled_chipped status`.
pub fn format_status(snap: &SyncSnapshot) -> String {
    format!(
        "rechiseled_chipped: jar_layer={} ({} upstream recipes, {} chipped items) | reload_applied={} reload_seen={} reload_invalid={} | chipped={} ({} items) rechiseled={} | seen={} loaded_groups={} unique_bases={} unique_items={} duplicates_merged={} invalid={}",
        rules::RECIPES_PREFIX,
        rules::UPSTREAM_RECIPE_COUNT,
        rules::UPSTREAM_UNIQUE_CHIPPED_ITEMS,
        if snap.reload_applied { "yes" } else { "no" },
        snap.reload_seen,
        snap.reload_invalid,
        if snap.chipped_loaded { "yes" } else { "no" },
        snap.chipped_items_registered,
        if snap.rechiseled_loaded { "yes" } else { "no" },
        snap.recipes_seen,
        snap.stats.groups,
        snap.stats.unique_bases,
        snap.stats.unique_items,
        snap.stats.duplicates_merged,
        snap.recipes_invalid,
    )
}

/// Format a lookup result for `/rechiseled_chipped lookup <item>`.
pub fn format_lookup(item_id: &str, index: &ChiselingIndex) -> String {
    let variants = index.variants_for(item_id, false);
    if variants.is_empty() {
        return format!("rechiseled_chipped: no chiseling variants indexed for {item_id}");
    }
    let groups = index.groups_for(item_id);
    let preview: Vec<&str> = variants.iter().take(8).map(String::as_str).collect();
    let suffix = if variants.len() > preview.len() {
        format!(" (+{} more)", variants.len() - preview.len())
    } else {
        String::new()
    };
    format!(
        "rechiseled_chipped: {} variant(s) for {item_id} in [{}]: {}{}",
        variants.len(),
        groups.join(", "),
        preview.join(", "),
        suffix
    )
}

/// Format a conversion check result for `/rechiseled_chipped check <from> <to>`.
pub fn format_check(from_item: &str, to_item: &str, index: &ChiselingIndex) -> String {
    let shared = index.shared_groups(from_item, to_item);
    if !shared.is_empty() {
        format!(
            "rechiseled_chipped: OK {from_item} -> {to_item} (1:1 via {})",
            shared.join(", ")
        )
    } else {
        format!("rechiseled_chipped: NO shared chiseling group for {from_item} -> {to_item}")
    }
}

/// Format details for a single chiseling group for `/rechiseled_chipped group <group>`.
pub fn format_group(group_id: &str, index: &ChiselingIndex) -> String {
    let Some(entries) = index.group(group_id) else {
        return format!("rechiseled_chipped: group {group_id} not indexed");
    };
    let base = index.base_of_group(group_id).unwrap_or("?");
    let preview: Vec<&str> = entries.iter().take(8).map(String::as_str).collect();
    let suffix = if entries.len() > preview.len() {
        format!(" (+{} more)", entries.len() - preview.len())
    } else {
        String::new()
    };
    format!(
        "rechiseled_chipped: group {group_id} (base={base}, {} entries): {}{}",
        entries.len(),
        preview.join(", "),
        suffix
    )
}

/// Format a page of indexed group ids for `/rechiseled_chipped list <page>`.
pub fn format_list(page: usize, index: &ChiselingIndex) -> String {
    const PAGE_SIZE: usize = 10;
    let slice = index.paginate_groups(page, PAGE_SIZE);
    let total = index.stats().groups;
    let total_pages = total.div_ceil(PAGE_SIZE);
    if slice.is_empty() {
        return format!("rechiseled_chipped: page {page} empty (total groups: {total})");
    }
    format!(
        "rechiseled_chipped: groups page {page}/{total_pages} ({total} total): {}",
        slice.join(", ")
    )
}

/// Extract an identifier string from either `<arg:id>` (`String`) or `<arg:item>` (`Item`).
pub fn id_arg_str(host: &dyn Host, value: &CommandArgumentValue) -> Option<String> {
    match value {
        CommandArgumentValue::String(s) => rules::normalize_id(s),
        CommandArgumentValue::Id(id) => Some(id.to_string()),
        CommandArgumentValue::Item(stack) => Some(stack.item().id(host)),
        _ => None,
    }
}
