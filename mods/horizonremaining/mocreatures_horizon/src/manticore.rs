use mod_api::{
    ActiveEffect, AttachmentType, BlockEntityDrawContext, EntityInteractEvent,
    EntityInvulnerabilityCheckEvent, EntityRenderState, EntityRenderer, GoalSpec, Hand,
    Heightmap, Holder, Host, HostSide, HostTransaction, InteractionResult, ItemPart, MobFilter,
    Registrar, ServerHost, SpawnLight, SpawnPlacementRule, SpawnPlacementType, Tag, UseOnEvent,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Element { Plain, Dark, Fire, Frost, Toxic }

pub struct Type {
    pub wild: &'static str,
    pub pet: &'static str,
    health: f64,
    attack: f64,
    element: Element,
    fur: u32,
    wing: u32,
}

pub const TYPES: &[Type] = &[
    Type { wild: "plain_manticore", pet: "pet_plain_manticore", health: 40.0, attack: 7.0,
        element: Element::Plain, fur: 0xb69455, wing: 0x895b6d },
    Type { wild: "dark_manticore", pet: "pet_dark_manticore", health: 35.0, attack: 6.5,
        element: Element::Dark, fur: 0x42394f, wing: 0x68527e },
    Type { wild: "fire_manticore", pet: "pet_fire_manticore", health: 50.0, attack: 7.5,
        element: Element::Fire, fur: 0x9b3c22, wing: 0xd49141 },
    Type { wild: "frost_manticore", pet: "pet_frost_manticore", health: 50.0, attack: 6.5,
        element: Element::Frost, fur: 0xa9c6d4, wing: 0x627897 },
    Type { wild: "toxic_manticore", pet: "pet_toxic_manticore", health: 45.0, attack: 6.5,
        element: Element::Toxic, fur: 0x637f50, wing: 0x9e8d51 },
];

pub const INCUBATING: &str = "mocreatures_horizon:incubating_manticore_egg";

static LAST_HIT: AttachmentType<i64> = AttachmentType {
    namespace: "mocreatures_horizon", name: "manticore_last_hit", default: || -20,
    codec: None, copy_on_death: false, sync: false,
};

pub fn kind(id: &str) -> Option<(&'static Type, bool)> {
    let name = id.strip_prefix("mocreatures_horizon:")?;
    TYPES.iter().find_map(|row| (row.wild == name || row.pet == name).then_some((row, row.pet == name)))
}

pub fn is_pet(id: &str) -> bool { kind(id).is_some_and(|(_, pet)| pet) }

pub fn register(registrar: &mut dyn Registrar) {
    for row in TYPES {
        for (path, pet) in [(row.wild, false), (row.pet, true)] {
            let template = if pet { "minecraft:wolf" } else { "minecraft:zombie" };
            let mut attrs = vec![("minecraft:max_health".into(), if pet { 40.0 } else { row.health }),
                ("minecraft:attack_damage".into(), if pet { 7.0 } else { row.attack }),
                ("minecraft:safe_fall_distance".into(), 1024.0), ("minecraft:movement_speed".into(), 0.40),
                ("minecraft:follow_range".into(), 24.0), ("minecraft:scale".into(), 1.45 / if pet { 0.85 } else { 1.95 })];
            if !pet { attrs.push(("minecraft:spawn_reinforcements".into(), 0.0)); }
            registrar.declare_entity_attributes(path, template, attrs).expect("manticore attributes");
        }
        registrar.declare_spawn_placement(row.wild, SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround, heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: None, light: SpawnLight::Dark,
            biome_tag: Some(format!("mocreatures_horizon:{}_habitat", row.wild)),
        }).expect("manticore placement");
        let egg = registrar.item_key(&format!("mocreatures_horizon:{}_egg", row.wild));
        registrar.item_part(egg, Egg(row.pet));
    }
}

