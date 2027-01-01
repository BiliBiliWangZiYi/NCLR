// Skeletons, zombies and pillagers (modded ones too) pick up dropped guns and shoot. Range and accuracy per family
// are in `Family::style`. Linked to: guns (bullets), lib (entity tick and death).

use super::*;
use crate::effects;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq)]
enum Family {
    Skeleton,
    Zombie,
    Pillager,
}

// How each family fights: range (blocks), aim error (degrees), whether it leads the target, stops to shoot, and
// the push backwards on each shot.
struct Style {
    range: f64,
    error: f64,
    leads: bool,
    holds: bool,
    kick: f64,
}

impl Family {
    fn style(self) -> Style {
        let (range, error, leads, holds, kick) = match self {
            Family::Skeleton => (64.0, 0.0, true, true, 0.9),
            Family::Zombie => (16.0, 10.0, false, false, 0.0),
            Family::Pillager => (40.0, 1.5, true, true, 0.0),
        };
        Style {
            range,
            error,
            leads,
            holds,
            kick,
        }
    }
}

// What the mod remembers of an armed mob.
struct State {
    // Ticks until the next shot, and rounds left before reloading.
    wait: i32,
    rounds: u8,
    // The aimed player and where the target was on the previous tick (to lead it).
    player: Option<u128>,
    last: Option<[f64; 3]>,
    // Whether the target was visible at the last check.
    sees: bool,
}

// Armed mobs, by entity number.
static ARMED: Mutex<BTreeMap<u32, State>> = Mutex::new(BTreeMap::new());
static CLOCK: AtomicU32 = AtomicU32::new(0);
// How often (ticks) a mob looks for a gun on the ground and for a new target.
const LOOK_EVERY: u32 = 10;
// Time to aim before the first shot.
const AIM_TICKS: i32 = 20;
const CLEAN_EVERY: u32 = 200;
// The line of sight is a raycast: checked every few ticks, not on every one.
const SIGHT_EVERY: u32 = 4;

pub fn tick(host: &mut dyn ServerHost) {
    let clock = CLOCK.fetch_add(1, AtomicOrdering::Relaxed);
    // Forget the armed mobs that died far away or were unloaded.
    if clock % CLEAN_EVERY == 0 {
        let ids: Vec<u32> = ARMED.guard().keys().copied().collect();
        for id in ids {
            if host.entity(id).is_none() {
                ARMED.guard().remove(&id);
            }
        }
    }
}

// By the game's tags (where mods usually add theirs) and, to be safe, by name.
fn family(host: &dyn ServerHost, kind: &str) -> Option<Family> {
    let name = kind.split_once(':').map_or(kind, |(_, path)| path);
    if ["horse", "nautilus", "camel"].iter().any(|not| name.contains(not)) {
        return None;
    }
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if host.entity_type_in_tag(kind, "minecraft:skeletons")
        || has(&["skeleton", "stray", "bogged", "parched"])
    {
        Some(Family::Skeleton)
    } else if host.entity_type_in_tag(kind, "minecraft:zombies")
        || has(&["zombie", "zombified", "husk", "drowned"])
    {
        Some(Family::Zombie)
    } else if has(&["pillager"]) {
        Some(Family::Pillager)
    } else {
        None
    }
}

pub fn entity_tick(host: &mut dyn ServerHost, event: &mut EntityTickPostEvent<'_>) {
    let id = event.entity;
    let slow = CLOCK.load(AtomicOrdering::Relaxed).wrapping_add(id) % LOOK_EVERY == 0;
    // Most entities leave here, without any query to the game.
    if !slow && !ARMED.guard().contains_key(&id) {
        return;
    }
    if event.kind == "minecraft:item" {
        if let Some(item) = host.entity(id) {
            mannequin::offer(host, item, event.dimension);
        }
        return;
    }
    let Some(family) = family(host, event.kind) else {
        return;
    };
    let Some(entity) = host.entity(id) else {
        return;
    };
    let Some(living) = host.living(entity) else {
        return;
    };
    let gun = match living.hand_item(host, Hand::Main) {
        Some(held) => match gun_for(host, &held) {
            Some(gun) => gun,
            // Already armed with something else: picks nothing up.
            None => {
                ARMED.guard().remove(&id);
                return;
            }
        },
        None => {
            ARMED.guard().remove(&id);
            if slow {
                pick_up(host, entity, living, event.dimension);
            }
            return;
        }
    };
    if family == Family::Pillager && (slow || !ARMED.guard().contains_key(&id)) {
        as_crossbow(host, entity, living, &gun, slow);
    }
    // The state leaves the map during the tick, so no game call runs with the map locked.
    let mut state = ARMED.guard().remove(&id).unwrap_or(State {
        wait: AIM_TICKS,
        rounds: gun.magazine,
        player: None,
        last: None,
        sees: false,
    });
    fight(host, entity, id, event.dimension, family, &gun, &mut state, slow);
    ARMED.guard().insert(id, state);
}

