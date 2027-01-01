//! Every creature's habits: goals, on-hit effects, immunities, trades. Bosses are in `bosses`.
use crate::bosses::{self, Boss};
use crate::rage::Rage;
use crate::util::*;
use mod_api::{
    self, DamageContainer, EntityInteractEvent, EntityPart, EntityRef, Flow, Goal, GoalContext, GoalFlags, GoalRegistrar, GoalSpec, Hand,
    Heightmap, Host, HurtSource, InteractionResult, ItemCost, LevelRef, LivingRef, MerchantOffer, MerchantRef, MobFilter, MobRef,
    Registrar, ServerHost, SpawnLight, SpawnPlacementRule, SpawnPlacementType, Text,
};
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

/// What the server remembers of one of the mod's creatures while it is loaded.
struct Tracked {
    dimension: &'static str,
    kind: String,
    mind: Mind,
}
enum Mind {
    Boss(Box<Boss>),
    Dragon(Rage),
    Creeper { lurking: bool },
    Enderman { cooldown: i32 },
    Aurochs { love: i32, rest: i32 },
    Errant { shy: Option<bool> },
    Shade,
    Golem,
    Plain,
}
static MOBS: Mutex<Option<HashMap<u32, Tracked>>> = Mutex::new(None);

/// What a damage hook saw, dealt with at the end of the level's tick, when the world can be changed.
enum Event {
    /// `by` hurt `victim`.
    Hit {
        by: u32,
        victim: u32,
    },
    /// A shield or a shell took a blow.
    Blocked(u32),
    Shattered(u32),
}
static EVENTS: Mutex<Vec<Event>> = Mutex::new(vec![]);

pub fn register(registrar: &mut dyn Registrar) {
    #[cfg(not(target_family = "wasm"))]
    registrar.entity_part("papillon_end:void_guardian", Hunter);
    // Where natural spawns may stand, and in what light.
    let ground = |light| (SpawnPlacementType::OnGround, light);
    let rules = [
        ("void_ray", (SpawnPlacementType::NoRestrictions, SpawnLight::Any)),
        ("dawn_jelly", (SpawnPlacementType::InWater, SpawnLight::Any)),
        ("builder_sentinel", ground(SpawnLight::Dark)),
        ("builder_specter", ground(SpawnLight::Dark)),
        ("crystal_enderman", ground(SpawnLight::Any)),
        ("void_creeper", ground(SpawnLight::Any)),
        ("obsidian_beetle", ground(SpawnLight::Any)),
        ("frost_stalker", ground(SpawnLight::Any)),
        ("cinder_wraith", ground(SpawnLight::Any)),
        ("amber_golem", ground(SpawnLight::Any)),
        ("aurochs", ground(SpawnLight::Any)),
        ("dawn_sprite", ground(SpawnLight::Any)),
    ];
    for (name, (placement, light)) in rules {
        let rule =
            SpawnPlacementRule { placement, heightmap: Heightmap::MotionBlockingNoLeaves, spawnable_on: None, light, biome_tag: None };
        // A refusal already stops the mod from loading, with its reason.
        let _ = registrar.declare_spawn_placement(name, rule);
    }
}

/// The Void Guardian walks up to its target; its blade is `bosses`' business.
struct Hunter;
#[mod_api::horizon_part]
impl EntityPart for Hunter {
    fn register_goals(&self, goals: &mut GoalRegistrar<'_>) {
        goals.add_goal(2, Chase(0));
    }
}
struct Chase(i32);
impl Goal for Chase {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE.union(GoalFlags::LOOK)
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        cx.mob().target(cx.host()).is_some_and(|t| t.alive(cx.host()) == Some(true))
    }
    fn stop(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
    }
    fn requires_update_every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        let Some(target) = cx.mob().target(cx.host()) else { return };
        let Some(at) = target.entity().position(cx.host()) else { return };
        cx.look_at(target.entity().eye_position(cx.host()).unwrap_or(at));
        self.0 -= 1;
        if self.0 <= 0 {
            self.0 = 10;
            cx.move_to(at, 1.0);
        }
    }
}

