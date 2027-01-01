//! Horizon native port of MmmMmmMmmMmm (`dummmmmmy`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic/`).
//! Horizon host glue and `Hooks`/`EntityPart` wiring live in `game.rs` and here.

pub mod rules;
mod game;

use mod_api::*;
use rules::{
    apply_config_setting, armor_slot_for_item, can_be_scared_by_scarecrow, clicked_slot,
    damage_number_recipients, damage_type_color, format_config_summary, format_damage_number,
    format_decimal, freeze_damage_amount, healing_number_recipients, is_axe_item, is_banner_item,
    is_shears_item, is_shield_item, is_wither_boss_entity, is_within_radius,
    parse_custom_max_health, should_cancel_durability, snap_dummy_yaw, DummyConfig, DummyMobType,
    DummySlot, DummyState, NumberDisplayMode, NumberRecipients, DPS_BROADCAST_RADIUS,
    DUMMY_ENTITY_ID, DUMMY_ITEM_ID, SCARECROW_SPAWN_BLOCK_RADIUS,
};
use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::sync::{Arc, Mutex};

/// Pending damage event captured in `living_damage_post` (`LevelRandomHost`) and
/// flushed on `server_tick` (`ServerHost`).
#[derive(Clone, Debug)]
struct PendingHit {
    entity_id: u32,
    kind: String,
    damage: f32,
    damage_type: String,
    causing_entity: i32,
    crit_mult: Option<f32>,
}

/// Pending heal event captured in `living_heal` (`LoopContext`) and flushed on `server_tick`.
#[derive(Clone, Debug)]
struct PendingHeal {
    entity_id: u32,
    amount: f32,
}

/// Pending sound effect captured inside a `LevelRandomHost` hook and flushed on `server_tick`.
#[derive(Clone, Debug)]
struct PendingSound {
    dimension: String,
    pos: [f64; 3],
    sound: &'static str,
    volume: f32,
    pitch: f32,
}

/// Shared runtime state held by `Dummmmmmy` and its attached parts.
#[derive(Default)]
struct RuntimeState {
    tick: u64,
    config: DummyConfig,
    dummies: BTreeMap<u32, DummyState>,
    pending_hits: VecDeque<PendingHit>,
    pending_heals: VecDeque<PendingHeal>,
    pending_dismantles: VecDeque<(u32, bool)>,
    pending_sounds: VecDeque<PendingSound>,
    pending_crits: BTreeMap<String, f32>,
    /// Tracks recent `last_crit_mult` captured by `critical_hit` for the next dummy hit.
    next_dummy_crit_mult: Option<f32>,
    /// Maps entity id -> player uuid for quick lookup when `causing` entity id arrives.
    player_entity_uuids: BTreeMap<i32, u128>,
    /// Last observed main-hand item id for attacking players (fallback for axe shield disables).
    player_main_hand: BTreeMap<i32, String>,
    /// Entity ids (players OR mobs) currently attacking a dummy with an axe (from `living_incoming_damage`).
    attacker_axes: BTreeSet<i32>,
    /// Last dummy attack per player UUID: `(tick, held_item_id)` for `item_durability_cancel`.
    pending_no_wear: BTreeMap<u128, (u64, String)>,
    /// Entity ids known to be `minecraft:wither` (dismantle dummies with drops on hit).
    wither_entities: BTreeSet<i32>,
    /// Last dimension observed from any entity/player hook.
    last_dimension: Option<String>,
    /// Item keys whose id ends in `_axe` (resolved once on the first server tick).
    axe_keys: HashSet<ItemKey>,
    axe_keys_ready: bool,
}

impl RuntimeState {
    fn ensure_dummy(&mut self, entity_id: u32, dimension: &str, pos: [f64; 3], max_hp: f32) -> &mut DummyState {
        let entry = self
            .dummies
            .entry(entity_id)
            .or_insert_with(|| DummyState::new(entity_id, dimension, pos, max_hp));
        entry.dimension = dimension.to_string();
        entry.pos = pos;
        entry
    }
}

/// Entity part attached to `dummmmmmy:target_dummy`.
struct DummyEntityPart {
    state: Arc<Mutex<RuntimeState>>,
}

#[mod_api::horizon_part]
impl EntityPart for DummyEntityPart {
    fn general_entity_tick(&self, host: &mut dyn ServerHost, event: &mut GeneralEntityTickEvent<'_>) {
        let entity = event.entity;
        let entity_id = entity.id();
        let pos = entity.position(host).unwrap_or([0.0, 0.0, 0.0]);
        let dim = host.dimension().to_string();
        let (max_hp, head_id, mainhand_id, offhand_id) = {
            let living = host.living(entity);
            let max_hp = living
                .and_then(|l| l.max_health(host))
                .unwrap_or(200.0);
            let head_id = living
                .and_then(|l| l.equipment(host, EquipmentSlot::Head))
                .map(|s| game::stack_item_id(host, &s));
            let mainhand_id = living
                .and_then(|l| l.equipment(host, EquipmentSlot::MainHand))
                .map(|s| game::stack_item_id(host, &s));
            let offhand_id = living
                .and_then(|l| l.equipment(host, EquipmentSlot::OffHand))
                .map(|s| game::stack_item_id(host, &s));
            (max_hp, head_id, mainhand_id, offhand_id)
        };
        let _ = entity.set_no_gravity(host, true);

        let mut rt = self.state.lock().unwrap();
        let d = rt.ensure_dummy(entity_id, &dim, pos, max_hp);
        d.mob_type = head_id
            .as_deref()
            .map(DummyMobType::from_head_item)
            .unwrap_or(DummyMobType::Undefined);
        d.has_shield = mainhand_id.as_deref().is_some_and(is_shield_item);
        if offhand_id.as_deref().is_some_and(is_banner_item) && !d.boss {
            d.boss = true;
        }
    }
}

/// Item part attached to `dummmmmmy:target_dummy` (implements dispenser `SpawnDummyBehavior`).
struct DummyItemPart {
    state: Arc<Mutex<RuntimeState>>,
}

#[mod_api::horizon_part]
impl ItemPart for DummyItemPart {
    fn dispense_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut DispenseItemEvent<'_>,
    ) -> Option<Dispensed> {
        let [dx, dy, dz] = event.facing.normal();
        let target = [event.pos[0] + dx, event.pos[1] + dy, event.pos[2] + dz];
        let spawn_pos = [
            f64::from(target[0]) + 0.5,
            f64::from(target[1]),
            f64::from(target[2]) + 0.5,
        ];
        let yaw = game::dispense_target_yaw(event.facing);
        let custom_name = event.stack.display_name_plain(host);
        let (max_hp, base_name) = {
            let rt = self.state.lock().unwrap();
            let parsed_hp = custom_name.as_deref().and_then(parse_custom_max_health);
            let hp = parsed_hp.unwrap_or(rt.config.boss_health) as f32;
            let name = if parsed_hp.is_some() {
                None
            } else {
                custom_name
            };
            (hp, name)
        };
        let nbt = game::build_dummy_nbt(yaw, max_hp, base_name.as_deref());
        let entity_id = host.summon(event.dimension, DUMMY_ENTITY_ID, spawn_pos, nbt)?;
        if let Some(entity) = host.entity(entity_id) {
            let _ = entity.set_rotation(host, yaw, 0.0);
            let _ = entity.set_head_yaw(host, yaw);
            let _ = entity.set_no_gravity(host, true);
            if let Some(living) = host.living(entity) {
                let _ = living.set_attribute_base(host, "minecraft:max_health", max_hp as f64);
                let _ = living.set_health(host, max_hp);
            }
        }
        {
            let mut rt = self.state.lock().unwrap();
            let mut st = DummyState::new(entity_id, event.dimension, spawn_pos, max_hp);
            st.custom_base_name = base_name;
            rt.dummies.insert(entity_id, st);
        }
        let remainder = if event.stack.count() > 1 {
            let mut next = event.stack.clone();
            let _ = next.set_count(event.stack.count() - 1);
            Some(next)
        } else {
            None
        };
        Some((remainder, 1000))
    }
}

/// Main Horizon mod entry struct.
#[derive(Default)]
pub struct Dummmmmmy {
    state: Arc<Mutex<RuntimeState>>,
}

