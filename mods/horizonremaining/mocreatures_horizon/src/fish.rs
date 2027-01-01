use mod_api::{
    AttachmentType, BlockEntityDrawContext, EntityRef, EntityRenderState, EntityRenderer,
    Despawn, FinalizeSpawnEvent, Heightmap, Holder, Host, LevelRef, MobDespawnEvent,
    MobSpawnPlacementCheckEvent, MobSpawnPositionCheckEvent,
    PotentialSpawnsEvent, Registrar, ServerHost, SpawnCheck, SpawnEntry, SpawnLight,
    SpawnPlacementRule, SpawnPlacementType, SpawnReason, Tag,
};

#[derive(Clone, Copy)]
pub struct Fish {
    health: f64,
    length: f32,
    height: f32,
    tint: u32,
    accent: u32,
    waters: &'static str,
    weight: u32,
    max_group: u32,
}

pub const SHARK: &str = "mocreatures_horizon:shark";

pub const TYPES: &[(&str, Fish)] = &[
    ("anchovy", Fish { health: 4.0, length: 0.50, height: 0.30, tint: 0xa5a7aa, accent: 0x52717e, waters: "anchovy", weight: 12, max_group: 6 }),
    ("angelfish", Fish { health: 4.0, length: 0.50, height: 0.30, tint: 0xeddfa9, accent: 0x65543f, waters: "tropical_river", weight: 12, max_group: 6 }),
    ("angler", Fish { health: 5.0, length: 0.50, height: 0.30, tint: 0x626048, accent: 0x9fa46e, waters: "ocean", weight: 12, max_group: 6 }),
    ("bass", Fish { health: 7.0, length: 0.70, height: 0.45, tint: 0x71814c, accent: 0xa8a66f, waters: "freshwater", weight: 10, max_group: 4 }),
    ("clownfish", Fish { health: 4.0, length: 0.50, height: 0.30, tint: 0xd7873a, accent: 0xeee5c6, waters: "ocean", weight: 12, max_group: 6 }),
    ("cod", Fish { health: 7.0, length: 0.70, height: 0.45, tint: 0x957e5a, accent: 0xd4bd92, waters: "ocean", weight: 10, max_group: 4 }),
    ("goldfish", Fish { health: 4.0, length: 0.50, height: 0.30, tint: 0xe5a649, accent: 0xf1cc74, waters: "river", weight: 12, max_group: 6 }),
    ("hippo_tang", Fish { health: 4.0, length: 0.50, height: 0.30, tint: 0x3667af, accent: 0xe4cb5e, waters: "ocean", weight: 12, max_group: 6 }),
    ("mandarinfish", Fish { health: 4.0, length: 0.50, height: 0.30, tint: 0x447e71, accent: 0xd6904c, waters: "ocean", weight: 12, max_group: 6 }),
    ("fishy_blue", Fish { health: 3.0, length: 0.50, height: 0.30, tint: 0x5575a9, accent: 0x9eb1cd, waters: "fishy", weight: 12, max_group: 6 }),
    ("fishy_regal_blue", Fish { health: 3.0, length: 0.50, height: 0.30, tint: 0x3154b2, accent: 0xead743, waters: "fishy", weight: 12, max_group: 6 }),
    ("fishy_orange_white_stripe", Fish { health: 3.0, length: 0.50, height: 0.30, tint: 0xe0813a, accent: 0xece4ce, waters: "fishy", weight: 12, max_group: 6 }),
    ("fishy_light_blue", Fish { health: 3.0, length: 0.50, height: 0.30, tint: 0x82b2ca, accent: 0xafdce0, waters: "fishy", weight: 12, max_group: 6 }),
    ("fishy_green_yellow", Fish { health: 3.0, length: 0.50, height: 0.30, tint: 0x75a952, accent: 0xe3ce52, waters: "fishy", weight: 12, max_group: 6 }),
    ("fishy_green", Fish { health: 3.0, length: 0.50, height: 0.30, tint: 0x558565, accent: 0x95b481, waters: "fishy", weight: 12, max_group: 6 }),
    ("fishy_purple", Fish { health: 3.0, length: 0.50, height: 0.30, tint: 0x8e69a9, accent: 0xcc9dc7, waters: "fishy", weight: 12, max_group: 6 }),
    ("fishy_yellow", Fish { health: 3.0, length: 0.50, height: 0.30, tint: 0xdbbc42, accent: 0xeee2a6, waters: "fishy", weight: 12, max_group: 6 }),
    ("fishy_orange_blue_stripe", Fish { health: 3.0, length: 0.50, height: 0.30, tint: 0xe58d4d, accent: 0x539bc3, waters: "fishy", weight: 12, max_group: 6 }),
    ("fishy_black_white", Fish { health: 3.0, length: 0.50, height: 0.30, tint: 0x31353b, accent: 0xe1e1d8, waters: "fishy", weight: 12, max_group: 6 }),
    ("fishy_red", Fish { health: 3.0, length: 0.50, height: 0.30, tint: 0xbc4c4d, accent: 0xe49977, waters: "fishy", weight: 12, max_group: 6 }),
    ("dolphin_blue", Fish { health: 15.0, length: 1.30, height: 0.605, tint: 0x527f9d, accent: 0xa8bbc9, waters: "dolphin", weight: 6, max_group: 4 }),
    ("dolphin_green", Fish { health: 15.0, length: 1.30, height: 0.605, tint: 0x50756a, accent: 0xb7c6b9, waters: "dolphin", weight: 6, max_group: 4 }),
    ("dolphin_purple", Fish { health: 15.0, length: 1.30, height: 0.605, tint: 0x78618a, accent: 0xc2b0cb, waters: "dolphin", weight: 6, max_group: 4 }),
    ("dolphin_black", Fish { health: 15.0, length: 1.30, height: 0.605, tint: 0x343a49, accent: 0x8c97a2, waters: "dolphin", weight: 6, max_group: 4 }),
    ("dolphin_pink", Fish { health: 15.0, length: 1.30, height: 0.605, tint: 0xbb7885, accent: 0xe8bdc7, waters: "dolphin", weight: 6, max_group: 4 }),
    ("dolphin_white", Fish { health: 15.0, length: 1.30, height: 0.605, tint: 0xc9d2d4, accent: 0xf0f0e9, waters: "dolphin", weight: 6, max_group: 4 }),
    ("piranha", Fish { health: 5.0, length: 0.50, height: 0.30, tint: 0x726451, accent: 0xc54336, waters: "piranha", weight: 4, max_group: 3 }),
    ("manta_ray", Fish { health: 20.0, length: 1.40, height: 0.40, tint: 0x384859, accent: 0xc9ced0, waters: "ocean", weight: 10, max_group: 2 }),
    ("stingray", Fish { health: 8.0, length: 0.70, height: 0.30, tint: 0x776b51, accent: 0xcab589, waters: "stingray", weight: 10, max_group: 2 }),
    ("jellyfish_blue_dark", Fish::jelly(0x43588b, 0x758cb8)),
    ("jellyfish_blue_light", Fish::jelly(0x71b7cd, 0xb8e3ea)),
    ("jellyfish_blue_speckled", Fish::jelly(0x456f9e, 0x94b9d4)),
    ("jellyfish_green", Fish::jelly(0x77a464, 0xbed895)),
    ("jellyfish_orange_dark", Fish::jelly(0xa5553b, 0xde935e)),
    ("jellyfish_orange_light", Fish::jelly(0xe39d66, 0xf3c797)),
    ("jellyfish_orange_red", Fish::jelly(0xbf5741, 0xec986f)),
    ("jellyfish_orange_yellow", Fish::jelly(0xd4a63e, 0xf2d78a)),
    ("jellyfish_purple_gray", Fish::jelly(0x8b7c99, 0xbdb2c5)),
    ("jellyfish_purple", Fish::jelly(0x835da3, 0xb994c7)),
    ("jellyfish_red", Fish::jelly(0xa94758, 0xe68c9c)),
    ("jellyfish_white", Fish::jelly(0xc8d7d7, 0xeeede1)),
    ("shark", Fish { health: 30.0, length: 1.65, height: 0.90, tint: 0x546e78, accent: 0xc5c7be, waters: "shark_ocean", weight: 6, max_group: 2 }),
    ("salmon", Fish { health: 7.0, length: 0.70, height: 0.45, tint: 0x93514e, accent: 0x9f9d68, waters: "salmon", weight: 10, max_group: 4 }),
];

