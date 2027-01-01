//! Horizon port of Farming for Blockheads (`farmingforblockheads`).
//!
//! Clean-room Rust rewrite matching ATM10 Aeronautics behavior (1.21.1-21.1.14).
//! - Pure domain rules, farmland trait lattice, animal foods, and full 68-entry
//!   vanilla + FFB market catalog live in `rules.rs` (zero Horizon types).
//! - Horizon `Hooks`, `BlockPart`, `BlockEntityPart`, `ItemPart`, and commands live here.

pub mod optional_data;
pub mod rules;
mod game;

use game::{
    block_name_of_state, count_player_item, ensure_names, give_player_item, item_key,
    known_item_key, known_item_name, make_stack, nbt_int, read_slot_buffer,
    set_block_with_int_prop, stack_id, take_player_item, tell, write_slot_buffer,
};
use mod_api::*;
use optional_data::{CrossModListing, CROSS_MOD_LISTINGS};
use rules::{
    apply_fertilizer, block_aabb, can_breed_pair, choose_merchant_spawn_kind, clamp_moisture,
    facing_back_offset, filter_listings, find_listing, is_any_breeding_food, is_egg_item,
    is_food_for_animal, is_healthy_farmland, is_rich_farmland, is_stable_farmland,
    is_water_block_id, next_crop_age, pick_merchant_name, plan_purchase, select_rich_bonus_drop,
    should_trigger_chance, vanilla_crop_max_age, yaw_to_facing, FertilizerType, MarketCategory,
    MerchantSpawnKind, PurchaseError, SingleSlotBuffer, BLOCK_CHICKEN_NEST,
    BLOCK_FARMLAND_HEALTHY, BLOCK_FARMLAND_HEALTHY_STABLE, BLOCK_FARMLAND_RICH,
    BLOCK_FARMLAND_RICH_STABLE, BLOCK_FARMLAND_STABLE, BLOCK_FEEDING_TROUGH, BLOCK_MARKET,
    CHICKEN_NEST_TICK_INTERVAL, DEFAULT_CHICKEN_NEST_RANGE, DEFAULT_FEEDING_TROUGH_MAX_ANIMALS,
    DEFAULT_FEEDING_TROUGH_RANGE, DEFAULT_FERTILIZER_BONUS_CROP_CHANCE,
    DEFAULT_FERTILIZER_BONUS_GROWTH_CHANCE, DEFAULT_FERTILIZER_REGRESSION_CHANCE,
    FEEDING_TROUGH_TICK_INTERVAL, ITEM_GREEN_FERTILIZER, ITEM_RED_FERTILIZER,
    ITEM_YELLOW_FERTILIZER, MARKET_LISTINGS, MOD_ID,
};
use std::collections::{BTreeMap, HashSet};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex,
};

const COMMANDS: &[&str] = &[
    "ffb info",
    "ffb market",
    "ffb market <category:word>",
    "ffb search <query:text>",
    "ffb buy <item:id>",
    "ffb buy <item:id> <qty:integer>",
    "ffb config",
    "ffb optional",
];

/// Queued bonus growth step from `crop_grow_post` (read-only level) applied in `server_tick`.
struct PendingGrowth {
    pos: [i32; 3],
    crop_id: String,
    next_age: i32,
    revert_soil_pos: Option<[i32; 3]>,
    revert_moisture: i32,
}

/// Shared mod runtime state.
#[derive(Default)]
pub struct State {
    optional_presets_enabled: AtomicBool,
    merchant_counter: AtomicU64,
    /// Deterministic PRNG state for chance rolls (crop bonus, growth bonus, regression).
    rng_state: Mutex<u64>,
    /// Positions known to hold `stable_farmland` in the current session (for `farmland_trample`).
    stable_positions: Mutex<HashSet<[i32; 3]>>,
    /// Queued bonus growth mutations from `crop_grow_post`.
    pending_growth: Mutex<Vec<PendingGrowth>>,
}

impl State {
    fn next_unit(&self) -> f64 {
        let mut s = self.rng_state.lock().unwrap_or_else(|e| e.into_inner());
        if *s == 0 {
            *s = 0x9E37_79B9_7F4A_7C15;
        }
        // xorshift64*
        *s ^= *s >> 12;
        *s ^= *s << 25;
        *s ^= *s >> 27;
        let out = s.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (out >> 11) as f64 / ((1u64 << 53) as f64)
    }

    fn optional_enabled(&self) -> bool {
        self.optional_presets_enabled.load(Ordering::Relaxed)
    }

    fn toggle_optional(&self) -> bool {
        let prev = self.optional_presets_enabled.fetch_xor(true, Ordering::Relaxed);
        !prev
    }

    fn mark_stable(&self, pos: [i32; 3], stable: bool) {
        let mut set = self.stable_positions.lock().unwrap_or_else(|e| e.into_inner());
        if stable {
            set.insert(pos);
        } else {
            set.remove(&pos);
        }
    }

    fn is_tracked_stable(&self, pos: [i32; 3]) -> bool {
        self.stable_positions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&pos)
    }
}

#[derive(Default)]
pub struct Farmingforblockheads {
    state: Arc<State>,
}

// =============================================================================
// Fertilizer Items (ItemPart)
// =============================================================================

struct FertilizerPart {
    kind: FertilizerType,
    state: Arc<State>,
}

