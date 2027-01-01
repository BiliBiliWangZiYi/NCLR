use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, BlockEntityDrawContext, EntityRef,
    EntityRenderState, EntityRenderer, EquipmentSlot, GameMode, GoalSpec, Heightmap, Holder,
    Host, Identifier, ItemStack, LevelRef, LivingRef, Registrar, ServerHost, SpawnLight,
    SpawnPlacementRule, SpawnPlacementType, Tag,
};

#[derive(Clone, Copy)]
pub struct Filch {
    pub id: &'static str,
    pub habitat: &'static str,
    skin: u32,
    stripes: u32,
    underside: u32,
}

pub const TYPES: &[Filch] = &[
    Filch { id: "filch_lizard_savanna", habitat: "savanna", skin: 0x92955d, stripes: 0x595d40, underside: 0xc4bc85 },
    Filch { id: "filch_lizard_desert", habitat: "desert", skin: 0xc49f60, stripes: 0x8a6138, underside: 0xe5c991 },
    Filch { id: "filch_lizard_badlands", habitat: "badlands", skin: 0xab6848, stripes: 0x6d4539, underside: 0xd3a481 },
    Filch { id: "filch_lizard_wyvern", habitat: "wyvern", skin: 0x5f896c, stripes: 0x3d544a, underside: 0xa7b483 },
];

const VALUABLES: &[(&str, u32)] = &[
    ("minecraft:gold_ingot", 3), ("minecraft:iron_ingot", 6),
    ("minecraft:lapis_lazuli", 4), ("minecraft:diamond", 1),
    ("minecraft:emerald", 1), ("minecraft:ender_pearl", 2),
    ("minecraft:flint", 8),
];
const EMPTY_SCALE: f64 = 0.30 / 0.70;
const CARGO_SCALE: f64 = 0.75 / 0.70;

static HAS_ROLLED_CARGO: AttachmentType<bool> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "filch_lizard_initial_cargo",
    default: || false,
    codec: Some(AttachmentCodec {
        encode: |done| Ok([("done".into(), Tag::Byte(i8::from(*done)))].into()),
        decode: |tag| match tag.get(&"done".into()) {
            Some(Tag::Byte(value)) => Ok(*value != 0),
            _ => Err(AttachmentError::Decode),
        },
    }),
    copy_on_death: false,
    sync: false,
};

static STARTLED_UNTIL: AttachmentType<i64> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "filch_lizard_startled",
    default: || 0,
    codec: None,
    copy_on_death: false,
    sync: false,
};

pub fn find(kind: &str) -> Option<Filch> {
    let path = kind.strip_prefix("mocreatures_horizon:")?;
    TYPES.iter().find(|profile| profile.id == path).copied()
}

pub fn register(registrar: &mut dyn Registrar) {
    for profile in TYPES {
        registrar.declare_entity_attributes(profile.id, "minecraft:cat", vec![
            ("minecraft:max_health".into(), 8.0),
            ("minecraft:armor".into(), 2.0),
            ("minecraft:movement_speed".into(), 0.25),
            ("minecraft:scale".into(), EMPTY_SCALE),
        ]).expect("filch lizard attributes");
        registrar.declare_spawn_placement(profile.id, SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround,
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: Some("mocreatures_horizon:filch_lizard_spawnable_on".into()),
            light: SpawnLight::Bright,
            biome_tag: Some(format!("mocreatures_horizon:filch_lizard_{}", profile.habitat)),
        }).expect("filch lizard habitat");
    }
}

pub fn join(host: &mut dyn ServerHost, entity: u32, loaded_from_disk: bool) {
    let Some(lizard) = host.entity(entity) else { return; };
    let Some(mob) = host.mob(lizard) else { return; };
    if let Some(goals) = mob.goals(host) {
        for goal in goals { mob.remove_goal(host, goal.id); }
    }
    if let Some(goals) = mob.target_goals(host) {
        for goal in goals { mob.remove_target_goal(host, goal.id); }
    }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 1, &GoalSpec::Panic { speed: 1.25, water_range: None });
    mob.add_goal(host, 5, &GoalSpec::Stroll {
        speed: 1.0, interval: 80, water_avoiding: None, swim: false, flying: false,
    });
    mob.add_goal(host, 6, &GoalSpec::LookAtPlayer {
        range: 6.0, probability: 0.02, only_horizontal: false, mobs: false, only: None,
    });
    let Some(living) = host.living(lizard) else { return; };
    let key = Holder::Entity(entity);
    if HAS_ROLLED_CARGO.get_existing(host, key).ok().flatten().is_none()
        && HAS_ROLLED_CARGO.set(host, key, true).is_ok()
        && !loaded_from_disk && living.equipment(host, EquipmentSlot::MainHand).is_none() {
        let time = lizard.level(host).and_then(|level| level.game_time(host)).unwrap_or_default();
        let roll = random(time, entity);
        if roll % 4 == 0 {
            let mut draw = ((roll >> 17) % 25) as u32;
            if let Some(id) = VALUABLES.iter().find_map(|(id, weight)| {
                if draw < *weight { Some(*id) } else { draw -= *weight; None }
            }).and_then(|id| Identifier::parse(id).ok())
                && let Some(stack) = host.item_key(&id).and_then(|key| ItemStack::new(key, 1)) {
                let _ = living.set_equipment(host, EquipmentSlot::MainHand, Some(stack));
            }
        }
    }
    let scale = if living.equipment(host, EquipmentSlot::MainHand).is_some() { CARGO_SCALE } else { EMPTY_SCALE };
    let _ = living.set_attribute_base(host, "minecraft:scale", scale);
}