struct Egg(&'static str);

#[mod_api::horizon_part]
impl ItemPart for Egg {
    fn use_on(&self, side: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        super::eggs::place(side, event, Some(format!("mocreatures_horizon:{}", self.0)))
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32, pet: bool) {
    let Some(entity) = host.entity(id) else { return; };
    if pet { super::sizes::restore_wolf_max_health(host, entity, 40.0); }
    else { super::night_wolf::protect_from_template_sun(host, entity); }
    let Some(mob) = host.mob(entity) else { return; };
    for goal in mob.goals(host).unwrap_or_default() { mob.remove_goal(host, goal.id); }
    for goal in mob.target_goals(host).unwrap_or_default() { mob.remove_target_goal(host, goal.id); }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 5, &GoalSpec::Stroll { speed: 0.8, interval: 45, water_avoiding: None, swim: false, flying: false });
    mob.add_goal(host, 6, &GoalSpec::LookAtPlayer { range: 8.0, probability: 0.02, only_horizontal: false, mobs: false, only: None });
    if pet { return; }
    mob.add_target_goal(host, 1, &GoalSpec::HurtByTarget { alert: false });
    mob.add_target_goal(host, 2, &GoalSpec::NearestTarget { prey: MobFilter::Player, must_see: true, must_reach: false, interval: 10 });
    mob.add_target_goal(host, 3, &GoalSpec::NearestTarget {
        prey: MobFilter::Species(vec!["minecraft:iron_golem".into()]), must_see: true, must_reach: false, interval: 20,
    });
}

pub fn invulnerability(event: &mut EntityInvulnerabilityCheckEvent<'_>) {
    let Some((row, _)) = kind(event.kind) else { return; };
    let cause = event.source.damage_type.trim_start_matches("minecraft:");
    if cause == "fall" || row.element == Element::Fire
        && matches!(cause, "in_fire" | "on_fire" | "lava" | "hot_floor" | "campfire")
    {
        event.invulnerable = true;
    }
}

pub fn tick(host: &mut dyn ServerHost, id: u32, row: &Type, pet: bool) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(mob) = host.mob(entity) else { return; };
    let Some(living) = host.living(entity) else { return; };
    if row.element == Element::Fire && entity.fire_ticks(host).is_some_and(|ticks| ticks > 0) { let _ = entity.clear_fire(host); }
    if living.alive(host) != Some(true) || mob.no_ai(host) != Some(false) { return; }
    let Some(level) = entity.level(host) else { return; };
    let Some(now) = level.game_time(host) else { return; };
    let Some([x,y,z]) = entity.position(host) else { return; };
    let phase = now + i64::from(id);
    if pet {
        if phase % 20 == 0 && entity.is_vehicle(host) != Some(true) {
            if entity.nbt(host).is_some_and(|data| matches!(data.get(&"Sitting".into()), Some(Tag::Byte(1)))) {
                let _ = mob.stop(host);
            } else if let Some(owner) = living.owner(host).and_then(|uuid| host.player(uuid))
                && owner.level(host) == Some(level) && let Some(at) = owner.entity().position(host)
                && entity.distance_to_sqr(host, at).is_some_and(|distance| (9.0..=144.0).contains(&distance))
            { let _ = mob.move_to(host, at, 0.9); }
        }
        return;
    }
    if phase % 4 != 0 { return; }
    let Some(target) = mob.target(host).filter(|other| other.alive(host) == Some(true)).map(|target| target.entity()) else {
        let _ = entity.set_no_gravity(host, false);
        return;
    };
    let Some([tx,ty,tz]) = target.position(host) else { return; };
    let dx = tx - x;
    let dz = tz - z;
    let dy = ty - y;
    let horizontal = dx.hypot(dz);
    let eyes = [x, y + 0.9, z];
    let seen = level.line_of_sight(host, eyes, [tx, ty + 0.85, tz]) == Some(true);
    if horizontal < 2.1 && dy.abs() < 1.55 && seen {
        let key = Holder::Entity(id);
        let last = LAST_HIT.get_existing(host, key).ok().flatten().unwrap_or(-20);
        if now - last >= 20 {
            let _ = LAST_HIT.set(host, key, now);
            let _ = living.swing(host, Hand::Main, false);
            let attack = living.attribute_base(host, "minecraft:attack_damage").unwrap_or(row.attack);
            let _ = target.hurt(host, "minecraft:mob_attack", attack as f32, Some(entity), Some(entity));
        }
    }
    if seen && horizontal > 0.01 {
        let speed = if horizontal > 1.25 { 0.26 / horizontal.max(0.1) } else { 0.0 };
        let above_ground = level.line_of_sight(host, [x,y + 0.05,z], [x,y - 10.0,z]) == Some(false);
        let rise = if above_ground { (dy * 0.20).clamp(-0.24,0.19) } else { -0.17 };
        let next = [x + dx * speed * 2.0, y + rise * 2.0, z + dz * speed * 2.0];
        if [0.2, 1.2].into_iter().all(|offset|
            level.line_of_sight(host, [x,y+offset,z], [next[0],next[1]+offset,next[2]]) == Some(true))
        {
            let _ = entity.set_no_gravity(host, true);
            let _ = entity.set_rotation(host, (-dx).atan2(dz).to_degrees() as f32, 0.0);
            let _ = entity.set_velocity(host, [dx*speed,rise,dz*speed]);
            return;
        }
    }
    let _ = entity.set_no_gravity(host, false);
    let _ = mob.move_to(host, [tx,ty,tz], 0.9);
}

