//! Horizon QoL: native Quality-of-Life mod for Horizon on `horizon-mod-api`.
//!
//! Included QoL features:
//! - **Tree Felling**: chop connected logs/stems upward from the base using an axe,
//!   preserving vanilla tool wear, enchantments, loot tables, XP, and spawn protection.
//!   Optional canopy check avoids felling log cabins.
//! - **Fast Leaf Decay**: non-persistent, unsupported leaves (`persistent = false`,
//!   `distance = 7`) decay rapidly after logs are broken via a budgeted per-tick flood fill.
//! - **Vein Mining Enchantment**: pickaxes enchanted with `horizon_qol:vein_mining` (I–V)
//!   break connected same-family ore blocks while strictly respecting pickaxe mining levels.
//! - **Realistic Ore Veins**: reshapes naturally generated vanilla and modded ore blobs into
//!   sinuous, branching, intertwining veins while preserving original spawning Y-levels.

mod leaf_decay;
mod ore_veins;
mod ores;
mod settings;
mod tree;
mod vein_mining;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use mod_api::{
    self, BiomeModifier, BiomeModifierOperation, BlockDropsEvent, BlockKey, BlockState,
    BreakBlockEvent, DimensionKey, EntityRef, Flow, GameMode, Hooks, HostBlockStates, HostSide,
    Identifier, ItemStack, LevelHost, LevelLoadEvent, LevelRef, LevelTickPostEvent, PlayerRef,
    Registrar, RegistrationContext, ServerHost,
};

use crate::leaf_decay::LevelDecayQueue;
use crate::ore_veins::{OreVeinFeature, OreVeinsSharedState};
use crate::ores::{
    TAG_C_ORES, TAG_CUSTOM_ORES, TAG_FORGE_ORES, TAG_ORE_BLACKLIST, VANILLA_ORE_TAGS,
    is_ore_id_fallback, is_pickaxe_item_id, ore_family_from_block_id, ore_family_from_tags,
};
use crate::settings::RuntimeSettings;
use crate::tree::{
    MAX_HEIGHT, MAX_HORIZ_RADIUS, collect_tree_logs, has_natural_canopy, is_axe_item_id,
    is_leaf_block, is_natural_canopy_block, should_fell, tree_kind_for_block,
};
use crate::vein_mining::{
    MAX_VEIN_SEARCH_RADIUS, collect_vein_ores, max_ores_for_level, vein_mining_level,
};

#[derive(Default)]
struct HorizonQol {
    busy: AtomicBool,
    active_bulk_break: Mutex<Option<ActiveBulkBreak>>,
    decay_queues: Mutex<HashMap<DimensionKey, LevelDecayQueue<EntityRef>>>,
    ore_veins: Arc<OreVeinsSharedState>,
}

struct ActiveBulkBreak {
    breaker: EntityRef,
    positions: HashSet<[i32; 3]>,
    drops: Vec<ItemStack>,
    experience: u32,
}

struct BusyGuard<'a>(&'a AtomicBool);

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

impl HorizonQol {
    fn enqueue_decay(
        &self,
        level: LevelRef,
        host: &dyn ServerHost,
        settings: RuntimeSettings,
        logs: &[[i32; 3]],
        breaker: Option<EntityRef>,
    ) {
        if !settings.fast_leaf_decay_enabled || logs.is_empty() {
            return;
        }
        let now_tick = level.game_time(host).unwrap_or(0);
        let dim = level.dimension();
        let mut queues = self.decay_queues.lock().unwrap();
        queues.entry(dim).or_default().enqueue_logs(
            now_tick,
            settings.decay_delay_ticks,
            settings.decay_radius,
            logs,
            breaker,
        );
    }

    fn flush_bulk_break(&self, host: &mut dyn ServerHost, level: LevelRef, origin: [i32; 3]) {
        if let Some(active) = self.active_bulk_break.lock().unwrap().take() {
            for stack in merge_stacks(host, active.drops) {
                let _ = level.pop_resource(host, origin, stack);
            }
            if active.experience > 0 {
                let [x, y, z] = origin.map(|v| f64::from(v) + 0.5);
                level.award_experience(host, x, y, z, active.experience);
            }
        }
    }

