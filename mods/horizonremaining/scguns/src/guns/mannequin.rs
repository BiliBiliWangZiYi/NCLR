// Test dummy: right click a `minecraft:mannequin` holding a gun (empty hand) to be shot; sneak to toggle repeat.
// Linked to: guns, guns/mobs (same firing code), lib.

use super::*;
use std::collections::BTreeMap;

pub(super) const KIND: &str = "minecraft:mannequin";
// Time between the click and the first shot, enough to raise a shield.
const AIM_TICKS: i32 = 30;
const RANGE: f64 = 48.0;

#[derive(Clone, Copy)]
struct State {
    wait: i32,
    rounds: u8,
    repeat: bool,
    // Where the target was on the previous tick, to lead someone running.
    last: Option<[f64; 3]>,
}

// Mannequins told to shoot, by entity number.
static ACTIVE: Mutex<BTreeMap<u32, State>> = Mutex::new(BTreeMap::new());

pub fn click(host: &mut dyn ServerHost, event: &mut EntityInteractSpecificEvent<'_>) -> Flow {
    if event.kind != KIND || event.stack.is_some() {
        return Flow::Continue;
    }
    let Ok(id) = u32::try_from(event.entity) else {
        return Flow::Continue;
    };
    let Some(entity) = host.entity(id) else {
        return Flow::Continue;
    };
    if held_gun(host, entity).is_none() {
        return Flow::Continue;
    }
    let sneaking = nearest(host, entity)
        .and_then(|player| player.is_secondary_use_active(host))
        == Some(true);
    let mut active = ACTIVE.guard();
    match active.get(&id).copied() {
        // The same click arrives once per hand.
        Some(state) if state.wait >= AIM_TICKS - 2 => {}
        Some(state) if state.repeat && sneaking => {
            active.remove(&id);
        }
        _ => {
            active.insert(
                id,
                State {
                    wait: AIM_TICKS,
                    rounds: u8::MAX,
                    repeat: sneaking,
                    last: None,
                },
            );
        }
    }
    Flow::Cancel
}

fn held_gun(host: &mut dyn ServerHost, entity: EntityRef) -> Option<Arc<Gun>> {
    let held = host.living(entity)?.hand_item(host, Hand::Main)?;
    gun_for(host, &held)
}

// An empty handed mannequin next to a dropped gun picks it up. Called from the item's tick, which surely fires.
pub(super) fn offer(host: &mut dyn ServerHost, item: EntityRef, dimension: &str) {
    let Some(dropped) = host.item_entity(item) else {
        return;
    };
    let Some(stack) = dropped.stack(host) else {
        return;
    };
    if gun_for(host, &stack).is_none() {
        return;
    }
    let (Some(at), Some(level)) = (item.position(host), host.level(dimension)) else {
        return;
    };
    let low = [at[0] - 1.5, at[1] - 2.0, at[2] - 1.5];
    let high = [at[0] + 1.5, at[1] + 0.5, at[2] + 1.5];
    for entity in level.entities_in(host, low, high).unwrap_or_default() {
        if entity.kind(host).map(|key| key.id(host)).as_deref() != Some(KIND) {
            continue;
        }
        let Some(living) = host.living(entity) else {
            continue;
        };
        if living.hand_item(host, Hand::Main).is_none() {
            mobs::pick_up(host, entity, living, dimension);
            return;
        }
    }
}

// The nearest player, in any game mode except spectator.
fn nearest(host: &mut dyn ServerHost, from: EntityRef) -> Option<PlayerRef> {
    let at = from.position(host)?;
    let level = from.level(host)?;
    let low = at.map(|value| value - RANGE);
    let high = at.map(|value| value + RANGE);
    let mut best: Option<(f64, PlayerRef)> = None;
    for entity in level.entities_in(host, low, high).unwrap_or_default() {
        let Some(player) = entity.uuid(host).and_then(|uuid| host.player(uuid)) else {
            continue;
        };
        if player.is_spectator(host) == Some(true) {
            continue;
        }
        let Some(there) = entity.position(host) else {
            continue;
        };
        let away = distance(at, there);
        if best.is_none_or(|(nearest, _)| away < nearest) {
            best = Some((away, player));
        }
    }
    best.map(|(_, player)| player)
}

pub fn tick(host: &mut dyn ServerHost) {
    let mut active = std::mem::take(&mut *ACTIVE.guard());
    active.retain(|&id, state| step(host, id, state));
    ACTIVE.guard().extend(active);
}

// One mannequin tick: aim at the player and shoot when the wait ends. Returns whether it goes on.
fn step(host: &mut dyn ServerHost, id: u32, state: &mut State) -> bool {
    let Some(entity) = host.entity(id) else {
        return false;
    };
    let Some(gun) = held_gun(host, entity) else {
        return false;
    };
    let Some(player) = nearest(host, entity) else {
        return state.repeat;
    };
    let target = player.entity();
    let (Some(eye), Some(feet), Some(head)) = (
        entity.eye_position(host),
        target.position(host),
        target.eye_position(host),
    ) else {
        return false;
    };
    let center = [feet[0], (feet[1] + head[1]) / 2.0, feet[2]];
    // Flawless aim: where the target will be when the bullet arrives.
    let flight = distance(eye, center) / gun.speed.max(0.1);
    let previous = state.last.replace(center).unwrap_or(center);
    let ahead: [f64; 3] = std::array::from_fn(|axis| {
        center[axis] + (center[axis] - previous[axis]).clamp(-1.0, 1.0) * flight
    });
    // Bullets leave slightly below the eyes.
    let aim = normalize([
        ahead[0] - eye[0],
        ahead[1] - (eye[1] - 0.1),
        ahead[2] - eye[2],
    ]);
    let yaw = (-aim[0]).atan2(aim[2]).to_degrees() as f32;
    let pitch = -aim[1].clamp(-1.0, 1.0).asin().to_degrees() as f32;
    let _ = entity.set_rotation(host, yaw, pitch);
    let _ = entity.set_head_yaw(host, yaw);
    state.wait -= 1;
    if state.wait > 0 {
        return true;
    }
    let Some(dimension) = player.dimension(host).map(|dimension| dimension.to_string()) else {
        return false;
    };
    let Some(level) = entity.level(host) else {
        return false;
    };
    mobs::fire(host, entity, id, &dimension, level, &gun, eye, aim);
    state.rounds = state.rounds.min(gun.magazine).saturating_sub(1);
    if state.rounds == 0 {
        state.rounds = gun.magazine;
        state.wait = gun.reload;
    } else {
        state.wait = gun.rate.max(10);
    }
    state.repeat
}