impl Fish {
    const fn jelly(tint: u32, accent: u32) -> Self {
        Self { health: 6.0, length: 0.45, height: 0.575, tint, accent, waters: "jellyfish", weight: 1, max_group: 4 }
    }
}

pub fn has_egg(path: &str) -> bool {
    !matches!(path, "manta_ray" | "stingray") && !path.starts_with("jellyfish_") && !path.starts_with("dolphin_")
}

#[derive(Clone, Default)]
struct Motion {
    goal: Option<[f64; 3]>,
    choose_at: i64,
    dry_since: Option<i64>,
    last_bite: i64,
}

static SWIMMING: AttachmentType<Motion> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "fish_motion",
    default: Motion::default,
    codec: None,
    copy_on_death: false,
    sync: false,
};

fn find(kind: &str) -> Option<(&'static str, Fish)> {
    let path = kind.strip_prefix("mocreatures_horizon:")?;
    TYPES.iter().find(|(id, _)| *id == path).copied()
}

pub fn is_fish(kind: &str) -> bool { find(kind).is_some() }

fn habitat(fish: Fish) -> String { format!("mocreatures_horizon:fish_{}", fish.waters) }

pub fn register(registrar: &mut dyn Registrar) {
    for &(id, fish) in TYPES {
        let mut attributes = vec![
            ("minecraft:max_health".into(), fish.health),
            ("minecraft:movement_speed".into(), match id { "shark" => 0.55, _ if fish.waters == "jellyfish" => 0.15, _ => 0.50 }),
            ("minecraft:scale".into(), f64::from(fish.height) / 0.85),
        ];
        match id {
            _ if fish.waters == "dolphin" => attributes.push(("minecraft:attack_damage".into(), 4.5)),
            "angler" | "piranha" => attributes.push(("minecraft:attack_damage".into(), 3.5)),
            "shark" => {
                attributes.push(("minecraft:attack_damage".into(), 5.0));
                attributes.push(("minecraft:follow_range".into(), 32.0));
            }
            _ => {}
        }
        registrar.declare_entity_attributes(id, "minecraft:wolf", attributes).expect("fish attributes");
        registrar.declare_spawn_placement(id, SpawnPlacementRule {
            placement: SpawnPlacementType::InWater,
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: None,
            light: SpawnLight::Any,
            biome_tag: Some(habitat(fish)),
        }).expect("fish spawn rule");
    }
}