    fn try_vein_mine(
        &self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        level: LevelRef,
        origin: [i32; 3],
        origin_block: BlockKey,
        settings: RuntimeSettings,
    ) -> Flow {
        if !settings.vein_mining_enabled || player.game_mode(host) != Some(GameMode::Survival) {
            return Flow::Continue;
        }

        let Some(held) = held_main_hand_stack(host, player) else {
            return Flow::Continue;
        };
        if !is_pickaxe_stack(host, &held) {
            return Flow::Continue;
        }

        let enchant_level = vein_mining_level(&held.enchantments());
        if enchant_level == 0 {
            return Flow::Continue;
        }

        if !is_ore_block(host, origin_block, settings.vein_mining_match_ore_suffix) {
            return Flow::Continue;
        }

        let Some(origin_state) = level.block_state(host, origin) else {
            return Flow::Continue;
        };
        if !can_harvest_state(host, player, &held, origin_state) {
            return Flow::Continue;
        }

        let mut family_cache = HashMap::new();
        let mut ore_check_cache = HashMap::new();
        let origin_family = ore_family_for_block(host, origin_block, &mut family_cache);
        let max_blocks = max_ores_for_level(enchant_level);

        let ores = collect_vein_ores(origin, max_blocks, MAX_VEIN_SEARCH_RADIUS, |pos| {
            let Some(block) = level.block(host, pos) else {
                return false;
            };
            let is_ore = *ore_check_cache.entry(block).or_insert_with(|| {
                is_ore_block(host, block, settings.vein_mining_match_ore_suffix)
            });
            if !is_ore {
                return false;
            }
            if ore_family_for_block(host, block, &mut family_cache) != origin_family {
                return false;
            }
            let Some(state) = level.block_state(host, pos) else {
                return false;
            };
            can_harvest_state(host, player, &held, state)
        });

        if ores.len() <= 1 {
            return Flow::Continue;
        }

        if self.busy.swap(true, Ordering::Relaxed) {
            return Flow::Continue;
        }
        let _guard = BusyGuard(&self.busy);

        if settings.vein_mining_merge_drops {
            let positions: HashSet<[i32; 3]> = ores.iter().copied().collect();
            *self.active_bulk_break.lock().unwrap() = Some(ActiveBulkBreak {
                breaker: EntityRef::from(player),
                positions,
                drops: Vec::new(),
                experience: 0,
            });
        }

        for pos in ores {
            if pos != origin {
                // Stop cleanly if the pickaxe broke or is no longer a Vein Mining pickaxe.
                let Some(current_held) = held_main_hand_stack(host, player) else {
                    break;
                };
                if !is_pickaxe_stack(host, &current_held)
                    || vein_mining_level(&current_held.enchantments()) == 0
                {
                    break;
                }
                let Some(state) = level.block_state(host, pos) else {
                    continue;
                };
                if !can_harvest_state(host, player, &current_held, state) {
                    continue;
                }
            }

            let broken = player.destroy_block(host, pos, false);
            if pos == origin && !broken {
                let _ = self.active_bulk_break.lock().unwrap().take();
                return Flow::Continue;
            }
        }

        self.flush_bulk_break(host, level, origin);

        // The origin ore was already broken by the loop above.
        Flow::Cancel
    }
}

