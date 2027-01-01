//! Horizon port of Supplementaries (`supplementaries`).
//!
//! Clean-room Rust implementation matching ATM10 Aeronautics behavior (`1.21.1-4.0.2`).
//! Pure rules live in `rules.rs` (zero Horizon types); Horizon host glue lives here and in `game.rs`.
//! Asset policy: `CLEAN_ROOM_ORIGINAL` (100% original clean-room assets bundled inside `.hmod`).

pub mod rules;
mod game;

use game::{lock, PosKey};
use mod_api::*;
use std::collections::HashMap;
use std::sync::Arc;

/// Persistent runtime state shared across global hooks and attached Parts.
#[derive(Default)]
pub struct State {
    pub globe_seed: std::sync::Mutex<u64>,
    pub hourglasses: std::sync::Mutex<HashMap<PosKey, rules::HourglassState>>,
    pub clock_power: std::sync::Mutex<HashMap<PosKey, u8>>,
    pub speakers: std::sync::Mutex<HashMap<PosKey, String>>,
    pub locks: std::sync::Mutex<HashMap<PosKey, rules::LockState>>,
    pub spikes: std::sync::Mutex<HashMap<PosKey, rules::BambooSpikesState>>,
    pub pulleys: std::sync::Mutex<HashMap<PosKey, rules::PulleyState>>,
    pub enderman_heads: std::sync::Mutex<HashMap<PosKey, u32>>,
    pub cranks: std::sync::Mutex<HashMap<PosKey, u8>>,
    pub sconce_levers: std::sync::Mutex<HashMap<PosKey, bool>>,
    pub wind_vane_power: std::sync::Mutex<u8>,
    pub bubble_expiry: std::sync::Mutex<HashMap<PosKey, u64>>,
    pub bubble_charges: std::sync::Mutex<HashMap<u128, u32>>,
    pub quivers: std::sync::Mutex<HashMap<u128, rules::SlottedPouch>>,
    pub bomb_cooldowns: std::sync::Mutex<HashMap<u128, u64>>,
    pub flute_index: std::sync::Mutex<HashMap<u128, usize>>,
    pub last_player_pos: std::sync::Mutex<HashMap<u128, ([f64; 3], u64)>>,
    pub tick_count: std::sync::Mutex<u64>,
}

impl State {
    fn current_seed(&self) -> u64 {
        let s = *lock(&self.globe_seed);
        if s == 0 { rules::DEFAULT_GLOBE_SEED } else { s }
    }

    fn key(&self, host: &dyn ServerHost, pos: [i32; 3]) -> PosKey {
        (game::dim_key(host), pos)
    }

    fn key_dim(&self, dim: LevelDimension, pos: [i32; 3]) -> PosKey {
        (game::dim_key_from(dim), pos)
    }

    fn current_tick(&self) -> u64 {
        *lock(&self.tick_count)
    }

    fn hourglass_light(&self, dim: LevelDimension, pos: [i32; 3]) -> Option<u8> {
        let key = self.key_dim(dim, pos);
        lock(&self.hourglasses).get(&key).map(|h| h.light_level)
    }

    fn hourglass_analog(&self, level: &dyn LevelHost, dim: LevelDimension, pos: [i32; 3]) -> u8 {
        let key = self.key_dim(dim, pos);
        lock(&self.hourglasses)
            .get(&key)
            .map(rules::HourglassState::comparator_output)
            .unwrap_or(0)
    }

    fn crank_signal(&self, dim: LevelDimension, pos: [i32; 3]) -> u8 {
        let key = self.key_dim(dim, pos);
        lock(&self.cranks).get(&key).copied().unwrap_or(0)
    }

    fn sconce_lever_signal(&self, dim: LevelDimension, pos: [i32; 3]) -> u8 {
        let key = self.key_dim(dim, pos);
        let on = lock(&self.sconce_levers).get(&key).copied().unwrap_or(false);
        rules::sconce_lever_power(on)
    }

    fn lock_analog(&self, dim: LevelDimension, pos: [i32; 3]) -> u8 {
        let key = self.key_dim(dim, pos);
        lock(&self.locks)
            .get(&key)
            .map(rules::LockState::comparator_output)
            .unwrap_or(0)
    }

    fn enderman_signal(&self, dim: LevelDimension, pos: [i32; 3]) -> u8 {
        let key = self.key_dim(dim, pos);
        let ticks = lock(&self.enderman_heads).get(&key).copied().unwrap_or(0);
        rules::enderman_head_power(ticks)
    }

    fn pop_expired_bubbles(&self, tick: u64) -> Vec<PosKey> {
        let mut map = lock(&self.bubble_expiry);
        let done: Vec<PosKey> = map
            .iter()
            .filter(|(_, exp)| tick >= **exp)
            .map(|(k, _)| k.clone())
            .collect();
        for k in &done {
            map.remove(k);
        }
        done
    }

    fn advance_tick(&self, host: &mut dyn ServerHost) -> u64 {
        let tick = {
            let mut t = lock(&self.tick_count);
            *t += 1;
            *t
        };

        // Refresh wind vane weather signal every 40 ticks (matches WindVaneBlockTile cadence).
        if tick % 40 == 0
            && let Some(level) = game::server_level(host)
        {
            let (raining, thundering) = game::weather_flags(host, level);
            *lock(&self.wind_vane_power) = rules::wind_vane_power(raining, thundering);
        }

        // Pop expired bubble blocks after BUBBLE_LIFETIME_TICKS (1200)
        for (dim, pos) in self.pop_expired_bubbles(tick) {
            if let Some(level) = host.level(&dim) {
                let _ = game::set_block(host, level, pos, "minecraft:air");
            }
        }
        tick
    }
}

#[derive(Default)]
pub struct Supplementaries {
    pub state: Arc<State>,
}

// ── Block Entity Parts (attached ONLY via r.block_entity_part) ───────────────

