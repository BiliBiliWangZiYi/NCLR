use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentHolder, AttachmentQueries, AttachmentType,
    BlockEntityDrawContext, EntityInteractEvent, EntityRef, EntityRenderState, EntityRenderer,
    GoalSpec, Holder, HostSide, HostTransaction, InteractionResult, LevelRef, ServerHost, Tag,
};

pub const ID: &str = "mocreatures_horizon:duck";
const SEEDS: [&str; 4] = [
    "minecraft:wheat_seeds", "minecraft:melon_seeds",
    "minecraft:pumpkin_seeds", "minecraft:beetroot_seeds",
];
const LOVE_TICKS: i64 = 600;
const COOLDOWN_TICKS: i64 = 6_000;

// Positive values expire courtship; negative values encode the breeding cooldown.
static BREEDING: AttachmentType<i64> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "duck_breeding",
    default: || 0,
    codec: Some(AttachmentCodec {
        encode: |time| Ok([("deadline".into(), Tag::Long(*time))].into()),
        decode: |data| match data.get(&"deadline".into()) {
            Some(Tag::Long(time)) => Ok(*time),
            _ => Err(AttachmentError::Decode),
        },
    }),
    copy_on_death: false,
    sync: false,
};

pub fn interact(side: HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let stack = event.stack?;
    let item = match &side {
        HostSide::Client(host) => stack.item().id(&**host),
        HostSide::Server(host) => stack.item().id(&**host),
    };
    if matches!(item.as_str(), "minecraft:bone" | "minecraft:wolf_armor") { return Some(InteractionResult::Consume); }
    if !SEEDS.contains(&item.as_str()) { return None; }
    let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
    let duck = host.entity(event.entity as u32)?;
    let living = host.living(duck)?;
    if living.alive(host) != Some(true) { return Some(InteractionResult::Consume); }
    if living.baby(host) == Some(true) {
        let player = host.players().acting_player()?;
        let nbt = duck.nbt(host)?;
        let Some(Tag::Int(age)) = nbt.get(&"Age".into()) else { return Some(InteractionResult::Consume) };
        if *age >= 0 { return Some(InteractionResult::Consume); }
        // Java's ageUp accepts whole seconds and advances 10% of the remaining growth.
        let advance = (age.saturating_neg() / 200) * 20;
        host.transaction(|host, _| {
            if advance > 0 && !duck.merge_nbt(host, [("Age".into(), Tag::Int(*age + advance))].into()) {
                return Err(());
            }
            super::eggs::spend_one(host, player, event.hand, stack)
        }).ok()?;
        return Some(InteractionResult::SuccessServer);
    }
    let time = duck.level(host)?.game_time(host)?;
    let holder = Holder::Entity(duck.id());
    let deadline = BREEDING.get_existing(host, holder).ok()?.unwrap_or_default();
    if deadline.unsigned_abs() > time as u64 { return Some(InteractionResult::Consume); }
    let player = host.players().acting_player()?;
    host.transaction(|host, _| {
        BREEDING.set(host, holder, time + LOVE_TICKS).map_err(|_| ())?;
        super::eggs::spend_one(host, player, event.hand, stack)
    }).ok()?;
    Some(InteractionResult::SuccessServer)
}

fn is_adult(host: &dyn ServerHost, duck: EntityRef) -> bool {
    host.living(duck).is_some_and(|living| {
        living.alive(host) == Some(true) && living.baby(host) == Some(false)
    })
}