// Mark on the crossbow standing in for a gun: which gun it is, and the original item.
const DISGUISE: &str = "scguns_gun";
const ORIGINAL: &str = "scguns_original";

// Gun id of a disguised crossbow.
pub fn disguised_as(stack: &ItemStack) -> Option<Tag> {
    match crate::blueprint::stored_data(stack).get(&DISGUISE.into()) {
        Some(tag @ Tag::String(_)) => Some(tag.clone()),
        _ => None,
    }
}

// The game only stretches a Pillager's arms with a crossbow: it holds one, looking like the gun, and loses the
// behaviour of shooting arrows with it.
fn as_crossbow(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    living: LivingRef,
    gun: &Gun,
    slow: bool,
) {
    let Some(held) = living.hand_item(host, Hand::Main) else {
        return;
    };
    if disguised_as(&held).is_none() {
        if let Some(crossbow) = disguise(host, &held, gun) {
            let _ = living.set_equipment(host, EquipmentSlot::MainHand, Some(crossbow));
        }
    }
    // Checked from time to time: a mob loaded from disk gets the behaviour again.
    if !slow {
        return;
    }
    let Some(mob) = host.mob(entity) else {
        return;
    };
    for goal in mob.goals(host).unwrap_or_default() {
        if goal.id.to_ascii_lowercase().contains("crossbow") {
            let _ = mob.remove_goal(host, goal.id);
        }
    }
}

fn disguise(host: &dyn Host, held: &ItemStack, gun: &Gun) -> Option<ItemStack> {
    let mut data = Compound::new();
    data.insert(DISGUISE.into(), Tag::String(gun.id.as_str().into()));
    data.insert(ORIGINAL.into(), Tag::Compound(held.to_nbt(host)?));
    let mut patch = Compound::new();
    patch.insert(
        "minecraft:item_model".into(),
        Tag::String(gun.id.as_str().into()),
    );
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    let key = Identifier::parse("minecraft:crossbow").ok()?;
    let mut crossbow = ItemStack::of(host.item_key(&key)?);
    crossbow.apply_components(&patch).ok()?;
    Some(crossbow)
}

// The gun that drops back: the original, if the hand holds the disguised crossbow.
fn original(host: &dyn Host, held: ItemStack) -> ItemStack {
    match crate::blueprint::stored_data(&held).get(&ORIGINAL.into()) {
        Some(Tag::Compound(nbt)) => ItemStack::from_nbt(host, nbt).unwrap_or(held),
        _ => held,
    }
}

pub(super) fn pick_up(host: &mut dyn ServerHost, entity: EntityRef, living: LivingRef, dimension: &str) {
    let (Some(at), Some(level)) = (entity.position(host), host.level(dimension)) else {
        return;
    };
    let low = [at[0] - 1.5, at[1] - 0.5, at[2] - 1.5];
    let high = [at[0] + 1.5, at[1] + 2.0, at[2] + 1.5];
    for found in level.entities_in(host, low, high).unwrap_or_default() {
        let Some(item) = host.item_entity(found) else {
            continue;
        };
        // A freshly dropped gun cannot be picked up yet.
        if item.pickup_delay(host) != Some(0) {
            continue;
        }
        let Some(stack) = item.stack(host) else {
            continue;
        };
        if gun_for(host, &stack).is_none() {
            continue;
        }
        if !matches!(
            living.set_equipment(host, EquipmentSlot::MainHand, Some(stack)),
            Ok(true)
        ) {
            return;
        }
        let _ = found.discard(host);
        if let Some(mob) = host.mob(entity) {
            // So it does not despawn with the gun, nor swap it for something else on the ground.
            let _ = mob.set_persistence_required(host);
            let _ = mob.set_can_pick_up_loot(host, false);
        }
        return;
    }
}