#[mod_api::horizon_mod]
impl Hooks for HorizonQol {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        settings::register_settings(registrar);
        #[cfg(not(target_arch = "wasm32"))]
        registrar.register_feature_type(
            "ore_veins",
            Vec::new(),
            OreVeinFeature::new(self.ore_veins.clone()),
        );
        if let Err(error) = registrar.declare_biome_modifier(
            "ore_veins",
            BiomeModifier {
                biomes: vec!["#minecraft:is_overworld".to_owned()],
                operation: BiomeModifierOperation::AddFeatures {
                    features: vec!["horizon_qol:ore_veins".to_owned()],
                    step: "underground_ores".to_owned(),
                },
            },
        ) {
            eprintln!("horizon_qol: ore_veins biome modifier not registered: {error:?}");
        }
    }

    fn level_load(&self, host: &mut dyn ServerHost, _event: &mut LevelLoadEvent<'_>) {
        let settings = RuntimeSettings::read(host);
        self.ore_veins.refresh_from_host(host, settings);
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        // Our own `player.destroy_block` calls re-enter `break_block`; let them proceed normally.
        if self.busy.load(Ordering::Relaxed) {
            return Flow::Continue;
        }

        let Some(player) = host.players().acting_player() else {
            return Flow::Continue;
        };
        let Some(level) = player.level(host) else {
            return Flow::Continue;
        };
        let origin = event.pos;
        let Some(origin_block) = level.block(host, origin) else {
            return Flow::Continue;
        };

        let settings = RuntimeSettings::read(host);
        let origin_id = origin_block.id(host);
        let is_log = tree_kind_for_block(&origin_id).is_some()
            || is_in_tag(host, origin_block, "minecraft:logs");
        if !is_log {
            return self.try_vein_mine(host, player, level, origin, origin_block, settings);
        }

        let breaker_entity = Some(EntityRef::from(player));

        if !settings.tree_felling_enabled
            || player.game_mode(host) != Some(GameMode::Survival)
            || !should_fell(
                player.is_secondary_use_active(host) == Some(true),
                settings.sneak_mode,
            )
        {
            self.enqueue_decay(level, host, settings, &[origin], breaker_entity);
            return Flow::Continue;
        }

        if settings.require_axe && !is_holding_axe(host, player) {
            self.enqueue_decay(level, host, settings, &[origin], breaker_entity);
            return Flow::Continue;
        }

        let Some(kind) = tree_kind_for_block(&origin_id) else {
            self.enqueue_decay(level, host, settings, &[origin], breaker_entity);
            return Flow::Continue;
        };

        let logs = collect_tree_logs(
            origin,
            settings.max_logs,
            MAX_HORIZ_RADIUS,
            MAX_HEIGHT,
            |pos| {
                level
                    .block(host, pos)
                    .is_some_and(|block| tree_kind_for_block(&block.id(host)) == Some(kind))
            },
        );

        if logs.len() <= 1 {
            self.enqueue_decay(level, host, settings, &[origin], breaker_entity);
            return Flow::Continue;
        }

        if settings.require_leaves {
            let has_canopy = has_natural_canopy(&logs, |pos| {
                let Some(block) = level.block(host, pos) else {
                    return false;
                };
                let id = block.id(host);
                if !is_natural_canopy_block(&id, kind) {
                    return false;
                }
                if is_leaf_block(&id) {
                    return level.block_property(host, pos, "persistent").as_deref()
                        != Some("true");
                }
                true
            });
            if !has_canopy {
                self.enqueue_decay(level, host, settings, &[origin], breaker_entity);
                return Flow::Continue;
            }
        }

        if self.busy.swap(true, Ordering::Relaxed) {
            return Flow::Continue;
        }
        let _guard = BusyGuard(&self.busy);

        if settings.merge_drops {
            let positions: HashSet<[i32; 3]> = logs.iter().copied().collect();
            *self.active_bulk_break.lock().unwrap() = Some(ActiveBulkBreak {
                breaker: EntityRef::from(player),
                positions,
                drops: Vec::new(),
                experience: 0,
            });
        }

        let mut broken_logs = Vec::with_capacity(logs.len());
        for pos in logs {
            // Stop cleanly if the player's axe broke mid-tree.
            if pos != origin && settings.require_axe && !is_holding_axe(host, player) {
                break;
            }
            let broken = player.destroy_block(host, pos, false);
            if pos == origin && !broken {
                let _ = self.active_bulk_break.lock().unwrap().take();
                return Flow::Continue;
            }
            if broken {
                broken_logs.push(pos);
            }
        }

        self.flush_bulk_break(host, level, origin);

        self.enqueue_decay(level, host, settings, &broken_logs, breaker_entity);

        // The origin log was already broken by the loop above.
        Flow::Cancel
    }

    fn block_drops(&self, _: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        if !self.busy.load(Ordering::Relaxed) {
            return Flow::Continue;
        }

        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let mut guard = self.active_bulk_break.lock().unwrap();
        if let Some(active) = guard.as_mut()
            && event.breaker_entity == Some(active.breaker)
            && active.positions.contains(&pos)
        {
            active
                .drops
                .extend(event.drops.drain(..).map(|drop| drop.stack));
            active.experience = active
                .experience
                .saturating_add(std::mem::take(&mut event.experience));
        }

        Flow::Continue
    }

    fn level_tick_post(&self, side: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(mut host) = side else {
            return;
        };
        let level = event.level;
        let dim = level.dimension();

        // Take the queue briefly so host calls do not hold the mutex.
        let Some(mut queue) = self.decay_queues.lock().unwrap().remove(&dim) else {
            return;
        };

        let settings = RuntimeSettings::read(host);
        if !settings.fast_leaf_decay_enabled {
            return;
        }

        let now_tick = level.game_time(host).unwrap_or(0);
        let _removed = queue.tick(
            &mut host,
            now_tick,
            settings.decay_blocks_per_tick,
            |h, pos| is_ready_leaf(*h, level, pos),
            |h, pos, breaker| destroy_leaf(*h, level, pos, breaker),
        );

        if !queue.is_empty() {
            // Merge any remaining work into an entry that may have been added during the tick.
            let mut queues = self.decay_queues.lock().unwrap();
            match queues.get_mut(&dim) {
                Some(existing) => existing.merge_from(queue),
                None => {
                    queues.insert(dim, queue);
                }
            }
        }
    }
}

