//! The relics: what they do when used, held or carried.
use crate::util::*;
use mod_api::{
    self, AttributeModifier, AttributeOperation, ClientHost, ClipBlock, ClipFluid, EquipmentSlot, Hand, Host, HostBlockStates, HostSide,
    InteractionResult, ItemPart, ItemStack, LevelRef, LivingRef, ModifierLifetime, PlayerRef, ProjectileRef, Registrar, ServerHost,
    SoundSource, TooltipEvent, UseItemEvent,
};
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

const FROST_ARROW: &str = "papillon_end.frost";
const BLINK: f64 = 10.0;

/// The items with a line of lore, and its colour.
const LORE: [(&str, u32); 14] = [
    ("amber_honey", 0xFF55FF),
    ("builders_heart", 0xFF55FF),
    ("builders_scepter", 0xFF55FF),
    ("codex", 0xAA00AA),
    ("ember_heart", 0xFF55FF),
    ("frost_bow", 0xFF55FF),
    ("golden_chorus_fruit", 0xFF55FF),
    ("ray_feather", 0xFF55FF),
    ("runic_hammer", 0xFF55FF),
    ("solar_apple", 0xFF55FF),
    ("star_spyglass", 0xFF55FF),
    ("void_amulet", 0xFF55FF),
    ("void_blade", 0xAA00AA),
    ("void_pearl", 0x00AAAA),
];

struct Lore(&'static str, u32);
#[mod_api::horizon_part]
impl ItemPart for Lore {
    fn tooltip(&self, _: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        event.lines.push((mod_api::Text::translate(format!("item.papillon_end.{}.lore", self.0), vec![]), self.1));
    }
}

/// What a right click gives: whether the relic worked.
type Power = fn(&mut dyn ServerHost, &User) -> bool;
struct Relic {
    cooldown: i32,
    power: Power,
}
/// Who uses a relic, and where.
struct User {
    player: PlayerRef,
    living: LivingRef,
    level: LevelRef,
    hand: Hand,
    at: V3,
}
impl User {
    fn slot(&self) -> EquipmentSlot {
        if self.hand == Hand::Off { EquipmentSlot::OffHand } else { EquipmentSlot::MainHand }
    }
    fn wear(&self, host: &mut dyn ServerHost) {
        if self.player.has_infinite_materials(host) != Some(true) {
            self.living.hurt_and_break(host, self.slot(), 1);
        }
    }
    fn consume(&self, host: &mut dyn ServerHost) {
        if self.player.has_infinite_materials(host) != Some(true)
            && let Some(stack) = self.living.hand_item(host, self.hand)
        {
            let _ = self.living.set_hand_item(host, self.hand, stack.shrink(1));
        }
    }
}

#[mod_api::horizon_part]
impl ItemPart for Relic {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return Some(InteractionResult::Success) };
        let player = host.player(event.player)?;
        let group = host.item_cooldown_group(event.stack);
        if player.has_item_cooldown(host, &group) == Some(true) {
            return Some(InteractionResult::Fail);
        }
        let (living, level, at) = (living_of(host, player)?, player.level(host)?, player.entity().position(host)?);
        let user = User { player, living, level, hand: event.hand, at };
        if !(self.power)(host, &user) {
            return Some(InteractionResult::Fail);
        }
        player.set_item_cooldown(host, &group, self.cooldown);
        Some(InteractionResult::Success)
    }
}

pub fn register(registrar: &mut dyn Registrar) {
    for (name, color) in LORE {
        let key = registrar.item_key(&id(name));
        registrar.item_part(key, Lore(name, color));
    }
    let relics: [(&str, i32, Power); 7] = [
        ("ember_heart", 1200, ember_heart),
        ("star_spyglass", 300, star_spyglass),
        ("builders_scepter", 40, builders_scepter),
        ("builders_heart", 20, builders_heart),
        ("void_blade", 60, void_blade),
        ("void_pearl", 20, void_pearl),
        ("codex", 0, codex),
    ];
    for (name, cooldown, power) in relics {
        let key = registrar.item_key(&id(name));
        registrar.item_part(key, Relic { cooldown, power });
    }
}

