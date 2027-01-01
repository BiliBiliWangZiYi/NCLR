use mod_api::{
    AttachmentType, BlockEntityDrawContext, EntityInvulnerabilityCheckEvent, EntityRenderState,
    EntityRenderer, GoalSpec, Heightmap, Holder, Host, Identifier, ItemKey, LevelRandomHost,
    LivingIncomingDamageEvent, MobFilter, MobSpawnPlacementCheckEvent, Registrar, ServerHost,
    SpawnCheck, SpawnLight, SpawnPlacementRule, SpawnPlacementType, SpawnReason, Tag,
};

const HUMAN_SCALE: f64 = 2.0 / 1.95;
const BEAST_SCALE: f64 = 2.125 / 1.95;
const TRANSFORM_DELAY: i64 = 85;
static HUMAN: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<u32>>> =
    std::sync::LazyLock::new(Default::default);
static SILVER: std::sync::OnceLock<[ItemKey; 3]> = std::sync::OnceLock::new();
static SWORDS: std::sync::OnceLock<Vec<ItemKey>> = std::sync::OnceLock::new();

static CHANGE_AT: AttachmentType<i64> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "werewolf_change_at",
    default: || 0,
    codec: None,
    copy_on_death: false,
    sync: false,
};

pub struct Wolf {
    pub name: &'static str,
    habitat: &'static str,
    fur: u32,
}

impl Wolf {
    fn werewolf(&self) -> bool { self.habitat == "werewolf" }
    fn fire(&self) -> bool { self.name == "werewolf_fire" }
}

pub const WOLVES: &[Wolf] = &[
    Wolf { name: "wild_wolf_brown", habitat: "wild_wolf", fur: 0x81604a },
    Wolf { name: "wild_wolf_gray", habitat: "wild_wolf", fur: 0x7e7a79 },
    Wolf { name: "wild_wolf_black", habitat: "wild_wolf", fur: 0x3a383c },
    Wolf { name: "wild_wolf_snow", habitat: "wild_wolf_snow", fur: 0xbfc5ce },
    Wolf { name: "werewolf_brown", habitat: "werewolf", fur: 0x6b4432 },
    Wolf { name: "werewolf_gray", habitat: "werewolf", fur: 0x68646b },
    Wolf { name: "werewolf_black", habitat: "werewolf", fur: 0x37333c },
    Wolf { name: "werewolf_fire", habitat: "werewolf", fur: 0x9d4729 },
];

pub fn kind(kind: &str) -> Option<&'static Wolf> {
    let path = kind.strip_prefix("mocreatures_horizon:")?;
    WOLVES.iter().find(|wolf| wolf.name == path)
}

pub fn register(registrar: &mut dyn Registrar) {
    let _ = SILVER.set([
        "mocreatures_horizon:ancient_silver_sword",
        "mocreatures_horizon:ancient_silver_axe",
        super::silver::MATTOCK,
    ].map(|name| registrar.item_key(name)));
    let _ = SWORDS.set(["wooden", "stone", "copper", "iron", "golden", "diamond", "netherite"]
        .iter().map(|metal| registrar.item_key(&format!("minecraft:{metal}_sword"))).collect());
    for wolf in WOLVES {
        let were = wolf.werewolf();
        registrar.declare_entity_attributes(wolf.name, "minecraft:zombie", vec![
            ("minecraft:max_health".into(), if were { 40.0 } else { 15.0 }),
            ("minecraft:armor".into(), 0.0),
            ("minecraft:attack_damage".into(), if were { 7.5 } else { 3.5 }),
            ("minecraft:movement_speed".into(), if were { 0.50 } else { 0.30 }),
            ("minecraft:follow_range".into(), 24.0),
            ("minecraft:scale".into(), if were { BEAST_SCALE } else { 1.10 / 1.95 }),
            ("minecraft:spawn_reinforcements".into(), 0.0),
        ]).expect("wolf attributes");
        registrar.declare_spawn_placement(wolf.name, SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround,
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: None,
            light: SpawnLight::Dark,
            biome_tag: Some(format!("mocreatures_horizon:{}_habitat", wolf.habitat)),
        }).expect("wolf placement");
    }
}

