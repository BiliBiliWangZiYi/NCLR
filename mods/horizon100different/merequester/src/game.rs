//! Horizon host helpers bridging `rules.rs` with `horizon-mod-api`.

use crate::rules::{
    Config, Facing, LinkPoll, Requester, RequesterRegistry, StandaloneNetwork, REQUESTER_BLOCK,
};
use mod_api::*;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

/// Default ticks for standalone simulated crafting jobs before delivery.
pub const DEFAULT_CRAFT_TICKS: u32 = 20;

/// Acquires a mutex, recovering cleanly from poisoning.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Shared runtime state held across Horizon hooks.
pub struct State {
    pub config: Config,
    pub registry: Mutex<RequesterRegistry>,
    pub network: Mutex<StandaloneNetwork>,
    /// Active simulated crafting jobs mapped to `(dimension, pos, key, amount, ticks_remaining)`.
    pub pending_jobs: Mutex<BTreeMap<u64, PendingJob>>,
    pub loaded_dir: Mutex<Option<PathBuf>>,
}

/// Tracks an in-flight standalone crafting job for automatic completion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingJob {
    pub dimension: String,
    pub pos: [i32; 3],
    pub key: String,
    pub amount: i64,
    pub ticks_left: u32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            config: Config::default(),
            registry: Mutex::new(RequesterRegistry::new()),
            network: Mutex::new(StandaloneNetwork::new()),
            pending_jobs: Mutex::new(BTreeMap::new()),
            loaded_dir: Mutex::new(None),
        }
    }
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Returns the block's namespaced id, or `""` when missing.
pub fn block_id(host: &dyn Host, block: Option<BlockKey>) -> String {
    block.map(|b| b.id(host)).unwrap_or_default()
}

/// Returns an item stack's namespaced id.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// True if the block at `(dimension, pos)` is `merequester:requester`.
pub fn is_requester_block(host: &dyn Host, dimension: &str, pos: [i32; 3]) -> bool {
    let Some(level) = host.level(dimension) else {
        return false;
    };
    block_id(host, level.block(host, pos)) == REQUESTER_BLOCK
}

/// Reads `facing` and `spin` properties from the block at `(dimension, pos)`, defaulting to `(North, 0)`.
pub fn orientation_at(host: &dyn Host, dimension: &str, pos: [i32; 3]) -> (Facing, u8) {
    let Some(level) = host.level(dimension) else {
        return (Facing::North, 0);
    };
    let facing = level
        .block_property(host, pos, "facing")
        .and_then(|s| Facing::parse(&s))
        .unwrap_or(Facing::North);
    let spin = level
        .block_property(host, pos, "spin")
        .and_then(|s| s.parse::<u8>().ok())
        .unwrap_or(0);
    (facing, spin)
}

/// Updates the `active` blockstate property in the world when a requester is in the active dimension.
pub fn sync_active_property(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3], active: bool) {
    if !is_requester_block(host, dimension, pos) {
        return;
    }
    if host.dimension() != dimension {
        return;
    }
    let _ = host.set_block_property(pos, "active", if active { "true" } else { "false" });
}

/// Persistence path `<world_dir>/merequester/`.
fn data_dir(host: &dyn ServerHost) -> Option<PathBuf> {
    Some(host.world_dir()?.join("merequester"))
}

/// Encodes standalone virtual network stock and patterns deterministically.
pub fn encode_network(net: &StandaloneNetwork) -> String {
    let mut out = String::from("merequester_net_v1\n");
    for (key, amount) in &net.stock {
        out.push_str(&format!("S\t{}\t{}\n", key, amount));
    }
    for (key, enabled) in &net.patterns {
        out.push_str(&format!("P\t{}\t{}\n", key, u8::from(*enabled)));
    }
    out
}

/// Decodes standalone virtual network state produced by [`encode_network`].
pub fn decode_network(data: &str) -> StandaloneNetwork {
    let mut net = StandaloneNetwork::new();
    let mut lines = data.lines();
    if lines.next() != Some("merequester_net_v1") {
        return net;
    }
    for line in lines {
        let parts: Vec<&str> = line.split('\t').collect();
        match parts.as_slice() {
            ["S", key, amount] => {
                if let Ok(amt) = amount.parse::<i64>() {
                    net.stock.insert((*key).to_string(), amt);
                }
            }
            ["P", key, enabled] => {
                net.patterns.insert((*key).to_string(), *enabled != "0");
            }
            _ => {}
        }
    }
    net
}

/// Loads persisted requesters and standalone network state from the save's mod data.
pub fn load_world(state: &State, host: &dyn ServerHost) {
    let files = host.world_data_files();
    if let Ok(path) = ConfigPath::new("requesters.tsv")
        && let Ok(bytes) = files.read(&path)
    {
        *lock(&state.registry) =
            RequesterRegistry::decode(&String::from_utf8_lossy(&bytes), &state.config);
    }
    if let Ok(path) = ConfigPath::new("network.tsv")
        && let Ok(bytes) = files.read(&path)
    {
        *lock(&state.network) = decode_network(&String::from_utf8_lossy(&bytes));
    }
}

