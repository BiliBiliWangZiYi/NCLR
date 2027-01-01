//! Horizon host bridge for Sophisticated Item Actions (`sophisticateditemactions`).
//!
//! Uses Horizon's real `LevelRef::block_entities`, `ITEMS` capability (`ResourceHandler<ItemResource>`),
//! transactions, `PlayerRef::inventory_slots` / `set_inventory_slot`, `send_particles`, `play_sound`,
//! and custom payloads.

use crate::rules::{
    self, DEPOSIT_DIRECTIONS, HIGHLIGHT_RANGE, HighlightPacket, INTERACTION_RANGE,
    InventoryScope, ItemMatchResult, MAIN_INV_END, MATCHING_ITEM_HIGHLIGHT_COLOR,
    MATCHING_STACK_HIGHLIGHT_COLOR, NudgeConfig, NudgeHintType, NudgeTracker, ProbeSide,
    ServerConfig, SyncedHighlight,
};
use mod_api::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Dust particle key captured during registration.
static DUST_PARTICLE: OnceLock<ParticleKey> = OnceLock::new();

pub fn store_dust_particle(key: ParticleKey) {
    let _ = DUST_PARTICLE.set(key);
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Shared runtime state across hooks and payload handlers.
#[derive(Default)]
pub struct State {
    pub server_cfg: Mutex<ServerConfig>,
    pub nudge_cfg: Mutex<NudgeConfig>,
    pub nudges: Mutex<BTreeMap<u128, NudgeTracker>>,
    pub tick_count: Mutex<u64>,
    pub client_highlights: Mutex<Option<ClientHighlights>>,
    pub last_game_time: Mutex<i64>,
    pub last_partial_tick: Mutex<f32>,
    pub pending_container_close: Mutex<bool>,
}

/// Active client-side highlights drawn by `submit_custom_geometry`.
#[derive(Clone, Debug)]
pub struct ClientHighlights {
    pub expires_game_time: i64,
    pub duration_ticks: u32,
    pub entries: Vec<SyncedHighlight>,
}

/// Pending client highlight update awaiting game_time on next render/tick frame.
pub fn set_client_highlights(state: &State, packet: HighlightPacket) {
    *lock(&state.client_highlights) = Some(ClientHighlights {
        expires_game_time: -1, // anchored on the first frame that observes view.game_time
        duration_ticks: packet.duration_ticks,
        entries: packet.entries,
    });
}

/// Map a pure `ProbeSide` to Horizon's `Direction`.
pub fn to_direction(side: ProbeSide) -> Direction {
    match side {
        ProbeSide::Up => Direction::Up,
        ProbeSide::North => Direction::North,
        ProbeSide::South => Direction::South,
        ProbeSide::West => Direction::West,
        ProbeSide::East => Direction::East,
    }
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: PlayerRef, text: impl Into<String>) {
    let _ = player.tell(host, Text::literal(text.into()));
}

/// Play a soft success sound to a player.
fn play_ok(host: &mut dyn ServerHost, player: PlayerRef, sound: &str) {
    let _ = player.play_sound(host, sound, SoundSource::Players, 0.7, 1.0);
}

/// Play a soft error tone to a player (matches `ItemTransferHandler.playError`).
fn play_err(host: &mut dyn ServerHost, player: PlayerRef) {
    let _ = player.play_sound(host, "minecraft:block.note_block.bass", SoundSource::Players, 0.45, 0.8);
}

/// Compute the maximum stack size of an `ItemStack` using `Host::max_stack_size`.
pub fn max_stack_of(host: &dyn Host, stack: &ItemStack) -> u32 {
    host.max_stack_size(stack.item()).unwrap_or(64)
}

/// Read the player's inventory into a 41-slot vector (`0..9` hotbar, `9..36` main, `36..40` armor, `40` offhand).
pub fn read_player_slots(host: &dyn Host, player: PlayerRef) -> Vec<Option<ItemStack>> {
    let mut slots: Vec<Option<ItemStack>> = vec![None; 41];
    if let Some(entries) = player.inventory_slots(host) {
        for (idx, stack) in entries {
            if let Some(slot) = slots.get_mut(idx as usize) {
                *slot = Some(stack);
            }
        }
    }
    slots
}

/// Count total items across the player's inventory.
pub fn count_stack_items(stacks: &[Option<ItemStack>]) -> u64 {
    stacks
        .iter()
        .filter_map(|s| s.as_ref())
        .map(|s| s.count() as u64)
        .sum()
}

/// Get the player's currently held main-hand stack (selected hotbar slot).
pub fn held_stack(host: &dyn Host, player: PlayerRef) -> Option<ItemStack> {
    let selected = player.selected_slot(host)?;
    let slots = read_player_slots(host, player);
    slots.get(selected).and_then(|s| s.clone())
}

/// Return a human-friendly item id string for status messages.
pub fn item_label(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Acquire a block's item capability, trying `None` first then `DEPOSIT_DIRECTIONS`.
fn acquire_items_cap(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<Capability<dyn ResourceHandler<ItemResource>>> {
    if let Some(cap) = level.capability(host, &ITEMS, pos, None) {
        return Some(cap);
    }
    for side in DEPOSIT_DIRECTIONS {
        if let Some(cap) = level.capability(host, &ITEMS, pos, Some(to_direction(side))) {
            return Some(cap);
        }
    }
    None
}

/// Discover all loaded block-entity positions within spherical `range` of `origin`,
/// tiling the query box so each call spans at most 16 chunks (below Horizon's 64-chunk limit).
pub fn nearby_block_entity_positions(
    host: &dyn Host,
    level: LevelRef,
    origin: [f64; 3],
    range: i32,
) -> Vec<[i32; 3]> {
    let cx = origin[0].floor() as i32;
    let cy = origin[1].floor() as i32;
    let cz = origin[2].floor() as i32;
    let min = [cx - range, cy - range, cz - range];
    let max = [cx + range + 1, cy + range + 1, cz + range + 1];
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (t_min, t_max) in rules::tile_chunk_boxes(min, max) {
        if let Some(bes) = level.block_entities(host, t_min, t_max) {
            for be in bes {
                if rules::within_range(origin, be.pos, range) && seen.insert(be.pos) {
                    out.push(be.pos);
                }
            }
        }
    }
    out
}

/// Check match priority between `target` and one storage capability.
fn match_cap(
    host: &mut dyn ServerHost,
    cap: &Capability<dyn ResourceHandler<ItemResource>>,
    target: &ItemStack,
) -> ItemMatchResult {
    let size = cap.size(host);
    let mut best = ItemMatchResult::NoMatch;
    for i in 0..size {
        if cap.amount(host, i) == 0 {
            continue;
        }
        let Some(res) = cap.resource(host, i) else {
            continue;
        };
        let stack = res.as_stack();
        if stack.same_item(target) {
            if stack.same_components(target) {
                return ItemMatchResult::MatchingStack;
            }
            best = best.combine(ItemMatchResult::MatchingItem);
        }
    }
    best
}

/// Collect canonical slot counts & positions for all nearby storages, deduplicating double chests.
fn nearby_storage_positions(
    host: &mut dyn ServerHost,
    level: LevelRef,
    origin: [f64; 3],
    range: i32,
) -> Vec<[i32; 3]> {
    let candidates = nearby_block_entity_positions(host, level, origin, range);
    let mut seen_backing_roots: BTreeSet<([i32; 3], usize)> = BTreeSet::new();
    let mut storages = Vec::new();
    for pos in candidates {
        let Some(cap) = acquire_items_cap(host, level, pos) else {
            continue;
        };
        let size = cap.size(host);
        if size == 0 {
            continue;
        }
        // Check whether slot 0's canonical backing slot belongs to an already-visited chest half.
        let mut unique = true;
        if let Some(b) = cap.backing(host, 0)
            && !seen_backing_roots.insert((b.pos, b.slot))
        {
            unique = false;
        }
        if unique {
            storages.push(pos);
        }
    }
    storages.sort_by(|a, b| {
        rules::block_distance_sq(origin, *a)
            .partial_cmp(&rules::block_distance_sq(origin, *b))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.cmp(b))
    });
    storages
}

/// Spawn colored dust particles above a highlighted container.
fn spawn_highlight_particles(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    color_rgb: u32,
) {
    let Some(key) = DUST_PARTICLE.get().copied() else {
        return;
    };
    let opts = ParticleOptions::dust(key, rules::rgb_floats(color_rgb), 1.35);
    let at = [pos[0] as f64 + 0.5, pos[1] as f64 + 1.15, pos[2] as f64 + 0.5];
    let _ = level.send_particles(host, &opts, None, at, [0.3, 0.25, 0.3], 0.01, 6);
}

/// Spawn a brief flight-arc trail of dust particles between two points.
fn spawn_flight_trail(
    host: &mut dyn ServerHost,
    level: LevelRef,
    from: [f64; 3],
    to: [f64; 3],
    color_rgb: u32,
) {
    let Some(key) = DUST_PARTICLE.get().copied() else {
        return;
    };
    let opts = ParticleOptions::dust(key, rules::rgb_floats(color_rgb), 0.9);
    for step in [0.25f32, 0.5, 0.75] {
        let p = rules::sample_flight_point(from, to, step);
        let _ = level.send_particles(host, &opts, None, p, [0.05, 0.05, 0.05], 0.0, 1);
    }
}

fn record_use(state: &State, player_uuid: u128, hint: NudgeHintType) {
    let cfg = lock(&state.nudge_cfg).clone();
    lock(&state.nudges)
        .entry(player_uuid)
        .or_default()
        .record_successful_use(hint, &cfg);
}

/// Flush any open container session for `player_uuid` into discovery nudge counters.
pub fn close_nudge_session(state: &State, player_uuid: u128) {
    if let Some(tracker) = lock(&state.nudges).get_mut(&player_uuid) {
        tracker.close_active_session();
    }
}

/// Flush any open session and reset per-session nudge counter on player disconnect.
pub fn on_player_logged_out(state: &State, player_uuid: u128) {
    if let Some(tracker) = lock(&state.nudges).get_mut(&player_uuid) {
        tracker.close_active_session();
        tracker.session_nudges_shown = 0;
    }
}

/// Draw the clean-room 2D `HighlightDirectionOverlay` compass bar when highlights are active.
pub fn draw_highlight_direction_overlay(
    state: &State,
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
) {
    let (entries, remaining) = {
        let mut guard = lock(&state.client_highlights);
        let Some(active) = guard.as_mut() else {
            return;
        };
        let game_time = *lock(&state.last_game_time);
        let partial = *lock(&state.last_partial_tick);
        if active.expires_game_time < 0 {
            return;
        }
        let rem = (active.expires_game_time - game_time) as f32 - partial;
        if rem <= 0.0 {
            *guard = None;
            return;
        }
        (active.entries.clone(), rem)
    };
    if entries.is_empty() {
        return;
    }
    let alpha = rules::overlay_alpha(remaining);
    if alpha <= 0.0 {
        return;
    }
    let Some(cam) = host.camera() else {
        return;
    };
    let targets: Vec<([i32; 3], u32)> = entries.iter().map(|e| (e.pos, e.color)).collect();
    let dots = rules::compute_direction_dots(cam.position, cam.yaw, &targets);
    if dots.is_empty() {
        return;
    }

    let bar = rules::overlay_bar_rect(draw.size());
    let track_bg = rules::argb_with_alpha(0x101418, 0.55 * alpha);
    let track_border = rules::argb_with_alpha(0xFFFFFF, 0.30 * alpha);
    let center_tick = rules::argb_with_alpha(0xFFFFFF, 0.55 * alpha);

    // Subtle compass rail with 1px outer trim and center notch.
    draw.fill([bar[0] - 1.0, bar[1] - 1.0, bar[2] + 2.0, bar[3] + 2.0], track_border);
    draw.fill(bar, track_bg);
    draw.fill(
        [bar[0] + bar[2] * 0.5 - 0.5, bar[1] - 1.0, 1.0, bar[3] + 2.0],
        center_tick,
    );

    let dot_border = rules::argb_with_alpha(0x000000, 0.85 * alpha);
    for dot in dots {
        let r = rules::overlay_dot_rect(bar, dot.x_offset);
        draw.fill([r[0] - 1.0, r[1] - 1.0, r[2] + 2.0, r[3] + 2.0], dot_border);
        draw.fill(r, rules::argb_with_alpha(dot.color, alpha));
    }
}

/// Execute the **Highlight** action for `player` targeting `explicit_item` (or the held item).
pub fn perform_highlight(
    state: &State,
    host: &mut dyn ServerHost,
    player: PlayerRef,
    explicit_item: Option<ItemStack>,
) -> String {
    let target = match explicit_item.or_else(|| held_stack(host, player)) {
        Some(s) => s,
        None => {
            play_err(host, player);
            return "[SIA] Hold an item or specify one to highlight nearby storages.".into();
        }
    };
    let (Some(level), Some(origin)) = (player.level(host), player.entity().position(host)) else {
        return "[SIA] Could not resolve player position.".into();
    };

    let storages = nearby_storage_positions(host, level, origin, HIGHLIGHT_RANGE);
    if storages.is_empty() {
        play_err(host, player);
        return format!("[SIA] No storage containers found within {HIGHLIGHT_RANGE} blocks.");
    }

    let mut entries = Vec::new();
    let mut stack_matches = 0usize;
    let mut item_matches = 0usize;
    let mut max_dist_sq = 0.0f64;

    for pos in storages {
        let Some(cap) = acquire_items_cap(host, level, pos) else {
            continue;
        };
        let m = match_cap(host, &cap, &target);
        if let Some(color) = m.highlight_color() {
            match m {
                ItemMatchResult::MatchingStack => stack_matches += 1,
                ItemMatchResult::MatchingItem => item_matches += 1,
                ItemMatchResult::NoMatch => {}
            }
            max_dist_sq = max_dist_sq.max(rules::block_distance_sq(origin, pos));
            spawn_highlight_particles(host, level, pos, color);
            entries.push(SyncedHighlight { pos, color });
        }
    }

    if entries.is_empty() {
        play_err(host, player);
        return format!(
            "[SIA] No nearby storages contain {} (within {HIGHLIGHT_RANGE} blocks).",
            item_label(host, &target)
        );
    }

    let duration_ticks = rules::compute_highlight_duration(max_dist_sq);
    let packet = HighlightPacket {
        duration_ticks,
        entries,
    };
    // Update local state immediately for singleplayer clients and send payload for remote clients.
    set_client_highlights(state, packet.clone());
    let _ = player.send_payload(
        host,
        &PayloadId(rules::CHANNEL_HIGHLIGHTS.into()),
        PayloadBytes(packet.encode()),
    );
    play_ok(host, player, "minecraft:block.note_block.pling");
    record_use(state, player.uuid(), NudgeHintType::Highlight);

    let name = item_label(host, &target);
    if item_matches == 0 {
        format!(
            "[SIA] Highlighted {stack_matches} storage(s) with exact {name} ({duration_ticks} ticks)."
        )
    } else {
        format!(
            "[SIA] Highlighted {stack_matches} exact and {item_matches} similar storage(s) for {name} ({duration_ticks} ticks)."
        )
    }
}

/// Execute the **Deposit** action for `player` over `scope`.
pub fn perform_deposit(
    state: &State,
    host: &mut dyn ServerHost,
    player: PlayerRef,
    scope: InventoryScope,
) -> String {
    let (Some(level), Some(origin)) = (player.level(host), player.entity().position(host)) else {
        return "[SIA] Could not resolve player position.".into();
    };
    let storages = nearby_storage_positions(host, level, origin, INTERACTION_RANGE);
    if storages.is_empty() {
        play_err(host, player);
        return format!("[SIA] No storage containers found within {INTERACTION_RANGE} blocks.");
    }

    let selected = player.selected_slot(host).unwrap_or(0);
    let (start, end) = scope.range(selected);
    let player_slots = read_player_slots(host, player);
    let mut moved_total = 0u32;
    let mut distinct_items = BTreeSet::new();
    let mut touched_containers = BTreeSet::new();
    let mut failed_slots = 0usize;

    for slot_idx in start..end {
        let Some(src) = player_slots.get(slot_idx).and_then(|s| s.clone()) else {
            continue;
        };
        let initial_count = src.count();
        if initial_count == 0 {
            continue;
        }
        let resource = ItemResource::of(&src);

        // Score containers: exact stack match before same-item match, then nearest first.
        let mut ranked: Vec<(ItemMatchResult, f64, [i32; 3])> = Vec::new();
        for &pos in &storages {
            let Some(cap) = acquire_items_cap(host, level, pos) else {
                continue;
            };
            let m = match_cap(host, &cap, &src);
            if m.is_match() {
                ranked.push((m, rules::block_distance_sq(origin, pos), pos));
            }
        }
        ranked.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
                .then_with(|| a.2.cmp(&b.2))
        });

        let mut slot_moved = 0u32;
        let mut slot_touched: Vec<[i32; 3]> = Vec::new();
        let tx_res: Result<(), ()> = host.transaction(|host, tx| {
            let mut rem = initial_count;
            let mut acc_total = 0u32;
            let mut touched_here = Vec::new();
            // Follow upstream ItemTransferHandler + StandardStorageActionHandler:
            // process MatchingStack tier before MatchingItem tier, and within each tier
            // run Pass 1 (merge into existing matching stacks) across ALL containers before
            // Pass 2 (place into empty slots) across those containers.
            for tier in [ItemMatchResult::MatchingStack, ItemMatchResult::MatchingItem] {
                if rem == 0 {
                    break;
                }
                let tier_positions: Vec<[i32; 3]> = ranked
                    .iter()
                    .filter_map(|&(m, _, pos)| (m == tier).then_some(pos))
                    .collect();
                if tier_positions.is_empty() {
                    continue;
                }
                // Pass 1: top up existing compatible stacks across all containers in tier.
                for &pos in &tier_positions {
                    if rem == 0 {
                        break;
                    }
                    let Some(cap) = acquire_items_cap(host, level, pos) else {
                        continue;
                    };
                    let size = cap.size(host);
                    let mut acc = 0u32;
                    for ci in 0..size {
                        if rem == 0 {
                            break;
                        }
                        if cap.amount(host, ci) == 0 {
                            continue;
                        }
                        let moved = cap.insert(host, tx, ci, &resource, rem);
                        acc += moved;
                        rem -= moved;
                    }
                    if acc > 0 {
                        acc_total += acc;
                        if !touched_here.contains(&pos) {
                            touched_here.push(pos);
                        }
                    }
                }
                // Pass 2: place remainder into empty slots across all containers in tier.
                for &pos in &tier_positions {
                    if rem == 0 {
                        break;
                    }
                    let Some(cap) = acquire_items_cap(host, level, pos) else {
                        continue;
                    };
                    let size = cap.size(host);
                    let mut acc = 0u32;
                    for ci in 0..size {
                        if rem == 0 {
                            break;
                        }
                        if cap.amount(host, ci) > 0 {
                            continue;
                        }
                        let moved = cap.insert(host, tx, ci, &resource, rem);
                        acc += moved;
                        rem -= moved;
                    }
                    if acc > 0 {
                        acc_total += acc;
                        if !touched_here.contains(&pos) {
                            touched_here.push(pos);
                        }
                    }
                }
            }
            if acc_total > 0 {
                let updated = if rem == 0 {
                    None
                } else {
                    let mut copy = src.clone();
                    if copy.set_count(rem).is_err() {
                        return Err(());
                    }
                    Some(copy)
                };
                player
                    .set_inventory_slot(host, slot_idx as u32, updated)
                    .map_err(|_| ())?;
            }
            slot_moved = acc_total;
            slot_touched = touched_here;
            Ok(())
        });

        if tx_res.is_ok() && slot_moved > 0 {
            moved_total += slot_moved;
            distinct_items.insert(item_label(host, &src));
            for pos in slot_touched {
                touched_containers.insert(pos);
                let dst_pt = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.8, pos[2] as f64 + 0.5];
                spawn_flight_trail(host, level, origin, dst_pt, MATCHING_STACK_HIGHLIGHT_COLOR);
            }
        } else {
            failed_slots += 1;
        }
    }

    if moved_total == 0 {
        play_err(host, player);
        return format!(
            "[SIA] Could not deposit any items from {} into nearby storages ({failed_slots} unmatched slot(s)).",
            scope.label()
        );
    }

    play_ok(host, player, "minecraft:entity.item.pickup");
    record_use(state, player.uuid(), NudgeHintType::Deposit);
    format!(
        "[SIA] Deposited {moved_total} item(s) ({} type(s)) from {} into {} storage(s).",
        distinct_items.len(),
        scope.label(),
        touched_containers.len()
    )
}