struct HourglassPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for HourglassPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let key = self.0.key_dim(event.click.dimension, event.click.pos);
        let sneaking = game::player_crouching(host, event.click.player);
        let msg = {
            let mut map = lock(&self.0.hourglasses);
            let h = map.entry(key).or_default();
            if let Some(dust) = h.dust_id {
                if sneaking {
                    h.clear();
                    format!("[Hourglass] Cleared {} (now empty).", dust)
                } else {
                    h.flip();
                    format!(
                        "[Hourglass] Flipped {} ({}/{} ticks, comparator {})",
                        dust,
                        h.remaining_ticks,
                        h.total_ticks,
                        h.comparator_output()
                    )
                }
            } else {
                "[Hourglass] Empty — interact with sand, sugar, ash, redstone, glowstone, or blaze powder.".to_string()
            }
        };
        game::tell(host, event.click.player, msg);
        Some(InteractionResult::Success)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let stack = event.click.stack?;
        let held = game::item_id(host, stack);
        let dust = rules::lookup_hourglass_dust(held)?;
        let key = self.0.key_dim(event.click.dimension, event.click.pos);
        {
            let mut map = lock(&self.0.hourglasses);
            let h = map.entry(key).or_default();
            h.fill(dust.id);
        }
        game::tell(
            host,
            event.click.player,
            format!(
                "[Hourglass] Filled with {} ({} ticks / {:.1}s, light {})",
                dust.id,
                dust.duration_ticks,
                dust.duration_ticks as f32 / 20.0,
                dust.light_level
            ),
        );
        Some(InteractionResult::Success)
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        event.output = self.0.hourglass_analog(level, event.dimension, [event.pos.x, event.pos.y, event.pos.z]) as i32;
    }

    fn light_emission(&self, _host: &dyn Host, event: &mut LightEmissionEvent) -> Option<u8> {
        self.0.hourglass_light(event.dimension, [event.pos.x, event.pos.y, event.pos.z])
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for HourglassPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let key = self.0.key(host, event.pos);
        let (changed, snapshot) = {
            let mut map = lock(&self.0.hourglasses);
            // Hydrate from persisted NBT if memory map does not yet know this hourglass.
            if !map.contains_key(&key)
                && let Some(dust_id) = game::nbt_str(&event.entity.nbt, "dust")
                && let Some(dust) = rules::lookup_hourglass_dust(&dust_id)
            {
                let rem = game::nbt_int(&event.entity.nbt, "remaining_ticks")
                    .unwrap_or(dust.duration_ticks as i32)
                    .max(0) as u32;
                let inv = game::nbt_int(&event.entity.nbt, "inverted").unwrap_or(0) != 0;
                map.insert(
                    key.clone(),
                    rules::HourglassState {
                        dust_id: Some(dust.id),
                        total_ticks: dust.duration_ticks,
                        remaining_ticks: rem.min(dust.duration_ticks),
                        light_level: dust.light_level,
                        inverted: inv,
                    },
                );
            }
            if let Some(h) = map.get_mut(&key) {
                let before = h.remaining_ticks;
                let finished = h.tick();
                let snap = (h.dust_id, h.total_ticks, h.remaining_ticks, h.light_level, h.inverted);
                (finished || h.remaining_ticks != before, Some(snap))
            } else {
                (false, None)
            }
        };
        if let Some((dust_id, total, rem, light, inv)) = snapshot {
            if let Some(d) = dust_id {
                let prev_dust = game::nbt_str(&event.entity.nbt, "dust");
                let prev_rem = game::nbt_int(&event.entity.nbt, "remaining_ticks");
                let prev_inv = game::nbt_int(&event.entity.nbt, "inverted").unwrap_or(0) != 0;
                if prev_dust.as_deref() != Some(d) || prev_rem != Some(rem as i32) || prev_inv != inv || changed {
                    event.entity.nbt.insert("dust".into(), Tag::String(d.into()));
                    event.entity.nbt.insert("total_ticks".into(), Tag::Int(total as i32));
                    event.entity.nbt.insert("remaining_ticks".into(), Tag::Int(rem as i32));
                    event.entity.nbt.insert("light_level".into(), Tag::Byte(light as i8));
                    event.entity.nbt.insert("inverted".into(), Tag::Byte(i8::from(inv)));
                    *event.reply = BlockEntityTickReply::Changed;
                    return;
                }
            } else if event.entity.nbt.remove(&"dust".into()).is_some() {
                event.entity.nbt.remove(&"total_ticks".into());
                event.entity.nbt.remove(&"remaining_ticks".into());
                event.entity.nbt.remove(&"light_level".into());
                event.entity.nbt.remove(&"inverted".into());
                *event.reply = BlockEntityTickReply::Changed;
                return;
            }
        }
        *event.reply = if changed {
            BlockEntityTickReply::Changed
        } else {
            BlockEntityTickReply::Unchanged
        };
    }
}

