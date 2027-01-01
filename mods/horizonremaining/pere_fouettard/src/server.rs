//! The server half: goals, the phases each tick (stalking and its bells, the
//! hunt, the sack), the boss bar, the escape counter, natural spawning in
//! the Depths and the summoning bell. The rules are in `logic.rs`; this file
//! applies them through the host.
use crate::logic::{self, Action, Sack, SackTick, StalkMove, TickInput};
use mod_api::{
    ActiveEffect, BossBarColor, BossBarRef, EntityRef, EntityTickPostEvent, Flow, GameMode,
    GoalSpec, Hand, Host, HostSide, InteractionResult, ItemPart, ItemStack, LevelRef,
    LivingDeathEvent, LivingIncomingDamageEvent, MobFilter, PlayerRef, ServerHost, SoundSource,
    SpawnReason, Tag, Text, UseItemEvent, UseOnEvent,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicU32, Ordering},
    },
};

const OVERWORLD: &str = "minecraft:overworld";
const NAME_KEY: &str = "entity.pere_fouettard.pere_fouettard";
const NAME_FALLBACK: &str = "The Whip Father";
/// The zombie's own walking speed, while it stalks.
const STALK_SPEED: f64 = 0.23;
/// A natural spawn is tried this often, in level ticks.
const SPAWN_EVERY: u32 = 200;
/// Removed after this long with no player within `KEEP_RADIUS`.
const LONELY_TICKS: u32 = 30 * 20;
/// On a boss that ticked once, saved with it: seen again under an unknown id,
/// it comes back from an unloaded chunk or a restart.
const KNOWN_TAG: &str = "pere_fouettard_connu";
/// The boss bar counts in thousandths of the maximum health.
const BAR_MAX: i32 = 1000;
const BAR_PREFIX: &str = "pere_fouettard:boss_";
/// The Overworld's ticks: what `Boss::last_seen` is measured in.
static TICKS: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
struct Boss {
    age: u32,
    was_hit: bool,
    last_sack_age: Option<u32>,
    sack: Option<Sack>,
    /// The victim's entity id, to count its hits.
    victim_entity: Option<u32>,
    escaped: bool,
    flee_from: [f64; 3],
    hold_at: Option<[f64; 3]>,
    hunting: bool,
    health: f32,
    max_health: f32,
    bar: Option<BossBarRef>,
    viewers: HashSet<u128>,
    bar_sent: Option<i32>,
    lonely: u32,
    /// Its lasting identity: the entity id changes when its chunk reloads.
    uuid: Option<u128>,
    /// The tick (`TICKS`) it last ticked on.
    last_seen: u32,
}

/// Never held across a call to the host: a hit it deals or takes comes back
/// through `living_incoming_damage`.
static BOSSES: LazyLock<Mutex<HashMap<u32, Boss>>> = LazyLock::new(Mutex::default);

/// A player the boss may hunt, as it stands this tick.
struct Target {
    player: PlayerRef,
    position: [f64; 3],
    eye: [f64; 3],
    look: [f64; 3],
}

