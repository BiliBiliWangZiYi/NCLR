// `MixinLocalPlayer_common`: the crosshair passes over dying mobs.
fn tw_dead_target(value: Option<(usize, f64, [f64; 3])>, game: &Game<'_>) -> Option<(usize, f64, [f64; 3])> {
    let dying = value.is_some_and(|(i, _, _)| game.mobs[i].health <= 0.0);
    if !dying || !mod_tweakeroo_port::flags::disabled(mod_tweakeroo_port::options::dis::DEAD_MOB_TARGETING) {
        return value;
    }
    let (eye, dir) = game.aim()?;
    let parents = game.vehicle_parents();
    let mut alive = game.mobs.clone();
    alive.retain(|m| m.health > 0.0);
    let (i, distance, at) = pick_entity::pick_mob_within(
        &alive,
        eye,
        dir,
        game.entity_interaction_range(),
        [game.riding, game.remote_camera_id()],
        game.camera_root_vehicle(),
        &|id| parents.get(&id).copied(),
    )?;
    let id = alive[i].id;
    let index = game.mobs.iter().position(|m| m.id == id)?;
    Some((index, distance, at))
}