/// Atomically extract up to `max_pull` items matching `target` from nearby storages and place
/// them into `player`'s `slot_idx` (`existing_count` items already present if topping up).
/// If `set_inventory_slot` fails, the entire extraction transaction rolls back — zero dupe/loss risk.
#[allow(clippy::too_many_arguments)]
fn restock_slot_atomic(
    host: &mut dyn ServerHost,
    level: LevelRef,
    origin: [f64; 3],
    player: PlayerRef,
    storages: &[[i32; 3]],
    slot_idx: u32,
    target: &ItemStack,
    existing_count: u32,
    max_pull: u32,
    touched: &mut BTreeSet<[i32; 3]>,
) -> u32 {
    if max_pull == 0 {
        return 0;
    }
    let mut slot_moved = 0u32;
    let mut slot_touched: Vec<[i32; 3]> = Vec::new();
    let tx_res: Result<(), ()> = host.transaction(|host, tx| {
        let mut need = max_pull;
        let mut acc_total = 0u32;
        let mut touched_here = Vec::new();
        let resource = ItemResource::of(target);
        for &pos in storages {
            if need == 0 {
                break;
            }
            let Some(cap) = acquire_items_cap(host, level, pos) else {
                continue;
            };
            let size = cap.size(host);
            let mut acc = 0u32;
            for ci in 0..size {
                if need == 0 {
                    break;
                }
                if cap.amount(host, ci) == 0 {
                    continue;
                }
                let took = cap.extract(host, tx, ci, &resource, need);
                acc += took;
                need -= took;
            }
            if acc > 0 {
                acc_total += acc;
                touched_here.push(pos);
            }
        }
        if acc_total > 0 {
            let mut updated = target.clone();
            updated
                .set_count(existing_count + acc_total)
                .map_err(|_| ())?;
            player
                .set_inventory_slot(host, slot_idx, Some(updated))
                .map_err(|_| ())?;
        }
        slot_moved = acc_total;
        slot_touched = touched_here;
        Ok(())
    });
    if tx_res.is_ok() && slot_moved > 0 {
        for pos in slot_touched {
            touched.insert(pos);
            let src_pt = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.8, pos[2] as f64 + 0.5];
            spawn_flight_trail(host, level, src_pt, origin, MATCHING_ITEM_HIGHLIGHT_COLOR);
        }
        slot_moved
    } else {
        0
    }
}