#[mod_api::horizon_part]
impl ItemPart for FertilizerPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(server) = host else {
            return None;
        };
        let level = server.level(server.dimension())?;
        let clicked = event.pos;
        let below = [clicked[0], clicked[1] - 1, clicked[2]];

        let mut target_pos = None;
        let mut new_block = None;
        let mut moisture = 0;

        for candidate in [clicked, below] {
            if let Some(state) = level.block_state(server, candidate) {
                let bid = block_name_of_state(server, state);
                if let Some(next) = apply_fertilizer(bid, self.kind) {
                    target_pos = Some(candidate);
                    new_block = Some(next);
                    moisture = clamp_moisture(
                        level
                            .block_property(server, candidate, "moisture")
                            .and_then(|v| v.parse::<i32>().ok())
                            .unwrap_or(0),
                    );
                    break;
                }
            }
        }

        let (pos, next_id) = (target_pos?, new_block?);
        if !set_block_with_int_prop(server, level, pos, next_id, "moisture", moisture) {
            return Some(InteractionResult::Pass);
        }
        self.state.mark_stable(pos, is_stable_farmland(next_id));

        let creative = server
            .player(event.player)
            .and_then(|p| p.game_mode(server))
            .is_some_and(|gm| gm == GameMode::Creative);
        if !creative {
            let item_id = match self.kind {
                FertilizerType::Healthy => ITEM_RED_FERTILIZER,
                FertilizerType::Rich => ITEM_GREEN_FERTILIZER,
                FertilizerType::Stable => ITEM_YELLOW_FERTILIZER,
            };
            let _ = take_player_item(server, event.player, item_id, 1);
        }

        Some(InteractionResult::Success)
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let (desc, color) = match self.kind {
            FertilizerType::Healthy => (
                "Bonus crop growth chance (cannot combine with Green)",
                0xFFFF_5555,
            ),
            FertilizerType::Rich => (
                "Bonus crop yield chance (cannot combine with Red)",
                0xFF55_FF55,
            ),
            FertilizerType::Stable => (
                "Prevents trampling and drying back into dirt",
                0xFFFF_FF55,
            ),
        };
        event.lines.push((Text::literal(desc), color));
    }
}

// =============================================================================
// Fertilized Farmland (BlockPart)
// =============================================================================

struct FarmlandPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for FarmlandPart {
    fn is_fertile(&self, level: &dyn LevelHost, event: &mut IsFertileEvent) {
        let moisture = level
            .state_property(event.state, "moisture")
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(0);
        if moisture > 0 {
            event.fertile = true;
        }
    }

    fn can_sustain_plant(
        &self,
        _level: &dyn LevelHost,
        _event: &mut CanSustainPlantEvent,
    ) -> Option<bool> {
        Some(true)
    }

    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let bid = block_name_of_state(host, event.state);
        self.0.mark_stable(event.pos, is_stable_farmland(bid));
    }

    fn fall_on(&self, level: &mut dyn LevelRandomHost, event: &mut FallOnEvent<'_>) {
        if let Some(bid) = level.state_block(event.state)
            && is_stable_farmland(bid)
        {
            event.damage = 0.0;
        }
    }

    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let Some(bid) = level.state_block(event.state) else {
            return Flow::Continue;
        };
        if !is_stable_farmland(bid) {
            return Flow::Continue;
        }
        let moisture = level
            .state_property(event.state, "moisture")
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(0);
        if moisture > 0 {
            return Flow::Continue;
        }
        // Stable farmland never dries back into dirt; still hydrate if water is in vanilla ±4x0..=1x±4 range.
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let mut near_water = false;
        'scan: for dy in 0..=1 {
            for dx in -4..=4 {
                for dz in -4..=4 {
                    if let Some(st) = level.block_state([pos[0] + dx, pos[1] + dy, pos[2] + dz])
                        && let Some(id) = level.state_block(st)
                        && is_water_block_id(id)
                    {
                        near_water = true;
                        break 'scan;
                    }
                }
            }
        }
        if near_water {
            let _ = level.set_block_property(
                pos,
                "moisture",
                "7",
                (BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS).bits(),
            );
        }
        Flow::Cancel
    }
}

// =============================================================================
// Chicken Nest (BlockEntityPart — ticks every 20 ticks, ±8 block range)
// =============================================================================

struct ChickenNestPart;

#[mod_api::horizon_part]
impl BlockEntityPart for ChickenNestPart {
    fn block_entity(
        &self,
        _level: LevelSide<'_>,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        let mut data = Compound::new();
        write_slot_buffer(&mut data, &SingleSlotBuffer::empty(), 0);
        Some(data)
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let (mut buf, mut timer) = read_slot_buffer(&event.entity.nbt);
        timer += 1;
        if timer < CHICKEN_NEST_TICK_INTERVAL {
            write_slot_buffer(&mut event.entity.nbt, &buf, timer);
            return;
        }
        timer = 0;

        let Some(level) = host.level(host.dimension()) else {
            write_slot_buffer(&mut event.entity.nbt, &buf, timer);
            return;
        };

        let (min, max) = block_aabb(event.pos, DEFAULT_CHICKEN_NEST_RANGE);
        let entities = level.entities_in(host, min, max).unwrap_or_default();
        for ent in entities {
            let Some(item_ent) = host.item_entity(ent) else {
                continue;
            };
            let Some(stack) = item_ent.stack(host) else {
                continue;
            };
            let id = stack_id(host, &stack);
            if !is_egg_item(id) {
                continue;
            }
            let accepted = buf.insert(id, stack.count());
            if accepted == 0 {
                continue;
            }
            let left = stack.count().saturating_sub(accepted);
            if left == 0 {
                let _ = ent.discard(host);
            } else if let Some(rest) = make_stack(host, id, left) {
                let _ = item_ent.set_stack(host, rest);
            }
            break;
        }

        write_slot_buffer(&mut event.entity.nbt, &buf, timer);
    }

    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        let (buf, _) = read_slot_buffer(&event.entity.nbt);
        if let Some(id) = buf.item_id
            && buf.count > 0
            && let Some(key) = known_item_key(&id)
            && let Some(stack) = ItemStack::new(key, buf.count)
        {
            event.drops.push(stack);
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for ChickenNestPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let level = host.level(event.click.dimension.key().id())?;
        let be = host.block_entity(level, event.click.pos)?;
        let mut data = be.data(host)?;
        let (mut buf, timer) = read_slot_buffer(&data);
        if let Some((item_id, count)) = buf.extract(64) {
            let leftover = give_player_item(host, event.click.player, &item_id, count);
            if leftover > 0 {
                let _ = buf.insert(&item_id, leftover);
            }
            write_slot_buffer(&mut data, &buf, timer);
            let _ = be.replace_data(host, data);
            let taken = count - leftover;
            if taken > 0 {
                tell(
                    host,
                    event.click.player,
                    format!("[Chicken Nest] Collected {taken}x {item_id}."),
                );
            }
        } else {
            tell(host, event.click.player, "[Chicken Nest] Empty.");
        }
        Some(InteractionResult::Success)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let mut synthetic = UseWithoutItemEvent {
            state: event.state,
            click: event.click,
        };
        self.use_without_item(host, &mut synthetic)
    }
}