pub fn potential_spawns(host: &dyn Host, event: &mut PotentialSpawnsEvent<'_>) {
    // The supported mob templates have land categories, so contribute these only
    // to the aquatic ambient spawn pass. The placement check also caps the school.
    if event.category != "water_ambient" { return; }
    let Some(level) = host.level(event.dimension) else { return };
    if !water_at(host, level, event.pos) { return; }
    let Some(biome) = level.biome_at(host, event.pos) else { return; };
    let jelly_offset = (event.pos[0].div_euclid(16).wrapping_mul(17) + event.pos[2].div_euclid(16)).rem_euclid(12);
    let mut jelly_index = 0i32;
    let seed = (event.pos[0] as u32).wrapping_mul(0x9e3779b9)
        ^ (event.pos[2] as u32).wrapping_mul(0x85ebca6b)
        ^ (event.pos[1] as u32).wrapping_mul(0xc2b2ae35);
    let roll = seed ^ (seed >> 16);
    let dolphin = super::dolphin::spawn_variant(roll % 100);
    let fishy = roll % 11;
    let mut fishy_index = 0;
    for &(id, fish) in TYPES {
        if fish.waters == "dolphin" && id.strip_prefix("dolphin_") != Some(dolphin) { continue; }
        if fish.waters == "fishy" {
            let include = fishy_index == fishy;
            fishy_index += 1;
            if !include { continue; }
        }
        if fish.waters == "jellyfish" {
            let include = (jelly_index + jelly_offset).rem_euclid(12) < 8;
            jelly_index += 1;
            if !include { continue; }
        }
        if level.biome_in_tag(host, &biome, &habitat(fish)) != Some(true) { continue; }
        event.entries.push(SpawnEntry {
            entity: format!("mocreatures_horizon:{id}"),
            weight: fish.weight, min: 1, max: fish.max_group, constant: false,
        });
    }
}

// Horizon copies the wolf's creature category for these fish. Track naturally
// spawned fish separately so terrestrial spawns retain their own animal cap.
const WILD_WATER: &str = "mocreatures_horizon:natural_water_spawn";
const REGION_RADIUS: f64 = 128.0;
const FISH_LIMIT: usize = 24;