/// Execute the **Restock** action over an inventory scope (tops up partial stacks).
pub fn perform_restock_scope(
    state: &State,
    host: &mut dyn ServerHost,
    player: PlayerRef,
    scope: InventoryScope,
) -> String {
    let (Some(level), Some(origin)) = (player.level(host), player.entity().position(host)) else {
        return "[SIA] Could not resolve player position.".into();
    };
    let storages = nearby_storage_positions(host, level, origin, INTERACTION_RANGE);
    if storages.is_empty() {
        play_err(host, player);
        return format!("[SIA] No storage containers found within {INTERACTION_RANGE} blocks.");
    }

    let selected = player.selected_slot(host).unwrap_or(0);
    let (start, end) = scope.range(selected);
    let player_slots = read_player_slots(host, player);
    let mut moved_total = 0u32;
    let mut distinct_items = BTreeSet::new();
    let mut touched_containers = BTreeSet::new();
    let mut had_partial = false;

    for slot_idx in start..end {
        let Some(dst) = player_slots.get(slot_idx).and_then(|s| s.clone()) else {
            continue;
        };
        let max_stack = max_stack_of(host, &dst);
        if dst.count() >= max_stack {
            continue;
        }
        had_partial = true;
        let need = max_stack - dst.count();
        let took = restock_slot_atomic(
            host,
            level,
            origin,
            player,
            &storages,
            slot_idx as u32,
            &dst,
            dst.count(),
            need,
            &mut touched_containers,
        );
        if took > 0 {
            moved_total += took;
            distinct_items.insert(item_label(host, &dst));
        }
    }

    if moved_total == 0 {
        play_err(host, player);
        return if !had_partial {
            format!("[SIA] All stacks in {} are already full.", scope.label())
        } else {
            format!(
                "[SIA] No matching items found in nearby storages to restock {}.",
                scope.label()
            )
        };
    }

    play_ok(host, player, "minecraft:entity.item.pickup");
    record_use(state, player.uuid(), NudgeHintType::Restock);
    format!(
        "[SIA] Restocked {moved_total} item(s) ({} type(s)) into {} from {} storage(s).",
        distinct_items.len(),
        scope.label(),
        touched_containers.len()
    )
}

