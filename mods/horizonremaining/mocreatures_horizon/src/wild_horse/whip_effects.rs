use mod_api::{
    AttachmentType, BlockUpdateFlags, EntityRef, GameRuleValue, Hand, Holder, HostBlockStates, HostTransaction,
    InteractionResult, ItemStack, PlayerRef, RandomSource, ServerHost,
};

static NIGHTMARE_CHARGES: AttachmentType<i64> = AttachmentType {
    codec: None, ..super::timer("nightmare_fire_charges")
};
const WHIP: &str = "mocreatures_horizon:whip";

pub fn start_nightmare(
    host: &mut dyn ServerHost, player: PlayerRef, body: EntityRef, hand: Hand, stack: &ItemStack,
) -> Option<InteractionResult> {
    if player.has_item_cooldown(host, WHIP) == Some(true) { return Some(InteractionResult::Consume); }
    let level = body.level(host)?;
    let at = body.position(host)?;
    host.transaction(|host, _| {
        crate::whip::wear(host, player, hand, stack)?;
        player.set_item_cooldown(host, WHIP, 20).then_some(()).ok_or(())?;
        NIGHTMARE_CHARGES.set(host, Holder::Entity(body.id()), 100).map_err(|_| ())
    }).ok()?;
    crate::whip::crack(host, level, at);
    Some(InteractionResult::SuccessServer)
}

pub fn nightmare_tick(host: &mut dyn ServerHost, body: EntityRef, rider: EntityRef) {
    let key = Holder::Entity(body.id());
    let remaining = NIGHTMARE_CHARGES.get_existing(host, key).ok().flatten().unwrap_or_default();
    if remaining < 1 { return; }
    let Some(level) = body.level(host) else { return; };
    if level.with_random(host, |random| random.next_int_bound(2) == Ok(0)) != Some(true) { return; }

    if matches!(level.game_rule(host, "minecraft:mob_griefing"), Ok(Some(GameRuleValue::Bool(true))))
        && let Some(at) = body.position(host)
    {
        let pos = at.map(|n| n.floor() as i32);
        ignite(host, level, pos, rider);
    }
    if remaining == 1 {
        let _ = NIGHTMARE_CHARGES.remove(host, key);
    } else {
        let _ = NIGHTMARE_CHARGES.set(host, key, remaining - 1);
    }
}

fn ignite(host: &mut dyn ServerHost, level: mod_api::LevelRef, [x, y, z]: [i32; 3], rider: EntityRef) {
    let pos = [x, y, z];
    let Some(air) = host.block_state_id("minecraft:air") else { return; };
    let Some(fire) = host.block_state_id("minecraft:fire") else { return; };
    let current = level.block_state(host, pos);
    if current == Some(fire) {
        let _ = rider.set_remaining_fire_ticks(host, 0);
        return;
    }
    let solid_ground = level.block_state(host, [x, y-1, z])
        .is_some_and(|state| host.block_states().is_solid_render(state) == Some(true));
    if current != Some(air) || !solid_ground { return; }
    let Some(dimension) = level.dimension().id(host) else { return; };
    let Some(claims) = crate::ent::claimed_chunks(host, &dimension) else { return; };
    if claims.contains(&[x.div_euclid(16), z.div_euclid(16)]) { return; }

    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    if level.set_block(host, pos, fire, flags) == Ok(true) {
        let _ = rider.set_remaining_fire_ticks(host, 0);
    }
}

pub fn buckle(host: &mut dyn ServerHost, body: EntityRef) {
    let Some(level) = body.level(host) else { return; };
    let Some([x, _, z]) = body.position(host) else { return; };
    let Some([min, max]) = body.bounding_box(host) else { return; };
    let Some(targets) = level.entities_in(host, min.map(|n| n - 2.0), max.map(|n| n + 2.0)) else { return; };
    let mut hit = false;
    for target in targets {
        if target == body || host.mob(target).is_none() || target.vehicle(host) == Some(body) { continue; }
        let Some([tx, _, tz]) = target.position(host) else { continue; };
        let Some([vx, vy, vz]) = target.velocity(host) else { continue; };
        if target.hurt(host, "minecraft:mob_attack", 2.0, Some(body), Some(body)) != Some(true) { continue; }
        let [dx, dz] = [tx - x, tz - z];
        let speed = 0.6 / dx.hypot(dz).max(0.01);
        let _ = target.set_velocity(host, [vx * 0.5 + dx * speed, vy * 0.5 + 0.6, vz * 0.5 + dz * speed]);
        hit = true;
    }
    if hit { let _ = body.play_sound(host, "minecraft:entity.horse.angry", 1.0, 1.0); }
}