const MONSTERS: [&str; 26] = [
    "minecraft:zombie",
    "minecraft:husk",
    "minecraft:drowned",
    "minecraft:zombie_villager",
    "minecraft:skeleton",
    "minecraft:stray",
    "minecraft:bogged",
    "minecraft:wither_skeleton",
    "minecraft:spider",
    "minecraft:cave_spider",
    "minecraft:silverfish",
    "minecraft:endermite",
    "minecraft:witch",
    "minecraft:slime",
    "minecraft:pillager",
    "minecraft:vindicator",
    "minecraft:evoker",
    "minecraft:vex",
    "minecraft:ravager",
    "papillon_end:void_creeper",
    "papillon_end:obsidian_beetle",
    "papillon_end:frost_stalker",
    "papillon_end:cinder_wraith",
    "papillon_end:builder_sentinel",
    "papillon_end:builder_specter",
    "papillon_end:builder_colossus",
];

fn stroll(speed: f64) -> GoalSpec {
    GoalSpec::Stroll { speed, interval: 120, water_avoiding: Some(0.001), swim: false, flying: false }
}
fn watch(range: f32) -> GoalSpec {
    GoalSpec::LookAtPlayer { range, probability: 0.02, only_horizontal: false, mobs: false, only: None }
}
fn hunt_players(must_see: bool) -> GoalSpec {
    GoalSpec::NearestTarget { prey: MobFilter::Player, must_see, must_reach: false, interval: 10 }
}
fn melee(speed: f64, follow_unseen: bool) -> GoalSpec {
    GoalSpec::MeleeAttack { speed, follow_unseen }
}
/// The template's own goals `kind` keeps, by a part of their id; none when it keeps them all.
fn kept_goals(kind: &str) -> Option<&'static str> {
    match kind {
        "errant" | "errant_smith" | "errant_gardener" => Some("trad"),
        "void_ray" | "crystal_enderman" | "obsidian_beetle" | "frost_stalker" | "cinder_wraith" | "builder_specter" | "dawn_sprite" => None,
        // No goal has this in its id: they all go.
        _ => Some("\0"),
    }
}
type Goals = Vec<(i32, GoalSpec)>;
/// The goals and the target goals `kind` gets, with their priorities.
fn goals_of(kind: &str) -> (Goals, Goals) {
    let retaliate = || (1, GoalSpec::HurtByTarget { alert: false });
    match kind {
        "errant" | "errant_smith" | "errant_gardener" => {
            (vec![(0, GoalSpec::Float), (1, GoalSpec::Panic { speed: 0.6, water_range: None }), (8, stroll(0.35)), (9, watch(3.0))], vec![])
        }
        "void_creeper" => (
            vec![(1, GoalSpec::Float), (2, melee(1.15, false)), (5, stroll(0.7)), (6, watch(8.0)), (7, GoalSpec::RandomLookAround)],
            vec![retaliate(), (2, hunt_players(true))],
        ),
        "builder_sentinel" | "builder_colossus" => (
            vec![(0, GoalSpec::Float), (2, melee(1.0, true)), (6, stroll(0.6)), (7, watch(8.0)), (8, GoalSpec::RandomLookAround)],
            vec![retaliate(), (2, hunt_players(true))],
        ),
        "void_guardian" => {
            (vec![(0, GoalSpec::Float), (7, watch(16.0)), (8, GoalSpec::RandomLookAround)], vec![retaliate(), (2, hunt_players(false))])
        }
        "void_shade" => (vec![(0, GoalSpec::Float), (2, melee(1.0, true))], vec![(1, hunt_players(false))]),
        "crystal_enderman" => (vec![], vec![(1, hunt_players(true))]),
        "amber_golem" => (
            vec![(0, GoalSpec::Float), (1, melee(1.0, true)), (6, stroll(0.6)), (7, watch(6.0)), (8, GoalSpec::RandomLookAround)],
            vec![
                retaliate(),
                (
                    2,
                    GoalSpec::NearestTarget {
                        prey: MobFilter::Species(MONSTERS.map(str::to_owned).to_vec()),
                        must_see: true,
                        must_reach: false,
                        interval: 5,
                    },
                ),
            ],
        ),
        "aurochs" => (
            vec![
                (0, GoalSpec::Float),
                (1, GoalSpec::Panic { speed: 2.0, water_range: None }),
                (3, GoalSpec::Tempt { speed: 1.25, items: vec!["minecraft:wheat".into()], can_scare: false }),
                (4, GoalSpec::FollowParent { speed: 1.25 }),
                (5, stroll(1.0)),
                (6, watch(6.0)),
                (7, GoalSpec::RandomLookAround),
            ],
            vec![],
        ),
        "dawn_jelly" => (vec![(4, GoalSpec::Stroll { speed: 1.0, interval: 40, water_avoiding: None, swim: true, flying: false })], vec![]),
        _ => (vec![], vec![]),
    }
}

