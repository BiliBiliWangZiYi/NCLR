use mod_api::{
    ActiveEffect, BlockEntityDrawContext, DimensionSettings, EntityInteractEvent, EntityRef,
    EntityRenderState, EntityRenderer, EntitySizeEvent, GoalSpec, Hand, Heightmap, Host, HostSide,
    HostTransaction, InteractionResult, ItemPart, LevelRef, MobSpawnPlacementCheckEvent,
    RandomSource, Registrar, ServerHost, SpawnCheck, SpawnLight, SpawnPlacementRule, SpawnPlacementType,
    SpawnReason, Tag, UseOnEvent,
};

pub const LAIR: &str = "mocreatures_horizon:wyvern_lair";
pub const INCUBATING: &str = "mocreatures_horizon:incubating_wyvern_egg";
pub const BASE_ARMOR: f64 = 14.0;
pub(super) const PREFIX: &str = "mocreatures_horizon:";

pub struct Wyvern {
    pub name: &'static str,
    pub number: u8,
    skin: u32,
    membrane: u32,
}

pub const FORMS: &[Wyvern] = &[
    Wyvern { name: "jungle_wyvern", number: 1, skin: 0x4b793b, membrane: 0x8bb345 },
    Wyvern { name: "swamp_wyvern", number: 2, skin: 0x6f7741, membrane: 0x999d62 },
    Wyvern { name: "sand_wyvern", number: 3, skin: 0xc4a068, membrane: 0xe1c48b },
    Wyvern { name: "sun_wyvern", number: 4, skin: 0xc35b38, membrane: 0xef9e49 },
    Wyvern { name: "mother_wyvern", number: 5, skin: 0x873958, membrane: 0xb1798e },
    Wyvern { name: "undead_wyvern", number: 6, skin: 0x657951, membrane: 0x8b9870 },
    Wyvern { name: "light_wyvern", number: 7, skin: 0xf1e0bc, membrane: 0xfff0b1 },
    Wyvern { name: "dark_wyvern", number: 8, skin: 0x433753, membrane: 0x7b516f },
    Wyvern { name: "arctic_wyvern", number: 9, skin: 0x92c5d1, membrane: 0xc1dfe4 },
    Wyvern { name: "cave_wyvern", number: 10, skin: 0x575252, membrane: 0x927c6e },
    Wyvern { name: "mountain_wyvern", number: 11, skin: 0x777385, membrane: 0xb0a2a8 },
    Wyvern { name: "sea_wyvern", number: 12, skin: 0x3c8094, membrane: 0x6cb7b0 },
];

impl Wyvern {
    pub(super) fn health(&self) -> f64 { if self.number == 5 { 100.0 } else { 80.0 } }
    fn attack(&self) -> f64 { if self.number == 5 { 12.0 } else { 10.0 } }

    pub(super) fn full_scale(&self) -> f32 {
        match self.number {
            5 => 1.8,
            6..=8 => 1.6,
            _ => 1.2,
        }
    }
}

pub fn kind(id: &str) -> Option<&'static Wyvern> {
    let path = id.strip_prefix(PREFIX)?;
    let path = path.strip_prefix("ghost_").unwrap_or(path);
    FORMS.iter().find(|form| form.name == path)
}

pub fn ghost_id(form: &Wyvern) -> String { format!("{PREFIX}ghost_{}", form.name) }

pub fn is_ghost(id: &str) -> bool {
    id.strip_prefix(PREFIX).is_some_and(|path| path.starts_with("ghost_")) && kind(id).is_some()
}