pub fn placement(host: &dyn Host, event: &mut MobSpawnPlacementCheckEvent<'_>) {
    if kind(event.kind).is_none() || event.reason != SpawnReason::Natural { return; }
    let at = [event.pos.x, event.pos.y, event.pos.z];
    if event.level.can_see_sky(host, at) != Some(true) {
        *event.result = SpawnCheck::Fail;
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32, wolf: &Wolf, loaded: bool) {
    let Some(entity) = host.entity(id) else { return; };
    protect_from_template_sun(host, entity);
    let Some(mob) = host.mob(entity) else { return; };
    for goal in mob.goals(host).unwrap_or_default() { mob.remove_goal(host, goal.id); }
    for goal in mob.target_goals(host).unwrap_or_default() { mob.remove_target_goal(host, goal.id); }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 2, &GoalSpec::MeleeAttack { speed: 1.0, follow_unseen: true });
    mob.add_goal(host, 5, &GoalSpec::Stroll { speed: 0.8, interval: 40, water_avoiding: None, swim: false, flying: false });
    mob.add_goal(host, 6, &GoalSpec::LookAtPlayer { range: 8.0, probability: 0.02, only_horizontal: false, mobs: false, only: None });
    if !wolf.werewolf() {
        mob.add_target_goal(host, 1, &GoalSpec::HurtByTarget { alert: false });
        mob.add_target_goal(host, 2, &GoalSpec::NearestTarget { prey: MobFilter::Player, must_see: true, must_reach: false, interval: 10 });
        mob.add_target_goal(host, 3, &GoalSpec::NearestTarget {
            prey: MobFilter::Species(["minecraft:sheep", "minecraft:pig", "minecraft:chicken", "minecraft:rabbit",
                "mocreatures_horizon:duck", "mocreatures_horizon:turkey"].into_iter().map(str::to_owned).collect()),
            must_see: true, must_reach: false, interval: 20,
        });
    } else {
        if !loaded && let Some(level) = entity.level(host) && let Some(time) = level.day_time(host) {
            apply_form(host, entity, daylight(time));
        }
        let human = host.living(entity).is_some_and(|value| value.attribute_base(host, "minecraft:max_health") == Some(15.0));
        remember_form(id, human);
        set_form_loot(host, entity, wolf, human);
        set_ambush_goals(host, mob, human);
    }
}

pub(crate) fn protect_from_template_sun(host: &mut dyn ServerHost, entity: mod_api::EntityRef) {
    // The zombie AI treats a harmless head item as shade. The custom renderer
    // draws its own head and the equipment never appears in the animal's loot.
    let Some(nbt) = entity.nbt(host) else { return; };
    let mut equipment = match nbt.get(&"equipment".into()) {
        Some(Tag::Compound(value)) => value.clone(),
        _ => mod_api::Compound::default(),
    };
    if equipment.contains_key(&"head".into()) { return; }
    let stack = [("id".into(), Tag::String("minecraft:carved_pumpkin".into())),
        ("count".into(), Tag::Int(1))].into();
    equipment.insert("head".into(), Tag::Compound(stack));
    let mut chances = match nbt.get(&"drop_chances".into()) {
        Some(Tag::Compound(value)) => value.clone(),
        _ => mod_api::Compound::default(),
    };
    chances.insert("head".into(), Tag::Float(0.0_f32.to_bits()));
    let _ = entity.merge_nbt(host, [
        ("equipment".into(), Tag::Compound(equipment)),
        ("drop_chances".into(), Tag::Compound(chances)),
    ].into());
}

fn remember_form(id: u32, human: bool) {
    if let Ok(mut forms) = HUMAN.lock() {
        if human { forms.insert(id); } else { forms.remove(&id); }
    }
}

pub fn leave(id: u32) { remember_form(id, false); }

fn daylight(time: i64) -> bool { !matches!(time.rem_euclid(24000), 13000..=22999) }

fn set_ambush_goals(host: &mut dyn ServerHost, mob: mod_api::MobRef, human: bool) {
    for goal in mob.target_goals(host).unwrap_or_default() { mob.remove_target_goal(host, goal.id); }
    if human {
        let _ = mob.set_target(host, None);
        let _ = mob.stop(host);
    } else {
        mob.add_target_goal(host, 1, &GoalSpec::HurtByTarget { alert: false });
        mob.add_target_goal(host, 2, &GoalSpec::NearestTarget { prey: MobFilter::Player, must_see: true, must_reach: false, interval: 10 });
    }
}

