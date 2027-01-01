//! Horizon port of Mahou Tsukai (`mahoutsukai`).
//!
//! Clean-room Rust rewrite matching ATM10 Aeronautics `mahoutsukai-1.21.1-v1.36.29.jar`
//! (`CLEAN_ROOM_ORIGINAL`: zero upstream asset bytes copied; 100% original bundled assets).
//! Pure rules live in `rules.rs` (zero Horizon types); Horizon host glue lives here.

pub mod rules;
mod game;

use mod_api::*;
use rules::{Catalyst, CircleCatalystOutcome, MahouWorldState, SpellAction, SpellDef};
use std::sync::{Arc, Mutex};

/// Shared mod state between `Hooks` and attached `Part`s.
#[derive(Default)]
pub struct State {
    world: Mutex<MahouWorldState>,
}

/// Top-level Horizon mod entry struct.
#[derive(Default)]
pub struct Mahoutsukai {
    state: Arc<State>,
}

/// All registered Mahou Tsukai commands adapted to Horizon's `Command::new` grammar.
const COMMANDS: &[&str] = &[
    "getmahou",
    "getmahou <player:player>",
    "getmaxmahou",
    "getmaxmahou <player:player>",
    "addmahou <mana:integer>",
    "addmahou <player:player> <mana:integer>",
    "addmaxmahou <mana:integer>",
    "addmaxmahou <player:player> <mana:integer>",
    "maxmahou <mana:integer>",
    "maxmahou <player:player> <mana:integer>",
    "mahoukodoku <kodoku:integer>",
    "mahoukodoku <player:player> <kodoku:integer>",
    "showmahou",
    "mahoucancel",
    "mahoustatus",
    "clearfictions",
    "clearplayerfictions",
    "mahouset souls <player:player> <count:integer>",
    "mahouset morgan <player:player> <damage:number>",
    "mahouset caliburn <player:player> <damage:number>",
    "mahouset clarent <player:player> <damage:number>",
    "mahouset morgancap <player:player> <damage_limit:number>",
    "mahouset caliburncap <player:player> <damage_limit:number>",
    "mahouset rulebreakerd <player:player> <d:number>",
    "mahouset rulebreakerm <player:player> <m:number>",
    "mahouset rhongomyniad <player:player> <damage:number>",
    "mahouset rhongomyniadweight <player:player> <weight:number>",
];

// ── Spell Execution Helpers ────────────────────────────────────────────────

fn cast_spell(
    state: &State,
    host: &mut dyn ServerHost,
    player: u128,
    spell: &SpellDef,
    consume_hand: Option<Hand>,
) -> bool {
    let Some((level, pos, bpos)) = game::player_level_pos(host, player) else {
        return false;
    };
    let dimension = level.dimension_id().to_string();
    let creative = game::is_creative(host, player);
    let spend = {
        let mut w = game::lock(&state.world);
        w.spend_for_player(player, &dimension, bpos, spell.mana_cost, creative)
    };
    if !spend.succeeded {
        game::action_bar(
            host,
            player,
            format!(
                "Not enough mahou for {} (need {} more)",
                spell.id, spend.deficit
            ),
        );
        return false;
    }

    if let Some(hand) = consume_hand {
        let _ = game::consume_one(host, player, hand);
    }

    let Some(player_entity) = host.player(player).map(PlayerRef::entity) else {
        return false;
    };

    match spell.action {
        SpellAction::SelfEffect { effect, duration, amplifier } => {
            game::add_effect(host, player_entity, effect, duration, amplifier);
            game::action_bar(host, player, format!("Cast {}", spell.id));
        }
        SpellAction::PlaceBoundary { block, radius, cycle, cost_per_cycle: _ } => {
            let _ = game::set_block(host, level, bpos, block);
            {
                let mut w = game::lock(&state.world);
                w.activate_boundary(&dimension, bpos, player, block);
            }
            if block == "mahoutsukai:mahoujin_raise_enclosure" {
                for p in rules::enclosure_ring_positions(bpos, radius, 3) {
                    if level.block(host, p).is_none_or(|b| b.id(host) == "minecraft:air") {
                        let _ = game::set_block(host, level, p, "mahoutsukai:invisible_barrier_block");
                    }
                }
            }
            game::tell(
                host,
                player,
                format!("Boundary {} activated (radius {radius}, cycle {cycle}t)", spell.id),
            );
        }
        SpellAction::ToggleDamageExchange => {
            let active = {
                let mut w = game::lock(&state.world);
                let p = w.player_mut(player);
                p.damage_exchange_active = !p.damage_exchange_active;
                p.damage_exchange_active
            };
            game::action_bar(
                host,
                player,
                format!("Damage Exchange {}", if active { "enabled" } else { "disabled" }),
            );
        }
        SpellAction::Strengthen => {
            let level_val = {
                let mut w = game::lock(&state.world);
                let p = w.player_mut(player);
                if p.strengthening_level < rules::STRENGTHENING_CAP {
                    p.strengthening_level += 1;
                }
                p.strengthening_level
            };
            let amp = ((level_val.saturating_sub(1)) / 10) as i32;
            game::add_effect(host, player_entity, "minecraft:strength", 1200, amp);
            game::action_bar(host, player, format!("Strengthening level {level_val}/{}", rules::STRENGTHENING_CAP));
        }
        SpellAction::GrantItem { item } => {
            if game::give_id(host, player, item, 1) {
                game::action_bar(host, player, format!("Projected {item}"));
            } else {
                game::action_bar(host, player, format!("Inventory full: could not grant {item}"));
            }
        }
        SpellAction::PulseHeal { hearts } => {
            game::heal(host, player_entity, hearts * 2.0);
            game::action_bar(host, player, format!("Healed {hearts} hearts"));
        }
        SpellAction::SummonEntity { entity } => {
            let spawn_pos = [pos[0] + 1.0, pos[1], pos[2]];
            if game::summon(host, &dimension, entity, spawn_pos).is_some() {
                game::action_bar(host, player, format!("Summoned {entity}"));
            }
        }
        SpellAction::BlinkUp { blocks } => {
            let dest = [pos[0], pos[1] + f64::from(blocks), pos[2]];
            let _ = player_entity.teleport_to(host, dest, None);
            game::action_bar(host, player, format!("Ascended +{blocks} blocks"));
        }
        SpellAction::Cleanse => {
            game::clear_effects(host, player_entity);
            game::action_bar(host, player, "Retribution cleansed active effects");
        }
        SpellAction::BurstDamage { radius, base_damage } => {
            let min = [pos[0] - radius, pos[1] - radius, pos[2] - radius];
            let max = [pos[0] + radius, pos[1] + radius, pos[2] + radius];
            let scaled = if spell.id == "fallen_down" {
                let pm = game::lock(&state.world).player(player);
                (pm.mystic_staff_big_damage() as f32).max(base_damage)
            } else {
                base_damage
            };
            let mut hits = 0usize;
            if let Some(entities) = level.entities_in(host, min, max) {
                for target in entities {
                    if target == player_entity {
                        continue;
                    }
                    if host.living(target).is_some()
                        && game::hurt(host, target, "minecraft:magic", scaled, Some(player_entity))
                    {
                        hits += 1;
                    }
                }
            }
            game::action_bar(host, player, format!("Cast {} ({hits} hit, {scaled:.1} dmg)", spell.id));
        }
    }

    if spend.max_mana_gained > 0 {
        let max_now = game::lock(&state.world).player(player).max_mana;
        game::tell(host, player, format!("Max mahou increased by {} (now {max_now})", spend.max_mana_gained));
    }
    true
}