fn boss_name() -> Text {
    Text::translate_with_fallback(NAME_KEY, NAME_FALLBACK, Vec::new())
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The unit vector of a yaw and pitch (vanilla `calculateViewVector`).
fn view([yaw, pitch]: [f32; 2]) -> [f64; 3] {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [
        -yaw.sin() * pitch.cos(),
        -pitch.sin(),
        yaw.cos() * pitch.cos(),
    ]
}

/// Away from `from`, horizontally, at `speed` blocks a tick.
fn away(from: [f64; 3], pos: [f64; 3], speed: f64) -> [f64; 3] {
    let (dx, dz) = (pos[0] - from[0], pos[2] - from[2]);
    let len = (dx * dx + dz * dz).sqrt();
    if len < 1e-3 {
        return [speed, 0.0, 0.0];
    }
    [dx / len * speed, 0.0, dz / len * speed]
}

fn alive(host: &dyn Host, entity: EntityRef) -> bool {
    host.living(entity)
        .and_then(|l| l.health(host))
        .is_some_and(|health| health > 0.0)
}

/// The real players of a level, alive, in survival or adventure.
fn targets(host: &dyn ServerHost, level: LevelRef) -> Vec<Target> {
    host.players()
        .server_players()
        .into_iter()
        .filter(|p| p.level(host).map(LevelRef::dimension) == Some(level.dimension()))
        .filter(|p| {
            matches!(
                p.game_mode(host),
                Some(GameMode::Survival | GameMode::Adventure)
            ) && p.is_fake(host) != Some(true)
                && alive(host, p.entity())
        })
        .filter_map(|player| {
            let entity = player.entity();
            Some(Target {
                player,
                position: entity.position(host)?,
                eye: entity.eye_position(host)?,
                look: view(entity.rotation(host)?),
            })
        })
        .collect()
}

fn player(host: &dyn ServerHost, uuid: u128) -> Option<PlayerRef> {
    host.players()
        .server_players()
        .into_iter()
        .find(|p| p.uuid() == uuid)
}

fn sound(
    host: &mut dyn ServerHost,
    level: LevelRef,
    id: &str,
    pos: [f64; 3],
    vol: f32,
    pitch: f32,
) {
    let _ = level.play_sound(host, id, pos, SoundSource::Hostile, vol, pitch);
}

fn bells(host: &mut dyn ServerHost, level: LevelRef, pos: [f64; 3]) {
    sound(
        host,
        level,
        "minecraft:block.note_block.bell",
        pos,
        1.2,
        1.6,
    );
    sound(host, level, "minecraft:block.chain.step", pos, 1.0, 0.8);
}

fn sack_effects(host: &mut dyn ServerHost, victim: PlayerRef, on: bool) {
    let Some(living) = host.living(victim.entity()) else {
        return;
    };
    for (id, amplifier) in [("minecraft:blindness", 0), ("minecraft:slowness", 3)] {
        let Some(key) = host.effect_key(id) else {
            continue;
        };
        if on {
            let ticks = logic::SACK_HOLD as i32 + 20;
            let effect = ActiveEffect::new(key, ticks, amplifier, false, false, true);
            let _ = living.add_effect(host, &effect);
        } else {
            let _ = living.remove_effect(host, key);
        }
    }
}

fn set_goals(host: &mut dyn ServerHost, entity: EntityRef) {
    let Some(mob) = host.mob(entity) else { return };
    let _ = mob.reset_goals(host);
    let goals = [
        (0, GoalSpec::Float),
        (
            2,
            GoalSpec::MeleeAttack {
                speed: 1.0,
                follow_unseen: true,
            },
        ),
        (
            5,
            GoalSpec::Stroll {
                speed: 0.8,
                interval: 120,
                water_avoiding: Some(0.001),
                swim: false,
                flying: false,
            },
        ),
        (
            6,
            GoalSpec::LookAtPlayer {
                range: 16.0,
                probability: 0.02,
                only_horizontal: false,
                mobs: false,
                only: None,
            },
        ),
        (7, GoalSpec::RandomLookAround),
    ];
    for (priority, goal) in &goals {
        let _ = mob.add_goal(host, *priority, goal);
    }
    let _ = mob.add_target_goal(host, 1, &GoalSpec::HurtByTarget { alert: false });
    let nearest = GoalSpec::NearestTarget {
        prey: MobFilter::Player,
        must_see: false,
        must_reach: false,
        interval: 10,
    };
    let _ = mob.add_target_goal(host, 2, &nearest);
}

fn remove_bar(host: &mut dyn ServerHost, boss: &mut Boss) {
    if let Some(bar) = boss.bar.take() {
        let _ = bar.remove(host);
    }
    boss.viewers.clear();
    boss.bar_sent = None;
}

/// The boss of this entity, taken out of the map for its tick. `None` when it
/// isn't to be followed.
fn take(host: &mut dyn ServerHost, id: u32, entity: EntityRef, now: u32) -> Option<Boss> {
    if let Some(boss) = BOSSES.lock().ok()?.remove(&id) {
        return Some(boss);
    }
    // Its death animation still ticks after `living_death` forgot it.
    if !alive(host, entity) {
        return None;
    }
    let uuid = entity.uuid(host);
    let tagged = entity
        .tags(host)
        .is_some_and(|tags| tags.iter().any(|t| t == KNOWN_TAG));
    let others: Vec<logic::Known> = BOSSES
        .lock()
        .ok()?
        .iter()
        .map(|(id, b)| logic::Known {
            id: *id,
            uuid: b.uuid,
            last_seen: b.last_seen,
        })
        .collect();
    let mut boss = Boss {
        health: logic::MAX_HEALTH,
        max_health: logic::MAX_HEALTH,
        uuid,
        ..Boss::default()
    };
    match logic::arrival(&others, uuid, tagged, now) {
        logic::Arrival::Duplicate => {
            let _ = entity.discard(host);
            return None;
        }
        logic::Arrival::Moved(old) => {
            if let Some(same) = BOSSES.lock().ok()?.remove(&old) {
                boss = same;
                boss.hold_at = None;
            }
        }
        // Back from an unloaded chunk already wounded: the fight goes on.
        logic::Arrival::Fresh => {
            let living = host.living(entity)?;
            boss.was_hit = tagged && living.health(host)? < living.max_health(host)?;
        }
    }
    if !tagged {
        let _ = entity.add_tag(host, KNOWN_TAG);
    }
    set_goals(host, entity);
    if let Some(mob) = host.mob(entity) {
        let _ = mob.set_persistence_required(host);
    }
    Some(boss)
}

pub fn entity_tick_post(host: &mut dyn ServerHost, event: &mut EntityTickPostEvent<'_>) {
    if !logic::is_boss(event.kind) {
        return;
    }
    let id = event.entity;
    let Some(entity) = host.entity(id) else {
        return;
    };
    let (Some(pos), Some(level)) = (entity.position(host), entity.level(host)) else {
        return;
    };
    let now = TICKS.load(Ordering::Relaxed);
    let Some(mut boss) = take(host, id, entity, now) else {
        return;
    };
    boss.last_seen = now;
    if advance(host, &mut boss, entity, level, pos) {
        if let Ok(mut map) = BOSSES.lock() {
            map.insert(id, boss);
        }
    } else {
        release(host, &mut boss);
        remove_bar(host, &mut boss);
        let _ = entity.discard(host);
    }
}

/// One tick of a followed boss; `false` when it has been alone too long.
fn advance(
    host: &mut dyn ServerHost,
    boss: &mut Boss,
    entity: EntityRef,
    level: LevelRef,
    pos: [f64; 3],
) -> bool {
    let players = targets(host, level);
    let at = [pos[0], pos[1] + logic::EYE_HEIGHT, pos[2]];
    let nearest = players
        .iter()
        .map(|p| (distance(p.position, pos), p))
        .min_by(|a, b| a.0.total_cmp(&b.0));

    boss.age = boss.age.saturating_add(1);
    let living = host.living(entity);
    if let Some(living) = living {
        boss.health = living.health(host).unwrap_or(boss.health);
        boss.max_health = living
            .max_health(host)
            .filter(|m| *m > 0.0)
            .unwrap_or(boss.max_health);
        if boss.age == 1 {
            let _ = living.set_attribute_base(host, "minecraft:movement_speed", STALK_SPEED);
        }
    }

    // The escape, counted by `living_incoming_damage`.
    if boss.escaped {
        boss.escaped = false;
        release(host, boss);
    }
    let input = TickInput {
        age: boss.age,
        was_hit: boss.was_hit,
        ticks_since_sack: boss.last_sack_age.map_or(u32::MAX, |t| boss.age - t),
        nearest: nearest.map(|(d, p)| (d, logic::watched(p.eye, p.look, at))),
    };
    match logic::tick(&input, boss.sack.as_mut()) {
        Action::Idle => boss.hold_at = None,
        Action::Stalk { step, bell } => {
            match step {
                StalkMove::Hide | StalkMove::Hold => {
                    // Stands still: put back where it stopped.
                    let hold = *boss.hold_at.get_or_insert(pos);
                    let _ = entity.teleport_to(host, hold, None);
                }
                StalkMove::Close => boss.hold_at = None,
                StalkMove::Back => {
                    boss.hold_at = None;
                    if let Some((_, p)) = nearest {
                        let _ = entity.push(host, away(p.position, pos, 0.12));
                    }
                }
            }
            if bell {
                bells(host, level, pos);
            }
        }
        Action::Hunt { grab } => {
            boss.hold_at = None;
            if !boss.hunting {
                boss.hunting = true;
                if let Some(living) = living {
                    let speed = logic::HUNT_SPEED;
                    let _ = living.set_attribute_base(host, "minecraft:movement_speed", speed);
                }
                bells(host, level, pos);
            }
            if let (true, Some((_, p))) = (grab, nearest) {
                boss.sack = Some(Sack::new(p.player.uuid(), boss.max_health));
                boss.victim_entity = Some(p.player.entity().id());
                boss.last_sack_age = Some(boss.age);
                boss.flee_from = p.position;
                sack_effects(host, p.player, true);
                sound(host, level, "minecraft:item.bundle.insert", pos, 1.5, 0.6);
            }
        }
        Action::Carry(SackTick::Hold { hurt }) => {
            let victim = boss
                .sack
                .and_then(|s| players.iter().find(|p| p.player.uuid() == s.victim));
            if let Some(victim) = victim {
                let victim = victim.player.entity();
                // Held against its back, and carried off.
                let _ = victim.teleport_to(host, [pos[0], pos[1] + 0.5, pos[2]], None);
                if hurt > 0.0 {
                    let by = Some(entity);
                    let _ = victim.hurt(host, "minecraft:mob_attack", hurt, by, by);
                }
                let _ = entity.push(host, away(boss.flee_from, pos, 0.2));
            } else {
                release(host, boss);
            }
        }
        Action::Carry(SackTick::Release) => release(host, boss),
    }

    boss_bar(host, boss, entity.id(), &players, pos);

    // Kept while a player is near; removed after a while alone.
    if logic::keep(nearest.map(|(d, _)| d)) {
        boss.lonely = 0;
    } else {
        boss.lonely += 1;
    }
    boss.lonely < LONELY_TICKS
}

/// Lets the victim out of the sack.
fn release(host: &mut dyn ServerHost, boss: &mut Boss) {
    let Some(sack) = boss.sack.take() else { return };
    boss.victim_entity = None;
    if let Some(victim) = player(host, sack.victim) {
        sack_effects(host, victim, false);
    }
}

/// One red bar per boss, on every player within 64 blocks.
fn boss_bar(
    host: &mut dyn ServerHost,
    boss: &mut Boss,
    entity: u32,
    players: &[Target],
    pos: [f64; 3],
) {
    let near: HashSet<u128> = players
        .iter()
        .filter(|p| distance(p.position, pos) < logic::KEEP_RADIUS)
        .map(|p| p.player.uuid())
        .collect();
    if near.is_empty() {
        // Bars are saved with the world: none is left without a viewer.
        remove_bar(host, boss);
        return;
    }
    if boss.bar.is_none() {
        let id = format!("{BAR_PREFIX}{:032x}", boss.uuid.unwrap_or(entity.into()));
        boss.bar = open_bar(host, &id);
    }
    let Some(bar) = boss.bar else { return };
    let progress = (boss.health / boss.max_health.max(1.0)).clamp(0.0, 1.0);
    let value = (progress * BAR_MAX as f32).round() as i32;
    if boss.bar_sent != Some(value) {
        boss.bar_sent = Some(value);
        let _ = bar.set_value(host, value);
    }
    for uuid in boss.viewers.difference(&near) {
        if let Some(gone) = player(host, *uuid) {
            let _ = bar.remove_player(host, gone);
        }
    }
    for p in players {
        let uuid = p.player.uuid();
        if near.contains(&uuid) && !boss.viewers.contains(&uuid) {
            let _ = bar.add_player(host, p.player);
        }
    }
    boss.viewers = near;
}

fn open_bar(host: &mut dyn ServerHost, id: &str) -> Option<BossBarRef> {
    let bar = match host.create_boss_bar(id, boss_name()).ok()? {
        Some(bar) => bar,
        // Left in the save by a crash.
        None => host.boss_bar(id)?,
    };
    let _ = bar.set_color(host, BossBarColor::Red);
    let _ = bar.set_max(host, BAR_MAX);
    let _ = bar.set_darken_screen(host, true);
    let _ = bar.set_create_world_fog(host, true);
    Some(bar)
}

pub fn living_incoming_damage(event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    if !logic::is_boss(event.kind) {
        return Flow::Continue;
    }
    let (Ok(id), Ok(mut map)) = (u32::try_from(event.entity), BOSSES.lock()) else {
        return Flow::Continue;
    };
    let Some(boss) = map.get_mut(&id) else {
        return Flow::Continue;
    };
    let causing = u32::try_from(event.source.causing).ok();
    let direct = u32::try_from(event.source.direct).ok();
    if causing.is_some() {
        boss.was_hit = true;
    }
    let by_victim = boss.victim_entity.is_some() && [causing, direct].contains(&boss.victim_entity);
    if by_victim
        && boss
            .sack
            .as_mut()
            .is_some_and(|s| s.struck(event.container.new_damage()))
    {
        boss.escaped = true;
    }
    Flow::Continue
}

pub fn living_death(host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
    if !logic::is_boss(event.kind) {
        return Flow::Continue;
    }
    let boss = BOSSES.lock().ok().and_then(|mut m| m.remove(&event.entity));
    let Some(mut boss) = boss else {
        return Flow::Continue;
    };
    release(host, &mut boss);
    remove_bar(host, &mut boss);
    // The 50 XP, on top of the loot table.
    if let Some(entity) = host.entity(event.entity) {
        if let (Some(pos), Some(level)) = (entity.position(host), entity.level(host)) {
            let xp = logic::DEATH_XP as u32;
            let _ = level.award_experience(host, pos[0], pos[1] + 0.5, pos[2], xp);
            sound(host, level, "minecraft:block.bell.resonate", pos, 2.0, 0.7);
        }
    }
    Flow::Continue
}

/// A boss whose chunk unloaded ticks no more: its victim is let go, its bar
/// taken down, and the bell and the natural spawns are free again.
fn forget_unloaded(host: &mut dyn ServerHost, now: u32) {
    let gone: Vec<Boss> = match BOSSES.lock() {
        Ok(mut map) => map
            .extract_if(|_, b| logic::unloaded(b.last_seen, now))
            .map(|(_, b)| b)
            .collect(),
        Err(_) => return,
    };
    for mut boss in gone {
        release(host, &mut boss);
        remove_bar(host, &mut boss);
    }
    // Custom bars are saved with the world: one left by a stop goes away, and
    // its boss opens a new one when it ticks again.
    let open: Vec<BossBarRef> = match BOSSES.lock() {
        Ok(map) => map.values().filter_map(|b| b.bar).collect(),
        Err(_) => return,
    };
    for bar in host.boss_bars() {
        let ours = bar.id(host).is_some_and(|id| id.starts_with(BAR_PREFIX));
        if ours && !open.contains(&bar) {
            let _ = bar.remove(host);
        }
    }
}

fn one_alive() -> bool {
    BOSSES.lock().map(|m| !m.is_empty()).unwrap_or(true)
}

fn passable(block: &str) -> bool {
    matches!(
        logic::kind_id(block),
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:snow"
            | "minecraft:short_grass"
            | "minecraft:fern"
    )
}

/// The block's id, empty when its chunk isn't loaded.
fn block(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> String {
    level
        .block(host, pos)
        .map(|b| b.id(host).as_str().to_owned())
        .unwrap_or_default()
}

/// Standing room for 3 blocks over a solid block near `x, z`, from `y + 12`
/// down to `y - 12`.
fn ground(block: impl Fn([i32; 3]) -> String, [x, y, z]: [i32; 3]) -> Option<[f64; 3]> {
    (y - 12..=y + 12).rev().find_map(|y| {
        let below = block([x, y - 1, z]);
        let free = (0..3).all(|dy| passable(&block([x, y + dy, z])));
        let solid = !below.is_empty()
            && !passable(&below)
            && !below.contains("water")
            && !below.contains("lava");
        (free && solid).then_some([f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5])
    })
}

/// Its goals and persistence are set on its first tick.
fn summon_boss(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [f64; 3],
    reason: SpawnReason,
) -> bool {
    let spawned = level.spawn_mob(host, logic::KIND, pos, reason).is_some();
    if spawned {
        bells(host, level, pos);
    }
    spawned
}

/// A cheap hash to scatter spawn spots.
fn mix(a: u64) -> u64 {
    let mut h = a.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 31;
    h.wrapping_mul(0xBF58_476D_1CE4_E5B9)
}

fn floor(pos: [f64; 3]) -> [i32; 3] {
    pos.map(|c| c.floor() as i32)
}

/// Each tick of the Overworld.
pub fn overworld_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let now = TICKS.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    if now % 20 == 0 {
        forget_unloaded(host, now);
    }
    if now % SPAWN_EVERY != 0 || one_alive() {
        return;
    }
    let Some(day_time) = level.day_time(host) else {
        return;
    };
    let seed = level.seed(host).unwrap_or(0);
    if !logic::is_night(day_time) || !logic::night_drawn(seed, day_time) {
        return;
    }
    for target in targets(host, level) {
        let feet = floor(target.position);
        let snowy = logic::is_snowy(
            &block(host, level, [feet[0], feet[1] - 1, feet[2]]),
            &block(host, level, feet),
            level.biome_at(host, feet).as_deref(),
        );
        let check = logic::SpawnCheck {
            overworld: true,
            day_time,
            snowy,
            pos: target.position,
            one_nearby: false,
            night_drawn: true,
        };
        if !logic::may_spawn(&check) {
            continue;
        }
        let angle = (mix(u64::from(now) ^ target.player.uuid() as u64) % 360) as f64;
        let (sin, cos) = angle.to_radians().sin_cos();
        let near = floor([
            target.position[0] + cos * 30.0,
            target.position[1],
            target.position[2] + sin * 30.0,
        ]);
        let Some(spot) = ground(|p| block(host, level, p), near) else {
            continue;
        };
        if logic::in_depths(spot[0], spot[2])
            && summon_boss(host, level, spot, SpawnReason::Natural)
        {
            return;
        }
    }
}

/// The custom name as `is_grelot` compares it: a plain text, or the
/// translation key of a translated one.
fn plain_name(name: &Tag) -> Option<String> {
    match name {
        Tag::String(text) => Some(text.to_string_lossy()),
        Tag::Compound(parts) => {
            let part = parts
                .get(&"translate".into())
                .or_else(|| parts.get(&"text".into()))?;
            matches!(part, Tag::String(_)).then(|| plain_name(part))?
        }
        _ => None,
    }
}

fn custom_name(stack: &ItemStack) -> Option<String> {
    plain_name(
        stack
            .components()?
            .as_nbt()
            .get(&"minecraft:custom_name".into())?,
    )
}

/// The summoning bell, used in the air or on a block (it isn't placed).
pub struct Grelot;

#[mod_api::horizon_part]
impl ItemPart for Grelot {
    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        ring(host, event.stack, event.hand)
    }

    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        ring(host, event.stack, event.hand)
    }
}

