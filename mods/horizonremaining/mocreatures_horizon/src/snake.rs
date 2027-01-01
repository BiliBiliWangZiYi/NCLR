use mod_api::{
    ActiveEffect, AttachmentType, EntityInteractEvent,
    EntityInvulnerabilityCheckEvent, EntityRef, GameMode,
    GoalSpec, Heightmap, Holder, Host, HostSide, HostTransaction, InteractionResult, ItemPart,
    LivingChangeTargetEvent, MobFilter, MobSpawnPlacementCheckEvent,
    RandomSource, Registrar, ServerHost, SoundSource, SpawnCheck, SpawnLight, SpawnPlacementRule,
    SpawnPlacementType, SpawnReason, UseOnEvent,
};

mod model;
pub use model::{Renderer, update_client};

pub const INCUBATING: &str = "mocreatures_horizon:incubating_snake_egg";
const FOOD: &str = "mocreatures_horizon:raw_rat";
const RATTLESNAKE: &str = "mocreatures_horizon:snake_rattlesnake";
const ANGRY: &str = "mocreatures_horizon:entity.snake.angry";
const ATTACK: &str = "mocreatures_horizon:entity.snake.attack";
const RATTLE: &str = "mocreatures_horizon:entity.snake.rattle";
const SWIM: &str = "mocreatures_horizon:entity.snake.swim";

#[derive(Clone, Copy)]
pub struct Snake {
    pub id: &'static str,
    egg: &'static str,
    size: f64,
    venom: bool,
    texture: &'static str,
}

pub const VARIANTS: [Snake; 8] = [
    Snake { id: "mocreatures_horizon:snake_dark", egg: "mocreatures_horizon:snake_dark_egg", size: 0.8, venom: false, texture: "mocreatures_horizon:entity/snake/snake_green_dark" },
    Snake { id: "mocreatures_horizon:snake_spotted", egg: "mocreatures_horizon:snake_spotted_egg", size: 0.8, venom: false, texture: "mocreatures_horizon:entity/snake/snake_wolf" },
    Snake { id: "mocreatures_horizon:snake_orange", egg: "mocreatures_horizon:snake_orange_egg", size: 1.0, venom: true, texture: "mocreatures_horizon:entity/snake/snake_orange" },
    Snake { id: "mocreatures_horizon:snake_green", egg: "mocreatures_horizon:snake_green_egg", size: 1.0, venom: true, texture: "mocreatures_horizon:entity/snake/snake_green_bright" },
    Snake { id: "mocreatures_horizon:snake_coral", egg: "mocreatures_horizon:snake_coral_egg", size: 0.6, venom: true, texture: "mocreatures_horizon:entity/snake/snake_coral" },
    Snake { id: "mocreatures_horizon:snake_cobra", egg: "mocreatures_horizon:snake_cobra_egg", size: 1.1, venom: true, texture: "mocreatures_horizon:entity/snake/snake_cobra" },
    Snake { id: RATTLESNAKE, egg: "mocreatures_horizon:snake_rattlesnake_egg", size: 0.9, venom: true, texture: "mocreatures_horizon:entity/snake/snake_rattle" },
    Snake { id: "mocreatures_horizon:snake_python", egg: "mocreatures_horizon:snake_python_egg", size: 1.5, venom: false, texture: "mocreatures_horizon:entity/snake/snake_python" },
];

const fn timer(name: &'static str) -> AttachmentType<i64> {
    AttachmentType {
        namespace: "mocreatures_horizon",
        name,
        default: || 0,
        codec: None,
        copy_on_death: false,
        sync: false,
    }
}

static THREAT_SINCE: AttachmentType<i64> = timer("snake_threat_since");
static RATTLE_UNTIL: AttachmentType<i64> = AttachmentType {
    sync: true,
    ..super::wild_horse::timer("snake_rattle_until")
};
const RATTLE_TICKS: i64 = 40;

