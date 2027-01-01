use mod_api::{
    ActiveEffect, AttachmentCodec, AttachmentError, AttachmentType, BlockEntityDrawContext,
    EntityInvulnerabilityCheckEvent, EntityRef, EntityRenderState, EntityRenderer, Heightmap,
    Holder, Host, Identifier, ItemStack, LightLayer, LivingChangeTargetEvent, LivingDamagePostEvent,
    LivingDeathEvent, MobSpawnPlacementCheckEvent, Registrar, ServerHost,
    SpawnCheck, SpawnLight, SpawnPlacementRule, SpawnPlacementType, SpawnReason, Tag,
};

#[derive(Clone, Copy)]
pub struct Scorpion {
    pub id: &'static str,
    health: f64,
    speed: f64,
    damage: f64,
    armor: f64,
    colors: [u32; 3],
    sting: &'static [(&'static str, i32, i32)],
}

pub const WILD: &[Scorpion] = &[
    Scorpion { id: "cave_scorpion", health: 20.0, speed: 0.325, damage: 3.5, armor: 4.0,
        colors: [0x373339, 0x24252c, 0x725f89], sting: &[("nausea", 300, 0), ("weakness", 300, 0)] },
    Scorpion { id: "dirt_scorpion", health: 25.0, speed: 0.30, damage: 4.0, armor: 3.0,
        colors: [0x805535, 0x583b26, 0xbd8d53], sting: &[("poison", 300, 1)] },
    Scorpion { id: "fire_scorpion", health: 30.0, speed: 0.34, damage: 4.0, armor: 5.0,
        colors: [0x9a3c24, 0x532524, 0xf8a03c], sting: &[] },
    Scorpion { id: "frost_scorpion", health: 30.0, speed: 0.30, damage: 3.5, armor: 5.0,
        colors: [0x58869e, 0x385e74, 0xbeced2], sting: &[("slowness", 500, 0)] },
    Scorpion { id: "undead_scorpion", health: 25.0, speed: 0.325, damage: 3.5, armor: 4.0,
        colors: [0x515340, 0x32392e, 0xa9a179], sting: &[("blindness", 300, 0), ("wither", 300, 0)] },
];

#[derive(Clone, Copy, Default)]
struct Life {
    adult_at: i64,
    brood: bool,
}

static LIFE: AttachmentType<Life> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "scorpion_life",
    default: Life::default,
    codec: Some(AttachmentCodec {
        encode: |life| Ok([
            ("adult_at".into(), Tag::Long(life.adult_at)),
            ("brood".into(), Tag::Byte(i8::from(life.brood))),
        ].into()),
        decode: |data| {
            let Some(Tag::Long(adult_at)) = data.get(&"adult_at".into()) else { return Err(AttachmentError::Decode); };
            let Some(Tag::Byte(brood)) = data.get(&"brood".into()) else { return Err(AttachmentError::Decode); };
            Ok(Life { adult_at: *adult_at, brood: *brood != 0 })
        },
    }),
    copy_on_death: false,
    sync: false,
};

static LAST_STING: AttachmentType<i64> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "scorpion_sting_tick",
    default: || i64::MIN,
    codec: None,
    copy_on_death: false,
    sync: false,
};

pub fn find(kind: &str) -> Option<Scorpion> {
    let path = kind.strip_prefix("mocreatures_horizon:")?;
    WILD.iter().find(|profile| profile.id == path).copied()
}

pub fn family(kind: &str) -> Option<Scorpion> {
    find(kind).or_else(|| super::pet_scorpion::index(kind).map(|index| WILD[index]))
}

fn hash(time: i64, entity: u32) -> u64 {
    let mut value = (time as u64).wrapping_add(u64::from(entity).wrapping_mul(0x9e3779b97f4a7c15));
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
    value ^ (value >> 31)
}

fn habitat(profile: Scorpion) -> String { format!("mocreatures_horizon:{}_habitat", profile.id) }

pub fn register(registrar: &mut dyn Registrar) {
    for &profile in WILD {
        registrar.declare_entity_attributes(profile.id, "minecraft:zombie", [
            ("minecraft:max_health".into(), profile.health),
            ("minecraft:movement_speed".into(), profile.speed),
            ("minecraft:attack_damage".into(), profile.damage),
            ("minecraft:armor".into(), profile.armor),
            ("minecraft:scale".into(), 0.45),
            ("minecraft:spawn_reinforcements".into(), 0.0),
        ].into()).expect("scorpion attributes");
        registrar.declare_spawn_placement(profile.id, SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround,
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: None,
            light: if profile.id == "fire_scorpion" { SpawnLight::Any } else { SpawnLight::Dark },
            biome_tag: Some(habitat(profile)),
        }).expect("scorpion spawn placement");
    }
}

