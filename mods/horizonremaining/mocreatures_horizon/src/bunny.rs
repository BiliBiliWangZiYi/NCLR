use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentHolder, AttachmentQueries, AttachmentType,
    BlockEntityDrawContext, EntityInteractEvent, EntityInvulnerabilityCheckEvent, EntityRef,
    EntityRenderState, EntityRenderer, GoalSpec, Heightmap, Holder, Host, HostSide, HostTransaction,
    InteractionResult, LevelRef, MobFilter, Registrar, ServerHost,
    SpawnLight, SpawnPlacementRule, SpawnPlacementType, Tag,
};

#[derive(Clone, Copy)]
pub struct Bunny {
    pub id: &'static str,
    fur: u32,
    chest: u32,
    markings: u32,
}

pub const VARIANTS: &[Bunny] = &[
    Bunny { id: "bunny_beige", fur: 0xb89873, chest: 0xe2c8a6, markings: 0xb89873 },
    Bunny { id: "bunny_golden", fur: 0xca9a48, chest: 0xf0d394, markings: 0xca9a48 },
    Bunny { id: "bunny_white", fur: 0xe7e3dd, chest: 0xf5f0e9, markings: 0xe7e3dd },
    Bunny { id: "bunny_spotted", fur: 0xdfd6c8, chest: 0xf2eadc, markings: 0x4e3c2d },
    Bunny { id: "bunny_black", fur: 0x3b3634, chest: 0x665850, markings: 0x3b3634 },
];

const FOOD: &[&str] = &["minecraft:carrot", "minecraft:golden_carrot"];

static LOVE: AttachmentType<i64> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "bunny_love_deadline",
    default: || 0,
    codec: Some(AttachmentCodec {
        encode: |deadline| Ok([("deadline".into(), Tag::Long(*deadline))].into()),
        decode: |data| match data.get(&"deadline".into()) {
            Some(Tag::Long(value)) => Ok(*value),
            _ => Err(AttachmentError::Decode),
        },
    }),
    copy_on_death: false,
    sync: false,
};

pub fn variant(kind: &str) -> Option<Bunny> {
    let path = kind.strip_prefix("mocreatures_horizon:")?;
    VARIANTS.iter().find(|bunny| bunny.id == path).copied()
}

pub fn register(registrar: &mut dyn Registrar) {
    for bunny in VARIANTS {
        registrar.declare_entity_attributes(bunny.id, "minecraft:wolf", vec![
            ("minecraft:max_health".into(), 4.0),
            ("minecraft:armor".into(), 1.0),
            ("minecraft:movement_speed".into(), 0.35),
            ("minecraft:scale".into(), 0.50 / 0.85),
            ("minecraft:safe_fall_distance".into(), 1024.0),
        ]).expect("bunny attributes");
        registrar.declare_spawn_placement(bunny.id, SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround,
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: Some("mocreatures_horizon:bunny_spawnable_on".into()),
            light: SpawnLight::Bright,
            biome_tag: Some("mocreatures_horizon:bunny_habitat".into()),
        }).expect("bunny spawn placement");
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(mob) = host.mob(entity) else { return; };
    let tamed = host.living(entity).and_then(|living| living.owner(host)).is_some();
    if let Some(goals) = mob.goals(host) {
        for goal in goals { mob.remove_goal(host, goal.id); }
    }
    if let Some(goals) = mob.target_goals(host) {
        for goal in goals { mob.remove_target_goal(host, goal.id); }
    }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 1, &GoalSpec::Panic { speed: 1.0, water_range: None });
    mob.add_goal(host, 2, &GoalSpec::Tempt {
        speed: 1.0,
        items: FOOD.iter().map(|&item| item.into()).collect(),
        can_scare: false,
    });
    if !tamed {
        mob.add_goal(host, 3, &GoalSpec::AvoidEntity { what: MobFilter::Player, max_dist: 4.0, walk: 1.0, sprint: 1.0 });
    }
    mob.add_goal(host, 4, &GoalSpec::FollowParent { speed: 1.0 });
    mob.add_goal(host, 5, &GoalSpec::Stroll {
        speed: 0.8, interval: 80, water_avoiding: None, swim: false, flying: false,
    });
    mob.add_goal(host, 6, &GoalSpec::LookAtPlayer {
        range: 6.0, probability: 0.02, only_horizontal: false, mobs: false, only: None,
    });
    super::sizes::restore_wolf_max_health(host, entity, 4.0);
}

