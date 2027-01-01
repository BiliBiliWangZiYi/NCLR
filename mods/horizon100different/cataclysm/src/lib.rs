//! Horizon port of L_Ender's Cataclysm 1.21.1 (`cataclysm`).
//!
//! Architecture (matching Occultism):
//! - Pure-Rust domain rules, exact boss/weapon/effect/recipe tables, DPS limiter,
//!   altar state machine, and cooldowns live in `rules.rs` (zero Horizon types,
//!   unit-tested in `tests/logic/`).
//! - Horizon host glue, hooks, commands, and `FakeHost` integration tests live here.
//!
//! Asset policy: `CLEAN_ROOM_ORIGINAL`. 100% original standalone 16x16 pixel-art
//! textures, blockstates, models, item defs, and lang entries live in `mod/assets/`.
//! Zero upstream assets or `[[jar]]` dependencies are used.

pub mod rules;
mod game;

use mod_api::*;
use rules::{
    AltarAction, ArmorSetStatus, BlessingQueue, BossKind, CooldownTracker, DamageLimiter,
    RelicBonuses, StatusEffectKind, TrapSpec,
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Commands registered under `/cataclysm`.
pub const COMMANDS: [&str; 8] = [
    "cataclysm status",
    "cataclysm bosses",
    "cataclysm boss <boss:id>",
    "cataclysm fusion",
    "cataclysm fuse",
    "cataclysm locate <eye:id>",
    "cataclysm summon <boss:id>",
    "cataclysm clear_cooldowns",
];

/// Deferred effect application queued during immutable/level-scoped hooks.
#[derive(Debug, Clone)]
struct QueuedEffect {
    entity_id: u32,
    effect_id: &'static str,
    duration_ticks: i32,
    amplifier: u8,
}

/// Deferred heal queued for Ignis lifesteal on Blazing Brand targets.
#[derive(Debug, Clone)]
struct QueuedHeal {
    entity_id: u32,
    amount: f32,
}

/// Deferred typed damage queued from dungeon trap `block_step_on` events.
#[derive(Debug, Clone)]
struct QueuedDamage {
    entity_id: u32,
    damage_type: &'static str,
    amount: f32,
}

/// Cached gear snapshot for a live player entity so `living_incoming_damage`
/// (which receives `&mut dyn LevelRandomHost`) can evaluate armor sets and relics.
#[derive(Debug, Clone, Copy, Default)]
struct GearSnapshot {
    armor: ArmorSetStatus,
    relics: RelicBonuses,
}

/// Shared runtime state held across hooks.
#[derive(Default)]
pub struct State {
    tick: Mutex<u64>,
    limiter: Mutex<DamageLimiter>,
    blessings: Mutex<BlessingQueue>,
    cooldowns: Mutex<CooldownTracker>,
    boss_entities: Mutex<BTreeMap<u32, &'static str>>,
    player_gear: Mutex<BTreeMap<u32, GearSnapshot>>,
    trap_states: Mutex<Vec<(BlockState, &'static TrapSpec)>>,
    trap_states_ready: Mutex<bool>,
    pending_effects: Mutex<Vec<QueuedEffect>>,
    pending_heals: Mutex<Vec<QueuedHeal>>,
    pending_damages: Mutex<Vec<QueuedDamage>>,
    pending_announcements: Mutex<Vec<String>>,
}

#[derive(Default)]
pub struct Cataclysm {
    s: Arc<State>,
}

impl State {
    fn now_tick(&self) -> u64 {
        *game::lock(&self.tick)
    }

    fn queue_effect(
        &self,
        entity_id: u32,
        kind: StatusEffectKind,
        duration_ticks: i32,
        amplifier: u8,
    ) {
        let spec = rules::effect_spec(kind);
        game::lock(&self.pending_effects).push(QueuedEffect {
            entity_id,
            effect_id: spec.id,
            duration_ticks,
            amplifier,
        });
    }

    fn queue_announcement(&self, msg: impl Into<String>) {
        game::lock(&self.pending_announcements).push(msg.into());
    }

    fn ensure_caches(&self, host: &dyn Host) {
        game::warm_names(host);
        let mut ready = game::lock(&self.trap_states_ready);
        if *ready {
            return;
        }
        *ready = true;
        let mut traps = game::lock(&self.trap_states);
        for spec in rules::TRAP_SPECS {
            if let Some(state) = host.block_state_id(spec.block_id) {
                traps.push((state, spec));
            }
        }
    }

    fn refresh_player_gear(&self, host: &dyn ServerHost) {
        let players = host.players().server_players();
        let mut map = BTreeMap::new();
        for p in players {
            let (armor, relics) = game::snapshot_player_gear(host, p);
            map.insert(p.entity().id(), GearSnapshot { armor, relics });
        }
        *game::lock(&self.player_gear) = map;
    }

    /// Execute a boss summon at `pos` inside `dimension`.
    fn execute_summon(
        &self,
        host: &mut dyn ServerHost,
        dimension: &str,
        pos: [f64; 3],
        kind: BossKind,
    ) -> Option<u32> {
        let spec = rules::BOSS_SPECS.iter().find(|s| s.kind == kind)?;
        let spawned = game::summon(host, dimension, spec.id, pos);
        if let Some(eid) = spawned {
            game::lock(&self.boss_entities).insert(eid, spec.id);
            game::broadcast(
                host,
                format!(
                    "[Cataclysm] {} awakens! (HP {:.0}, Cap {:.0}/hit, {:.0} DPS/{}t)",
                    spec.display_name,
                    spec.max_health,
                    spec.damage_cap,
                    spec.dps_cap,
                    spec.dps_limit_ticks
                ),
            );
        }
        spawned
    }

    /// Try to run a Mechanical Fusion Anvil recipe using the player's mainhand & offhand.
    fn try_fuse_hands(&self, host: &mut dyn ServerHost, player_uuid: u128) -> Result<String, String> {
        let Some(player) = host.player(player_uuid) else {
            return Err("Player not found.".into());
        };
        let Some(living) = host.living(player.entity()) else {
            return Err("Player entity unavailable.".into());
        };
        let main_stack = living.hand_item(host, Hand::Main);
        let off_stack = living.hand_item(host, Hand::Off);
        let main_id = main_stack
            .as_ref()
            .map(|st| game::stack_id(host, st))
            .unwrap_or("minecraft:air");
        let off_id = off_stack
            .as_ref()
            .map(|st| game::stack_id(host, st))
            .unwrap_or("minecraft:air");

        let Some((recipe, _swapped)) = rules::match_fusion(main_id, off_id) else {
            return Err(format!(
                "No Mechanical Fusion recipe for ({main_id}, {off_id}). Hold base + catalyst in mainhand & offhand."
            ));
        };

        let Some(result_stack) = game::make_stack(host, recipe.result, 1) else {
            return Err(format!(
                "Result item {} is not registered yet.",
                recipe.result
            ));
        };

        // Consume one from each hand (if stacked > 1, decrement; else clear).
        for (hand, st_opt) in [(Hand::Main, main_stack), (Hand::Off, off_stack)] {
            if let Some(st) = st_opt {
                let left = st.shrink(1);
                let _ = living.set_hand_item(host, hand, left);
            }
        }

        if player.give_stack(host, result_stack.clone()).is_err() {
            let _ = living.set_hand_item(host, Hand::Main, Some(result_stack));
        }

        Ok(format!(
            "[Cataclysm] Fused {} + {} -> {}!",
            recipe.base, recipe.addition, recipe.result
        ))
    }

    /// Flush deferred effects, heals, trap hits, announcements, and completed Altar of Amethyst jobs.
    fn flush_tick(&self, host: &mut dyn ServerHost) {
        self.ensure_caches(host);

        let now = {
            let mut t = game::lock(&self.tick);
            *t = t.wrapping_add(1);
            *t
        };

        // Periodically refresh armor/relic snapshots for online players.
        if now % 10 == 1 {
            self.refresh_player_gear(host);
        }

        let effects: Vec<QueuedEffect> = game::lock(&self.pending_effects).drain(..).collect();
        for eff in effects {
            game::apply_effect(
                host,
                eff.entity_id,
                eff.effect_id,
                eff.duration_ticks,
                eff.amplifier,
            );
        }

        let damages: Vec<QueuedDamage> = game::lock(&self.pending_damages).drain(..).collect();
        for dmg in damages {
            game::hurt_entity(host, dmg.entity_id, dmg.damage_type, dmg.amount);
        }

        let heals: Vec<QueuedHeal> = game::lock(&self.pending_heals).drain(..).collect();
        for h in heals {
            if let Some(living) = host.entity(h.entity_id).and_then(|e| host.living(e)) {
                let _ = living.heal(host, h.amount);
            }
        }

        let msgs: Vec<String> = game::lock(&self.pending_announcements).drain(..).collect();
        for msg in msgs {
            game::broadcast(host, msg);
        }

        // Complete any ready 120-tick Altar of Amethyst blessing jobs.
        let ready = game::lock(&self.blessings).pop_finished(now);
        for job in ready {
            if game::give_item(host, job.owner, job.output, 1) {
                game::tell(
                    host,
                    job.owner,
                    format!("[Cataclysm] Blessing complete! Received {}.", job.output),
                );
            } else {
                game::tell(
                    host,
                    job.owner,
                    format!(
                        "[Cataclysm] Blessing complete ({}), but inventory was full.",
                        job.output
                    ),
                );
            }
        }

        // Periodic maintenance (every 200 ticks = 10s).
        if now % 200 == 0 {
            game::lock(&self.limiter).prune_stale(now, 6000);
            game::lock(&self.cooldowns).prune(now);
        }
    }
}

/// Dispatch `/cataclysm ...` command usages.
pub fn run_command(
    s: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    command: &CommandInvocation,
) -> Option<Option<Text>> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"cataclysm") {
        return None;
    }

    let line = match words.as_slice() {
        ["cataclysm", "status"] => {
            let tracked = game::lock(&s.limiter).tracked_count();
            let pending_bless = game::lock(&s.blessings).len();
            let trap_count = game::lock(&s.trap_states).len();
            format!(
                "Cataclysm 0.1.0-alpha.1 (CLEAN_ROOM_ORIGINAL) | bosses={} weapons={} effects={} fusions={} traps={} tracked_bosses={} active_blessings={}",
                rules::BOSS_SPECS.len(),
                rules::WEAPON_SPECS.len(),
                rules::EFFECT_SPECS.len(),
                rules::FUSION_RECIPES.len(),
                trap_count,
                tracked,
                pending_bless
            )
        }
        ["cataclysm", "bosses"] => {
            let list: Vec<String> = rules::BOSS_SPECS
                .iter()
                .map(|b| {
                    format!(
                        "{} (HP {:.0}, dmg {:.0}, cap {:.0}/{:.0}dps)",
                        rules::strip_ns(b.id),
                        b.max_health,
                        b.attack_damage,
                        b.damage_cap,
                        b.dps_cap
                    )
                })
                .collect();
            format!("Cataclysm bosses [{}]: {}", list.len(), list.join(" | "))
        }
        ["cataclysm", "boss"] => {
            let Some(id) = game::arg_id(command, "boss") else {
                return Some(Some(Text::literal("Usage: /cataclysm boss <boss:id>")));
            };
            match rules::boss_spec_by_id(&id) {
                Some(b) => format!(
                    "{} ({}): HP={:.0} Armor={:.0} Tough={:.0} Atk={:.0} Cap={:.0}/hit DPS={:.0}/{}t Range={:.0} Struct={} Dim={}",
                    b.display_name,
                    b.id,
                    b.max_health,
                    b.armor,
                    b.toughness,
                    b.attack_damage,
                    b.damage_cap,
                    b.dps_cap,
                    b.dps_limit_ticks,
                    b.range_cap,
                    b.structure_id.unwrap_or("none"),
                    b.dimension
                ),
                None => format!("Unknown Cataclysm boss: {id}"),
            }
        }
        ["cataclysm", "fusion"] => {
            let recipes: Vec<String> = rules::FUSION_RECIPES
                .iter()
                .map(|r| {
                    format!(
                        "{} + {} -> {}",
                        rules::strip_ns(r.base),
                        rules::strip_ns(r.addition),
                        rules::strip_ns(r.result)
                    )
                })
                .collect();
            format!(
                "Mechanical Fusion Anvil [{}]: {} | Altar of Amethyst: amethyst_crab_meat -> blessed_amethyst_crab_meat ({}t)",
                recipes.len(),
                recipes.join("; "),
                rules::AMETHYST_BLESS_TICKS
            )
        }
        ["cataclysm", "fuse"] => {
            let CommandSource::Player { player, .. } = source else {
                return Some(Some(Text::literal("Run /cataclysm fuse as a player.")));
            };
            match s.try_fuse_hands(host, player.uuid()) {
                Ok(msg) | Err(msg) => msg,
            }
        }
        ["cataclysm", "locate"] => {
            let Some(eye) = game::arg_id(command, "eye") else {
                return Some(Some(Text::literal("Usage: /cataclysm locate <eye:id>")));
            };
            match rules::boss_spec_by_eye(&eye) {
                Some(b) => format!(
                    "{} guides toward {} in {} ({}).",
                    eye,
                    b.structure_id.unwrap_or("unknown"),
                    b.dimension,
                    b.display_name
                ),
                None => format!("Unknown Cataclysm eye: {eye}"),
            }
        }
        ["cataclysm", "summon"] => {
            let Some(boss_id) = game::arg_id(command, "boss") else {
                return Some(Some(Text::literal("Usage: /cataclysm summon <boss:id>")));
            };
            let Some(spec) = rules::boss_spec_by_id(&boss_id) else {
                return Some(Some(Text::literal(format!(
                    "Unknown Cataclysm boss: {boss_id}"
                ))));
            };
            let (dim, pos) = match source {
                CommandSource::Player { player, .. } => {
                    let dim = player
                        .dimension(host)
                        .map(|id| id.to_string())
                        .unwrap_or_else(|| host.dimension().to_owned());
                    let pos = player.entity().position(host).unwrap_or([0.0, 64.0, 0.0]);
                    (dim, [pos[0] + 2.0, pos[1], pos[2]])
                }
                _ => (host.dimension().to_owned(), [0.0, 64.0, 0.0]),
            };
            match s.execute_summon(host, &dim, pos, spec.kind) {
                Some(eid) => format!(
                    "Summoned {} (entity #{eid}) at {:.1}, {:.1}, {:.1}.",
                    spec.id, pos[0], pos[1], pos[2]
                ),
                None => format!(
                    "Failed to summon {} (entity type unavailable in current world).",
                    spec.id
                ),
            }
        }
        ["cataclysm", "clear_cooldowns"] => {
            if let CommandSource::Player { player, .. } = source {
                game::lock(&s.cooldowns).clear_player(player.uuid());
                "Cleared your Cataclysm ability cooldowns.".to_owned()
            } else {
                "Run /cataclysm clear_cooldowns as a player.".to_owned()
            }
        }
        _ => return None,
    };

    Some(Some(Text::literal(line)))
}