pub fn finalize(event: &mut FinalizeSpawnEvent<'_>) {
    if event.reason == SpawnReason::Natural && is_fish(event.kind) {
        let _ = event.edits.add_tag(event.mob, WILD_WATER);
    }
}

pub fn despawn(host: &dyn Host, event: &mut MobDespawnEvent<'_>) {
    if !is_fish(event.kind) { return; }
    let entity = event.mob.entity();
    if !entity.tags(host).is_some_and(|tags| tags.iter().any(|tag| tag == WILD_WATER))
        || host.living(entity).and_then(|living| living.owner(host)).is_some()
        || entity.is_vehicle(host) == Some(true)
        || entity.is_passenger(host) == Some(true)
    { return; }
    let Some(level) = host.level(event.dimension) else { return; };
    let Some(players) = level.online_players(host) else { return; };
    if players.is_empty() { return; }
    let in_range = players.iter().any(|player| {
        player.entity().distance_to_sqr(host, event.pos).is_some_and(|distance| distance <= REGION_RADIUS.powi(2))
    });
    if !in_range { *event.result = Despawn::Allow; }
}

pub fn placement(host: &dyn Host, event: &mut MobSpawnPlacementCheckEvent<'_>) {
    if event.reason != SpawnReason::Natural || !event.default_result || !is_fish(event.kind) { return; }
    let pos = [event.pos.x, event.pos.y, event.pos.z].map(f64::from);
    let anchor = event.level.online_players(host).unwrap_or_default().into_iter()
        .filter_map(|player| {
            let actor = player.entity();
            Some((actor.distance_to_sqr(host, pos)?, actor.position(host)?))
        })
        .min_by(|a,b| a.0.total_cmp(&b.0)).map_or(pos, |(_, anchor)| anchor);
    let regional = event.level.entities_in(host, anchor.map(|v| v-REGION_RADIUS), anchor.map(|v| v+REGION_RADIUS))
        .unwrap_or_default().into_iter()
        .filter(|entity| entity.kind(host).is_some_and(|kind| is_fish(&kind.id(host))))
        .take(FISH_LIMIT).count();
    if regional >= FISH_LIMIT { *event.result = SpawnCheck::Fail; return; }
    if super::dolphin::variant(event.kind).is_some() {
        let floor = [pos[0].div_euclid(16.0) * 16.0, pos[2].div_euclid(16.0) * 16.0];
        let in_chunk = event.level.entities_in(host, [floor[0], -64.0, floor[1]], [floor[0] + 16.0, 320.0, floor[1] + 16.0])
            .unwrap_or_default().into_iter()
            .any(|entity| entity.kind(host).is_some_and(|kind| super::dolphin::variant(&kind.id(host)).is_some()));
        if in_chunk { *event.result = SpawnCheck::Fail; return; }
    }
    let school = event.level.entities_in(host, pos.map(|x| x - 16.0), pos.map(|x| x + 16.0))
        .unwrap_or_default().into_iter()
        .filter(|entity| entity.kind(host).is_some_and(|kind| is_fish(&kind.id(host))))
        .take(12).count();
    if school >= 12 { *event.result = SpawnCheck::Fail; }
}

pub fn position_check(host: &dyn Host, event: &mut MobSpawnPositionCheckEvent<'_>) {
    if is_fish(event.kind) && event.reason == SpawnReason::Natural
        && water_at(host, event.level, event.pos.map(|n| n.floor() as i32)) {
        *event.result = SpawnCheck::Succeed;
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32, kind: &str) {
    let Some((_, fish)) = find(kind) else { return; };
    let Some(entity) = host.entity(id) else { return; };
    let Some(mob) = host.mob(entity) else { return; };
    if let Some(goals) = mob.goals(host) {
        for goal in goals { mob.remove_goal(host, goal.id); }
    }
    if let Some(goals) = mob.target_goals(host) {
        for goal in goals { mob.remove_target_goal(host, goal.id); }
    }
    super::sizes::restore_wolf_max_health(host, entity, fish.health);
    if entity.tags(host).is_some_and(|tags| tags.iter().any(|tag| tag == WILD_WATER)) {
        if entity.nbt(host).is_some_and(|data| data.contains_key(&"CustomName".into())) {
            let _ = entity.remove_tag(host, WILD_WATER);
        } else {
            let _ = entity.merge_nbt(host, [("PersistenceRequired".into(), Tag::Byte(1))].into());
        }
    }
    let _ = entity.set_air_supply(host, 300);
}

pub fn named(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return; };
    if entity.kind(host).is_some_and(|kind| is_fish(&kind.id(host))) {
        let _ = entity.remove_tag(host, WILD_WATER);
    }
}