impl Dummmmmmy {
    fn flush_pending(&self, host: &mut dyn ServerHost) {
        let (hits, heals, dismantles, sounds, cfg, tick) = {
            let mut rt = self.state.lock().unwrap();
            let hits: Vec<_> = rt.pending_hits.drain(..).collect();
            let heals: Vec<_> = rt.pending_heals.drain(..).collect();
            let dismantles: Vec<_> = rt.pending_dismantles.drain(..).collect();
            let sounds: Vec<_> = rt.pending_sounds.drain(..).collect();
            let now = rt.tick;
            rt.pending_no_wear.retain(|_, (t, _)| *t >= now);
            (hits, heals, dismantles, sounds, rt.config.clone(), rt.tick)
        };

        // Play queued sounds captured from `LevelRandomHost` hooks (shield block/break).
        for s in sounds {
            game::play_sound(
                host,
                &s.dimension,
                s.pos,
                s.sound,
                SoundSource::Neutral,
                s.volume,
                s.pitch,
            );
        }

        // Process pending dismantles (void / wither).
        for (entity_id, drop_items) in dismantles {
            self.dismantle_dummy(host, entity_id, drop_items);
        }

        // Process pending hits.
        for hit in hits {
            if hit.kind == DUMMY_ENTITY_ID {
                let outcome = {
                    let mut rt = self.state.lock().unwrap();
                    let attacker_uuid = rt.player_entity_uuids.get(&hit.causing_entity).copied();
                    let Some(dummy) = rt.dummies.get_mut(&hit.entity_id) else {
                        continue;
                    };
                    if let Some(uuid) = attacker_uuid {
                        dummy.track_player(uuid);
                    }
                    let outcome = dummy.record_hit(
                        tick,
                        hit.damage,
                        &hit.damage_type,
                        hit.crit_mult,
                        &cfg,
                    );
                    outcome.map(|o| (o, dummy.dimension.clone(), dummy.pos, dummy.max_health))
                };
                if let Some((outcome, dim, pos, _max_hp)) = outcome {
                    if let Some(entity) = host.entity(hit.entity_id) {
                        if let Some(living) = host.living(entity) {
                            // Keep entity alive at 1.0 HP while boss recharge starts cleanly;
                            // DummyState::current_health tracks 0.0 for boss bar & % readout.
                            let entity_hp = if outcome.started_recharge {
                                1.0
                            } else {
                                outcome.new_health
                            };
                            let _ = living.set_health(host, entity_hp);
                        }
                    }
                    if outcome.xp_to_drop > 0
                        && let Some(level) = host.level(&dim)
                    {
                        let _ = level.award_experience(
                            host,
                            pos[0],
                            pos[1] + 0.5,
                            pos[2],
                            outcome.xp_to_drop,
                        );
                    }
                    if outcome.update_target_block {
                        let below = [pos[0].floor() as i32, pos[1].floor() as i32 - 1, pos[2].floor() as i32];
                        game::set_target_block_power(host, &dim, below, outcome.target_power);
                    }
                    if let Some(keys) = game::keys() {
                        game::spawn_burst_particles(
                            host,
                            &dim,
                            [pos[0], pos[1] + 1.2, pos[2]],
                            if outcome.is_crit {
                                keys.particle_crit
                            } else {
                                keys.particle_damage_indicator
                            },
                            if outcome.is_crit { 6 } else { 3 },
                            [0.25, 0.35, 0.25],
                            0.05,
                            None,
                        );
                    }
                }
            } else {
                // Regular living entity damage number mode (action bar notification to attacker).
                let attacker_uuid = {
                    let rt = self.state.lock().unwrap();
                    rt.player_entity_uuids.get(&hit.causing_entity).copied()
                };
                let recip = damage_number_recipients(cfg.damage_mode, attacker_uuid.is_some());
                if recip != NumberRecipients::None && hit.damage > 0.0 {
                    let text = format_damage_number(
                        hit.damage,
                        cfg.show_hearts,
                        hit.crit_mult,
                        cfg.crit_mode,
                    );
                    let _color = damage_type_color(&hit.damage_type, hit.crit_mult.is_some(), cfg.crit_mode);
                    if let Some(uuid) = attacker_uuid {
                        game::action_bar(host, uuid, format!("-{text}"));
                    }
                }
            }
        }

        // Process pending heals.
        for heal in heals {
            let is_dummy = {
                let mut rt = self.state.lock().unwrap();
                if let Some(dummy) = rt.dummies.get_mut(&heal.entity_id) {
                    let _ = dummy.record_heal(tick, heal.amount, &cfg);
                    true
                } else {
                    false
                }
            };
            if !is_dummy
                && cfg.healing_mode != NumberDisplayMode::None
                && let Some(entity) = host.entity(heal.entity_id)
            {
                let is_player = entity
                    .kind(host)
                    .is_some_and(|k| k.id(host) == "minecraft:player");
                if healing_number_recipients(cfg.healing_mode, is_player)
                    != NumberRecipients::None
                {
                    let text =
                        format_damage_number(-heal.amount, cfg.show_hearts, None, cfg.crit_mode);
                    if let Some(uuid) = entity.known_uuid(host) {
                        game::action_bar(host, uuid, text);
                    } else if cfg.healing_mode == NumberDisplayMode::AllEntities
                        && let Some(pos) = entity.position(host)
                    {
                        let nearby: Vec<u128> = {
                            let rt = self.state.lock().unwrap();
                            rt.player_entity_uuids.values().copied().collect()
                        };
                        for uuid in nearby {
                            if let Some(p) = host.player(uuid)
                                && p.entity()
                                    .position(host)
                                    .is_some_and(|pp| is_within_radius(pp, pos, DPS_BROADCAST_RADIUS))
                            {
                                game::action_bar(host, uuid, text.clone());
                            }
                        }
                    }
                }
            }
        }
    }

    fn dismantle_dummy(&self, host: &mut dyn ServerHost, entity_id: u32, drop_items: bool) {
        let removed = {
            let mut rt = self.state.lock().unwrap();
            rt.dummies.remove(&entity_id)
        };
        let Some(dummy) = removed else {
            if let Some(entity) = host.entity(entity_id) {
                let _ = entity.discard(host);
            }
            game::sync_boss_bar(host, entity_id, "", rules::BossColor::Yellow, false, 0.0, &[]);
            return;
        };

        if let Some(entity) = host.entity(entity_id) {
            let pos = entity.position(host).unwrap_or(dummy.pos);
            if drop_items {
                if let Some(living) = host.living(entity)
                    && let Some(level) = host.level(&dummy.dimension)
                {
                    for slot in DummySlot::ALL {
                        let eq_slot = game::to_equipment_slot(slot);
                        if let Some(stack) = living.equipment(host, eq_slot) {
                            let _ = level.spawn_item(host, pos[0], pos[1] + 1.0, pos[2], stack, 10);
                            let _ = living.set_equipment(host, eq_slot, None);
                        }
                    }
                }
                game::drop_dummy_item(
                    host,
                    &dummy.dimension,
                    pos,
                    dummy.custom_base_name.as_deref(),
                );
            }
            game::play_sound(
                host,
                &dummy.dimension,
                pos,
                "minecraft:entity.armor_stand.break",
                SoundSource::Neutral,
                1.0,
                1.0,
            );
            if let Some(keys) = game::keys() {
                game::spawn_burst_particles(
                    host,
                    &dummy.dimension,
                    [pos[0], pos[1] + 1.3, pos[2]],
                    keys.particle_block,
                    10,
                    [0.15, 0.5, 0.15],
                    0.05,
                    Some("minecraft:oak_planks"),
                );
            }
            let _ = entity.discard(host);
        }
        game::sync_boss_bar(host, entity_id, "", rules::BossColor::Yellow, false, 0.0, &[]);
    }