/// Execute the **Restock item** action pulling up to `requested` of `target` into player inventory.
pub fn perform_restock_item(
    state: &State,
    host: &mut dyn ServerHost,
    player: PlayerRef,
    target: ItemStack,
    requested: Option<u32>,
) -> String {
    let (Some(level), Some(origin)) = (player.level(host), player.entity().position(host)) else {
        return "[SIA] Could not resolve player position.".into();
    };
    let storages = nearby_storage_positions(host, level, origin, INTERACTION_RANGE);
    if storages.is_empty() {
        play_err(host, player);
        return format!("[SIA] No storage containers found within {INTERACTION_RANGE} blocks.");
    }

    let max_stack = max_stack_of(host, &target);
    let mut remaining = requested.unwrap_or(max_stack);
    let mut player_slots = read_player_slots(host, player);
    let mut moved_total = 0u32;
    let mut touched_containers = BTreeSet::new();

    // Pass 1: top up existing compatible stacks.
    for slot_idx in 0..MAIN_INV_END {
        if remaining == 0 {
            break;
        }
        let Some(existing) = player_slots[slot_idx].clone() else {
            continue;
        };
        if !existing.same_item(&target) || !existing.same_components(&target) {
            continue;
        }
        let slot_max = max_stack_of(host, &existing);
        if existing.count() >= slot_max {
            continue;
        }
        let space = (slot_max - existing.count()).min(remaining);
        let took = restock_slot_atomic(
            host,
            level,
            origin,
            player,
            &storages,
            slot_idx as u32,
            &existing,
            existing.count(),
            space,
            &mut touched_containers,
        );
        if took > 0 {
            let mut updated = existing.clone();
            let _ = updated.set_count(existing.count() + took);
            player_slots[slot_idx] = Some(updated);
            moved_total += took;
            remaining -= took;
        }
    }

    // Pass 2: occupy empty slots.
    for slot_idx in 0..MAIN_INV_END {
        if remaining == 0 {
            break;
        }
        if player_slots[slot_idx].is_some() {
            continue;
        }
        let space = max_stack.min(remaining);
        let took = restock_slot_atomic(
            host,
            level,
            origin,
            player,
            &storages,
            slot_idx as u32,
            &target,
            0,
            space,
            &mut touched_containers,
        );
        if took > 0 {
            let mut placed = target.clone();
            let _ = placed.set_count(took);
            player_slots[slot_idx] = Some(placed);
            moved_total += took;
            remaining -= took;
        }
    }

    if moved_total == 0 {
        play_err(host, player);
        return format!(
            "[SIA] Could not restock {} from nearby storages (none available or inventory full).",
            item_label(host, &target)
        );
    }

    play_ok(host, player, "minecraft:entity.item.pickup");
    record_use(state, player.uuid(), NudgeHintType::Restock);
    format!(
        "[SIA] Restocked {moved_total}x {} from {} storage(s).",
        item_label(host, &target),
        touched_containers.len()
    )
}