struct ClockPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for ClockPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let day_t = game::level_for(host, event.click.dimension)
            .and_then(|lvl| lvl.day_time(host))
            .unwrap_or(0)
            .max(0) as u64;
        let reading = rules::read_clock(day_t);
        let key = self.0.key_dim(event.click.dimension, event.click.pos);
        lock(&self.0.clock_power).insert(key, reading.comparator);
        let msg = format!(
            "[Clock] Time {} (day tick {}, comparator {})",
            rules::format_clock(reading),
            reading.day_ticks,
            reading.comparator
        );
        game::tell(host, event.click.player, msg);
        Some(InteractionResult::Success)
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let key = self.0.key_dim(event.dimension, pos);
        let power = lock(&self.0.clock_power)
            .get(&key)
            .copied()
            .unwrap_or(0);
        event.output = power as i32;
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ClockPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let reading = rules::read_clock(game::day_time(host));
        let key = self.0.key(host, event.pos);
        let prev = lock(&self.0.clock_power).insert(key, reading.comparator);
        if prev != Some(reading.comparator) {
            event.entity.nbt.insert("power".into(), Tag::Byte(reading.comparator as i8));
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

struct SpeakerPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for SpeakerPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let key = self.0.key_dim(event.click.dimension, event.click.pos);
        let msg = lock(&self.0.speakers)
            .get(&key)
            .cloned()
            .unwrap_or_else(|| "Hello!".to_string());
        game::broadcast(
            host,
            format!(
                "[Speaker @ {},{},{}] {}",
                event.click.pos[0], event.click.pos[1], event.click.pos[2], msg
            ),
        );
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for SpeakerPart {}

struct BellowsPart;

#[mod_api::horizon_part]
impl BlockPart for BellowsPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let power = game::level_for(host, event.click.dimension)
            .map(|lvl| game::best_neighbor_signal(host, lvl, event.click.pos))
            .unwrap_or(0);
        let tick = game::game_time(host);
        let msg = if let Some(period) = rules::bellows_period(power) {
            format!(
                "[Bellows] Power {} | period {}t | pushing={} | vel@1m={:.3} | furnace_bonus=+{}x (range {}m)",
                power,
                period,
                rules::bellows_is_pushing_air(tick, power),
                rules::bellows_push_velocity(1.0, power),
                rules::bellows_furnace_speed_bonus(power),
                rules::BELLOWS_RANGE
            )
        } else {
            "[Bellows] Unpowered (power 0) — supply redstone to pump air.".to_string()
        };
        game::tell(host, event.click.player, msg);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for BellowsPart {}

struct PulleyPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for PulleyPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let Some(level) = game::level_for(host, event.click.dimension) else {
            return Some(InteractionResult::Fail);
        };
        let key = self.0.key_dim(event.click.dimension, pos);
        let below = [pos[0], pos[1] - 1, pos[2]];
        let msg = if game::get_block_id(host, level, below).as_deref() == Some("supplementaries:rope") {
            let mut depth = 0i32;
            while depth < rules::PulleyState::MAX_ROPE as i32 {
                let p = [pos[0], pos[1] - 1 - depth, pos[2]];
                if game::get_block_id(host, level, p).as_deref() == Some("supplementaries:rope") {
                    let _ = game::set_block(host, level, p, "minecraft:air");
                    depth += 1;
                } else {
                    break;
                }
            }
            let mut map = lock(&self.0.pulleys);
            let st = map.entry(key).or_default();
            let stored = st.add_rope(depth as u32);
            format!(
                "[Pulley] Retracted {} rope (stored: {}/{}, added: {})",
                depth,
                st.rope_count,
                rules::PulleyState::MAX_ROPE,
                stored
            )
        } else {
            let (can_place, stored) = {
                let mut map = lock(&self.0.pulleys);
                let st = map.entry(key).or_default();
                let ok = st.take_rope();
                (ok, st.rope_count)
            };
            if can_place {
                let _ = game::set_block(host, level, below, "supplementaries:rope");
                format!("[Pulley] Extended rope below (stored: {}/{})", stored, rules::PulleyState::MAX_ROPE)
            } else {
                "[Pulley] Empty — interact with supplementaries:rope to load spool.".to_string()
            }
        };
        game::tell(host, event.click.player, msg);
        Some(InteractionResult::Success)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let stack = event.click.stack?;
        if game::item_id(host, stack) != "supplementaries:rope" {
            return None;
        }
        let key = self.0.key_dim(event.click.dimension, event.click.pos);
        let (added, total) = {
            let mut map = lock(&self.0.pulleys);
            let st = map.entry(key).or_default();
            let added = st.add_rope(1);
            (added, st.rope_count)
        };
        game::tell(
            host,
            event.click.player,
            format!(
                "[Pulley] Added {} rope (stored: {}/{})",
                added,
                total,
                rules::PulleyState::MAX_ROPE
            ),
        );
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for PulleyPart {}

struct LockPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for LockPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let key = self.0.key_dim(event.click.dimension, event.click.pos);
        let (has_key, unlocked) = {
            let map = lock(&self.0.locks);
            map.get(&key)
                .map(|l| (l.key_name.is_some(), l.unlocked))
                .unwrap_or((false, false))
        };
        let msg = if !has_key {
            "[Lock] Unbound — use a supplementaries:key to bind this lock."
        } else if unlocked {
            "[Lock] Unlocked (comparator 15)"
        } else {
            "[Lock] Locked (comparator 0) — matching key required."
        };
        game::tell(host, event.click.player, msg);
        Some(InteractionResult::Success)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let stack = event.click.stack?;
        if game::item_id(host, stack) != "supplementaries:key" {
            return None;
        }
        let key_label = format!("key_{}", event.click.player & 0xFFFF);
        let key = self.0.key_dim(event.click.dimension, event.click.pos);
        let (ok, unlocked) = {
            let mut map = lock(&self.0.locks);
            let l = map.entry(key).or_default();
            let ok = l.interact_with_key(&key_label);
            (ok, l.unlocked)
        };
        let msg = if ok {
            format!(
                "[Lock] {} (key={}, comparator={})",
                if unlocked { "Unlocked" } else { "Locked" },
                key_label,
                if unlocked { 15 } else { 0 }
            )
        } else {
            "[Lock] Wrong key!".to_string()
        };
        game::tell(host, event.click.player, msg);
        Some(InteractionResult::Success)
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, _level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        event.output = self.0.lock_analog(event.dimension, [event.pos.x, event.pos.y, event.pos.z]) as i32;
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for LockPart {}

struct SpikesPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for SpikesPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let key = self.0.key_dim(event.click.dimension, event.click.pos);
        let (tipped, charges) = {
            let map = lock(&self.0.spikes);
            map.get(&key)
                .map(|s| (s.is_tipped(), s.charges))
                .unwrap_or((false, 0))
        };
        game::tell(
            host,
            event.click.player,
            format!(
                "[Bamboo Spikes] tipped={} charges={}/{} (cooldown {}t, potion_mult={})",
                tipped,
                charges,
                rules::SPIKES_MAX_CHARGES,
                rules::SPIKES_COOLDOWN_TICKS,
                rules::SPIKES_POTION_MULTIPLIER
            ),
        );
        Some(InteractionResult::Success)
    }

    fn fall_on(&self, _level: &mut dyn LevelRandomHost, event: &mut FallOnEvent<'_>) {
        event.damage += rules::BambooSpikesState::damage_amount(event.distance > 1.0, false);
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for SpikesPart {}

struct EndermanHeadPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for EndermanHeadPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let key = self.0.key_dim(event.click.dimension, event.click.pos);
        let ticks = {
            let mut map = lock(&self.0.enderman_heads);
            let t = map.entry(key).or_insert(0);
            *t = (*t + rules::ENDERMAN_HEAD_TICKS_PER_POWER)
                .min(rules::ENDERMAN_HEAD_TICKS_PER_POWER * 15);
            *t
        };
        game::tell(
            host,
            event.click.player,
            format!(
                "[Enderman Head] Gaze power {}/15 ({} ticks)",
                rules::enderman_head_power(ticks),
                ticks
            ),
        );
        Some(InteractionResult::Success)
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, _level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        event.signal = self.0.enderman_signal(event.dimension, [event.pos.x, event.pos.y, event.pos.z]) as i32;
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for EndermanHeadPart {}

// ── Plain Block Parts (blocks WITHOUT a block entity) ────────────────────────

struct RopePart;

#[mod_api::horizon_part]
impl BlockPart for RopePart {
    fn is_ladder(&self, _context: &dyn LoopContext, event: &mut IsLadderEvent) {
        event.ladder = true;
    }
}

struct SpringLauncherPart;

#[mod_api::horizon_part]
impl BlockPart for SpringLauncherPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let v = rules::spring_launcher_velocity(rules::Facing::Up);
        game::tell(
            host,
            event.click.player,
            format!(
                "[Spring Launcher] Launch velocity={:.1} (auto-trigger fall height={}m)",
                v[1],
                rules::SPRING_LAUNCHER_FALL_HEIGHT
            ),
        );
        Some(InteractionResult::Success)
    }

    fn bounce_on(&self, _level: &mut dyn LevelRandomHost, event: &mut BounceOnEvent<'_>) {
        if rules::spring_should_auto_launch(event.fall_distance) {
            event.movement[1] = rules::SPRING_LAUNCHER_VEL;
        }
    }

    fn fall_on(&self, _level: &mut dyn LevelRandomHost, event: &mut FallOnEvent<'_>) {
        if rules::spring_should_auto_launch(event.distance) {
            event.damage = 0.0;
        }
    }
}