fn random(time: i64, entity: u32) -> u64 {
    let mut value = (time as u64).wrapping_add(u64::from(entity).wrapping_mul(0x9e3779b97f4a7c15));
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
    value ^ (value >> 31)
}

fn valuable(host: &dyn Host, stack: &ItemStack) -> bool {
    let id = stack.item().id(host);
    VALUABLES.iter().any(|(target, _)| *target == id)
}

fn put(host: &mut dyn ServerHost, living: LivingRef, stack: Option<ItemStack>) -> bool {
    let scale = if stack.is_some() { CARGO_SCALE } else { EMPTY_SCALE };
    if !matches!(living.set_equipment(host, EquipmentSlot::MainHand, stack), Ok(true)) { return false; }
    let _ = living.set_attribute_base(host, "minecraft:scale", scale);
    true
}

pub fn drop_cargo(host: &mut dyn ServerHost, id: u32) {
    let Some(lizard) = host.entity(id) else { return; };
    let Some(level) = lizard.level(host) else { return; };
    let Some(time) = level.game_time(host) else { return; };
    let Some([x, y, z]) = lizard.position(host) else { return; };
    let Some(living) = host.living(lizard) else { return; };
    let _ = STARTLED_UNTIL.set(host, Holder::Entity(id), time.saturating_add(100));
    let Some(stack) = living.equipment(host, EquipmentSlot::MainHand) else { return; };
    if put(host, living, None)
        && !level.spawn_item(host, x, y + 0.45, z, stack.clone(), 10).is_ok_and(|drop| drop.is_some()) {
        let _ = put(host, living, Some(stack));
    }
}

fn flee(host: &mut dyn ServerHost, level: LevelRef, lizard: EntityRef, pos: [f64; 3]) {
    let Some((distance, threat)) = level.online_players(host).unwrap_or_default().into_iter().filter_map(|player| {
        if !matches!(player.game_mode(host), Some(GameMode::Survival | GameMode::Adventure)) { return None; }
        let entity = player.entity();
        let distance = entity.distance_to_sqr(host, pos)?;
        (distance < 16.0 * 16.0).then_some((distance, entity.position(host)?))
    }).min_by(|a, b| a.0.total_cmp(&b.0)) else { return; };
    let Some(mob) = host.mob(lizard) else { return; };
    let dx = pos[0] - threat[0];
    let dz = pos[2] - threat[2];
    let norm = dx.hypot(dz);
    if norm < 0.05 { return; }
    for distance_out in [7.0, 4.0] {
        let target = [pos[0] + dx * distance_out / norm, pos[1], pos[2] + dz * distance_out / norm];
        if mob.move_to(host, target, if distance < 36.0 { 1.33 } else { 1.0 }) { break; }
    }
}

