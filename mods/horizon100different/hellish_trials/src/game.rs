//! Thin helpers bridging rules, runtime compatibility, and Horizon host traits.

use crate::{nbt_compat, rules};
use mod_api::*;
use std::collections::{BTreeSet, VecDeque};
use std::sync::Mutex;

/// Maximum queued chunks or block positions retained for deferred NBT upgrades.
const MAX_PENDING_QUEUE: usize = 256;
/// Maximum chunks scanned per server tick when draining queued Nether chunks.
const CHUNKS_PER_TICK: usize = 8;
/// Maximum individual block entity positions upgraded per server tick.
const POSITIONS_PER_TICK: usize = 16;

/// Commands exposed by the Hellish Trials native mod.
pub const COMMANDS: [&str; 9] = [
    "hellish_trials info",
    "hellish_trials status",
    "hellish_trials pools",
    "hellish_trials spawners",
    "hellish_trials vaults",
    "hellish_trials loot",
    "hellish_trials region <chunk_x:integer> <chunk_z:integer>",
    "hellish_trials compat",
    "hellish_trials scan",
];

/// Runtime telemetry and bounded upgrade queues tracked across server hooks.
#[derive(Default)]
pub struct RuntimeState {
    inner: Mutex<RuntimeInner>,
}

#[derive(Default)]
struct RuntimeInner {
    loaded_dimensions: BTreeSet<String>,
    loot_tables_seen: usize,
    loot_tables_upgraded: usize,
    container_fills_seen: u64,
    spawners_upgraded: u64,
    vaults_upgraded: u64,
    vault_states_seen: u64,
    vault_loots_seen: u64,
    spawner_mobs_patched: u64,
    pending_chunks: VecDeque<(String, [i32; 2])>,
    pending_positions: VecDeque<(String, [i32; 3])>,
}

impl RuntimeState {
    /// Record that a server level opened.
    pub fn on_level_load(&self, dimension: &str) {
        if let Ok(mut g) = self.inner.lock() {
            g.loaded_dimensions.insert(dimension.to_owned());
        }
    }

    /// Record that a server level closed.
    pub fn on_level_unload(&self, dimension: &str) {
        if let Ok(mut g) = self.inner.lock() {
            g.loaded_dimensions.remove(dimension);
            g.pending_chunks.retain(|(d, _)| d != dimension);
            g.pending_positions.retain(|(d, _)| d != dimension);
        }
    }

    /// Record a `hellish_trials:*` loot table seen during data load.
    pub fn on_loot_table_load(&self, changed: bool) {
        if let Ok(mut g) = self.inner.lock() {
            g.loot_tables_seen += 1;
            if changed {
                g.loot_tables_upgraded += 1;
            }
        }
    }