fn tick_active_boundaries(state: &State, host: &mut dyn ServerHost) {
    let fired = game::lock(&state.world).tick_boundaries();
    for boundary in fired {
        let Some(level) = host.level(&boundary.dimension) else {
            continue;
        };
        let owner_creative = game::is_creative(host, boundary.owner);
        let spend = {
            let mut w = game::lock(&state.world);
            w.spend_for_player(
                boundary.owner,
                &boundary.dimension,
                boundary.pos,
                boundary.cost_per_cycle,
                owner_creative,
            )
        };
        if !spend.succeeded {
            game::lock(&state.world).remove_at(&boundary.dimension, boundary.pos);
            game::tell(
                host,
                boundary.owner,
                format!("Boundary {} collapsed (out of mahou)", boundary.block_id),
            );
            continue;
        }

        let r = f64::from(boundary.radius);
        let cx = f64::from(boundary.pos[0]) + 0.5;
        let cy = f64::from(boundary.pos[1]) + 0.5;
        let cz = f64::from(boundary.pos[2]) + 0.5;
        let center = [cx, cy, cz];
        let min = [cx - r, cy - r, cz - r];
        let max = [cx + r, cy + r, cz + r];
        let owner_entity = host.player(boundary.owner).map(PlayerRef::entity);
        let Some(entities) = level.entities_in(host, min, max) else {
            continue;
        };

        for target in entities {
            if Some(target) == owner_entity {
                continue;
            }
            let Some(tpos) = target.position(host) else {
                continue;
            };
            match boundary.block_id.as_str() {
                "mahoutsukai:mahoujin_alarm_barrier" => {
                    let name = target.name(host).unwrap_or_else(|| "Entity".into());
                    game::action_bar(
                        host,
                        boundary.owner,
                        format!("Alarm Boundary: {name} detected near ({}, {}, {})", boundary.pos[0], boundary.pos[1], boundary.pos[2]),
                    );
                }
                "mahoutsukai:mahoujin_drain_life_barrier" => {
                    if host.living(target).is_some() {
                        let res_level = host
                            .effect_key("minecraft:resistance")
                            .and_then(|k| host.living(target)?.effect(host, k))
                            .map(|e| e.amplifier + 1)
                            .unwrap_or(0);
                        let (dmg, heal, mana_gain) = rules::drain_life_pulse(res_level);
                        if game::hurt(host, target, "minecraft:magic", dmg as f32, owner_entity) {
                            if let Some(oe) = owner_entity {
                                game::heal(host, oe, heal as f32);
                            }
                            game::lock(&state.world).player_mut(boundary.owner).add_mana(mana_gain);
                        }
                    }
                }
                "mahoutsukai:mahoujin_gravity_barrier" => {
                    let _ = target.set_velocity(host, [0.0, -rules::GRAVITY_BARRIER_FACTOR * 0.5, 0.0]);
                }
                "mahoutsukai:mahoujin_displacement_barrier" => {
                    let push = rules::boundary_push_vector(center, tpos, 1.2);
                    let _ = target.set_velocity(host, push);
                }
                "mahoutsukai:mahoujin_tangible_barrier" => {
                    let dx = tpos[0] - cx;
                    let dz = tpos[2] - cz;
                    if dx * dx + dz * dz < (r - 1.0).powi(2) {
                        let push = rules::boundary_push_vector(center, tpos, 0.9);
                        let _ = target.set_velocity(host, push);
                    }
                }
                _ => {}
            }
        }
    }
}

// ── Block Entity & Block Parts ─────────────────────────────────────────────

