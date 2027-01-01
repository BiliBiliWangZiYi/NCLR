fn elytra_stop_tick(
    game: &mut Game<'_>,
    entity_collisions: Vec<horizon_core::geometry::Aabb>,
    pushed: Vec3,
    sprint_window: i32,
    was_gliding_before_hook: Option<bool>,
    original: impl FnOnce(&mut Game<'_>, Vec<horizon_core::geometry::Aabb>, Vec3, i32, Option<bool>) -> Result<()>,
) -> Result<()> {
    let mut should_stop = false;
    if !mod_elytra_stop::is_enabled() {
        let _ = mod_elytra_stop::swap_jump(false);
    } else {
        let loading = game
            .remote
            .as_ref()
            .is_some_and(|r| r.level_load.is_active());
        let playing = game.screen == Screen::Playing && !loading && !game.dialog_open();
        let jump_down = playing && game.keys.held(Action::Jump);
        let was_jump_down = mod_elytra_stop::swap_jump(jump_down);
        if jump_down && !was_jump_down && game.riding.is_none() {
            should_stop = game.player.as_ref().is_some_and(|p| {
                p.fall_flying && !p.flying && !p.fluids.was_touching_water && !p.is_in_lava()
            });
        }
    }

    let res = original(
        game,
        entity_collisions,
        pushed,
        sprint_window,
        was_gliding_before_hook,
    );

    if should_stop {
        let mut stopped = false;
        if let Some(player) = game.player.as_mut()
            && player.fall_flying
        {
            player.fall_flying = false;
            player.glide_ending = false;
            stopped = true;
        }
        if stopped {
            let id = game.remote.as_ref().map_or(0, |r| r.entity_id);
            game.send(S::PlayerCommand(play::PlayerCommand {
                id,
                action: 6,
                data: 0,
            }));
        }
    }
    res
}
