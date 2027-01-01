use mod_api::{
    AttachmentType, BlockEntityDrawContext, EntityInvulnerabilityCheckEvent, EntityRef,
    EntityRenderState, EntityRenderer, ExplosionDetonateEvent, ExplosionInteraction,
    ExplosionSettings, GameRuleValue, GoalSpec, Heightmap, Holder, Host, HostBlockStates, LightLayer,
    LivingChangeTargetEvent, MobFilter, MobSpawnPlacementCheckEvent, Registrar, ServerHost,
    SoundSource, SpawnCheck, SpawnLight, SpawnPlacementRule, SpawnPlacementType, SpawnReason,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ogre {
    Green,
    Cave,
    Fire,
}

impl Ogre {
    pub const ALL: [Self; 3] = [Self::Green, Self::Cave, Self::Fire];

    pub fn id(self) -> &'static str {
        match self {
            Self::Green => "mocreatures_horizon:green_ogre",
            Self::Cave => "mocreatures_horizon:cave_ogre",
            Self::Fire => "mocreatures_horizon:fire_ogre",
        }
    }

    fn stats(self) -> (f64, f64, f64) {
        match self {
            Self::Green => (50.0, 8.0, 7.0),
            Self::Cave => (60.0, 10.0, 8.0),
            Self::Fire => (65.0, 9.0, 7.5),
        }
    }

    fn blast_power(self) -> f32 {
        if self == Self::Cave { 2.5 } else { 2.0 }
    }
}

pub fn kind(id: &str) -> Option<Ogre> {
    Ogre::ALL.into_iter().find(|ogre| ogre.id() == id)
}

static SMASH_AT: AttachmentType<i64> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "ogre_smash_at",
    default: || 0,
    codec: None,
    copy_on_death: false,
    sync: false,
};

thread_local! {
    static SMASHES: std::cell::RefCell<Vec<(EntityRef, Ogre)>> = const { std::cell::RefCell::new(Vec::new()) };
    static BLAST: std::cell::Cell<Option<([f64; 3], f64)>> = const { std::cell::Cell::new(None) };
}

pub fn register(registrar: &mut dyn Registrar) {
    for ogre in Ogre::ALL {
        let name = ogre.id().trim_start_matches("mocreatures_horizon:");
        let (health, armor, attack) = ogre.stats();
        registrar.declare_entity_attributes(name, "minecraft:zombie", vec![
            ("minecraft:max_health".into(), health),
            ("minecraft:armor".into(), armor),
            ("minecraft:attack_damage".into(), attack),
            ("minecraft:movement_speed".into(), 0.25),
            ("minecraft:follow_range".into(), 12.0),
            ("minecraft:spawn_reinforcements".into(), 0.0),
            ("minecraft:scale".into(), 3.05 / 1.95),
        ]).expect("ogre attributes");
        registrar.declare_spawn_placement(name, SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround,
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: None,
            light: SpawnLight::Dark,
            biome_tag: Some(format!("mocreatures_horizon:{name}_habitats").into()),
        }).expect("ogre habitat");
    }
}

pub fn placement(host: &dyn Host, event: &mut MobSpawnPlacementCheckEvent<'_>) {
    if kind(event.kind) != Some(Ogre::Cave) || event.reason != SpawnReason::Natural { return; }
    let at = [event.pos.x, event.pos.y, event.pos.z];
    if at[1] >= 50 || event.level.can_see_sky(host, at) != Some(false) {
        *event.result = SpawnCheck::Fail;
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32) {
    let Some(mob) = host.entity(id).and_then(|entity| host.mob(entity)) else { return; };
    for goal in mob.goals(host).unwrap_or_default() { mob.remove_goal(host, goal.id); }
    for goal in mob.target_goals(host).unwrap_or_default() { mob.remove_target_goal(host, goal.id); }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 2, &GoalSpec::MeleeAttack { speed: 1.0, follow_unseen: true });
    mob.add_goal(host, 7, &GoalSpec::Stroll {
        speed: 1.0, interval: 100, water_avoiding: Some(0.8), swim: false, flying: false,
    });
    mob.add_goal(host, 8, &GoalSpec::LookAtPlayer {
        range: 8.0, probability: 0.02, only_horizontal: false, mobs: false, only: None,
    });
    mob.add_target_goal(host, 1, &GoalSpec::HurtByTarget { alert: false });
    mob.add_target_goal(host, 2, &GoalSpec::NearestTarget {
        prey: MobFilter::Player, must_see: false, must_reach: false, interval: 10,
    });
}

