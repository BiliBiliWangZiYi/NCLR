//! The part of WalksyLib's `ShieldStateDataTracker.java` the mod uses: whether a player is using
//! their shield, and `SHIELD_DISABLE`, which fires for a shield your own axe hit disabled.
//!
//! A client mod cannot read another player's item use on Horizon, so it is taken from what the
//! game asks of `get_arm_pose` while it draws that player: a player not drawn counts as not
//! blocking.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

use mod_api::{ClientHost, EntityRef, Hand, Identifier, UseAnimation};

const ATTACK_ENTRY_TTL_TICKS: u64 = 20;
const BLOCKING_TICKS: i32 = 3;
const USING_TICKS: i32 = 5;
const LOCAL_COOLDOWN_GRACE_TICKS: u32 = 2;
const SOUND_MATCH_RADIUS: f64 = 6.0;
/// A pose older than this is no longer what is on screen.
const POSE_FRESH_MILLIS: u64 = 250;

struct Attack {
    entity: EntityRef,
    blocking: bool,
    tick: u64,
}

#[derive(Default)]
struct Tracker {
    tick: u64,
    /// By entity id: how long the drawn player has used a shield, and when that was seen.
    using: HashMap<u32, (i32, u64)>,
    attacks: HashMap<u32, Attack>,
    pending: Option<(u32, u64)>,
    local_cooldown_ticks: u32,
    disabled: bool,
}

static TRACKER: LazyLock<Mutex<Tracker>> = LazyLock::new(Default::default);

fn tracker() -> MutexGuard<'static, Tracker> {
    TRACKER.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the game knows of a humanoid it is drawing (`isUsingShieldItem`).
pub fn seen(entity: u32, hand: Option<Hand>, animation: UseAnimation, ticks: i32, millis: u64) {
    let mut t = tracker();
    if hand.is_some() && animation == UseAnimation::Block {
        t.using.insert(entity, (ticks, millis));
    } else {
        t.using.remove(&entity);
    }
}

fn use_ticks(t: &Tracker, entity: u32, millis: u64) -> i32 {
    match t.using.get(&entity) {
        Some(&(ticks, at)) if millis.saturating_sub(at) <= POSE_FRESH_MILLIS => ticks,
        _ => 0,
    }
}

pub fn is_using_shield(host: &dyn ClientHost, entity: u32) -> bool {
    use_ticks(&tracker(), entity, host.millis()) >= USING_TICKS
}

/// `disablesShield`: the held weapon is an axe.
fn holds_axe(host: &dyn ClientHost) -> bool {
    let Some(stack) = host.local_held_stack(Hand::Main) else {
        return false;
    };
    host.registry_entry("item", &stack.item().id(host))
        .and_then(|entry| host.registry_entry_in_tag(&entry, "minecraft:axes"))
        == Some(true)
}

/// Only a held shield's cooldown can be read on a client.
fn local_shield_on_cooldown(host: &dyn ClientHost) -> bool {
    [Hand::Main, Hand::Off].into_iter().any(|hand| {
        host.local_held_stack(hand).is_some_and(|s| s.item().id(host) == "minecraft:shield")
            && host.local_held_cooldown_percent(hand).is_some_and(|p| p > 0.0)
    })
}

/// `handlePlayerAttack`.
pub fn on_attack(host: &dyn ClientHost, target: EntityRef) {
    if !holds_axe(host) {
        return;
    }
    let millis = host.millis();
    let mut t = tracker();
    let blocking = use_ticks(&t, target.id(), millis) >= BLOCKING_TICKS;
    let tick = t.tick;
    t.attacks.insert(target.id(), Attack { entity: target, blocking, tick });
}

/// `disable`: the event fires when the disabled player is one you just hit with an axe.
fn disable(t: &mut Tracker, entity: u32) {
    if t.attacks.contains_key(&entity) {
        t.disabled = true;
    }
}