pub fn sting(host: &mut dyn ServerHost, source: u32, target: u32) {
    let Some(animal) = host.entity(source) else { return; };
    let Some((row, false)) = animal.kind(host).and_then(|key| kind(&key.id(host))) else { return; };
    let Some(target) = host.entity(target) else { return; };
    if animal.level(host) != target.level(host) { return; }
    let Some(living) = host.living(target) else { return; };
    let effects: &[(&str, i32, i32)] = match row.element {
        Element::Plain => &[("minecraft:poison",300,1)],
        Element::Dark => &[("minecraft:nausea",300,0),("minecraft:weakness",300,0)],
        Element::Frost => &[("minecraft:slowness",500,0)],
        Element::Toxic => &[("minecraft:blindness",300,0),("minecraft:wither",300,0)],
        Element::Fire => {
            if target.fire_immune(host) != Some(true) && target.fire_ticks(host).is_some_and(|ticks| ticks < 300) {
                let _ = target.set_remaining_fire_ticks(host, 300);
            }
            &[]
        }
    };
    for &(name,ticks,amplifier) in effects {
        if let Some(effect) = host.effect_key(name) {
            let _ = living.add_effect(host, &ActiveEffect::new(effect,ticks,amplifier,false,true,true));
        }
    }
}

pub fn interact(side: &mut HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if event.hand != Hand::Main { return None; }
    if let Some(result) = super::bear_chest::interact(side,event) { return Some(result); }
    let held = event.stack.map(|stack| match side {
        HostSide::Client(host) => stack.item().id(&**host),
        HostSide::Server(host) => stack.item().id(&**host),
    });
    if matches!(held.as_deref(), None | Some("minecraft:saddle")) {
        return super::ride::interact(side,event).or(Some(InteractionResult::Consume));
    }
    if matches!(held.as_deref(), Some("minecraft:bone" | "minecraft:wolf_armor" | "minecraft:shears")) {
        return Some(InteractionResult::Consume);
    }
    let whip = held.as_deref() == Some("mocreatures_horizon:whip");
    let food = held.as_deref().is_some_and(|id| matches!(id, "minecraft:beef" | "minecraft:cooked_beef"
        | "minecraft:chicken" | "minecraft:cooked_chicken" | "minecraft:rabbit" | "minecraft:cooked_rabbit"
        | "minecraft:mutton" | "minecraft:cooked_mutton" | "minecraft:porkchop" | "minecraft:cooked_porkchop"
        | "minecraft:cod" | "minecraft:cooked_cod" | "minecraft:salmon" | "minecraft:cooked_salmon"));
    if !whip && !food { return None; }
    let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
    let entity = host.entity(event.entity as u32)?;
    let living = host.living(entity)?;
    let actor = host.players().acting_player()?;
    if living.owner(&**host) != Some(actor.uuid()) { return Some(InteractionResult::Consume); }
    if whip {
        let sitting = entity.nbt(*host).is_some_and(|tag| matches!(tag.get(&"Sitting".into()), Some(Tag::Byte(1))));
        let _ = entity.merge_nbt(*host, [("Sitting".into(), Tag::Byte(i8::from(!sitting)))].into());
    } else {
        let stack = event.stack?;
        host.transaction(|host, _| {
            super::eggs::spend_one(host, actor, event.hand, stack)?;
            let _ = living.set_health(host, 40.0);
            Ok::<(), ()>(())
        }).ok()?;
    }
    Some(InteractionResult::SuccessServer)
}