fn water_at(host: &dyn Host, level: LevelRef, at: [i32; 3]) -> bool {
    level.fluid_state(host, at).is_some_and(|state| !state.is_empty()
        && matches!(state.fluid.id(host).as_str(), "minecraft:water" | "minecraft:flowing_water"))
}

pub(crate) fn submerged(host: &dyn Host, level: LevelRef, at: [f64; 3]) -> bool {
    water_at(host, level, at.map(|v| v.floor() as i32))
}

pub fn tick(host: &mut dyn ServerHost, id: u32, kind: &str) {
    let Some((path, fish)) = find(kind) else { return; };
    let Some(entity) = host.entity(id) else { return; };
    if host.living(entity).and_then(|living| living.alive(host)) != Some(true) { return; }
    let Some(level) = entity.level(host) else { return; };
    let Some(time) = level.game_time(host) else { return; };
    if (time + i64::from(id)) % 4 != 0 { return; }
    let Some(pos) = entity.position(host) else { return; };
    let holder = Holder::Entity(entity.id());
    let wet = submerged(host, level, [pos[0], pos[1] + 0.12, pos[2]]);
    if fish.waters == "dolphin" && wet && super::dolphin::ridden(host, entity, path, level, pos, time) { return; }
    if host.mob(entity).and_then(|mob| mob.no_ai(host)) != Some(false) { return; }
    if !wet {
        if (time + i64::from(id)) % 8 != 0 { return; }
        if entity.no_gravity(host) == Some(true) { let _ = entity.set_no_gravity(host, false); }
        let mut motion = SWIMMING.get_existing(host, holder).ok().flatten().unwrap_or_default();
        if motion.dry_since.is_none() {
            motion.dry_since = Some(time);
            motion.goal = None;
            let _ = SWIMMING.set(host, holder, motion);
        } else if let Some(since) = motion.dry_since && time >= since + 300 && (time - since) % 40 == 0 {
            let _ = entity.set_velocity(host, [0.0, 0.30, 0.0]);
            let _ = entity.hurt(host, "minecraft:drown", 1.0, None, None);
        }
        return;
    }
    if entity.no_gravity(host) != Some(true) { let _ = entity.set_no_gravity(host, true); }
    if (time + i64::from(id)) % 32 == 0 { let _ = entity.set_air_supply(host, 300); }

    if fish.waters == "dolphin" {
        super::dolphin::breed(host, entity, path, level, pos, time);
    }
    let mut motion = SWIMMING.get_existing(host, holder).ok().flatten().unwrap_or_default();
    let mut changed = motion.dry_since.take().is_some();
    if time >= motion.choose_at || motion.goal.is_none_or(|at| squared_distance(at, pos) < 0.09) {
        motion.choose_at = time + 36;
        motion.goal = nearby_response(host, level, entity, path, fish, pos)
            .or_else(|| wander_target(host, level, pos, id, time));
        changed = true;
    }
    if fish.waters == "jellyfish" || path == "stingray" {
        super::rays::sting(host, entity, level, pos, time);
    }
    if predatory(host, entity, path) && time >= motion.last_bite + 20
        && let Some(prey) = closest_prey(host, level, entity, pos, if path == "shark" { 1.30 } else { 0.85 }, path) {
        let _ = prey.hurt(host, "minecraft:mob_attack", if path == "shark" { 5.0 } else { 3.5 }, Some(entity), Some(entity));
        motion.last_bite = time;
        changed = true;
    }
    if let Some(goal) = motion.goal {
        let delta = [goal[0] - pos[0], goal[1] - pos[1], goal[2] - pos[2]];
        let distance = squared_distance(goal, pos).sqrt().max(0.001);
        let speed = match path {
            "shark" => 0.24,
            "angler" | "piranha" => 0.17,
            "manta_ray" => 0.12,
            "stingray" => 0.085,
            _ if fish.waters == "jellyfish" => 0.040,
            _ if fish.waters == "dolphin" => 0.19,
            _ if fish.waters == "fishy" => 0.10,
            _ if fish.health > 6.0 => 0.17,
            _ => 0.14,
        };
        let velocity = delta.map(|v| v * speed / distance);
        let ahead = [pos[0] + velocity[0] * 2.0, pos[1] + velocity[1] * 2.0 + 0.12, pos[2] + velocity[2] * 2.0];
        if submerged(host, level, ahead) && level.line_of_sight(host, pos, ahead) == Some(true) {
            let _ = entity.set_velocity(host, velocity);
            let yaw = (-delta[0]).atan2(delta[2]).to_degrees() as f32;
            let pitch = (-delta[1]).atan2(delta[0].hypot(delta[2])).to_degrees() as f32;
            let _ = entity.set_rotation(host, yaw, pitch);
        } else {
            let _ = entity.set_velocity(host, [0.0; 3]);
            motion.goal = None;
            changed = true;
        }
    }
    if changed { let _ = SWIMMING.set(host, holder, motion); }
}

