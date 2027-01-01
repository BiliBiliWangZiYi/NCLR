use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, BlockEntityDrawContext,
    EntityInteractEvent, EntityRef, EntityRenderState, Holder, HostSide,
    HostTransaction, InteractionResult, LevelRef, PlayerInputEvent, ServerHost, Tag,
};

pub const VARIANTS: &[&str] = &["blue", "green", "purple", "black", "pink", "white"];
const INITIAL_TEMPER: i32 = 50;

#[derive(Clone)]
struct Feeding {
    temper: i32,
    ready_at: i64,
}

static FEEDING: AttachmentType<Feeding> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "dolphin_feeding",
    default: || Feeding { temper: INITIAL_TEMPER, ready_at: 0 },
    codec: Some(AttachmentCodec {
        encode: |state| Ok([
            ("temper".into(), Tag::Int(state.temper)),
            ("ready_at".into(), Tag::Long(state.ready_at)),
        ].into()),
        decode: |data| {
            let Some(Tag::Int(temper)) = data.get(&"temper".into()) else { return Err(AttachmentError::Decode); };
            let Some(Tag::Long(ready_at)) = data.get(&"ready_at".into()) else { return Err(AttachmentError::Decode); };
            Ok(Feeding { temper: *temper, ready_at: *ready_at })
        },
    }),
    copy_on_death: false,
    sync: false,
};

#[derive(Clone, Default)]
struct Ride {
    flags: i32,
    attempt: i64,
}

static RIDE: AttachmentType<Ride> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "dolphin_rider",
    default: Ride::default,
    codec: None,
    copy_on_death: false,
    sync: false,
};

pub fn variant(kind: &str) -> Option<usize> {
    path_index(kind.strip_prefix("mocreatures_horizon:")?)
}

fn path_index(path: &str) -> Option<usize> {
    let color = path.strip_prefix("dolphin_")?;
    VARIANTS.iter().position(|&variant| variant == color)
}

pub fn spawn_variant(roll: u32) -> &'static str {
    VARIANTS[match roll {
        0..=35 => 0,
        36..=60 => 1,
        61..=85 => 2,
        86..=96 => 3,
        97..=98 => 4,
        _ => 5,
    }]
}

fn state(host: &mut dyn ServerHost, dolphin: EntityRef) -> Feeding {
    FEEDING.get_existing(host, Holder::Entity(dolphin.id())).ok().flatten()
        .unwrap_or(Feeding { temper: INITIAL_TEMPER, ready_at: 0 })
}

fn temper_limit(variant: usize) -> i32 { 50 * (variant as i32 + 1) }

pub fn interact(side: &mut HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let index = variant(event.kind)?;
    let host = match side {
        HostSide::Client(host) => {
            let food = event.stack.map(|stack| stack.item().id(&**host));
            return food.as_deref().is_none_or(|item| matches!(item, "minecraft:cod" | "minecraft:salmon" | "minecraft:tropical_fish" | "minecraft:pufferfish" | "minecraft:cooked_cod" | "minecraft:cooked_salmon"))
                .then_some(InteractionResult::Success);
        }
        HostSide::Server(host) => &mut **host,
    };
    let dolphin = host.entity(event.entity as u32)?;
    let player = host.players().acting_player()?;
    let living = host.living(dolphin)?;
    let owner = living.owner(host);
    if owner.is_some_and(|owner| owner != player.uuid()) || living.alive(host) != Some(true) {
        return Some(InteractionResult::Consume);
    }
    let holder = Holder::Entity(dolphin.id());
    if let Some(stack) = event.stack {
        let item = stack.item().id(host);
        let raw = matches!(item.as_str(), "minecraft:cod" | "minecraft:salmon" | "minecraft:tropical_fish" | "minecraft:pufferfish");
        let cooked = matches!(item.as_str(), "minecraft:cooked_cod" | "minecraft:cooked_salmon");
        if !raw && !cooked { return None; }
        let mut feeding = state(host, dolphin);
        let time = dolphin.level(host)?.game_time(host)?;
        if cooked {
            if owner.is_none() || living.baby(host) != Some(false) || feeding.ready_at.unsigned_abs() > time as u64 {
                return Some(InteractionResult::Consume);
            }
            feeding.ready_at = time + 600;
        } else {
            feeding.temper = (feeding.temper + 25).min(temper_limit(index));
        }
        let age = dolphin.nbt(host)?.get(&"Age".into()).cloned();
        host.transaction(|host, _| {
            FEEDING.set(host, holder, feeding).map_err(|_| ())?;
            living.set_health(host, 15.0).then_some(()).ok_or(())?;
            if raw && let Some(Tag::Int(ticks)) = age && ticks < 0 {
                dolphin.merge_nbt(host, [("Age".into(), Tag::Int((ticks + 300).min(0)))].into())
                    .then_some(()).ok_or(())?;
            }
            super::eggs::spend_one(host, player, event.hand, stack)
        }).ok()?;
        return Some(InteractionResult::SuccessServer);
    }
    let rider = player.entity();
    if living.baby(host) != Some(false) || dolphin.is_in_water(host) != Some(true)
        || !dolphin.passengers(host)?.is_empty() || rider.vehicle(host).is_some() {
        return Some(InteractionResult::Consume);
    }
    let time = dolphin.level(host)?.game_time(host)?;
    RIDE.set(host, holder, Ride { flags: 0, attempt: time + 40 }).ok()?;
    if !rider.start_riding(host, dolphin, true) {
        let _ = RIDE.remove(host, holder);
        return None;
    }
    Some(InteractionResult::SuccessServer)
}