pub fn tick(host: &mut dyn ServerHost, id: u32) {
    let Some(lizard) = host.entity(id) else { return; };
    let Some(mob) = host.mob(lizard) else { return; };
    let Some(living) = host.living(lizard) else { return; };
    let Some(level) = lizard.level(host) else { return; };
    let Some(time) = level.game_time(host) else { return; };
    if (time + i64::from(id)) % 10 != 0 || mob.no_ai(host) != Some(false) || living.alive(host) != Some(true) { return; }
    let Some(pos) = lizard.position(host) else { return; };
    if living.equipment(host, EquipmentSlot::MainHand).is_some() {
        if (time + i64::from(id)) % 20 == 0 { flee(host, level, lizard, pos); }
        return;
    }
    if STARTLED_UNTIL.get_existing(host, Holder::Entity(id)).ok().flatten().is_some_and(|until| until > time) { return; }

    let found = level.entities_in(host, [pos[0] - 6.0, pos[1] - 4.0, pos[2] - 6.0], [pos[0] + 6.0, pos[1] + 4.0, pos[2] + 6.0])
        .unwrap_or_default().into_iter().filter_map(|entity| {
            let stack = host.item_entity(entity)?.stack(host)?;
            let at = entity.position(host)?;
            let distance = entity.distance_to_sqr(host, pos)?;
            (valuable(host, &stack) && level.line_of_sight(host, pos, at) == Some(true))
                .then_some((distance, entity, at, stack))
        }).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id().cmp(&b.1.id())));
    if let Some((distance, item, at, stack)) = found {
        if distance >= 1.0 {
            let _ = mob.move_to(host, at, 1.2);
        } else if put(host, living, Some(stack)) && !item.discard(host) {
            let _ = put(host, living, None);
        }
        return;
    }

    let closest = level.online_players(host).unwrap_or_default().into_iter().filter_map(|player| {
        if !matches!(player.game_mode(host), Some(GameMode::Survival | GameMode::Adventure)) { return None; }
        let entity = player.entity();
        let at = entity.position(host)?;
        let distance = entity.distance_to_sqr(host, pos)?;
        (distance < 100.0 && level.line_of_sight(host, pos, at) == Some(true)).then_some((distance, player, at))
    }).min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((distance, player, at)) = closest else { return; };
    let Some((slot, stack)) = player.inventory_slots(host).unwrap_or_default().into_iter()
        .filter(|(slot, stack)| (*slot < 36 || *slot == 40) && valuable(host, stack))
        .min_by_key(|(slot, _)| *slot) else { return; };
    if distance >= 3.25 {
        let _ = mob.move_to(host, at, 0.8);
        return;
    }
    let mut loot = stack.clone();
    if loot.set_count(1).is_err() { return; }
    let rest = if stack.count() == 1 { None } else {
        let mut rest = stack.clone();
        if rest.set_count(stack.count() - 1).is_err() { return; }
        Some(rest)
    };
    // The vanilla equipment slot is a direct write. Clear it on an inventory refusal so
    // the same item cannot remain in both inventories.
    if put(host, living, Some(loot)) && player.set_inventory_slot(host, slot, rest).is_err() {
        let _ = put(host, living, None);
    }
}

impl EntityRenderer for Filch {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let cube = super::color_box;
        let loaded = living.scale > 0.80 && (living.scale - 1.0).abs() > 0.01;
        let flex = (living.walk_animation_pos * 0.62).sin() * living.walk_animation_speed;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([living.age_scale; 3]);
        if loaded {
            draw.rotate_about([1.0, 0.0, 0.0], -51.0, [0.0, 0.02, -0.20]);
        }
        cube(draw, [-0.135, 0.071, -0.24], [0.135, 0.217, 0.19], self.skin);
        cube(draw, [-0.113, 0.050, -0.22], [0.113, 0.086, 0.21], self.underside);
        for n in 0..4 {
            let z = -0.213 + n as f32 * 0.10;
            cube(draw, [-0.136, 0.216, z], [0.136, 0.226, z + 0.034], self.stripes);
        }
        cube(draw, [-0.105, 0.121, 0.158], [0.105, 0.279, 0.314], self.skin);
        cube(draw, [-0.082, 0.106, 0.276], [0.082, 0.199, 0.383], self.underside);
        for side in [-1.0_f32, 1.0] {
            draw.push();
            draw.scale([side, 1.0, 1.0]);
            cube(draw, [0.102, 0.205, 0.243], [0.115, 0.249, 0.293], 0x302c19);
            for z in [-0.151_f32, 0.133] {
                draw.push();
                draw.rotate_about([0.0, 1.0, 0.0], side * z.signum() * flex * 32.0, [0.10, 0.11, z]);
                cube(draw, [0.095, 0.052, z - 0.049], [0.253, 0.119, z + 0.038], self.skin);
                cube(draw, [0.215, 0.009, z - 0.041], [0.285, 0.067, z + 0.078], self.underside);
                draw.pop();
            }
            draw.pop();
        }
        draw.rotate_about([0.0, 1.0, 0.0], flex * 20.0 + (state.age * 0.11).sin() * 7.0, [0.0, 0.098, -0.206]);
        for (z, width) in [(-0.33, 0.072), (-0.46, 0.054), (-0.58, 0.036), (-0.70, 0.018)] {
            cube(draw, [-width, 0.057, z - 0.015], [width, 0.09 + width, z + 0.148], self.skin);
        }
        draw.pop();
        Ok(())
    }
}


pub fn render_cargo(host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderLivingPostEvent<'_>) {
    let Some(stack) = host.entity(event.entity.id).and_then(|entity| host.living(entity))
        .and_then(|living| living.equipment(host, EquipmentSlot::MainHand)) else { return; };
    event.draw.push();
    event.draw.translate([0.0, 0.61, 0.22]);
    event.draw.rotate_about([0.0, 0.0, 1.0], 28.0, [0.0; 3]);
    event.draw.scale([0.36; 3]);
    let _ = event.draw.item(&stack, mod_api::ItemDisplayContext::Fixed, None, event.entity.id as i32);
    event.draw.pop();
}