fn ember_heart(host: &mut dyn ServerHost, user: &User) -> bool {
    give_effect(host, user.living, "fire_resistance", 3600, 0);
    give_effect(host, user.living, "strength", 600, 0);
    user.player.entity().clear_fire(host);
    particles(host, user.level, "flame", add(user.at, [0.0, 1.0, 0.0]), 30, [0.4, 0.8, 0.4], 0.05);
    sound(host, user.level, "entity.blaze.shoot", user.at, SoundSource::Players, 1.0, 0.7);
    true
}

fn star_spyglass(host: &mut dyn ServerHost, user: &User) -> bool {
    for enemy in enemies(host, user, 64.0) {
        give_effect(host, enemy, "glowing", 400, 0);
    }
    give_effect(host, user.living, "night_vision", 600, 0);
    particles(host, user.level, "end_rod", add(user.at, [0.0, 1.5, 0.0]), 40, [1.5, 1.0, 1.5], 0.05);
    sound(host, user.level, "block.amethyst_block.chime", user.at, SoundSource::Players, 1.5, 1.2);
    true
}

fn enemies(host: &dyn Host, user: &User, reach: f64) -> Vec<LivingRef> {
    let (min, max) = (user.at.map(|v| v - reach), user.at.map(|v| v + reach));
    let near = user.level.entities_in(host, min, max).unwrap_or_default();
    near.into_iter()
        .filter(|e| e.is_alive(host) == Some(true) && e.kind(host).is_some_and(|k| host.entity_type_is_enemy(&k.id(host))))
        .filter(|e| e.distance_to_sqr(host, user.at).is_some_and(|d| d <= reach * reach))
        .filter_map(|e| host.living(e))
        .collect()
}

/// Up to three homing shots, at the monsters nearest to where the player looks.
fn builders_scepter(host: &mut dyn ServerHost, user: &User) -> bool {
    let entity = user.player.entity();
    let (Some(eye), Some([yaw, pitch])) = (entity.eye_position(host), entity.rotation(host)) else { return false };
    let gaze = look(yaw, pitch);
    let mut targets: Vec<(f64, LivingRef)> = enemies(host, user, 32.0)
        .into_iter()
        .filter(|&e| user.living.has_line_of_sight(host, e.entity()) == Some(true))
        .filter_map(|e| Some((dot(unit(sub(e.entity().eye_position(host)?, eye)), gaze), e)))
        .filter(|(aim, _)| *aim > 0.6)
        .collect();
    targets.sort_by(|a, b| b.0.total_cmp(&a.0));
    if targets.is_empty() {
        return false;
    }
    for (_, target) in targets.into_iter().take(3) {
        shulker_bullet(host, user.level, entity, target.entity(), add(eye, gaze));
    }
    sound(host, user.level, "entity.shulker.shoot", user.at, SoundSource::Players, 1.5, 1.0);
    user.wear(host);
    true
}

fn builders_heart(host: &mut dyn ServerHost, user: &User) -> bool {
    let Ok(modifier) = mod_api::Identifier::parse(&id("builders_heart")) else { return false };
    let health = "minecraft:max_health";
    if user.living.attribute_modifiers(host, health).unwrap_or_default().iter().any(|m| m.id == modifier) {
        say(host, user.player, "heart_already", "gray");
        return false;
    }
    let modifier = AttributeModifier::new(modifier, 10.0, AttributeOperation::AddValue);
    if !user.living.add_attribute_modifier(host, health, modifier, ModifierLifetime::Permanent) {
        return false;
    }
    let full = user.living.max_health(host).unwrap_or(30.0);
    user.living.set_health(host, full);
    user.consume(host);
    particles(host, user.level, "heart", add(user.at, [0.0, 1.2, 0.0]), 20, [0.6, 0.6, 0.6], 0.1);
    sound(host, user.level, "item.totem.use", user.at, SoundSource::Players, 0.8, 1.2);
    say(host, user.player, "heart_used", "light_purple");
    true
}

/// How far to blink when a wall stands `free` blocks ahead: 0.8 short of it, `BLINK` at most.
fn blink_length(free: Option<f64>) -> f64 {
    free.map_or(BLINK, |wall| (wall - 0.8).clamp(0.0, BLINK))
}