/// `handleEntityStatus` with `SHIELD_DISABLE_STATUS`.
pub fn on_disable_status(host: &dyn ClientHost, entity: u32) {
    if host.local_player().is_some_and(|p| p.entity().id() == entity) {
        return;
    }
    disable(&mut tracker(), entity);
}

fn distance_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]) * (a[i] - b[i])).sum()
}

/// A shield break sound: it belongs to the nearest player you hit while they were blocking.
pub fn on_break_sound(host: &dyn ClientHost, at: [f64; 3]) {
    let Some(local) = host.local_player().and_then(|p| p.entity().position(host)) else {
        return;
    };
    let mut t = tracker();
    let nearest = t
        .attacks
        .iter()
        .filter_map(|(&id, a)| a.entity.position(host).map(|p| (id, a.blocking, distance_sq(p, at))))
        .filter(|&(_, blocking, d)| blocking && d <= SOUND_MATCH_RADIUS * SOUND_MATCH_RADIUS)
        .min_by(|a, b| a.2.total_cmp(&b.2));
    // `interceptLocalBreak`: your own shield breaking, or a late sound while it cools down.
    if t.local_cooldown_ticks > LOCAL_COOLDOWN_GRACE_TICKS {
        if let Some((id, ..)) = nearest {
            disable(&mut t, id);
        }
        return;
    }
    let Some((id, _, d)) = nearest else {
        return;
    };
    if d < distance_sq(local, at) {
        disable(&mut t, id);
    } else {
        let tick = t.tick;
        t.pending = Some((id, tick));
    }
}

/// One client tick; `true` when a shield you disabled was reported since the last one.
pub fn tick(host: &dyn ClientHost) -> bool {
    let cooling = local_shield_on_cooldown(host);
    let mut t = tracker();
    if host.local_player().is_none() {
        *t = Tracker::default();
        return false;
    }
    t.tick += 1;
    t.local_cooldown_ticks = if cooling { t.local_cooldown_ticks + 1 } else { 0 };
    if let Some((id, at)) = t.pending
        && t.tick > at
    {
        if !cooling {
            disable(&mut t, id);
        }
        t.pending = None;
    }
    let now = t.tick;
    let fired = std::mem::take(&mut t.disabled);
    t.attacks.retain(|_, a| now - a.tick <= ATTACK_ENTRY_TTL_TICKS);
    fired
}

/// `item.shield.break`'s network id in this world.
pub fn break_sound_id(host: &dyn ClientHost) -> Option<i32> {
    let registry = Identifier::parse("minecraft:sound_event").ok()?;
    let name = Identifier::parse("minecraft:item.shield.break").ok()?;
    host.registry_protocol_id(&registry, &name)
}

fn var_int(body: &[u8], at: &mut usize) -> Option<i32> {
    let mut out = 0u32;
    for shift in 0..5 {
        let byte = *body.get(*at)?;
        *at += 1;
        out |= u32::from(byte & 0x7F) << (7 * shift);
        if byte & 0x80 == 0 {
            return Some(out as i32);
        }
    }
    None
}

/// The position of a `ClientboundSoundPacket` body, when its sound is a shield breaking.
pub fn shield_break_position(body: &[u8], break_id: Option<i32>) -> Option<[f64; 3]> {
    let mut at = 0;
    let holder = var_int(body, &mut at)?;
    if holder == 0 {
        let len = var_int(body, &mut at)? as usize;
        let name = std::str::from_utf8(body.get(at..at.checked_add(len)?)?).ok()?;
        at += len;
        if !name.contains("shield.break") {
            return None;
        }
        if *body.get(at)? != 0 {
            at += 4;
        }
        at += 1;
    } else if Some(holder - 1) != break_id {
        return None;
    }
    let _source = var_int(body, &mut at)?;
    let mut read = || {
        let bytes: [u8; 4] = body.get(at..at + 4)?.try_into().ok()?;
        at += 4;
        Some(i32::from_be_bytes(bytes) as f64 / 8.0)
    };
    Some([read()?, read()?, read()?])
}
