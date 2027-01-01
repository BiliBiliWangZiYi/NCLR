use mod_api::{
    AttachmentType, EntityRef, Hand, Holder, HostSide, HostTransaction, HurtEnemyEvent, InteractionResult, ItemPart,
    ItemStack, LevelRef, ParticleKey, ParticleOptions, PlayerRef, RandomSource, Registrar, ServerHost,
    SoundSource, Tag, UseItemEvent, UseOnEvent,
};

use std::sync::OnceLock;

const ITEM: &str = "mocreatures_horizon:whip";
const SOUND: &str = "mocreatures_horizon:entity.generic.whip";
pub const HORSE_SPRINT_TICKS: i64 = 150;
pub const OSTRICH_SPRINT_TICKS: i64 = 200;
const RECOVERY_TICKS: i64 = 300;
static SPRINT: AttachmentType<i64> = AttachmentType {
    codec: None, ..super::wild_horse::timer("whip_sprint")
};

static PARTICLES: OnceLock<[ParticleKey; 2]> = OnceLock::new();

pub fn register(registrar: &mut dyn Registrar) {
    let _ = PARTICLES.set([registrar.particle_key("minecraft:smoke"), registrar.particle_key("minecraft:flame")]);
    let item = registrar.item_key(ITEM);
    registrar.item_part(item, Whip);
}

struct Whip;

#[mod_api::horizon_part]
impl ItemPart for Whip {
    fn use_item(&self, side: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return None; };
        let player = host.player(event.player).or_else(|| host.players().acting_player())?;
        mounted(host, player, event.hand, event.stack)
    }

    fn hurt_enemy(&self, host: &mut dyn ServerHost, event: &mut HurtEnemyEvent<'_>) {
        let Some(target) = u32::try_from(event.entity).ok().and_then(|id| host.entity(id)) else { return; };
        let Some(level) = target.level(host) else { return; };
        let pitch = level.with_random(host, |random| 2.0 / (random.next_float() * 0.4 + 0.8)).unwrap_or(2.0);
        let _ = target.play_sound(host, SOUND, 0.5, pitch);
    }

    fn use_on(&self, side: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return None; };
        let player = host.player(event.player).or_else(|| host.players().acting_player())?;
        if let Some(result) = mounted(host, player, event.hand, event.stack) {
            return Some(result);
        }
        let level = player.level(host)?;
        let [x, y, z] = event.pos;
        let state = level.block_state(host, event.pos)?;
        let air = host.block_state_id("minecraft:air")?;
        if event.face == [0, -1, 0] || state == air
            || level.block_state(host, [x, y + 1, z]) != Some(air)
            || host.block_in_tag(state.block(), "minecraft:standing_signs") == Some(true)
        {
            return None;
        }
        if player.has_item_cooldown(host, ITEM) == Some(true) {
            return Some(InteractionResult::Consume);
        }
        host.transaction(|host, _| {
            wear(host, player, event.hand, event.stack)?;
            player.set_item_cooldown(host, ITEM, 20).then_some(()).ok_or(())
        }).ok()?;

        let at = [f64::from(x) + 0.5, f64::from(y) + 1.0, f64::from(z) + 0.5];
        crack(host, level, at);
        impact_particles(host, level, at);
        command_pets(host, level, player);
        Some(InteractionResult::SuccessServer)
    }
}

fn mounted(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: &ItemStack) -> Option<InteractionResult> {
    if let Some(result) = super::elephant::start_charge(host, player, hand, stack) {
        return Some(result);
    }
    let body = player.entity().vehicle(host)?;
    let kind = body.kind(host)?.id(host);
    let horse = super::wild_horse::kind(&kind);
    if !(super::ostrich::is_ostrich(&kind) || horse.is_some())
        || host.living(body)?.owner(host) != Some(player.uuid())
    {
        return None;
    }
    if horse.is_some_and(super::wild_horse::Breed::is_nightmare) {
        return super::wild_horse::whip_effects::start_nightmare(host, player, body, hand, stack);
    }
    let level = body.level(host)?;
    let now = level.game_time(host)?;
    let key = Holder::Entity(body.id());
    if SPRINT.get_existing(host, key).ok().flatten().is_some_and(|start| now - start < RECOVERY_TICKS) {
        return Some(InteractionResult::Consume);
    }
    let at = body.position(host)?;
    host.transaction(|host, _| {
        wear(host, player, hand, stack)?;
        SPRINT.set(host, key, now).map_err(|_| ())
    }).ok()?;
    crack(host, level, at);
    Some(InteractionResult::SuccessServer)
}