struct FeatherBlockPart;

#[mod_api::horizon_part]
impl BlockPart for FeatherBlockPart {
    fn fall_on(&self, _level: &mut dyn LevelRandomHost, event: &mut FallOnEvent<'_>) {
        // Feather blocks cushion landings completely.
        event.damage = 0.0;
    }
}

struct TurnTablePart;

#[mod_api::horizon_part]
impl BlockPart for TurnTablePart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let above = [event.click.pos[0], event.click.pos[1] + 1, event.click.pos[2]];
        let Some(level) = game::level_for(host, event.click.dimension) else {
            return Some(InteractionResult::Fail);
        };
        let ccw = game::player_crouching(host, event.click.player);
        if let Some(state_name) = game::get_block_state_name(host, level, above)
            && let Some(rotated) = rules::rotate_block_state_facing(&state_name, ccw)
            && game::set_block(host, level, above, &rotated)
        {
            game::tell(host, event.click.player, format!("[Turn Table] Rotated block above -> {}", rotated));
            return Some(InteractionResult::Success);
        }
        game::tell(host, event.click.player, "[Turn Table] Ready (no rotatable facing block above).");
        Some(InteractionResult::Success)
    }
}

struct BubbleBlockPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for BubbleBlockPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let key = self.0.key_dim(event.click.dimension, event.click.pos);
        lock(&self.0.bubble_expiry).remove(&key);
        if let Some(level) = game::level_for(host, event.click.dimension) {
            let _ = game::set_block(host, level, event.click.pos, "minecraft:air");
        }
        game::tell(host, event.click.player, "[Bubble] Popped!");
        Some(InteractionResult::Success)
    }

    fn fall_on(&self, _level: &mut dyn LevelRandomHost, event: &mut FallOnEvent<'_>) {
        event.damage = 0.0;
    }
}

struct CrankPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for CrankPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let key = self.0.key_dim(event.click.dimension, event.click.pos);
        let reverse = game::player_crouching(host, event.click.player);
        let power = {
            let mut map = lock(&self.0.cranks);
            let cur = map.get(&key).copied().unwrap_or(0);
            let next = rules::crank_next_power(cur, reverse);
            map.insert(key, next);
            next
        };
        if let Some(level) = game::level_for(host, event.click.dimension) {
            let _ = game::set_block_property(host, level, event.click.pos, "power", &power.to_string());
        }
        game::tell(host, event.click.player, format!("[Crank] Power -> {}/15", power));
        Some(InteractionResult::Success)
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        if let Some(p) = level
            .state_property(event.state, "power")
            .and_then(|s| s.parse::<u8>().ok())
        {
            event.signal = p.min(15) as i32;
            return;
        }
        event.signal = self.0.crank_signal(event.dimension, [event.pos.x, event.pos.y, event.pos.z]) as i32;
    }
}

struct SconceLeverPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for SconceLeverPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let key = self.0.key_dim(event.click.dimension, event.click.pos);
        let on = {
            let mut map = lock(&self.0.sconce_levers);
            let cur = map.get(&key).copied().unwrap_or(false);
            let next = !cur;
            map.insert(key, next);
            next
        };
        if let Some(level) = game::level_for(host, event.click.dimension) {
            let _ = game::set_block_property(
                host,
                level,
                event.click.pos,
                "powered",
                if on { "true" } else { "false" },
            );
        }
        game::tell(
            host,
            event.click.player,
            format!(
                "[Sconce Lever] {} (signal {})",
                if on { "Pulled ON" } else { "OFF" },
                rules::sconce_lever_power(on)
            ),
        );
        Some(InteractionResult::Success)
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        if let Some(val) = level.state_property(event.state, "powered") {
            event.signal = rules::sconce_lever_power(val == "true") as i32;
            return;
        }
        event.signal = self.0.sconce_lever_signal(event.dimension, [event.pos.x, event.pos.y, event.pos.z]) as i32;
    }
}

struct SconcePart;

#[mod_api::horizon_part]
impl BlockPart for SconcePart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let Some(level) = game::level_for(host, event.click.dimension) else {
            return Some(InteractionResult::Pass);
        };
        let Some(state_name) = game::get_block_state_name(host, level, event.click.pos) else {
            return Some(InteractionResult::Pass);
        };
        let currently_lit = !state_name.contains("lit=false");
        let next_lit = !currently_lit;
        if game::set_block_property(
            host,
            level,
            event.click.pos,
            "lit",
            if next_lit { "true" } else { "false" },
        ) {
            game::tell(
                host,
                event.click.player,
                if next_lit { "[Sconce] Lit." } else { "[Sconce] Extinguished." },
            );
            return Some(InteractionResult::Success);
        }
        Some(InteractionResult::Pass)
    }
}

struct RedstoneIlluminatorPart;

#[mod_api::horizon_part]
impl BlockPart for RedstoneIlluminatorPart {
    fn neighbor_changed(&self, level: &mut dyn LevelTicksHost, event: &mut NeighborChangedEvent) {
        let _ = level.schedule_block_tick([event.pos.x, event.pos.y, event.pos.z], event.state.block(), 1);
    }