fn mind_of(kind: &str) -> Mind {
    if let Some(boss) = Boss::of(kind) {
        return Mind::Boss(Box::new(boss));
    }
    match kind {
        "void_creeper" => Mind::Creeper { lurking: false },
        "crystal_enderman" => Mind::Enderman { cooldown: 60 },
        "aurochs" => Mind::Aurochs { love: 0, rest: 0 },
        "errant" | "errant_smith" | "errant_gardener" => Mind::Errant { shy: None },
        "void_shade" => Mind::Shade,
        "amber_golem" => Mind::Golem,
        _ => Mind::Plain,
    }
}

/// At most this many jellies in one patch of sea: they swim, so nothing else keeps their number down.
const JELLIES: usize = 6;

pub fn joined(host: &mut dyn ServerHost, id: u32, kind: &str, dimension: &str, at: V3, from_disk: bool) -> Flow {
    if kind == "minecraft:ender_dragon"
        && let Some(level) = host.level(dimension)
    {
        let dragon = Tracked { dimension: level.dimension_id(), kind: kind.to_owned(), mind: Mind::Dragon(Rage::default()) };
        lock(&MOBS).get_or_insert_default().insert(id, dragon);
    }
    let Some(kind) = ours(kind) else { return Flow::Continue };
    let (Some(entity), Some(level)) = (host.entity(id), host.level(dimension)) else { return Flow::Continue };
    let Some(living) = host.living(entity) else { return Flow::Continue };
    if kind == "dawn_jelly" && !from_disk {
        let near = level.entities_in(host, at.map(|v| v - 24.0), at.map(|v| v + 24.0)).unwrap_or_default();
        let jellies = near.iter().filter(|e| e.id() != id && e.kind(host).is_some_and(|k| k.id(host) == "papillon_end:dawn_jelly")).count();
        if jellies >= JELLIES {
            return Flow::Cancel;
        }
    }
    let mob = MobRef::new(living.entity());
    if let Some(kept) = kept_goals(kind) {
        for goal in mob.goals(host).unwrap_or_default() {
            // `Chase` is ours: `Hunter` gave it at the mob's construction.
            if !goal.id.contains(kept) && !goal.id.to_lowercase().contains("chase") {
                mob.remove_goal(host, goal.id);
            }
        }
        for goal in mob.target_goals(host).unwrap_or_default() {
            mob.remove_target_goal(host, goal.id);
        }
    }
    let (goals, targets) = goals_of(kind);
    for (priority, goal) in goals {
        mob.add_goal(host, priority, &goal);
    }
    for (priority, goal) in targets {
        mob.add_target_goal(host, priority, &goal);
    }
    let mind = mind_of(kind);
    if let Mind::Boss(boss) = &mind {
        boss.prepare(host, entity);
    }
    lock(&MOBS).get_or_insert_default().insert(id, Tracked { dimension: level.dimension_id(), kind: kind.to_owned(), mind });
    Flow::Continue
}
pub fn left(host: &mut dyn ServerHost, id: u32) {
    let gone = lock(&MOBS).as_mut().and_then(|m| m.remove(&id));
    if gone.is_some_and(|m| matches!(m.mind, Mind::Boss(_))) {
        bosses::remove_bar(host, id);
    }
}
pub fn server_stopped() {
    *lock(&MOBS) = None;
    lock(&EVENTS).clear();
}
fn kind_of(id: i32) -> Option<String> {
    let id = u32::try_from(id).ok()?;
    Some(lock(&MOBS).as_ref()?.get(&id)?.kind.clone())
}