    /// Record a container loot fill from a `hellish_trials:*` table.
    pub fn on_container_fill(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.container_fills_seen = g.container_fills_seen.saturating_add(1);
        }
    }

    /// Record an in-memory upgrade of a `hellish_trials` trial spawner block entity.
    pub fn on_spawner_upgraded(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.spawners_upgraded = g.spawners_upgraded.saturating_add(1);
        }
    }

    /// Record an in-memory upgrade of a `hellish_trials` vault block entity.
    pub fn on_vault_upgraded(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.vaults_upgraded = g.vaults_upgraded.saturating_add(1);
        }
    }

    /// Record a vault state change event.
    pub fn on_vault_state_change(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.vault_states_seen = g.vault_states_seen.saturating_add(1);
        }
    }

    /// Record a vault loot ejection event.
    pub fn on_vault_loot(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.vault_loots_seen = g.vault_loots_seen.saturating_add(1);
        }
    }

    /// Record a mob patched during `finalize_spawn` from a `hellish_trials` trial spawner.
    pub fn on_spawner_mob_patched(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.spawner_mobs_patched = g.spawner_mobs_patched.saturating_add(1);
        }
    }

    /// Queue a newly loaded Nether chunk for deferred block entity NBT upgrade on `server_tick`.
    pub fn queue_chunk(&self, dimension: &str, chunk: [i32; 2]) {
        if let Ok(mut g) = self.inner.lock() {
            if g.pending_chunks.iter().any(|(d, c)| d == dimension && *c == chunk) {
                return;
            }
            if g.pending_chunks.len() >= MAX_PENDING_QUEUE {
                g.pending_chunks.pop_front();
            }
            g.pending_chunks.push_back((dimension.to_owned(), chunk));
        }
    }

    /// Queue a specific block entity position for deferred NBT upgrade on `server_tick`.
    pub fn queue_position(&self, dimension: &str, pos: [i32; 3]) {
        if let Ok(mut g) = self.inner.lock() {
            if g.pending_positions.iter().any(|(d, p)| d == dimension && *p == pos) {
                return;
            }
            if g.pending_positions.len() >= MAX_PENDING_QUEUE {
                g.pending_positions.pop_front();
            }
            g.pending_positions.push_back((dimension.to_owned(), pos));
        }
    }

    /// Pop up to `max_chunks` queued chunks and `max_positions` queued positions.
    pub fn take_pending(&self, max_chunks: usize, max_positions: usize) -> (Vec<(String, [i32; 2])>, Vec<(String, [i32; 3])>) {
        let Ok(mut g) = self.inner.lock() else {
            return (Vec::new(), Vec::new());
        };
        let mut chunks = Vec::new();
        for _ in 0..max_chunks {
            if let Some(item) = g.pending_chunks.pop_front() {
                chunks.push(item);
            } else {
                break;
            }
        }
        let mut positions = Vec::new();
        for _ in 0..max_positions {
            if let Some(item) = g.pending_positions.pop_front() {
                positions.push(item);
            } else {
                break;
            }
        }
        (chunks, positions)
    }

    /// Snapshot current counts and whether the Nether is loaded.
    pub fn snapshot(&self) -> StatusSnapshot {
        match self.inner.lock() {
            Ok(g) => StatusSnapshot {
                nether_loaded: g.loaded_dimensions.iter().any(|d| rules::is_nether_dimension(d)),
                loaded_dimension_count: g.loaded_dimensions.len(),
                loot_tables_seen: g.loot_tables_seen,
                loot_tables_upgraded: g.loot_tables_upgraded,
                container_fills_seen: g.container_fills_seen,
                spawners_upgraded: g.spawners_upgraded,
                vaults_upgraded: g.vaults_upgraded,
                vault_states_seen: g.vault_states_seen,
                vault_loots_seen: g.vault_loots_seen,
                spawner_mobs_patched: g.spawner_mobs_patched,
                pending_chunks: g.pending_chunks.len(),
                pending_positions: g.pending_positions.len(),
            },
            Err(_) => StatusSnapshot::default(),
        }
    }
}

/// Read-only snapshot returned by [`RuntimeState::snapshot`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatusSnapshot {
    pub nether_loaded: bool,
    pub loaded_dimension_count: usize,
    pub loot_tables_seen: usize,
    pub loot_tables_upgraded: usize,
    pub container_fills_seen: u64,
    pub spawners_upgraded: u64,
    pub vaults_upgraded: u64,
    pub vault_states_seen: u64,
    pub vault_loots_seen: u64,
    pub spawner_mobs_patched: u64,
    pub pending_chunks: usize,
    pub pending_positions: usize,
}

/// Send a plain chat message to a player.
#[allow(dead_code)]
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Upgrade a single `minecraft:trial_spawner` or `minecraft:vault` block entity in place if it
/// belongs to `hellish_trials`. Returns `(spawner_upgraded, vault_upgraded)`.
pub fn upgrade_block_entity_at(
    host: &mut dyn ServerHost,
    state: &RuntimeState,
    level: LevelRef,
    pos: [i32; 3],
    kind_hint: Option<&str>,
) -> (bool, bool) {
    if let Some(kind) = kind_hint
        && kind != "minecraft:trial_spawner"
        && kind != "minecraft:vault"
    {
        return (false, false);
    }
    let Some(be) = host.block_entity(level, pos) else {
        return (false, false);
    };
    let Some(mut data) = be.data(host) else {
        return (false, false);
    };
    let try_spawner = kind_hint.is_none_or(|k| k == "minecraft:trial_spawner");
    let try_vault = kind_hint.is_none_or(|k| k == "minecraft:vault");

    if try_spawner && nbt_compat::is_hellish_trials_spawner(&data) {
        let stats = nbt_compat::upgrade_trial_spawner_nbt(&mut data);
        if stats.changed() && be.replace_data(host, data).unwrap_or(false) {
            state.on_spawner_upgraded();
            return (true, false);
        }
        return (false, false);
    }
    if try_vault && nbt_compat::is_hellish_trials_vault(&data) {
        let stats = nbt_compat::upgrade_vault_nbt(&mut data);
        if stats.changed() && be.replace_data(host, data).unwrap_or(false) {
            state.on_vault_upgraded();
            return (false, true);
        }
    }
    (false, false)
}

