//! Small shared helpers: vectors, targets, effects, sounds and projectiles.
use mod_api::{
    ActiveEffect, Compound, EntityRef, Host, Identifier, ItemKey, ItemStack, LegacyRandom, LevelRef, LivingRef, ParticleKey,
    ParticleOptions, PlayerRef, RandomSource, Registrar, ServerHost, SoundSource, SpawnReason, Tag, Text,
};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

pub type V3 = [f64; 3];

/// `papillon_end:` before a short name; a name with a namespace stays as it is.
pub fn id(name: &str) -> String {
    if name.contains(':') { name.to_owned() } else { format!("papillon_end:{name}") }
}
/// The mod's own short name of a `papillon_end:` id.
pub fn ours(kind: &str) -> Option<&str> {
    kind.strip_prefix("papillon_end:")
}
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale(a: V3, k: f64) -> V3 {
    a.map(|v| v * k)
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}
/// The direction of `a`, or +x when it has none.
pub fn unit(a: V3) -> V3 {
    let l = len(a);
    if l < 1e-4 { [1.0, 0.0, 0.0] } else { scale(a, 1.0 / l) }
}
pub fn flat(a: V3) -> V3 {
    [a[0], 0.0, a[2]]
}
pub fn block_of(a: V3) -> [i32; 3] {
    a.map(|v| v.floor() as i32)
}
pub fn centre(p: [i32; 3]) -> V3 {
    [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5]
}
/// Where a yaw and a pitch look.
pub fn look(yaw: f32, pitch: f32) -> V3 {
    let (yaw, pitch) = ((yaw as f64).to_radians(), (pitch as f64).to_radians());
    [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
}
/// The yaw and the pitch that look along `v`.
pub fn angles(v: V3) -> [f32; 2] {
    [(v[2].atan2(v[0]).to_degrees() - 90.0) as f32, (-v[1].atan2(v[0].hypot(v[2])).to_degrees()) as f32]
}
/// The step towards `delta`'s end, at most `speed` long.
pub fn step(delta: V3, speed: f64) -> V3 {
    let distance = len(delta);
    if distance < 0.05 { [0.0; 3] } else { scale(delta, speed.min(distance) / distance) }
}

const PARTICLES: [&str; 17] = [
    "reverse_portal",
    "portal",
    "smoke",
    "large_smoke",
    "end_rod",
    "explosion",
    "explosion_emitter",
    "enchanted_hit",
    "sweep_attack",
    "sonic_boom",
    "flame",
    "small_flame",
    "lava",
    "heart",
    "glow",
    "snowflake",
    "poof",
];
static KEYS: OnceLock<HashMap<&'static str, ParticleKey>> = OnceLock::new();
pub fn register(registrar: &mut dyn Registrar) {
    let keys = PARTICLES.iter().map(|&name| (name, registrar.particle_key(&format!("minecraft:{name}")))).collect();
    let _ = KEYS.set(keys);
}
pub fn particle(name: &str) -> Option<ParticleOptions> {
    KEYS.get()?.get(name).copied().map(ParticleOptions::simple)
}
pub fn particles(host: &mut dyn ServerHost, level: LevelRef, name: &str, at: V3, count: i32, spread: V3, speed: f64) {
    if let Some(options) = particle(name) {
        level.send_particles(host, &options, None, at, spread, speed, count);
    }
}

pub fn draw<T>(host: &mut dyn ServerHost, level: LevelRef, f: impl FnOnce(&mut LegacyRandom) -> T) -> Option<T> {
    level.with_random(host, f)
}
/// 0 to 1, without 1.
pub fn chance(host: &mut dyn ServerHost, level: LevelRef) -> f64 {
    draw(host, level, |r| r.next_double()).unwrap_or(0.5)
}
/// A whole number from `low` to `high`, both included.
pub fn between(host: &mut dyn ServerHost, level: LevelRef, low: i32, high: i32) -> i32 {
    low + (chance(host, level) * (high - low + 1) as f64) as i32
}
pub fn pick<T: Copy>(host: &mut dyn ServerHost, level: LevelRef, from: &[T]) -> Option<T> {
    let last = from.len().checked_sub(1)?;
    from.get(between(host, level, 0, last as i32) as usize).copied()
}

pub fn give_effect(host: &mut dyn ServerHost, living: LivingRef, effect: &str, ticks: i32, amplifier: i32) {
    effect_with(host, living, effect, ticks, amplifier, true);
}
pub fn effect_with(host: &mut dyn ServerHost, living: LivingRef, effect: &str, ticks: i32, amplifier: i32, visible: bool) {
    if let Some(key) = host.effect_key(&format!("minecraft:{effect}")) {
        living.add_effect(host, &ActiveEffect::new(key, ticks, amplifier, false, visible, visible));
    }
}
pub fn sound(host: &mut dyn ServerHost, level: LevelRef, name: &str, at: V3, source: SoundSource, volume: f32, pitch: f32) {
    level.play_sound(host, &if name.starts_with("boss.") { id(name) } else { format!("minecraft:{name}") }, at, source, volume, pitch);
}
pub fn hostile_sound(host: &mut dyn ServerHost, level: LevelRef, name: &str, at: V3, volume: f32, pitch: f32) {
    sound(host, level, name, at, SoundSource::Hostile, volume, pitch);
}

/// A player that monsters may hunt.
pub fn is_prey(host: &dyn Host, player: PlayerRef) -> bool {
    player.entity().is_alive(host) == Some(true) && player.is_creative(host) == Some(false) && player.is_spectator(host) == Some(false)
}
pub fn players_near(host: &dyn Host, level: LevelRef, at: V3, radius: f64) -> Vec<PlayerRef> {
    let mut players = level.online_players(host).unwrap_or_default();
    players.retain(|p| p.entity().distance_to_sqr(host, at).is_some_and(|d| d < radius * radius));
    players
}
pub fn prey_near(host: &dyn Host, level: LevelRef, at: V3, radius: f64) -> Vec<PlayerRef> {
    let mut players = players_near(host, level, at, radius);
    players.retain(|&p| is_prey(host, p));
    players
}
pub fn living_of(host: &dyn Host, player: PlayerRef) -> Option<LivingRef> {
    host.living(player.entity())
}
/// Throws a player away from `from`, `out` blocks a tick sideways and `up` upwards.
pub fn shove(host: &mut dyn ServerHost, player: PlayerRef, from: V3, out: f64, up: f64) {
    if let Some(at) = player.entity().position(host) {
        let away = scale(unit(flat(sub(at, from))), out);
        player.entity().push(host, [away[0], up, away[2]]);
    }
}
pub fn strike(host: &mut dyn ServerHost, attacker: EntityRef, victim: EntityRef, amount: f32) -> bool {
    victim.hurt(host, "minecraft:mob_attack", amount, Some(attacker), Some(attacker)).unwrap_or(false)
}

pub fn colored(key: &str, color: &str, bold: bool) -> Text {
    let mut text = Text::translate(key, vec![]);
    text.style.color = Some(color.into());
    text.style.bold = bold.then_some(true);
    text
}
pub fn message(name: &str, color: &str) -> Text {
    colored(&format!("message.papillon_end.{name}"), color, false)
}
pub fn say(host: &mut dyn ServerHost, player: PlayerRef, name: &str, color: &str) {
    let _ = player.action_bar(host, message(name, color));
}

pub fn doubles(v: V3) -> Tag {
    Tag::List(v.iter().map(|d| Tag::Double(d.to_bits())).collect())
}
fn uuid_tag(uuid: u128) -> Tag {
    Tag::IntArray((0..4).rev().map(|i| (uuid >> (32 * i)) as u32 as i32).collect())
}
pub fn compound(entries: impl IntoIterator<Item = (&'static str, Tag)>) -> Compound {
    entries.into_iter().map(|(k, v)| (k.into(), v)).collect()
}

/// Shoots a vanilla dragon fireball along `direction`.
pub fn dragon_fireball(host: &mut dyn ServerHost, level: LevelRef, owner: EntityRef, from: V3, direction: V3) {
    let mut nbt = compound([("Motion", doubles(scale(direction, 0.1))), ("acceleration_power", Tag::Double(0.1f64.to_bits()))]);
    if let Some(uuid) = owner.uuid(host) {
        nbt.insert("Owner".into(), uuid_tag(uuid));
    }
    host.summon(level.dimension_id(), "minecraft:dragon_fireball", from, nbt);
}
/// A shulker's homing bullet from `owner` after `target`.
pub fn shulker_bullet(host: &mut dyn ServerHost, level: LevelRef, owner: EntityRef, target: EntityRef, from: V3) {
    let (Some(shooter), Some(prey)) = (owner.uuid(host), target.uuid(host)) else { return };
    let nbt = compound([("Owner", uuid_tag(shooter)), ("Target", uuid_tag(prey)), ("Steps", Tag::Int(1)), ("Dir", Tag::Int(1))]);
    host.summon(level.dimension_id(), "minecraft:shulker_bullet", from, nbt);
}
/// Vanilla `Projectile.shoot`: `speed` along `aim`, with its triangular spread.
pub fn thrown_velocity(host: &mut dyn ServerHost, level: LevelRef, aim: V3, speed: f64, inaccuracy: f64) -> V3 {
    let spread = 0.0172275 * inaccuracy;
    let wobble = draw(host, level, |r| std::array::from_fn(|_| spread * (r.next_double() - r.next_double()))).unwrap_or([0.0; 3]);
    scale(add(unit(aim), wobble), speed)
}
/// One of the mod's thrown items, `kind` being both the item and its entity.
pub fn throw(host: &mut dyn ServerHost, level: LevelRef, kind: &str, owner: EntityRef, from: V3, velocity: V3) -> Option<EntityRef> {
    // `spawn_entity` makes no thrown items yet.
    let item = compound([("id", Tag::String(id(kind).as_str().into())), ("count", Tag::Int(1))]);
    let mut nbt = compound([("Motion", Tag::List(velocity.map(|v| Tag::Double(v.to_bits())).to_vec())), ("Item", Tag::Compound(item))]);
    if let Some(owner) = owner.uuid(host) {
        nbt.insert("Owner".into(), uuid_tag(owner));
    }
    let thrown = host.summon(level.dimension_id(), &id(kind), from, nbt)?;
    host.entity(thrown)
}
pub fn crystal_shard(host: &mut dyn ServerHost, level: LevelRef, owner: EntityRef, from: V3, aim: V3, speed: f64, inaccuracy: f64) {
    let velocity = thrown_velocity(host, level, aim, speed, inaccuracy);
    throw(host, level, "crystal_shard", owner, from, velocity);
}
pub fn spawn(host: &mut dyn ServerHost, level: LevelRef, kind: &str, at: V3) -> Option<EntityRef> {
    level.spawn_mob(host, &id(kind), at, SpawnReason::MobSummoned)
}

pub fn item_key(host: &dyn Host, item: &str) -> Option<ItemKey> {
    host.item_key(&Identifier::parse(item).ok()?)
}
pub fn stack(host: &dyn Host, item: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(item_key(host, item)?, count)
}
pub fn is_item(host: &dyn Host, stack: &ItemStack, name: &str) -> bool {
    item_key(host, &id(name)) == Some(stack.item())
}
/// Whether the block at `pos` lets a body through.
pub fn open(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let [x, y, z] = pos.map(f64::from);
    level.has_collisions(host, [x + 0.01, y + 0.01, z + 0.01, x + 0.99, y + 0.99, z + 0.99]) == Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaw_and_pitch_match_the_direction_they_come_from() {
        // Minecraft: yaw 0 looks south (+z), 90 looks west (-x), pitch 90 looks down.
        for (angle, expected) in [([0.0, 0.0], [0.0, 0.0, 1.0]), ([90.0, 0.0], [-1.0, 0.0, 0.0]), ([0.0, 90.0], [0.0, -1.0, 0.0])] {
            let v = look(angle[0], angle[1]);
            assert!(len(sub(v, expected)) < 1e-6, "{v:?}");
        }
        let [yaw, pitch] = angles([-3.0, 3.0, 0.0]);
        assert!((yaw - 90.0).abs() < 1e-4 && (pitch + 45.0).abs() < 1e-4);
    }

    #[test]
    fn a_step_never_overshoots_its_goal() {
        assert_eq!(step([0.0, 2.0, 0.0], 5.0), [0.0, 2.0, 0.0]);
        assert_eq!(step([0.0, 2.0, 0.0], 0.5), [0.0, 0.5, 0.0]);
        assert_eq!(step([0.0; 3], 1.0), [0.0; 3]);
    }

    #[test]
    fn owners_are_written_as_vanilla_writes_uuids() {
        assert_eq!(uuid_tag(0x00000001_00000002_00000003_ffffffff), Tag::IntArray(vec![1, 2, 3, -1]));
    }
}