pub fn find(id: &str) -> Option<Snake> {
    VARIANTS.into_iter().find(|snake| snake.id == id)
}

fn prey(id: &str) -> bool {
    matches!(id, "minecraft:chicken" | "minecraft:rabbit" | "minecraft:parrot" | "mocreatures_horizon:duck")
        || super::insects::find(id).is_some_and(|insect| insect.family != super::insects::Family::Cricket)
        || id.strip_prefix("mocreatures_horizon:").is_some_and(|id| {
            ["bird_", "bunny_", "mouse_"].iter().any(|prefix| id.starts_with(prefix))
        })
}

pub fn register(registrar: &mut dyn Registrar) {
    for snake in VARIANTS {
        let name = snake.id.trim_start_matches("mocreatures_horizon:");
        registrar.declare_entity_attributes(name, "minecraft:wolf", vec![
            ("minecraft:max_health".into(), 10.0),
            ("minecraft:attack_damage".into(), 3.0),
            ("minecraft:movement_speed".into(), 0.25),
            ("minecraft:follow_range".into(), 12.0),
            ("minecraft:scale".into(), 0.5 / 0.85 * snake.size),
            ("minecraft:safe_fall_distance".into(), 1024.0),
        ]).expect("snake attributes");
        registrar.declare_spawn_placement(name, SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround,
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: Some("mocreatures_horizon:snake_spawnable_on".into()),
            light: SpawnLight::Any,
            biome_tag: Some(format!("mocreatures_horizon:{name}_habitats").into()),
        }).expect("snake habitat");
        let egg = registrar.item_key(snake.egg);
        registrar.item_part(egg, SnakeEgg(snake.id));
    }
}

struct SnakeEgg(&'static str);

#[mod_api::horizon_part]
impl ItemPart for SnakeEgg {
    fn use_on(&self, side: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        super::eggs::place(side, event, Some(self.0.into()))
    }
}

pub fn placement(host: &dyn Host, event: &mut MobSpawnPlacementCheckEvent<'_>) {
    if event.reason != SpawnReason::Natural || !event.default_result || find(event.kind).is_none() {
        return;
    }
    let x = f64::from(event.pos.x.div_euclid(16) * 16);
    let z = f64::from(event.pos.z.div_euclid(16) * 16);
    let snakes = event.level.entities_in(host, [x, -64.0, z], [x + 15.999, 320.0, z + 15.999])
        .unwrap_or_default().into_iter()
        .filter(|entity| entity.kind(host).is_some_and(|kind| find(&kind.id(host)).is_some()))
        .take(2).count();
    if snakes >= 2 { *event.result = SpawnCheck::Fail; }
}

pub fn join(host: &mut dyn ServerHost, id: u32, snake: Snake) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(mob) = host.mob(entity) else { return; };
    for goal in mob.goals(host).unwrap_or_default() { mob.remove_goal(host, goal.id); }
    for goal in mob.target_goals(host).unwrap_or_default() { mob.remove_target_goal(host, goal.id); }
    mob.add_goal(host, 0, &GoalSpec::Float);
    if snake.size <= 0.8 && !snake.venom {
        mob.add_goal(host, 2, &GoalSpec::Panic { speed: 0.8, water_range: None });
        mob.add_goal(host, 3, &GoalSpec::AvoidEntity {
            what: MobFilter::Player, max_dist: 4.0, walk: 0.8, sprint: 1.0,
        });
    } else {
        mob.add_target_goal(host, 1, &GoalSpec::HurtByTarget { alert: false });
    }
    mob.add_goal(host, 4, &GoalSpec::MeleeAttack { speed: 1.0, follow_unseen: false });
    mob.add_goal(host, 5, &GoalSpec::Stroll { speed: 0.8, interval: 30, water_avoiding: None, swim: false, flying: false });
    mob.add_goal(host, 9, &GoalSpec::LookAtPlayer { range: 8.0, probability: 0.02, only_horizontal: false, mobs: false, only: None });
    super::sizes::restore_wolf_max_health(host, entity, 10.0);
}