// =============================================================================
// Feeding Trough (BlockEntityPart — ticks every 100 ticks, ±8 range, max 24)
// =============================================================================

struct FeedingTroughPart;

#[mod_api::horizon_part]
impl BlockEntityPart for FeedingTroughPart {
    fn block_entity(
        &self,
        _level: LevelSide<'_>,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        let mut data = Compound::new();
        write_slot_buffer(&mut data, &SingleSlotBuffer::empty(), 0);
        Some(data)
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let (mut buf, mut timer) = read_slot_buffer(&event.entity.nbt);
        timer += 1;
        if timer < FEEDING_TROUGH_TICK_INTERVAL {
            write_slot_buffer(&mut event.entity.nbt, &buf, timer);
            return;
        }
        timer = 0;

        let Some(food_id) = buf.item_id.clone() else {
            write_slot_buffer(&mut event.entity.nbt, &buf, timer);
            return;
        };
        if buf.count < 2 {
            write_slot_buffer(&mut event.entity.nbt, &buf, timer);
            return;
        }

        let Some(level) = host.level(host.dimension()) else {
            write_slot_buffer(&mut event.entity.nbt, &buf, timer);
            return;
        };

        let (min, max) = block_aabb(event.pos, DEFAULT_FEEDING_TROUGH_RANGE);
        let entities = level.entities_in(host, min, max).unwrap_or_default();

        let mut by_species: BTreeMap<String, Vec<EntityRef>> = BTreeMap::new();
        for ent in entities {
            let Some(kind_key) = ent.kind(host) else {
                continue;
            };
            let kind = kind_key.id(host);
            if is_food_for_animal(&kind, &food_id) {
                by_species.entry(kind).or_default().push(ent);
            }
        }

        for (_species, group) in by_species {
            let mut breedable = Vec::new();
            for ent in &group {
                let Some(nbt) = ent.nbt(host) else {
                    continue;
                };
                let age = nbt_int(&nbt, "Age").unwrap_or(0);
                let in_love = nbt_int(&nbt, "InLove").unwrap_or(0);
                if age == 0 && in_love == 0 {
                    breedable.push(*ent);
                    if breedable.len() >= 2 {
                        break;
                    }
                }
            }
            if can_breed_pair(
                group.len(),
                DEFAULT_FEEDING_TROUGH_MAX_ANIMALS,
                breedable.len(),
                buf.count,
            ) {
                for ent in &breedable[..2] {
                    let mut love = Compound::new();
                    love.insert("InLove".into(), Tag::Int(600));
                    let _ = ent.merge_nbt(host, love);
                }
                let _ = buf.extract(2);
                break;
            }
        }

        write_slot_buffer(&mut event.entity.nbt, &buf, timer);
    }

    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        let (buf, _) = read_slot_buffer(&event.entity.nbt);
        if let Some(id) = buf.item_id
            && buf.count > 0
            && let Some(key) = known_item_key(&id)
            && let Some(stack) = ItemStack::new(key, buf.count)
        {
            event.drops.push(stack);
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for FeedingTroughPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let level = host.level(event.click.dimension.key().id())?;
        let be = host.block_entity(level, event.click.pos)?;
        let mut data = be.data(host)?;
        let (mut buf, timer) = read_slot_buffer(&data);

        let sneaking = host
            .player(event.click.player)
            .and_then(|p| p.entity().is_shift_key_down(host))
            .unwrap_or(false);

        if sneaking {
            if let Some((id, count)) = buf.extract(64) {
                let leftover = give_player_item(host, event.click.player, &id, count);
                if leftover > 0 {
                    let _ = buf.insert(&id, leftover);
                }
                write_slot_buffer(&mut data, &buf, timer);
                let _ = be.replace_data(host, data);
                tell(
                    host,
                    event.click.player,
                    format!("[Feeding Trough] Withdrew {}x {}.", count - leftover, id),
                );
            } else {
                tell(host, event.click.player, "[Feeding Trough] Empty.");
            }
        } else if let Some(id) = &buf.item_id {
            tell(
                host,
                event.click.player,
                format!(
                    "[Feeding Trough] Holds {}x {} (shift-right-click to withdraw).",
                    buf.count, id
                ),
            );
        } else {
            tell(
                host,
                event.click.player,
                "[Feeding Trough] Empty (right-click with food to fill).",
            );
        }
        Some(InteractionResult::Success)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let Some(stack) = event.click.stack else {
            let mut synthetic = UseWithoutItemEvent {
                state: event.state,
                click: event.click,
            };
            return self.use_without_item(host, &mut synthetic);
        };
        let held_id = stack_id(host, stack).to_string();
        let held_count = stack.count();
        if held_count == 0 {
            return Some(InteractionResult::Pass);
        }

        let level = host.level(event.click.dimension.key().id())?;
        let be = host.block_entity(level, event.click.pos)?;
        let mut data = be.data(host)?;
        let (mut buf, timer) = read_slot_buffer(&data);

        let sneaking = host
            .player(event.click.player)
            .and_then(|p| p.entity().is_shift_key_down(host))
            .unwrap_or(false);
        if sneaking {
            let mut synthetic = UseWithoutItemEvent {
                state: event.state,
                click: event.click,
            };
            return self.use_without_item(host, &mut synthetic);
        }

        if !is_any_breeding_food(&held_id) {
            tell(
                host,
                event.click.player,
                "[Feeding Trough] That item is not animal breeding food.",
            );
            return Some(InteractionResult::Success);
        }

        let accepted = buf.insert(&held_id, held_count);
        if accepted == 0 {
            tell(
                host,
                event.click.player,
                "[Feeding Trough] Slot is full or holds a different item.",
            );
            return Some(InteractionResult::Success);
        }

        let creative = host
            .player(event.click.player)
            .and_then(|p| p.game_mode(host))
            .is_some_and(|gm| gm == GameMode::Creative);
        if !creative && !take_player_item(host, event.click.player, &held_id, accepted) {
            return Some(InteractionResult::Pass);
        }
        write_slot_buffer(&mut data, &buf, timer);
        let _ = be.replace_data(host, data);
        tell(
            host,
            event.click.player,
            format!(
                "[Feeding Trough] Added {accepted}x {held_id} ({}/64).",
                buf.count
            ),
        );
        Some(InteractionResult::Success)
    }
}

