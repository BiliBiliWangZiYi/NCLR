use mod_api::{
    AttachmentCodec, AttachmentHolder, AttachmentQueries, AttachmentType, BlockEntityDrawContext,
    EntityInvulnerabilityCheckEvent, EntityRef, EntityRenderState,
    EntityRenderer, GoalSpec, Heightmap, Holder, Host, Identifier, ItemStack, LevelRandomHost,
    LevelRef, LivingDeathEvent, LivingIncomingDamageEvent, MobFilter, ParticleKey, ParticleOptions, RandomSource, Registrar, ServerHost, SpawnLight,
    SpawnPlacementRule, SpawnPlacementType, Tag,
};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

pub const BIG: &str = "mocreatures_horizon:big_golem";
pub const MINI: &str = "mocreatures_horizon:mini_golem";
const ROCK: &str = "mocreatures_horizon:golem_rock";
const MAX_PLATES: u8 = 23;

#[derive(Default)]
struct Armor {
    plates: u8,
    armed: bool,
    exposed: bool,
    clang: bool,
}

static ARMOR: LazyLock<Mutex<HashMap<u32, Armor>>> = LazyLock::new(Default::default);
static PLATES: AttachmentType<u8> = AttachmentType {
    namespace: "mocreatures_horizon", name: "golem_plates", default: || 0,
    codec: Some(AttachmentCodec {
        encode: |plates| Ok([("plates".into(), Tag::Int(i32::from(*plates)))].into()),
        decode: |compound| match compound.get(&"plates".into()) {
            Some(Tag::Int(value)) if (0..=i32::from(MAX_PLATES)).contains(value) => Ok(*value as u8),
            _ => Err(mod_api::AttachmentError::Decode),
        },
    }),
    copy_on_death: false, sync: false,
};
static THROW_AT: AttachmentType<i64> = timer("golem_throw_at");
static READY_AT: AttachmentType<i64> = timer("golem_ready_at");
static OPEN_UNTIL: AttachmentType<i64> = timer("golem_open_until");
static FX: std::sync::OnceLock<ParticleKey> = std::sync::OnceLock::new();
static COLLAPSE_AT: AttachmentType<i64> = AttachmentType {
    namespace: "mocreatures_horizon", name: "golem_collapse_at", default: || 0,
    codec: Some(AttachmentCodec {
        encode: |deadline| Ok([("deadline".into(), Tag::Long(*deadline))].into()),
        decode: |tag| match tag.get(&"deadline".into()) {
            Some(Tag::Long(value)) => Ok(*value),
            _ => Err(mod_api::AttachmentError::Decode),
        },
    }),
    copy_on_death: false, sync: false,
};
static COLLAPSING: LazyLock<Mutex<std::collections::HashSet<u32>>> = LazyLock::new(Default::default);

const fn timer(name: &'static str) -> AttachmentType<i64> {
    AttachmentType {
        namespace: "mocreatures_horizon", name, default: || 0,
        codec: None, copy_on_death: false, sync: false,
    }
}

pub fn is_golem(kind: &str) -> bool { matches!(kind, BIG | MINI) }

pub fn register(registrar: &mut dyn Registrar) {
    let _ = FX.set(registrar.particle_key("minecraft:explosion"));
    for (name, health, attack, armor, height, resistance) in [
        ("big_golem",50.0,7.0,0.0,4.3,0.90), ("mini_golem",20.0,4.0,6.0,1.2,0.35)
    ] {
        registrar.declare_entity_attributes(name, "minecraft:zombie", vec![
            ("minecraft:max_health".into(), health), ("minecraft:attack_damage".into(), attack),
            ("minecraft:armor".into(), armor), ("minecraft:movement_speed".into(),0.25),
            ("minecraft:scale".into(),height/1.95), ("minecraft:knockback_resistance".into(),resistance),
            ("minecraft:follow_range".into(),24.0), ("minecraft:spawn_reinforcements".into(),0.0),
        ]).expect("golem attributes");
        registrar.declare_spawn_placement(name, SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround, heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: None, light: SpawnLight::Dark,
            biome_tag: Some("mocreatures_horizon:golem_habitat".into()),
        }).expect("golem placement");
    }
}