/// One tick of every creature of `level`.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dimension = level.dimension_id();
    let events = std::mem::take(&mut *lock(&EVENTS));
    for event in events {
        settle(host, event);
    }
    let ids: Vec<u32> = lock(&MOBS).iter().flatten().filter(|(_, m)| m.dimension == dimension).map(|(id, _)| *id).collect();
    for id in ids {
        // Out of the map while it acts: what it does calls our own hooks again.
        let Some(mut mob) = lock(&MOBS).as_mut().and_then(|m| m.remove(&id)) else { continue };
        let Some(living) = host.entity(id).and_then(|e| host.living(e)) else { continue };
        act(host, level, living, &mut mob);
        if living.entity().is_alive(host).is_some() {
            lock(&MOBS).get_or_insert_default().insert(id, mob);
        } else if matches!(mob.mind, Mind::Boss(_)) {
            bosses::remove_bar(host, id);
        }
    }
}

fn act(host: &mut dyn ServerHost, level: LevelRef, living: LivingRef, mob: &mut Tracked) {
    let entity = living.entity();
    let Some(at) = entity.position(host) else { return };
    // The Ender Dragon has none.
    let age = entity.tick_count(host).unwrap_or_default();
    let alive = living.alive(host) == Some(true);
    match &mut mob.mind {
        Mind::Boss(boss) => boss.tick(host, level, living),
        Mind::Dragon(rage) => rage.tick(host, level, living),
        _ if !alive => {}
        Mind::Creeper { lurking } => {
            let in_goo = level.block(host, block_of(at)).is_some_and(|b| Some(b) == host.block_key("papillon_end:void_goo"));
            let hide = in_goo && MobRef::new(living.entity()).target(host).is_none();
            if hide != *lurking {
                *lurking = hide;
                entity.set_invisible(host, hide);
                entity.set_silent(host, hide);
                if !hide {
                    particles(host, level, "reverse_portal", add(at, [0.0, 0.3, 0.0]), 30, [0.5, 0.3, 0.5], 0.05);
                    hostile_sound(host, level, "block.honey_block.slide", at, 1.5, 0.5);
                }
            }
        }
        Mind::Enderman { cooldown } => {
            *cooldown -= 1;
            let Some(target) = MobRef::new(living.entity()).target(host).filter(|_| *cooldown <= 0) else { return };
            let (Some(goal), Some(eye)) = (target.entity().position(host), entity.eye_position(host)) else { return };
            let aim = sub(add(goal, [0.0, 0.9, 0.0]), eye);
            let away = len(sub(goal, at));
            if !(4.0..20.0).contains(&away) || living.has_line_of_sight(host, target.entity()) != Some(true) {
                return;
            }
            *cooldown = between(host, level, 60, 89);
            let lob = len(flat(aim)) * 0.12;
            crystal_shard(host, level, entity, eye, add(aim, [0.0, lob, 0.0]), 1.5, 3.0);
            hostile_sound(host, level, "block.amethyst_block.chime", at, 1.5, 0.8);
        }
        Mind::Aurochs { love, rest } => {
            *love = (*love - 1).max(0);
            *rest = (*rest - 1).max(0);
            if *love > 0 {
                if *love % 10 == 0 {
                    particles(host, level, "heart", add(at, [0.0, 1.6, 0.0]), 1, [0.5, 0.3, 0.5], 0.0);
                }
                if find_partner(host, level, entity, at) {
                    (*love, *rest) = (0, 6000);
                }
            }
        }
        Mind::Errant { shy } if age % 40 == 0 => {
            let shy_now = !dragon_defeated(host);
            if *shy != Some(shy_now) {
                *shy = Some(shy_now);
                if shy_now {
                    let avoid = GoalSpec::AvoidEntity { what: MobFilter::Player, max_dist: 10.0, walk: 0.6, sprint: 0.8 };
                    MobRef::new(living.entity()).add_goal(host, 1, &avoid);
                } else {
                    let goals = MobRef::new(living.entity()).goals(host).unwrap_or_default();
                    for goal in goals.iter().filter(|g| g.id.contains("avoid")) {
                        MobRef::new(living.entity()).remove_goal(host, goal.id);
                    }
                }
            }
        }
        Mind::Shade if age > 400 => vanish(host, level, entity, at),
        Mind::Golem if age % 200 == 0 => {
            living.heal(host, 1.0);
        }
        _ => {}
    }
}
fn vanish(host: &mut dyn ServerHost, level: LevelRef, shade: EntityRef, at: V3) {
    particles(host, level, "large_smoke", add(at, [0.0, 1.5, 0.0]), 30, [0.4, 1.0, 0.4], 0.02);
    hostile_sound(host, level, "boss.guardian.blink", at, 1.5, 1.4);
    shade.discard(host);
}