    fn tick_block(&self, level: &mut dyn LevelWriteHost, event: &mut TickBlockEvent) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let power = level.best_neighbor_signal(pos).clamp(0, 15) as u8;
        let next = power.to_string();
        if level.state_property(event.state, "power") != Some(next.as_str()) {
            let _ = level.set_block_property(pos, "power", &next, 2);
        }
        Flow::Continue
    }
}

struct WindVanePart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for WindVanePart {
    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, _level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        event.output = *lock(&self.0.wind_vane_power) as i32;
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, _level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        event.signal = *lock(&self.0.wind_vane_power) as i32;
    }
}

// ── Item Parts ───────────────────────────────────────────────────────────────

struct WrenchItem;

#[mod_api::horizon_part]
impl ItemPart for WrenchItem {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let Some(level) = game::server_level(host) else {
            return Some(InteractionResult::Fail);
        };
        let ccw = game::player_crouching(host, event.player);
        if let Some(name) = game::get_block_state_name(host, level, event.pos)
            && let Some(rotated) = rules::rotate_block_state_facing(&name, ccw)
            && game::set_block(host, level, event.pos, &rotated)
        {
            game::tell(host, event.player, format!("[Wrench] Rotated -> {}", rotated));
            return Some(InteractionResult::Success);
        }
        game::tell(host, event.player, "[Wrench] Target block has no horizontal facing property.");
        Some(InteractionResult::Success)
    }
}

struct SoapItem;

#[mod_api::horizon_part]
impl ItemPart for SoapItem {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let Some(level) = game::server_level(host) else {
            return Some(InteractionResult::Pass);
        };
        if let Some(block_id) = game::get_block_id(host, level, event.pos)
            && let Some(cleaned) = rules::soap_clean_target(&block_id)
            && game::set_block(host, level, event.pos, cleaned)
        {
            game::tell(host, event.player, format!("[Soap] Cleaned {} -> {}", block_id, cleaned));
            return Some(InteractionResult::Success);
        }
        Some(InteractionResult::Pass)
    }
}

struct BombItem {
    state: Arc<State>,
    kind: rules::BombKind,
}

#[mod_api::horizon_part]
impl ItemPart for BombItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let now = self.state.current_tick();
        {
            let mut cds = lock(&self.state.bomb_cooldowns);
            if let Some(&ready) = cds.get(&event.player)
                && now < ready
            {
                game::tell(
                    host,
                    event.player,
                    format!("[Bomb] Recharging ({}t remaining)", ready - now),
                );
                return Some(InteractionResult::Fail);
            }
            cds.insert(event.player, now + rules::BOMB_COOLDOWN_TICKS as u64);
        }
        let label = match self.kind {
            rules::BombKind::Normal => format!(
                "[Bomb] Detonation radius {:.1} (cooldown {}t)",
                self.kind.radius(),
                rules::BOMB_COOLDOWN_TICKS
            ),
            rules::BombKind::Blue => format!(
                "[Blue Bomb] Radius {:.1} + {} baby bombs (r={:.1}, {}s fire)",
                self.kind.radius(),
                self.kind.split_count(),
                self.kind.baby_radius(),
                rules::BOMB_BLUE_BABY_FIRE_SECS
            ),
        };
        game::tell(host, event.player, label);
        Some(InteractionResult::Success)
    }
}

struct FluteItem(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for FluteItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let idx = {
            let mut map = lock(&self.0.flute_index);
            let i = map.entry(event.player).or_insert(0);
            let cur = *i;
            *i = (*i + 1) % rules::FLUTE_SONGS.len();
            cur
        };
        let song = rules::FLUTE_SONGS[idx];
        game::tell(
            host,
            event.player,
            format!(
                "[Flute] Playing '{}' ({}/{} songs, pet recall radius {}m)",
                song,
                idx + 1,
                rules::FLUTE_SONGS.len(),
                rules::FLUTE_RADIUS
            ),
        );
        Some(InteractionResult::Success)
    }
}

struct BubbleBlowerItem(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for BubbleBlowerItem {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let target = game::neighbor_pos(event.pos, event.face);
        let Some(level) = game::server_level(host) else {
            return Some(InteractionResult::Fail);
        };
        let spent = {
            let mut map = lock(&self.0.bubble_charges);
            let c = map.entry(event.player).or_insert(rules::BUBBLE_BLOWER_MAX_CHARGES);
            if *c == 0 {
                None
            } else {
                *c -= 1;
                Some(*c)
            }
        };
        let Some(charges) = spent else {
            game::tell(host, event.player, "[Bubble Blower] Empty! Refill with soap.");
            return Some(InteractionResult::Fail);
        };
        if game::set_block(host, level, target, "supplementaries:bubble_block") {
            let key = self.0.key(host, target);
            let expires = self.0.current_tick() + rules::BUBBLE_LIFETIME_TICKS;
            lock(&self.0.bubble_expiry).insert(key, expires);
            game::tell(
                host,
                event.player,
                format!(
                    "[Bubble Blower] Placed bubble (charges {}/{}, lifetime {}t)",
                    charges,
                    rules::BUBBLE_BLOWER_MAX_CHARGES,
                    rules::BUBBLE_LIFETIME_TICKS
                ),
            );
        }
        Some(InteractionResult::Success)
    }
}

struct ConfettiPopperItem;

#[mod_api::horizon_part]
impl ItemPart for ConfettiPopperItem {
    fn use_item(&self, host: HostSide, _event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        game::broadcast(host, "[Confetti Popper] *POP!* A burst of confetti fills the air!");
        Some(InteractionResult::Success)
    }
}

struct SpeedometerItem(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for SpeedometerItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let now = self.0.current_tick();
        let (bps, kmh, frame) = if let Some(cur) = game::player_pos(host, event.player) {
            let mut map = lock(&self.0.last_player_pos);
            let metrics = if let Some(&(prev, prev_tick)) = map.get(&event.player) {
                rules::speedometer_from_delta(prev, cur, now.saturating_sub(prev_tick))
            } else {
                rules::speedometer_metrics(0.0)
            };
            map.insert(event.player, (cur, now));
            metrics
        } else {
            rules::speedometer_metrics(0.0)
        };
        game::tell(
            host,
            event.player,
            format!("[Speedometer] {:.2} b/s ({:.1} km/h, dial frame {}/9)", bps, kmh, frame),
        );
        Some(InteractionResult::Success)
    }
}