fn bright(host: &dyn Host, entity: EntityRef) -> bool {
    let Some(level) = entity.level(host) else { return false; };
    let Some(pos) = entity.position(host) else { return false; };
    let at = pos.map(|n| n.floor() as i32);
    let block = level.brightness(host, LightLayer::Block, at).unwrap_or(0);
    let sky = level.brightness(host, LightLayer::Sky, at).unwrap_or(0)
        - level.get_sky_darken(host).unwrap_or(15);
    block.max(sky) >= 12
}

pub fn restrict_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) {
    let entity = event.mob.entity();
    let Some(target) = *event.new_target else { return; };
    if entity.kind(host).is_some_and(|key| kind(&key.id(host)).is_some())
        && host.living(entity).and_then(|living| living.last_attacker(host)) != Some(target.entity())
        && bright(host, entity)
    {
        *event.new_target = None;
    }
}

pub fn invulnerability(event: &mut EntityInvulnerabilityCheckEvent<'_>) {
    if kind(event.kind) == Some(Ogre::Fire)
        && matches!(event.source.damage_type.trim_start_matches("minecraft:"),
            "in_fire" | "on_fire" | "lava" | "hot_floor" | "campfire")
    {
        event.invulnerable = true;
    }
}

pub fn tick(host: &mut dyn ServerHost, id: u32, ogre: Ogre) -> bool {
    let Some(entity) = host.entity(id) else { return false; };
    if ogre == Ogre::Green { super::rat::before_tick(host, id); }
    let Some(mob) = host.mob(entity) else { return false; };
    let Some(living) = host.living(entity) else { return false; };
    if living.alive(host) != Some(true) { return false; }
    let Some(level) = entity.level(host) else { return false; };
    let Some(time) = level.game_time(host) else { return false; };
    let Some(pos) = entity.position(host) else { return false; };
    if ogre == Ogre::Fire {
        if entity.fire_ticks(host).is_some_and(|ticks| ticks > 0) { let _ = entity.clear_fire(host); }
        if (time + i64::from(id)) % 10 == 0 {
            let at = pos.map(|n| n.floor() as i32);
            let rain = level.is_raining_at(host, at) == Some(true);
            if rain || entity.is_in_water(host) == Some(true) {
                let _ = entity.hurt(host, "minecraft:drown", 1.0, None, None);
            }
        }
    }
    if mob.no_ai(host) != Some(false) { return false; }
    let key = Holder::Entity(id);
    let scheduled = SMASH_AT.get_existing(host, key).ok().flatten().unwrap_or_default();
    if scheduled > 0 {
        if time < scheduled { return true; }
        let _ = SMASH_AT.remove(host, key);
        if let Some([yaw, _]) = entity.rotation(host) { entity.set_rotation(host, yaw, 0.0); }
        SMASHES.with_borrow_mut(|pending| pending.push((entity, ogre)));
        return false;
    }
    let Some(target) = mob.target(host) else { return false; };
    if level.difficulty(host) == Some("peaceful") || target.alive(host) != Some(true)
        || target.entity().distance_to_sqr(host, pos).is_none_or(|distance| distance > 144.0)
    { return false; }
    let mixed = (time as u64).wrapping_add(u64::from(id).rotate_left(17))
        .wrapping_mul(0x9e3779b97f4a7c15);
    if (mixed ^ (mixed >> 31)) % 40 != 0 { return false; }
    if SMASH_AT.set(host, key, time + 10).is_err() { return false; }
    let _ = entity.set_velocity(host, [0.0; 3]);
    if let Some([yaw, _]) = entity.rotation(host) { entity.set_rotation(host, yaw, -42.0); }
    let _ = level.play_sound(host, "minecraft:entity.ravager.roar", pos, SoundSource::Hostile, 1.3, 0.75);
    true
}

pub fn flush(host: &mut dyn ServerHost) {
    for (entity, ogre) in SMASHES.with_borrow_mut(std::mem::take) {
        let Some(level) = entity.level(host) else { continue; };
        if host.living(entity).and_then(|living| living.alive(host)) != Some(true) { continue; }
        let Some([x, y, z]) = entity.position(host) else { continue; };
        let center = [x, y + 1.0, z];
        let griefing = matches!(level.game_rule(host, "minecraft:mob_griefing"), Ok(Some(GameRuleValue::Bool(true))));
        let fire = griefing && ogre == Ogre::Fire;
        struct Restore(Option<([f64; 3], f64)>);
        impl Drop for Restore {
            fn drop(&mut self) { BLAST.with(|value| value.set(self.0)); }
        }
        let _scope = Restore(BLAST.with(|value| value.replace(Some((center, y)))));
        let _ = level.explode(host, Some(entity), center, ogre.blast_power(), fire,
            ExplosionInteraction::Mob, ExplosionSettings::default());
    }
}