fn apply_form(host: &mut dyn ServerHost, entity: mod_api::EntityRef, human: bool) {
    let (scale, health, speed, damage) = if human { (HUMAN_SCALE, 15.0, 0.25, 0.0) } else { (BEAST_SCALE, 40.0, 0.50, 7.5) };
    let Some(living) = host.living(entity) else { return; };
    for (key, value) in [("minecraft:scale", scale), ("minecraft:max_health", health),
        ("minecraft:movement_speed", speed), ("minecraft:attack_damage", damage)]
    {
        let _ = living.set_attribute_base(host, key, value);
    }
    let _ = living.set_health(host, health as f32);
    remember_form(entity.id(), human);
}

const HUMAN_LOOT: &str = "mocreatures_horizon:entities/werehuman";

fn set_form_loot(host: &mut dyn ServerHost, entity: mod_api::EntityRef, wolf: &Wolf, human: bool) {
    let beast = format!("mocreatures_horizon:entities/{}", wolf.name);
    let Some(nbt) = entity.nbt(host) else { return; };
    let next = match (nbt.get(&"DeathLootTable".into()), human) {
        (None, true) => HUMAN_LOOT,
        (Some(Tag::String(table)), true) if table.to_string_lossy() == beast => HUMAN_LOOT,
        (Some(Tag::String(table)), false) if table.to_string_lossy() == HUMAN_LOOT => &beast,
        // Preserve loot tables assigned explicitly by commands or other mods.
        _ => return,
    };
    let _ = entity.merge_nbt(host, [("DeathLootTable".into(), Tag::String(next.into()))].into());
}

pub fn tick(host: &mut dyn ServerHost, id: u32, wolf: &Wolf) {
    if !wolf.werewolf() { return; }
    let Some(entity) = host.entity(id) else { return; };
    let Some(living) = host.living(entity).filter(|value| value.alive(host) == Some(true)) else { return; };
    if wolf.fire() && entity.fire_ticks(host).is_some_and(|ticks| ticks > 0) {
        let _ = entity.clear_fire(host);
    }
    let Some(level) = entity.level(host) else { return; };
    let (Some(time), Some(day)) = (level.game_time(host), level.day_time(host)) else { return; };
    if (time + i64::from(id)).rem_euclid(10) != 0 { return; }
    let human = living.attribute_base(host, "minecraft:max_health") == Some(15.0);
    let wants_human = daylight(day);
    let key = Holder::Entity(id);
    let deadline = CHANGE_AT.get_existing(host, key).ok().flatten();
    if wants_human == human {
        if deadline.is_some() { let _ = CHANGE_AT.remove(host, key); }
        return;
    }
    if deadline.is_none() {
        let _ = CHANGE_AT.set(host, key, time + TRANSFORM_DELAY + i64::from(id % 30));
        let _ = entity.play_sound(host, "minecraft:entity.wolf.growl", 0.8, 0.6);
        return;
    }
    if deadline.is_some_and(|deadline| time >= deadline) {
        apply_form(host, entity, wants_human);
        set_form_loot(host, entity, wolf, wants_human);
        if let Some(mob) = host.mob(entity) { set_ambush_goals(host, mob, wants_human); }
        let _ = CHANGE_AT.remove(host, key);
        let _ = entity.play_sound(host, "minecraft:entity.wolf.howl", 0.8, 0.7);
    }
}

pub fn invulnerability(event: &mut EntityInvulnerabilityCheckEvent<'_>) {
    if kind(event.kind).is_some_and(Wolf::fire)
        && matches!(event.source.damage_type.trim_start_matches("minecraft:"), "in_fire" | "on_fire" | "lava" | "hot_floor" | "campfire")
    {
        event.invulnerable = true;
    }
}

pub fn incoming(level: &dyn LevelRandomHost, event: &mut LivingIncomingDamageEvent<'_>) {
    let damage_type = event.source.damage_type.trim_start_matches("minecraft:");
    if !kind(event.kind).is_some_and(Wolf::werewolf)
        || !matches!(damage_type, "player_attack" | "spear")
        || HUMAN.lock().is_ok_and(|forms| forms.contains(&(event.entity as u32)))
    { return; }
    let Some(weapon) = event.weapon.as_ref().map(|stack| stack.item()) else { return; };
    let damage = event.container.new_damage();
    let tagged = |name| Identifier::parse(name).ok()
        .and_then(|id| level.tags().key(&id))
        .and_then(|tag| level.tags().is_in_tag(weapon, tag)) == Some(true);
    let silver_tool = tagged("mocreatures_horizon:werewolf_silver_tools");
    // Spears use a separate damage type. Keep its usual behavior for non-silver weapons.
    if damage_type == "spear" && !silver_tool {
        return;
    }
    let amount = if SILVER.get().is_some_and(|items| items.contains(&weapon)) {
        10.0
    } else if tagged("mocreatures_horizon:werewolf_silver_swords") {
        damage * 3.0
    } else if silver_tool {
        6.0
    } else if tagged("minecraft:swords") || SWORDS.get().is_some_and(|swords| swords.contains(&weapon)) {
        damage * 0.5
    } else {
        (damage * 0.5).min(4.0)
    };
    event.container.set_new_damage(amount);
}