pub struct Renderer(pub &'static Type, pub bool);

impl EntityRenderer for Renderer {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let row = self.0;
        let base_height = if self.1 { super::sizes::WOLF_HEIGHT } else { super::sizes::ZOMBIE_HEIGHT };
        let scale = super::sizes::model_scale(living.scale,living.age_scale,base_height,1.0);
        let cube = super::color_box;
        let gait = (living.walk_animation_pos * 0.6662).cos() * 32.0 * living.walk_animation_speed;
        let flap = (state.age * 0.19).sin() * 32.0;
        draw.push();
        draw.rotate_about([0.,1.,0.],-living.body_rot,[0.;3]);
        draw.scale([scale;3]);
        if living.death_time > 0.0 {
            draw.rotate_about([0.,0.,1.],(living.death_time / 20.0).clamp(0.0,1.0)*90.,[0.,0.3,0.]);
        }
        cube(draw,[-0.26,0.42,-0.57],[0.26,0.79,0.43],row.fur);
        for side in [-1.0_f32,1.0] {
            for end in [-1.0_f32,1.0] {
                let x = side * 0.19;
                let z = end * 0.36;
                draw.push();
                draw.rotate_about([1.,0.,0.],side*end*gait,[x,0.6,z]);
                cube(draw,[x-0.089,0.04,z-0.09],[x+0.089,0.61,z+0.1],row.fur);
                cube(draw,[x-0.105,0.,z-0.08],[x+0.105,0.11,z+0.17],0x463a37);
                draw.pop();
            }
            draw.push();
            let x = side * 0.22;
            draw.rotate_about([0.,0.,1.],side*flap,[x,0.74,0.19]);
            cube(draw,[x.min(side*1.13),0.71,-0.52],[x.max(side*1.13),0.77,0.28],row.wing);
            cube(draw,[(side*0.88).min(side*1.37),0.68,-0.64],[(side*0.88).max(side*1.37),0.74,0.04],row.wing);
            cube(draw,[x.min(side*1.37),0.77,0.20],[x.max(side*1.37),0.81,0.28],row.fur);
            draw.pop();
        }
        for (start,end) in [
            ([-0.105,0.57,-0.84],[0.105,0.74,-0.51]),
            ([-0.09,0.65,-1.02],[0.09,0.98,-0.79]),
            ([-0.077,0.90,-1.01],[0.077,1.06,-0.73]),
            ([-0.045,0.85,-0.78],[0.045,1.03,-0.61]),
        ] { cube(draw,start,end,row.wing); }
        draw.rotate_about([0.,1.,0.],-living.y_rot,[0.,0.66,0.36]);
        draw.rotate_about([1.,0.,0.],living.x_rot,[0.,0.66,0.36]);
        cube(draw,[-0.27,0.47,0.29],[0.27,0.98,0.55],row.wing);
        cube(draw,[-0.17,0.59,0.52],[0.17,0.92,0.78],row.fur);
        cube(draw,[-0.11,0.57,0.74],[0.11,0.70,0.87],0xbca18a);
        for side in [-1.0_f32,1.0] {
            let x = side * 0.11;
            cube(draw,[x-0.032,0.76,0.774],[x+0.032,0.806,0.79],0xffbe67);
            cube(draw,[x-0.025,0.50,0.78],[x+0.025,0.62,0.83],0xe5d6be);
        }
        draw.pop();
        Ok(())
    }
}
