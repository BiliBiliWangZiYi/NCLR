// The shadows of the mobs `render_living_pre` leaves out.
fn tw_mob_shadows(mut casters: Vec<(DVec3, f32, f32)>, game: &Game<'_>, alpha: f64) -> Vec<(DVec3, f32, f32)> {
    let hidden: Vec<DVec3> = horizon_client::shadows::mob_casters(
        game.mobs.iter().filter(|m| mod_tweakeroo_port::events::hides_mob(&m.kind.id, m.death_time) || mod_tweakeroo_port::selective::hides_entity([m.position.x, m.position.y, m.position.z])),
        alpha,
    )
    .map(|caster| caster.0)
    .collect();
    if !hidden.is_empty() {
        casters.retain(|caster| !hidden.contains(&caster.0));
    }
    casters
}