fn fight(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    id: u32,
    dimension: &str,
    family: Family,
    gun: &Arc<Gun>,
    state: &mut State,
    slow: bool,
) {
    let style = family.style();
    state.wait = (state.wait - 1).max(0);
    let Some(mob) = host.mob(entity) else {
        return;
    };
    let (Some(eye), Some(level)) = (entity.eye_position(host), host.level(dimension)) else {
        return;
    };
    // The game only sees close by: the mod looks for the nearest visible player, up to the family's range.
    if slow {
        state.player = nearest_player(host, level, dimension, mob.living(), eye, style.range);
    }
    let found = state
        .player
        .and_then(|uuid| host.player(uuid))
        .map(|player| player.entity());
    let target = found.or_else(|| mob.target(host).map(|living| living.entity()));
    let Some(target) = target else {
        state.last = None;
        return;
    };
    let (Some(feet), Some(head)) = (target.position(host), target.eye_position(host)) else {
        state.last = None;
        return;
    };
    let center = [feet[0], (feet[1] + head[1]) / 2.0, feet[2]];
    let previous = state.last.replace(center);
    let away = distance(eye, center);
    // Always checked right before a shot, so no mob shoots through a wall it was not behind a moment ago.
    let tick = CLOCK.load(AtomicOrdering::Relaxed).wrapping_add(id);
    if away <= style.range && (state.wait == 0 || tick % SIGHT_EVERY == 0) {
        state.sees = mob.living().has_line_of_sight(host, target) == Some(true);
    }
    if away > style.range || !state.sees {
        state.wait = state.wait.max(AIM_TICKS / 2);
        return;
    }
    if let Some(living) = host.living(target) {
        let _ = mob.set_target(host, Some(living));
    }
    // The eyes, as the game itself looks: another point would make the head swing between the two.
    let _ = mob.look_at(host, head);
    if style.holds {
        let _ = mob.stop(host);
    }
    if state.wait > 0 {
        return;
    }

    // Lead the target: where it will be when the bullet arrives.
    let mut aim = center;
    if style.leads {
        if let Some(previous) = previous {
            let flight = away / gun.speed.max(0.1);
            aim = std::array::from_fn(|axis| {
                center[axis] + (center[axis] - previous[axis]).clamp(-1.0, 1.0) * flight
            });
        }
    }
    let start = [eye[0], eye[1] - 0.1, eye[2]];
    let mut look = normalize([aim[0] - start[0], aim[1] - start[1], aim[2] - start[2]]);
    if style.error > 0.0 {
        look = scatter(look, style.error);
    }
    fire(host, entity, id, dimension, level, gun, eye, look);
    if style.kick > 0.0 {
        let _ = entity.push(
            host,
            [-look[0] * style.kick, 0.25, -look[2] * style.kick],
        );
    }
    state.rounds = state.rounds.saturating_sub(1);
    if state.rounds == 0 {
        state.rounds = gun.magazine;
        state.wait = gun.reload;
    } else {
        state.wait = gun.rate.max(10);
    }
}

