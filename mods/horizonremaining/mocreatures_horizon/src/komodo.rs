use mod_api::{
    ActiveEffect, AttachmentType, BlockEntityDrawContext, EntityInteractEvent, EntityRef,
    EntityRenderState, EntityRenderer, GameMode, GoalSpec, Heightmap, Holder, Host, HostSide,
    HostTransaction, InteractionResult, ItemPart, Registrar, ServerHost, SpawnLight,
    SpawnPlacementRule, SpawnPlacementType, UseOnEvent,
};

pub const ID: &str = "mocreatures_horizon:komodo_dragon";
pub const EGG: &str = "mocreatures_horizon:komodo_egg";
pub const INCUBATING: &str = "mocreatures_horizon:incubating_komodo_egg";
const FOODS: &[&str] = &["mocreatures_horizon:raw_rat", "mocreatures_horizon:raw_turkey"];

static REST_UNTIL: AttachmentType<i64> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "komodo_rest",
    default: || 0,
    codec: None,
    copy_on_death: false,
    sync: false,
};

pub fn register(registrar: &mut dyn Registrar) {
    registrar.declare_entity_attributes("komodo_dragon", "minecraft:wolf", vec![
        ("minecraft:max_health".into(), 25.0),
        ("minecraft:armor".into(), 5.0),
        ("minecraft:attack_damage".into(), 4.5),
        ("minecraft:movement_speed".into(), 0.18),
        ("minecraft:scale".into(), 0.90 / 0.85),
        ("minecraft:step_height".into(), 1.0),
    ]).expect("komodo attributes");
    registrar.declare_spawn_placement("komodo_dragon", SpawnPlacementRule {
        placement: SpawnPlacementType::OnGround,
        heightmap: Heightmap::MotionBlockingNoLeaves,
        spawnable_on: Some("mocreatures_horizon:komodo_spawnable_on".into()),
        light: SpawnLight::Bright,
        biome_tag: Some("mocreatures_horizon:komodo_habitat".into()),
    }).expect("komodo habitat");
    let egg = registrar.item_key(EGG);
    registrar.item_part(egg, KomodoEgg);
}

struct KomodoEgg;