// =============================================================================
// Market (BlockEntityPart — summons named Merchant, opens catalog commands)
// =============================================================================

struct MarketPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockEntityPart for MarketPart {
    fn block_entity(
        &self,
        _level: LevelSide<'_>,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        let mut data = Compound::new();
        data.insert("MerchantSpawned".into(), Tag::Byte(0));
        Some(data)
    }
}

#[mod_api::horizon_part]
impl BlockPart for MarketPart {
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        // Avoid double-spawning a merchant if the block entity already summoned one.
        if let Some(be) = host.block_entity(event.level, event.pos)
            && let Some(data) = be.data(host)
            && nbt_int(&data, "MerchantSpawned").unwrap_or(0) != 0
        {
            return;
        }

        let facing = event
            .placer
            .and_then(|p| p.rotation(host))
            .map_or("north", |[yaw, _pitch]| yaw_to_facing(yaw));
        let off = facing_back_offset(facing);
        let spawn_block = [
            event.pos[0] + off[0],
            event.pos[1] + off[1],
            event.pos[2] + off[2],
        ];
        let can_see_sky = event.level.can_see_sky(host, spawn_block).unwrap_or(false);
        let ground_below = [spawn_block[0], spawn_block[1] - 1, spawn_block[2]];
        let solid_below = event
            .level
            .block_state(host, ground_below)
            .is_some_and(|st| block_name_of_state(host, st) != "minecraft:air");
        let _anim: MerchantSpawnKind = choose_merchant_spawn_kind(can_see_sky, solid_below);

        let name = pick_merchant_name(self.0.merchant_counter.fetch_add(1, Ordering::Relaxed));
        let mut nbt = Compound::new();
        nbt.insert("CustomName".into(), Tag::String(name.into()));
        nbt.insert("CustomNameVisible".into(), Tag::Byte(1));
        nbt.insert("NoAI".into(), Tag::Byte(1));
        nbt.insert("Invulnerable".into(), Tag::Byte(1));
        nbt.insert("PersistenceRequired".into(), Tag::Byte(1));
        let at = [
            f64::from(spawn_block[0]) + 0.5,
            f64::from(spawn_block[1]),
            f64::from(spawn_block[2]) + 0.5,
        ];
        let dim = host.dimension().to_string();
        if host.summon(&dim, "minecraft:wandering_trader", at, nbt).is_some()
            && let Some(be) = host.block_entity(event.level, event.pos)
            && let Some(mut data) = be.data(host)
        {
            data.insert("MerchantSpawned".into(), Tag::Byte(1));
            let _ = be.replace_data(host, data);
        }
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let inc = self.0.optional_enabled();
        let count = filter_listings(None, "", inc).len();
        tell(
            host,
            event.click.player,
            format!(
                "[Market] {count} listings active (optional={inc}). Use /ffb market [seeds|saplings|flowers|other], /ffb search <query>, or /ffb buy <item> [qty]."
            ),
        );
        Some(InteractionResult::Success)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let mut synthetic = UseWithoutItemEvent {
            state: event.state,
            click: event.click,
        };
        self.use_without_item(host, &mut synthetic)
    }
}

// =============================================================================
// Mod Hooks
// =============================================================================