    fn spawn_dummy_at(
        &self,
        host: &mut dyn ServerHost,
        dimension: &str,
        pos: [f64; 3],
        yaw: f32,
        custom_name: Option<&str>,
    ) -> Option<u32> {
        let (max_hp, base_name) = {
            let rt = self.state.lock().unwrap();
            let parsed_hp = custom_name.and_then(parse_custom_max_health);
            let hp = parsed_hp.unwrap_or(rt.config.boss_health) as f32;
            let name = if parsed_hp.is_some() {
                None
            } else {
                custom_name.map(str::to_string)
            };
            (hp, name)
        };
        let nbt = game::build_dummy_nbt(yaw, max_hp, base_name.as_deref());
        let entity_id = host.summon(dimension, DUMMY_ENTITY_ID, pos, nbt)?;
        if let Some(entity) = host.entity(entity_id) {
            let _ = entity.set_rotation(host, yaw, 0.0);
            let _ = entity.set_head_yaw(host, yaw);
            let _ = entity.set_no_gravity(host, true);
            if let Some(living) = host.living(entity) {
                let _ = living.set_attribute_base(host, "minecraft:max_health", max_hp as f64);
                let _ = living.set_health(host, max_hp);
            }
        }
        let mut rt = self.state.lock().unwrap();
        let mut st = DummyState::new(entity_id, dimension, pos, max_hp);
        st.custom_base_name = base_name;
        rt.dummies.insert(entity_id, st);
        game::play_sound(
            host,
            dimension,
            pos,
            "minecraft:block.bamboo.place",
            SoundSource::Blocks,
            0.75,
            0.8,
        );
        Some(entity_id)
    }
}