#[mod_api::horizon_part]
impl ItemPart for KomodoEgg {
    fn use_on(&self, side: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        super::eggs::place(side, event, Some(ID.into()))
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(mob) = host.mob(entity) else { return; };
    if let Some(goals) = mob.goals(host) {
        for goal in goals { mob.remove_goal(host, goal.id); }
    }
    if let Some(goals) = mob.target_goals(host) {
        for goal in goals { mob.remove_target_goal(host, goal.id); }
    }
    mob.add_goal(host, 4, &GoalSpec::MeleeAttack { speed: 1.0, follow_unseen: false });
    mob.add_goal(host, 7, &GoalSpec::Stroll { speed: 0.9, interval: 90, water_avoiding: None, swim: false, flying: false });
    mob.add_goal(host, 9, &GoalSpec::LookAtPlayer { range: 8.0, probability: 0.02, only_horizontal: false, mobs: false, only: None });
    super::sizes::restore_wolf_max_health(host, entity, 25.0);
}

pub fn interact(side: &mut HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if let Some(stack) = event.stack {
        let item = match side {
            HostSide::Client(host) => stack.item().id(&**host),
            HostSide::Server(host) => stack.item().id(&**host),
        };
        if FOODS.contains(&item.as_str()) {
            let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
            let animal = host.entity(event.entity as u32)?;
            let living = host.living(animal)?;
            let player = host.players().acting_player()?;
            if living.owner(&**host) != Some(player.uuid())
                || living.alive(&**host) != Some(true)
                || living.health(&**host).is_none_or(|hp| hp >= 25.0) {
                return Some(InteractionResult::Consume);
            }
            host.transaction(|host, _| {
                super::eggs::spend_one(host, player, event.hand, stack)?;
                living.set_health(host, 25.0).then_some(()).ok_or(())
            }).ok()?;
            return Some(InteractionResult::SuccessServer);
        }
        if matches!(item.as_str(), "minecraft:bone" | "minecraft:wolf_armor" | "minecraft:shears") {
            return Some(InteractionResult::Consume);
        }
    }
    super::ride::interact(side, event).or(Some(InteractionResult::Consume))
}

fn prey(host: &dyn Host, entity: EntityRef, players: &[EntityRef]) -> bool {
    let Some(kind) = entity.kind(host).map(|kind| kind.id(host)) else { return false; };
    matches!(kind.as_str(), "minecraft:chicken" | "minecraft:pig" | "minecraft:sheep" |
        "minecraft:goat" | "mocreatures_horizon:boar" | "mocreatures_horizon:duck")
        || (kind == "minecraft:player" && players.contains(&entity))
        || kind.strip_prefix("mocreatures_horizon:").is_some_and(|path| {
            ["bird_", "crab_", "deer_", "goat_", "mouse_", "snake_"].iter().any(|prefix| path.starts_with(prefix))
        })
}

pub fn tick(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(mob) = host.mob(entity) else { return; };
    let Some(living) = host.living(entity) else { return; };
    let Some(level) = entity.level(host) else { return; };
    let Some(time) = level.game_time(host) else { return; };
    let phase = time + i64::from(id);
    if phase % 10 != 0 || mob.no_ai(host) != Some(false) { return; }
    if entity.is_in_water(host) == Some(true) { let _ = entity.set_air_supply(host, 300); }
    if entity.is_vehicle(host) == Some(true) {
        if mob.target(host).is_some() { let _ = mob.set_target(host, None); }
        return;
    }
    let Some(pos) = entity.position(host) else { return; };
    let key = Holder::Entity(id);
    let attacker = living.last_attacker(host).filter(|&other| {
        other != entity && host.living(other).and_then(|living| living.alive(host)) == Some(true)
            && other.distance_to_sqr(host, pos).is_some_and(|distance| distance <= 100.0)
            && other.kind(host).is_some_and(|kind| kind.id(host) != ID)
    });
    let owned = living.owner(host).is_some();
    if owned || living.baby(host) == Some(true) {
        if mob.target(host).is_some() { let _ = mob.set_target(host, None); }
        return;
    }
    if phase % 20 != 0 { return; }
    let players: Vec<_> = if level.difficulty(host) == Some("peaceful") { Vec::new() } else {
        level.online_players(host).unwrap_or_default().into_iter()
            .filter(|player| matches!(player.game_mode(host), Some(GameMode::Survival | GameMode::Adventure)))
            .map(|player| player.entity()).collect()
    };
    let candidate = attacker.filter(|&other| other.kind(host)
        .is_some_and(|kind| kind.id(host) != "minecraft:player" || players.contains(&other)))
        .or_else(|| {
            level.entities_in(host, pos.map(|v| v - 9.0), pos.map(|v| v + 9.0))
                .unwrap_or_default().into_iter().filter_map(|other| {
                    if !prey(host, other, &players) || host.living(other)?.alive(host) != Some(true) { return None; }
                    let d = other.distance_to_sqr(host, pos)?;
                    let [x, y, z] = other.position(host)?;
                    (d < 81.0 && level.line_of_sight(host, [pos[0], pos[1] + 0.6, pos[2]], [x, y + 0.35, z]) == Some(true))
                        .then_some((d, other))
                }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, other)| other)
        });
    if let Some(target) = candidate.and_then(|other| host.living(other)) {
        if mob.target(host) != Some(target) { let _ = mob.set_target(host, Some(target)); }
        let _ = REST_UNTIL.remove(host, key);
    } else {
        if mob.target(host).is_some() { let _ = mob.set_target(host, None); }
        if phase.rem_euclid(600) == 0 { let _ = REST_UNTIL.set(host, key, time + 100); }
        if REST_UNTIL.get_existing(host, key).ok().flatten().is_some_and(|until| time < until) {
            let _ = mob.stop(host);
        }
    }
}