/// Helper: pull up to `requested` of `target` into `player_slots[0..MAIN_INV_END]` atomically.
#[allow(clippy::too_many_arguments)]
fn pull_item_into_player(
    host: &mut dyn ServerHost,
    level: LevelRef,
    origin: [f64; 3],
    player: PlayerRef,
    storages: &[[i32; 3]],
    player_slots: &mut [Option<ItemStack>],
    target: &ItemStack,
    requested: u32,
    touched: &mut BTreeSet<[i32; 3]>,
) -> u32 {
    let max_stack = max_stack_of(host, target);
    let mut remaining = requested;
    let mut moved_total = 0u32;

    // Pass 1: top up existing compatible stacks.
    for slot_idx in 0..MAIN_INV_END.min(player_slots.len()) {
        if remaining == 0 {
            break;
        }
        let Some(existing) = player_slots[slot_idx].clone() else {
            continue;
        };
        if !existing.same_item(target) || !existing.same_components(target) {
            continue;
        }
        let slot_max = max_stack_of(host, &existing);
        if existing.count() >= slot_max {
            continue;
        }
        let space = (slot_max - existing.count()).min(remaining);
        let took = restock_slot_atomic(
            host,
            level,
            origin,
            player,
            storages,
            slot_idx as u32,
            &existing,
            existing.count(),
            space,
            touched,
        );
        if took > 0 {
            let mut updated = existing.clone();
            let _ = updated.set_count(existing.count() + took);
            player_slots[slot_idx] = Some(updated);
            moved_total += took;
            remaining -= took;
        }
    }

    // Pass 2: occupy empty slots.
    for slot_idx in 0..MAIN_INV_END.min(player_slots.len()) {
        if remaining == 0 {
            break;
        }
        if player_slots[slot_idx].is_some() {
            continue;
        }
        let space = max_stack.min(remaining);
        let took = restock_slot_atomic(
            host,
            level,
            origin,
            player,
            storages,
            slot_idx as u32,
            target,
            0,
            space,
            touched,
        );
        if took > 0 {
            let mut placed = target.clone();
            let _ = placed.set_count(took);
            player_slots[slot_idx] = Some(placed);
            moved_total += took;
            remaining -= took;
        }
    }

    moved_total
}