pub fn interact(side: HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let Some(stack) = event.stack else { return carry(side, event); };
    let item = match &side {
        HostSide::Client(host) => stack.item().id(&**host),
        HostSide::Server(host) => stack.item().id(&**host),
    };
    if matches!(item.as_str(), "minecraft:bone" | "minecraft:wolf_armor" | "minecraft:shears") {
        return Some(InteractionResult::Consume);
    }
    if !FOOD.contains(&item.as_str()) { return Some(InteractionResult::Consume); }
    let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
    let bunny = host.entity(event.entity as u32)?;
    let player = host.players().acting_player()?;
    let living = host.living(bunny)?;
    if living.alive(host) != Some(true) { return Some(InteractionResult::Consume); }
    let nbt = bunny.nbt(host)?;
    let Tag::Int(age) = nbt.get(&"Age".into())? else { return Some(InteractionResult::Consume); };
    if *age < 0 {
        let advance = (age.saturating_neg() / 200) * 20;
        host.transaction(|host, _| {
            if advance > 0 && !bunny.merge_nbt(host, [("Age".into(), Tag::Int(*age + advance))].into()) { return Err(()); }
            super::sizes::restore_wolf_max_health(host, bunny, 4.0);
            super::eggs::spend_one(host, player, event.hand, stack)
        }).ok()?;
        return Some(InteractionResult::SuccessServer);
    }
    let time = bunny.level(host)?.game_time(host)?;
    let holder = Holder::Entity(bunny.id());
    let deadline = LOVE.get_existing(host, holder).ok().flatten().unwrap_or_default();
    if deadline.unsigned_abs() > time as u64 || *age > 0 { return Some(InteractionResult::Consume); }
    host.transaction(|host, _| {
        LOVE.set(host, holder, time + 600).map_err(|_| ())?;
        super::eggs::spend_one(host, player, event.hand, stack)
    }).ok()?;
    Some(InteractionResult::SuccessServer)
}

fn carry(side: HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
    let bunny = host.entity(event.entity as u32)?;
    let player = host.players().acting_player()?;
    let rider = player.entity();
    let living = host.living(bunny)?;
    let owner = living.owner(host);
    if owner.is_some_and(|owner| owner != player.uuid()) || living.alive(host) != Some(true) {
        return Some(InteractionResult::Consume);
    }
    if rider.is_crouching(host) != Some(true) || bunny.is_passenger(host) == Some(true) {
        return Some(InteractionResult::Consume);
    }
    if !super::carried_pet::begin(bunny, rider, false) {
        return Some(InteractionResult::Consume);
    }
    if owner.is_none() {
        let owner = [96, 64, 32, 0].map(|shift| (player.uuid() >> shift) as i32);
        if bunny.merge_nbt(host, [
            ("Owner".into(), Tag::IntArray(owner.to_vec())),
            ("PersistenceRequired".into(), Tag::Byte(1)),
        ].into()) {
            join(host, bunny.id());
        }
    }
    Some(InteractionResult::SuccessServer)
}

pub fn invulnerability(event: &mut EntityInvulnerabilityCheckEvent<'_>) {
    if variant(event.kind).is_some()
        && (matches!(event.source.damage_type, "minecraft:fall" | "fall")
            || super::carried_pet::carries(event.entity as u32)) {
        event.invulnerable = true;
    }
}

pub fn tick(host: &mut dyn ServerHost, id: u32) {
    let Some(bunny) = host.entity(id) else { return; };
    if super::carried_pet::tick(host, bunny) { return; }
    let Some(mob) = host.mob(bunny) else { return; };
    if mob.no_ai(host) != Some(false) || bunny.is_passenger(host) == Some(true) { return; }
    let Some(level) = bunny.level(host) else { return; };
    let Some(time) = level.game_time(host) else { return; };
    let phase = time + i64::from(id);
    if phase % 15 == 0 && bunny.on_ground(host) == Some(true)
        && let Some([vx, _, vz]) = bunny.velocity(host) && vx.hypot(vz) > 0.05 {
        let _ = bunny.set_velocity(host, [vx, 0.30, vz]);
    }
    if phase % 20 != 0 { return; }
    let Some(owner) = host.living(bunny).and_then(|living| living.owner(host)) else { return; };
    let Some(at) = level.online_players(host).unwrap_or_default().into_iter().find(|player| player.uuid() == owner)
        .and_then(|player| player.entity().position(host)) else { return; };
    if bunny.distance_to_sqr(host, at).is_some_and(|distance| distance > 36.0 && distance < 32.0 * 32.0) {
        let _ = mob.move_to(host, at, 0.8);
    }
}

fn eligible(host: &dyn Host, bunny: EntityRef) -> bool {
    !super::carried_pet::is_carried(bunny) && bunny.is_passenger(host) != Some(true) && host.living(bunny).is_some_and(|living| {
        living.alive(host) == Some(true) && living.baby(host) == Some(false)
    })
}

