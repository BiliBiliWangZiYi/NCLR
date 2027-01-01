//! Thin host glue bridging Ars Unification rules and Horizon's `ServerHost` API.

use crate::parser;
use crate::rules::{
    self, Config, ProcessorKind, RecipeCache, UnificationKind, UnificationReport, UnifiedRecipe,
};
use mod_api::*;
use std::collections::BTreeSet;
use std::sync::Mutex;

/// Server-side runtime state held by the mod.
pub struct ModState {
    pub config: Config,
    pub cut_cache: RecipeCache,
    pub press_cache: RecipeCache,
    pub crush_cache: RecipeCache,
    pub reload_count: u64,
    pub unified_recipes: Vec<UnifiedRecipe>,
    pub last_loaded_sources: usize,
    pub last_scanned_recipes: usize,
    pub last_report_summary: String,
}

impl Default for ModState {
    fn default() -> Self {
        Self {
            config: Config::default(),
            cut_cache: RecipeCache::new(8),
            press_cache: RecipeCache::new(8),
            crush_cache: RecipeCache::new(8),
            reload_count: 0,
            unified_recipes: Vec::new(),
            last_loaded_sources: 0,
            last_scanned_recipes: 0,
            last_report_summary: "no unification pass run yet".to_owned(),
        }
    }
}

/// Command usages registered under `/ars_unification`.
pub const COMMANDS: &[&str] = &[
    "ars_unification status",
    "ars_unification config",
    "ars_unification processors",
    "ars_unification processor <key:word> <priority:integer>",
    "ars_unification tier <tier:integer>",
    "ars_unification mechanical <enabled:boolean>",
    "ars_unification exclude <pattern:text>",
    "ars_unification exceptions",
    "ars_unification exceptions clear",
    "ars_unification cache",
    "ars_unification cache clear",
    "ars_unification preview <kind:word> <aoe:number> <pierce:integer>",
    "ars_unification unify",
    "ars_unification recipes",
    "ars_unification lookup <kind:word> <item:id>",
    "ars_unification simulate <kind:word> <item:id> <count:integer>",
];

/// Extract a command argument that may arrive as either `String`, `Id`, or non-tag `ResourceOrTag`.
fn arg_id_or_string(command: &CommandInvocation, name: &str) -> Option<String> {
    match command.argument(name)? {
        CommandArgumentValue::String(s) => Some(s.clone()),
        CommandArgumentValue::Id(id) => Some(id.to_string()),
        CommandArgumentValue::ResourceOrTag { tag: false, id } => Some(id.to_string()),
        _ => None,
    }
}

/// Run a real cross-mod unification pass against Horizon's live `Host::recipes_of_type`
/// and `Host::tags` tables.
pub fn run_unification(host: &dyn ServerHost, state: &Mutex<ModState>) -> String {
    let loaded_mods: BTreeSet<String> = host.loaded_mod_ids().into_iter().collect();
    let available_types: BTreeSet<String> = host.recipe_types().iter().cloned().collect();
    run_unification_from_source(
        state,
        &loaded_mods,
        &available_types,
        |rtype| {
            host.recipes_of_type(rtype)
                .iter()
                .map(|r| (r.id.clone(), (*r.json).clone()))
                .collect()
        },
        |tag_id| {
            let normalized = tag_id.strip_prefix('#').unwrap_or(tag_id);
            let Ok(id) = Identifier::parse(normalized) else {
                return Vec::new();
            };
            let Some(tag_key) = host.tags().key(&id) else {
                return Vec::new();
            };
            host.tags()
                .items(tag_key)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|k| {
                    let name = k.id(host);
                    (!name.is_empty()).then_some(name)
                })
                .collect()
        },
    )
}