/// Execute **Restock Recipe** pulling missing crafting ingredients for `target_item` from nearby
/// storages, respecting `ServerConfig.recipe_restock_enabled`.
pub fn perform_restock_recipe(
    state: &State,
    host: &mut dyn ServerHost,
    player: PlayerRef,
    target_item: &ItemStack,
    sets: u32,
) -> String {
    if !lock(&state.server_cfg).recipe_restock_enabled {
        play_err(host, player);
        return "[SIA] Recipe restocking is disabled by the server.".into();
    }
    let (Some(level), Some(origin)) = (player.level(host), player.entity().position(host)) else {
        return "[SIA] Could not resolve player position.".into();
    };
    let target_id = item_label(host, target_item);
    let sets = sets.max(1);

    // Find crafting recipes producing `target_id`.
    let recipes = host.recipes_of_type("minecraft:crafting");
    let matching: Vec<_> = recipes
        .iter()
        .filter(|r| {
            r.results
                .first()
                .is_some_and(|res| res.item().id(host) == target_id)
        })
        .collect();
    if matching.is_empty() {
        play_err(host, player);
        return format!("[SIA] No crafting recipe found for {target_id}.");
    }

    // Resolve alternative item keys for every crafting recipe producing `target_id`.
    let mut candidate_recipes: Vec<Vec<(Vec<ItemKey>, Vec<String>, u32)>> = Vec::new();
    for recipe in &matching {
        let mut slots = Vec::new();
        let mut valid = true;
        for ing in &recipe.ingredients {
            if let Ok(keys) = ing.item_keys(host) {
                if !keys.is_empty() {
                    let ids: Vec<String> = keys.iter().map(|k| k.id(host)).collect();
                    slots.push((keys.to_vec(), ids, sets));
                }
            } else {
                valid = false;
                break;
            }
        }
        if valid && !slots.is_empty() {
            candidate_recipes.push(slots);
        }
    }
    if candidate_recipes.is_empty() {
        play_err(host, player);
        return format!("[SIA] Could not resolve ingredients for {target_id}.");
    }

    // Build player inventory count map and check if any recipe is already fully satisfied.
    let mut player_slots = read_player_slots(host, player);
    let mut inv_counts: BTreeMap<String, u32> = BTreeMap::new();
    for s in player_slots.iter().take(MAIN_INV_END).flatten() {
        *inv_counts.entry(item_label(host, s)).or_insert(0) += s.count();
    }
    let mut resolved_with_shortfalls = Vec::new();
    for ingredients in candidate_recipes {
        let id_reqs: Vec<(Vec<String>, u32)> = ingredients
            .iter()
            .map(|(_, ids, count)| (ids.clone(), *count))
            .collect();
        let shortfalls = rules::compute_recipe_shortfalls(&inv_counts, &id_reqs);
        if shortfalls.is_empty() {
            play_ok(host, player, "minecraft:block.note_block.pling");
            return format!("[SIA] Recipe ingredients for {target_id} are already available.");
        }
        resolved_with_shortfalls.push((ingredients, shortfalls));
    }

    let storages = nearby_storage_positions(host, level, origin, INTERACTION_RANGE);
    if storages.is_empty() {
        play_err(host, player);
        return format!("[SIA] No storage containers found within {INTERACTION_RANGE} blocks.");
    }

    // Try candidate recipes in deterministic order, picking the first with items available
    // (or, if multiple recipes exist like stick from planks vs bamboo, preferring one that
    // actually has matching stock in nearby containers).
    let mut key_by_id: BTreeMap<String, ItemKey> = BTreeMap::new();
    for (ingredients, _) in &resolved_with_shortfalls {
        for (keys, ids, _) in ingredients {
            for (k, id) in keys.iter().zip(ids.iter()) {
                key_by_id.entry(id.clone()).or_insert(*k);
            }
        }
    }

    // Score each candidate recipe by how many missing ingredient items exist in nearby storages.
    let mut storage_counts: BTreeMap<String, u32> = BTreeMap::new();
    for &pos in &storages {
        if let Some(cap) = acquire_items_cap(host, level, pos) {
            let size = cap.size(host);
            for i in 0..size {
                let amt = cap.amount(host, i);
                if amt == 0 {
                    continue;
                }
                if let Some(res) = cap.resource(host, i) {
                    let id = res.as_stack().item().id(host);
                    *storage_counts.entry(id).or_insert(0) += amt;
                }
            }
        }
    }
    let best_idx = resolved_with_shortfalls
        .iter()
        .enumerate()
        .max_by_key(|(_, (_, shortfalls))| {
            let mut avail_map = storage_counts.clone();
            let mut satisfied = 0u32;
            for (alt_ids, need) in shortfalls {
                let mut rem = *need;
                for id in alt_ids {
                    if rem == 0 {
                        break;
                    }
                    if let Some(a) = avail_map.get_mut(id)
                        && *a > 0
                    {
                        let use_amt = (*a).min(rem);
                        *a -= use_amt;
                        rem -= use_amt;
                        satisfied += use_amt;
                    }
                }
            }
            satisfied
        })
        .map(|(idx, _)| idx)
        .unwrap_or(0);
    let (_, shortfalls) = resolved_with_shortfalls.swap_remove(best_idx);

    let mut moved_total = 0u32;
    let mut touched_containers = BTreeSet::new();
    for (alt_ids, need) in shortfalls {
        let mut rem = need;
        for id in alt_ids {
            if rem == 0 {
                break;
            }
            let Some(&key) = key_by_id.get(&id) else {
                continue;
            };
            let Some(probe) = ItemStack::new(key, 1) else {
                continue;
            };
            let took = pull_item_into_player(
                host,
                level,
                origin,
                player,
                &storages,
                &mut player_slots,
                &probe,
                rem,
                &mut touched_containers,
            );
            moved_total += took;
            rem -= took;
        }
    }

    if moved_total == 0 {
        play_err(host, player);
        return format!(
            "[SIA] Could not restock any recipe items for {target_id} from nearby storages."
        );
    }

    play_ok(host, player, "minecraft:entity.item.pickup");
    record_use(state, player.uuid(), NudgeHintType::Restock);
    format!(
        "[SIA] Restocked {moved_total} recipe item(s) for {target_id} from {} storage(s).",
        touched_containers.len()
    )
}
