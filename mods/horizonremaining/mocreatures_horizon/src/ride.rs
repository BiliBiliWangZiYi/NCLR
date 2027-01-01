use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentHolder, AttachmentQueries, AttachmentType,
    EntityInteractEvent, EntityRef, Holder, HostSide, HostTransaction, Identifier, InteractionResult,
    ItemStack, PlayerInputEvent, ServerHost, Tag,
};

static SADDLED: AttachmentType<bool> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "ostrich_saddled",
    default: || false,
    codec: Some(AttachmentCodec {
        encode: |value| Ok([("saddled".into(), Tag::Byte(i8::from(*value)))].into()),
        decode: |data| match data.get(&"saddled".into()) {
            Some(Tag::Byte(1)) => Ok(true),
            Some(Tag::Byte(0)) => Ok(false),
            _ => Err(AttachmentError::Decode),
        },
    }),
    copy_on_death: false,
    sync: false,
};

#[derive(Clone)]
struct Ride {
    rider: Option<EntityRef>,
    flags: i32,
}

static CONTROL: AttachmentType<Ride> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "ostrich_rider",
    default: || Ride { rider: None, flags: 0 },
    codec: None,
    copy_on_death: false,
    sync: false,
};

pub fn interact(side: &mut HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let host = match side {
        HostSide::Server(host) => &mut **host,
        HostSide::Client(host) => {
            return event.stack.is_some_and(|stack| stack.item().id(&**host) == "minecraft:saddle")
                .then_some(InteractionResult::Success);
        }
    };
    let ostrich = host.entity(event.entity as u32)?;
    let player = host.players().acting_player()?;
    let living = host.living(ostrich)?;
    if living.baby(host) != Some(false) || living.owner(host) != Some(player.uuid()) {
        return None;
    }
    let holder = Holder::Entity(ostrich.id());
    let saddled = SADDLED.get_existing(host, holder).ok()?.unwrap_or_default();
    if let Some(stack) = event.stack {
        if saddled || stack.item().id(host) != "minecraft:saddle" {
            return None;
        }
        host.transaction(|host, _| {
            SADDLED.set(host, holder, true).map_err(|_| ())?;
            super::eggs::spend_one(host, player, event.hand, stack)
        }).ok()?;
        return Some(InteractionResult::SuccessServer);
    }
    if !saddled || !ostrich.passengers(host)?.is_empty() {
        return None;
    }
    let rider = player.entity();
    if rider.is_crouching(host) == Some(true) {
        let level = ostrich.level(host)?;
        let [x, y, z] = ostrich.position(host)?;
        let saddle = Identifier::parse("minecraft:saddle").ok()?;
        let stack = ItemStack::new(host.item_key(&saddle)?, 1)?;
        host.transaction(|host, _| {
            level.spawn_item(host, x, y + 0.3, z, stack, 0).map_err(|_| ())?.ok_or(())?;
            SADDLED.remove(host, holder).map_err(|_| ()).map(|_| ())?;
            Ok::<(), ()>(())
        }).ok()?;
        return Some(InteractionResult::SuccessServer);
    }
    mount(host, rider, ostrich).then_some(InteractionResult::SuccessServer)
}

pub fn mount(host: &mut dyn ServerHost, rider: EntityRef, mount: EntityRef) -> bool {
    if rider.vehicle(host).is_some() || mount.passengers(host).is_none_or(|people| !people.is_empty()) {
        return false;
    }
    let holder = Holder::Entity(mount.id());
    if CONTROL.set(host, holder, Ride { rider: Some(rider), flags: 0 }).is_err() { return false; }
    if rider.start_riding(host, mount, true) {
        if mount.kind(host).is_some_and(|kind| super::ostrich::is_ostrich(&kind.id(host)))
            && super::ostrich::hiding(host, mount)
        {
            super::ostrich::toggle_hiding(host, mount);
        }
        return true;
    }
    let _ = CONTROL.remove(host, holder);
    false
}

pub fn copy_saddle(host: &mut dyn ServerHost, old: u32, new: u32) -> Result<(), ()> {
    if SADDLED.get_existing(host, Holder::Entity(old)).map_err(|_|())? == Some(true) {
        SADDLED.set(host, Holder::Entity(new), true).map_err(|_|())?;
    }
    Ok(())
}

pub fn drop_saddle(host: &mut dyn ServerHost, id: u32) {
    let Some(animal) = host.entity(id) else { return; };
    let _ = host.transaction(|host, _| release_saddle(host, animal));
}

