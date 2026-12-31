//! Shared Soul: multiple bodies, one soul.
//!
//! This file listens to the game and tells the soul what may have changed; `core` decides what is
//! shared, `world` reads and writes the players, `save` keeps the soul with the world.
mod core;
mod save;
mod world;

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use mod_api::*;

use crate::core::vitals::Echo;
use crate::core::{ALL, Act, EFFECTS, ENDER, ITEMS, Id, Soul, VITALS};
use crate::world::{Game, Item};

const OVERWORLD: &str = "minecraft:overworld";
/// How often a changed soul is handed to the level that saves it, in ticks.
const SAVE_EVERY: i64 = 20;
/// More than any body can take.
const DEADLY: f32 = 1.0e9;

/// What the healing causes of vanilla's food are called.
const NATURAL_HEALING: &str = "satiated";
const PEACEFUL_HEALING: &str = "regeneration";
const MAGIC_HEALING: &str = "magic";
/// Exhaustion a point of natural healing costs.
const HEALING_EXHAUSTION: f32 = 6.0;

/// The effects that act on every body by themselves.
#[derive(Default)]
struct Keys {
    hunger: Option<EffectKey>,
    regeneration: Option<EffectKey>,
    poison: Option<EffectKey>,
    wither: Option<EffectKey>,
}

#[derive(Default)]
struct State {
    soul: Soul<Item, EffectKey>,
    keys: Keys,
    /// Players by entity id, for the hooks that only name the entity.
    entities: HashMap<u32, Id>,
    bearer: Option<Id>,
    saved: u64,
    stopping: bool,
}

/// The state is taken out while the soul works on it, never locked across a call to the game: the
/// hooks its own writes fire find nothing here and leave, which is also what ends any echo.
pub struct SharedSoul(Mutex<Option<State>>);

impl Default for SharedSoul {
    fn default() -> Self {
        Self(Mutex::new(Some(State::default())))
    }
}

impl SharedSoul {
    fn lock(&self) -> MutexGuard<'_, Option<State>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes something about the soul without touching the game.
    fn note(&self, note: impl FnOnce(&mut State)) {
        if let Some(state) = self.lock().as_mut().filter(|state| !state.stopping) {
            note(state);
        }
    }

    /// Lets the soul work on the game.
    fn with<R>(
        &self,
        host: &mut dyn ServerHost,
        work: impl FnOnce(&mut State, &mut Game<'_>) -> R,
    ) -> Option<R> {
        let mut state = self.lock().take()?;
        let result = (!state.stopping).then(|| {
            let hunger = state.keys.hunger;
            work(&mut state, &mut Game { host, hunger })
        });
        *self.lock() = Some(state);
        result
    }

    fn mark(&self, player: Id, parts: u8) {
        self.note(|state| state.soul.mark(player, parts));
    }

    /// `player` is about to act.
    fn before_packet(&self, host: &mut dyn ServerHost, player: Id) {
        self.with(host, |state, game| {
            state.soul.before_act(game, player, ITEMS | ENDER | VITALS);
        });
    }

    /// Takes over what the level the host is in saved, if it is newer.
    fn load(&self, host: &mut dyn ServerHost) {
        let mut slot = self.lock();
        let Some(mut state) = slot.take() else { return };
        drop(slot);
        if state.stopping {
            state = State::default();
        }
        state.keys = Keys {
            hunger: host.effect_key("minecraft:hunger"),
            regeneration: host.effect_key("minecraft:regeneration"),
            poison: host.effect_key("minecraft:poison"),
            wither: host.effect_key("minecraft:wither"),
        };
        if let Some((shared, revision)) = save::read(host, state.soul.now())
            && revision > state.soul.revision()
        {
            state.soul.restore(shared, revision);
        }
        *self.lock() = Some(state);
    }

    fn save(&self, host: &mut dyn ServerHost) {
        self.with(host, |state, game| save_changes(state, game.host));
    }
}

fn save_changes(state: &mut State, host: &mut dyn ServerHost) {
    let revision = state.soul.revision();
    if revision != state.saved && save::write(host, &state.soul) {
        state.saved = revision;
    }
}

/// Lists what the host's own inventory screen holds outside the slots: the cursor and the grid.
fn loose_items(host: &dyn ServerHost, player: PlayerRef) -> Vec<Item> {
    let Some(menu) = player.container_menu(host) else {
        return Vec::new();
    };
    let grid = (1..=4).filter_map(|slot| menu.slot(host, slot).flatten());
    grid.chain(menu.carried(host).flatten()).map(Item).collect()
}

/// Where the `index`th of a body's items flies off to, spread around it.
fn scatter(index: usize) -> [f64; 3] {
    let angle = index as f64 * 2.4;
    let speed = 0.05 + (index % 5) as f64 * 0.06;
    [angle.cos() * speed, 0.2, angle.sin() * speed]
}

#[mod_api::horizon_mod]
impl Hooks for SharedSoul {
    // --- The world

    fn level_load(&self, host: &mut dyn ServerHost, _: &mut LevelLoadEvent<'_>) {
        self.load(host);
    }