/// Pairs an aurochs in love with another within eight blocks: a calf, and both have to rest.
fn find_partner(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef, at: V3) -> bool {
    let near = level.entities_in(host, at.map(|v| v - 8.0), at.map(|v| v + 8.0)).unwrap_or_default();
    let mate = {
        let mut mobs = lock(&MOBS);
        let Some(mobs) = mobs.as_mut() else { return false };
        near.iter().any(|e| match mobs.get_mut(&e.id()) {
            Some(Tracked { mind: Mind::Aurochs { love, rest }, .. }) if e.id() != entity.id() && *love > 0 => {
                (*love, *rest) = (0, 6000);
                true
            }
            _ => false,
        })
    };
    if mate && let Some(calf) = level.spawn_mob(host, "papillon_end:aurochs", at, mod_api::SpawnReason::Breeding) {
        MobRef::new(calf).set_baby(host, true);
        level.award_experience(host, at[0], at[1], at[2], 4);
    }
    mate
}

fn dragon_defeated(host: &dyn Host) -> bool {
    host.level("minecraft:the_end").and_then(|end| end.dragon_fight(host)).is_none_or(|fight| fight.previously_killed)
}

fn settle(host: &mut dyn ServerHost, event: Event) {
    let find = |host: &dyn Host, id: u32| {
        let entity = host.entity(id)?;
        Some((host.living(entity)?, entity.level(host)?, entity.position(host)?))
    };
    match event {
        Event::Blocked(id) => {
            if let Some((_, level, at)) = find(host, id) {
                let boss = kind_of(id as i32).as_deref() == Some("shulker_queen");
                hostile_sound(
                    host,
                    level,
                    if boss { "boss.queen.shield" } else { "item.shield.block" },
                    at,
                    if boss { 2.5 } else { 1.0 },
                    1.0,
                );
                particles(host, level, "enchanted_hit", add(at, [0.0, 1.0, 0.0]), 12, [0.8, 0.8, 0.8], 0.2);
            }
        }
        Event::Shattered(id) => {
            if let Some((shade, level, at)) = find(host, id) {
                vanish(host, level, shade.entity(), at);
            }
        }
        Event::Hit { by, victim } => {
            let (Some(kind), Some((_, level, from)), Some((victim, _, to))) = (kind_of(by as i32), find(host, by), find(host, victim))
            else {
                return;
            };
            let away = unit(flat(sub(to, from)));
            match kind.as_str() {
                "void_ray" => {
                    victim.entity().push(host, [away[0] * 1.7, 0.5, away[2] * 1.7]);
                }
                "void_creeper" => {
                    give_effect(host, victim, "slowness", 80, 2);
                    victim.entity().push(host, [away[0] * -0.6, -0.2, away[2] * -0.6]);
                }
                "builder_sentinel" | "builder_colossus" | "amber_golem" => {
                    victim.entity().push(host, [0.0, 0.4, 0.0]);
                    hostile_sound(host, level, "entity.iron_golem.attack", from, 1.0, 0.8);
                }
                _ => {}
            }
        }
    }
}