pub fn burn(host: &mut dyn ServerHost, source: u32, target: u32) {
    let Some(source) = host.entity(source) else { return; };
    if !source.kind(host).is_some_and(|key| kind(&key.id(host)).is_some_and(Wolf::fire))
        || host.living(source).and_then(|living| living.attribute_base(host, "minecraft:max_health")) == Some(15.0)
    { return; }
    let Some(target) = host.entity(target) else { return; };
    if target.level(host) != source.level(host) { return; }
    if target.fire_immune(host) != Some(true) && target.fire_ticks(host).is_some_and(|ticks| ticks < 200) {
        let _ = target.set_remaining_fire_ticks(host, 200);
    }
}

pub struct Renderer(pub &'static Wolf);

impl EntityRenderer for Renderer {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let wolf = self.0;
        let cube = super::color_box;
        let fur = wolf.fur;
        let human = wolf.werewolf() && living.scale < ((HUMAN_SCALE + BEAST_SCALE) * 0.5) as f32;
        let swing = (living.walk_animation_pos * 0.6662).cos() * 38.0 * living.walk_animation_speed;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([living.scale * living.age_scale; 3]);
        if living.death_time > 0.0 {
            draw.rotate_about([0.0, 0.0, 1.0], (living.death_time / 20.0).clamp(0.0, 1.0) * 90.0, [0.0, 0.2, 0.0]);
        }
        if !wolf.werewolf() {
            cube(draw, [-0.34, 0.76, -0.83], [0.34, 1.49, 0.63], fur);
            cube(draw, [-0.10, 0.97, -1.10], [0.10, 1.14, -0.81], fur);
            for side in [-1.0, 1.0] {
                for row in [-1.0, 1.0] {
                    let x = side * 0.22;
                    let z = row * 0.49;
                    draw.push();
                    draw.rotate_about([1.0, 0.0, 0.0], side * row * swing, [x, 0.89, z]);
                    cube(draw, [x - 0.12, 0.0, z - 0.13], [x + 0.12, 0.88, z + 0.13], fur);
                    draw.pop();
                }
            }
        } else {
            let width = if human { 0.27 } else { 0.36 };
            cube(draw, [-width, 0.78, -0.20], [width, 1.52, 0.24], if human { 0x524839 } else { fur });
            for side in [-1.0, 1.0] {
                for arm in [false, true] {
                    let x = if arm { side * (width + 0.09) } else { side * 0.15 };
                    let y = if arm { 1.42 } else { 0.83 };
                    draw.push();
                    draw.rotate_about([1.0, 0.0, 0.0], side * swing * if arm { -0.8 } else { 1.0 }, [x, y, 0.0]);
                    let bottom = if arm { 0.65 } else { 0.0 };
                    cube(draw, [x - 0.125, bottom, -0.15], [x + 0.125, y + 0.03, 0.18], if human { 0x554b43 } else { fur });
                    draw.pop();
                }
            }
        }
        let z = if wolf.werewolf() { 0.17 } else { 0.60 };
        draw.rotate_about([0.0, 1.0, 0.0], -living.y_rot, [0.0, 1.43, z]);
        draw.rotate_about([1.0, 0.0, 0.0], living.x_rot, [0.0, 1.43, z]);
        cube(draw, [-0.23, 1.38, z - 0.21], [0.23, 1.83, z + 0.25], if human { 0xb8896a } else { fur });
        if !human {
            cube(draw, [-0.153, 1.38, z + 0.22], [0.153, 1.58, z + 0.54], fur);
            cube(draw, [-0.115, 1.49, z + 0.53], [0.115, 1.59, z + 0.58], 0x342828);
        }
        for side in [-1.0, 1.0] {
            let x = side * 0.13;
            if !human { cube(draw, [x - 0.07, 1.78, z - 0.08], [x + 0.07, 1.95, z + 0.06], fur); }
            cube(draw, [x - 0.035, 1.63, z + 0.245], [x + 0.035, 1.68, z + 0.264], if human { 0x626e5b } else { 0xe6a94d });
        }
        draw.pop();
        Ok(())
    }
}