/// Scan a loaded chunk box and upgrade any `hellish_trials` trial spawners or vaults in place.
/// Returns `(entities_scanned, spawners_upgraded, vaults_upgraded)`.
pub fn scan_box(
    host: &mut dyn ServerHost,
    state: &RuntimeState,
    level: LevelRef,
    min: [i32; 3],
    max: [i32; 3],
) -> (usize, u64, u64) {
    let Some(entries) = level.block_entities(host, min, max) else {
        return (0, 0, 0);
    };
    let scanned = entries.len();
    let mut sp_upg = 0u64;
    let mut v_upg = 0u64;
    for entry in entries {
        if entry.id == "minecraft:trial_spawner" || entry.id == "minecraft:vault" {
            let (s, v) = upgrade_block_entity_at(host, state, level, entry.pos, Some(&entry.id));
            if s {
                sp_upg += 1;
            }
            if v {
                v_upg += 1;
            }
        }
    }
    (scanned, sp_upg, v_upg)
}

/// Drain a bounded batch of queued chunks and block positions on `server_tick`.
pub fn drain_pending(host: &mut dyn ServerHost, state: &RuntimeState) {
    let (chunks, positions) = state.take_pending(CHUNKS_PER_TICK, POSITIONS_PER_TICK);
    for (dim, [cx, cz]) in chunks {
        let Some(level) = host.level(&dim) else {
            continue;
        };
        let min_x = cx * 16;
        let min_z = cz * 16;
        let _ = scan_box(host, state, level, [min_x, -64, min_z], [min_x + 16, 320, min_z + 16]);
    }
    for (dim, pos) in positions {
        let Some(level) = host.level(&dim) else {
            continue;
        };
        let _ = upgrade_block_entity_at(host, state, level, pos, None);
    }
}

/// Execute `/hellish_trials scan`, inspecting loaded chunks in a 3×3 radius around the caller.
pub fn scan_command(
    host: &mut dyn ServerHost,
    state: &RuntimeState,
    command: &CommandInvocation,
) -> String {
    let dim_id = command
        .dimension
        .id(host)
        .unwrap_or_else(|| "minecraft:overworld".to_owned());
    let Some(level) = host.level(&dim_id) else {
        return format!("hellish_trials scan dim={dim_id} error=level_unavailable");
    };
    let cx = (command.position[0].floor() as i32).div_euclid(16);
    let cz = (command.position[2].floor() as i32).div_euclid(16);
    let min = [(cx - 1) * 16, -64, (cz - 1) * 16];
    let max = [(cx + 2) * 16, 320, (cz + 2) * 16];
    let (scanned, sp_upg, v_upg) = scan_box(host, state, level, min, max);
    let snap = state.snapshot();
    format!(
        "hellish_trials scan dim={} center_chunk=({},{}) scanned={} spawners_upgraded={} vaults_upgraded={} total_spawner_upg={} total_vault_upg={}",
        dim_id,
        cx,
        cz,
        scanned,
        sp_upg,
        v_upg,
        snap.spawners_upgraded,
        snap.vaults_upgraded,
    )
}