const FIRE: [&str; 7] = ["in_fire", "on_fire", "lava", "hot_floor", "campfire", "fireball", "unattributed_fireball"];
const PROJECTILES: [&str; 9] =
    ["arrow", "trident", "mob_projectile", "thrown", "fireball", "unattributed_fireball", "wither_skull", "wind_charge", "spit"];
/// The share of a blow `kind` takes, 0 for none.
fn damage_share(kind: &str, damage: &str) -> f32 {
    let damage = damage.strip_prefix("minecraft:").unwrap_or(damage);
    let boss = Boss::of(kind).is_some();
    let flier = boss && !matches!(kind, "shulker_queen" | "void_guardian");
    let fireproof = boss || matches!(kind, "cinder_wraith" | "builder_specter");
    let immune = fireproof && FIRE.contains(&damage) && !damage.ends_with("fireball")
        || boss && damage == "fall"
        || flier && matches!(damage, "in_wall" | "dragon_breath")
        || kind == "frost_stalker" && damage == "freeze"
        || kind == "void_worm" && damage == "out_of_world";
    if immune {
        0.0
    } else if kind == "obsidian_beetle" && PROJECTILES.contains(&damage) {
        0.2
    } else {
        1.0
    }
}

pub fn incoming_damage(entity: i32, kind: &str, source: &HurtSource<'_>, container: &mut DamageContainer) -> Flow {
    // The jelly's template has a guardian's thorns.
    if source.damage_type == "minecraft:thorns" && kind_of(source.causing).as_deref() == Some("dawn_jelly") {
        return Flow::Cancel;
    }
    // Bosses and their own kind do not wear each other down with stray shots.
    let Some(kind) = ours(kind) else { return Flow::Continue };
    let command = matches!(source.damage_type, "minecraft:generic_kill" | "minecraft:generic");
    let Ok(id) = u32::try_from(entity) else { return Flow::Continue };
    if command {
        return Flow::Continue;
    }
    if kind == "void_shade" {
        lock(&EVENTS).push(Event::Shattered(id));
        return Flow::Cancel;
    }
    let shield = match lock(&MOBS).as_ref().and_then(|m| m.get(&id)) {
        Some(Tracked { mind: Mind::Boss(boss), .. }) => boss.shield(),
        _ => 1.0,
    };
    let share = shield * damage_share(kind, source.damage_type);
    if share >= 1.0 {
        return Flow::Continue;
    }
    if source.causing >= 0 && !FIRE.contains(&source.damage_type.trim_start_matches("minecraft:")) {
        lock(&EVENTS).push(Event::Blocked(id));
    }
    if share == 0.0 {
        return Flow::Cancel;
    }
    let damage = container.new_damage() * share;
    container.set_new_damage(damage);
    Flow::Continue
}
pub fn hurt(entity: i32, source: &HurtSource<'_>) {
    let (Ok(by), Ok(victim)) = (u32::try_from(source.causing), u32::try_from(entity)) else { return };
    let touched = source.direct == source.causing && by != victim;
    if touched && lock(&MOBS).as_ref().is_some_and(|m| m.contains_key(&by)) {
        lock(&EVENTS).push(Event::Hit { by, victim });
    }
}
/// A crystal shard passes through the monsters of the End; it slows whom it hits.
pub fn shard_hit(host: &mut dyn ServerHost, owner: u32, victim: u32) -> Flow {
    let friendly = {
        let mobs = lock(&MOBS);
        let is_ours = |id: &u32| mobs.as_ref().is_some_and(|m| m.contains_key(id));
        is_ours(&victim) && (is_ours(&owner) || owner == victim)
    };
    if friendly {
        return Flow::Cancel;
    }
    if let Some(living) = host.entity(victim).and_then(|e| host.living(e)) {
        give_effect(host, living, "slowness", 60, 1);
    }
    Flow::Continue
}

