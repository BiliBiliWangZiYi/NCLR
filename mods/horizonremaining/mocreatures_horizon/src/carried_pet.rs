use mod_api::{EntityRef, PlayerInputEvent, ServerHost};

#[derive(Clone, Copy)]
struct Carried {
    pet: EntityRef,
    rider: EntityRef,
    released_sneak: bool,
}

// Player-carried pets follow the carrier pose on stock Horizon.
static CARRIED: std::sync::Mutex<Vec<Carried>> = std::sync::Mutex::new(Vec::new());

pub fn input(host: &mut dyn ServerHost, event: &PlayerInputEvent<'_>) {
    let Some(rider) = host.player(event.player).map(|player| player.entity()) else { return; };
    let pet = {
        let Ok(mut carried) = CARRIED.lock() else { return; };
        let Some(index) = carried.iter().position(|carry| carry.rider == rider) else { return; };
        if event.flags & 32 == 0 {
            carried[index].released_sneak = true;
            return;
        }
        if !carried[index].released_sneak { return; }
        carried.swap_remove(index).pet
    };
    let Some([x, y, z]) = rider.position(host) else { return; };
    let Some([yaw, _]) = rider.rotation(host) else { return; };
    let Some(level) = rider.level(host) else { return; };
    let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
    let at = [x - sin * 0.82, y + 0.10, z + cos * 0.82];
    if level.has_collisions(host, [at[0] - 0.22, at[1], at[2] - 0.22, at[0] + 0.22, at[1] + 0.52, at[2] + 0.22]) == Some(false) {
        let _ = pet.teleport_to(host, at, Some([yaw, 0.0]));
    }
}

pub fn leave(id: u32) {
    if let Ok(mut carried) = CARRIED.lock() {
        carried.retain(|carry| carry.pet.id() != id && carry.rider.id() != id);
    }
}

pub fn is_carried(pet: EntityRef) -> bool {
    CARRIED.lock().is_ok_and(|entries| entries.iter().any(|carry| carry.pet == pet))
}

pub fn tick(host: &mut dyn ServerHost, pet: EntityRef) -> bool {
    let carry = CARRIED.lock().ok().and_then(|entries| entries.iter().find(|carry| carry.pet == pet).copied());
    let Some(carry) = carry else { return false; };
    let Some(level) = pet.level(host) else { return false; };
    let rider = carry.rider;
    if rider.level(host) != Some(level) || host.living(rider).and_then(|living| living.alive(host)) != Some(true)
        || rider.spectator(host) == Some(true) {
        leave(pet.id());
        return false;
    }
    let Some([x, y, z]) = rider.position(host) else { return false; };
    let height = if rider.is_crouching(host) == Some(true) { 1.22 } else { 1.45 };
    let yaw = rider.rotation(host).unwrap_or_default()[0];
    let at = [x, y + height, z];
    let _ = pet.teleport_to(host, at, Some([yaw, 0.0]));
    let _ = pet.set_velocity(host, [0.0; 3]);
    true
}

pub fn begin(pet: EntityRef, rider: EntityRef, released_sneak: bool) -> bool {
    let Ok(mut carried) = CARRIED.lock() else { return false; };
    if carried.iter().any(|carry| carry.rider == rider || carry.pet == pet) {
        return false;
    }
    carried.push(Carried { pet, rider, released_sneak });
    true
}

pub fn carries(id: u32) -> bool {
    CARRIED.lock().is_ok_and(|entries| entries.iter().any(|carry| carry.pet.id() == id))
}