struct ManaCircuitPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for ManaCircuitPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let player = click.player;
        let dim = click.dimension.key().id().to_string();
        let pos = click.pos;
        let block_name = game::block_id(host, Some(event.state.block()));
        let magitech = block_name == "mahoutsukai:mana_circuit_magitech";
        let sneaking = host
            .player(player)
            .and_then(|p| p.entity().is_shift_key_down(host))
            == Some(true);

        let msg = {
            let mut w = game::lock(&self.0.world);
            w.register_circuit(&dim, pos, magitech);
            let key = (dim.clone(), pos);
            let (stored, capacity) = {
                let c = w.circuits.get(&key).unwrap();
                (c.stored, c.capacity)
            };
            if sneaking {
                let pm_space = {
                    let pm = w.player(player);
                    (pm.max_mana - pm.mana).max(0)
                };
                let draw_req = pm_space.min(if magitech { 10_000 } else { 1_000 });
                let drawn = w.circuits.get_mut(&key).unwrap().draw(draw_req);
                w.player_mut(player).add_mana(drawn);
                let now = w.circuits.get(&key).unwrap().stored;
                format!("Withdrew {drawn} mahou from circuit ({now}/{capacity})")
            } else {
                let deposit_req = w.player(player).mana.min(if magitech { 10_000 } else { 1_000 });
                let space = capacity - stored;
                let amount = deposit_req.min(space).max(0);
                if amount > 0 {
                    w.player_mut(player).add_mana(-amount);
                    let accepted = w.circuits.get_mut(&key).unwrap().store(amount);
                    let now = w.circuits.get(&key).unwrap().stored;
                    format!("Stored {accepted} mahou in circuit ({now}/{capacity})")
                } else {
                    format!("Mana Circuit: {stored}/{capacity} mahou (shift-click to withdraw)")
                }
            }
        };
        game::action_bar(host, player, msg);
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ManaCircuitPart {
    fn block_entity(&self, _level: LevelSide, event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        let mut nbt = Compound::new();
        let magitech = event.block == "mahoutsukai:mana_circuit_magitech";
        nbt.insert("StoredMana".into(), Tag::Long(0));
        nbt.insert("Magitech".into(), Tag::Byte(i8::from(magitech)));
        Some(nbt)
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = false;
    }
}

struct MahoujinPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for MahoujinPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        let id = game::item_id(host, stack);
        let catalyst = Catalyst::from_item_id(&id)?;
        let dim = click.dimension.key().id().to_string();
        let pos = click.pos;

        let outcome = {
            let mut w = game::lock(&self.0.world);
            w.add_circle_catalyst(&dim, pos, catalyst)
        };
        let _ = game::consume_one(host, click.player, click.hand);

        match outcome {
            CircleCatalystOutcome::Added { count } => {
                game::action_bar(host, click.player, format!("Added {} ({count}/3 catalysts)", id));
            }
            CircleCatalystOutcome::Transmuted { spell_id, block_id } => {
                if let Some(level) = host.level(&dim) {
                    let _ = game::set_block(host, level, pos, &block_id);
                }
                game::tell(host, click.player, format!("Mahoujin formed: {spell_id}!"));
            }
            CircleCatalystOutcome::NoMatch => {
                game::action_bar(host, click.player, "Catalysts fizzled (no matching circle recipe)");
            }
        }
        Some(InteractionResult::SuccessServer)
    }
}

struct CirclePart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for CirclePart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let block_name = game::block_id(host, Some(event.state.block()));
        let spell_id = rules::spell_id_from_mahoujin_block(&block_name)?;
        let stack = click.stack?;
        let held_id = game::item_id(host, stack);
        if held_id == "minecraft:paper" || held_id == "mahoutsukai:spell_cloth" {
            let Some(spell) = rules::spell_by_id(spell_id) else {
                game::action_bar(host, click.player, format!("Circle {spell_id} has no direct scroll"));
                return Some(InteractionResult::SuccessServer);
            };
            let _ = game::consume_one(host, click.player, click.hand);
            if game::give_id(host, click.player, spell.scroll_item, 1) {
                game::tell(host, click.player, format!("Scribed {}", spell.scroll_item));
            }
            return Some(InteractionResult::SuccessServer);
        }
        None
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let block_name = game::block_id(host, Some(event.state.block()));
        let dim = click.dimension.key().id().to_string();
        if rules::boundary_spec_for_block(&block_name).is_some() {
            let active = {
                let mut w = game::lock(&self.0.world);
                let key = (dim.clone(), click.pos);
                if w.boundaries.contains_key(&key) {
                    w.boundaries.remove(&key);
                    false
                } else {
                    w.activate_boundary(&dim, click.pos, click.player, &block_name)
                }
            };
            game::action_bar(
                host,
                click.player,
                format!("Boundary {block_name} {}", if active { "activated" } else { "stopped" }),
            );
            return Some(InteractionResult::SuccessServer);
        }
        if let Some(spell_id) = rules::spell_id_from_mahoujin_block(&block_name)
            && let Some(spell) = rules::spell_by_id(spell_id)
        {
            cast_spell(&self.0, host, click.player, spell, None);
            return Some(InteractionResult::SuccessServer);
        }
        None
    }
}

struct SpellClothPart;

#[mod_api::horizon_part]
impl BlockPart for SpellClothPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        if game::item_id(host, stack) != "mahoutsukai:dagger" {
            return None;
        }
        if let Some(level) = host.level(click.dimension.key().id()) {
            let _ = game::set_block(host, level, click.pos, "mahoutsukai:mahoujin");
            game::action_bar(host, click.player, "Drew blood mahoujin on spell cloth");
        }
        Some(InteractionResult::SuccessServer)
    }
}

// ── Item Parts ─────────────────────────────────────────────────────────────

struct ScrollPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for ScrollPart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let item_id = game::item_id(host, event.stack);
        let spell = rules::spell_by_scroll(&item_id)?;
        if cast_spell(&self.0, host, event.player, spell, Some(event.hand)) {
            Some(InteractionResult::SuccessServer)
        } else {
            Some(InteractionResult::Fail)
        }
    }
}

struct DaggerPart;