fn held_main_hand_stack(host: &dyn ServerHost, player: PlayerRef) -> Option<ItemStack> {
    let selected_slot = player.selected_slot(host)?;
    let slots = player.inventory_slots(host)?;
    slots
        .into_iter()
        .find(|(slot, _)| *slot as usize == selected_slot)
        .map(|(_, stack)| stack)
}

fn is_holding_axe(host: &dyn ServerHost, player: PlayerRef) -> bool {
    held_main_hand_stack(host, player).is_some_and(|stack| is_axe_item_id(&stack.item().id(host)))
}

fn is_pickaxe_stack(host: &dyn ServerHost, stack: &ItemStack) -> bool {
    let tags = host.tags();
    if let Ok(pickaxe_id) = Identifier::parse("minecraft:pickaxes")
        && let Some(tag_key) = tags.key(&pickaxe_id)
        && let Some(in_tag) = tags.is_in_tag(stack.item(), tag_key)
    {
        return in_tag;
    }
    is_pickaxe_item_id(&stack.item().id(host))
}

fn is_ore_block(host: &dyn ServerHost, block: BlockKey, match_ore_suffix: bool) -> bool {
    if is_in_tag(host, block, TAG_ORE_BLACKLIST) {
        return false;
    }
    if is_in_tag(host, block, TAG_CUSTOM_ORES)
        || is_in_tag(host, block, TAG_C_ORES)
        || is_in_tag(host, block, TAG_FORGE_ORES)
        || VANILLA_ORE_TAGS
            .iter()
            .any(|tag| is_in_tag(host, block, tag))
    {
        return true;
    }
    match_ore_suffix && is_ore_id_fallback(&block.id(host))
}

fn ore_family_for_block(
    host: &dyn ServerHost,
    block: BlockKey,
    cache: &mut HashMap<BlockKey, String>,
) -> String {
    if let Some(family) = cache.get(&block) {
        return family.clone();
    }
    let tags = host.tags();
    let tag_family = tags.block_tags(block).and_then(|block_tags| {
        let names: Vec<String> = block_tags
            .into_iter()
            .filter_map(|tag| tags.name(tag).map(|id| id.to_string()))
            .collect();
        ore_family_from_tags(&names)
    });
    let family = tag_family.unwrap_or_else(|| ore_family_from_block_id(&block.id(host)));
    cache.insert(block, family.clone());
    family
}

fn can_harvest_state(
    host: &dyn ServerHost,
    player: PlayerRef,
    held: &ItemStack,
    state: BlockState,
) -> bool {
    let states = host.block_states();
    if states.requires_correct_tool(state) == Some(true)
        && states.is_correct_tool_for_drops(state, held) != Some(true)
    {
        return false;
    }
    player.has_correct_tool_for_drops(host, state) != Some(false)
}

fn is_in_tag(host: &dyn ServerHost, block: mod_api::BlockKey, tag: &str) -> bool {
    host.block_in_tag(block, tag) == Some(true)
}

fn is_ready_leaf(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    if !level.is_loaded(host, pos) {
        return false;
    }
    let Some(block) = level.block(host, pos) else {
        return false;
    };
    let id = block.id(host);
    if !is_leaf_block(&id) && !is_in_tag(host, block, "minecraft:leaves") {
        return false;
    }
    level.block_property(host, pos, "persistent").as_deref() == Some("false")
        && level.block_property(host, pos, "distance").as_deref() == Some("7")
}

fn destroy_leaf(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    breaker: Option<EntityRef>,
) -> bool {
    if let Some(entity) = breaker
        && let Ok(Some(_)) =
            level.destroy_block_with_entity(host, pos, true, Some(entity), None, false)
    {
        return true;
    }
    matches!(
        level.destroy_block(host, pos, true, None, false),
        Ok(Some(_))
    )
}

/// Folds stackable drops together up to each item's maximum stack size, preserving order.
fn merge_stacks(host: &dyn ServerHost, stacks: Vec<ItemStack>) -> Vec<ItemStack> {
    let mut merged: Vec<ItemStack> = Vec::new();
    for mut stack in stacks {
        let max_stack = host.max_stack_size(stack.item()).unwrap_or(64);
        let mut remaining = stack.count();
        for existing in &mut merged {
            if remaining == 0 {
                break;
            }
            if existing.count() < max_stack && existing.is_stackable_with(&stack) {
                let move_count = (max_stack - existing.count()).min(remaining);
                if existing.set_count(existing.count() + move_count).is_ok() {
                    remaining -= move_count;
                }
            }
        }
        if remaining > 0 && (remaining == stack.count() || stack.set_count(remaining).is_ok()) {
            merged.push(stack);
        }
    }
    merged
}
