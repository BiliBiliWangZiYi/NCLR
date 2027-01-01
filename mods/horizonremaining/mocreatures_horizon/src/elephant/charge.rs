use mod_api::{
    AttachmentType, EntityRef, GameRuleValue, Hand, Holder, HostBlockStates, HostTransaction,
    InteractionResult, ItemStack, LevelRef, PlayerRef, RandomSource, ServerHost,
};

const ACTIVE: i64 = 150;
const RECOVERY: i64 = 300;

static CHARGE_START: AttachmentType<i64> = AttachmentType {
    namespace: "mocreatures_horizon", name: "elephant_charge_start", default: || 0,
    codec: None, copy_on_death: false, sync: false,
};

pub fn start(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: &ItemStack) -> Option<InteractionResult> {
    let body = player.entity().vehicle(host)?;
    let kind = body.kind(host)?.id(host);
    if !super::is_elephant(&kind) || host.living(body)?.owner(host) != Some(player.uuid()) {
        return None;
    }
    let now = body.level(host)?.game_time(host)?;
    let key = Holder::Entity(body.id());
    if CHARGE_START.get_existing(host, key).ok().flatten().is_some_and(|start| now - start < RECOVERY) {
        return Some(InteractionResult::Consume);
    }
    let level = body.level(host)?;
    let at = body.position(host)?;
    host.transaction(|host, _| {
        crate::whip::wear(host, player, hand, stack)?;
        CHARGE_START.set(host, key, now).map_err(|_| ())
    }).ok()?;
    crate::whip::crack(host, level, at);
    Some(InteractionResult::SuccessServer)
}

pub fn riding_pace(host: &mut dyn ServerHost, body: EntityRef, rider: EntityRef, yaw: f32, forward: f64) -> f64 {
    let Some(level) = body.level(host) else { return 1.0; };
    let Some(now) = level.game_time(host) else { return 1.0; };
    let key = Holder::Entity(body.id());
    let elapsed = CHARGE_START.get_existing(host, key).ok().flatten().map(|start| now - start);
    let Some([x, y, z]) = body.position(host) else { return 1.0; };
    if forward > 0.0 {
        if elapsed.is_some_and(|ticks| (0..ACTIVE).contains(&ticks))
            && level.with_random(host, |random| random.next_int_bound(15) == Ok(0)) == Some(true)
        {
            knock_back_mobs(host, level, body, [x, y, z]);
        }
        if (now + i64::from(body.id())) % 3 == 0 {
            clear(host, level, body, rider, [x, y, z], yaw);
        }
    }
    match elapsed {
        Some(0..ACTIVE) => 1.5,
        Some(ACTIVE..RECOVERY) => 0.5,
        Some(_) => { let _ = CHARGE_START.remove(host, key); 1.0 }
        None => 1.0,
    }
}

fn knock_back_mobs(host: &mut dyn ServerHost, level: LevelRef, body: EntityRef, at: [f64; 3]) {
    let targets = level.entities_in(host, at.map(|axis| axis - 3.0), at.map(|axis| axis + 3.0)).unwrap_or_default();
    for target in targets {
        if target == body || host.mob(target).is_none() { continue; }
        let Some([x, _, z]) = target.position(host) else { continue; };
        let [dx, dz] = [x - at[0], z - at[2]];
        let range = dx.hypot(dz);
        if range >= 3.0 || target.hurt(host, "minecraft:mob_attack", 2.0, Some(body), Some(body)) != Some(true) { continue; }
        let scale = 0.6 / range.max(0.1);
        let _ = target.set_velocity(host, [dx * scale, 0.28, dz * scale]);
    }
}

fn clear(host: &mut dyn ServerHost, level: LevelRef, body: EntityRef, rider: EntityRef, at: [f64; 3], yaw: f32) {
    let Some(strength) = super::tusks::strength(host, body) else { return; };
    if !matches!(level.game_rule(host, "minecraft:mob_griefing"), Ok(Some(GameRuleValue::Bool(true)))) { return; }
    let Some(player) = host.living(body).and_then(|living| living.owner(host)).and_then(|id| host.player(id))
        .filter(|player| player.entity() == rider) else { return; };
    let Some(kind) = body.kind(host).map(|key| key.id(host)) else { return; };
    let height = if kind.starts_with("mocreatures_horizon:mammoth_") { 3 } else { 2 };
    let [x, y, z] = at;
    let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
    let base = [(x - 2.0 * sin).floor() as i32, y.floor() as i32, (z + 2.0 * cos).floor() as i32];
    let air = host.block_state_id("minecraft:air");
    for offset in 0..height {
        let pos = [base[0], base[1] + offset, base[2]];
        let Some(state) = level.block_state(host, pos) else { continue; };
        if Some(state) == air || host.block_states().has_block_entity(state) != Some(false)
            || !host.block_states().destroy_speed(state).is_some_and(|hardness| (0.0..=strength as f32).contains(&hardness))
        {
            continue;
        }
        // Use the rider's normal break so claim and spawn protection hear the action.
        if player.destroy_block(host, pos, false)
            && level.with_random(host, |random| random.next_int_bound(3) == Ok(0)) == Some(true)
            && !super::tusks::wear(host, body)
        {
            break;
        }
    }
}