fn void_blade(host: &mut dyn ServerHost, user: &User) -> bool {
    let entity = user.player.entity();
    let (Some(eye), Some([yaw, pitch])) = (entity.eye_position(host), entity.rotation(host)) else { return false };
    let gaze = look(yaw, pitch);
    // The feet and the head must both have a clear way, or a low wall would let the blink through.
    // Looking down, the feet stay on the ground: it is no wall for them.
    let level_gaze = [gaze[0], gaze[1].max(0.0), gaze[2]];
    let mut free = None::<f64>;
    for (from, gaze) in [(eye, gaze), (add(user.at, [0.0, 0.2, 0.0]), level_gaze)] {
        if let Some(hit) = user.level.clip(host, from, add(from, scale(gaze, BLINK)), ClipBlock::Collider, ClipFluid::None)
            && !hit.miss
        {
            let wall = len(sub(hit.location, from));
            free = Some(free.map_or(wall, |f| f.min(wall)));
        }
    }
    let height = eye[1] - user.at[1];
    let bottom = user.level.height(host).map_or(f64::MIN, |(min, _)| min as f64);
    let mut length = blink_length(free);
    let spot = loop {
        if length < 1.5 {
            return false;
        }
        let head = add(eye, scale(gaze, length));
        let feet = [head[0], (head[1] - height).max(user.at[1].min(head[1])), head[2]];
        let block = block_of(feet);
        if feet[1] >= bottom && open(host, user.level, block) && open(host, user.level, add_block(block, [0, 1, 0])) {
            break feet;
        }
        length -= 0.5;
    };
    particles(host, user.level, "reverse_portal", add(user.at, [0.0, 1.0, 0.0]), 40, [0.3, 0.8, 0.3], 0.1);
    entity.teleport_to(host, spot, None);
    entity.reset_fall_distance(host);
    particles(host, user.level, "portal", add(spot, [0.0, 1.0, 0.0]), 40, [0.3, 0.8, 0.3], 0.4);
    sound(host, user.level, "entity.enderman.teleport", spot, SoundSource::Players, 1.0, 1.3);
    user.wear(host);
    true
}
pub fn add_block(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Flying void pearls and who threw them.
static PEARLS: Mutex<Option<HashMap<u32, u128>>> = Mutex::new(None);

fn void_pearl(host: &mut dyn ServerHost, user: &User) -> bool {
    let entity = user.player.entity();
    let (Some(eye), Some([yaw, pitch])) = (entity.eye_position(host), entity.rotation(host)) else { return false };
    let velocity = thrown_velocity(host, user.level, look(yaw, pitch), 2.5, 0.5);
    let Some(pearl) = throw(host, user.level, "void_pearl", entity, sub(eye, [0.0, 0.1, 0.0]), velocity) else { return false };
    lock(&PEARLS).get_or_insert_default().insert(pearl.id(), user.player.uuid());
    sound(host, user.level, "entity.ender_pearl.throw", user.at, SoundSource::Players, 0.5, 0.6);
    user.consume(host);
    true
}
pub fn pearl_landed(host: &mut dyn ServerHost, level: LevelRef, pearl: u32, at: V3) {
    let Some(owner) = lock(&PEARLS).as_mut().and_then(|p| p.remove(&pearl)) else { return };
    let Some(player) = host.player(owner) else { return };
    let entity = player.entity();
    if entity.is_alive(host) != Some(true) || player.level(host).map(|l| l.dimension_id()) != Some(level.dimension_id()) {
        return;
    }
    if let Some(from) = entity.position(host) {
        particles(host, level, "reverse_portal", add(from, [0.0, 1.0, 0.0]), 30, [0.3, 0.8, 0.3], 0.1);
    }
    entity.teleport_to(host, at, None);
    entity.reset_fall_distance(host);
    particles(host, level, "portal", add(at, [0.0, 1.0, 0.0]), 40, [0.3, 0.8, 0.3], 0.4);
    sound(host, level, "entity.player.teleport", at, SoundSource::Players, 1.0, 1.2);
}
pub fn projectile_gone(projectile: u32) {
    if let Some(pearls) = lock(&PEARLS).as_mut() {
        pearls.remove(&projectile);
    }
}

fn codex(host: &mut dyn ServerHost, user: &User) -> bool {
    sound(host, user.level, "item.book.page_turn", user.at, SoundSource::Players, 1.0, 0.8);
    user.player.show_dialog_id(host, &id("codex"))
}

/// Marks the frost bow's arrows, so that they still freeze after a save.
pub fn bow_shot(host: &mut dyn ServerHost, player: u128, arrow: u32) {
    let (Some(player), Some(arrow)) = (host.player(player), host.entity(arrow)) else { return };
    if holds(host, player, "frost_bow") {
        arrow.add_tag(host, FROST_ARROW);
        ProjectileRef::new(arrow).set_base_damage(host, 3.0);
    }
}
pub fn arrow_hit(host: &mut dyn ServerHost, arrow: u32, victim: u32) {
    let frozen = host.entity(arrow).and_then(|a| a.tags(host)).is_some_and(|tags| tags.iter().any(|t| t == FROST_ARROW));
    if frozen && let Some(living) = host.entity(victim).and_then(|e| host.living(e)) {
        give_effect(host, living, "slowness", 80, 3);
        if let (Some(level), Some(at)) = (living.entity().level(host), living.entity().position(host)) {
            particles(host, level, "snowflake", add(at, [0.0, 1.0, 0.0]), 20, [0.4, 0.6, 0.4], 0.05);
        }
    }
}

pub fn holds(host: &dyn Host, player: PlayerRef, item: &str) -> bool {
    let Some(living) = living_of(host, player) else { return false };
    [Hand::Main, Hand::Off].into_iter().filter_map(|h| living.hand_item(host, h)).any(|s| is_item(host, &s, item))
}

/// The last safe ground of each player: its level and the block their feet were in.
type Spot = (&'static str, [i32; 3]);
static SAFE: Mutex<Option<HashMap<u128, Spot>>> = Mutex::new(None);
pub fn forget_player(player: u128) {
    if let Some(safe) = lock(&SAFE).as_mut() {
        safe.remove(&player);
    }
}

/// The powers of carried relics, once a tick for each player.
pub fn carried(host: &mut dyn ServerHost, player: PlayerRef) {
    let entity = player.entity();
    let (Some(level), Some(at)) = (player.level(host), entity.position(host)) else { return };
    let Some((bottom, _)) = level.height(host) else { return };
    let grounded = entity.on_ground(host) == Some(true);
    if grounded && at[1] > bottom as f64 {
        // Half a second apart is enough, and full blocks only: no edge, slab or crumbling spot.
        let feet = block_of(at);
        if entity.tick_count(host).is_some_and(|t| t % 10 == 0)
            && !open(host, level, add_block(feet, [0, -1, 0]))
            && open(host, level, feet)
        {
            lock(&SAFE).get_or_insert_default().insert(player.uuid(), (level.dimension_id(), feet));
        }
        return;
    }
    if !grounded && entity.velocity(host).is_some_and(|v| v[1] < -0.1) && holds(host, player, "ray_feather") {
        entity.reset_fall_distance(host);
        if entity.is_shift_key_down(host) == Some(true)
            && let Some(living) = living_of(host, player)
        {
            effect_with(host, living, "slow_falling", 10, 0, false);
        }
    }
    if at[1] < bottom as f64 - 10.0 && is_prey(host, player) {
        rescue(host, player, level);
    }
}

fn rescue(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef) {
    let slots = player.inventory_slots(host).unwrap_or_default();
    let Some((slot, amulet)) = slots.into_iter().find(|(_, s)| is_item(host, s, "void_amulet")) else { return };
    let safe = lock(&SAFE).as_ref().and_then(|s| s.get(&player.uuid()).copied()).filter(|(d, _)| *d == level.dimension_id());
    // The End's arrival platform always exists; the world's spawn is not in the End.
    let spot = safe.map(|(_, p)| p).unwrap_or(match level.dimension_id() {
        "minecraft:the_end" => [100, 50, 0],
        _ => level.respawn_data(host).map_or([0, 80, 0], |d| d.pos),
    });
    let (entity, to) = (player.entity(), add(centre(spot), [0.0, 0.5, 0.0]));
    entity.teleport_to(host, to, None);
    player.set_velocity(host, [0.0; 3]);
    entity.reset_fall_distance(host);
    if let Some(living) = living_of(host, player) {
        give_effect(host, living, "slow_falling", 200, 0);
    }
    particles(host, level, "reverse_portal", add(to, [0.0, 1.0, 0.0]), 60, [0.4, 0.8, 0.4], 0.2);
    sound(host, level, "item.totem.use", to, SoundSource::Players, 0.6, 1.4);
    let worn = worn(amulet, 8);
    if worn.is_none() {
        sound(host, level, "entity.item.break", to, SoundSource::Players, 1.0, 1.0);
    }
    let _ = player.set_inventory_slot(host, slot, worn);
}
/// `stack` with one use less, of `uses` in all; none when that was the last.
fn worn(mut stack: ItemStack, uses: u32) -> Option<ItemStack> {
    let damage = stack.damage() + 1;
    if damage >= uses {
        return None;
    }
    stack.set_damage(damage);
    Some(stack)
}

/// The eight blocks around `pos`, across the axis a player with this yaw and pitch looks along.
fn hammer_square(pos: [i32; 3], yaw: f32, pitch: f32) -> Vec<[i32; 3]> {
    let around = (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))).filter(|&c| c != (0, 0));
    let gaze = look(yaw, 0.0);
    around
        .map(|(a, b)| {
            let offset = if pitch.abs() > 50.0 {
                [a, 0, b]
            } else if gaze[0].abs() > gaze[2].abs() {
                [0, a, b]
            } else {
                [a, b, 0]
            };
            add_block(pos, offset)
        })
        .collect()
}
static HAMMERING: AtomicBool = AtomicBool::new(false);
pub fn hammer(host: &mut dyn ServerHost, pos: [i32; 3], state: mod_api::BlockState) {
    let Some(player) = host.acting_player() else { return };
    let entity = player.entity();
    let tool = living_of(host, player).and_then(|l| l.hand_item(host, Hand::Main));
    let (Some(tool), Some(level), Some([yaw, pitch])) = (tool, player.level(host), entity.rotation(host)) else { return };
    if entity.is_shift_key_down(host) != Some(false) || !is_item(host, &tool, "runic_hammer") {
        return;
    }
    if host.block_states().is_correct_tool_for_drops(state, &tool) != Some(true) || HAMMERING.swap(true, Ordering::Relaxed) {
        return;
    }
    for target in hammer_square(pos, yaw, pitch) {
        let Some(around) = level.block_state(host, target) else { continue };
        let states = host.block_states();
        let diggable = states.is_air(around) == Some(false)
            && states.destroy_speed(around).is_some_and(|h| (0.0..=50.0).contains(&h))
            && states.is_correct_tool_for_drops(around, &tool) == Some(true);
        if !diggable {
            continue;
        }
        player.destroy_block(host, target, false);
        let held = living_of(host, player).and_then(|l| l.hand_item(host, Hand::Main));
        if !held.is_some_and(|s| s.item() == tool.item()) {
            break;
        }
    }
    HAMMERING.store(false, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blade_stops_short_of_walls_and_never_past_ten_blocks() {
        assert_eq!(blink_length(None), 10.0);
        assert!((blink_length(Some(5.0)) - 4.2).abs() < 1e-9);
        assert_eq!(blink_length(Some(0.3)), 0.0);
    }

    #[test]
    fn the_hammer_digs_across_the_way_the_player_looks() {
        // Yaw 0 looks along z, so the square spans x and y; looking down it spans x and z.
        let south = hammer_square([0, 64, 0], 0.0, 0.0);
        assert_eq!(south.len(), 8);
        assert!(south.iter().all(|p| p[2] == 0) && south.contains(&[1, 65, 0]));
        assert!(hammer_square([0, 64, 0], 90.0, 0.0).iter().all(|p| p[0] == 0));
        assert!(hammer_square([0, 64, 0], 0.0, 80.0).iter().all(|p| p[1] == 64));
    }
}