/// Saves persisted requesters and standalone network state in the save's mod data.
pub fn save_world(state: &State, host: &dyn ServerHost) {
    let files = host.world_data_files();
    let reg_data = lock(&state.registry).encode();
    let net_data = encode_network(&lock(&state.network));
    if let Ok(path) = ConfigPath::new("requesters.tsv") {
        let _ = files.write(&path, reg_data.as_bytes());
    }
    if let Ok(path) = ConfigPath::new("network.tsv") {
        let _ = files.write(&path, net_data.as_bytes());
    }
}

/// Ensures a requester entry exists for `(dimension, pos)` (e.g., if placed via `/setblock`).
pub fn ensure_requester(state: &State, host: &dyn Host, dimension: &str, pos: [i32; 3]) -> bool {
    let mut reg = lock(&state.registry);
    if reg.get(dimension, pos).is_some() {
        return true;
    }
    if !is_requester_block(host, dimension, pos) {
        return false;
    }
    let mut r = Requester::new(dimension, pos, &state.config);
    let (f, s) = orientation_at(host, dimension, pos);
    r.set_orientation(f, s);
    reg.insert(r);
    true
}

/// Formats a detailed multi-line status report for one requester.
pub fn format_requester_detail(req: &Requester) -> String {
    let mut lines = vec![req.summary_line()];
    for i in 0..req.slot_count() {
        let Some(slot) = req.request(i) else { continue };
        let Some(st) = req.slot_state(i) else { continue };
        let status = st.status().translate_to_client().as_str();
        let storage = req.storage(i);
        let known = storage.map(|s| s.known_amount).unwrap_or(0);
        if let Some(key) = slot.key() {
            lines.push(format!(
                "  [{}] {} {} (stock={}, target={}, batch={}, status={})",
                i,
                if slot.state() { "ON" } else { "OFF" },
                key,
                known,
                slot.amount(),
                slot.batch(),
                status
            ));
        } else {
            lines.push(format!("  [{}] empty (status={})", i, status));
        }
    }
    lines.join("\n")
}

/// Formats the grouped ME Requester Terminal view for chat/command output.
pub fn format_terminal_listing(state: &State, query: &str) -> String {
    let reg = lock(&state.registry);
    let groups = reg.grouped(query);
    if groups.is_empty() {
        return if query.trim().is_empty() {
            "ME Requester Terminal: no requesters registered.".to_string()
        } else {
            format!("ME Requester Terminal: no matches for '{query}'.")
        };
    }
    let mut lines = vec![format!(
        "ME Requester Terminal ({} group(s)):",
        groups.len()
    )];
    for (name, list) in groups {
        lines.push(format!("== {name} ({}) ==", list.len()));
        for r in list {
            lines.push(format!("  {}", r.summary_line()));
        }
    }
    lines.join("\n")
}

/// Advances all registered requesters once (bypassing cooldown when `force` is true)
/// and syncs `active` blockstates when they change.
pub fn step_all(state: &State, host: &mut dyn ServerHost, force: bool) -> usize {
    let mut active_updates: Vec<(String, [i32; 3], bool)> = Vec::new();
    let mut changed_count = 0usize;

    // First advance countdown timers for active simulated crafting jobs.
    let finished_jobs: Vec<(u64, PendingJob)> = {
        let mut jobs = lock(&state.pending_jobs);
        let mut done = Vec::new();
        let keys: Vec<u64> = jobs.keys().copied().collect();
        for link_id in keys {
            if let Some(job) = jobs.get_mut(&link_id) {
                if force || job.ticks_left <= 1 {
                    if let Some(removed) = jobs.remove(&link_id) {
                        done.push((link_id, removed));
                    }
                } else {
                    job.ticks_left -= 1;
                }
            }
        }
        done
    };

    {
        let mut net = lock(&state.network);
        let mut reg = lock(&state.registry);
        for (link_id, job) in finished_jobs {
            if let Some(req) = reg.get_mut(&job.dimension, job.pos) {
                let _ = req.insert_crafted_items(link_id, &job.key, job.amount, false);
            }
            net.links.insert(link_id, LinkPoll::Done);
        }

        let mut jobs = lock(&state.pending_jobs);
        for req in reg.iter_mut() {
            let was_active = req.is_active();
            let changed = if force {
                req.handle_requests_chained(&mut *net, &state.config)
            } else {
                req.tick(&mut *net, &state.config)
            };
            if changed {
                changed_count += 1;
            }
            // Register newly created links for automatic simulated completion.
            for i in 0..req.slot_count() {
                if let Some(crate::rules::SlotState::Link { link_id }) = req.slot_state(i)
                    && !jobs.contains_key(link_id)
                    && let Some(key) = req.request(i).and_then(|r| r.key())
                    && let Some(st) = req.storage(i)
                {
                    jobs.insert(
                        *link_id,
                        PendingJob {
                            dimension: req.dimension.clone(),
                            pos: req.pos,
                            key: key.to_string(),
                            amount: st.total_amount.max(1),
                            ticks_left: DEFAULT_CRAFT_TICKS,
                        },
                    );
                }
            }
            let now_active = req.is_active();
            if now_active != was_active {
                active_updates.push((req.dimension.clone(), req.pos, now_active));
            }
        }
    }

    for (dim, pos, active) in active_updates {
        sync_active_property(host, &dim, pos, active);
    }
    changed_count
}