/// Format a response for pure (non-world-scanning) commands in [`COMMANDS`], or `None`.
pub fn handle_command(state: &RuntimeState, command: &CommandInvocation) -> Option<String> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&rules::MOD_ID) {
        return None;
    }
    let reply = match words.as_slice() {
        ["hellish_trials", "info"] => {
            let s = rules::NETHER_TRIAL_STRUCTURE;
            let p = rules::NETHER_TRIAL_PLACEMENT;
            format!(
                "hellish_trials v{} | structure={} dim={} templates={} (44 pooled + {} unref) spacing={} separation={} salt={} size={} start_y={} max_dist={} exclusion={}({})",
                rules::SOURCE_VERSION,
                s.id,
                rules::TARGET_DIMENSION,
                rules::TOTAL_STRUCTURE_TEMPLATES,
                rules::UNREFERENCED_TEMPLATES.len(),
                p.spacing,
                p.separation,
                p.salt,
                s.size,
                s.start_height_absolute,
                s.max_distance_from_center,
                p.exclusion_other_set,
                p.exclusion_chunk_count,
            )
        }
        ["hellish_trials", "status"] => {
            let snap = state.snapshot();
            format!(
                "hellish_trials status | nether_loaded={} dims={} loot_seen={} loot_upgraded={} fills={} spawner_upg={} vault_upg={} vault_states={} vault_loots={} mobs_patched={} pending=({},{})",
                snap.nether_loaded,
                snap.loaded_dimension_count,
                snap.loot_tables_seen,
                snap.loot_tables_upgraded,
                snap.container_fills_seen,
                snap.spawners_upgraded,
                snap.vaults_upgraded,
                snap.vault_states_seen,
                snap.vault_loots_seen,
                snap.spawner_mobs_patched,
                snap.pending_chunks,
                snap.pending_positions,
            )
        }
        ["hellish_trials", "pools"] => {
            let parts: Vec<String> = rules::TEMPLATE_POOLS
                .iter()
                .map(|pool| {
                    let short = pool.id.rsplit('/').next().unwrap_or(pool.id);
                    format!("{}({}e/{}w)", short, pool.entries.len(), pool.total_weight())
                })
                .collect();
            format!("hellish_trials pools [{}]: {}", rules::TEMPLATE_POOLS.len(), parts.join(", "))
        }
        ["hellish_trials", "spawners"] => {
            let parts: Vec<String> = rules::SPAWNER_PROFILES
                .iter()
                .map(|sp| {
                    let mob = sp.normal.mob_id.strip_prefix("minecraft:").unwrap_or(sp.normal.mob_id);
                    let extra = if let Some(sz) = sp.normal.entity_size {
                        format!(",size={sz}")
                    } else if sp.normal.death_loot_empty {
                        ",no_drop".to_owned()
                    } else if sp.normal.has_visual_fire {
                        ",fire".to_owned()
                    } else {
                        String::new()
                    };
                    format!(
                        "#{} {} (n:{:.0}/{:.0} o:{:.0}/{:.0}{})",
                        sp.index,
                        mob,
                        sp.normal.effective_total_mobs(),
                        sp.normal.effective_simultaneous_mobs(),
                        sp.ominous.effective_total_mobs(),
                        sp.ominous.effective_simultaneous_mobs(),
                        extra,
                    )
                })
                .collect();
            format!("hellish_trials spawners [{}]: {}", rules::SPAWNER_PROFILES.len(), parts.join(", "))
        }
        ["hellish_trials", "vaults"] => {
            let parts: Vec<String> = rules::VAULT_PROFILES
                .iter()
                .map(|v| {
                    let kind = if v.ominous { "ominous" } else { "normal" };
                    format!("{}({}: \"{}\")", kind, v.key_item, v.key_name)
                })
                .collect();
            format!("hellish_trials vaults [{}]: {}", rules::VAULT_PROFILES.len(), parts.join(", "))
        }
        ["hellish_trials", "loot"] => {
            let parts: Vec<&str> = rules::LOOT_TABLES
                .iter()
                .map(|id| id.strip_prefix("hellish_trials:").unwrap_or(id))
                .collect();
            format!("hellish_trials loot [{}]: {}", rules::LOOT_TABLES.len(), parts.join(", "))
        }
        ["hellish_trials", "region"] => {
            let Some(CommandArgumentValue::Integer(cx)) = command.argument("chunk_x") else {
                return Some("hellish_trials region requires integer <chunk_x> <chunk_z>".to_owned());
            };
            let Some(CommandArgumentValue::Integer(cz)) = command.argument("chunk_z") else {
                return Some("hellish_trials region requires integer <chunk_x> <chunk_z>".to_owned());
            };
            let p = &rules::NETHER_TRIAL_PLACEMENT;
            let rx = rules::region_coord(*cx, p.spacing);
            let rz = rules::region_coord(*cz, p.spacing);
            let sample_seed0 = rules::random_spread_chunk(p, 0, rx, rz);
            format!(
                "hellish_trials region chunk=({},{}) -> region=({},{}) spacing={} sep={} salt={} seed0_chunk=({},{}) block=({},10,{})",
                cx,
                cz,
                rx,
                rz,
                p.spacing,
                p.separation,
                p.salt,
                sample_seed0.chunk_x,
                sample_seed0.chunk_z,
                sample_seed0.block_x,
                sample_seed0.block_z,
            )
        }
        ["hellish_trials", "compat"] => {
            let bridged = rules::SCHEMA_GAPS.iter().filter(|g| g.runtime_bridged).count();
            let total = rules::SCHEMA_GAPS.len();
            let ids: Vec<String> = rules::SCHEMA_GAPS
                .iter()
                .map(|g| format!("{}={}", g.id, if g.runtime_bridged { "bridged" } else { "arr_nbt_gap" }))
                .collect();
            format!(
                "hellish_trials compat dv={}->26.4.1 bridged={}/{}: {}",
                rules::SOURCE_DATA_VERSION,
                bridged,
                total,
                ids.join(", "),
            )
        }
        _ => return None,
    };
    Some(reply)
}