pub fn placement(host: &dyn Host, event: &mut MobSpawnPlacementCheckEvent<'_>) {
    if event.reason != SpawnReason::Natural || !event.default_result || find(event.kind).is_none() { return; }
    let at = [event.pos.x, event.pos.y, event.pos.z];
    if event.kind.ends_with(":cave_scorpion") && (at[1] >= 50 || event.level.can_see_sky(host, at) != Some(false)) {
        *event.result = SpawnCheck::Fail;
        return;
    }
    let pos = at.map(f64::from);
    let neighbors = event.level.entities_in(host, pos.map(|v| v - 16.0), pos.map(|v| v + 16.0)).unwrap_or_default();
    if neighbors.into_iter().filter(|e| e.kind(host).is_some_and(|kind| kind.id(host) == event.kind)).take(3).count() >= 3 {
        *event.result = SpawnCheck::Fail;
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return; };
    let key = Holder::Entity(id);
    if LIFE.get_existing(host, key).ok().flatten().is_some() { return; }
    let time = entity.level(host).and_then(|level| level.game_time(host)).unwrap_or_default();
    let _ = LIFE.set(host, key, Life { adult_at: 0, brood: hash(time, id) % 4 == 0 });
}

fn bright(host: &dyn Host, entity: EntityRef) -> Option<bool> {
    let level = entity.level(host)?;
    let at = entity.block_position(host)?;
    let block = level.brightness(host, LightLayer::Block, at)?;
    let sky = level.brightness(host, LightLayer::Sky, at)? - level.get_sky_darken(host)?;
    Some(block.max(sky) >= 12)
}

pub fn target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) {
    let scorpion = event.mob.entity();
    let Some(target) = *event.new_target else { return; };
    if scorpion.kind(host).and_then(|kind| find(&kind.id(host))).is_none() || bright(host, scorpion) != Some(true) { return; }
    if host.living(scorpion).and_then(|living| living.last_attacker(host)) != Some(target.entity()) {
        *event.new_target = None;
    }
}

pub fn tick(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(level) = entity.level(host) else { return; };
    let Some(time) = level.game_time(host) else { return; };
    if (time + i64::from(id)) % 20 != 0 { return; }
    let holder = Holder::Entity(id);
    let Some(life) = LIFE.get_existing(host, holder).ok().flatten() else { return; };
    if life.adult_at > 0 {
        let size = (1.0 - (life.adult_at - time) as f64 / 30_000.0).clamp(0.2, 1.0);
        if let Some(living) = host.living(entity) {
            let _ = living.set_attribute_base(host, "minecraft:scale", size * 0.45);
        }
        if time >= life.adult_at { let _ = LIFE.set(host, holder, Life::default()); }
        return;
    }
    let Some(mob) = host.mob(entity) else { return; };
    let roll = hash(time, id);
    if roll % 5 == 0 && mob.target(host).is_some() && bright(host, entity) == Some(true) {
        let _ = mob.set_target(host, None);
    }
    if roll % 5 != 0 || life.brood || mob.no_ai(host) != Some(false) || entity.is_vehicle(host) == Some(true) { return; }
    let Some(pos) = entity.position(host) else { return; };
    if let Some(rider) = level.entities_in(host, pos.map(|v| v - 2.0), pos.map(|v| v + 2.0))
        .unwrap_or_default().into_iter().find(|&other| {
            other.is_passenger(host) != Some(true)
                && other.kind(host).is_some_and(|kind| matches!(kind.id(host).as_str(),
                    "minecraft:skeleton" | "minecraft:zombie" | "mocreatures_horizon:silver_skeleton"))
                && host.living(other).and_then(|living| living.alive(host)) == Some(true)
        }) {
        let _ = rider.start_riding(host, entity, false);
    }
}

pub fn melee_hit(event: &LivingDamagePostEvent<'_>) -> Option<(u32, u32)> {
    if !matches!(event.source.damage_type, "minecraft:mob_attack" | "mob_attack") || event.container.new_damage() <= 0.0 { return None; }
    Some((event.source.causing.try_into().ok()?, event.entity.try_into().ok()?))
}

pub fn sting(host: &mut dyn ServerHost, source: u32, target: u32) {
    let Some(scorpion) = host.entity(source) else { return; };
    let Some(profile) = scorpion.kind(host).and_then(|kind| family(&kind.id(host))) else { return; };
    let Some(target) = host.entity(target) else { return; };
    if scorpion.level(host) != target.level(host) { return; }
    let Some(living) = host.living(target) else { return; };
    let Some(time) = scorpion.level(host).and_then(|level| level.game_time(host)) else { return; };
    if hash(time ^ i64::from(target.id()), scorpion.id()) % 5 != 0 { return; }
    let key = Holder::Entity(scorpion.id());
    if LAST_STING.get_existing(host, key).ok().flatten().is_some_and(|previous| time.saturating_sub(previous) < 51) { return; }
    if profile.id == "fire_scorpion" {
        let ticks = target.fire_ticks(host).unwrap_or_default().max(300);
        let _ = target.set_remaining_fire_ticks(host, ticks);
    }
    for &(effect, ticks, amplifier) in profile.sting {
        if let Some(effect) = host.effect_key(&format!("minecraft:{effect}")) {
            let _ = living.add_effect(host, &ActiveEffect::new(effect, ticks, amplifier, false, true, true));
        }
    }
    let _ = LAST_STING.set(host, key, time);
}