pub fn venom(host: &mut dyn ServerHost, source: u32, target: u32) {
    let Some(dragon) = host.entity(source) else { return; };
    if dragon.kind(host).is_none_or(|kind| kind.id(host) != ID) { return; }
    let Some(victim) = host.entity(target).and_then(|entity| host.living(entity)) else { return; };
    if victim.entity().level(host) != dragon.level(host) { return; }
    if let Some(poison) = host.effect_key("minecraft:poison") {
        let _ = victim.add_effect(host, &ActiveEffect::new(poison, 150, 0, false, true, true));
    }
}

pub struct Komodo;

impl EntityRenderer for Komodo {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let cube = super::color_box;
        let hide = 0x6c6554;
        let shade = 0x444439;
        let belly = 0xa69c76;
        let gait = living.walk_animation_pos * 0.53;
        let walking = living.walk_animation_speed;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([living.age_scale; 3]);
        cube(draw, [-0.235, 0.175, -0.405], [0.235, 0.535, 0.365], hide);
        cube(draw, [-0.211, 0.149, -0.375], [0.211, 0.245, 0.382], belly);
        for n in 0..5 {
            let z = n as f32 * 0.14 - 0.35;
            cube(draw, [-0.184, 0.531, z], [0.184, 0.557, z + 0.056], 0x585649);
        }
        for side in [-1.0_f32, 1.0] {
            for (leg, z) in [(0.0, -0.286_f32), (2.5, 0.221)] {
                let swing = (gait + leg).sin() * walking * side * 32.0;
                draw.push();
                draw.rotate_about([0.0, 1.0, 0.0], swing, [side * 0.196, 0.259, z]);
                let x = side * 0.294;
                cube(draw, [x - 0.113, 0.145, z - 0.090], [x + 0.113, 0.344, z + 0.080], hide);
                let x = side * 0.396;
                cube(draw, [x - 0.064, 0.032, z - 0.056], [x + 0.064, 0.213, z + 0.119], shade);
                for finger in [-0.040_f32, 0.0, 0.040] {
                    cube(draw, [x + finger - 0.012, 0.022, z + 0.078], [x + finger + 0.012, 0.053, z + 0.146], 0xc3b298);
                }
                draw.pop();
            }
        }
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.y_rot * 0.55, [0.0, 0.402, 0.295]);
        draw.rotate_about([1.0, 0.0, 0.0], living.x_rot * 0.45, [0.0, 0.402, 0.295]);
        cube(draw, [-0.139, 0.339, 0.269], [0.139, 0.575, 0.567], hide);
        cube(draw, [-0.135, 0.481, 0.505], [0.135, 0.641, 0.748], hide);
        cube(draw, [-0.122, 0.396, 0.506], [0.122, 0.468, 0.752], belly);
        for sign in [-1.0_f32, 1.0] {
            let x = sign * 0.126;
            cube(draw, [x - 0.013, 0.546, 0.566], [x + 0.013, 0.589, 0.614], 0xd1a96a);
            cube(draw, [x - 0.011, 0.549, 0.584], [x + 0.011, 0.586, 0.593], 0x242321);
        }
        if state.age.rem_euclid(139.0) < 9.0 {
            cube(draw, [-0.022, 0.451, 0.737], [0.022, 0.461, 0.883], 0xb58376);
            for x in [-0.021_f32, 0.021] {
                cube(draw, [x - 0.008, 0.451, 0.875], [x + 0.008, 0.461, 0.930], 0xb58376);
            }
        }
        draw.pop();
        draw.rotate_about([0.0, 1.0, 0.0], (state.age * 0.13).sin() * (7.0 + walking * 18.0), [0.0, 0.293, -0.371]);
        for (z, width) in [(-0.522,0.158),(-0.724,0.128),(-0.903,0.093),(-1.067,0.062),(-1.208,0.031)] {
            cube(draw, [-width, 0.101, z - 0.017], [width, 0.151 + width * 1.23, z + 0.216], hide);
        }
        draw.pop();
        Ok(())
    }
}