fn squared_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.into_iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum()
}

fn predatory(host: &dyn Host, entity: EntityRef, path: &str) -> bool {
    if !matches!(path, "angler" | "shark" | "piranha") { return false; }
    host.living(entity).is_some_and(|living| {
        living.owner(host).is_none() && (path != "shark" || living.baby(host) == Some(false))
    }) && entity.level(host).and_then(|level| level.difficulty(host)) != Some("peaceful")
}

fn closest_prey(host: &dyn Host, level: LevelRef, hunter: EntityRef, pos: [f64; 3], radius: f64, path: &str) -> Option<EntityRef> {
    level.entities_in(host, pos.map(|v| v - radius), pos.map(|v| v + radius))?
        .into_iter().filter_map(|other| {
            let distance = other.distance_to_sqr(host, pos)?;
            if other == hunter || distance > radius * radius { return None; }
            let kind = other.kind(host)?.id(host);
            let candidate = if path == "shark" {
                (is_fish(&kind) && kind != SHARK) || matches!(kind.as_str(), "minecraft:player" |
                    "minecraft:squid" | "minecraft:glow_squid")
            } else {
                find(&kind).is_some_and(|(_, fish)| fish.health == 4.0 || fish.waters == "fishy")
            };
            if !candidate || other.spectator(host) == Some(true) { return None; }
            let at = other.position(host)?;
            (host.living(other)?.alive(host) == Some(true)
                && submerged(host, level, at) && level.line_of_sight(host, pos, at) == Some(true))
                .then_some((distance, other))
        }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, other)| other)
}

fn nearby_response(host: &dyn Host, level: LevelRef, fish: EntityRef, id: &str, profile: Fish, pos: [f64; 3]) -> Option<[f64; 3]> {
    if let Some(owner) = host.living(fish).and_then(|living| living.owner(host)) {
        return level.online_players(host)?.into_iter().find(|player| player.uuid() == owner)
            .and_then(|player| player.entity().position(host))
            .filter(|&at| squared_distance(pos, at) > 3.0 && submerged(host, level, at));
    }
    if matches!(id, "angler" | "shark" | "piranha") {
        return if predatory(host, fish, id) {
            closest_prey(host, level, fish, pos, if id == "shark" { 16.0 } else { 7.0 }, id)?.position(host)
        } else { None };
    }
    let (distance, threat) = level.entities_in(host, pos.map(|v| v - 2.0), pos.map(|v| v + 2.0))?
        .into_iter().filter_map(|other| {
            if other == fish || other.spectator(host) == Some(true) { return None; }
            let at = other.position(host)?;
            let distance = squared_distance(pos, at);
            if distance >= 4.0 || distance <= 0.01 { return None; }
            let kind = other.kind(host)?.id(host);
            let fish_threat = matches!(kind.as_str(), "mocreatures_horizon:angler" | "mocreatures_horizon:piranha" | SHARK) || find(&kind).is_some_and(|(_, other)| other.height > profile.height);
            let living = host.living(other)?;
            if !fish_threat && (is_fish(&kind) || !submerged(host, level, at)) { return None; }
            (living.alive(host) == Some(true) && level.line_of_sight(host, pos, at) == Some(true)).then_some((distance, other))
        }).min_by(|a, b| a.0.total_cmp(&b.0))?;
    let at = threat.position(host)?;
    let factor = 2.2 / distance.sqrt();
    let escape = [pos[0] + (pos[0] - at[0]) * factor, pos[1], pos[2] + (pos[2] - at[2]) * factor];
    submerged(host, level, escape).then_some(escape)
}