/// Crystal weighs the crystal enderman down: one teleport in four goes through.
pub fn may_teleport(kind: &str) -> bool {
    static TRIES: AtomicU32 = AtomicU32::new(0);
    kind != "papillon_end:crystal_enderman" || TRIES.fetch_add(1, Ordering::Relaxed).is_multiple_of(4)
}
pub fn stays(kind: &str) -> bool {
    ours(kind).is_some_and(|k| {
        Boss::of(k).is_some() || k.starts_with("errant") || matches!(k, "aurochs" | "amber_golem" | "dawn_sprite" | "builder_colossus")
    })
}

pub fn interact(host: &mut dyn ServerHost, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let kind = ours(event.kind)?;
    let entity = host.entity(u32::try_from(event.entity).ok()?)?;
    let player = host.acting_player()?;
    let level = entity.level(host)?;
    let at = entity.position(host)?;
    let held = |name: &str| event.stack.is_some_and(|s| is_item(host, s, name));
    match kind {
        "aurochs" => {
            let living = living_of(host, player)?;
            if held("minecraft:bucket") && host.living(entity)?.baby(host) != Some(true) {
                let milk = stack(host, "minecraft:milk_bucket", 1)?;
                let rest = event.stack?.clone().shrink(1);
                if player.has_infinite_materials(host) != Some(true) {
                    let _ = living.set_hand_item(host, event.hand, rest);
                }
                let _ = player.give_stack(host, milk);
                hostile_sound(host, level, "entity.cow.milk", at, 1.0, 1.0);
                return Some(InteractionResult::Success);
            }
            if held("minecraft:wheat") {
                let fed = match lock(&MOBS).as_mut().and_then(|m| m.get_mut(&entity.id())) {
                    Some(Tracked { mind: Mind::Aurochs { love, rest }, .. }) if *rest == 0 && *love == 0 => {
                        *love = 600;
                        true
                    }
                    _ => false,
                };
                if fed && host.living(entity)?.baby(host) != Some(true) && player.has_infinite_materials(host) != Some(true) {
                    let _ = living.set_hand_item(host, event.hand, event.stack?.clone().shrink(1));
                }
                return Some(InteractionResult::Consume);
            }
            // Its template is a wolf: a bone would tame it.
            Some(InteractionResult::Consume)
        }
        // Their templates are a wolf and a parrot: nothing tames or poisons them.
        "amber_golem" | "dawn_sprite" => Some(InteractionResult::Consume),
        "errant" | "errant_smith" | "errant_gardener" => {
            if !dragon_defeated(host) {
                if event.hand == Hand::Main {
                    flee(host, level, entity, at);
                    let _ = player.tell(host, message("errant_flees", "light_purple"));
                }
                return Some(InteractionResult::Success);
            }
            set_trades(host, level, entity, kind);
            None
        }
        _ => None,
    }
}
fn flee(host: &mut dyn ServerHost, level: LevelRef, errant: EntityRef, at: V3) {
    particles(host, level, "portal", add(at, [0.0, 1.5, 0.0]), 40, [0.4, 0.8, 0.4], 0.4);
    hostile_sound(host, level, "entity.enderman.teleport", at, 1.0, 1.3);
    let Some(living) = host.living(errant) else { return };
    for _ in 0..16 {
        let hop = [between(host, level, -12, 12), between(host, level, -4, 4), between(host, level, -12, 12)].map(f64::from);
        if living.random_teleport(host, add(at, hop), None) {
            break;
        }
    }
}