pub fn register(registrar: &mut dyn Registrar) {
    super::wyvern_lair::register(registrar);
    #[cfg(not(target_arch = "wasm32"))]
    registrar.register_dimension("wyvern_lair", DimensionSettings {
        min_y: 0,
        height: 256,
        logical_height: 256,
        generator: super::wyvern_lair::GENERATOR.into(),
        noise_settings: "minecraft:end".into(),
        biome: LAIR.into(),
        mod_biome_source: Some(super::wyvern_lair::BIOME_SOURCE.into()),
        sky_color: Some("#8eacbd".into()),
        fog_color: Some("#b2cbbd".into()),
        ..DimensionSettings::default()
    });
    for form in FORMS {
        let ghost = format!("ghost_{}", form.name);
        for id in [form.name, ghost.as_str()] {
            registrar.declare_entity_attributes(id, "minecraft:wolf", vec![
                ("minecraft:max_health".into(), form.health()),
                ("minecraft:armor".into(), BASE_ARMOR),
                ("minecraft:movement_speed".into(), 0.30),
                ("minecraft:attack_damage".into(), form.attack()),
                ("minecraft:safe_fall_distance".into(), 1024.0),
                ("minecraft:scale".into(), f64::from(form.full_scale())),
            ]).expect("wyvern attributes");
        }
        if !(6..=8).contains(&form.number) {
            registrar.declare_spawn_placement(form.name, SpawnPlacementRule {
                placement: SpawnPlacementType::OnGround,
                heightmap: Heightmap::MotionBlockingNoLeaves,
                spawnable_on: Some("minecraft:animals_spawnable_on".into()),
                light: SpawnLight::Bright,
                biome_tag: Some("mocreatures_horizon:wyvern_lair".into()),
            }).expect("wyvern placement");
        }
        let egg = registrar.item_key(&format!("{PREFIX}{}_egg", form.name));
        registrar.item_part(egg, Egg(form.name));
    }
}

