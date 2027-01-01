use mod_api::{
    AttachmentType, EntityRef, GoalSpec, Holder, Host, LightLayer, LivingChangeTargetEvent,
    EntityInvulnerabilityCheckEvent, Heightmap, MobFilter, Registrar, ServerHost, SpawnLight,
    ParticleKey, ParticleOptions, SpawnPlacementRule, SpawnPlacementType,
};

static UNLIT_IN_SUN: AttachmentType<bool> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "rat_unlit_in_sun",
    default: || false,
    codec: None,
    copy_on_death: false,
    sync: false,
};

pub const VARIANTS: [(&str, u32, u32, u32); 3] = [
    ("rat_brown", 0x614633, 0x816047, 0x8d6059),
    ("rat_black", 0x38363a, 0x555057, 0x755356),
    ("rat_white", 0xe8e0d4, 0xf3ece1, 0xbc8080),
];

pub fn is_rat(kind: &str) -> bool {
    kind.strip_prefix("mocreatures_horizon:")
        .is_some_and(|path| VARIANTS.iter().any(|(name, ..)| *name == path))
}

pub fn register_goals(host: &mut dyn ServerHost, id: u32) {
    let Some(mob) = host.entity(id).and_then(|entity| host.mob(entity)) else { return };
    if let Some(goals) = mob.goals(host) {
        for goal in goals { mob.remove_goal(host, goal.id); }
    }
    if let Some(goals) = mob.target_goals(host) {
        for goal in goals { mob.remove_target_goal(host, goal.id); }
    }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 2, &GoalSpec::MeleeAttack { speed: 1.0, follow_unseen: true });
    mob.add_goal(host, 8, &GoalSpec::LookAtPlayer {
        range: 8.0, probability: 0.02, only_horizontal: false, mobs: false, only: None,
    });
    mob.add_target_goal(host, 1, &GoalSpec::HurtByTarget { alert: true });
    mob.add_target_goal(host, 2, &GoalSpec::NearestTarget {
        prey: MobFilter::Player, must_see: true, must_reach: false, interval: 10,
    });
    mob.add_target_goal(host, 3, &GoalSpec::NearestTarget {
        prey: MobFilter::Species(vec!["minecraft:iron_golem".into()]),
        must_see: true, must_reach: false, interval: 10,
    });
}

fn in_bright_light(host: &dyn Host, entity: mod_api::EntityRef) -> Option<bool> {
    let level = entity.level(host)?;
    let [x, y, z] = entity.position(host)?;
    let pos = [x.floor() as i32, (y + 0.23).floor() as i32, z.floor() as i32];
    let block = level.brightness(host, LightLayer::Block, pos)?;
    let sky = level.brightness(host, LightLayer::Sky, pos)? - level.get_sky_darken(host)?;
    // The Java brightness curve reaches 0.5 at light level 12.
    Some(block.max(sky) >= 12)
}

pub fn restrict_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) {
    let Some(target) = *event.new_target else { return };
    let entity = event.mob.entity();
    if !entity.kind(host).is_some_and(|kind| { let id = kind.id(host); is_rat(&id) || id == HELL_RAT || id == super::silver::ID }) {
        return;
    }
    let retaliating = host.living(entity).and_then(|living| living.last_attacker(host))
        == Some(target.entity());
    if !retaliating && in_bright_light(host, entity) == Some(true) {
        *event.new_target = None;
    }
}

pub fn before_tick(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return };
    if !entity.fire_ticks(host).is_some_and(|ticks| ticks <= 0) { return; }
    let Some(level) = entity.level(host) else { return };
    let Some([x, y, z]) = entity.position(host) else { return };
    let at = [x.floor() as i32, (y + 0.23).floor() as i32, z.floor() as i32];
    if level.get_sky_darken(host) == Some(0) && level.can_see_sky(host, at) == Some(true) {
        let _ = UNLIT_IN_SUN.set(host, Holder::Entity(entity.id()), true);
    }
}

pub(crate) fn extinguish_sun_ignition(host: &mut dyn ServerHost, entity: EntityRef) {
    let holder = Holder::Entity(entity.id());
    if UNLIT_IN_SUN.get_existing(host, holder).ok().flatten() != Some(true) { return; }
    let _ = UNLIT_IN_SUN.remove(host, holder);
    // The zombie template leaves 158–160 ticks on the first sunlight ignition.
    // Fire already present before this tick is left alone.
    if entity.fire_ticks(host).is_some_and(|ticks| (158..=160).contains(&ticks)) {
        let _ = entity.clear_fire(host);
    }
}

pub fn tick(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return };
    let Some(level) = entity.level(host) else { return };
    extinguish_sun_ignition(host, entity);
    let Some(time) = level.game_time(host) else { return };
    if (time + i64::from(id)) % 80 != 0 { return; }
    let Some(mob) = host.mob(entity) else { return };
    if mob.target(host).is_some() && in_bright_light(host, entity) == Some(true) {
        mob.set_target(host, None);
    }
}

pub const HELL_RAT: &str = "mocreatures_horizon:hell_rat";
static FLAME: std::sync::OnceLock<ParticleKey> = std::sync::OnceLock::new();

pub fn register_hell_rat(registrar: &mut dyn Registrar) {
    let _ = FLAME.set(registrar.particle_key("minecraft:flame"));
    registrar.declare_spawn_placement("hell_rat", SpawnPlacementRule {
        placement: SpawnPlacementType::OnGround,
        heightmap: Heightmap::MotionBlockingNoLeaves,
        spawnable_on: None,
        light: SpawnLight::Dark,
        biome_tag: Some("mocreatures_horizon:hell_rat_habitat".into()),
    }).expect("hell rat habitat");
}

pub fn hell_rat_invulnerability(event: &mut EntityInvulnerabilityCheckEvent<'_>) {
    if event.kind == HELL_RAT
        && matches!(event.source.damage_type.strip_prefix("minecraft:").unwrap_or(event.source.damage_type),
            "in_fire" | "on_fire" | "lava" | "hot_floor" | "campfire")
    {
        event.invulnerable = true;
    }
}

pub fn hell_rat_tick(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return; };
    if entity.fire_ticks(host).is_some_and(|ticks| ticks > 0) {
        let _ = entity.clear_fire(host);
    }
    if let Some(level) = entity.level(host)
        && level.game_time(host).is_some_and(|t| (t + i64::from(id)) % 8 == 0)
        && let Some([x, y, z]) = entity.position(host)
        && let Some(&flame) = FLAME.get()
    {
        let _ = level.send_particles(host, &ParticleOptions::simple(flame), None,
            [x, y + 0.36, z], [0.22, 0.27, 0.22], 0.005, 2);
    }
    tick(host, id);
}

pub fn burn_from_hell_rat_bite(host: &mut dyn ServerHost, source: u32, target: u32) {
    let Some(rat) = host.entity(source) else { return; };
    if rat.kind(host).is_none_or(|kind| kind.id(host) != HELL_RAT) { return; }
    let Some(victim) = host.entity(target) else { return; };
    if victim.level(host) == rat.level(host) && victim.fire_immune(host) != Some(true)
        && victim.fire_ticks(host).is_some_and(|ticks| ticks < 100)
    {
        let _ = victim.set_remaining_fire_ticks(host, 100);
    }
}