const TRADED: &str = "papillon_end.trades";
#[derive(Clone)]
struct Trade {
    goods: String,
    price: Vec<(String, u32)>,
    uses: u32,
    xp: u32,
}
fn trades(group: &str) -> Vec<Trade> {
    let all: mod_api::serde_json::Value = mod_api::serde_json::from_str(crate::trades::TRADES).unwrap_or_default();
    let number = |v: &mod_api::serde_json::Value| v.as_u64().unwrap_or(1) as u32;
    let list = all[group].as_array().cloned().unwrap_or_default();
    list.iter()
        .filter_map(|t| {
            Some(Trade {
                goods: t["goods"].as_str()?.to_owned(),
                price: t["price"].as_array()?.iter().filter_map(|p| Some((p[0].as_str()?.to_owned(), number(&p[1])))).collect(),
                uses: number(&t["uses"]),
                xp: number(&t["xp"]),
            })
        })
        .collect()
}
fn profession(kind: &str) -> &'static str {
    match kind {
        "errant_smith" => "smith",
        "errant_gardener" => "gardener",
        _ => "cartographer",
    }
}
/// Swaps the wandering trader's own offers for the errant's, once in its life.
fn set_trades(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef, kind: &str) {
    if !entity.add_tag(host, TRADED) {
        return;
    }
    // The trading screen's title is the trader's name.
    let _ = entity.set_custom_name(host, Some(Text::translate(format!("entity.papillon_end.{kind}"), vec![])));
    let merchant = MerchantRef::new(entity);
    let mut added = 0;
    let at = entity.position(host).unwrap_or_default();
    for (group, count) in [(profession(kind), 5), ("common", 2)] {
        let mut pool = trades(group);
        let mut left = count;
        // A map whose place is too far gives nothing: the next trade takes its turn.
        while left > 0 && !pool.is_empty() {
            let trade = pool.swap_remove(between(host, level, 0, pool.len() as i32 - 1) as usize);
            if let Some(offer) = offer(host, level, at, entity, &trade)
                && merchant.add_offer(host, offer).unwrap_or(false)
            {
                left -= 1;
                added += 1;
            }
        }
    }
    // The first offer added rolled the trader's own before it, so those go last.
    for index in (0..merchant.offers(host).map_or(0, |o| o.len().saturating_sub(added) as u32)).rev() {
        merchant.remove_offer(host, index);
    }
}
fn offer(host: &mut dyn ServerHost, level: LevelRef, at: V3, entity: EntityRef, trade: &Trade) -> Option<MerchantOffer> {
    let goods = level.roll_loot(host, &trade.goods, at, None, Some(entity)).ok()??.into_iter().next()?;
    let mut costs = trade.price.iter().filter_map(|(item, count)| Some(ItemCost::new(stack(host, item, *count)?)));
    let first = costs.next()?;
    let second = costs.next();
    Some(MerchantOffer::new(first, second, goods, trade.uses as i32, trade.xp as i32, 0.05))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_barely_scratch_a_beetle_and_fire_spares_the_bosses() {
        assert_eq!(damage_share("obsidian_beetle", "minecraft:arrow"), 0.2);
        assert_eq!(damage_share("obsidian_beetle", "minecraft:player_attack"), 1.0);
        for boss in ["void_worm", "shulker_queen", "void_guardian", "aurora_dragon"] {
            assert_eq!((damage_share(boss, "minecraft:lava"), damage_share(boss, "minecraft:fall")), (0.0, 0.0), "{boss}");
            assert_eq!(damage_share(boss, "minecraft:player_attack"), 1.0);
        }
        // Only what flies through walls is spared by them.
        assert_eq!((damage_share("void_worm", "minecraft:in_wall"), damage_share("void_guardian", "minecraft:in_wall")), (0.0, 1.0));
        assert_eq!(damage_share("crystal_enderman", "minecraft:lava"), 1.0);
    }

    #[test]
    fn every_errant_has_enough_to_sell() {
        for kind in ["errant", "errant_smith", "errant_gardener"] {
            let trades = trades(profession(kind));
            assert!(trades.len() >= 5, "{kind}: {}", trades.len());
            assert!(trades.iter().all(|t| (1..=2).contains(&t.price.len()) && t.uses > 0));
        }
        assert!(trades("common").len() >= 2);
    }
}