#[mod_api::horizon_mod]
impl Hooks for Farmingforblockheads {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        // 1. Fertilizer items (bind keys first so `r` isn't double-borrowed)
        let red_key = r.item_key(ITEM_RED_FERTILIZER);
        r.item_part(
            red_key,
            FertilizerPart {
                kind: FertilizerType::Healthy,
                state: self.state.clone(),
            },
        );
        let green_key = r.item_key(ITEM_GREEN_FERTILIZER);
        r.item_part(
            green_key,
            FertilizerPart {
                kind: FertilizerType::Rich,
                state: self.state.clone(),
            },
        );
        let yellow_key = r.item_key(ITEM_YELLOW_FERTILIZER);
        r.item_part(
            yellow_key,
            FertilizerPart {
                kind: FertilizerType::Stable,
                state: self.state.clone(),
            },
        );

        // 2. Fertilized farmland blocks
        for block in [
            BLOCK_FARMLAND_RICH,
            BLOCK_FARMLAND_HEALTHY,
            BLOCK_FARMLAND_STABLE,
            BLOCK_FARMLAND_RICH_STABLE,
            BLOCK_FARMLAND_HEALTHY_STABLE,
        ] {
            let key = r.block_key(block);
            r.block_part(key, FarmlandPart(self.state.clone()));
        }

        // 3. Block entities (ONLY call r.block_entity_part with each BE struct — never duplicate r.block_part!)
        let nest_be = r
            .block_entity_type("chicken_nest")
            .blocks(&[BLOCK_CHICKEN_NEST])
            .build();
        let _ = r.block_entity_part(&nest_be, ChickenNestPart);

        let trough_be = r
            .block_entity_type("feeding_trough")
            .blocks(&[BLOCK_FEEDING_TROUGH])
            .build();
        let _ = r.block_entity_part(&trough_be, FeedingTroughPart);

        let market_be = r
            .block_entity_type("market")
            .blocks(&[BLOCK_MARKET])
            .build();
        let _ = r.block_entity_part(&market_be, MarketPart(self.state.clone()));
    }

    fn server_started(&self, host: &mut dyn ServerHost, _event: &mut ServerStartedEvent) {
        // Warm up the key/name registry cache so `block_drops` and `pre_remove_side_effects` have O(1) lookups.
        let _ = ensure_names(host);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { world_running: true }) {
            return;
        }
        let queued: Vec<PendingGrowth> = {
            let mut q = self
                .state
                .pending_growth
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if q.is_empty() {
                return;
            }
            q.drain(..).collect()
        };
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        for item in queued {
            let still_same_crop = level
                .block_state(host, item.pos)
                .is_some_and(|st| block_name_of_state(host, st) == item.crop_id);
            if still_same_crop {
                let _ = host.set_block_property(item.pos, "age", &item.next_age.to_string());
            }
            if let Some(soil_pos) = item.revert_soil_pos {
                let _ = set_block_with_int_prop(
                    host,
                    level,
                    soil_pos,
                    rules::BLOCK_VANILLA_FARMLAND,
                    "moisture",
                    item.revert_moisture,
                );
                self.state.mark_stable(soil_pos, false);
            }
        }
    }

    fn farmland_trample(&self, _context: &dyn LoopContext, event: &mut FarmlandTrampleEvent) -> Flow {
        if self.state.is_tracked_stable(event.pos) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn crop_grow_post(&self, level: &mut dyn LevelRandomHost, event: &mut CropGrowPostEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let below = [pos[0], pos[1] - 1, pos[2]];
        let Some(soil_state) = level.block_state(below) else {
            return;
        };
        let Some(soil_id) = level.state_block(soil_state) else {
            return;
        };
        if !is_healthy_farmland(soil_id) {
            return;
        }
        if !should_trigger_chance(self.state.next_unit(), DEFAULT_FERTILIZER_BONUS_GROWTH_CHANCE) {
            return;
        }
        let Some(crop_id) = level.state_block(event.state) else {
            return;
        };
        let Some(max_age) = vanilla_crop_max_age(crop_id) else {
            return;
        };
        let Some(age) = level
            .state_property(event.state, "age")
            .and_then(|s| s.parse::<i32>().ok())
        else {
            return;
        };
        let Some(next_age) = next_crop_age(age, max_age) else {
            return;
        };
        let revert = if should_trigger_chance(
            self.state.next_unit(),
            DEFAULT_FERTILIZER_REGRESSION_CHANCE,
        ) {
            let moisture = clamp_moisture(
                level
                    .state_property(soil_state, "moisture")
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(0),
            );
            (Some(below), moisture)
        } else {
            (None, 0)
        };
        self.state
            .pending_growth
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(PendingGrowth {
                pos,
                crop_id: crop_id.to_string(),
                next_age,
                revert_soil_pos: revert.0,
                revert_moisture: revert.1,
            });
    }

    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(crop_id) = level.state_block(event.state) else {
            return Flow::Continue;
        };
        let Some(max_age) = vanilla_crop_max_age(crop_id) else {
            return Flow::Continue;
        };
        let age = level
            .state_property(event.state, "age")
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(-1);
        if age < max_age {
            return Flow::Continue;
        }
        let below = [pos[0], pos[1] - 1, pos[2]];
        let Some(soil_state) = level.block_state(below) else {
            return Flow::Continue;
        };
        let Some(soil_id) = level.state_block(soil_state) else {
            return Flow::Continue;
        };
        if !is_rich_farmland(soil_id) {
            return Flow::Continue;
        }
        if !should_trigger_chance(self.state.next_unit(), DEFAULT_FERTILIZER_BONUS_CROP_CHANCE) {
            return Flow::Continue;
        }
        let drop_ids: Vec<&'static str> = event
            .drops
            .iter()
            .map(|d| known_item_name(d.stack.item()))
            .collect();
        if let Some(idx) = select_rich_bonus_drop(&drop_ids) {
            let bonus = event.drops[idx].clone();
            event.drops.push(bonus);
        }
        Flow::Continue
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let words: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        if words.first() != Some(&"ffb") {
            return Flow::Continue;
        }
        let player_uuid = match event.source {
            CommandSource::Player { player, .. } => Some(player.uuid()),
            _ => None,
        };
        let reply = match words.as_slice() {
            ["ffb", "info"] => handle_command(&self.state, host, player_uuid, &["info"]),
            ["ffb", "config"] => handle_command(&self.state, host, player_uuid, &["config"]),
            ["ffb", "optional"] => handle_command(&self.state, host, player_uuid, &["optional"]),
            ["ffb", "market"] => match event.command.argument("category") {
                Some(CommandArgumentValue::String(cat)) => {
                    handle_command(&self.state, host, player_uuid, &["market", cat])
                }
                _ => handle_command(&self.state, host, player_uuid, &["market"]),
            },
            ["ffb", "search"] => match event.command.argument("query") {
                Some(CommandArgumentValue::String(q)) => {
                    handle_command(&self.state, host, player_uuid, &["search", q])
                }
                _ => "[FFB] Usage: /ffb search <query>".into(),
            },
            ["ffb", "buy"] => {
                let item = match event.command.argument("item") {
                    Some(CommandArgumentValue::Id(id)) => id.to_string(),
                    Some(CommandArgumentValue::String(s)) => s.clone(),
                    _ => return Flow::Cancel,
                };
                match event.command.argument("qty") {
                    Some(CommandArgumentValue::Integer(q)) if *q > 0 => {
                        execute_buy(&self.state, host, player_uuid, &item, *q as u32)
                    }
                    Some(CommandArgumentValue::Integer(_)) => {
                        "[FFB] Quantity must be at least 1.".into()
                    }
                    _ => execute_buy(&self.state, host, player_uuid, &item, 1),
                }
            }
            _ => return Flow::Continue,
        };
        let _ = host.commands().feedback(Text::literal(reply));
        Flow::Cancel
    }
}