    fn server_started(&self, host: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        self.load(host);
    }

    fn world_save_start(&self, host: &mut dyn ServerHost, _: &mut WorldSaveStartEvent) {
        self.with(host, |state, game| state.soul.capture_all(game));
        self.save(host);
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else { return };
        let due = self.lock().as_ref().is_some_and(|state| {
            state.soul.now() % SAVE_EVERY == 0 && state.soul.revision() != state.saved
        });
        if due && event.level.dimension_id() == OVERWORLD {
            self.save(host);
        }
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        self.with(host, |state, game| {
            for player in game.host.players().server_players() {
                let loose = match player.container_menu(game.host) {
                    Some(menu) if menu.kind(game.host).flatten().is_some() => {
                        menu.close_container(game.host);
                        Vec::new()
                    }
                    _ => loose_items(game.host, player),
                };
                state.soul.mark(player.uuid(), ALL);
                state.soul.capture_all(game);
                state.soul.stow(game, loose);
            }
            save_changes(state, game.host);
            // The bodies' own copies are saved by the game; the soul's is what counts next time.
            state.stopping = true;
        });
    }

    // --- The tick

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        match event.phase {
            ServerTickPhase::ServerTickStart {
                world_running: true,
                ..
            } => {
                self.with(host, |state, game| {
                    state.soul.start_tick();
                    state.bearer = state.soul.bearer(game);
                    state.entities.clear();
                    for id in state.soul.ids() {
                        if let Some(entity) = game.entity(id) {
                            state.entities.insert(entity.id(), id);
                        }
                    }
                });
            }
            ServerTickPhase::ServerTickEnd {
                world_running: true,
                ..
            } => {
                let acts = self.with(host, |state, game| state.soul.end_tick(game));
                for act in acts.unwrap_or_default() {
                    match act {
                        Act::Finish(id) => hurt(host, id, "minecraft:generic"),
                        Act::Follow(id) => hurt(host, id, "minecraft:generic_kill"),
                        // Refused while the game cannot do it yet; the soul asks again.
                        Act::Respawn(id) => {
                            if let Some(player) = host.player(id) {
                                let _ = player.respawn(host);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn player_tick_pre(&self, host: HostSide, event: &mut PlayerTickPreEvent) {
        if let HostSide::Server(host) = host {
            self.with(host, |state, game| {
                state.soul.before_act(game, event.player.uuid(), 0);
            });
        }
    }

    /// Only the packets that can touch something shared; walking and looking around cost nothing.
    #[cfg(not(target_arch = "wasm32"))]
    fn serverbound_packet_body(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ServerboundPacketBodyEvent<'_>,
    ) -> Flow {
        self.before_packet(host, event.player);
        Flow::Continue
    }

    /// The sandbox cannot select packets, so there the frequent harmless ones are passed over.
    #[cfg(target_arch = "wasm32")]
    fn serverbound_packet(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ServerboundPacketEvent<'_>,
    ) -> Flow {
        let id = event.packet.id.to_string();
        let harmless = [
            "move_",
            "client_tick_end",
            "keep_alive",
            "chunk_batch",
            "player_input",
        ];
        if !harmless.iter().any(|name| id.contains(name)) {
            self.before_packet(host, event.player);
        }
        Flow::Continue
    }
    // --- Players

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        if host
            .player(event.player)
            .and_then(|player| player.is_fake(host))
            == Some(true)
        {
            return;
        }
        self.with(host, |state, game| state.soul.join(game, event.player));
    }

    fn player_leaving(&self, host: &mut dyn ServerHost, event: &mut PlayerLeavingEvent<'_>) {
        self.with(host, |state, game| state.soul.leave(game, event.player));
        self.save(host);
    }

    fn player_logged_out(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        self.note(|state| state.soul.forget(event.player));
    }

    fn player_game_mode_changed(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerGameModeChangedEvent<'_>,
    ) -> Flow {
        self.with(host, |state, game| {
            state.soul.before_mode_change(game, event.player)
        });
        Flow::Continue
    }

    // --- What changes a body

    fn player_inventory_changed(
        &self,
        _: &mut dyn ServerHost,
        event: &mut PlayerInventoryChangedEvent<'_>,
    ) {
        self.mark(event.player, ITEMS);
    }

    fn food_level_changed(
        &self,
        _: &mut dyn ServerHost,
        event: &mut FoodLevelChangedEvent<'_>,
    ) -> Flow {
        self.mark(event.player, VITALS);
        Flow::Continue
    }

    fn player_xp_change(
        &self,
        _: &mut dyn ServerHost,
        event: &mut PlayerXpChangeEvent<'_>,
    ) -> Flow {
        // Mending may have repaired an item with it.
        self.mark(event.player, VITALS | ITEMS);
        Flow::Continue
    }

    fn player_level_change(&self, _: &mut dyn ServerHost, event: &mut PlayerLevelChangeEvent<'_>) {
        self.mark(event.player, VITALS);
    }

    fn mob_effect_added(&self, _: &mut dyn ServerHost, event: &mut MobEffectAddedEvent) {
        self.note(|state| {
            if let Some(&id) = event.entity.and_then(|id| state.entities.get(&(id as u32))) {
                state.soul.mark(id, EFFECTS | VITALS);
            }
        });
    }

    fn mob_effect_remove(&self, _: &mut dyn ServerHost, event: &mut MobEffectRemoveEvent) -> Flow {
        self.note(|state| {
            if let Some(&id) = state.entities.get(&event.entity.id()) {
                state.soul.mark(id, EFFECTS | VITALS);
            }
        });
        Flow::Continue
    }

    fn living_entity_use_item_finish(
        &self,
        host: HostSide,
        event: &mut LivingEntityUseItemFinishEvent<'_>,
    ) {
        if let HostSide::Server(_) = host {
            self.note(|state| {
                if let Some(&id) = event.entity.and_then(|id| state.entities.get(&(id as u32))) {
                    state.soul.mark(id, ITEMS | VITALS | EFFECTS);
                }
            });
        }
    }

    fn living_heal_cause(&self, context: &dyn LoopContext, event: &mut LivingHealCauseEvent<'_>) {
        if context.side() != LoopSide::Server {
            return;
        }
        self.note(|state| {
            let Some(&id) = state.entities.get(&event.entity) else {
                return;
            };
            state.soul.mark(id, VITALS);
            let regenerates = || {
                event.amount <= 1.0
                    && state
                        .keys
                        .regeneration
                        .is_some_and(|key| state.soul.has_effect(&key))
            };
            let exhaustion = match event.cause {
                NATURAL_HEALING => event.amount * HEALING_EXHAUSTION,
                PEACEFUL_HEALING => 0.0,
                MAGIC_HEALING if regenerates() => 0.0,
                _ => return,
            };
            if state.bearer.is_some_and(|bearer| bearer != id) {
                state.soul.echo(
                    id,
                    Echo {
                        health: event.amount,
                        exhaustion,
                        hit: false,
                    },
                );
            }
        });
    }

    fn living_damage_post(
        &self,
        _: &mut dyn LevelRandomHost,
        event: &mut LivingDamagePostEvent<'_>,
    ) {
        self.note(|state| {
            let Some(&id) = state.entities.get(&(event.entity as u32)) else {
                return;
            };
            state.soul.hurt(id);
            let source = event.source;
            let has = |key: Option<EffectKey>| key.is_some_and(|key| state.soul.has_effect(&key));
            let everyones = source.causing == 0
                && source.direct == 0
                && match source.damage_type {
                    "minecraft:starve" => true,
                    "minecraft:wither" => has(state.keys.wither),
                    "minecraft:magic" => has(state.keys.poison),
                    _ => false,
                };
            if everyones && state.bearer.is_some_and(|bearer| bearer != id) {
                let health = -event.container.health_damage();
                state.soul.echo(
                    id,
                    Echo {
                        health,
                        exhaustion: 0.0,
                        hit: true,
                    },
                );
            }
        });
    }

    fn player_totem(&self, _: &mut dyn ServerHost, event: &mut PlayerTotemEvent<'_>) {
        self.note(|state| state.soul.totem(event.player));
    }

    // --- Death and rebirth

    fn player_died(&self, host: &mut dyn ServerHost, event: &mut PlayerDiedEvent<'_>) {
        self.with(host, |state, game| state.soul.died(game, event.player));
    }

    fn living_drops(&self, host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        let Some(player) = event.player else {
            return Flow::Continue;
        };
        let Some(Some(items)) = self.with(host, |state, _| state.soul.drops(player)) else {
            return Flow::Continue;
        };
        let place = host
            .player(player)
            .and_then(|player| player.entity().position(host));
        let place = event.drops.first().map(|drop| drop.position).or(place);
        if let Some(place) = place {
            event.drops.clear();
            for (index, item) in items.into_iter().enumerate() {
                let vanishes = item
                    .0
                    .enchantments()
                    .iter()
                    .any(|(id, _)| id == "minecraft:vanishing_curse");
                if let Some(stack) = item.fresh().filter(|_| !vanishes) {
                    event
                        .drops
                        .push(ItemDrop::new(stack, place, scatter(index), 40));
                }
            }
        }
        Flow::Continue
    }

    fn living_experience_drop(
        &self,
        _: &mut dyn ServerHost,
        event: &mut LivingExperienceDropEvent<'_>,
    ) -> Flow {
        let mut follows = false;
        self.note(|state| {
            let id = state.entities.get(&event.entity);
            follows = id.is_some_and(|&id| state.soul.follows(id));
        });
        if follows {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn player_respawned(&self, host: &mut dyn ServerHost, event: &mut PlayerRespawnedEvent<'_>) {
        self.with(host, |state, game| {
            if let Some(entity) = game.entity(event.player) {
                state.entities.insert(entity.id(), event.player);
            }
            state.soul.respawned(game, event.player);
        });
    }
}

fn hurt(host: &mut dyn ServerHost, id: Id, damage_type: &str) {
    if let Some(player) = host.player(id) {
        player.entity().hurt(host, damage_type, DEADLY, None, None);
    }
}