fn ring(host: HostSide<'_>, stack: &ItemStack, hand: Hand) -> Option<InteractionResult> {
    // The part is on every bell: only the boss's own is taken over.
    if !logic::is_grelot(logic::GRELOT_ITEM, custom_name(stack).as_deref()) {
        return None;
    }
    // The client only keeps the bell from being placed.
    let HostSide::Server(host) = host else {
        return Some(InteractionResult::Success);
    };
    let player = host.players().acting_player()?;
    let entity = player.entity();
    let (level, position) = (entity.level(host)?, entity.position(host)?);
    let overworld = host.level(OVERWORLD).map(LevelRef::dimension) == Some(level.dimension());
    let day_time = level.day_time(host).unwrap_or(0);
    if !logic::may_summon(overworld, day_time, one_alive()) {
        sound(
            host,
            level,
            "minecraft:block.note_block.bell",
            position,
            0.4,
            0.5,
        );
        return Some(InteractionResult::Fail);
    }
    let look = view(entity.rotation(host)?);
    let ahead = floor([
        position[0] + look[0] * 6.0,
        position[1],
        position[2] + look[2] * 6.0,
    ]);
    let spot = ground(|p| block(host, level, p), ahead).unwrap_or(position);
    let summoned = summon_boss(host, level, spot, SpawnReason::MobSummoned);
    if summoned && player.game_mode(host) != Some(GameMode::Creative) {
        if let Some(living) = host.living(entity) {
            let rest = stack.clone().shrink(1);
            let _ = living.set_hand_item(host, hand, rest);
        }
    }
    Some(InteractionResult::Success)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::Compound;

    #[test]
    fn the_bell_is_known_by_its_key_or_its_plain_name() {
        let mut name = Compound::new();
        name.insert(
            "translate".into(),
            Tag::String(logic::GRELOT_NAMES[0].into()),
        );
        name.insert("fallback".into(), Tag::String("x".into()));
        let named = |tag: &Tag| logic::is_grelot(logic::GRELOT_ITEM, plain_name(tag).as_deref());
        assert!(named(&Tag::Compound(name)));
        assert!(named(&Tag::String("Whip Father's Bell".into())));
        assert!(!named(&Tag::String("Bell".into())));
        assert!(!named(&Tag::Int(1)));
    }

    #[test]
    fn it_stands_on_solid_ground_with_room_above() {
        let world = |floor: &'static str| {
            move |[_, y, _]: [i32; 3]| {
                let id = if y < 64 { floor } else { "minecraft:air" };
                id.to_owned()
            }
        };
        let at = [2000, 66, -5];
        let spot = ground(world("minecraft:snow_block"), at);
        assert_eq!(spot, Some([2000.5, 64.0, -4.5]));
        assert_eq!(ground(world("minecraft:water"), at), None);
        // An unloaded chunk is no ground.
        assert_eq!(ground(world(""), at), None);
    }

    #[test]
    fn directions() {
        let south = view([0.0, 0.0]);
        assert!(distance(south, [0.0, 0.0, 1.0]) < 1e-9);
        assert_eq!(away([0.0; 3], [3.0, 9.0, 4.0], 0.5), [0.3, 0.0, 0.4]);
        assert_eq!(away([0.0; 3], [0.0; 3], 0.5), [0.5, 0.0, 0.0]);
    }
}