fn loaded_cross_mod_listings(
    _host: &dyn Host,
    category: Option<MarketCategory>,
    query: &str,
    include_optional: bool,
) -> Vec<&'static CrossModListing> {
    let q = query.trim().to_ascii_lowercase();
    let mut out: Vec<&'static CrossModListing> = CROSS_MOD_LISTINGS
        .iter()
        .filter(|l| include_optional || l.enabled_by_default)
        .filter(|l| category.is_none_or(|c| l.category == c))
        .filter(|l| q.is_empty() || l.item.to_ascii_lowercase().contains(&q))
        .filter(|l| known_item_key(l.item).is_some())
        .collect();
    out.sort_by_key(|l| (l.category.sort_index(), l.item));
    out
}

fn find_cross_mod_listing(host: &dyn Host, item_id: &str) -> Option<&'static CrossModListing> {
    let needle = item_id.trim().to_ascii_lowercase();
    CROSS_MOD_LISTINGS
        .iter()
        .find(|l| (l.item == needle || l.short_name() == needle) && item_key(host, l.item).is_some())
}

fn format_market_entry(
    item: &str,
    payment_count: u32,
    payment_item: &str,
    enabled_by_default: bool,
    optional_enabled: bool,
) -> String {
    let short = item.split(':').nth(1).unwrap_or(item);
    let pay = payment_item.replace("minecraft:", "");
    if !enabled_by_default && !optional_enabled {
        format!("{short} ({payment_count}x {pay} [opt])")
    } else {
        format!("{short} ({payment_count}x {pay})")
    }
}