/// Pure testable core of `run_unification`, generic over any recipe-type reader and tag expander.
pub fn run_unification_from_source<F, T>(
    state: &Mutex<ModState>,
    loaded_mods: &BTreeSet<String>,
    available_types: &BTreeSet<String>,
    mut read_recipes: F,
    mut expand_tag: T,
) -> String
where
    F: FnMut(&str) -> Vec<(String, mod_api::serde_json::Value)>,
    T: FnMut(&str) -> Vec<String>,
{
    let (config, active_procs) = {
        let Ok(guard) = state.lock() else {
            return "ars_unification unify: state lock poisoned".to_owned();
        };
        let active = guard.config.active_processors(loaded_mods);
        (guard.config.clone(), active)
    };

    // Read existing target recipe inputs for deduplication.
    let mut existing_crush = BTreeSet::new();
    let mut existing_cut = BTreeSet::new();
    let mut existing_press = BTreeSet::new();

    for (recipe_type, target_set) in [
        (rules::CRUSH_RECIPE_TYPE, &mut existing_crush),
        (rules::CUT_RECIPE_TYPE, &mut existing_cut),
        (rules::PRESS_RECIPE_TYPE, &mut existing_press),
    ] {
        if available_types.contains(recipe_type) {
            for (_id, json) in read_recipes(recipe_type) {
                for item in parser::extract_existing_inputs_with_tags(&json, &mut expand_tag) {
                    target_set.insert(item);
                }
            }
        }
    }

    // Read and parse candidate recipes from every active source mod whose recipe type is loaded.
    let mut source_recipes = Vec::new();
    let mut matched_types = 0usize;
    for (proc_kind, _prio) in &active_procs {
        let rtype = proc_kind.source_recipe_type(config.integrateddynamics_use_mechanical);
        if !available_types.contains(rtype) {
            continue;
        }
        matched_types += 1;
        for (id, json) in read_recipes(rtype) {
            if let Some(parsed) =
                parser::parse_source_recipe_with_tags(*proc_kind, &id, &json, &mut expand_tag)
            {
                source_recipes.push(parsed);
            }
        }
    }

    let scanned = source_recipes.len();
    let report: UnificationReport = rules::unify_recipes(
        &config,
        loaded_mods,
        &existing_crush,
        &existing_cut,
        &existing_press,
        &source_recipes,
    );

    let crush_count = report
        .recipes
        .iter()
        .filter(|r| r.kind == UnificationKind::Crush)
        .count();
    let cut_count = report
        .recipes
        .iter()
        .filter(|r| r.kind == UnificationKind::Cut)
        .count();
    let press_count = report
        .recipes
        .iter()
        .filter(|r| r.kind == UnificationKind::Press)
        .count();

    let summary = format!(
        "ars_unification unify: emitted={} (crush={}, cut={}, press={}), scanned={}, active_processors={}, matched_recipe_types={}, skipped_dup={}, skipped_excluded={}, skipped_filtered={}",
        report.recipes.len(),
        crush_count,
        cut_count,
        press_count,
        scanned,
        active_procs.len(),
        matched_types,
        report.skipped_duplicate,
        report.skipped_excluded,
        report.skipped_filtered,
    );

    if let Ok(mut guard) = state.lock() {
        guard.unified_recipes = report.recipes;
        guard.last_loaded_sources = active_procs.len();
        guard.last_scanned_recipes = scanned;
        guard.cut_cache.clear();
        guard.press_cache.clear();
        guard.crush_cache.clear();
        guard.last_report_summary = summary.clone();
    }

    summary
}