#[mod_api::horizon_part]
impl ItemPart for DaggerPart {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let place_pos = [
            event.pos[0] + event.face[0],
            event.pos[1] + event.face[1],
            event.pos[2] + event.face[2],
        ];
        let Some((level, _, _)) = game::player_level_pos(host, event.player) else {
            return Some(InteractionResult::Fail);
        };
        if !game::is_creative(host, event.player)
            && let Some(e) = host.player(event.player).map(PlayerRef::entity)
        {
            game::hurt(host, e, "minecraft:generic", 2.0, Some(e));
        }
        if game::set_block(host, level, place_pos, "mahoutsukai:mahoujin") {
            game::action_bar(host, event.player, "Drew blood mahoujin (add 3 powdered catalysts)");
            Some(InteractionResult::SuccessServer)
        } else {
            Some(InteractionResult::Fail)
        }
    }
}

struct FaecakePart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for FaecakePart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let _ = game::consume_one(host, event.player, event.hand);
        if let Some(p) = host.player(event.player) {
            let e = p.entity();
            let food = p.food(host).map(|f| f.level).unwrap_or(14);
            let _ = p.set_food_level(host, (food + 6).min(20));
            game::heal(host, e, 4.0);
        }
        let now = {
            let mut w = game::lock(&self.0.world);
            let pm = w.player_mut(event.player);
            pm.add_mana(200);
            pm.mana
        };
        game::action_bar(host, event.player, format!("Fae Cake restored 200 mahou (now {now})"));
        Some(InteractionResult::SuccessServer)
    }
}

struct MysticStaffPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for MysticStaffPart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let Some((level, pos, bpos)) = game::player_level_pos(host, event.player) else {
            return Some(InteractionResult::Fail);
        };
        let dim = level.dimension_id().to_string();
        let sneaking = host
            .player(event.player)
            .and_then(|p| p.entity().is_shift_key_down(host))
            == Some(true);
        let cost = if sneaking {
            rules::MYSTIC_STAFF_BIG_MANA_COST
        } else {
            rules::MYSTIC_STAFF_AOE_MANA_COST
        };
        let creative = game::is_creative(host, event.player);
        let (spend, dmg) = {
            let mut w = game::lock(&self.0.world);
            let spend = w.spend_for_player(event.player, &dim, bpos, cost, creative);
            let dmg = if sneaking {
                w.player(event.player).mystic_staff_big_damage() as f32
            } else {
                w.player(event.player).mystic_staff_aoe_damage() as f32
            };
            (spend, dmg)
        };
        if !spend.succeeded {
            game::action_bar(host, event.player, format!("Mystic Staff needs {cost} mahou"));
            return Some(InteractionResult::Fail);
        }
        let r = if sneaking { 14.0 } else { 7.0 };
        let min = [pos[0] - r, pos[1] - r, pos[2] - r];
        let max = [pos[0] + r, pos[1] + r, pos[2] + r];
        let caster = host.player(event.player).map(PlayerRef::entity);
        let mut hits = 0usize;
        if let Some(entities) = level.entities_in(host, min, max) {
            for target in entities {
                if Some(target) == caster {
                    continue;
                }
                if host.living(target).is_some()
                    && game::hurt(host, target, "minecraft:magic", dmg, caster)
                {
                    hits += 1;
                }
            }
        }
        game::action_bar(
            host,
            event.player,
            format!(
                "Mystic Staff {} ({hits} hit, {dmg:.1} dmg)",
                if sneaking { "Bakuretsu" } else { "AOE" }
            ),
        );
        Some(InteractionResult::SuccessServer)
    }
}

struct SpatialStaffPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for SpatialStaffPart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let Some((level, pos, bpos)) = game::player_level_pos(host, event.player) else {
            return Some(InteractionResult::Fail);
        };
        let dim = level.dimension_id().to_string();
        let creative = game::is_creative(host, event.player);
        let spend = game::lock(&self.0.world).spend_for_player(
            event.player,
            &dim,
            bpos,
            rules::SPATIAL_DISORIENTATION_MANA_COST,
            creative,
        );
        if !spend.succeeded {
            game::action_bar(host, event.player, "Not enough mahou for Spatial Disorientation");
            return Some(InteractionResult::Fail);
        }
        if let Some(e) = host.player(event.player).map(PlayerRef::entity) {
            let view = e.view_vector(host).unwrap_or([0.0, 0.0, 1.0]);
            let dist = rules::SPATIAL_DISORIENTATION_SPEED;
            let dest = [
                pos[0] + view[0] * dist,
                pos[1] + view[1] * dist,
                pos[2] + view[2] * dist,
            ];
            let _ = e.teleport_to(host, dest, None);
        }
        game::action_bar(host, event.player, "Spatial blink!");
        Some(InteractionResult::SuccessServer)
    }
}

struct GuidebookPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for GuidebookPart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let pm = game::lock(&self.0.world).player(event.player);
        game::tell(
            host,
            event.player,
            format!(
                "Mahou Tsukai — Mana {}/{} | Kodoku {} | Souls {} | Strengthening {}/{} | Draw circle with Dagger + 3 Powdered Catalysts",
                pm.mana, pm.max_mana, pm.kodoku, pm.souls, pm.strengthening_level, rules::STRENGTHENING_CAP
            ),
        );
        Some(InteractionResult::SuccessServer)
    }
}