fn wander_target(host: &dyn Host, level: LevelRef, pos: [f64; 3], id: u32, time: i64) -> Option<[f64; 3]> {
    let phase = (time as u64).wrapping_mul(0xc2b2ae3d27d4eb4f)
        .wrapping_add(u64::from(id).wrapping_mul(0x9e3779b97f4a7c15));
    let angle = (phase >> 53) as f64 * std::f64::consts::TAU / 2048.0;
    for index in 0..6 {
        let heading = angle + f64::from(index) * std::f64::consts::TAU / 6.0;
        let y = f64::from(((phase >> (index * 3)) & 7) as i32 - 3) * 0.24;
        for distance in [2.4, 1.1] {
            let at = [pos[0] + distance * heading.cos(), pos[1] + y, pos[2] + distance * heading.sin()];
            if submerged(host, level, at) && level.line_of_sight(host, pos, at) == Some(true) { return Some(at); }
        }
    }
    None
}

impl EntityRenderer for Fish {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        if self.waters == "dolphin" {
            super::dolphin::render(state, draw, self.tint, self.accent);
            return Ok(());
        }
        if self.waters == "jellyfish" {
            super::rays::jelly(state, draw, self.tint, self.accent);
            return Ok(());
        }
        if self.tint == 0x384859 || self.waters == "stingray" {
            super::rays::ray(state, draw, self.tint, self.accent, self.waters != "stingray");
            return Ok(());
        }
        let Some(living) = &state.living else { return Ok(()); };
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -state.yaw, [0.0; 3]);
        let pivot = [0.0, 0.13, 0.0];
        if living.is_in_water {
            draw.rotate_about([1.0, 0.0, 0.0], state.pitch, pivot);
        } else {
            draw.rotate_about([0.0, 0.0, 1.0], 80.0 + (state.age * 0.7).sin() * 8.0, pivot);
        }
        if self.waters == "shark_ocean" { draw.scale([1.95, 1.0, 1.0]); }
        let body = if self.tint == 0xeddfa9 || self.tint == 0x3667af { 1.23 } else { 1.0 };
        draw.scale([living.age_scale, self.height / 0.30 * living.age_scale * body, self.length / 0.50 * living.age_scale]);
        super::color_box(draw, [-0.054, 0.07, -0.132], [0.054, 0.183, 0.131], self.tint);
        super::color_box(draw, [-0.048, 0.047, -0.084], [0.048, 0.079, 0.118], self.accent);
        super::color_box(draw, [-0.032, 0.087, 0.127], [0.032, 0.159, 0.170], self.tint);
        super::color_box(draw, [-0.015, 0.181, -0.064], [0.015, 0.237, 0.069], self.accent);
        if self.waters == "shark_ocean" {
            super::color_box(draw, [-0.013, 0.225, -0.025], [0.013, 0.294, 0.037], self.tint);
            super::color_box(draw, [-0.038, 0.087, 0.159], [0.038, 0.105, 0.182], 0x454544);
        }
        if self.waters == "fishy" && matches!(self.tint, 0xe0813a | 0xe58d4d | 0x31353b) {
            for z in [-0.096, 0.034] {
                super::color_box(draw, [-0.055, 0.074, z], [0.055, 0.184, z + 0.024], self.accent);
            }
        }
        for sign in [-1.0_f32, 1.0] {
            let x = sign * 0.052;
            super::color_box(draw, [x - 0.008, 0.126, 0.102], [x + 0.008, 0.153, 0.140], 0x241e1d);
            let x = sign * 0.070;
            super::color_box(draw, [x - 0.026, 0.078, -0.062], [x + 0.026, 0.091, 0.046], self.accent);
        }
        draw.rotate_about([0.0, 1.0, 0.0], (state.age * 0.56).sin() * 29.0, [0.0, 0.123, -0.121]);
        super::color_box(draw, [-0.031, 0.091, -0.202], [0.031, 0.160, -0.116], self.tint);
        super::color_box(draw, [-0.019, 0.051, -0.249], [0.019, 0.207, -0.186], self.accent);
        draw.pop();
        Ok(())
    }
}