pub fn filter_smash(host: &mut dyn ServerHost, event: &mut ExplosionDetonateEvent<'_>) {
    let Some((center, floor)) = BLAST.with(std::cell::Cell::get) else { return; };
    if event.center != center { return; }
    if let Some(level) = host.level(event.dimension) {
        event.blocks.retain(|&pos| {
            f64::from(pos[1]) >= floor.floor()
                && level.block_state(host, pos).and_then(|state| host.block_states().destroy_speed(state))
                    .is_some_and(|hardness| (0.0..3.0).contains(&hardness))
        });
    }
    event.entities.retain(|&entity| {
        !entity.kind(host)
            .is_some_and(|key| kind(&key.id(host)).is_some())
    });
}

pub struct Renderer(pub Ogre);

impl EntityRenderer for Renderer {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let (skin, shade, light, clothing, eyes) = match self.0 {
            Ogre::Green => (0x788d48, 0x3d532a, 0x9aa663, 0x4b3a2e, 0xebbd4a),
            Ogre::Cave => (0x546370, 0x323a49, 0x84939f, 0x4c4541, 0xc0e2e7),
            Ogre::Fire => (0x812e23, 0x4b201b, 0xb64729, 0x352b2b, 0xffa23a),
        };
        let cube = super::color_box;
        let gait = (living.walk_animation_pos * 0.67).cos() * living.walk_animation_speed;
        let preparing = state.pitch < -35.0;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        cube(draw, [-0.46, 0.87, -0.34], [0.46, 2.30, 0.36], skin);
        cube(draw, [-0.48, 0.86, -0.35], [0.48, 1.28, 0.37], clothing);
        cube(draw, [-0.46, 1.18, 0.37], [0.46, 1.28, 0.40], 0x2b2527);
        cube(draw, [-0.12, 1.18, 0.40], [0.12, 1.32, 0.44], 0xa28756);
        cube(draw, [-0.37, 1.46, 0.35], [0.37, 2.03, 0.39], light);
        for side in [-1.0_f32, 1.0] {
            let leg = side * 0.25;
            draw.push();
            draw.rotate_about([1.0, 0.0, 0.0], gait * 39.0 * side, [leg, 0.98, 0.0]);
            cube(draw, [leg - 0.19, 0.08, -0.18], [leg + 0.19, 1.01, 0.27], shade);
            cube(draw, [leg - 0.23, 0.01, -0.21], [leg + 0.23, 0.24, 0.37], skin);
            draw.pop();
            let arm = side * 0.61;
            draw.push();
            let angle = if preparing { -124.0 } else { 8.0 - gait * 41.0 * side };
            draw.rotate_about([1.0, 0.0, 0.0], angle, [arm, 2.17, 0.0]);
            cube(draw, [arm - 0.21, 1.20, -0.22], [arm + 0.21, 2.34, 0.21], skin);
            cube(draw, [arm - 0.24, 0.93, -0.23], [arm + 0.24, 1.44, 0.26], shade);
            cube(draw, [arm - 0.17, 0.98, 0.26], [arm + 0.17, 1.32, 0.28], light);
            draw.pop();
        }
        let heads: &[f32] = if state.id % 2 == 0 { &[-0.29, 0.29] } else { &[0.0] };
        for &x in heads {
            draw.push();
            let neck = [x, 2.27, 0.04];
            draw.rotate_about([0.0, 1.0, 0.0], -(state.yaw - living.body_rot), neck);
            draw.rotate_about([1.0, 0.0, 0.0], state.pitch.clamp(-25.0, 30.0), neck);
            cube(draw, [x - 0.253, 2.28, -0.22], [x + 0.253, 2.99, 0.30], skin);
            cube(draw, [x - 0.237, 2.28, 0.13], [x + 0.237, 2.47, 0.40], shade);
            cube(draw, [x - 0.084, 2.54, 0.29], [x + 0.084, 2.69, 0.42], light);
            for side in [-1.0_f32, 1.0] {
                let eye = x + side * 0.126;
                cube(draw, [eye - 0.047, 2.717, 0.299], [eye + 0.047, 2.758, 0.316], eyes);
                cube(draw, [eye - 0.068, 2.756, 0.283], [eye + 0.068, 2.819, 0.344], shade);
                cube(draw, [eye - 0.025, 2.438, 0.368], [eye + 0.025, 2.553, 0.414], 0xe0ccb0);
            }
            draw.pop();
        }
        draw.pop();
        Ok(())
    }
}