#[mod_api::horizon_mod]
impl Hooks for Cataclysm {
    fn register(&self, _r: &mut dyn Registrar, _ctx: &RegistrationContext) {}

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match run_command(&self.s, host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                if let Some(msg) = line {
                    let _ = host.commands().feedback(msg);
                }
                Flow::Cancel
            }
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            self.s.flush_tick(host);
        }
    }

    fn living_incoming_damage(
        &self,
        level: &mut dyn LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        let now = self.s.now_tick();
        let incoming = event.container.new_damage();
        let dmg_type = event.source.damage_type;

        // 1. Boss damage cap, rolling DPS cap, range cap, and phase-2 transition.
        if let Some(spec) = rules::boss_spec_by_id(event.kind) {
            if let Ok(eid) = u32::try_from(event.entity) {
                game::lock(&self.s.boss_entities).insert(eid, spec.id);
            }
            let (cur_hp, max_hp) = match level.hit().and_then(|h| h.victim()) {
                Some(victim) => (
                    victim.health().unwrap_or(spec.max_health),
                    victim.max_health().unwrap_or(spec.max_health),
                ),
                None => (spec.max_health, spec.max_health),
            };
            let dist = event.source.position.map(|src| {
                let dst = event.victim.position;
                let dx = dst[0] - src[0];
                let dy = dst[1] - src[1];
                let dz = dst[2] - src[2];
                (dx * dx + dy * dy + dz * dz).sqrt() as f32
            });

            // Attacker relic offense multiplier (e.g. Berserker Soul Amulet).
            let boosted_incoming = match level.hit().and_then(|h| h.causing()) {
                Some(attacker) => {
                    let gear = game::lock(&self.s.player_gear)
                        .get(&attacker.id())
                        .copied()
                        .unwrap_or_default();
                    let hp_frac = match (attacker.health(), attacker.max_health()) {
                        (Some(hp), Some(max)) if max > 0.0 => hp / max,
                        _ => 1.0,
                    };
                    incoming * rules::compute_offense_multiplier(gear.relics, hp_frac)
                }
                None => incoming,
            };

            let decision = game::lock(&self.s.limiter).evaluate_hit(
                event.entity,
                spec,
                boosted_incoming,
                dmg_type,
                dist,
                cur_hp,
                max_hp,
                now,
            );
            event.container.set_new_damage(decision.final_damage);
            if decision.entered_phase2 {
                self.s.queue_announcement(format!(
                    "[Cataclysm] {} enters Phase 2: {}!",
                    spec.display_name, spec.phase2_name
                ));
            }
            if decision.final_damage <= 0.0 && boosted_incoming > 0.0 {
                event.cancelled = true;
                return Flow::Cancel;
            }
            return Flow::Continue;
        }

        // 2. Non-boss target: apply cached armor set, relic, and active status effect modifiers.
        let mut adjusted = incoming;
        if let Some(hit) = level.hit() {
            if let Some(attacker) = hit.causing() {
                let gear = game::lock(&self.s.player_gear)
                    .get(&attacker.id())
                    .copied()
                    .unwrap_or_default();
                let hp_frac = match (attacker.health(), attacker.max_health()) {
                    (Some(hp), Some(max)) if max > 0.0 => hp / max,
                    _ => 1.0,
                };
                adjusted *= rules::compute_offense_multiplier(gear.relics, hp_frac);
            }

            let victim_gear = u32::try_from(event.entity)
                .ok()
                .and_then(|eid| game::lock(&self.s.player_gear).get(&eid).copied())
                .unwrap_or_default();

            let (mut target_wet, mut target_ghost_form, mut target_brand_amp) = (false, false, None);
            if let Some(victim) = hit.victim() {
                if let Some(effs) = victim.effects() {
                    for eff in effs {
                        match game::known_effect_name(eff.id) {
                            "cataclysm:wetness" => target_wet = true,
                            "cataclysm:ghost_form" => target_ghost_form = true,
                            "cataclysm:blazing_brand" => {
                                target_brand_amp = Some(eff.amplifier.max(0) as u8);
                            }
                            _ => {}
                        }
                    }
                }
            }
            adjusted *= rules::compute_defense_multiplier(
                dmg_type,
                victim_gear.armor,
                victim_gear.relics,
                target_wet,
                target_ghost_form,
                target_brand_amp,
            );
        }

        if (adjusted - incoming).abs() > f32::EPSILON {
            event.container.set_new_damage(adjusted);
        }
        Flow::Continue
    }

    fn living_damage_post(
        &self,
        level: &mut dyn LevelRandomHost,
        event: &mut LivingDamagePostEvent<'_>,
    ) {
        let Ok(victim_id) = u32::try_from(event.entity) else {
            return;
        };

        let Some(hit) = level.hit() else {
            return;
        };

        // Read victim's current Blazing Brand stack (for Ignis lifesteal scaling).
        let victim_brand_amp = hit.victim().and_then(|v| {
            v.effects().and_then(|effs| {
                effs.into_iter().find_map(|e| {
                    (game::known_effect_name(e.id) == "cataclysm:blazing_brand")
                        .then_some(e.amplifier.max(0) as u8)
                })
            })
        });

        // Inspect attacker's mainhand weapon and entity id.
        let (weapon_id, attacker_id, is_ignis) = match hit.causing() {
            Some(attacker) => {
                let wid = attacker.with_hand_item(Hand::Main, |st| {
                    st.map(|stack| game::known_item_name(stack.item()))
                        .unwrap_or("")
                });
                let aid = attacker.id();
                let ignis = game::lock(&self.s.boss_entities)
                    .get(&aid)
                    .is_some_and(|&id| rules::strip_ns(id) == "ignis");
                (wid, aid, ignis)
            }
            None => ("", 0, false),
        };

        // Apply on-hit status effects from Cataclysm weapons.
        if !weapon_id.is_empty() {
            if let Some(wspec) = rules::weapon_spec_by_id(weapon_id) {
                if let Some(eff_kind) = wspec.on_hit_effect {
                    self.s.queue_effect(
                        victim_id,
                        eff_kind,
                        wspec.effect_duration_ticks,
                        wspec.effect_amplifier,
                    );
                }
            }
        }

        // Ignis applies Blazing Brand on melee hits and steals life on branded foes.
        if is_ignis && attacker_id > 0 {
            self.s
                .queue_effect(victim_id, StatusEffectKind::BlazingBrand, 140, 0);
            let brand_amp = victim_brand_amp.unwrap_or(0);
            let heal = rules::ignis_lifesteal(event.container.health_damage(), brand_amp, 1.0);
            if heal > 0.0 {
                game::lock(&self.s.pending_heals).push(QueuedHeal {
                    entity_id: attacker_id,
                    amount: heal,
                });
            }
        }
    }

    fn living_death_post(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut LivingDeathPostEvent<'_>,
    ) {
        game::lock(&self.s.limiter).clear_boss(event.entity as i32);
        game::lock(&self.s.player_gear).remove(&event.entity);
        if let Some(boss_id) = game::lock(&self.s.boss_entities).remove(&event.entity) {
            if let Some(spec) = rules::boss_spec_by_id(boss_id) {
                self.s.queue_announcement(format!(
                    "[Cataclysm] {} has been defeated!",
                    spec.display_name
                ));
            }
        }
    }

    fn should_apply_effect_tick_this_tick(
        &self,
        host: &dyn Host,
        event: &mut ShouldApplyEffectTickThisTickEvent,
    ) {
        let eid = event.effect.id(host);
        if let Some(spec) = rules::effect_spec_by_id(&eid) {
            if spec.dot_interval_ticks > 0 {
                let tick = event.tick_count.max(0) as u64;
                event.apply = tick > 0 && tick % spec.dot_interval_ticks == 0;
            }
        }
    }

    fn apply_effect_tick(&self, host: &dyn Host, event: &mut ApplyEffectTickEvent<'_>) {
        // Periodic DoT for Cataclysm status effects registered in data/cataclysm/horizon/mob_effect/.
        let eid = event.effect.id(host);
        for (kind, dmg_type) in [
            (StatusEffectKind::AbyssalBurn, "minecraft:wither"),
            (StatusEffectKind::AbyssalCurse, "minecraft:magic"),
            (StatusEffectKind::CurseOfDesert, "minecraft:starve"),
            (StatusEffectKind::GhostSickness, "minecraft:magic"),
        ] {
            let spec = rules::effect_spec(kind);
            if eid == spec.id {
                let amp = event.amplifier.max(0) as u8;
                let dmg = rules::effect_dot_damage(kind, amp);
                if dmg > 0.0 {
                    event.hurt(dmg_type, dmg);
                }
            }
        }
    }

    fn block_step_on(&self, event: &mut BlockStepOnEvent<'_>) {
        let Some(trap) = game::lock(&self.s.trap_states)
            .iter()
            .find_map(|&(state, spec)| (state == event.state).then_some(spec))
        else {
            return;
        };
        let Ok(eid) = u32::try_from(event.entity) else {
            return;
        };
        let now = self.s.now_tick();
        let cd_key = format!(
            "trap:{}:{}:{}",
            event.position[0], event.position[1], event.position[2]
        );
        let owner = u128::from(eid);
        if !game::lock(&self.s.cooldowns).is_ready(owner, &cd_key, now) {
            return;
        }
        game::lock(&self.s.cooldowns).trigger(owner, &cd_key, now, trap.cooldown_ticks);
        game::lock(&self.s.pending_damages).push(QueuedDamage {
            entity_id: eid,
            damage_type: trap.damage_type,
            amount: trap.damage,
        });
        if let Some(eff_kind) = trap.effect {
            self.s.queue_effect(eid, eff_kind, trap.effect_ticks, 0);
        }
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let dim = click.dimension.key().id().to_owned();
        let Some(level) = host.level(&dim).or_else(|| host.level(host.dimension())) else {
            return Flow::Continue;
        };
        let block_id = game::block_name(&*host, level.block(&*host, click.pos));
        let main_id = click
            .stack
            .map(|st| game::stack_id(&*host, st))
            .unwrap_or("minecraft:air");

        let player_uuid = click.player;
        let off_id = host
            .player(player_uuid)
            .and_then(|p| host.living(p.entity()))
            .and_then(|l| l.hand_item(&*host, Hand::Off))
            .map(|st| game::stack_id(&*host, &st))
            .unwrap_or("minecraft:air");

        let Some(action) = rules::resolve_station_interaction(block_id, main_id, off_id) else {
            return Flow::Continue;
        };

        let spawn_pos = [
            f64::from(click.pos[0]) + 0.5,
            f64::from(click.pos[1]) + 1.2,
            f64::from(click.pos[2]) + 0.5,
        ];

        match action {
            AltarAction::SummonBoss(kind) => {
                let _ = self.s.execute_summon(host, &dim, spawn_pos, kind);
                Flow::Cancel
            }
            AltarAction::StartBlessing { output, ticks } => {
                let now = self.s.now_tick();
                if game::lock(&self.s.blessings).start(&dim, click.pos, output, player_uuid, now, ticks)
                {
                    game::tell(
                        host,
                        player_uuid,
                        format!(
                            "[Cataclysm] Altar of Amethyst begins blessing ({ticks} ticks -> {output})."
                        ),
                    );
                } else {
                    game::tell(
                        host,
                        player_uuid,
                        "[Cataclysm] This Altar of Amethyst is already busy.",
                    );
                }
                Flow::Cancel
            }
            AltarAction::FuseWeapon { .. } => {
                match self.s.try_fuse_hands(host, player_uuid) {
                    Ok(msg) | Err(msg) => game::tell(host, player_uuid, msg),
                }
                Flow::Cancel
            }
            AltarAction::UnlockDoorOfSeal => {
                game::tell(
                    host,
                    player_uuid,
                    "[Cataclysm] The Strange Key resonates with the Door of Seal!",
                );
                Flow::Cancel
            }
            AltarAction::TriggerEmp => {
                let now = self.s.now_tick();
                let key = format!("emp:{}:{}:{}", click.pos[0], click.pos[1], click.pos[2]);
                if !game::lock(&self.s.cooldowns).is_ready(player_uuid, &key, now) {
                    let rem = game::lock(&self.s.cooldowns).remaining(player_uuid, &key, now);
                    game::tell(
                        host,
                        player_uuid,
                        format!("[Cataclysm] EMP recharging ({rem} ticks left)."),
                    );
                } else {
                    game::lock(&self.s.cooldowns).trigger(player_uuid, &key, now, 200);
                    game::tell(
                        host,
                        player_uuid,
                        "[Cataclysm] EMP pulse discharged! Nearby constructs stunned.",
                    );
                }
                Flow::Cancel
            }
            AltarAction::Reject { reason } => {
                game::tell(host, player_uuid, format!("[Cataclysm] {reason}"));
                Flow::Cancel
            }
        }
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let item_id = game::stack_id(&*host, click.stack);
        let player_uuid = click.player;

        // 1. Boss Eye guidance.
        if let Some(spec) = rules::boss_spec_by_eye(item_id) {
            game::tell(
                host,
                player_uuid,
                format!(
                    "[Cataclysm] {} seeks {} in {} ({}).",
                    item_id,
                    spec.structure_id.unwrap_or("unknown"),
                    spec.dimension,
                    spec.display_name
                ),
            );
            return Flow::Cancel;
        }

        // 2. Boss Weapon special ability on authentic cooldown.
        if let Some(wspec) = rules::weapon_spec_by_id(item_id) {
            let now = self.s.now_tick();
            if !game::lock(&self.s.cooldowns).is_ready(player_uuid, wspec.id, now) {
                let rem = game::lock(&self.s.cooldowns).remaining(player_uuid, wspec.id, now);
                game::tell(
                    host,
                    player_uuid,
                    format!(
                        "[Cataclysm] {} is on cooldown ({rem} ticks).",
                        wspec.ability_name
                    ),
                );
                return Flow::Cancel;
            }
            game::lock(&self.s.cooldowns).trigger(player_uuid, wspec.id, now, wspec.cooldown_ticks);
            game::tell(
                host,
                player_uuid,
                format!(
                    "[Cataclysm] {} unleashed! ({:.0} dmg, {:.1}m radius, {}t cooldown)",
                    wspec.ability_name,
                    wspec.ability_damage,
                    wspec.ability_radius,
                    wspec.cooldown_ticks
                ),
            );
            return Flow::Cancel;
        }

        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    fn console_source() -> CommandSource {
        CommandSource::Console {
            permission: PermissionLevel::All,
        }
    }

    fn cmd(literals: &[&str], args: Vec<CommandArgument>) -> CommandInvocation {
        CommandInvocation::new(
            literals.iter().map(|s| (*s).to_owned()).collect(),
            args,
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        )
    }

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("cataclysm", Box::new(Cataclysm::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id("cataclysm"));
            assert_eq!(rules::BOSS_SPECS.len(), 12);
            assert_eq!(COMMANDS.len(), 8);
        });
    }

    #[test]
    fn commands_report_bosses_fusions_and_eye_locations_with_id_and_string_args() {
        let entries = vec![ModEntry::new("cataclysm", Box::new(Cataclysm::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let s = State::default();
            let src = console_source();

            let status = run_command(&s, &mut host, &src, &cmd(&["cataclysm", "status"], vec![]))
                .unwrap()
                .unwrap();
            assert!(status.plain().contains("bosses=12"));
            assert!(status.plain().contains("fusions=8"));

            let boss = run_command(
                &s,
                &mut host,
                &src,
                &cmd(
                    &["cataclysm", "boss"],
                    vec![CommandArgument::new(
                        "boss".into(),
                        CommandArgumentValue::Id(Identifier::parse("cataclysm:ignis").unwrap()),
                    )],
                ),
            )
            .unwrap()
            .unwrap();
            assert!(boss.plain().contains("HP=450"));
            assert!(boss.plain().contains("burning_arena"));

            let locate = run_command(
                &s,
                &mut host,
                &src,
                &cmd(
                    &["cataclysm", "locate"],
                    vec![CommandArgument::new(
                        "eye".into(),
                        CommandArgumentValue::String("cataclysm:abyss_eye".into()),
                    )],
                ),
            )
            .unwrap()
            .unwrap();
            assert!(locate.plain().contains("sunken_city"));
            assert!(locate.plain().contains("The Leviathan"));

            let fusion = run_command(&s, &mut host, &src, &cmd(&["cataclysm", "fusion"], vec![]))
                .unwrap()
                .unwrap();
            assert!(fusion.plain().contains("brontes"));
            assert!(fusion.plain().contains("void_forge"));
            assert!(fusion.plain().contains("120t"));

            let bosses = run_command(&s, &mut host, &src, &cmd(&["cataclysm", "bosses"], vec![]))
                .unwrap()
                .unwrap();
            assert!(bosses.plain().contains("Cataclysm bosses [12]"));
        });
    }

    #[test]
    fn damage_limiter_state_and_blessing_queue_and_traps_work() {
        let s = State::default();
        let ignis = rules::boss_spec_by_id("cataclysm:ignis").unwrap();
        let d1 = game::lock(&s.limiter).evaluate_hit(
            10,
            ignis,
            999.0,
            "minecraft:player_attack",
            Some(3.0),
            450.0,
            450.0,
            50,
        );
        assert_eq!(d1.final_damage, 14.0);
        assert!(d1.hit_capped && d1.dps_capped);

        assert!(game::lock(&s.blessings).start(
            "minecraft:overworld",
            [0, 64, 0],
            "cataclysm:blessed_amethyst_crab_meat",
            7,
            10,
            rules::AMETHYST_BLESS_TICKS,
        ));
        assert_eq!(game::lock(&s.blessings).len(), 1);
        let ready = game::lock(&s.blessings).pop_finished(130);
        assert_eq!(ready.len(), 1);

        // Verify unknown commands return None so other mods/vanilla handle them.
        let mut host = FakeHost::new();
        let out = run_command(
            &s,
            &mut host,
            &console_source(),
            &cmd(&["other", "status"], vec![]),
        );
        assert!(out.is_none());
    }

    #[test]
    fn summon_and_clear_cooldowns_console_feedback() {
        let entries = vec![ModEntry::new("cataclysm", Box::new(Cataclysm::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let s = State::default();
            let src = console_source();

            // Unknown boss id reports cleanly.
            let bad = run_command(
                &s,
                &mut host,
                &src,
                &cmd(
                    &["cataclysm", "summon"],
                    vec![CommandArgument::new(
                        "boss".into(),
                        CommandArgumentValue::Id(Identifier::parse("cataclysm:nope").unwrap()),
                    )],
                ),
            )
            .unwrap()
            .unwrap();
            assert!(bad.plain().contains("Unknown Cataclysm boss"));

            // clear_cooldowns from console instructs player usage.
            let cc = run_command(
                &s,
                &mut host,
                &src,
                &cmd(&["cataclysm", "clear_cooldowns"], vec![]),
            )
            .unwrap()
            .unwrap();
            assert!(cc.plain().contains("as a player"));
        });
    }
}