pub fn release_saddle(host: &mut dyn ServerHost, animal: EntityRef) -> Result<(), ()> {
    let holder = Holder::Entity(animal.id());
    if SADDLED.get_existing(host, holder).map_err(|_| ())? != Some(true) { return Ok(()); }
    let level = animal.level(host).ok_or(())?;
    let [x, y, z] = animal.position(host).ok_or(())?;
    let saddle = Identifier::parse("minecraft:saddle").map_err(|_| ())?;
    let stack = host.item_key(&saddle).and_then(|key| ItemStack::new(key, 1)).ok_or(())?;
    level.spawn_item(host, x, y + 0.2, z, stack, 10).map_err(|_| ())?.ok_or(())?;
    SADDLED.remove(host, holder).map_err(|_| ()).map(|_| ())
}

pub fn input(host: &mut dyn ServerHost, event: &PlayerInputEvent<'_>) {
    let Some(player) = host.player(event.player) else { return };
    let rider = player.entity();
    let Some(ostrich) = rider.vehicle(host) else { return };
    let holder = Holder::Entity(ostrich.id());
    let Ok(Some(mut ride)) = CONTROL.get_existing(host, holder) else { return };
    if ride.rider != Some(rider) { return; }
    // The stock client sends the sneak flag for this custom mount, while
    // vanilla's ride input handles dismounting its own mount species.
    if event.flags & 32 != 0 && rider.stop_riding(host) {
        let _ = CONTROL.remove(host, holder);
        return;
    }
    ride.flags = event.flags;
    let _ = CONTROL.set(host, holder, ride);
}

fn axis(flags: i32, positive: i32, negative: i32) -> f64 {
    f64::from(i32::from(flags & positive != 0) - i32::from(flags & negative != 0))
}

pub fn tick(host: &mut dyn ServerHost) {
    let Ok(rides) = host.query(&CONTROL) else { return };
    for row in rides.iter().filter_map(Result::ok) {
        let AttachmentHolder::Entity(ostrich) = row.holder else { continue };
        let Some(rider) = row.value.rider else { continue };
        if rider.vehicle(host) != Some(ostrich) {
            let _ = CONTROL.remove(host, Holder::Entity(ostrich.id()));
            continue;
        }
        let Some([yaw, _]) = rider.rotation(host) else { continue };
        let Some([_, mut vertical, _]) = ostrich.velocity(host) else { continue };
        let flags = row.value.flags;
        let forward = axis(flags, 1, 2);
        let strafe = axis(flags, 4, 8);
        let breed = ostrich.kind(host).and_then(|key| super::wild_horse::kind(&key.id(host)));
        let elephant = ostrich.kind(host).is_some_and(|key| super::elephant::is_elephant(&key.id(host)));
        let actual_ostrich = ostrich.kind(host).is_some_and(|kind| super::ostrich::is_ostrich(&kind.id(host)));
        let (pace, jump) = if elephant {
            (0.75 * super::elephant::riding_pace(host, ostrich, rider, yaw, forward), 0.0)
        } else if actual_ostrich {
            (super::whip::sprint_pace(host, ostrich, super::whip::OSTRICH_SPRINT_TICKS), 0.40)
        } else if let Some(breed) = breed {
            let (pace, jump) = breed.ride_stats();
            let sprint = super::whip::sprint_pace(host, ostrich, super::whip::HORSE_SPRINT_TICKS);
            if breed.is_nightmare() {
                super::wild_horse::whip_effects::nightmare_tick(host, ostrich, rider);
            } else if sprint > 1.0 {
                super::wild_horse::sprint_stars::emit(host, ostrich, breed);
                if breed.is_horned() { super::wild_horse::whip_effects::buckle(host, ostrich); }
            }
            (pace * sprint, jump)
        } else {
            (1.0, 0.40)
        };
        let scale = pace * if !elephant && flags & 64 != 0 { 0.46 } else { 0.30 };
        let speed = scale / forward.hypot(strafe).max(1.0);
        let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
        let flying_mount = ostrich.kind(host).is_some_and(|key| {
            let kind = key.id(host);
            super::manticore::is_pet(&kind) || super::wyvern::kind(&kind).is_some() || breed.is_some_and(super::wild_horse::Breed::flies)
        });
        if flying_mount && let Some(level) = ostrich.level(host) && let Some([x, y, z]) = ostrich.position(host) {
            let within_lift = level.line_of_sight(host, [x,y+0.05,z], [x,y-10.0,z]) == Some(false);
            let clear_above = level.line_of_sight(host, [x,y+1.45,z], [x,y+2.0,z]) == Some(true);
            if flags & 16 != 0 && within_lift && clear_above { vertical = 0.38; }
            else { vertical = vertical.max(-0.16); }
        } else if jump > 0.0 && flags & 16 != 0 && ostrich.on_ground(host) == Some(true) {
            vertical = jump;
        }
        ostrich.set_rotation(host, yaw, 0.0);
        ostrich.set_velocity(host, [
            (strafe * cos - forward * sin) * speed,
            vertical,
            (forward * cos + strafe * sin) * speed,
        ]);
    }
}