pub fn input(host: &mut dyn ServerHost, event: &PlayerInputEvent<'_>) {
    let Some(rider) = host.player(event.player).map(|player| player.entity()) else { return; };
    let Some(dolphin) = rider.vehicle(host) else { return; };
    let holder = Holder::Entity(dolphin.id());
    let Ok(Some(mut ride)) = RIDE.get_existing(host, holder) else { return; };
    if event.flags & 32 != 0 {
        let _ = rider.stop_riding(host);
        let _ = RIDE.remove(host, holder);
    } else if ride.flags != event.flags {
        ride.flags = event.flags;
        let _ = RIDE.set(host, holder, ride);
    }
}

pub fn ridden(host: &mut dyn ServerHost, dolphin: EntityRef, path: &str, level: LevelRef, pos: [f64; 3], time: i64) -> bool {
    let Some(index) = path_index(path) else { return false; };
    let holder = Holder::Entity(dolphin.id());
    let Ok(Some(ride)) = RIDE.get_existing(host, holder) else { return false; };
    let Some(rider) = dolphin.passengers(host).and_then(|passengers| passengers.into_iter().next()) else {
        let _ = RIDE.remove(host, holder);
        return false;
    };
    let Some(living) = host.living(dolphin) else { return false; };
    if living.owner(host).is_none() {
        if time >= ride.attempt {
            let temper = state(host, dolphin).temper;
            let roll = random(time, dolphin.id()) % (1 + (temper_limit(index) - temper).max(0) as u64 / 5);
            if roll == 0 {
                let Some(player) = level.online_players(host).and_then(|players| players.into_iter().find(|player| player.entity() == rider)) else { return false; };
                let owner = [96, 64, 32, 0].map(|shift| (player.uuid() >> shift) as i32);
                let _ = dolphin.merge_nbt(host, [
                    ("Owner".into(), Tag::IntArray(owner.to_vec())),
                    ("PersistenceRequired".into(), Tag::Byte(1)),
                ].into());
            } else {
                let _ = rider.stop_riding(host);
                let _ = RIDE.remove(host, holder);
                let _ = rider.set_velocity(host, [0.0, 0.45, 0.0]);
            }
        }
        return false;
    }
    let Some([yaw, pitch]) = rider.rotation(host) else { return true; };
    let axis = |positive, negative| f64::from(i32::from(ride.flags & positive != 0) - i32::from(ride.flags & negative != 0));
    let forward = axis(1, 2);
    let strafe = axis(4, 8);
    let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
    let (pitch_sin, pitch_cos) = f64::from(pitch).to_radians().sin_cos();
    let speed = (0.22 + 0.0625 * index as f64) / forward.hypot(strafe).max(1.0);
    let jump = ride.flags & 16 != 0 && !super::fish::submerged(host, level, [pos[0], pos[1] + 0.85, pos[2]]);
    let velocity = [
        (strafe * cos - forward * sin * pitch_cos) * speed,
        if jump { 0.32 } else { -forward * pitch_sin * speed },
        (forward * cos * pitch_cos + strafe * sin) * speed,
    ];
    let _ = dolphin.set_rotation(host, yaw, pitch);
    let _ = dolphin.set_velocity(host, velocity);
    true
}

