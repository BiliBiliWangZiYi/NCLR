// `PlayerEntityMixin.baseTick` and `CameraMixin.tick`, before the player moves.
fn barrel_roll_player_tick(game: &mut Game<'_>) {
    let Some(p) = game.player.as_ref() else { return };
    let (fall_flying, under_water) = (p.fall_flying, p.fluids.was_eye_in_water && p.fluids.was_touching_water);
    mod_do_a_barrel_roll::state().player_tick(fall_flying, under_water);
}