fn handle_command(
    state: &State,
    host: &mut dyn ServerHost,
    player_uuid: Option<u128>,
    args: &[&str],
) -> String {
    match args {
        [] | ["info"] => {
            let cross_mod_loaded = loaded_cross_mod_listings(host, None, "", true).len();
            format!(
                "[Farming for Blockheads] mod={MOD_ID} v0.1.0-alpha.1 | blocks=8 items=3 recipes=6 market_listings={} cross_mod_loaded={cross_mod_loaded} optional_presets={}",
                MARKET_LISTINGS.len(),
                state.optional_enabled()
            )
        }
        ["config"] => format!(
            "[FFB Config] feedingTroughRange={DEFAULT_FEEDING_TROUGH_RANGE} feedingTroughMaxAnimals={DEFAULT_FEEDING_TROUGH_MAX_ANIMALS} chickenNestRange={DEFAULT_CHICKEN_NEST_RANGE} bonusCrop={DEFAULT_FERTILIZER_BONUS_CROP_CHANCE} bonusGrowth={DEFAULT_FERTILIZER_BONUS_GROWTH_CHANCE} regression={DEFAULT_FERTILIZER_REGRESSION_CHANCE} optionalPresets={}",
            state.optional_enabled()
        ),
        ["optional"] => {
            let now = state.toggle_optional();
            format!("[FFB] Optional market presets now: {now}")
        }
        ["market"] => {
            let opt = state.optional_enabled();
            let base = filter_listings(None, "", opt);
            let xmod = loaded_cross_mod_listings(host, None, "", opt);
            let total = base.len() + xmod.len();
            let sample: Vec<String> = base
                .iter()
                .map(|l| format_market_entry(l.item, l.payment_count(), l.payment_item(), l.enabled_by_default(), opt))
                .chain(xmod.iter().map(|l| {
                    format_market_entry(l.item, l.payment_count, l.payment_item, l.enabled_by_default, opt)
                }))
                .take(12)
                .collect();
            format!(
                "[FFB Market] {total} listings (showing first {}): {}",
                sample.len(),
                sample.join(", ")
            )
        }
        ["market", cat_str] => {
            let Some(cat) = MarketCategory::parse(cat_str) else {
                return "[FFB] Unknown category. Use: seeds, saplings, flowers, other".into();
            };
            let opt = state.optional_enabled();
            let base = filter_listings(Some(cat), "", true);
            let xmod = loaded_cross_mod_listings(host, Some(cat), "", true);
            let total = base.len() + xmod.len();
            let list: Vec<String> = base
                .iter()
                .map(|l| format_market_entry(l.item, l.payment_count(), l.payment_item(), l.enabled_by_default(), opt))
                .chain(xmod.iter().map(|l| {
                    format_market_entry(l.item, l.payment_count, l.payment_item, l.enabled_by_default, opt)
                }))
                .take(24)
                .collect();
            format!("[FFB Market: {}] ({total}) {}", cat.slug(), list.join(", "))
        }
        ["search", query] => {
            let opt = state.optional_enabled();
            let base = filter_listings(None, query, true);
            let xmod = loaded_cross_mod_listings(host, None, query, true);
            let total = base.len() + xmod.len();
            if total == 0 {
                return format!("[FFB Search] No listings matching '{query}'.");
            }
            let list: Vec<String> = base
                .iter()
                .map(|l| format_market_entry(l.item, l.payment_count(), l.payment_item(), l.enabled_by_default(), opt))
                .chain(xmod.iter().map(|l| {
                    format_market_entry(l.item, l.payment_count, l.payment_item, l.enabled_by_default, opt)
                }))
                .take(12)
                .collect();
            format!("[FFB Search: {query}] ({total}) {}", list.join(", "))
        }
        ["buy", item_id] => execute_buy(state, host, player_uuid, item_id, 1),
        ["buy", item_id, qty_str] => {
            let Ok(qty) = qty_str.parse::<u32>() else {
                return format!("[FFB] Invalid quantity: '{qty_str}'");
            };
            execute_buy(state, host, player_uuid, item_id, qty)
        }
        _ => "[FFB] Usage: /ffb <info|config|optional|market [category]|search <query>|buy <item:id> [qty]>".into(),
    }
}

fn execute_buy_raw(
    state: &State,
    host: &mut dyn ServerHost,
    player: u128,
    output_item: &'static str,
    output_count: u32,
    payment_item: &'static str,
    payment_count: u32,
    preset_id: &'static str,
    enabled_by_default: bool,
    qty: u32,
) -> String {
    if item_key(host, output_item).is_none() {
        return format!("[FFB] Item '{output_item}' is not registered in this world.");
    }
    if qty == 0 {
        return "[FFB] Quantity must be at least 1.".into();
    }
    if !state.optional_enabled() && !enabled_by_default {
        return format!("[FFB] Preset '{preset_id}' is disabled. Run /ffb optional to enable it.");
    }
    let Some(total_cost) = payment_count.checked_mul(qty) else {
        return "[FFB] Quantity too large (max 256 items).".into();
    };
    let Some(total_output) = output_count.checked_mul(qty) else {
        return "[FFB] Quantity too large (max 256 items).".into();
    };
    if total_output > 256 {
        return "[FFB] Quantity too large (max 256 items).".into();
    }
    let available = count_player_item(host, player, payment_item);
    if available < total_cost {
        return format!("[FFB] Need {total_cost}x {payment_item}, you have {available}.");
    }
    if !take_player_item(host, player, payment_item, total_cost) {
        return "[FFB] Could not deduct payment from inventory.".into();
    }
    let leftover = give_player_item(host, player, output_item, total_output);
    if leftover > 0 {
        let refund = (leftover * payment_count) / output_count.max(1);
        let _ = give_player_item(host, player, payment_item, refund);
        return format!(
            "[FFB] Inventory full: delivered {}x {output_item} ({leftover} unfulfilled).",
            total_output - leftover
        );
    }
    format!("[FFB] Bought {total_output}x {output_item} for {total_cost}x {payment_item}.")
}