pub fn invulnerability(event: &mut EntityInvulnerabilityCheckEvent<'_>) {
    if family(event.kind).is_some_and(|profile| profile.id == "fire_scorpion") && matches!(event.source.damage_type.strip_prefix("minecraft:").unwrap_or(event.source.damage_type),
        "in_fire" | "on_fire" | "lava" | "hot_floor" | "campfire") {
        event.invulnerable = true;
    }
}

pub fn death(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) {
    if event.cancelled { return; }
    let Some(profile) = find(event.kind) else { return; };
    let Some(entity) = host.entity(event.entity) else { return; };
    let Some(level) = entity.level(host) else { return; };
    let Some(time) = level.game_time(host) else { return; };
    let key = Holder::Entity(entity.id());
    let life = LIFE.get_existing(host, key).ok().flatten().unwrap_or_default();
    if life.adult_at > time { return; }
    let Some(pos) = entity.position(host) else { return; };
    let roll = hash(time, entity.id());
    if life.brood && let Some(dimension) = level.dimension().id(host) {
        for index in 0..(roll % 5) {
            let angle = index as f64 * std::f64::consts::FRAC_PI_2;
            let at = [pos[0] + angle.cos() * 0.35, pos[1], pos[2] + angle.sin() * 0.35];
            if let Some(child) = host.summon(&dimension, event.kind, at, [].into()).and_then(|id| host.entity(id)) {
                let _ = LIFE.set(host, Holder::Entity(child.id()), Life { adult_at: time + 24_000, brood: false });
                if let Some(living) = host.living(child) { let _ = living.set_attribute_base(host, "minecraft:scale", 0.09); }
            }
        }
    }
    let chance = if life.brood { 33 } else { 17 };
    if (roll >> 16) % 100 < chance
        && let Ok(name) = Identifier::parse(&format!("mocreatures_horizon:{}_egg", profile.id))
        && let Some(stack) = host.item_key(&name).and_then(|item| ItemStack::new(item, 1)) {
        let _ = level.spawn_item(host, pos[0], pos[1] + 0.15, pos[2], stack, 10);
    }
}

impl EntityRenderer for Scorpion {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let [body, joint, accent] = self.colors;
        let cube = super::color_box;
        draw.push();
        if living.scale != 1.0 { draw.scale([1.0 / 0.45; 3]); }
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        cube(draw, [-0.31, 0.16, -0.35], [0.31, 0.43, 0.28], body);
        for index in 0..5 {
            let z = -0.32 + index as f32 * 0.11;
            cube(draw, [-0.315, 0.423, z], [0.315, 0.47, z + 0.079], accent);
        }
        cube(draw, [-0.24, 0.16, 0.22], [0.24, 0.37, 0.41], joint);
        let phase = state.age * 0.52;
        for side in [-1.0_f32, 1.0] {
            draw.push();
            draw.scale([side, 1.0, 1.0]);
            cube(draw, [0.087, 0.27, 0.407], [0.128, 0.32, 0.422], accent);
            for leg in 0..4 {
                let z = -0.28 + leg as f32 * 0.154;
                draw.push();
                draw.rotate_about([0.0, 1.0, 0.0], (phase + z * 16.0).sin() * 18.0 * living.walk_animation_speed, [0.31, 0.27, z]);
                cube(draw, [0.29, 0.219, z - 0.027], [0.547, 0.293, z + 0.025], body);
                cube(draw, [0.51, 0.09, z - 0.024], [0.587, 0.271, z + 0.021], joint);
                cube(draw, [0.566, 0.007, z - 0.023], [0.671, 0.091, z + 0.019], body);
                draw.pop();
            }
            draw.rotate_about([0.0, 1.0, 0.0], (phase * 0.48).sin() * 9.0, [0.20, 0.22, 0.31]);
            cube(draw, [0.19, 0.173, 0.289], [0.38, 0.27, 0.48], joint);
            cube(draw, [0.24, 0.148, 0.45], [0.497, 0.31, 0.653], body);
            cube(draw, [0.246, 0.175, 0.59], [0.324, 0.257, 0.715], accent);
            cube(draw, [0.42, 0.171, 0.59], [0.499, 0.262, 0.748], body);
            draw.pop();
        }
        draw.rotate_about([1.0, 0.0, 0.0], (state.age * 0.13).sin() * 9.0, [0.0, 0.34, -0.30]);
        for (y, z, width) in [(0.39, -0.40, 0.109), (0.53, -0.46, 0.093), (0.66, -0.44, 0.073), (0.77, -0.37, 0.062), (0.81, -0.24, 0.049)] {
            cube(draw, [-width, y - 0.073, z - 0.074], [width, y + 0.073, z + 0.075], body);
        }
        cube(draw, [-0.037, 0.772, -0.194], [0.037, 0.854, -0.076], accent);
        cube(draw, [-0.023, 0.723, -0.102], [0.023, 0.803, -0.064], joint);
        draw.pop();
        Ok(())
    }
}