fn shy(snake: Snake) -> bool { !snake.venom && snake.size < 1.0 }

pub fn restrict_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) {
    let entity = event.mob.entity();
    let Some(snake) = entity.kind(host).and_then(|key| find(&key.id(host))) else { return; };
    let Some(target) = *event.new_target else { return; };
    let is_player = target.entity().kind(host).is_some_and(|key| key.id(host) == "minecraft:player");
    let own = host.living(entity).and_then(|living| living.owner(host));
    if is_player && (own.is_some() || shy(snake)
        || entity.level(host).and_then(|level| level.difficulty(host)) == Some("peaceful"))
    {
        *event.new_target = None;
    }
}

pub fn invulnerability(event: &mut EntityInvulnerabilityCheckEvent<'_>) {
    if find(event.kind).is_some()
        && (matches!(event.source.damage_type.trim_start_matches("minecraft:"), "fall" | "drown")
            || super::carried_pet::carries(event.entity as u32))
    {
        event.invulnerable = true;
    }
}

pub fn tick(host: &mut dyn ServerHost, id: u32, snake: Snake) {
    let Some(entity) = host.entity(id) else { return; };
    if entity.is_passenger(host) == Some(true) { return; }
    let Some(level) = entity.level(host) else { return; };
    let Some(now) = level.game_time(host) else { return; };
    let Some(living) = host.living(entity) else { return; };
    if living.alive(host) != Some(true) { return; }
    let cycle = now + i64::from(id);
    let in_water = entity.is_in_water(host) == Some(true);
    if in_water && cycle % 10 == 0 {
        let _ = entity.set_air_supply(host, 300);
    }
    let Some(mob) = host.mob(entity) else { return; };
    if mob.no_ai(host) != Some(false) || cycle % 5 != 0 { return; }
    let Some(pos) = entity.position(host) else { return; };
    if in_water && cycle % 20 == 0
        && entity.velocity(host).is_some_and(|[x, y, z]| x * x + y * y + z * z > 0.0016)
    {
        let _ = level.play_sound(host, SWIM, pos, SoundSource::Neutral, 0.6, 1.0);
    }
    let adult = living.baby(host) == Some(false);
    let wild = living.owner(host).is_none();
    let actual = mob.target(host).filter(|target| target.alive(host) == Some(true));
    let warn = adult && wild && !shy(snake) && level.difficulty(host) != Some("peaceful");
    let key = Holder::Entity(id);
    let nearest = if warn || snake.id == RATTLESNAKE {
        level.online_players(host).unwrap_or_default().into_iter().filter_map(|player| {
            if !matches!(player.game_mode(host), Some(GameMode::Survival | GameMode::Adventure)) { return None; }
            let r = player.entity().distance_to_sqr(host, pos)?;
            (r < 5.0).then_some((r, player))
        }).min_by(|a, b| a.0.total_cmp(&b.0))
    } else {
        None
    };
    if snake.id == RATTLESNAKE {
        let until = RATTLE_UNTIL.get_existing(host, key).ok().flatten();
        if until.is_none_or(|until| now >= until) {
            // Approximate the original near/far odds at one check per five ticks.
            let chance = if nearest.is_some() { 6 } else { 20 };
            if level.with_random(host, |random| random.next_int_bound(chance) == Ok(0)) == Some(true) {
                let _ = RATTLE_UNTIL.set(host, key, now + RATTLE_TICKS);
                let _ = level.play_sound(host, RATTLE, pos, SoundSource::Neutral, 1.0, 1.0);
            } else if until.is_some() {
                let _ = RATTLE_UNTIL.remove(host, key);
            }
        }
    }
    if warn {
        if let Some((_, player)) = nearest {
            let since = THREAT_SINCE.get_existing(host, key).ok().flatten().unwrap_or(now);
            if since == now { let _ = THREAT_SINCE.set(host, key, now); }
            let elapsed = now - since;
            if elapsed > 0 && elapsed % 25 == 0 {
                let _ = level.play_sound(host, ANGRY, pos, SoundSource::Neutral, 1.0, 1.0);
            }
            if elapsed >= 100 && (elapsed - 100) % 35 == 0
                && let Some(target) = host.living(player.entity())
            {
                let _ = mob.set_target(host, Some(target));
                return;
            }
        } else {
            let _ = THREAT_SINCE.remove(host, key);
        }
    }
    if !adult || actual.is_some() || cycle % 20 != 0 { return; }
    let target = level.entities_in(host, pos.map(|n| n - 8.0), pos.map(|n| n + 8.0))
        .unwrap_or_default().into_iter().filter_map(|entity| {
            let kind = entity.kind(host)?.id(host);
            if !prey(&kind) { return None; }
            let living = host.living(entity)?;
            if living.alive(host) != Some(true) || living.owner(host).is_some() { return None; }
            let [min, max] = entity.bounding_box(host)?;
            // Stock reports the template box here. Use the active scale so a
            // tiny insect on the parrot template still qualifies as prey.
            let scale = living.attribute_value(host, "minecraft:scale").unwrap_or(1.0);
            if (max[0] - min[0]).max(max[1] - min[1]) * scale >= 0.5 { return None; }
            let distance = entity.distance_to_sqr(host, pos)?;
        (distance < 64.0).then_some((distance, living))
        }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, living)| living);
    if target.is_some() { let _ = mob.set_target(host, target); }
}