fn random(time: i64, id: u32) -> u64 {
    let mut seed = (time as u64).wrapping_mul(0x9e3779b97f4a7c15) ^ u64::from(id);
    seed = (seed ^ (seed >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    seed = (seed ^ (seed >> 27)).wrapping_mul(0x94d049bb133111eb);
    seed ^ (seed >> 31)
}

pub fn breed(host: &mut dyn ServerHost, first: EntityRef, path: &str, level: LevelRef, pos: [f64; 3], time: i64) {
    if (time + i64::from(first.id())) % 20 != 0 { return; }
    let Some(first_index) = path_index(path) else { return; };
    let mut first_state = state(host, first);
    if first_state.ready_at <= time { return; }
    let eligible = |entity: EntityRef| {
        host.living(entity).filter(|living| living.alive(host) == Some(true) && living.baby(host) == Some(false))
            .and_then(|living| living.owner(host))
            .filter(|_| entity.is_vehicle(host) != Some(true))
    };
    let Some(owner) = eligible(first) else { return; };
    let Some(nearby) = level.entities_in(host, [pos[0] - 8.0, pos[1] - 2.0, pos[2] - 8.0], [pos[0] + 8.0, pos[1] + 2.0, pos[2] + 8.0]) else { return; };
    let mut dolphins = nearby.into_iter().filter_map(|entity| {
        (entity != first && host.living(entity)?.alive(host) == Some(true))
            .then(|| Some((entity, variant(&entity.kind(host)?.id(host))?))).flatten()
    });
    let Some((second, second_index)) = dolphins.next() else { return; };
    if dolphins.next().is_some() || second.id() < first.id() || eligible(second).is_none()
        || second.distance_to_sqr(host, pos).is_none_or(|distance| distance > 16.0)
        || !second.position(host).is_some_and(|at| super::fish::submerged(host, level, at)) { return; }
    let mut second_state = state(host, second);
    if second_state.ready_at <= time { return; }
    let sum = first_index + second_index;
    let roll = random(time, first.id());
    let index = if first_index == second_index { first_index }
        else if (sum < 5 && roll % 3 == 0) || (sum == 5 && roll % 10 == 0) { sum }
        else { 0 };
    let id = format!("mocreatures_horizon:dolphin_{}", VARIANTS[index]);
    let Some(dimension) = level.dimension().id(host) else { return; };
    first_state.ready_at = -(time + 6000);
    second_state.ready_at = first_state.ready_at;
    let owner_parts = [96, 64, 32, 0].map(|shift| (owner >> shift) as i32);
    let _ = host.transaction(|host, _| {
        host.summon(&dimension, &id, pos, [
            ("Age".into(), Tag::Int(-24_000)),
            ("Owner".into(), Tag::IntArray(owner_parts.to_vec())),
            ("Health".into(), Tag::Float(15.0_f32.to_bits())),
            ("PersistenceRequired".into(), Tag::Byte(1)),
        ].into()).ok_or(())?;
        FEEDING.set(host, Holder::Entity(first.id()), first_state).map_err(|_| ())?;
        FEEDING.set(host, Holder::Entity(second.id()), second_state).map_err(|_| ())
    });
}

pub fn render(state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext, color: u32, underside: u32) {
    let Some(living) = &state.living else { return; };
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], -state.yaw, [0.0; 3]);
    draw.rotate_about([1.0, 0.0, 0.0], state.pitch, [0.0, 0.23, 0.0]);
    draw.scale([living.age_scale; 3]);
    let cube = super::color_box;
    cube(draw, [-0.164, 0.114, -0.34], [0.164, 0.394, 0.291], color);
    cube(draw, [-0.145, 0.102, -0.28], [0.145, 0.161, 0.367], underside);
    cube(draw, [-0.138, 0.153, 0.284], [0.138, 0.36, 0.413], color);
    cube(draw, [-0.082, 0.172, 0.391], [0.082, 0.238, 0.563], color);
    cube(draw, [-0.079, 0.147, 0.385], [0.079, 0.179, 0.553], underside);
    for side in [-1.0_f32, 1.0] {
        draw.push();
        draw.scale([side, 1.0, 1.0]);
        cube(draw, [0.136, 0.255, 0.315], [0.146, 0.29, 0.364], 0x1a222b);
        draw.rotate_about([0.0, 0.0, 1.0], -21.0, [0.153, 0.16, 0.0]);
        cube(draw, [0.141, 0.124, -0.127], [0.352, 0.173, 0.065], color);
        draw.pop();
    }
    for i in 0..4 {
        let step = i as f32;
        cube(draw, [-0.035, 0.374 + step * 0.051, -0.187 - step * 0.02],
             [0.035, 0.433 + step * 0.051, 0.042 - step * 0.053], color);
    }
    draw.rotate_about([1.0, 0.0, 0.0], (state.age * 0.32).sin() * 23.0, [0.0, 0.24, -0.31]);
    cube(draw, [-0.093, 0.164, -0.587], [0.093, 0.32, -0.307], color);
    cube(draw, [-0.259, 0.182, -0.671], [0.259, 0.236, -0.532], color);
    cube(draw, [-0.21, 0.187, -0.736], [-0.051, 0.228, -0.645], color);
    cube(draw, [0.051, 0.187, -0.736], [0.21, 0.228, -0.645], color);
    draw.pop();
}