pub fn sprint_pace(host: &mut dyn ServerHost, body: EntityRef, active_ticks: i64) -> f64 {
    let Some(now) = body.level(host).and_then(|level| level.game_time(host)) else { return 1.0; };
    let key = Holder::Entity(body.id());
    match SPRINT.get_existing(host, key).ok().flatten().map(|start| now - start) {
        Some(elapsed) if (0..active_ticks).contains(&elapsed) => 1.5,
        Some(elapsed) if (active_ticks..RECOVERY_TICKS).contains(&elapsed) => 0.5,
        Some(_) => { let _ = SPRINT.remove(host, key); 1.0 }
        None => 1.0,
    }
}

pub(super) fn wear(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: &ItemStack) -> Result<(), ()> {
    if player.is_creative(host) == Some(true) {
        return Ok(());
    }
    let limit = host.max_damage(stack.item()).ok_or(())?;
    let slot = if hand == Hand::Main { player.selected_slot(host).ok_or(())? as u32 } else { 40 };
    let mut worn = stack.clone();
    let damage = worn.damage().saturating_add(2);
    worn.set_damage(damage);
    player.set_inventory_slot(host, slot, (damage < limit).then_some(worn)).map_err(|_| ())
}

pub(super) fn crack(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3]) {
    let pitch = level.with_random(host, |random| 0.4 / (random.next_float() * 0.4 + 0.8)).unwrap_or(0.4);
    let _ = level.play_sound(host, SOUND, at, SoundSource::Players, 0.5, pitch);
}

fn impact_particles(host: &mut dyn ServerHost, level: LevelRef, [x, y, z]: [f64; 3]) {
    let Some(particles) = PARTICLES.get() else { return; };
    for key in particles {
        let options = ParticleOptions::simple(*key);
        for [dx, dy, dz] in [
            [0.0, 0.0, 0.0], [-0.27, 0.22, 0.0], [0.27, 0.22, 0.0],
            [0.0, 0.22, -0.27], [0.0, 0.22, 0.27],
        ] {
            let _ = level.send_particles(host, &options, None, [x + dx, y + dy, z + dz], [0.0; 3], 0.0, 1);
        }
    }
}

fn command_pets(host: &mut dyn ServerHost, level: LevelRef, player: PlayerRef) {
    let Some(at) = player.entity().position(host) else { return; };
    let Some(nearby) = level.entities_in(host, at.map(|v| v - 12.0), at.map(|v| v + 12.0)) else { return; };
    for body in nearby {
        let Some(kind) = body.kind(host).map(|kind| kind.id(host)) else { continue; };
        let wyvern = super::wyvern::kind(&kind).is_some();
        let big_cat = super::big_cat::kind(&kind).is_some();
        let ostrich = super::ostrich::is_ostrich(&kind);
        let can_sit = wyvern || super::kitty::kitty(&kind) || big_cat
            || super::wild_horse::kind(&kind).is_some() || super::pet_scorpion::index(&kind).is_some();
        if !can_sit && !ostrich { continue; }
        let Some(living) = host.living(body) else { continue; };
        if living.alive(host) != Some(true) { continue; }
        let owner = living.owner(host);
        if big_cat && owner.is_none() {
            super::big_cat::provoke(host, body, player);
            continue;
        }
        if owner != Some(player.uuid()) || body.is_vehicle(host) != Some(false)
            || body.vehicle(host).is_some() || (wyvern && !super::wyvern_roam::grounded(host, body, level))
        {
            continue;
        }
        if ostrich {
            super::ostrich::toggle_hiding(host, body);
            continue;
        }
        let sitting = body.nbt(host).is_some_and(|nbt| matches!(nbt.get(&"Sitting".into()), Some(Tag::Byte(1))));
        if body.merge_nbt(host, [("Sitting".into(), Tag::Byte(i8::from(!sitting)))].into())
            && let Some(mob) = host.mob(body)
        {
            let _ = mob.stop(host);
            let _ = mob.set_target(host, None);
        }
    }
}