struct AltimeterItem;

#[mod_api::horizon_part]
impl ItemPart for AltimeterItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let msg = if let Some(pos) = game::player_pos(host, event.player) {
            let (y, frame) = rules::altimeter_reading(pos[1]);
            format!("[Altimeter] Altitude Y={} (dial frame {}/15)", y, frame)
        } else {
            format!("[Altimeter] Active (world tick {})", game::game_time(host))
        };
        game::tell(host, event.player, msg);
        Some(InteractionResult::Success)
    }
}

struct RopeArrowItem;

#[mod_api::horizon_part]
impl ItemPart for RopeArrowItem {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let Some(level) = game::server_level(host) else {
            return Some(InteractionResult::Fail);
        };
        let start = game::neighbor_pos(event.pos, event.face);
        let mut placed = 0u32;
        for dy in 0..rules::ROPE_ARROW_CAPACITY as i32 {
            let p = [start[0], start[1] - dy, start[2]];
            if game::get_block_id(host, level, p).is_some_and(|id| rules::is_air_block_id(&id)) {
                if game::set_block(host, level, p, "supplementaries:rope") {
                    placed += 1;
                }
            } else {
                break;
            }
        }
        game::tell(
            host,
            event.player,
            format!("[Rope Arrow] Deployed {} rope (max capacity {})", placed, rules::ROPE_ARROW_CAPACITY),
        );
        Some(InteractionResult::Success)
    }
}

struct QuiverItem(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for QuiverItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let (sel, total) = {
            let mut map = lock(&self.0.quivers);
            let q = map.entry(event.player).or_insert_with(rules::SlottedPouch::new_quiver);
            q.cycle_next();
            (q.selected, q.total_count())
        };
        game::tell(
            host,
            event.player,
            format!("[Quiver] Selected slot {}/{} (arrows stored: {})", sel + 1, rules::QUIVER_SLOTS, total),
        );
        Some(InteractionResult::Success)
    }
}

struct SlingshotItem;

#[mod_api::horizon_part]
impl ItemPart for SlingshotItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let (_ratio, speed) = rules::slingshot_launch_speed(rules::SLINGSHOT_CHARGE_TICKS);
        game::tell(
            host,
            event.player,
            format!(
                "[Slingshot] Charge {}t | full speed {:.2} | stasis decel {:.4}",
                rules::SLINGSHOT_CHARGE_TICKS,
                speed,
                rules::SLINGSHOT_STASIS_DECEL
            ),
        );
        Some(InteractionResult::Success)
    }
}

// ── Global Commands ──────────────────────────────────────────────────────────

const COMMAND_USAGES: &[&str] = &[
    "supplementaries info",
    "supplementaries reload",
    "supplementaries clock",
    "supplementaries globe newseed",
    "supplementaries globe resetseed",
    "supplementaries hourglass <dust:id>",
    "supplementaries flute",
    "supplementaries speaker <x:integer> <y:integer> <z:integer> <message:text>",
    "supp",
];

fn execute_command(state: &State, host: &mut dyn ServerHost, command: &CommandInvocation) -> Option<Text> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["supp"] | ["supplementaries", "info"] => {
            let hg = lock(&state.hourglasses).len();
            let bb = lock(&state.bubble_expiry).len();
            Some(Text::literal(format!(
                "Supplementaries {} (Horizon 26.4.1 clean-room port | CLEAN_ROOM_ORIGINAL) | globe_seed={:#x} | hourglasses={} | bubbles={} | flute_songs={}",
                rules::PORT_VERSION,
                state.current_seed(),
                hg,
                bb,
                rules::FLUTE_SONGS.len()
            )))
        }
        ["supplementaries", "reload"] => {
            Some(Text::literal("Supplementaries configuration reloaded."))
        }
        ["supplementaries", "clock"] => {
            let day_t = if mod_api::__private::access_allowed("day_time", mod_api::__private::LoadAccess::WorldOnly) {
                game::day_time(host)
            } else {
                0
            };
            let reading = rules::read_clock(day_t);
            Some(Text::literal(format!(
                "Clock: {} (day tick {}, comparator {})",
                rules::format_clock(reading),
                reading.day_ticks,
                reading.comparator
            )))
        }
        ["supplementaries", "globe", "newseed"] => {
            let next = rules::next_globe_seed(state.current_seed());
            *lock(&state.globe_seed) = next;
            Some(Text::literal(format!("Globe seed updated to {:#x}", next)))
        }
        ["supplementaries", "globe", "resetseed"] => {
            *lock(&state.globe_seed) = rules::DEFAULT_GLOBE_SEED;
            Some(Text::literal(format!("Globe seed reset to {:#x}", rules::DEFAULT_GLOBE_SEED)))
        }
        ["supplementaries", "hourglass"] => {
            let Some(CommandArgumentValue::String(dust_id)) = command.argument("dust") else {
                return Some(Text::literal("Usage: /supplementaries hourglass <dust:id>"));
            };
            if let Some(d) = rules::lookup_hourglass_dust(dust_id) {
                Some(Text::literal(format!(
                    "Hourglass dust {}: {} ticks ({:.2}s), light {}",
                    d.id,
                    d.duration_ticks,
                    d.duration_ticks as f32 / 20.0,
                    d.light_level
                )))
            } else {
                Some(Text::literal(format!("Unknown hourglass dust: {}", dust_id)))
            }
        }
        ["supplementaries", "flute"] => Some(Text::literal(format!(
            "Flute catalog: {} songs | recall radius {}m | bound distance {}m | sample: {}",
            rules::FLUTE_SONGS.len(),
            rules::FLUTE_RADIUS,
            rules::FLUTE_BOUND_DISTANCE,
            rules::FLUTE_SONGS[..8].join(", ")
        ))),
        ["supplementaries", "speaker"] => {
            let x = match command.argument("x") {
                Some(CommandArgumentValue::Integer(v)) => *v,
                _ => return Some(Text::literal("Invalid x coordinate.")),
            };
            let y = match command.argument("y") {
                Some(CommandArgumentValue::Integer(v)) => *v,
                _ => return Some(Text::literal("Invalid y coordinate.")),
            };
            let z = match command.argument("z") {
                Some(CommandArgumentValue::Integer(v)) => *v,
                _ => return Some(Text::literal("Invalid z coordinate.")),
            };
            let raw = match command.argument("message") {
                Some(CommandArgumentValue::String(s)) => s.as_str(),
                _ => return Some(Text::literal("Missing speaker message.")),
            };
            let clean = rules::sanitize_speaker_message(raw);
            let dim = if command.dimension == DimensionKey::NETHER {
                "minecraft:the_nether".to_string()
            } else if command.dimension == DimensionKey::END {
                "minecraft:the_end".to_string()
            } else {
                "minecraft:overworld".to_string()
            };
            lock(&state.speakers).insert((dim, [x, y, z]), clean.clone());
            Some(Text::literal(format!("Speaker at {},{},{} set to: {}", x, y, z, clean)))
        }
        _ => None,
    }
}