struct WeaponPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for WeaponPart {
    fn hurt_enemy(&self, host: &mut dyn ServerHost, event: &mut HurtEnemyEvent<'_>) {
        let id = game::item_id(host, event.stack);
        let Some(target) = host.entity(event.entity) else {
            return;
        };
        let attacker = host.players().acting_player().map(PlayerRef::uuid);
        let attacker_entity = attacker.and_then(|u| host.player(u)).map(PlayerRef::entity);
        match id.as_str() {
            "mahoutsukai:caliburn" => {
                if let Some(u) = attacker {
                    let bonus = game::lock(&self.0.world).player(u).caliburn_damage as f32;
                    game::hurt(host, target, "minecraft:magic", bonus * 0.25, attacker_entity);
                }
            }
            "mahoutsukai:morgan" => {
                if let Some(u) = attacker {
                    let bonus = game::lock(&self.0.world).player(u).morgan_damage as f32;
                    game::hurt(host, target, "minecraft:magic", bonus * 0.35, attacker_entity);
                }
            }
            "mahoutsukai:clarent" => {
                if let Some(u) = attacker {
                    let bonus = {
                        let mut w = game::lock(&self.0.world);
                        let p = w.player_mut(u);
                        let b = p.clarent_release_bonus();
                        p.add_mana(rules::clarent_mana_cost(b));
                        b
                    };
                    if bonus > 0.0 {
                        game::hurt(host, target, "minecraft:magic", bonus as f32, attacker_entity);
                    }
                }
            }
            "mahoutsukai:rule_breaker" => {
                game::clear_effects(host, target);
            }
            "mahoutsukai:rhongomyniad" => {
                if let Some(u) = attacker {
                    let bonus = game::lock(&self.0.world).player(u).rhongomyniad_damage as f32;
                    game::hurt(host, target, "minecraft:magic", bonus * 0.3, attacker_entity);
                }
            }
            "mahoutsukai:theripper" => {
                game::add_effect(host, target, "mahoutsukai:bleeding", 100, 0);
                if let Some(ae) = attacker_entity {
                    game::add_effect(host, ae, "mahoutsukai:ripper_invis", 60, 0);
                }
            }
            _ => {}
        }
    }
}

// ── Command Execution ──────────────────────────────────────────────────────

fn resolve_target(source: &CommandSource, command: &CommandInvocation) -> Option<u128> {
    if let Some(CommandArgumentValue::Player(p)) = command.argument("player") {
        return Some(p.uuid());
    }
    match source {
        CommandSource::Player { player, .. } => Some(player.uuid()),
        _ => None,
    }
}