pub fn join(host: &mut dyn ServerHost, entity: u32, big: bool) {
    let Some(body) = host.entity(entity) else { return; };
    super::night_wolf::protect_from_template_sun(host, body);
    let Some(mob) = host.mob(body) else { return; };
    for goal in mob.goals(host).unwrap_or_default() { mob.remove_goal(host,goal.id); }
    for goal in mob.target_goals(host).unwrap_or_default() { mob.remove_target_goal(host,goal.id); }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 3, &GoalSpec::MeleeAttack { speed: 1.0, follow_unseen: false });
    mob.add_goal(host, 5, &GoalSpec::Stroll { speed: 0.65, interval: 60, water_avoiding: None, swim:false, flying:false });
    mob.add_target_goal(host, 1, &GoalSpec::HurtByTarget { alert: false });
    mob.add_target_goal(host, 2, &GoalSpec::NearestTarget {
        prey: MobFilter::Player, must_see: true, must_reach: false, interval: 10,
    });
    if big {
        if COLLAPSE_AT.get_existing(host, Holder::Entity(entity)).ok().flatten().is_some()
            && let Ok(mut collapsing) = COLLAPSING.lock()
        { collapsing.insert(entity); }
        let plates = PLATES.get_existing(host, Holder::Entity(entity)).ok().flatten().unwrap_or(0);
        if let Ok(mut states) = ARMOR.lock() {
            states.insert(entity, Armor { plates, armed: plates > 0, ..Armor::default() });
        }
    }
}

pub fn leave(id: u32) {
    if let Ok(mut states) = ARMOR.lock() { states.remove(&id); }
    if let Ok(mut collapsing) = COLLAPSING.lock() { collapsing.remove(&id); }
}

pub fn incoming(level: &mut dyn LevelRandomHost, event: &mut LivingIncomingDamageEvent<'_>) {
    if event.kind != BIG || !matches!(event.source.damage_type.trim_start_matches("minecraft:"),
        "player_attack" | "mob_attack" | "mob_attack_no_aggro" | "arrow" | "trident" | "mace_smash")
        || event.container.new_damage() <= 0.0 { return; }
    let Ok(mut states) = ARMOR.lock() else { return; };
    let Some(state) = states.get_mut(&(event.entity as u32)) else { return; };
    if state.exposed || state.armed && state.plates < MAX_PLATES - 3 {
        event.container.set_new_damage(event.container.new_damage().min(5.0));
    } else {
        state.clang = true;
        if state.armed && level.with_random(|r| matches!(r.next_int_bound(2), Ok(0))) == Some(true) {
            state.plates = state.plates.saturating_sub(1);
        }
        event.container.set_new_damage(0.0);
    }
}

fn timer_value(host: &mut dyn ServerHost, kind: &AttachmentType<i64>, key: Holder) -> i64 {
    kind.get_existing(host, key).ok().flatten().unwrap_or(0)
}

fn update_armor(host: &mut dyn ServerHost, body: EntityRef, key: Holder, phase: i64, now: i64, distance: f64) {
    let currently_open = timer_value(host, &OPEN_UNTIL, key) > now;
    let Ok(mut states) = ARMOR.lock() else { return; };
    let state = states.entry(body.id()).or_default();
    if !state.armed && distance <= 8.0 {
        state.armed = true;
        state.plates = 1;
    }
    let pulling = state.armed && state.plates < MAX_PLATES && phase % 20 == 0 && distance <= 20.0;
    if pulling { state.plates += 1; }
    state.exposed = state.armed && (pulling || currently_open);
    let (plates, clang) = (state.plates, std::mem::take(&mut state.clang));
    drop(states);
    if pulling { let _ = OPEN_UNTIL.set(host, key, now + 7); }
    if PLATES.get_existing(host, key).ok().flatten() != Some(plates) {
        let _ = PLATES.set(host, key, plates);
    }
    if clang { let _ = body.play_sound(host, "minecraft:entity.iron_golem.repair", 0.75,0.9); }
    if pulling { let _ = body.play_sound(host, "minecraft:block.stone.place", 0.45,0.7); }
}