pub fn tick(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(time) = level.game_time(host) else { return };
    if time % 20 != 0 { return }
    let Some(dimension) = level.dimension().id(host) else { return };
    let Ok(states) = host.query(&BREEDING) else { return };
    for row in states.iter().filter_map(Result::ok) {
        let AttachmentHolder::Entity(first) = row.holder else { continue };
        if first.level(host) != Some(level) { continue; }
        let holder = Holder::Entity(first.id());
        let Ok(Some(deadline)) = BREEDING.get_existing(host, holder) else { continue };
        if deadline.unsigned_abs() <= time as u64 {
            let _ = BREEDING.remove(host, holder);
            continue;
        }
        if deadline <= 0 || !is_adult(host, first) { continue; }
        let Some(pos) = first.position(host) else { continue };
        let nearby = level.entities_in(host, pos.map(|v| v - 2.0), pos.map(|v| v + 2.0))
            .unwrap_or_default();
        let Some(second) = nearby.into_iter().filter(|candidate| {
            candidate.id() > first.id()
                && candidate.kind(host).is_some_and(|kind| kind.id(host) == ID)
                && candidate.distance_to_sqr(host, pos).is_some_and(|distance| distance <= 4.0)
                && is_adult(host, *candidate)
                && BREEDING.get_existing(host, Holder::Entity(candidate.id()))
                    .is_ok_and(|state| state.is_some_and(|deadline| deadline > time))
        }).min_by_key(|candidate| candidate.id()) else { continue };
        let _ = host.transaction(|host, _| {
            host.summon(&dimension, ID, pos, [
                ("Age".into(), Tag::Int(-24_000)),
                ("Health".into(), Tag::Float(4.0f32.to_bits())),
                ("PersistenceRequired".into(), Tag::Byte(1)),
            ].into()).ok_or(())?;
            let cooldown = -(time + COOLDOWN_TICKS);
            BREEDING.set(host, holder, cooldown).map_err(|_| ())?;
            BREEDING.set(host, Holder::Entity(second.id()), cooldown).map_err(|_| ())
        });
    }
}

pub struct Duck;

impl EntityRenderer for Duck {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let Some(living) = &entity.living else { return Ok(()) };
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([super::sizes::model_scale(living.scale, living.age_scale, super::sizes::WOLF_HEIGHT, 0.70); 3]);
        let bob = if living.is_in_water { (entity.age * 0.15).sin() * 0.018 } else { 0.0 };
        draw.translate([0.0, bob, 0.0]);
        if !super::color_box(draw, [-0.17, 0.19, -0.29], [0.17, 0.43, 0.23], 0x786b50) {
            draw.pop();
            return Err("Missing duck feather sprite".into());
        }
        super::color_box(draw, [-0.12, 0.31, -0.36], [0.12, 0.42, -0.23], 0x534c3c);
        for side in [-1.0_f32, 1.0] {
            let x = 0.15 * side;
            super::color_box(draw, [x - 0.04, 0.24, -0.20], [x + 0.04, 0.38, 0.11], 0x584e3e);
            super::color_box(draw, [x - 0.03, 0.26, -0.11], [x + 0.03, 0.32, 0.04], 0x3f6380);
            if !living.is_in_water {
                let x = side * 0.075;
                let stride = (living.walk_animation_pos * 0.65).cos() * living.walk_animation_speed * side * 28.0;
                draw.push();
                draw.rotate_about([1.0, 0.0, 0.0], stride, [x, 0.24, 0.0]);
                super::color_box(draw, [x - 0.025, 0.035, -0.025], [x + 0.025, 0.23, 0.03], 0xc38743);
                super::color_box(draw, [x - 0.045, 0.0, -0.025], [x + 0.045, 0.046, 0.10], 0xdd9a45);
                draw.pop();
            }
        }
        draw.rotate_about([0.0, 1.0, 0.0], -living.y_rot, [0.0, 0.41, 0.17]);
        super::color_box(draw, [-0.078, 0.38, 0.095], [0.078, 0.50, 0.245], 0xd9d8c5);
        super::color_box(draw, [-0.091, 0.49, 0.09], [0.091, 0.70, 0.29], 0x335144);
        super::color_box(draw, [-0.077, 0.52, 0.28], [0.077, 0.58, 0.39], 0xd6a63c);
        for x in [-0.091_f32, 0.091] {
            super::color_box(draw, [x - 0.007, 0.605, 0.244], [x + 0.007, 0.634, 0.27], 0x1b1b18);
        }
        draw.pop();
        Ok(())
    }
}

pub fn register_goals(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return };
    let Some(mob) = host.mob(entity) else { return };
    if let Some(goals) = mob.goals(host) {
        for goal in goals { mob.remove_goal(host, goal.id); }
    }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 1, &GoalSpec::Panic { speed: 1.4, water_range: None });
    mob.add_goal(host, 3, &GoalSpec::Tempt {
        speed: 1.0,
        items: SEEDS.into_iter().map(str::to_owned).collect(),
        can_scare: false,
    });
    mob.add_goal(host, 5, &GoalSpec::Stroll {
        speed: 1.0, interval: 70, water_avoiding: None, swim: false, flying: false,
    });
    mob.add_goal(host, 6, &GoalSpec::LookAtPlayer {
        range: 6.0, probability: 0.02, only_horizontal: false, mobs: false, only: None,
    });
}
