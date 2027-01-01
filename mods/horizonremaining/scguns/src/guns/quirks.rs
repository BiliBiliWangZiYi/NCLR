// Per gun interactions: draw time, wet powder, recoil jump, point blank push, candles and campfires.
// Linked to: guns, guns/hud, guns/world, gun_types.

use super::*;

const PUTS_OUT: &str = "scguns:bullet_puts_out";
// Chance of a misfire when shooting in the rain.
const RAIN_MISFIRE: f64 = 0.15;
// Heavy guns push targets this close.
const POINT_BLANK: f64 = 3.0;
const PUSH: f64 = 0.9;
// Upward boost of a heavy gun fired downwards in the air.
const BOOST: f64 = 0.55;

// Per player: the selected slot and the game time it was selected.
static HELD: Mutex<BTreeMap<u128, (usize, i64)>> = Mutex::new(BTreeMap::new());
// (shot, target) pairs already pushed: once per shot, not per pellet.
static PUSHED: Mutex<Vec<(u64, u128)>> = Mutex::new(Vec::new());

fn now(host: &mut dyn ServerHost, player: PlayerRef) -> i64 {
    player
        .level(host)
        .and_then(|level| level.game_time(host))
        .unwrap_or(0)
}

// Records which slot the player has selected, and since when.
pub(super) fn held_slot(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(slot) = player.selected_slot(host) else {
        return;
    };
    let slot = slot as usize;
    let time = now(host, player);
    let mut held = HELD.guard();
    if held.get(&player.uuid()).is_none_or(|&(old, _)| old != slot) {
        held.insert(player.uuid(), (slot, time));
    }
}

// Whether the gun has been in hand long enough to fire (`draw` ticks; 0 for pistols: quick draw).
pub(super) fn draw_ready(host: &mut dyn ServerHost, player: PlayerRef, draw: i32) -> bool {
    held_slot(host, player);
    if draw <= 0 {
        return true;
    }
    let time = now(host, player);
    HELD.guard()
        .get(&player.uuid())
        .is_none_or(|&(_, since)| time - since >= i64::from(draw) || time < since)
}

// Wet powder: never under water, sometimes not in the rain. True when the shot fails.
pub(super) fn wet_powder(host: &mut dyn ServerHost, entity: EntityRef, eye: [f64; 3]) -> bool {
    if entity.is_under_water(host) == Some(true) {
        return true;
    }
    let pos = eye.map(|value| value.floor() as i32);
    let rain = entity
        .level(host)
        .and_then(|level| level.is_raining_at(host, pos))
        == Some(true);
    rain && random() < RAIN_MISFIRE
}

// Heavy gun fired mostly downwards while in the air: a small extra jump. Fall damage is untouched.
pub(super) fn jump_boost(host: &mut dyn ServerHost, entity: EntityRef, look: [f64; 3]) {
    if look[1] < -0.7 && entity.on_ground(host) == Some(false) {
        let _ = entity.push(host, [0.0, BOOST, 0.0]);
    }
}

// Heavy gun at point blank range: throws the target back.
pub(super) fn point_blank(
    host: &mut dyn ServerHost,
    victim: EntityRef,
    shot: u64,
    distance: f64,
    velocity: [f64; 3],
) {
    if distance > POINT_BLANK {
        return;
    }
    let Some(uuid) = victim.uuid(host) else {
        return;
    };
    {
        let mut pushed = PUSHED.guard();
        if pushed.contains(&(shot, uuid)) {
            return;
        }
        if pushed.len() >= 64 {
            pushed.remove(0);
        }
        pushed.push((shot, uuid));
    }
    let way = normalize([velocity[0], 0.0, velocity[2]]);
    let _ = victim.push(host, [way[0] * PUSH, 0.3, way[2] * PUSH]);
}

fn tagged(host: &dyn Host, level: LevelRef, pos: [i32; 3], tag: &str) -> bool {
    level
        .block(host, pos)
        .is_some_and(|key| host.block_in_tag(key, tag) == Some(true))
}

// A lit candle or campfire: the bullet must not break it, only put it out.
pub(super) fn is_lit_flame(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    tagged(host, level, pos, PUTS_OUT)
        && level.block_property(host, pos, "lit").as_deref() == Some("true")
}

pub(super) fn put_out(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    if !is_lit_flame(host, level, pos) || !host.set_block_property(pos, "lit", "false") {
        return false;
    }
    let at = pos.map(|value| f64::from(value) + 0.5);
    let _ = level.play_sound(
        host,
        "minecraft:block.fire.extinguish",
        at,
        SoundSource::Blocks,
        0.5,
        1.4,
    );
    true
}