fn throw_rock(host: &mut dyn ServerHost, body: EntityRef, target: EntityRef) -> bool {
    let (Some(eye), Some([lo,hi])) = (body.eye_position(host),target.bounding_box(host)) else { return false; };
    let a = [eye[0],eye[1]-0.1,eye[2]];
    let b: [f64; 3] = std::array::from_fn(|axis| (lo[axis]+hi[axis])*0.5);
    let Some([yaw,pitch]) = body.rotation(host) else { return false; };
    let Ok(rock) = Identifier::parse(ROCK) else { return false; };
    let Some(stack) = host.item_key(&rock).and_then(|item| ItemStack::new(item,1)) else { return false; };
    let Some(living) = host.living(body) else { return false; };
    let horizontal = (b[0]-a[0]).hypot(b[2]-a[2]);
    const POWER: f64 = 1.45;
    const DRAG: f64 = 0.99;
    const GRAVITY: f64 = 0.03;
    let mut ticks = horizontal / POWER;
    let mut rise = b[1] - a[1];
    // Stock thrown projectiles subtract gravity and apply drag before moving.
    // Reestimate travel time for the low arc requested by the current pitch.
    for _ in 0..4 {
        let travel = DRAG * (1.0 - DRAG.powf(ticks)) / (1.0 - DRAG);
        rise = b[1] - a[1] + GRAVITY * DRAG / (1.0 - DRAG) * (ticks - travel);
        let speed = POWER * horizontal / horizontal.hypot(rise).max(0.05);
        let decay = 1.0 - horizontal * (1.0 - DRAG) / (DRAG * speed.max(0.05));
        if decay <= 0.0 { return false; }
        ticks = decay.ln() / DRAG.ln();
    }
    let heading = (a[0]-b[0]).atan2(b[2]-a[2]).to_degrees() as f32;
    let elevation = (-rise).atan2(horizontal.max(0.05)).to_degrees() as f32;
    if !body.set_rotation(host,heading,elevation) { return false; }
    if let Some([_, vertical, _]) = body.velocity(host) { let _ = body.set_velocity(host,[0.0,vertical,0.0]); }
    let shot = host.spawn_projectile_from_rotation(living,&rock,&stack,0.0,POWER as f32,0.0).is_some();
    let _ = body.set_rotation(host,yaw,pitch);
    if shot { let _ = body.play_sound(host,"minecraft:entity.snowball.throw",0.9,0.58); }
    shot
}

pub fn tick(host: &mut dyn ServerHost, id: u32, big: bool) {
    let Some(body) = host.entity(id) else { return; };
    let Some(mob) = host.mob(body) else { return; };
    if mob.no_ai(host) != Some(false) || host.living(body).and_then(|living| living.alive(host)) != Some(true) { return; }
    if big && COLLAPSING.lock().is_ok_and(|ids| ids.contains(&id)) {
        let _ = mob.set_target(host, None);
        let _ = mob.stop(host);
        return;
    }
    let Some(level) = body.level(host) else { return; };
    let Some(now) = level.game_time(host) else { return; };
    let key = Holder::Entity(id);
    let target = mob.target(host).filter(|living| living.alive(host) == Some(true)).map(|living| living.entity());
    let distance = target.and_then(|target| body.position(host).and_then(|pos| target.distance_to_sqr(host,pos)))
        .map(f64::sqrt).unwrap_or(f64::INFINITY);
    if big { update_armor(host,body,key,now+i64::from(id),now,distance); }
    let due = timer_value(host,&THROW_AT,key);
    let Some(target) = target else {
        if due != 0 { let _ = THROW_AT.remove(host,key); }
        return;
    };
    if due > now {
        let _ = mob.stop(host);
        return;
    }
    let seen = host.living(body).and_then(|living| living.has_line_of_sight(host,target)) == Some(true);
    if due != 0 {
        let _ = THROW_AT.remove(host,key);
        let _ = READY_AT.set(host,key,now+40);
        if seen && (3.0..=24.0).contains(&distance) && throw_rock(host,body,target) && big {
            if let Ok(mut states) = ARMOR.lock() && let Some(state) = states.get_mut(&id) {
                state.plates = state.plates.saturating_sub(1);
                state.exposed = true;
            }
            let _ = OPEN_UNTIL.set(host,key,now+35);
        }
        return;
    }
    if !seen || !(6.0..=24.0).contains(&distance) || timer_value(host,&READY_AT,key) > now { return; }
    if big && !ARMOR.lock().is_ok_and(|states| states.get(&id).is_some_and(|state| state.plates>=7)) { return; }
    let delay = if big { 70 } else { 50 };
    if THROW_AT.set(host,key,now+delay).is_ok() {
        let _ = mob.stop(host);
        let _ = body.play_sound(host,"minecraft:block.deepslate.break",0.8,0.55);
    }
}

pub fn invulnerability(event: &mut EntityInvulnerabilityCheckEvent<'_>) {
    if event.kind == BIG
        && !matches!(event.source.damage_type.trim_start_matches("minecraft:"), "out_of_world" | "generic_kill")
        && COLLAPSING.lock().is_ok_and(|ids| ids.contains(&(event.entity as u32)))
    {
        event.invulnerable = true;
    }
}