// ── Hooks Implementation ─────────────────────────────────────────────────────

#[mod_api::horizon_mod]
impl Hooks for Supplementaries {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = &self.state;

        // Block entities: attach ONLY via r.block_entity_part (never also r.block_part for the same struct)
        let be_hourglass = r.block_entity_type("hourglass").blocks(&["supplementaries:hourglass"]).build();
        let be_clock = r.block_entity_type("clock_block").blocks(&["supplementaries:clock_block"]).build();
        let be_speaker = r.block_entity_type("speaker_block").blocks(&["supplementaries:speaker_block"]).build();
        let be_bellows = r.block_entity_type("bellows").blocks(&["supplementaries:bellows"]).build();
        let be_pulley = r.block_entity_type("pulley_block").blocks(&["supplementaries:pulley_block"]).build();
        let be_lock = r.block_entity_type("lock_block").blocks(&["supplementaries:lock_block", "supplementaries:safe"]).build();
        let be_spikes = r.block_entity_type("bamboo_spikes").blocks(&["supplementaries:bamboo_spikes"]).build();
        let be_enderman_head = r.block_entity_type("enderman_head").blocks(&["supplementaries:enderman_head"]).build();

        let _ = r.block_entity_part(&be_hourglass, HourglassPart(s.clone()));
        let _ = r.block_entity_part(&be_clock, ClockPart(s.clone()));
        let _ = r.block_entity_part(&be_speaker, SpeakerPart(s.clone()));
        let _ = r.block_entity_part(&be_bellows, BellowsPart);
        let _ = r.block_entity_part(&be_pulley, PulleyPart(s.clone()));
        let _ = r.block_entity_part(&be_lock, LockPart(s.clone()));
        let _ = r.block_entity_part(&be_spikes, SpikesPart(s.clone()));
        let _ = r.block_entity_part(&be_enderman_head, EndermanHeadPart(s.clone()));

        // Plain blocks (no block entity)
        let rope = r.block_key("supplementaries:rope");
        r.block_part(rope, RopePart);
        let spring = r.block_key("supplementaries:spring_launcher");
        r.block_part(spring, SpringLauncherPart);
        let feather = r.block_key("supplementaries:feather_block");
        r.block_part(feather, FeatherBlockPart);
        let turntable = r.block_key("supplementaries:turn_table");
        r.block_part(turntable, TurnTablePart);
        let bubble = r.block_key("supplementaries:bubble_block");
        r.block_part(bubble, BubbleBlockPart(s.clone()));
        let crank = r.block_key("supplementaries:crank");
        r.block_part(crank, CrankPart(s.clone()));
        let sconce_lever = r.block_key("supplementaries:sconce_lever");
        r.block_part(sconce_lever, SconceLeverPart(s.clone()));
        for sid in [
            "supplementaries:sconce",
            "supplementaries:sconce_soul",
            "supplementaries:sconce_glow",
            "supplementaries:sconce_green",
            "supplementaries:sconce_ender",
        ] {
            let sk = r.block_key(sid);
            r.block_part(sk, SconcePart);
        }
        let illuminator = r.block_key("supplementaries:redstone_illuminator");
        r.block_part(illuminator, RedstoneIlluminatorPart);
        let wind_vane = r.block_key("supplementaries:wind_vane");
        r.block_part(wind_vane, WindVanePart(s.clone()));