pub fn bite(host: &mut dyn ServerHost, source: u32, target: u32) {
    let Some(source) = host.entity(source) else { return; };
    let Some(snake) = source.kind(host).and_then(|key| find(&key.id(host))) else { return; };
    let Some(target) = host.entity(target) else { return; };
    let Some(level) = source.level(host) else { return; };
    if target.level(host) != Some(level) { return; }
    if let Some(pos) = source.position(host) {
        let _ = level.play_sound(host, ATTACK, pos, SoundSource::Neutral, 1.0, 1.0);
    }
    if !snake.venom { return; }
    let Some(living) = host.living(target) else { return; };
    if let Some(effect) = host.effect_key("minecraft:poison") {
        let _ = living.add_effect(host, &ActiveEffect::new(effect, 150, 2, false, true, true));
    }
}

pub fn interact(side: &mut HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let held = event.stack.map(|stack| match side {
        HostSide::Client(host) => stack.item().id(&**host),
        HostSide::Server(host) => stack.item().id(&**host),
    });
    if matches!(held.as_deref(), Some("minecraft:bone" | "minecraft:wolf_armor" | "minecraft:shears")) {
        return Some(InteractionResult::Consume);
    }
    if held.as_ref().is_some_and(|id| id != FOOD) { return None; }
    let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
    let snake = host.entity(event.entity as u32)?;
    let living = host.living(snake)?;
    let player = host.players().acting_player()?;
    if living.owner(&**host) != Some(player.uuid()) || living.alive(&**host) != Some(true) {
        return None;
    }
    if let Some(food) = event.stack {
        if living.health(&**host)? < 10.0 {
            host.transaction(|host, _| {
                super::eggs::spend_one(host, player, event.hand, food)?;
                living.set_health(host, 10.0).then_some(()).ok_or(())
            }).ok()?;
            return Some(InteractionResult::SuccessServer);
        }
        return Some(InteractionResult::Consume);
    }
    let rider = player.entity();
    if snake.vehicle(&**host).is_none() && super::carried_pet::begin(snake, rider, true) {
        return Some(InteractionResult::SuccessServer);
    }
    Some(InteractionResult::Consume)
}
