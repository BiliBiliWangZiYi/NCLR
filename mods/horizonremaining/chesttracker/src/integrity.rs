//! `MemoryIntegrity`: forgets what has expired or is no longer there, one memory a tick.
use crate::config::ct;
use crate::memory::common_keys::OVERWORLD;
use crate::metadata::LifetimeCountMode;
use crate::time::Instant;
use crate::util::{Pos, block_id, lit};
use crate::{providers, storage};
use mod_api::*;
use std::cell::RefCell;

const TICKS_BETWEEN_ENTRY_REFILL: i64 = 600;
const RANGE: i64 = 32;

struct State {
    entries: Vec<Pos>,
    complete_at: i64,
    key_index: usize,
    key: String,
    index: usize,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        entries: Vec::new(),
        complete_at: -1,
        key_index: 0,
        key: OVERWORLD.to_owned(),
        index: 0,
    });
}

/// `AfterPlayerDestroyBlock`.
pub fn block_destroyed(h: &dyn ClientHost, pos: Pos) {
    let Some(key) = providers::current_key(h) else { return };
    storage::with_bank(|b| {
        let of_entity = b.keys.get(&key).and_then(|k| k.get(pos)).is_some_and(|m| m.entity_id.is_some());
        if b.metadata.integrity.remove_on_player_block_break && !of_entity {
            b.remove(&key, pos);
        }
    });
}

fn toast(h: &dyn ClientHost, s: &State, message: String) {
    if ct().debug.show_dev_hud {
        let progress = s.index as f32 / s.entries.len().max(1) as f32;
        crate::toast::integrity(h, lit(format!("Integrity: {}", s.key)), lit(message), progress);
    }
}

/// `END_LEVEL_TICK`.
pub fn tick(h: &dyn ClientHost) {
    STATE.with_borrow_mut(|s| {
        let now = crate::util::game_time(h);
        if storage::with_bank(|b| step(h, b, s, now)).is_none() {
            s.complete_at = -1;
            s.entries.clear();
        }
    });
}

fn step(h: &dyn ClientHost, bank: &mut crate::memory::Bank, s: &mut State, now: i64) {
    if s.entries.is_empty() && now >= s.complete_at + TICKS_BETWEEN_ENTRY_REFILL {
        if bank.keys.is_empty() {
            return;
        }
        if s.key_index >= bank.keys.len() {
            s.key_index = 0;
        }
        let Some((id, key)) = bank.keys.iter().nth(s.key_index) else { return };
        s.key = id.clone();
        s.key_index += 1;
        if !key.is_empty() {
            s.entries = key.memories.keys().copied().collect();
        }
        s.index = 0;
    }
    if s.entries.is_empty() {
        return;
    }
    if s.index >= s.entries.len() || !bank.keys.contains_key(&s.key) {
        s.index = s.entries.len();
        toast(h, s, "Complete".into());
        s.complete_at = now;
        s.entries.clear();
        return;
    }
    let pos = s.entries[s.index];
    s.index += 1;
    toast(h, s, format!("Checking {}/{}", s.index, s.entries.len()));
    let Some((key, memory)) = bank.keys.get(&s.key).and_then(|k| Some((k, k.memories.get(&pos)?))) else { return };
    let integrity = &bank.metadata.integrity;
    let kept = key.overrides.get(&pos).is_some_and(|o| o.should_keep());
    if !(integrity.preserve_named && key.has_custom_name(pos, memory)) && !kept {
        if let Some(lifetime) = integrity.memory_lifetime.seconds() {
            let age = match integrity.lifetime_count_mode {
                LifetimeCountMode::RealTime => {
                    let (now, then) = (Instant::now(), memory.real_timestamp);
                    now.seconds - then.seconds - i64::from(now.nanos < then.nanos)
                }
                LifetimeCountMode::WorldTime => (now - memory.world_timestamp) / 20,
                LifetimeCountMode::LoadedTime => (bank.metadata.loaded_time - memory.loaded_timestamp) / 20,
            };
            if age > lifetime {
                log::debug!("Expiry: Removing {pos:?}@{}, {} seconds out of date", s.key, age - lifetime);
                bank.remove(&s.key, pos);
                return;
            }
        }
    }
    if !integrity.check_periodically_for_missing_blocks || memory.entity_id.is_some() {
        return;
    }
    let Some(container) = &memory.container else { return };
    let Some(player) = h.local_player().and_then(|p| p.entity().position(h)) else { return };
    let distance: i64 = (0..3).map(|i| (i64::from(pos[i]) - player[i].floor() as i64).pow(2)).sum();
    if distance >= RANGE * RANGE || providers::current_key(h).as_deref() != Some(s.key.as_str()) {
        return;
    }
    let Some(state) = h.client_session().client_level().and_then(|l| l.block_state(h, pos)) else { return };
    // `BlockEntityType.validBlocks` of what stands there has the remembered block.
    let kind = |block: &str| h.block_state_id(block).and_then(|b| h.block_states().block_entity_type(b));
    let there = h.block_states().block_entity_type(state);
    if there.is_none() || there != kind(container) {
        log::debug!("Periodic Check: Removing {pos:?}@{} ({})", s.key, block_id(h, state));
        bank.remove(&s.key, pos);
    }
}