struct Egg(&'static str);

#[mod_api::horizon_part]
impl ItemPart for Egg {
    fn use_on(&self, side: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        super::eggs::place(side, event, Some(format!("{PREFIX}{}", self.0)))
    }
}

pub fn placement(host: &dyn Host, event: &mut MobSpawnPlacementCheckEvent<'_>) {
    if event.reason != SpawnReason::Natural { return; }
    if let Some(form) = kind(event.kind)
        && (is_ghost(event.kind) || (6..=8).contains(&form.number)
            || event.level.dimension().id(host).as_deref() != Some(LAIR))
    {
        *event.result = SpawnCheck::Fail;
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32, form: &Wyvern) {
    let Some(entity) = host.entity(id) else { return; };
    super::sizes::restore_wolf_max_health(host, entity, form.health());
    let Some(mob) = host.mob(entity) else { return; };
    for goal in mob.goals(host).unwrap_or_default() { mob.remove_goal(host, goal.id); }
    for goal in mob.target_goals(host).unwrap_or_default() { mob.remove_target_goal(host, goal.id); }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 3, &GoalSpec::MeleeAttack { speed: 1.0, follow_unseen: false });
    mob.add_goal(host, 4, &GoalSpec::Stroll { speed: 0.8, interval: 80, water_avoiding: None, swim: false, flying: false });
    mob.add_goal(host, 7, &GoalSpec::LookAtPlayer {
        range: 8.0, probability: 0.02, only_horizontal: false, mobs: false, only: None,
    });
    mob.add_target_goal(host, 2, &GoalSpec::HurtByTarget { alert: false });
}

pub fn size(host: &dyn Host, event: &mut EntitySizeEvent<'_>, form: &Wyvern) {
    let juvenile = host.living(event.entity).and_then(|living| living.baby(host)) == Some(true);
    let scale = form.full_scale() * if juvenile { 0.5 } else { 1.0 };
    *event.size = [1.45 * scale, 1.55 * scale, 1.2 * scale];
}

pub fn tick(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(mob) = host.mob(entity) else { return; };
    let Some(living) = host.living(entity) else { return; };
    if living.alive(host) != Some(true) { return; }
    let Some(level) = entity.level(host) else { return; };
    let Some(now) = level.game_time(host) else { return; };
    if (now + i64::from(id)) % 4 != 0 { return; }
    if super::wyvern_life::tick(host, entity, now) || mob.no_ai(host) != Some(false)
        || entity.is_vehicle(host) == Some(true) {
        super::wyvern_roam::cancel(host, entity);
        return;
    }
    if entity.nbt(host).is_some_and(|tag| matches!(tag.get(&"Sitting".into()), Some(Tag::Byte(1)))) {
        let _ = mob.stop(host);
        let _ = mob.set_target(host, None);
        super::wyvern_roam::cancel(host, entity);
        let _ = entity.set_no_gravity(host, false);
        return;
    }
    let Some(at) = entity.position(host) else { return; };
    if living.owner(host).is_none() {
        if let Some(target) = mob.target(host).filter(|target| target.alive(host) == Some(true)) {
            super::wyvern_roam::cancel(host, entity);
            if let Some(there) = target.entity().position(host)
                && fly(host, entity, level, at, there)
            {
                return;
            }
        } else if super::wyvern_roam::tick(host, entity, level, at, now) {
            return;
        }
    } else {
        super::wyvern_roam::cancel(host, entity);
    }
    let _ = entity.set_no_gravity(host, false);
}

fn fly(host: &mut dyn ServerHost, entity: EntityRef, level: LevelRef, [x, y, z]: [f64; 3], [tx, ty, tz]: [f64; 3]) -> bool {
    let dx = tx - x;
    let dz = tz - z;
    let distance = dx.hypot(dz);
    if !(0.1..=26.0).contains(&distance) { return false; }
    if level.line_of_sight(host, [x, y + 1.1, z], [tx, ty + 1.2, tz]) != Some(true) {
        return false;
    }
    let has_ground = level.line_of_sight(host, [x, y + 0.06, z], [x, y - 12.0, z]) == Some(false);
    let rise = if has_ground { ((ty - y) * 0.21).clamp(-0.23, 0.27) } else { -0.20 };
    let speed = if distance > 1.9 { 0.26 / distance } else { 0.0 };
    let velocity = [dx * speed, rise, dz * speed];
    let next = [x + velocity[0] * 1.7, y + velocity[1] * 1.7, z + velocity[2] * 1.7];
    if ![0.1, 1.4].into_iter().all(|oy| {
        level.line_of_sight(host, [x, y + oy, z], [next[0], next[1] + oy, next[2]]) == Some(true)
    }) { return false; }
    let _ = entity.set_no_gravity(host, true);
    let _ = entity.set_velocity(host, velocity);
    true
}

pub fn sting(host: &mut dyn ServerHost, source: u32, target: u32) {
    let Some(wyvern) = host.entity(source) else { return; };
    if wyvern.kind(host).and_then(|key| kind(&key.id(host))).is_none() { return; }
    let Some(player) = host.entity(target) else { return; };
    if player.kind(host).is_none_or(|key| key.id(host) != "minecraft:player") { return; }
    let Some(level) = wyvern.level(host) else { return; };
    if !level.with_random(host, |random| random.next_int_bound(3) == Ok(0)).unwrap_or(false) { return; }
    let Some(living) = host.living(player) else { return; };
    let Some(poison) = host.effect_key("minecraft:poison") else { return; };
    let _ = living.add_effect(host, &ActiveEffect::new(poison, 200, 0, false, true, true));
}

pub fn interact(side: &mut HostSide<'_>, event: &EntityInteractEvent<'_>, form: &Wyvern) -> Option<InteractionResult> {
    if event.hand != Hand::Main { return None; }
    if let Some(result) = super::bear_chest::interact(side, event) { return Some(result); }
    let item = event.stack.map(|stack| match side {
        HostSide::Server(host) => stack.item().id(&**host),
        HostSide::Client(host) => stack.item().id(&**host),
    });
    if matches!(item.as_deref(), None | Some("minecraft:saddle")) {
        return super::ride::interact(side, event).or(Some(InteractionResult::Consume));
    }
    let whip = item.as_deref() == Some("mocreatures_horizon:whip");
    let food = matches!(item.as_deref(), Some("mocreatures_horizon:raw_rat" | "mocreatures_horizon:raw_turkey"));
    let life_item = item.as_deref().filter(|item| super::wyvern_life::handles(item));
    if !whip && !food && life_item.is_none() {
        return matches!(item.as_deref(), Some("minecraft:bone" | "minecraft:wolf_armor" | "minecraft:shears"))
            .then_some(InteractionResult::Consume);
    }
    let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
    let entity = host.entity(event.entity as u32)?;
    let living = host.living(entity)?;
    let player = host.players().acting_player()?;
    if living.owner(&**host) != Some(player.uuid()) { return Some(InteractionResult::Consume); }
    if let Some(life_item) = life_item {
        return super::wyvern_life::interact(*host, event, entity, player, form, life_item);
    }
    if whip {
        if entity.is_vehicle(&**host) == Some(true) { return Some(InteractionResult::Consume); }
        let sitting = entity.nbt(*host).is_some_and(|tag| matches!(tag.get(&"Sitting".into()), Some(Tag::Byte(1))));
        let _ = entity.merge_nbt(*host, [("Sitting".into(), Tag::Byte(i8::from(!sitting)))].into());
    } else {
        if living.health(&**host).is_some_and(|health| f64::from(health) >= form.health()) {
            return Some(InteractionResult::Consume);
        }
        host.transaction(|host, _| {
            super::eggs::spend_one(host, player, event.hand, event.stack.ok_or(())?)?;
            living.set_health(host, form.health() as f32).then_some(()).ok_or(())
        }).ok()?;
    }
    Some(InteractionResult::SuccessServer)
}

pub struct Renderer(pub &'static Wyvern, pub bool);

impl EntityRenderer for Renderer {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let form = self.0;
        if self.1 && living.is_baby { return Ok(()); }
        let sprite = self.1.then(|| super::pet_ghost::sprite(state, false));
        let cube = |draw: &mut dyn BlockEntityDrawContext, from, to, tint| {
            if let Some(sprite) = sprite { super::pet_ghost::cube(draw, sprite, from, to, tint) }
            else { super::color_box(draw, from, to, tint) }
        };
        let gait = (living.walk_animation_pos * 0.68).cos() * living.walk_animation_speed * 31.;
        let flap = if self.1 { (living.walk_animation_pos * 0.5).cos() * 5.73 } else { (state.age * 0.23).sin() * 36. };
        draw.push();
        draw.rotate_about([0., 1., 0.], -living.body_rot, [0.; 3]);
        draw.scale([form.full_scale() * living.age_scale; 3]);
        if living.death_time > 0. {
            draw.rotate_about([0., 0., 1.], (living.death_time / 20.).clamp(0., 1.) * 90., [0., 0.5, 0.]);
        }
        cube(draw, [-0.31, 0.62, -0.42], [0.31, 1.04, 0.50], form.skin);
        cube(draw, [-0.18, 0.57, -0.50], [0.18, 0.70, 0.44], form.membrane);
        for side in [-1.0_f32, 1.] {
            let x = side * 0.26;
            draw.push();
            draw.rotate_about([1., 0., 0.], side * gait, [x, 0.69, 0.28]);
            cube(draw, [x - 0.13, 0.15, 0.14], [x + 0.13, 0.77, 0.45], form.skin);
            cube(draw, [x - 0.12, 0.02, -0.02], [x + 0.12, 0.17, 0.29], 0xe2c9a0);
            draw.pop();

            draw.push();
            draw.rotate_about([0., 0., 1.], side * flap, [side * 0.23, 0.97, -0.26]);
            for (near, far, start, end) in [
                (0.26, 0.73, -0.37, 0.60), (0.73, 1.22, -0.34, 0.43), (1.22, 1.64, -0.22, 0.25),
            ] {
                let (left, right) = if side < 0. { (-far, -near) } else { (near, far) };
                cube(draw, [left, 0.98, start], [right, 1.05, end], form.membrane);
                cube(draw, [left, 1.02, start - 0.07], [right, 1.09, start + 0.02], form.skin);
            }
            draw.pop();
        }
        draw.push();
        draw.rotate_about([0., 1., 0.], -living.y_rot, [0., 0.98, -0.31]);
        draw.rotate_about([1., 0., 0.], living.x_rot * 0.70, [0., 0.98, -0.31]);
        cube(draw, [-0.16, 0.86, -0.60], [0.16, 1.29, -0.30], form.skin);
        cube(draw, [-0.23, 1.14, -0.80], [0.23, 1.42, -0.47], form.skin);
        cube(draw, [-0.17, 1.09, -0.99], [0.17, 1.29, -0.69], form.membrane);
        for x in [-0.17, 0.10] {
            cube(draw, [x, 1.37, -0.56], [x + 0.07, 1.55, -0.42], 0xe2c9a0);
        }
        cube(draw, [-0.235, 1.26, -0.74], [-0.219, 1.33, -0.66], 0xffbd55);
        cube(draw, [0.219, 1.26, -0.74], [0.235, 1.33, -0.66], 0xffbd55);
        draw.pop();
        draw.push();
        draw.rotate_about([0., 1., 0.], (state.age * 0.11).sin() * 13., [0., 0.78, 0.39]);
        cube(draw, [-0.15, 0.70, 0.42], [0.15, 0.90, 0.88], form.skin);
        cube(draw, [-0.10, 0.71, 0.86], [0.10, 0.86, 1.25], form.skin);
        cube(draw, [-0.065, 0.72, 1.23], [0.065, 0.83, 1.59], form.membrane);
        draw.pop();
        draw.pop();
        Ok(())
    }
}