#[mod_api::horizon_mod]
impl Hooks for Dummmmmmy {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        game::request_keys(r);
        let dummy_item = r.item_key(DUMMY_ITEM_ID);
        r.item_part(
            dummy_item,
            DummyItemPart {
                state: Arc::clone(&self.state),
            },
        );
        #[cfg(not(target_arch = "wasm32"))]
        r.entity_part(
            DUMMY_ENTITY_ID,
            DummyEntityPart {
                state: Arc::clone(&self.state),
            },
        );
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::new("dummmmmmy status"));
        event.commands.push(Command::new("dummmmmmy spawn"));
        event.commands.push(Command::new("dummmmmmy spawn <hp:integer>"));
        event.commands.push(Command::new("dummmmmmy info"));
        event.commands.push(Command::new("dummmmmmy reset"));
        event.commands.push(Command::new("dummmmmmy clear"));
        event.commands.push(Command::new("dummmmmmy config"));
        event
            .commands
            .push(Command::new("dummmmmmy config <key:word> <value:text>"));
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let lits: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        match lits.as_slice() {
            ["dummmmmmy", "status"] => {
                let (count, summary) = {
                    let rt = self.state.lock().unwrap();
                    (rt.dummies.len(), format_config_summary(&rt.config))
                };
                game::reply(
                    host,
                    event.source,
                    format!("[dummmmmmy] Tracked dummies: {count} | {summary}"),
                );
                Flow::Cancel
            }
            ["dummmmmmy", "config", ..] => {
                if let (Some(CommandArgumentValue::String(key)), Some(CommandArgumentValue::String(val))) = (
                    event.command.argument("key"),
                    event.command.argument("value"),
                ) {
                    let result = {
                        let mut rt = self.state.lock().unwrap();
                        apply_config_setting(&mut rt.config, key, val)
                    };
                    match result {
                        Ok(msg) => game::reply(host, event.source, format!("[dummmmmmy] Updated {msg}")),
                        Err(err) => game::reply(host, event.source, format!("[dummmmmmy] Error: {err}")),
                    }
                } else {
                    let summary = {
                        let rt = self.state.lock().unwrap();
                        format_config_summary(&rt.config)
                    };
                    game::reply(host, event.source, format!("[dummmmmmy] {summary}"));
                }
                Flow::Cancel
            }
            ["dummmmmmy", "spawn"] => {
                let custom_hp = match event.command.argument("hp") {
                    Some(CommandArgumentValue::Integer(hp)) if *hp >= 1 && *hp <= 9999 => {
                        Some((*hp).to_string())
                    }
                    Some(CommandArgumentValue::Integer(_)) => {
                        game::reply(host, event.source, "[dummmmmmy] HP must be between 1 and 9999");
                        return Flow::Cancel;
                    }
                    _ => None,
                };
                let (dim, pos, yaw) = match event.source {
                    CommandSource::Player { player, .. } => {
                        let entity = player.entity();
                        let dim = player
                            .dimension(host)
                            .map(|id| id.to_string())
                            .unwrap_or_else(|| host.dimension().to_string());
                        let pos = entity.position(host).unwrap_or([0.0, 64.0, 0.0]);
                        let yaw = snap_dummy_yaw(entity.rotation(host).map(|r| r[0]).unwrap_or(0.0));
                        {
                            let mut rt = self.state.lock().unwrap();
                            rt.player_entity_uuids.insert(entity.id() as i32, player.uuid());
                            rt.last_dimension = Some(dim.clone());
                        }
                        (dim, pos, yaw)
                    }
                    CommandSource::CommandBlock { position, level, .. } => (
                        level.id(host).unwrap_or_else(|| host.dimension().to_string()),
                        [
                            f64::from(position[0]) + 0.5,
                            f64::from(position[1] + 1),
                            f64::from(position[2]) + 0.5,
                        ],
                        0.0,
                    ),
                    _ => {
                        game::reply(
                            host,
                            event.source,
                            "[dummmmmmy] Only players or command blocks can use spawn here",
                        );
                        return Flow::Cancel;
                    }
                };
                match self.spawn_dummy_at(host, &dim, pos, yaw, custom_hp.as_deref()) {
                    Some(id) => game::reply(
                        host,
                        event.source,
                        format!("[dummmmmmy] Spawned target dummy #{id} at {:.1}, {:.1}, {:.1}", pos[0], pos[1], pos[2]),
                    ),
                    None => game::reply(
                        host,
                        event.source,
                        "[dummmmmmy] Failed to summon dummmmmmy:target_dummy",
                    ),
                }
                Flow::Cancel
            }
            ["dummmmmmy", "info"] => {
                let info = {
                    let rt = self.state.lock().unwrap();
                    rt.dummies.values().next().map(|d| {
                        format!(
                            "id={} type={} boss={} sheared={} hp={}/{} dmg={} dps={} hps={} recharging={}",
                            d.entity_id,
                            d.mob_type.as_str(),
                            d.boss,
                            d.sheared,
                            format_decimal(d.current_health, 1),
                            format_decimal(d.max_health, 1),
                            format_decimal(d.total_damage, 1),
                            format_decimal(d.last_dps, 1),
                            format_decimal(d.last_hps, 1),
                            d.is_recharging()
                        )
                    })
                };
                match info {
                    Some(line) => game::reply(host, event.source, format!("[dummmmmmy] {line}")),
                    None => game::reply(host, event.source, "[dummmmmmy] No tracked target dummies"),
                }
                Flow::Cancel
            }
            ["dummmmmmy", "reset"] => {
                let ids: Vec<(u32, f32)> = {
                    let mut rt = self.state.lock().unwrap();
                    let mut out = Vec::new();
                    for d in rt.dummies.values_mut() {
                        d.reset();
                        out.push((d.entity_id, d.max_health));
                    }
                    out
                };
                for (id, max_hp) in &ids {
                    if let Some(entity) = host.entity(*id) {
                        let _ = entity.set_custom_name(host, None);
                        let _ = entity.set_custom_name_visible(host, false);
                        if let Some(living) = host.living(entity) {
                            let _ = living.set_health(host, *max_hp);
                        }
                    }
                    game::sync_boss_bar(host, *id, "Target Dummy", rules::BossColor::Yellow, false, 1.0, &[]);
                }
                game::reply(
                    host,
                    event.source,
                    format!("[dummmmmmy] Reset {} target dummy(ies)", ids.len()),
                );
                Flow::Cancel
            }
            ["dummmmmmy", "clear"] => {
                let ids: Vec<u32> = {
                    let rt = self.state.lock().unwrap();
                    rt.dummies.keys().copied().collect()
                };
                for id in &ids {
                    self.dismantle_dummy(host, *id, false);
                }
                game::reply(
                    host,
                    event.source,
                    format!("[dummmmmmy] Cleared {} target dummy(ies)", ids.len()),
                );
                Flow::Cancel
            }
            _ => Flow::Continue,
        }
    }

    fn use_item_on_block(&self, host: HostSide, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
        let HostSide::Server(server) = host else {
            return Flow::Continue;
        };
        if event.phase != UsePhase::ItemAfterBlock {
            return Flow::Continue;
        }
        let Some(stack) = event.click.stack else {
            return Flow::Continue;
        };
        if game::stack_item_id(server, stack) != DUMMY_ITEM_ID {
            return Flow::Continue;
        }
        if event.click.hit.face == [0, -1, 0] {
            *event.cancellation_result = InteractionResult::Fail;
            return Flow::Cancel;
        }
        let dim = server.dimension().to_string();
        let Some(level) = server.level(&dim) else {
            return Flow::Continue;
        };
        let place_pos = game::offset_pos(event.click.pos, event.click.hit.face);
        let above_pos = [place_pos[0], place_pos[1] + 1, place_pos[2]];
        if !game::is_replaceable_block(server, level, place_pos)
            || !game::is_replaceable_block(server, level, above_pos)
        {
            *event.cancellation_result = InteractionResult::Fail;
            return Flow::Cancel;
        }

        let player_yaw = server
            .entity(event.click.player_entity_id as u32)
            .and_then(|e| e.rotation(server))
            .map(|r| r[0])
            .unwrap_or(0.0);
        let yaw = snap_dummy_yaw(player_yaw);
        let custom_name = stack.display_name_plain(server);
        let spawn_pos = [
            f64::from(place_pos[0]) + 0.5,
            f64::from(place_pos[1]),
            f64::from(place_pos[2]) + 0.5,
        ];

        {
            let mut rt = self.state.lock().unwrap();
            rt.player_entity_uuids
                .insert(event.click.player_entity_id, event.click.player);
            rt.last_dimension = Some(dim.clone());
        }

        if self
            .spawn_dummy_at(server, &dim, spawn_pos, yaw, custom_name.as_deref())
            .is_none()
        {
            *event.cancellation_result = InteractionResult::Fail;
            return Flow::Cancel;
        }

        // Consume one item outside creative mode.
        if let Some(player) = server.player(event.click.player) {
            let is_creative = player.is_creative(server).unwrap_or(false);
            if !is_creative
                && let Some(pe) = server.entity(event.click.player_entity_id as u32)
                && let Some(pliving) = server.living(pe)
            {
                let remaining = if stack.count() > 1 {
                    let mut next = stack.clone();
                    let _ = next.set_count(stack.count() - 1);
                    Some(next)
                } else {
                    None
                };
                let _ = pliving.set_hand_item(server, event.click.hand, remaining);
            }
        }

        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    fn entity_join_level(&self, host: &mut dyn ServerHost, event: &mut EntityJoinLevelEvent<'_>) -> Flow {
        if event.kind == DUMMY_ENTITY_ID {
            let max_hp = host
                .entity(event.entity)
                .and_then(|e| host.living(e))
                .and_then(|l| l.max_health(host))
                .unwrap_or_else(|| self.state.lock().unwrap().config.boss_health as f32);
            let mut rt = self.state.lock().unwrap();
            rt.ensure_dummy(event.entity, event.dimension, event.pos, max_hp);
        } else if is_wither_boss_entity(event.kind) {
            let mut rt = self.state.lock().unwrap();
            rt.wither_entities.insert(event.entity as i32);
        } else if event.kind == "minecraft:player"
            && let Some(e) = host.entity(event.entity)
            && let Some(uuid) = e.known_uuid(host)
        {
            let mut rt = self.state.lock().unwrap();
            rt.player_entity_uuids.insert(event.entity as i32, uuid);
            rt.last_dimension = Some(event.dimension.to_string());
        }
        Flow::Continue
    }

    fn attack_entity(&self, host: &mut dyn ServerHost, event: &mut AttackEntityEvent<'_>) -> Flow {
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        let uuid = player.uuid();
        let pe = player.entity();
        let held_main = host
            .living(pe)
            .and_then(|l| l.hand_item(host, Hand::Main))
            .map(|s| game::stack_item_id(host, &s));
        {
            let mut rt = self.state.lock().unwrap();
            rt.player_entity_uuids.insert(pe.id() as i32, uuid);
            match held_main {
                Some(ref id) => {
                    rt.player_main_hand.insert(pe.id() as i32, id.clone());
                }
                None => {
                    rt.player_main_hand.remove(&(pe.id() as i32));
                }
            }
        }
        if event.kind != DUMMY_ENTITY_ID {
            return Flow::Continue;
        }

        // Track attacker UUID and pending no-wear item on the dummy.
        let is_unbreakable = {
            let mut rt = self.state.lock().unwrap();
            let tick = rt.tick;
            if let Some(ref item_id) = held_main {
                rt.pending_no_wear.insert(uuid, (tick, item_id.clone()));
            }
            let d = rt.ensure_dummy(event.entity as u32, event.dimension, event.pos, 200.0);
            d.track_player(uuid);
            d.unbreakable
        };

        // Shift + empty main hand dismantles the dummy unless unbreakable.
        let sneaking = pe.is_shift_key_down(host).unwrap_or(false);
        let empty_hand = held_main.is_none();
        let may_build = player.may_build(host).unwrap_or(true);
        let is_creative = player.is_creative(host).unwrap_or(false);
        if sneaking && empty_hand && !is_unbreakable && may_build {
            self.dismantle_dummy(host, event.entity as u32, !is_creative);
            return Flow::Cancel;
        }

        Flow::Continue
    }

    fn critical_hit(&self, _host: &mut dyn ServerHost, event: &mut CriticalHitEvent<'_>) {
        if event.target_kind == DUMMY_ENTITY_ID && event.critical {
            let mut rt = self.state.lock().unwrap();
            rt.next_dummy_crit_mult = Some(event.damage_multiplier);
        }
    }

    fn entity_invulnerability_check(
        &self,
        _level: LevelSide,
        event: &mut EntityInvulnerabilityCheckEvent<'_>,
    ) {
        if event.kind != DUMMY_ENTITY_ID {
            return;
        }
        let recharging = {
            let rt = self.state.lock().unwrap();
            rt.dummies
                .get(&(event.entity as u32))
                .is_some_and(DummyState::is_recharging)
        };
        if recharging
            || event.source.damage_type == "minecraft:drown"
            || event.source.damage_type == "minecraft:in_wall"
        {
            event.invulnerable = true;
        }
    }

    fn living_knockback(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut LivingKnockbackEvent<'_>,
    ) -> Flow {
        if event.kind == DUMMY_ENTITY_ID {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn item_durability_cancel(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ItemDurabilityCancelEvent<'_>,
    ) -> Flow {
        let Some(player_uuid) = event.player else {
            return Flow::Continue;
        };
        let stack_id = game::stack_item_id(host, event.stack);
        let mut rt = self.state.lock().unwrap();
        let last_attack = rt
            .pending_no_wear
            .get(&player_uuid)
            .map(|(t, id)| (*t, id.as_str()));
        if should_cancel_durability(&rt.config, last_attack, rt.tick, &stack_id) {
            rt.pending_no_wear.remove(&player_uuid);
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn client_pick(&self, host: &mut dyn ClientHost, event: &mut ClientPickEvent<'_>) -> Flow {
        if event.stack.is_some() {
            return Flow::Continue;
        }
        let Some(entity) = *event.entity else {
            return Flow::Continue;
        };
        if entity
            .kind(host)
            .is_some_and(|k| k.id(host) == DUMMY_ENTITY_ID)
            && let Some(stack) = game::make_dummy_stack(host, None)
        {
            *event.stack = Some(stack);
        }
        Flow::Continue
    }

    fn living_incoming_damage(
        &self,
        level: &mut dyn LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        if event.kind != DUMMY_ENTITY_ID {
            return Flow::Continue;
        }
        let entity_id = event.entity as u32;
        let _ = level;
        let mut rt = self.state.lock().unwrap();
        let weapon_is_axe = event
            .weapon
            .is_some_and(|w| rt.axe_keys.contains(&w.item()));
        if weapon_is_axe {
            if event.source.direct != 0 {
                rt.attacker_axes.insert(event.source.direct);
            }
            if event.source.causing != 0 {
                rt.attacker_axes.insert(event.source.causing);
            }
        } else {
            rt.attacker_axes.remove(&event.source.direct);
            rt.attacker_axes.remove(&event.source.causing);
        }
        if let Some(d) = rt.dummies.get(&entity_id) {
            let scaled = freeze_damage_amount(
                event.container.new_damage(),
                d.mob_type,
                event.source.damage_type,
            );
            if (scaled - event.container.new_damage()).abs() > f32::EPSILON {
                event.container.set_new_damage(scaled);
            }
        }
        if event.source.damage_type != "minecraft:out_of_world" {
            event.container.set_post_attack_invulnerability_ticks(0);
        }
        Flow::Continue
    }

    fn living_shield_block(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut LivingShieldBlockEvent<'_>,
    ) {
        if event.kind != DUMMY_ENTITY_ID {
            return;
        }
        let mut rt = self.state.lock().unwrap();
        let attacker_used_axe = rt.attacker_axes.contains(&event.source.direct)
            || rt.attacker_axes.contains(&event.source.causing)
            || rt
                .player_main_hand
                .get(&event.source.direct)
                .or_else(|| rt.player_main_hand.get(&event.source.causing))
                .is_some_and(|item| is_axe_item(item));
        let sound_event = if let Some(d) = rt.dummies.get_mut(&(event.entity as u32)) {
            if !d.has_shield {
                None
            } else if d.shield_cooldown > 0 {
                event.block.blocked = false;
                event.block.blocked_damage = 0.0;
                None
            } else {
                // Force-block hits when holding a shield off cooldown (husk template never raises a shield).
                event.block.blocked = true;
                event.block.blocked_damage = event.damage;
                event.block.shield_damage = 0;
                if attacker_used_axe {
                    d.disable_shield();
                    Some((d.dimension.clone(), d.pos, "minecraft:item.shield.break", 0.8f32))
                } else {
                    Some((d.dimension.clone(), d.pos, "minecraft:item.shield.block", 1.0f32))
                }
            }
        } else {
            None
        };
        if let Some((dimension, pos, sound, volume)) = sound_event {
            rt.pending_sounds.push_back(PendingSound {
                dimension,
                pos,
                sound,
                volume,
                pitch: 0.9,
            });
        }
    }

    fn living_damage_pre(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut LivingDamagePreEvent<'_>,
    ) {
        if event.kind != DUMMY_ENTITY_ID {
            return;
        }
        let entity_id = event.entity as u32;
        if event.source.damage_type == "minecraft:out_of_world" {
            let mut rt = self.state.lock().unwrap();
            rt.pending_dismantles.push_back((entity_id, false));
            return;
        }
        {
            let mut rt = self.state.lock().unwrap();
            let hit_by_wither = rt.wither_entities.contains(&event.source.direct)
                || rt.wither_entities.contains(&event.source.causing);
            if hit_by_wither {
                rt.pending_dismantles.push_back((entity_id, true));
                return;
            }
        }
        // Reset post-attack invulnerability ticks so rapid hits register (matches hurtTime = 0).
        event.container.set_post_attack_invulnerability_ticks(0);
    }

    fn living_damage_post(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut LivingDamagePostEvent<'_>,
    ) {
        let dmg = event.container.health_damage();
        let effective = if dmg > 0.0 {
            dmg
        } else {
            event.container.new_damage()
        };
        if effective <= 0.0 {
            return;
        }
        let mut rt = self.state.lock().unwrap();
        let crit_mult = if event.kind == DUMMY_ENTITY_ID {
            rt.next_dummy_crit_mult.take()
        } else {
            rt.pending_crits.remove(event.kind)
        };
        rt.pending_hits.push_back(PendingHit {
            entity_id: event.entity as u32,
            kind: event.kind.to_string(),
            damage: effective,
            damage_type: event.source.damage_type.to_string(),
            causing_entity: event.source.causing,
            crit_mult,
        });
    }

    fn living_heal(&self, _context: &dyn LoopContext, event: &mut LivingHealEvent) -> Flow {
        if event.amount <= 0.0 {
            return Flow::Continue;
        }
        let mut rt = self.state.lock().unwrap();
        if rt.dummies.contains_key(&event.entity) || rt.config.healing_mode != NumberDisplayMode::None
        {
            rt.pending_heals.push_back(PendingHeal {
                entity_id: event.entity,
                amount: event.amount,
            });
        }
        Flow::Continue
    }

    fn mob_effect_applicable(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut MobEffectApplicableEvent,
    ) -> Option<EffectApplicable> {
        let keys = game::keys()?;
        if event.effect != keys.effect_poison && event.effect != keys.effect_regeneration {
            return None;
        }
        let rt = self.state.lock().unwrap();
        let dummy = rt.dummies.get(&event.entity.id())?;
        if dummy.mob_type.ignores_poison_and_regen() {
            Some(EffectApplicable::Deny)
        } else {
            None
        }
    }

    fn living_death(&self, _host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
        if event.kind != DUMMY_ENTITY_ID {
            return Flow::Continue;
        }
        if event.source.damage_type == "minecraft:out_of_world" {
            return Flow::Continue;
        }
        let mut rt = self.state.lock().unwrap();
        if let Some(d) = rt.dummies.get_mut(&event.entity) {
            if d.boss && !d.trackers.is_empty() {
                d.start_recharge();
            } else {
                d.current_health = d.max_health;
            }
        }
        Flow::Cancel
    }

    fn entity_interact(&self, host: HostSide, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(server) = host else {
            return None;
        };
        if event.kind != DUMMY_ENTITY_ID {
            return None;
        }
        let player = server.acting_player()?;
        if !player.may_build(server).unwrap_or(true) {
            return None;
        }
        let entity_id = event.entity as u32;
        let dummy_entity = server.entity(entity_id)?;
        let living = server.living(dummy_entity)?;
        let pos = dummy_entity.position(server).unwrap_or([0.0, 0.0, 0.0]);
        let item_id = event.stack.map(|s| game::stack_item_id(server, s));

        let player_uuid = player.uuid();
        let player_living = server.living(player.entity());

        // 1. Empty main hand: unequip clicked height band (or fallback hand slot).
        if item_id.is_none() && event.hand == Hand::Main {
            let slot = clicked_slot(1.2, |s| {
                living
                    .equipment(server, game::to_equipment_slot(s))
                    .is_some()
            });
            let eq_slot = game::to_equipment_slot(slot);
            if let Some(existing) = living.equipment(server, eq_slot) {
                let _ = living.set_equipment(server, eq_slot, None);
                if let Some(pl) = player_living {
                    let _ = pl.set_hand_item(server, event.hand, Some(existing));
                } else if let Some(level) = server.level(event.dimension) {
                    let _ = level.spawn_item(server, pos[0], pos[1] + 1.0, pos[2], existing, 0);
                }
                if slot == DummySlot::Head {
                    let mut rt = self.state.lock().unwrap();
                    if let Some(d) = rt.dummies.get_mut(&entity_id) {
                        d.mob_type = DummyMobType::Undefined;
                    }
                } else if slot == DummySlot::MainHand {
                    let mut rt = self.state.lock().unwrap();
                    if let Some(d) = rt.dummies.get_mut(&entity_id) {
                        d.has_shield = false;
                    }
                } else if slot == DummySlot::OffHand {
                    let mut rt = self.state.lock().unwrap();
                    if let Some(d) = rt.dummies.get_mut(&entity_id) {
                        d.boss = false;
                    }
                    game::sync_boss_bar(server, entity_id, "", rules::BossColor::Yellow, false, 0.0, &[]);
                }
                return Some(InteractionResult::Success);
            }
            return None;
        }

        let Some(ref held_id) = item_id else {
            return None;
        };
        let held_stack = event.stack?.clone();

        // 2. Shears -> shear dummy.
        if is_shears_item(held_id) {
            let already = {
                let mut rt = self.state.lock().unwrap();
                let d = rt.ensure_dummy(entity_id, event.dimension, pos, 200.0);
                let prev = d.sheared;
                d.sheared = true;
                prev
            };
            if !already {
                game::play_sound(
                    server,
                    event.dimension,
                    pos,
                    "minecraft:entity.snow_golem.shear",
                    SoundSource::Players,
                    1.0,
                    1.0,
                );
                return Some(InteractionResult::Success);
            }
            return None;
        }

        // 3. Banner -> offhand & enable Boss Mode.
        if is_banner_item(held_id) {
            let prev = living.equipment(server, EquipmentSlot::OffHand);
            let _ = living.set_equipment(server, EquipmentSlot::OffHand, Some(held_stack));
            if let Some(pl) = player_living {
                let _ = pl.set_hand_item(server, event.hand, prev);
            }
            let (name, color) = {
                let mut rt = self.state.lock().unwrap();
                let color = rt.config.boss_health_color;
                let default_hp = rt.config.boss_health as f32;
                let d = rt.ensure_dummy(entity_id, event.dimension, pos, default_hp);
                d.boss = true;
                (d.display_name().to_string(), color)
            };
            game::play_sound(
                server,
                event.dimension,
                pos,
                "minecraft:item.armor.equip_generic",
                SoundSource::Neutral,
                1.0,
                1.0,
            );
            game::sync_boss_bar(server, entity_id, &name, color, true, 1.0, &[player_uuid]);
            return Some(InteractionResult::Success);
        }

        // 4. Shield -> mainhand.
        if is_shield_item(held_id) {
            let prev = living.equipment(server, EquipmentSlot::MainHand);
            let _ = living.set_equipment(server, EquipmentSlot::MainHand, Some(held_stack));
            if let Some(pl) = player_living {
                let _ = pl.set_hand_item(server, event.hand, prev);
            }
            {
                let mut rt = self.state.lock().unwrap();
                let d = rt.ensure_dummy(entity_id, event.dimension, pos, 200.0);
                d.has_shield = true;
            }
            game::play_sound(
                server,
                event.dimension,
                pos,
                "minecraft:item.armor.equip_generic",
                SoundSource::Neutral,
                1.0,
                1.0,
            );
            return Some(InteractionResult::Success);
        }

        // 5. Armor / heads / pumpkins.
        if let Some(slot) = armor_slot_for_item(held_id) {
            let eq_slot = game::to_equipment_slot(slot);
            let prev = living.equipment(server, eq_slot);
            let _ = living.set_equipment(server, eq_slot, Some(held_stack));
            if let Some(pl) = player_living {
                let _ = pl.set_hand_item(server, event.hand, prev);
            }
            if slot == DummySlot::Head {
                let mut rt = self.state.lock().unwrap();
                let d = rt.ensure_dummy(entity_id, event.dimension, pos, 200.0);
                d.mob_type = DummyMobType::from_head_item(held_id);
            }
            game::play_sound(
                server,
                event.dimension,
                pos,
                "minecraft:item.armor.equip_generic",
                SoundSource::Neutral,
                1.0,
                1.0,
            );
            return Some(InteractionResult::Success);
        }

        None
    }

    fn mob_spawn_position_check(
        &self,
        host: &dyn Host,
        event: &mut MobSpawnPositionCheckEvent<'_>,
    ) {
        let is_animal = host.entity_type_is_animal(event.kind);
        let blocked = {
            let rt = self.state.lock().unwrap();
            if !can_be_scared_by_scarecrow(event.kind, is_animal, &rt.config) {
                false
            } else {
                rt.dummies.values().any(|d| {
                    d.mob_type.can_scare()
                        && d.dimension == event.dimension
                        && is_within_radius(event.pos, d.pos, SCARECROW_SPAWN_BLOCK_RADIUS)
                })
            }
        };
        if blocked {
            *event.result = SpawnCheck::Fail;
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        let ServerTickPhase::ServerTickEnd { world_running: true } = event.phase else {
            return;
        };
        self.tick_world(host);
    }
}

impl Dummmmmmy {
    fn tick_world(&self, host: &mut dyn ServerHost) {
        let need_axes = !self.state.lock().unwrap().axe_keys_ready;
        if need_axes {
            let all = host.item_keys();
            let keys: HashSet<ItemKey> = all
                .into_iter()
                .filter(|k| is_axe_item(&k.id(&*host)))
                .collect();
            let mut rt = self.state.lock().unwrap();
            // An empty registry means the item table has not completed yet; retry next tick.
            rt.axe_keys_ready = !keys.is_empty();
            rt.axe_keys = keys;
        }
        {
            let mut rt = self.state.lock().unwrap();
            rt.tick = rt.tick.wrapping_add(1);
        }
        self.flush_pending(host);

        let (tick, cfg, actions_list) = {
            let mut rt = self.state.lock().unwrap();
            let tick = rt.tick;
            let cfg = rt.config.clone();
            let mut out = Vec::with_capacity(rt.dummies.len());
            for d in rt.dummies.values_mut() {
                let actions = d.tick(tick, &cfg);
                let viewers: Vec<u128> = d.trackers.keys().copied().collect();
                out.push((
                    d.entity_id,
                    d.dimension.clone(),
                    d.pos,
                    d.display_name().to_string(),
                    d.custom_base_name.clone(),
                    actions,
                    viewers,
                ));
            }
            (tick, cfg, out)
        };
        let _ = tick;

        let mut to_dismantle = Vec::new();
        for (entity_id, dim, pos, name, base_name, actions, viewers) in actions_list {
            // Check ground support every 20 ticks.
            if actions.check_ground
                && let Some(level) = host.level(&dim)
            {
                let below = [pos[0].floor() as i32, pos[1].floor() as i32 - 1, pos[2].floor() as i32];
                if game::is_air_block(host, level, below) {
                    to_dismantle.push(entity_id);
                    continue;
                }
            }

            // Reset target block power.
            if actions.reset_target_block {
                let below = [pos[0].floor() as i32, pos[1].floor() as i32 - 1, pos[2].floor() as i32];
                game::set_target_block_power(host, &dim, below, 0);
            }

            // Sync health during boss recharge.
            if let Some(hp) = actions.sync_health
                && let Some(entity) = host.entity(entity_id)
                && let Some(living) = host.living(entity)
            {
                let _ = living.set_health(host, hp);
            }

            // Update floating nameplate readout.
            if let Some(text) = actions.set_nameplate
                && let Some(entity) = host.entity(entity_id)
            {
                let _ = entity.set_custom_name(host, Some(Text::literal(text)));
                let _ = entity.set_custom_name_visible(host, true);
            } else if actions.clear_nameplate
                && let Some(entity) = host.entity(entity_id)
            {
                if let Some(orig) = base_name {
                    let _ = entity.set_custom_name(host, Some(Text::literal(orig)));
                } else {
                    let _ = entity.set_custom_name(host, None);
                }
                let _ = entity.set_custom_name_visible(host, false);
            }

            // Sync boss bar.
            if let Some((visible, progress)) = actions.boss_bar {
                game::sync_boss_bar(
                    host,
                    entity_id,
                    &name,
                    cfg.boss_health_color,
                    visible,
                    progress,
                    &viewers,
                );
            }

            // Broadcast DPS/HPS action bar readouts to players within 64 blocks.
            for (uuid, line) in actions.dps_messages {
                let in_range = {
                    let rt = self.state.lock().unwrap();
                    rt.player_entity_uuids
                        .iter()
                        .find_map(|(&eid, &u)| (u == uuid).then_some(eid as u32))
                        .and_then(|eid| host.entity(eid))
                        .and_then(|e| e.position(host))
                        .is_none_or(|p| is_within_radius(p, pos, DPS_BROADCAST_RADIUS))
                };
                if in_range {
                    game::action_bar(host, uuid, line);
                }
            }
        }

        for id in to_dismantle {
            self.dismantle_dummy(host, id, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    /// Minimal level host stub for testing hooks that accept `LevelHost` / `LevelRandomHost`.
    struct TestLevelHost;
    impl LevelHost for TestLevelHost {}
    impl LevelRandomHost for TestLevelHost {}

    fn with_dummy_mod(f: impl FnOnce(&mut FakeHost, &Dummmmmmy)) {
        let entries = vec![ModEntry::new("dummmmmmy", Box::new(Dummmmmmy::default()))];
        testing::with_mods(entries.into(), || {
            let _world = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
            let mut host = FakeHost::new();
            let mod_inst = Dummmmmmy::default();
            f(&mut host, &mod_inst);
        });
    }

    #[test]
    fn registers_commands_on_fake_host() {
        with_dummy_mod(|host, mod_inst| {
            let mut commands = Vec::new();
            let mut event = RegisterCommandsEvent {
                commands: &mut commands,
            };
            mod_inst.register_commands(host, &mut event);
            assert_eq!(commands.len(), 8);
            assert!(commands.iter().any(|c| c.usage == "dummmmmmy status"));
            assert!(commands.iter().any(|c| c.usage == "dummmmmmy spawn"));
            assert!(commands.iter().any(|c| c.usage == "dummmmmmy spawn <hp:integer>"));
            assert!(commands.iter().any(|c| c.usage == "dummmmmmy info"));
            assert!(commands.iter().any(|c| c.usage == "dummmmmmy reset"));
            assert!(commands.iter().any(|c| c.usage == "dummmmmmy clear"));
            assert!(commands.iter().any(|c| c.usage == "dummmmmmy config"));
            assert!(commands
                .iter()
                .any(|c| c.usage == "dummmmmmy config <key:word> <value:text>"));
        });
    }

    #[test]
    fn damage_and_tick_world_flow_updates_dummy_state() {
        with_dummy_mod(|host, mod_inst| {
            let mut lvl = TestLevelHost;
            // Seed a tracked dummy and attacking player mapping.
            // Use a synthetic dimension id not backed by FakeHost's unimplemented
            // `BackendMut::level_send_particles` stub so we test the full hit -> tick_world flow.
            {
                let mut rt = mod_inst.state.lock().unwrap();
                // FakeHost leaves `Host::item_keys` unimplemented: skip the axe-key scan.
                rt.axe_keys_ready = true;
                rt.player_entity_uuids.insert(7, 0xABCD);
                let mut d = DummyState::new(42, "test:arena", [0.0, 64.0, 0.0], 200.0);
                d.track_player(0xABCD);
                rt.dummies.insert(42, d);
            }

            // Capture a critical hit.
            let mut crit = CriticalHitEvent {
                target_kind: DUMMY_ENTITY_ID,
                vanilla_critical: true,
                critical: true,
                damage_multiplier: 1.5,
            };
            mod_inst.critical_hit(host, &mut crit);

            // Simulate living_damage_post.
            let src = HurtSource {
                damage_type: "minecraft:player_attack",
                causing: 7,
                direct: 7,
                position: Some([0.0, 64.0, 1.0]),
            };
            let mut container = DamageContainer::new(12.0);
            container.set_new_damage(12.0);
            let mut dmg_event = LivingDamagePostEvent {
                entity: 42,
                kind: DUMMY_ENTITY_ID,
                source: &src,
                container: &container,
            };
            mod_inst.living_damage_post(&mut lvl, &mut dmg_event);

            // Flush pending hit via tick_world.
            mod_inst.tick_world(host);

            let rt = mod_inst.state.lock().unwrap();
            let d = rt.dummies.get(&42).expect("dummy tracked");
            assert_eq!(d.total_damage, 12.0);
            assert_eq!(d.last_display_text.as_deref(), Some("12 x1.5"));
            assert!(d.last_dps > 0.0);
        });
    }

    #[test]
    fn invulnerability_and_knockback_hooks_match_upstream() {
        with_dummy_mod(|_host, mod_inst| {
            let mut lvl = TestLevelHost;
            let drown = HurtSource {
                damage_type: "minecraft:drown",
                causing: 0,
                direct: 0,
                position: None,
            };
            let mut inv = EntityInvulnerabilityCheckEvent {
                entity: 99,
                kind: DUMMY_ENTITY_ID,
                source: &drown,
                original_invulnerability: false,
                invulnerable: false,
            };
            mod_inst.entity_invulnerability_check(LevelSide::Server(&lvl), &mut inv);
            assert!(inv.invulnerable);

            let in_wall = HurtSource {
                damage_type: "minecraft:in_wall",
                causing: 0,
                direct: 0,
                position: None,
            };
            let mut inv_wall = EntityInvulnerabilityCheckEvent {
                entity: 99,
                kind: DUMMY_ENTITY_ID,
                source: &in_wall,
                original_invulnerability: false,
                invulnerable: false,
            };
            mod_inst.entity_invulnerability_check(LevelSide::Server(&lvl), &mut inv_wall);
            assert!(inv_wall.invulnerable);

            // Non-dummy entities are unaffected.
            let mut inv_cow = EntityInvulnerabilityCheckEvent {
                entity: 100,
                kind: "minecraft:cow",
                source: &drown,
                original_invulnerability: false,
                invulnerable: false,
            };
            mod_inst.entity_invulnerability_check(LevelSide::Server(&lvl), &mut inv_cow);
            assert!(!inv_cow.invulnerable);

            let mut kb = LivingKnockbackEvent {
                entity: 99,
                kind: DUMMY_ENTITY_ID,
                source: &drown,
                attacker: 0,
                attacker_main: None,
                attacker_off: None,
                entry: KnockbackEntry::Short,
                strength: 0.4,
                x: 1.0,
                z: 0.0,
                cancelled: false,
            };
            assert_eq!(mod_inst.living_knockback(&mut lvl, &mut kb), Flow::Cancel);

            let mut kb_cow = LivingKnockbackEvent {
                entity: 100,
                kind: "minecraft:cow",
                source: &drown,
                attacker: 0,
                attacker_main: None,
                attacker_off: None,
                entry: KnockbackEntry::Short,
                strength: 0.4,
                x: 1.0,
                z: 0.0,
                cancelled: false,
            };
            assert_eq!(
                mod_inst.living_knockback(&mut lvl, &mut kb_cow),
                Flow::Continue
            );
        });
    }

    #[test]
    fn shield_block_disables_on_axe_attacker_and_blocks_during_cooldown() {
        with_dummy_mod(|_host, mod_inst| {
            let mut lvl = TestLevelHost;
            {
                let mut rt = mod_inst.state.lock().unwrap();
                let d = DummyState::new(33, "minecraft:overworld", [0.0, 64.0, 0.0], 200.0);
                rt.dummies.insert(33, d);
                rt.player_main_hand
                    .insert(7, "minecraft:diamond_axe".to_string());
            }

            let src = HurtSource {
                damage_type: "minecraft:player_attack",
                causing: 7,
                direct: 7,
                position: None,
            };

            // Without a shield equipped, the dummy does not block.
            let mut block_bare = ShieldBlock {
                blocked: false,
                blocked_damage: 0.0,
                shield_damage: -1,
            };
            let mut event_bare = LivingShieldBlockEvent {
                entity: 33,
                kind: DUMMY_ENTITY_ID,
                source: &src,
                damage: 8.0,
                original_blocked: false,
                block: &mut block_bare,
            };
            mod_inst.living_shield_block(&mut lvl, &mut event_bare);
            assert!(!block_bare.blocked);
            assert_eq!(mod_inst.state.lock().unwrap().dummies[&33].shield_cooldown, 0);

            // Equip a shield: dummy force-blocks non-axe hits and queues shield.block sound.
            mod_inst.state.lock().unwrap().dummies.get_mut(&33).unwrap().has_shield = true;
            let sword_src = HurtSource {
                damage_type: "minecraft:player_attack",
                causing: 8,
                direct: 8,
                position: None,
            };
            let mut block_sword = ShieldBlock {
                blocked: false,
                blocked_damage: 0.0,
                shield_damage: -1,
            };
            let mut event_sword = LivingShieldBlockEvent {
                entity: 33,
                kind: DUMMY_ENTITY_ID,
                source: &sword_src,
                damage: 6.0,
                original_blocked: false,
                block: &mut block_sword,
            };
            mod_inst.living_shield_block(&mut lvl, &mut event_sword);
            assert!(block_sword.blocked);
            assert_eq!(block_sword.blocked_damage, 6.0);
            assert_eq!(block_sword.shield_damage, 0);
            assert_eq!(mod_inst.state.lock().unwrap().dummies[&33].shield_cooldown, 0);

            // Axe hit (including mob-held axe tracked via attacker_axes) blocks and disables for 100 ticks.
            mod_inst.state.lock().unwrap().attacker_axes.insert(7);
            let mut block = ShieldBlock {
                blocked: false,
                blocked_damage: 0.0,
                shield_damage: -1,
            };
            let mut event = LivingShieldBlockEvent {
                entity: 33,
                kind: DUMMY_ENTITY_ID,
                source: &src,
                damage: 8.0,
                original_blocked: false,
                block: &mut block,
            };
            mod_inst.living_shield_block(&mut lvl, &mut event);
            assert!(block.blocked);
            assert_eq!(
                mod_inst.state.lock().unwrap().dummies[&33].shield_cooldown,
                rules::SHIELD_COOLDOWN_TICKS
            );

            // Subsequent hit while on cooldown fails to block.
            let mut block2 = ShieldBlock {
                blocked: true,
                blocked_damage: 8.0,
                shield_damage: -1,
            };
            let mut event2 = LivingShieldBlockEvent {
                entity: 33,
                kind: DUMMY_ENTITY_ID,
                source: &src,
                damage: 8.0,
                original_blocked: true,
                block: &mut block2,
            };
            mod_inst.living_shield_block(&mut lvl, &mut event2);
            assert!(!block2.blocked);
            assert_eq!(block2.blocked_damage, 0.0);
        });
    }

    #[test]
    fn living_incoming_damage_scales_nether_freeze_and_clears_invuln() {
        with_dummy_mod(|_host, mod_inst| {
            let mut lvl = TestLevelHost;
            {
                let mut rt = mod_inst.state.lock().unwrap();
                let mut nether = DummyState::new(61, "minecraft:overworld", [0.0, 64.0, 0.0], 200.0);
                nether.mob_type = DummyMobType::NetherMob;
                rt.dummies.insert(61, nether);
                let normal = DummyState::new(62, "minecraft:overworld", [2.0, 64.0, 0.0], 200.0);
                rt.dummies.insert(62, normal);
            }
            let freeze_src = HurtSource {
                damage_type: "minecraft:freeze",
                causing: 0,
                direct: 0,
                position: None,
            };
            let victim = Victim {
                position: [0.0, 64.0, 0.0],
                view: [0.0, 0.0, 1.0],
            };
            let mut c_nether = DamageContainer::new(1.0);
            c_nether.set_new_damage(1.0);
            let mut ev_nether = LivingIncomingDamageEvent {
                entity: 61,
                kind: DUMMY_ENTITY_ID,
                source: &freeze_src,
                victim: &victim,
                weapon: None,
                container: &mut c_nether,
                cancelled: false,
            };
            assert_eq!(mod_inst.living_incoming_damage(&mut lvl, &mut ev_nether), Flow::Continue);
            assert_eq!(c_nether.new_damage(), 5.0);
            assert_eq!(c_nether.post_attack_invulnerability_ticks(), 0);

            let mut c_norm = DamageContainer::new(1.0);
            c_norm.set_new_damage(1.0);
            let mut ev_norm = LivingIncomingDamageEvent {
                entity: 62,
                kind: DUMMY_ENTITY_ID,
                source: &freeze_src,
                victim: &victim,
                weapon: None,
                container: &mut c_norm,
                cancelled: false,
            };
            assert_eq!(mod_inst.living_incoming_damage(&mut lvl, &mut ev_norm), Flow::Continue);
            assert_eq!(c_norm.new_damage(), 1.0);
        });
    }

    #[test]
    fn item_durability_cancel_logic_and_no_wear_tracking() {
        with_dummy_mod(|_host, mod_inst| {
            let mut rt = mod_inst.state.lock().unwrap();
            rt.tick = 15;
            rt.pending_no_wear
                .insert(0xBEEF, (15, "minecraft:iron_sword".to_string()));
            let (t, id) = rt.pending_no_wear.get(&0xBEEF).cloned().unwrap();
            let last = Some((t, id.as_str()));
            let mut cfg = rt.config.clone();
            assert!(should_cancel_durability(&cfg, last, 15, "minecraft:iron_sword"));
            assert!(!should_cancel_durability(&cfg, last, 15, "minecraft:iron_pickaxe"));
            assert!(!should_cancel_durability(&cfg, last, 16, "minecraft:iron_sword"));
            cfg.disable_equipment_damage = false;
            assert!(!should_cancel_durability(&cfg, last, 15, "minecraft:iron_sword"));
        });
    }

    #[test]
    fn dispense_direction_yaw_helper_matches_vanilla() {
        assert_eq!(game::dispense_target_yaw(Direction::South), 0.0);
        assert_eq!(game::dispense_target_yaw(Direction::West), 90.0);
        assert_eq!(game::dispense_target_yaw(Direction::North), 180.0);
        assert_eq!(game::dispense_target_yaw(Direction::East), -90.0);
        assert_eq!(game::dispense_target_yaw(Direction::Up), 0.0);
        assert_eq!(game::dispense_target_yaw(Direction::Down), 0.0);
    }

    #[test]
    fn scarecrow_spawn_check_blocks_nearby_animals() {
        with_dummy_mod(|host, mod_inst| {
            {
                let mut rt = mod_inst.state.lock().unwrap();
                let mut d = DummyState::new(10, "minecraft:overworld", [0.0, 64.0, 0.0], 200.0);
                d.mob_type = DummyMobType::Scarecrow;
                rt.dummies.insert(10, d);
            }
            let rt = mod_inst.state.lock().unwrap();
            assert!(can_be_scared_by_scarecrow("minecraft:cow", true, &rt.config));
            assert!(is_within_radius(
                [5.0, 64.0, 0.0],
                [0.0, 64.0, 0.0],
                SCARECROW_SPAWN_BLOCK_RADIUS
            ));
            assert!(!is_within_radius(
                [12.0, 64.0, 0.0],
                [0.0, 64.0, 0.0],
                SCARECROW_SPAWN_BLOCK_RADIUS
            ));
            let _ = host;
        });
    }

    #[test]
    fn living_death_cancels_and_recharges_boss_dummy() {
        with_dummy_mod(|host, mod_inst| {
            {
                let mut rt = mod_inst.state.lock().unwrap();
                let mut d = DummyState::new(55, "minecraft:overworld", [0.0, 64.0, 0.0], 200.0);
                d.boss = true;
                d.track_player(0x1234);
                rt.dummies.insert(55, d);
            }
            let src = HurtSource {
                damage_type: "minecraft:player_attack",
                causing: 1,
                direct: 1,
                position: None,
            };
            let mut death = LivingDeathEvent {
                entity: 55,
                kind: DUMMY_ENTITY_ID,
                source: &src,
                weapon: None,
                cancelled: false,
            };
            assert_eq!(mod_inst.living_death(host, &mut death), Flow::Cancel);
            assert!(mod_inst.state.lock().unwrap().dummies[&55].is_recharging());
        });
    }

    #[test]
    fn void_and_wither_damage_queue_dismantle_and_clear_invuln_ticks() {
        with_dummy_mod(|_host, mod_inst| {
            let mut lvl = TestLevelHost;
            {
                let mut rt = mod_inst.state.lock().unwrap();
                rt.wither_entities.insert(900);
            }

            let void_src = HurtSource {
                damage_type: "minecraft:out_of_world",
                causing: 0,
                direct: 0,
                position: None,
            };
            let mut container = DamageContainer::new(10.0);
            let mut pre = LivingDamagePreEvent {
                entity: 77,
                kind: DUMMY_ENTITY_ID,
                source: &void_src,
                container: &mut container,
            };
            mod_inst.living_damage_pre(&mut lvl, &mut pre);
            assert_eq!(
                mod_inst.state.lock().unwrap().pending_dismantles.pop_front(),
                Some((77, false))
            );

            let wither_src = HurtSource {
                damage_type: "minecraft:wither_skull",
                causing: 900,
                direct: 901,
                position: None,
            };
            let mut container_w = DamageContainer::new(10.0);
            let mut pre_w = LivingDamagePreEvent {
                entity: 79,
                kind: DUMMY_ENTITY_ID,
                source: &wither_src,
                container: &mut container_w,
            };
            mod_inst.living_damage_pre(&mut lvl, &mut pre_w);
            assert_eq!(
                mod_inst.state.lock().unwrap().pending_dismantles.pop_front(),
                Some((79, true))
            );

            let melee = HurtSource {
                damage_type: "minecraft:player_attack",
                causing: 1,
                direct: 1,
                position: None,
            };
            let mut container2 = DamageContainer::new(5.0);
            let mut pre2 = LivingDamagePreEvent {
                entity: 78,
                kind: DUMMY_ENTITY_ID,
                source: &melee,
                container: &mut container2,
            };
            mod_inst.living_damage_pre(&mut lvl, &mut pre2);
            assert_eq!(container2.post_attack_invulnerability_ticks(), 0);
        });
    }
}