pub fn breeding_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(time) = level.game_time(host) else { return; };
    if time % 20 != 0 { return; }
    let Some(dimension) = level.dimension().id(host) else { return; };
    let Ok(states) = host.query(&LOVE) else { return; };
    for row in states.iter().filter_map(Result::ok) {
        let AttachmentHolder::Entity(first) = row.holder else { continue; };
        if first.level(host) != Some(level) { continue; }
        let key = Holder::Entity(first.id());
        let deadline = LOVE.get_existing(host, key).ok().flatten().unwrap_or_default();
        if deadline.unsigned_abs() <= time as u64 {
            let _ = LOVE.remove(host, key);
            continue;
        }
        if deadline <= 0 || !eligible(host, first) { continue; }
        let Some(pos) = first.position(host) else { continue; };
        let limit = pos.map(|v| v - 4.0);
        let top = pos.map(|v| v + 4.0);
        let near = level.entities_in(host, limit, top).unwrap_or_default();
        let available: Vec<_> = near.into_iter().filter_map(|candidate| {
            candidate.kind(host).and_then(|kind| variant(&kind.id(host))).map(|appearance| (candidate, appearance))
        }).collect();
        if available.len() >= 12 { continue; }
        let Some((second, inherited)) = available.into_iter().filter(|(other, _)| {
            other.id() > first.id() && eligible(host, *other)
                && other.distance_to_sqr(host, pos).is_some_and(|distance| distance <= 16.0)
                && LOVE.get_existing(host, Holder::Entity(other.id())).is_ok_and(|data| data.is_some_and(|expiry| expiry > time))
        }).min_by_key(|(other, _)| other.id()) else { continue; };
        let parent = first.kind(host).and_then(|kind| variant(&kind.id(host))).unwrap_or(inherited);
        let appearance = if (first.id() ^ second.id() ^ (time as u32 / 20)) % 2 == 0 { parent } else { inherited };
        let kind = format!("mocreatures_horizon:{}", appearance.id);
        let _ = host.transaction(|host, _| {
            host.summon(&dimension, &kind, pos, [
                ("Age".into(), Tag::Int(-24_000)),
                ("Health".into(), Tag::Float(4.0_f32.to_bits())),
                ("PersistenceRequired".into(), Tag::Byte(1)),
            ].into()).ok_or(())?;
            let cooldown = -(time + 6000);
            LOVE.set(host, key, cooldown).map_err(|_| ())?;
            LOVE.set(host, Holder::Entity(second.id()), cooldown).map_err(|_| ())
        });
    }
}

impl EntityRenderer for Bunny {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let cube = super::color_box;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        let scale = if living.scale == 1.0 { 1.0 } else { living.scale / (0.50 / 0.85) };
        draw.scale([scale * living.age_scale; 3]);
        cube(draw, [-0.16, 0.07, -0.20], [0.16, 0.27, 0.125], self.fur);
        cube(draw, [-0.11, 0.085, 0.044], [0.11, 0.22, 0.16], self.chest);
        cube(draw, [-0.065, 0.12, -0.251], [0.065, 0.198, -0.172], self.chest);
        if self.markings != self.fur {
            cube(draw, [-0.136, 0.269, -0.184], [0.05, 0.273, -0.028], self.markings);
            cube(draw, [0.156, 0.145, -0.101], [0.165, 0.239, 0.043], self.markings);
        }
        let hop = (living.walk_animation_pos * 0.75).cos() * living.walk_animation_speed;
        for side in [-1.0_f32, 1.0] {
            let x = side * 0.112;
            draw.push();
            draw.rotate_about([1.0, 0.0, 0.0], hop * 25.0, [x, 0.095, -0.12]);
            cube(draw, [x - 0.061, 0.005, -0.169], [x + 0.061, 0.093, 0.041], self.fur);
            cube(draw, [x - 0.032, 0.006, 0.073], [x + 0.032, 0.063, 0.183], self.chest);
            draw.pop();
        }
        draw.rotate_about([0.0, 1.0, 0.0], -living.y_rot, [0.0, 0.215, 0.15]);
        cube(draw, [-0.112, 0.16, 0.089], [0.112, 0.32, 0.261], self.fur);
        cube(draw, [-0.056, 0.166, 0.251], [0.056, 0.233, 0.303], self.chest);
        cube(draw, [-0.026, 0.224, 0.296], [0.026, 0.244, 0.312], 0x895a5d);
        for side in [-1.0_f32, 1.0] {
            let x = side * 0.083;
            cube(draw, [x - 0.019, 0.237, 0.247], [x + 0.019, 0.267, 0.269], 0x272322);
            draw.push();
            draw.rotate_about([0.0, 0.0, 1.0], side * -7.0, [x, 0.299, 0.13]);
            cube(draw, [x - 0.041, 0.293, 0.111], [x + 0.041, 0.501, 0.181], if side < 0.0 { self.markings } else { self.fur });
            cube(draw, [x - 0.025, 0.326, 0.179], [x + 0.025, 0.472, 0.185], 0xd09690);
            draw.pop();
        }
        draw.pop();
        Ok(())
    }
}