/// Dispatch a parsed `/ars_unification` command against `state` (and `host` for live queries).
/// Returns `Some(message)` when the command belongs to this mod.
pub fn handle_command(
    host: &dyn ServerHost,
    state: &Mutex<ModState>,
    command: &CommandInvocation,
) -> Option<String> {
    let first = command.literals.first()?.as_str();
    if first != rules::MOD_ID {
        return None;
    }
    let sub = command.literals.get(1).map(|s| s.as_str()).unwrap_or("status");

    // `unify` reads host recipes before locking state, so handle it first.
    if sub == "unify" {
        return Some(run_unification(host, state));
    }

    let mut guard = state.lock().ok()?;

    match sub {
        "status" => {
            let enabled = ProcessorKind::ALL
                .iter()
                .filter(|p| guard.config.priority(**p) != -1)
                .count();
            Some(format!(
                "ars_unification: {} processors ({} enabled by default/config), occultism_tier={}, unified={}, reloads={}, cut_cache={}/{}, press_cache={}/{}, crush_cache={}/{}",
                ProcessorKind::ALL.len(),
                enabled,
                guard.config.occultism_crusher_tier,
                guard.unified_recipes.len(),
                guard.reload_count,
                guard.cut_cache.len(),
                guard.cut_cache.capacity(),
                guard.press_cache.len(),
                guard.press_cache.capacity(),
                guard.crush_cache.len(),
                guard.crush_cache.capacity(),
            ))
        }
        "config" => {
            Some(format!(
                "ars_unification config: exceptions={}, id_mechanical={}, occultism_tier={}, cut_double_amt={}, cut_double_chance={}, press_double_amt={}, press_double_chance={}, ae2_presses={}",
                guard.config.exceptions.len(),
                guard.config.integrateddynamics_use_mechanical,
                guard.config.occultism_crusher_tier,
                guard.config.cut_double_processing_amount,
                guard.config.cut_double_chance_outputs,
                guard.config.press_double_processing_amount,
                guard.config.press_double_chance_outputs,
                guard.config.ae2_presses.len(),
            ))
        }
        "processors" => {
            let mut lines = Vec::with_capacity(ProcessorKind::ALL.len());
            for &p in ProcessorKind::ALL {
                let prio = guard.config.priority(p);
                let state_str = if prio == -1 { "disabled" } else { "enabled" };
                lines.push(format!(
                    "{} [{}] prio={} ({}, mod={})",
                    p.key(),
                    p.kind().as_str(),
                    prio,
                    state_str,
                    p.source_mod_id()
                ));
            }
            Some(format!("ars_unification processors: {}", lines.join("; ")))
        }
        "processor" => {
            let Some(key) = arg_id_or_string(command, "key") else {
                return Some("ars_unification: missing processor key".to_owned());
            };
            let priority = match command.argument("priority") {
                Some(CommandArgumentValue::Integer(v)) => *v,
                _ => return Some("ars_unification: missing priority integer".to_owned()),
            };
            let Some(proc_kind) = ProcessorKind::from_key(&key) else {
                return Some(format!("ars_unification: unknown processor '{key}'"));
            };
            if priority < -1 {
                return Some("ars_unification: priority must be >= -1 (-1 disables)".to_owned());
            }
            guard.config.set_priority(proc_kind, priority);
            let status = if priority == -1 { "disabled" } else { "enabled" };
            Some(format!(
                "ars_unification: {} priority set to {} ({})",
                proc_kind.key(),
                priority,
                status
            ))
        }
        "tier" => {
            let tier = match command.argument("tier") {
                Some(CommandArgumentValue::Integer(v)) => *v,
                _ => return Some("ars_unification: missing tier integer (1..=4)".to_owned()),
            };
            guard.config.set_occultism_tier(tier);
            let clamped = guard.config.occultism_crusher_tier;
            Some(format!(
                "ars_unification: occultism crusher tier set to {} (multiplier={:.1}x)",
                clamped,
                rules::occultism_tier_multiplier(clamped)
            ))
        }
        "mechanical" => {
            let enabled = match command.argument("enabled") {
                Some(CommandArgumentValue::Boolean(b)) => *b,
                _ => return Some("ars_unification: missing boolean (true|false)".to_owned()),
            };
            guard.config.integrateddynamics_use_mechanical = enabled;
            let rtype = ProcessorKind::IntegratedDynamicsSqueezer.source_recipe_type(enabled);
            Some(format!(
                "ars_unification: integrateddynamics mechanical={} (recipe_type={rtype})",
                enabled
            ))
        }
        "exclude" => {
            let Some(pattern) = arg_id_or_string(command, "pattern") else {
                return Some("ars_unification: missing exception pattern".to_owned());
            };
            if pattern.is_empty() {
                return Some("ars_unification: empty exception pattern ignored".to_owned());
            }
            guard.config.exceptions.push(pattern.clone());
            Some(format!(
                "ars_unification: added exception '{}' (total={})",
                pattern,
                guard.config.exceptions.len()
            ))
        }
        "exceptions" => {
            let action = command.literals.get(2).map(|s| s.as_str());
            if action == Some("clear") {
                let removed = guard.config.exceptions.len();
                guard.config.exceptions.clear();
                return Some(format!("ars_unification: cleared {removed} exceptions"));
            }
            if guard.config.exceptions.is_empty() {
                Some("ars_unification exceptions: none".to_owned())
            } else {
                Some(format!(
                    "ars_unification exceptions ({}): {}",
                    guard.config.exceptions.len(),
                    guard.config.exceptions.join(", ")
                ))
            }
        }
        "cache" => {
            let action = command.literals.get(2).map(|s| s.as_str());
            if action == Some("clear") {
                guard.cut_cache.clear();
                guard.press_cache.clear();
                guard.crush_cache.clear();
                return Some("ars_unification: cleared crush, cut and press caches".to_owned());
            }
            Some(format!(
                "ars_unification cache: cut={}/{} (hits={}, misses={}), press={}/{} (hits={}, misses={}), crush={}/{} (hits={}, misses={})",
                guard.cut_cache.len(),
                guard.cut_cache.capacity(),
                guard.cut_cache.hits(),
                guard.cut_cache.misses(),
                guard.press_cache.len(),
                guard.press_cache.capacity(),
                guard.press_cache.hits(),
                guard.press_cache.misses(),
                guard.crush_cache.len(),
                guard.crush_cache.capacity(),
                guard.crush_cache.hits(),
                guard.crush_cache.misses(),
            ))
        }
        "preview" => {
            let kind_str = match command.argument("kind") {
                Some(CommandArgumentValue::String(s)) => s.as_str(),
                _ => return Some("ars_unification: missing kind (cut|press|crush)".to_owned()),
            };
            let Some(kind) = UnificationKind::parse(kind_str) else {
                return Some(format!(
                    "ars_unification: invalid kind '{kind_str}' (expected cut, press, or crush)"
                ));
            };
            let aoe = match command.argument("aoe") {
                Some(CommandArgumentValue::Number(v)) => *v,
                _ => 0.0,
            };
            let pierce = match command.argument("pierce") {
                Some(CommandArgumentValue::Integer(v)) => *v,
                _ => 0,
            };
            let max_items = rules::glyph_max_items(aoe, pierce, false);
            let max_items_doubled = rules::glyph_max_items(aoe, pierce, true);
            let radius = rules::glyph_search_radius(aoe);
            Some(format!(
                "ars_unification preview [{}]: max_items={} (focus_doubled={}), search_radius={:.1}",
                kind.as_str(),
                max_items,
                max_items_doubled,
                radius
            ))
        }
        "recipes" => {
            if guard.unified_recipes.is_empty() {
                Some(format!(
                    "ars_unification recipes: 0 ({})",
                    guard.last_report_summary
                ))
            } else {
                let sample: Vec<&str> = guard
                    .unified_recipes
                    .iter()
                    .take(12)
                    .map(|r| r.id.as_str())
                    .collect();
                Some(format!(
                    "ars_unification recipes ({}): {}{}",
                    guard.unified_recipes.len(),
                    sample.join(", "),
                    if guard.unified_recipes.len() > 12 { ", ..." } else { "" }
                ))
            }
        }
        "lookup" => {
            let Some(kind_str) = arg_id_or_string(command, "kind") else {
                return Some("ars_unification: missing kind (cut|press|crush)".to_owned());
            };
            let Some(kind) = UnificationKind::parse(&kind_str) else {
                return Some(format!(
                    "ars_unification: invalid kind '{kind_str}' (expected cut, press, or crush)"
                ));
            };
            let Some(item) = arg_id_or_string(command, "item") else {
                return Some("ars_unification: missing item id".to_owned());
            };
            let subset: Vec<UnifiedRecipe> = guard
                .unified_recipes
                .iter()
                .filter(|r| r.kind == kind)
                .cloned()
                .collect();
            let cache = match kind {
                UnificationKind::Cut => &mut guard.cut_cache,
                UnificationKind::Press => &mut guard.press_cache,
                UnificationKind::Crush => &mut guard.crush_cache,
            };
            match cache.lookup(&item, &subset) {
                Some(idx) => Some(format!(
                    "ars_unification lookup [{}] {}: hit -> {} (hits={}, misses={})",
                    kind.as_str(),
                    item,
                    subset[idx].id,
                    cache.hits(),
                    cache.misses()
                )),
                None => Some(format!(
                    "ars_unification lookup [{}] {}: miss (cached, hits={}, misses={})",
                    kind.as_str(),
                    item,
                    cache.hits(),
                    cache.misses()
                )),
            }
        }
        "simulate" => {
            let Some(kind_str) = arg_id_or_string(command, "kind") else {
                return Some("ars_unification: missing kind (cut|press|crush)".to_owned());
            };
            let Some(kind) = UnificationKind::parse(&kind_str) else {
                return Some(format!(
                    "ars_unification: invalid kind '{kind_str}' (expected cut, press, or crush)"
                ));
            };
            let Some(item) = arg_id_or_string(command, "item") else {
                return Some("ars_unification: missing item id".to_owned());
            };
            let count = match command.argument("count") {
                Some(CommandArgumentValue::Integer(v)) => (*v).max(1),
                _ => return Some("ars_unification: missing count integer".to_owned()),
            };
            let subset: Vec<UnifiedRecipe> = guard
                .unified_recipes
                .iter()
                .filter(|r| r.kind == kind)
                .cloned()
                .collect();
            let max_items = count;
            let cache = match kind {
                UnificationKind::Cut => &mut guard.cut_cache,
                UnificationKind::Press => &mut guard.press_cache,
                UnificationKind::Crush => &mut guard.crush_cache,
            };
            let mut rng = rules::DeterministicRng::new(0xA510_5EED);
            let res = rules::process_batch(
                &[(item.as_str(), count)],
                max_items,
                cache,
                &subset,
                false,
                &mut rng,
            );
            let outs: Vec<String> = res
                .outputs
                .iter()
                .map(|(id, c)| format!("{id}x{c}"))
                .collect();
            let out_str = if outs.is_empty() {
                "none".to_owned()
            } else {
                outs.join(", ")
            };
            Some(format!(
                "ars_unification simulate [{}] {}x{}: consumed={}, outputs=[{}]",
                kind.as_str(),
                item,
                count,
                res.consumed_items,
                out_str
            ))
        }
        _ => Some(format!("ars_unification: unknown subcommand '{sub}'")),
    }
}

/// Append custom Ars Unification recipe types to a `datapack_sync` list without duplicates.
pub fn append_synced_recipe_types(recipe_types: &mut Vec<String>) {
    for kind in [rules::CUT_RECIPE_TYPE, rules::PRESS_RECIPE_TYPE] {
        if !recipe_types.iter().any(|t| t == kind) {
            recipe_types.push(kind.to_owned());
        }
    }
}

/// Advance all adaptive recipe cache windows at the end of a server tick.
pub fn on_server_tick_end(state: &Mutex<ModState>) {
    if let Ok(mut guard) = state.lock() {
        guard.cut_cache.end_tick();
        guard.press_cache.end_tick();
        guard.crush_cache.end_tick();
    }
}

/// Invalidate caches and clear unified recipes when data packs reload.
pub fn on_data_pack_reload(state: &Mutex<ModState>) {
    if let Ok(mut guard) = state.lock() {
        guard.cut_cache.clear();
        guard.press_cache.clear();
        guard.crush_cache.clear();
        guard.unified_recipes.clear();
        guard.reload_count += 1;
    }
}

/// Send plain command feedback to the issuing source.
pub fn feedback(host: &mut dyn ServerHost, line: String) {
    let _ = host.commands().feedback(Text::literal(line));
}
