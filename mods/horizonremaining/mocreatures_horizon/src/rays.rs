use mod_api::{
    ActiveEffect, AttachmentType, BlockEntityDrawContext, EntityInteractEvent, EntityRef,
    EntityRenderState, GameMode, Holder, HostSide, InteractionResult, LevelRef, PlayerInputEvent,
    ServerHost,
};

pub const MANTA: &str = "mocreatures_horizon:manta_ray";
pub const STINGRAY: &str = "mocreatures_horizon:stingray";

static LAST_STING: AttachmentType<i64> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "aquatic_last_sting",
    default: || 0,
    codec: None,
    copy_on_death: false,
    sync: false,
};

pub fn sting(host: &mut dyn ServerHost, entity: EntityRef, level: LevelRef, pos: [f64; 3], time: i64) {
    if (time + i64::from(entity.id())) % 30 != 0 || level.difficulty(host) == Some("peaceful")
        || host.living(entity).and_then(|living| living.owner(host)).is_some() {
        return;
    }
    let key = Holder::Entity(entity.id());
    let last = LAST_STING.get_existing(host, key).ok().flatten();
    let Some(last) = last else {
        let _ = LAST_STING.set(host, key, time);
        return;
    };
    if time.saturating_sub(last) < 250 { return; }
    let Some(poison) = host.effect_key("minecraft:poison") else { return; };
    let Some(target) = level.online_players(host).unwrap_or_default().into_iter()
        .filter_map(|player| {
            if !matches!(player.game_mode(host), Some(GameMode::Survival | GameMode::Adventure)) {
                return None;
            }
            let target = player.entity();
            let at = target.position(host)?;
            if !super::fish::submerged(host, level, at) || target.vehicle(host).is_some() { return None; }
            let distance = target.distance_to_sqr(host, pos)?;
            (distance < 4.0).then_some((distance, target))
        }).min_by(|a,b| a.0.total_cmp(&b.0)).map(|(_, target)| target) else { return; };
    if host.living(target).is_some_and(|living| {
        living.add_effect(host, &ActiveEffect::new(poison, 120, 0, false, true, true))
    }) {
        let _ = LAST_STING.set(host, key, time);
    }
}

pub fn mount(side: &mut HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if event.kind != MANTA || event.stack.is_some() { return None; }
    let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
    let ray = host.entity(event.entity as u32)?;
    let rider = host.players().acting_player()?;
    let living = host.living(ray)?;
    if living.owner(&**host).is_some_and(|owner| owner != rider.uuid())
        || living.alive(&**host) != Some(true) || ray.is_in_water(&**host) != Some(true)
        || !ray.passengers(&**host)?.is_empty() {
        return Some(InteractionResult::Consume);
    }
    rider.entity().start_riding(&mut **host, ray, true).then_some(InteractionResult::SuccessServer)
}

pub fn input(host: &mut dyn ServerHost, event: &PlayerInputEvent<'_>) {
    if event.flags & 32 == 0 { return; }
    let Some(player) = host.player(event.player) else { return; };
    let rider = player.entity();
    if rider.vehicle(host).and_then(|entity| entity.kind(host))
        .is_some_and(|kind| kind.id(host) == MANTA) {
        let _ = rider.stop_riding(host);
    }
}

pub fn ray(state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext, color: u32, light: u32, manta: bool) {
    let Some(living) = &state.living else { return; };
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], -state.yaw, [0.0; 3]);
    let size = living.age_scale * if manta { 1.0 } else { 0.5 };
    draw.scale([size, size, size]);
    super::color_box(draw, [-0.20, 0.08, -0.31], [0.20, 0.24, 0.33], color);
    super::color_box(draw, [-0.18, 0.067, -0.25], [0.18, 0.091, 0.33], light);
    let wave = (state.age * 0.19).sin() * if manta { 26.0 } else { 31.0 };
    for side in [-1.0_f32, 1.0] {
        draw.push();
        draw.scale([side, 1.0, 1.0]);
        draw.rotate_about([0.0, 0.0, 1.0], wave, [0.14, 0.15, 0.0]);
        for step in 0..5 {
            let x = 0.14 + step as f32 * 0.112;
            let inset = step as f32 * 0.044;
            super::color_box(draw, [x, 0.133, -0.285 + inset], [x + 0.117, 0.173, 0.280 - inset], color);
            super::color_box(draw, [x, 0.122, -0.258 + inset], [x + 0.117, 0.135, 0.258 - inset], light);
        }
        if manta {
            super::color_box(draw, [0.13, 0.087, 0.279], [0.19, 0.193, 0.423], color);
        }
        draw.pop();
    }
    draw.rotate_about([0.0, 1.0, 0.0], (state.age * 0.21).sin() * 13.0, [0.0, 0.13, -0.29]);
    super::color_box(draw, [-0.030, 0.113, -0.76], [0.030, 0.152, -0.26], color);
    super::color_box(draw, [-0.013, 0.117, -0.97], [0.013, 0.138, -0.72], color);
    draw.pop();
}

pub fn jelly(state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext, tint: u32, pale: u32) {
    let Some(living) = &state.living else { return; };
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], -state.yaw, [0.0; 3]);
    let pulse = (state.age * 0.18).sin();
    draw.scale([(1.0 + pulse * 0.075) * living.age_scale, living.age_scale, (1.0 + pulse * 0.075) * living.age_scale]);
    let ambient = draw.light();
    let glow = ((8.5 + pulse * 1.5) as u32) << 12;
    if ambient & 0xf000 < glow { draw.set_light((ambient & !0xf000) | glow); }
    super::color_box(draw, [-0.21, 0.365, -0.21], [0.21, 0.486, 0.21], tint);
    super::color_box(draw, [-0.169, 0.476, -0.169], [0.169, 0.539, 0.169], pale);
    super::color_box(draw, [-0.118, 0.53, -0.118], [0.118, 0.57, 0.118], tint);
    draw.set_light(ambient);
    for x in [-0.14_f32, 0.0, 0.14] {
        for z in [-0.13_f32, 0.13] {
            let offset = (state.age * 0.16 + x * 15.0 + z * 9.0).sin() * 8.0;
            draw.push();
            draw.rotate_about([1.0, 0.0, 0.0], offset, [x, 0.39, z]);
            super::color_box(draw, [x - 0.012, 0.145 + pulse * 0.015, z - 0.012],
                [x + 0.012, 0.39, z + 0.012], pale);
            draw.pop();
        }
    }
    draw.pop();
}