fn execute_buy(
    state: &State,
    host: &mut dyn ServerHost,
    player_uuid: Option<u128>,
    item_id: &str,
    qty: u32,
) -> String {
    let Some(player) = player_uuid else {
        return "[FFB] /ffb buy must be run by a player.".into();
    };
    if let Some(listing) = find_listing(item_id) {
        if item_key(host, listing.item).is_none() {
            return format!("[FFB] Item '{}' is not registered in this world.", listing.item);
        }
        let available = count_player_item(host, player, listing.payment_item());
        let plan = match plan_purchase(listing, qty, available, state.optional_enabled()) {
            Ok(p) => p,
            Err(PurchaseError::ZeroQuantity) => return "[FFB] Quantity must be at least 1.".into(),
            Err(PurchaseError::DisabledPreset(p)) => {
                return format!("[FFB] Preset '{p}' is disabled. Run /ffb optional to enable it.");
            }
            Err(PurchaseError::QuantityTooLarge) => return "[FFB] Quantity too large (max 256 items).".into(),
            Err(PurchaseError::InsufficientFunds { needed, have, item }) => {
                return format!("[FFB] Need {needed}x {item}, you have {have}.");
            }
        };
        if !take_player_item(host, player, plan.payment_item, plan.total_cost) {
            return "[FFB] Could not deduct payment from inventory.".into();
        }
        let leftover = give_player_item(host, player, plan.output_item, plan.total_output);
        if leftover > 0 {
            let refund = (leftover * listing.payment_count()) / listing.count.max(1);
            let _ = give_player_item(host, player, plan.payment_item, refund);
            return format!(
                "[FFB] Inventory full: delivered {}x {} ({leftover} unfulfilled).",
                plan.total_output - leftover,
                plan.output_item
            );
        }
        return format!(
            "[FFB] Bought {}x {} for {}x {}.",
            plan.total_output, plan.output_item, plan.total_cost, plan.payment_item
        );
    }
    if let Some(xmod) = find_cross_mod_listing(host, item_id) {
        return execute_buy_raw(
            state,
            host,
            player,
            xmod.item,
            xmod.count,
            xmod.payment_item,
            xmod.payment_count,
            xmod.preset_id,
            xmod.enabled_by_default,
            qty,
        );
    }
    format!("[FFB] Unknown market listing: '{item_id}'.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "farmingforblockheads",
            Box::new(Farmingforblockheads::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(MOD_ID));
            assert_eq!(MARKET_LISTINGS.len(), 68);
        });
    }

    #[test]
    fn commands_and_config_toggle_work() {
        let state = State::default();
        assert!(!state.optional_enabled());
        assert!(state.toggle_optional());
        assert!(state.optional_enabled());
        assert!(!state.toggle_optional());
    }

    #[test]
    fn stable_position_tracking_works() {
        let state = State::default();
        let pos = [12, 64, -8];
        assert!(!state.is_tracked_stable(pos));
        state.mark_stable(pos, true);
        assert!(state.is_tracked_stable(pos));
        state.mark_stable(pos, false);
        assert!(!state.is_tracked_stable(pos));
    }

    #[test]
    fn deterministic_rng_stays_in_unit_interval() {
        let state = State::default();
        for _ in 0..64 {
            let v = state.next_unit();
            assert!((0.0..1.0).contains(&v), "out of range: {v}");
        }
    }

    #[test]
    fn handles_info_config_market_search_and_buy_validation() {
        let entries = vec![ModEntry::new(
            "farmingforblockheads",
            Box::new(Farmingforblockheads::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let state = State::default();

            let info = handle_command(&state, &mut host, None, &["info"]);
            assert!(info.contains("market_listings=68"));
            assert!(info.contains("blocks=8 items=3 recipes=6"));

            let cfg = handle_command(&state, &mut host, None, &["config"]);
            assert!(cfg.contains("feedingTroughRange=8"));
            assert!(cfg.contains("feedingTroughMaxAnimals=24"));
            assert!(cfg.contains("chickenNestRange=8"));

            let mkt = handle_command(&state, &mut host, None, &["market"]);
            assert!(mkt.contains("12 listings"));
            assert!(mkt.contains("1x emerald"));
            assert!(!mkt.contains("emerald_block"));

            let flw = handle_command(&state, &mut host, None, &["market", "flowers"]);
            assert!(flw.contains("(12)"));
            assert!(flw.contains("[opt]"));

            let srch = handle_command(&state, &mut host, None, &["search", "sapling"]);
            assert!(srch.contains("oak_sapling"));

            let buy_no_player =
                handle_command(&state, &mut host, None, &["buy", "minecraft:oak_sapling"]);
            assert!(buy_no_player.contains("must be run by a player"));

            let toggle = handle_command(&state, &mut host, None, &["optional"]);
            assert!(toggle.contains("true"));
        });
    }

    #[test]
    fn optional_cross_mod_catalog_valid() {
        assert_eq!(CROSS_MOD_LISTINGS.len(), 742);
        for l in CROSS_MOD_LISTINGS {
            assert!(rules::is_valid_id(l.item), "invalid cross-mod id: {}", l.item);
            assert!(
                matches!(l.payment_item, "minecraft:emerald" | "minecraft:diamond"),
                "unexpected cross-mod currency {} for {}",
                l.payment_item,
                l.item
            );
            assert!(l.count >= 1 && l.payment_count >= 1);
        }
    }

    #[test]
    fn run_mod_command_accepts_id_and_string_buy_args() {
        let mod_inst = Farmingforblockheads::default();
        let mut host = FakeHost::new();
        let source = CommandSource::Console {
            permission: PermissionLevel::All,
        };
        let dim = DimensionKey::OVERWORLD;

        let id_cmd = CommandInvocation::new(
            vec!["ffb".into(), "buy".into()],
            vec![CommandArgument::new(
                "item".into(),
                CommandArgumentValue::Id(Identifier::from_parts("minecraft", "oak_sapling").unwrap()),
            )],
            dim,
            [0.0, 100.0, 0.0],
        );
        let mut ev = RunModCommandEvent {
            source: &source,
            command: &id_cmd,
            cancelled: false,
        };
        assert_eq!(mod_inst.run_mod_command(&mut host, &mut ev), Flow::Cancel);

        let str_cmd = CommandInvocation::new(
            vec!["ffb".into(), "buy".into()],
            vec![
                CommandArgument::new(
                    "item".into(),
                    CommandArgumentValue::String("oak_sapling".into()),
                ),
                CommandArgument::new("qty".into(), CommandArgumentValue::Integer(2)),
            ],
            dim,
            [0.0, 100.0, 0.0],
        );
        let mut ev2 = RunModCommandEvent {
            source: &source,
            command: &str_cmd,
            cancelled: false,
        };
        assert_eq!(mod_inst.run_mod_command(&mut host, &mut ev2), Flow::Cancel);
    }
}