// A shot by a non-player: bullets, sound and particles.
#[allow(clippy::too_many_arguments)]
pub(super) fn fire(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    id: u32,
    dimension: &str,
    level: LevelRef,
    gun: &Arc<Gun>,
    eye: [f64; 3],
    look: [f64; 3],
) {
    let start = [eye[0], eye[1] - 0.1, eye[2]];
    let pos = std::array::from_fn(|axis| start[axis] + look[axis] * MUZZLE);
    let muzzle = muzzle_point(pos, look, gun.particles.muzzle);
    let Some(uuid) = entity.uuid(host) else {
        return;
    };
    let pellets = gun.pellets.clamp(1, MAX_PELLETS);
    let shot = SHOTS.fetch_add(1, AtomicOrdering::Relaxed);
    let round = ammo::for_mob(host, entity, gun);
    for _ in 0..pellets {
        let direction = if gun.spread > 0.0 {
            scatter(look, gun.spread)
        } else {
            look
        };
        BULLETS.guard().push(Bullet {
            owner: uuid,
            mob: Some(id),
            dimension: dimension.to_string(),
            gun: gun.clone(),
            origin: start,
            muzzle,
            at: start,
            velocity: direction.map(|value| value * gun.speed),
            age: 0,
            clock: None,
            stalled: 0,
            pierce: gun.pierce,
            passed: None,
            wet: false,
            ammo: round.clone(),
            shot,
            damage: (gun.damage / f64::from(pellets)) as f32,
        });
    }
    let (name, volume) = (gun.sounds.fire(), gun.sounds.fire_volume());
    cue(host, entity, name, volume, 1.0, effects::SHOT_RANGE, false);
    spawn_particles(host, level, None, gun, pos, look);
}

// The nearest Survival or Adventure player the mob can see.
// Players found by the last search (dimension, clock, center and who), shared by nearby mobs.
struct Seen {
    dimension: String,
    clock: u32,
    center: [f64; 3],
    players: Vec<u128>,
}

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
// How far from the center of the last search a mob still reuses it.
const SHARE: f64 = 32.0;

fn players_near(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dimension: &str,
    eye: [f64; 3],
    range: f64,
) -> Vec<u128> {
    let clock = CLOCK.load(AtomicOrdering::Relaxed);
    if let Some(seen) = SEEN.guard().as_ref() {
        if seen.dimension == dimension
            && clock.wrapping_sub(seen.clock) < LOOK_EVERY
            && distance(seen.center, eye) <= SHARE
        {
            return seen.players.clone();
        }
    }
    // The largest range plus slack, to serve neighbours of any family.
    let reach = range.max(64.0) + SHARE;
    let low = eye.map(|value| value - reach);
    let high = eye.map(|value| value + reach);
    let mut players = Vec::new();
    for entity in level.entities_in(host, low, high).unwrap_or_default() {
        if let Some(uuid) = entity.uuid(host) {
            if host.player(uuid).is_some() {
                players.push(uuid);
            }
        }
    }
    *SEEN.guard() = Some(Seen {
        dimension: dimension.to_string(),
        clock,
        center: eye,
        players: players.clone(),
    });
    players
}

// The nearest Survival or Adventure player the mob can see.
fn nearest_player(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dimension: &str,
    mob: LivingRef,
    eye: [f64; 3],
    range: f64,
) -> Option<u128> {
    let mut best: Option<(f64, u128)> = None;
    for uuid in players_near(host, level, dimension, eye, range) {
        let Some(player) = host.player(uuid) else {
            continue;
        };
        if player.has_infinite_materials(host) != Some(false) {
            continue;
        }
        let entity = player.entity();
        let Some(at) = entity.position(host) else {
            continue;
        };
        let away = distance(eye, at);
        if away <= range
            && best.is_none_or(|(nearest, _)| away < nearest)
            && mob.has_line_of_sight(host, entity) == Some(true)
        {
            best = Some((away, uuid));
        }
    }
    best.map(|(_, uuid)| uuid)
}

// On death, an armed mob always gives the gun back.
pub fn death(host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
    ARMED.guard().remove(&event.entity);
    if family(host, event.kind).is_none() && event.kind != mannequin::KIND {
        return Flow::Continue;
    }
    let Some(entity) = host.entity(event.entity) else {
        return Flow::Continue;
    };
    let Some(living) = host.living(entity) else {
        return Flow::Continue;
    };
    let Some(held) = living.hand_item(host, Hand::Main) else {
        return Flow::Continue;
    };
    if gun_for(host, &held).is_some() {
        // Take it out of the hand before dropping, so the game does not drop a second one.
        let _ = living.set_equipment(host, EquipmentSlot::MainHand, None);
        let gun = original(host, held);
        let _ = entity.spawn_at_location(host, gun, 0.5);
    }
    Flow::Continue
}