pub fn begin_collapse(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) -> bool {
    if event.kind != BIG || event.cancelled
        || matches!(event.source.damage_type.trim_start_matches("minecraft:"), "generic_kill" | "out_of_world")
    { return false; }
    let Some(body) = host.entity(event.entity) else { return false; };
    let Some(living) = host.living(body) else { return false; };
    let Some(now) = body.level(host).and_then(|level| level.game_time(host)) else { return false; };
    let key = Holder::Entity(body.id());
    if COLLAPSE_AT.get_existing(host,key).ok().flatten().is_some() { return false; }
    if COLLAPSE_AT.set(host,key,now+140).is_err() { return false; }
    if !living.set_health(host,1.0) {
        let _ = COLLAPSE_AT.remove(host,key);
        return false;
    }
    if let Ok(mut ids) = COLLAPSING.lock() { ids.insert(body.id()); }
    let _ = body.play_sound(host, "minecraft:block.deepslate.break", 1.25,0.65);
    true
}

pub fn finish_collapse(host: &mut dyn ServerHost, level: LevelRef) {
    if !COLLAPSING.lock().is_ok_and(|ids| !ids.is_empty()) { return; }
    let Some(now) = level.game_time(host) else { return; };
    let Ok(rows) = host.query(&COLLAPSE_AT) else { return; };
    for row in rows.iter().filter_map(Result::ok) {
        let AttachmentHolder::Entity(body) = row.holder else { continue; };
        if body.level(host) != Some(level) || now < *row.value { continue; }
        if let Some([x,y,z]) = body.position(host) && let Some(&particle) = FX.get() {
            let _ = level.send_particles(host,&ParticleOptions::simple(particle),None,
                [x,y+1.8,z],[0.75,1.2,0.75],0.1,8);
        }
        let _ = body.play_sound(host,"minecraft:entity.generic.explode",1.8,0.66);
        let _ = body.hurt(host,"minecraft:generic_kill",1000.0,None,None);
        let _ = COLLAPSE_AT.remove(host,Holder::Entity(body.id()));
        if let Ok(mut ids) = COLLAPSING.lock() { ids.remove(&body.id()); }
    }
}

pub struct Renderer(pub bool);

impl EntityRenderer for Renderer {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let cube = super::color_box;
        let big = self.0;
        let rock = if big { 0x6a6568 } else { 0x84796d };
        let edge = if big { 0x48474e } else { 0x5c5652 };
        let swing = (living.walk_animation_pos * 0.6662).cos()*36.0*living.walk_animation_speed;
        draw.push();
        draw.rotate_about([0.,1.,0.],-living.body_rot,[0.;3]);
        draw.scale([super::sizes::model_scale(living.scale,living.age_scale,super::sizes::ZOMBIE_HEIGHT,1.0);3]);
        if living.death_time > 0.0 {
            draw.rotate_about([0.,0.,1.],(living.death_time/20.0).clamp(0.,1.)*90.,[0.,0.25,0.]);
        }
        cube(draw,[-0.18,0.39,-0.14],[0.18,0.77,0.15],edge);
        for side in [-1.0_f32,1.0] {
            let x = side*0.105;
            cube(draw,[x-0.077,0.47,0.142],[x+0.077,0.70,0.215],rock);
            cube(draw,[x-0.08,0.49,-0.205],[x+0.08,0.72,-0.13],rock);
            draw.push();
            draw.rotate_about([1.,0.,0.],side*swing,[x,0.39,0.0]);
            cube(draw,[x-0.081,0.13,-0.102],[x+0.081,0.43,0.105],rock);
            cube(draw,[x-0.09,0.,-0.095],[x+0.09,0.151,0.174],edge);
            draw.pop();
            let x = side*0.25;
            draw.push();
            draw.rotate_about([1.,0.,0.],-side*swing,[x,0.67,0.0]);
            cube(draw,[x-0.092,0.50,-0.103],[x+0.092,0.75,0.111],rock);
            cube(draw,[x-0.084,0.30,-0.096],[x+0.084,0.51,0.115],edge);
            cube(draw,[x-0.098,0.24,-0.098],[x+0.098,0.37,0.137],rock);
            draw.pop();
        }
        cube(draw,[-0.042,0.53,0.207],[0.042,0.64,0.225],if big {0xff762c} else {0xc2a68a});
        draw.rotate_about([0.,1.,0.],-living.y_rot,[0.,0.78,0.0]);
        cube(draw,[-0.125,0.76,-0.106],[0.125,0.998,0.128],rock);
        for x in [-0.073_f32,0.073] {
            cube(draw,[x-0.031,0.865,0.125],[x+0.031,0.91,0.146],0xe99b5b);
        }
        draw.pop();
        Ok(())
    }
}