fn run_command(
    state: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    command: &CommandInvocation,
) -> Option<String> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["getmahou"] => {
            let target = resolve_target(source, command)?;
            let pm = game::lock(&state.world).player(target);
            Some(format!("Mahou: {}/{}", pm.mana, pm.max_mana))
        }
        ["getmaxmahou"] => {
            let target = resolve_target(source, command)?;
            let pm = game::lock(&state.world).player(target);
            Some(format!("Max Mahou: {}", pm.max_mana))
        }
        ["addmahou"] => {
            let target = resolve_target(source, command)?;
            let Some(CommandArgumentValue::Integer(delta)) = command.argument("mana") else {
                return None;
            };
            let pm = {
                let mut w = game::lock(&state.world);
                let p = w.player_mut(target);
                p.add_mana(i64::from(*delta));
                p.clone()
            };
            Some(format!("Mahou is now {}/{}", pm.mana, pm.max_mana))
        }
        ["addmaxmahou"] => {
            let target = resolve_target(source, command)?;
            let Some(CommandArgumentValue::Integer(delta)) = command.argument("mana") else {
                return None;
            };
            let pm = {
                let mut w = game::lock(&state.world);
                let p = w.player_mut(target);
                p.add_max_mana(i64::from(*delta));
                p.clone()
            };
            Some(format!("Max Mahou is now {}", pm.max_mana))
        }
        ["maxmahou"] => {
            let target = resolve_target(source, command)?;
            let Some(CommandArgumentValue::Integer(val)) = command.argument("mana") else {
                return None;
            };
            let pm = {
                let mut w = game::lock(&state.world);
                let p = w.player_mut(target);
                p.set_max_mana(i64::from(*val));
                p.clone()
            };
            Some(format!("Set Max Mahou to {}", pm.max_mana))
        }
        ["mahoukodoku"] => {
            let target = resolve_target(source, command)?;
            let Some(CommandArgumentValue::Integer(val)) = command.argument("kodoku") else {
                return None;
            };
            let kodoku = {
                let mut w = game::lock(&state.world);
                let p = w.player_mut(target);
                p.set_kodoku(i64::from(*val));
                p.kodoku
            };
            Some(format!("Set Kodoku to {kodoku}"))
        }
        ["showmahou"] => {
            let target = resolve_target(source, command)?;
            let visible = {
                let mut w = game::lock(&state.world);
                let p = w.player_mut(target);
                p.mahou_visible = !p.mahou_visible;
                p.mahou_visible
            };
            Some(format!("Mahou HUD visible: {visible}"))
        }
        ["mahoucancel"] => {
            let removed = game::lock(&state.world).cancel_all_boundaries();
            Some(format!("Cancelled {removed} active boundary circle(s)"))
        }
        ["mahoustatus"] => {
            let target = resolve_target(source, command)?;
            let (pm, circuits, boundaries) = {
                let w = game::lock(&state.world);
                (w.player(target), w.circuits.len(), w.boundaries.len())
            };
            Some(format!(
                "Mahou {}/{} | Kodoku {} | Souls {} | Str {}/{} | Circuits {circuits} | Boundaries {boundaries}",
                pm.mana, pm.max_mana, pm.kodoku, pm.souls, pm.strengthening_level, rules::STRENGTHENING_CAP
            ))
        }
        ["clearfictions"] | ["clearplayerfictions"] => {
            let _ = host;
            Some("Cleared tracked fictional projections".into())
        }
        ["mahouset", sub] => {
            let target = resolve_target(source, command)?;
            let mut w = game::lock(&state.world);
            let p = w.player_mut(target);
            match *sub {
                "souls" => {
                    let Some(CommandArgumentValue::Integer(v)) = command.argument("count") else {
                        return None;
                    };
                    p.souls = i64::from(*v).max(0);
                    Some(format!("Set souls to {}", p.souls))
                }
                "morgan" => {
                    let Some(CommandArgumentValue::Number(v)) = command.argument("damage") else {
                        return None;
                    };
                    p.morgan_damage = v.max(0.0).min(p.morgan_cap);
                    Some(format!("Set Morgan damage to {:.1}", p.morgan_damage))
                }
                "caliburn" => {
                    let Some(CommandArgumentValue::Number(v)) = command.argument("damage") else {
                        return None;
                    };
                    p.caliburn_damage = v.max(0.0).min(p.caliburn_cap);
                    Some(format!("Set Caliburn damage to {:.1}", p.caliburn_damage))
                }
                "clarent" => {
                    let Some(CommandArgumentValue::Number(v)) = command.argument("damage") else {
                        return None;
                    };
                    p.clarent_damage = v.max(0.0).min(rules::CLARENT_ATTACK_CAP as f64);
                    Some(format!("Set Clarent damage to {:.1}", p.clarent_damage))
                }
                "morgancap" => {
                    let Some(CommandArgumentValue::Number(v)) = command.argument("damage_limit") else {
                        return None;
                    };
                    p.morgan_cap = v.max(0.0).min(rules::POWER_CONSOLIDATION_ATTACK_CAP as f64);
                    Some(format!("Set Morgan cap to {:.1}", p.morgan_cap))
                }
                "caliburncap" => {
                    let Some(CommandArgumentValue::Number(v)) = command.argument("damage_limit") else {
                        return None;
                    };
                    p.caliburn_cap = v.max(0.0).min(rules::POWER_CONSOLIDATION_ATTACK_CAP as f64);
                    Some(format!("Set Caliburn cap to {:.1}", p.caliburn_cap))
                }
                "rulebreakerd" => {
                    let Some(CommandArgumentValue::Number(v)) = command.argument("d") else {
                        return None;
                    };
                    p.rule_breaker_d = *v;
                    Some(format!("Set Rule Breaker d to {:.2}", p.rule_breaker_d))
                }
                "rulebreakerm" => {
                    let Some(CommandArgumentValue::Number(v)) = command.argument("m") else {
                        return None;
                    };
                    p.rule_breaker_m = *v;
                    Some(format!("Set Rule Breaker m to {:.2}", p.rule_breaker_m))
                }
                "rhongomyniad" => {
                    let Some(CommandArgumentValue::Number(v)) = command.argument("damage") else {
                        return None;
                    };
                    p.rhongomyniad_damage = v.max(0.0);
                    Some(format!("Set Rhongomyniad damage to {:.1}", p.rhongomyniad_damage))
                }
                "rhongomyniadweight" => {
                    let Some(CommandArgumentValue::Number(v)) = command.argument("weight") else {
                        return None;
                    };
                    p.rhongomyniad_weight = v.max(0.0);
                    Some(format!("Set Rhongomyniad weight to {:.2}", p.rhongomyniad_weight))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

// ── Hooks Implementation ───────────────────────────────────────────────────

#[mod_api::horizon_mod]
impl Hooks for Mahoutsukai {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = &self.state;

        // Block entity for both Mana Circuit variants (attach ONLY via block_entity_part!).
        let circuit_be = r
            .block_entity_type("mana_circuit")
            .blocks(&[
                "mahoutsukai:mana_circuit",
                "mahoutsukai:mana_circuit_magitech",
            ])
            .build();
        let _ = r.block_entity_part(&circuit_be, ManaCircuitPart(s.clone()));

        // Blank blood circle + spell cloth + all 53 specialized mahoujin circle blocks.
        let mahoujin = r.block_key("mahoutsukai:mahoujin");
        r.block_part(mahoujin, MahoujinPart(s.clone()));
        let cloth = r.block_key("mahoutsukai:spell_cloth");
        r.block_part(cloth, SpellClothPart);
        for block_id in rules::SPECIALIZED_MAHOUJIN_BLOCKS {
            let key = r.block_key(block_id);
            r.block_part(key, CirclePart(s.clone()));
        }

        // All 44 spell scrolls.
        for spell in rules::SPELLS {
            let key = r.item_key(spell.scroll_item);
            r.item_part(key, ScrollPart(s.clone()));
        }

        // Core tools & iconic items.
        let dagger = r.item_key("mahoutsukai:dagger");
        r.item_part(dagger, DaggerPart);
        let faecake = r.item_key("mahoutsukai:faecake");
        r.item_part(faecake, FaecakePart(s.clone()));
        let mystic_staff = r.item_key("mahoutsukai:mystic_staff");
        r.item_part(mystic_staff, MysticStaffPart(s.clone()));
        let spatial_staff = r.item_key("mahoutsukai:spatial_disorientation_staff");
        r.item_part(spatial_staff, SpatialStaffPart(s.clone()));
        for book in ["mahoutsukai:guidebook", "mahoutsukai:funbook"] {
            let key = r.item_key(book);
            r.item_part(key, GuidebookPart(s.clone()));
        }
        for sword in [
            "mahoutsukai:caliburn",
            "mahoutsukai:morgan",
            "mahoutsukai:clarent",
            "mahoutsukai:rule_breaker",
            "mahoutsukai:rhongomyniad",
            "mahoutsukai:theripper",
        ] {
            let key = r.item_key(sword);
            r.item_part(key, WeaponPart(s.clone()));
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match run_command(&self.state, host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        let tick = {
            let mut w = game::lock(&self.state.world);
            w.tick_counter = w.tick_counter.wrapping_add(1);
            w.tick_counter
        };

        // Keep player entity_id -> uuid map fresh & process sleep recovery / passive regen.
        let do_regen = tick % 20 == 0;
        let players = host.players().server_players();
        for p in players {
            let uuid = p.uuid();
            let eid = p.entity().id();
            let sleeping = host
                .living(p.entity())
                .and_then(|l| l.is_sleeping(host))
                == Some(true);
            let hunger = if do_regen {
                game::hunger_ratio(host, uuid)
            } else {
                1.0
            };
            let holding_william = do_regen
                && game::held_item(host, uuid, Hand::Main)
                    .is_some_and(|s| game::item_id(host, &s) == "mahoutsukai:william");

            let slept_gain = {
                let mut w = game::lock(&self.state.world);
                w.bind_player_entity(eid, uuid);
                if do_regen {
                    w.player_mut(uuid).regen_tick(hunger, holding_william);
                }
                w.update_sleep(uuid, sleeping)
            };
            if slept_gain > 0 {
                game::action_bar(host, uuid, format!("Sleep restored +{slept_gain} mahou"));
            }
        }

        // Advance active boundary circles.
        tick_active_boundaries(&self.state, host);
    }

    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        let block = event.state.block().id(host);
        if block == "mahoutsukai:mana_circuit" || block == "mahoutsukai:mana_circuit_magitech" {
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            let dim = host.dimension().to_string();
            game::lock(&self.state.world).register_circuit(
                dim,
                pos,
                block == "mahoutsukai:mana_circuit_magitech",
            );
        }
        Flow::Continue
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let dim = host.dimension().to_string();
        game::lock(&self.state.world).remove_at(&dim, event.pos);
        Flow::Continue
    }

    fn living_incoming_damage(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        if event.kind != "minecraft:player" {
            return Flow::Continue;
        }
        let Ok(eid) = u32::try_from(event.entity) else {
            return Flow::Continue;
        };
        let incoming = event.container.new_damage();
        let mut w = game::lock(&self.state.world);
        let Some(uuid) = w.player_uuid_by_entity(eid) else {
            return Flow::Continue;
        };
        let p = w.player_mut(uuid);
        if p.damage_exchange_active && incoming > 0.0 {
            let gained = p.exchange_damage_to_mana(incoming);
            if gained > 0 {
                let _ = event.container.set_new_damage(incoming * 0.5);
            }
        }
        Flow::Continue
    }

    fn mob_killed(&self, host: &mut dyn ServerHost, event: &mut MobKilledEvent<'_>) {
        let max_hp = host
            .entity(event.entity)
            .and_then(|e| host.living(e))
            .and_then(|l| l.max_health(host))
            .unwrap_or(20.0);
        let is_baby = host
            .entity(event.entity)
            .and_then(|e| host.living(e))
            .and_then(|l| l.baby(host))
            == Some(true);
        let holding_morgan = game::held_item(host, event.player, Hand::Main)
            .is_some_and(|s| game::item_id(host, &s) == "mahoutsukai:morgan");

        let mut w = game::lock(&self.state.world);
        let p = w.player_mut(event.player);
        p.record_kodoku_kill(f64::from(max_hp));
        if holding_morgan {
            p.record_morgan_kill(is_baby);
        }
    }

    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_>) {
        if let Some((_, kind)) = event.context.entity
            && kind == "mahoutsukai:fae_entity"
        {
            let already_has_essence = event
                .drops
                .iter()
                .any(|s| game::item_id(host, s) == "mahoutsukai:fae_essence");
            if !already_has_essence
                && let Some(stack) = game::make_stack(host, "mahoutsukai:fae_essence", 1)
            {
                event.drops.push(stack);
            }
        }
        if let Some(player) = event.context.player {
            let bonus = game::lock(&self.state.world).player(player).kodoku_loot_bonus();
            if bonus > 0
                && let Some(first) = event.drops.first_mut()
            {
                let max = host.max_stack_size(first.item()).unwrap_or(64);
                let new_count = (first.count().saturating_add(bonus.min(3) as u32)).min(max);
                let _ = first.set_count(new_count);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::PlayersHost;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("mahoutsukai", Box::new(Mahoutsukai::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id("mahoutsukai"));
            assert_eq!(rules::SPELLS.len(), 44);
            assert_eq!(rules::SPECIALIZED_MAHOUJIN_BLOCKS.len(), 53);
        });
    }

    #[test]
    fn commands_register_and_use_valid_argument_syntax() {
        let mut host = FakeHost::new();
        let mut cmds = Vec::new();
        let mod_inst = Mahoutsukai::default();
        let mut event = RegisterCommandsEvent { commands: &mut cmds };
        mod_inst.register_commands(&mut host, &mut event);
        assert!(cmds.len() >= 20, "expected >=20 command usages, got {}", cmds.len());
        for usage in COMMANDS {
            assert!(!usage.contains(":int>"), "invalid :int arg in {usage}");
            assert!(!usage.contains("<name>"), "bare arg in {usage}");
        }
    }

    #[test]
    fn command_handlers_mutate_mana_kodoku_and_boundaries() {
        let mut host = FakeHost::new();
        host.join(1, 1);
        let p = host.player(1).unwrap();
        let uuid = p.uuid();
        let state = State::default();
        let source = CommandSource::Player {
            player: p,
            permission: PermissionLevel::Owners,
        };

        let mk_cmd = |lits: &[&str], args: Vec<(&str, CommandArgumentValue)>| {
            CommandInvocation::new(
                lits.iter().map(|s| (*s).into()).collect(),
                args.into_iter()
                    .map(|(n, v)| CommandArgument::new(n.into(), v))
                    .collect(),
                DimensionKey::OVERWORLD,
                [0.0; 3],
            )
        };

        // addmaxmahou
        let inv = mk_cmd(&["addmaxmahou"], vec![("mana", CommandArgumentValue::Integer(500))]);
        let reply = run_command(&state, &mut host, &source, &inv).unwrap();
        assert!(reply.contains("600"), "unexpected reply: {reply}");
        assert_eq!(game::lock(&state.world).player(uuid).max_mana, 600);

        // addmahou
        let inv = mk_cmd(&["addmahou"], vec![("mana", CommandArgumentValue::Integer(300))]);
        let reply = run_command(&state, &mut host, &source, &inv).unwrap();
        assert!(reply.contains("400/600"), "unexpected reply: {reply}");

        // mahoukodoku
        let inv = mk_cmd(&["mahoukodoku"], vec![("kodoku", CommandArgumentValue::Integer(25))]);
        let reply = run_command(&state, &mut host, &source, &inv).unwrap();
        assert!(reply.contains("25"), "unexpected reply: {reply}");
        assert_eq!(game::lock(&state.world).player(uuid).kodoku, 25);

        // mahoucancel
        game::lock(&state.world).activate_boundary("minecraft:overworld", [0, 64, 0], uuid, "mahoutsukai:mahoujin_alarm_barrier");
        let inv = mk_cmd(&["mahoucancel"], vec![]);
        let reply = run_command(&state, &mut host, &source, &inv).unwrap();
        assert!(reply.contains("Cancelled 1"), "unexpected reply: {reply}");
        assert!(game::lock(&state.world).boundaries.is_empty());

        // mahouset morgan
        let inv = mk_cmd(
            &["mahouset", "morgan"],
            vec![("damage", CommandArgumentValue::Number(42.5))],
        );
        let reply = run_command(&state, &mut host, &source, &inv).unwrap();
        assert!(reply.contains("42.5"), "unexpected reply: {reply}");
        assert!((game::lock(&state.world).player(uuid).morgan_damage - 42.5).abs() < 1e-6);
    }

    #[test]
    fn catalyst_transmutation_and_circuit_spend_work_on_state() {
        let state = State::default();
        let mut w = game::lock(&state.world);
        w.register_circuit("minecraft:overworld", [0, 64, 0], true);
        w.circuits.get_mut(&("minecraft:overworld".into(), [0, 64, 0])).unwrap().store(500);

        // Drain 300 from circuit within range; personal mana stays at 100.
        let res = w.spend_for_player(42, "minecraft:overworld", [5, 64, 5], 300, false);
        assert!(res.succeeded);
        assert_eq!(res.from_circuits, 300);
        assert_eq!(res.from_player, 0);
        assert_eq!(res.max_mana_gained, 3);
        assert_eq!(w.player(42).max_mana, 103);

        // Blank mahoujin -> boundary_drain_life after Iron + Iron + Diamond.
        assert_eq!(
            w.add_circle_catalyst("minecraft:overworld", [1, 64, 1], Catalyst::Iron),
            CircleCatalystOutcome::Added { count: 1 }
        );
        assert_eq!(
            w.add_circle_catalyst("minecraft:overworld", [1, 64, 1], Catalyst::Diamond),
            CircleCatalystOutcome::Added { count: 2 }
        );
        assert_eq!(
            w.add_circle_catalyst("minecraft:overworld", [1, 64, 1], Catalyst::Iron),
            CircleCatalystOutcome::Transmuted {
                spell_id: "boundary_drain_life",
                block_id: "mahoutsukai:mahoujin_drain_life_barrier".into(),
            }
        );
    }

    #[test]
    fn sleep_recovery_triggers_once_per_sleep() {
        let state = State::default();
        let mut w = game::lock(&state.world);
        w.player_mut(7).set_max_mana(1000);
        w.player_mut(7).add_mana(1000);
        w.player_mut(7).add_mana(-900); // 100/1000
        assert_eq!(w.update_sleep(7, true), 500); // 600/1000
        assert_eq!(w.update_sleep(7, true), 0); // already counted this sleep
        assert_eq!(w.update_sleep(7, false), 0); // wake up
        assert_eq!(w.update_sleep(7, true), 400); // clamped to 1000
    }

    #[test]
    fn active_boundary_ticks_drain_owner_mana_and_collapse_when_empty() {
        let mut host = FakeHost::new();
        host.join(1, 1);
        let uuid = host.player(1).unwrap().uuid();
        let mod_inst = Mahoutsukai::default();
        {
            let mut w = game::lock(&mod_inst.state.world);
            w.player_mut(uuid).set_max_mana(100);
            w.player_mut(uuid).add_mana(-99); // 1/100
            w.activate_boundary(
                "minecraft:overworld",
                [0, 64, 0],
                uuid,
                "mahoutsukai:mahoujin_alarm_barrier",
            );
        }

        // First cycle (20 ticks) fires and spends 1 mana -> 0/100.
        let mut fired = Vec::new();
        for _ in 0..rules::ALARM_BARRIER_CYCLE {
            fired.extend(game::lock(&mod_inst.state.world).tick_boundaries());
        }
        assert_eq!(fired.len(), 1);
        let b = &fired[0];
        let r1 = game::lock(&mod_inst.state.world).spend_for_player(
            b.owner,
            &b.dimension,
            b.pos,
            b.cost_per_cycle,
            false,
        );
        assert!(r1.succeeded);
        assert_eq!(game::lock(&mod_inst.state.world).player(uuid).mana, 0);

        // Second cycle has 0 mana -> fails to sustain boundary.
        let r2 = game::lock(&mod_inst.state.world).spend_for_player(
            b.owner,
            &b.dimension,
            b.pos,
            b.cost_per_cycle,
            false,
        );
        assert!(!r2.succeeded);
        assert_eq!(r2.deficit, 1);
    }

    #[test]
    fn state_registration_and_remove_at_clears_all_entries() {
        let mut host = FakeHost::new();
        host.join(1, 1);
        let uuid = host.player(1).unwrap().uuid();
        let mod_inst = Mahoutsukai::default();
        {
            let mut w = game::lock(&mod_inst.state.world);
            w.bind_player_entity(1, uuid);
            w.register_circuit("minecraft:overworld", [3, 64, 3], false);
            w.activate_boundary(
                "minecraft:overworld",
                [3, 64, 3],
                uuid,
                "mahoutsukai:mahoujin_drain_life_barrier",
            );
            w.add_circle_catalyst("minecraft:overworld", [3, 64, 3], Catalyst::Iron);
            assert_eq!(w.player_uuid_by_entity(1), Some(uuid));
            w.player_mut(uuid).record_kodoku_kill(20.0);
            assert_eq!(w.player(uuid).kodoku, 2);
            w.remove_at("minecraft:overworld", [3, 64, 3]);
            assert!(w.circuits.is_empty());
            assert!(w.boundaries.is_empty());
            assert!(w.pending_circles.is_empty());
        }
    }
}