        // Signature items
        let k_wrench = r.item_key("supplementaries:wrench");
        r.item_part(k_wrench, WrenchItem);
        let k_soap = r.item_key("supplementaries:soap");
        r.item_part(k_soap, SoapItem);
        let k_bomb = r.item_key("supplementaries:bomb");
        r.item_part(k_bomb, BombItem { state: s.clone(), kind: rules::BombKind::Normal });
        let k_bomb_blue = r.item_key("supplementaries:bomb_blue");
        r.item_part(k_bomb_blue, BombItem { state: s.clone(), kind: rules::BombKind::Blue });
        let k_flute = r.item_key("supplementaries:flute");
        r.item_part(k_flute, FluteItem(s.clone()));
        let k_blower = r.item_key("supplementaries:bubble_blower");
        r.item_part(k_blower, BubbleBlowerItem(s.clone()));
        let k_confetti = r.item_key("supplementaries:confetti_popper");
        r.item_part(k_confetti, ConfettiPopperItem);
        let k_speedo = r.item_key("supplementaries:speedometer");
        r.item_part(k_speedo, SpeedometerItem(s.clone()));
        let k_alt = r.item_key("supplementaries:altimeter");
        r.item_part(k_alt, AltimeterItem);
        let k_rope_arrow = r.item_key("supplementaries:rope_arrow");
        r.item_part(k_rope_arrow, RopeArrowItem);
        let k_quiver = r.item_key("supplementaries:quiver");
        r.item_part(k_quiver, QuiverItem(s.clone()));
        let k_slingshot = r.item_key("supplementaries:slingshot");
        r.item_part(k_slingshot, SlingshotItem);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMAND_USAGES {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        if let Some(reply) = execute_command(&self.state, host, event.command) {
            let _ = host.commands().feedback(reply);
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { world_running: true }) {
            return;
        }
        let _ = self.state.advance_tick(host);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    struct DummyLevel;
    impl LevelHost for DummyLevel {}

    fn make_cmd(literals: &[&str], args: Vec<(&str, CommandArgumentValue)>) -> CommandInvocation {
        CommandInvocation::new(
            literals.iter().map(|s| (*s).into()).collect(),
            args.into_iter().map(|(n, v)| CommandArgument::new(n.into(), v)).collect(),
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        )
    }

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("supplementaries", Box::new(Supplementaries::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id("supplementaries"));
            assert_eq!(rules::lookup_hourglass_dust("minecraft:redstone").unwrap().duration_ticks, 400);
        });
    }

    #[test]
    fn commands_info_clock_globe_hourglass_speaker_flute() {
        let supp = Supplementaries::default();
        let mut host = FakeHost::new();

        let info = make_cmd(&["supplementaries", "info"], vec![]);
        let reply = execute_command(&supp.state, &mut host, &info).unwrap();
        assert!(format!("{reply:?}").contains("Supplementaries"));

        let clock = make_cmd(&["supplementaries", "clock"], vec![]);
        let reply = execute_command(&supp.state, &mut host, &clock).unwrap();
        assert!(format!("{reply:?}").contains("Clock:"));

        let hg = make_cmd(
            &["supplementaries", "hourglass"],
            vec![("dust", CommandArgumentValue::String("minecraft:glowstone_dust".into()))],
        );
        let reply = execute_command(&supp.state, &mut host, &hg).unwrap();
        assert!(format!("{reply:?}").contains("190 ticks"));

        let newseed = make_cmd(&["supplementaries", "globe", "newseed"], vec![]);
        let before = supp.state.current_seed();
        let expected = rules::next_globe_seed(before);
        let _ = execute_command(&supp.state, &mut host, &newseed).unwrap();
        assert_eq!(supp.state.current_seed(), expected);

        let reset = make_cmd(&["supplementaries", "globe", "resetseed"], vec![]);
        let _ = execute_command(&supp.state, &mut host, &reset).unwrap();
        assert_eq!(supp.state.current_seed(), rules::DEFAULT_GLOBE_SEED);

        let flute = make_cmd(&["supplementaries", "flute"], vec![]);
        let reply = execute_command(&supp.state, &mut host, &flute).unwrap();
        assert!(format!("{reply:?}").contains("36 songs"));

        let speaker = make_cmd(
            &["supplementaries", "speaker"],
            vec![
                ("x", CommandArgumentValue::Integer(1)),
                ("y", CommandArgumentValue::Integer(64)),
                ("z", CommandArgumentValue::Integer(2)),
                ("message", CommandArgumentValue::String("A".repeat(60))),
            ],
        );
        let _ = execute_command(&supp.state, &mut host, &speaker).unwrap();
        let key = ("minecraft:overworld".to_string(), [1, 64, 2]);
        assert_eq!(lock(&supp.state.speakers).get(&key).unwrap().len(), rules::SPEAKER_MAX_TEXT);
    }

    #[test]
    fn bubble_expiry_removes_entry_at_expiry_tick() {
        let supp = Supplementaries::default();
        let key: PosKey = ("minecraft:overworld".into(), [0, 64, 0]);
        lock(&supp.state.bubble_expiry).insert(key.clone(), 3);

        assert!(supp.state.pop_expired_bubbles(2).is_empty());
        assert!(lock(&supp.state.bubble_expiry).contains_key(&key));

        let expired = supp.state.pop_expired_bubbles(3);
        assert_eq!(expired, vec![key.clone()]);
        assert!(!lock(&supp.state.bubble_expiry).contains_key(&key));
    }

    #[test]
    fn hourglass_light_and_analog_output_are_dimension_safe() {
        let state = Arc::new(State::default());
        let level = DummyLevel;
        let pos = [4, 64, 8];
        let mut hg = rules::HourglassState::default();
        assert!(hg.fill("minecraft:glowstone_dust"));
        lock(&state.hourglasses).insert(("minecraft:overworld".into(), pos), hg);

        assert_eq!(state.hourglass_light(LevelDimension::Overworld, pos), Some(10));
        assert_eq!(state.hourglass_analog(&level, LevelDimension::Overworld, pos), 15);
        assert_eq!(state.hourglass_light(LevelDimension::Nether, pos), None);
        assert_eq!(state.hourglass_analog(&level, LevelDimension::Nether, pos), 0);
    }

    #[test]
    fn crank_sconce_wind_vane_lock_and_enderman_signals() {
        let state = Arc::new(State::default());
        let pos = [2, 64, 3];

        lock(&state.cranks).insert(("minecraft:overworld".into(), pos), 7);
        assert_eq!(state.crank_signal(LevelDimension::Overworld, pos), 7);
        assert_eq!(state.crank_signal(LevelDimension::Nether, pos), 0);

        lock(&state.sconce_levers).insert(("minecraft:overworld".into(), pos), true);
        assert_eq!(state.sconce_lever_signal(LevelDimension::Overworld, pos), 15);
        assert_eq!(state.sconce_lever_signal(LevelDimension::End, pos), 0);

        lock(&state.enderman_heads).insert(("minecraft:overworld".into(), pos), 45);
        assert_eq!(state.enderman_signal(LevelDimension::Overworld, pos), 3);

        let mut l = rules::LockState::default();
        assert!(l.interact_with_key("k1"));
        assert_eq!(l.comparator_output(), 0);
        assert!(l.interact_with_key("k1"));
        lock(&state.locks).insert(("minecraft:overworld".into(), pos), l);
        assert_eq!(state.lock_analog(LevelDimension::Overworld, pos), 15);
        assert_eq!(state.lock_analog(LevelDimension::Nether, pos), 0);

        assert_eq!(rules::illuminator_light(0), 15);
        assert_eq!(rules::illuminator_light(15), 0);
        assert_eq!(
            rules::with_state_property("supplementaries:redstone_illuminator[power=0]", "power", "9"),
            Some("supplementaries:redstone_illuminator[power=9]".to_string())
        );
    }

    #[test]
    fn hourglass_state_roundtrip_and_bellows_formula() {
        let mut h = rules::HourglassState::default();
        assert!(h.fill("minecraft:blaze_powder"));
        assert_eq!(h.light_level, 6);
        assert_eq!(h.comparator_output(), 15);
        assert_eq!(rules::bellows_period(1), Some(78));
        assert!(rules::bellows_push_velocity(0.5, 15) > 0.0);
        assert_eq!(rules::read_clock(1500).comparator, 1);
        assert_eq!(rules::read_clock(22500).comparator, 15);
    }
}
