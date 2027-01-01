// `END_CLIENT_TICK`: `InputContext` needs nothing here; smoothing resets, the keys, the barrel
// roll timer, `MixinHooks`' jump state, the server config and the roll packet.
fn barrel_roll_end_tick(game: &mut Game<'_>) {
    let id = mod_do_a_barrel_roll::MOD_ID;
    let singleplayer = game.has_singleplayer_server();
    // `PlayerList.isOp`: a world's own host is one when it allows cheats.
    let operator = game.ui.registries.permission > 0;
    let fox = game.armor[1].as_ref().is_some_and(|s| {
        &*s.item == "minecraft:elytra"
            && s.custom_name().is_some_and(|n| n == "Arwing" || n == "Star Fox 64" || n.contains("Do a Barrel Roll"))
    });
    let (mut on_ground, mut fall_flying, mut under_water) = (false, false, false);
    let present = game.player.is_some();
    let title = game.title.is_some();
    if let Some(p) = game.player.as_ref() {
        on_ground = p.ground.on_ground;
        fall_flying = p.fall_flying;
        under_water = p.fluids.was_eye_in_water && p.fluids.was_touching_water;
    }
    let toggle = game.consume_click(id, "toggle_enabled");
    let thrust = game.consume_click(id, "toggle_thrust");
    let open = game.consume_click(id, "open_config");
    let time = game.world.game_time as i64;

    let mut state = mod_do_a_barrel_roll::state();
    // `PlayerEntityRendererMixin.modifyRoll`: the gliding model leans with the roll. Horizon's
    // renderer takes that lean from the angle between the look and the flight, so the flight the
    // model was just handed is turned by the roll.
    if let Some(m) = game.player_model.as_mut() {
        if m.extra.fall_flying && state.player.rolling {
            let turned = mod_do_a_barrel_roll::flight::turn_flight([m.velocity.x, m.velocity.z], state.player.roll);
            (m.velocity.x, m.velocity.z) = (turned[0], turned[1]);
        }
    }
    state.game_time = time;
    state.fox = state.config.enable_easter_eggs && fox;
    if !present {
        if title {
            state.disconnect();
        }
        return;
    }
    // A world of this game's own: its server is the handshake.
    state.connected(singleplayer, operator);
    if !state.is_fall_flying(fall_flying, under_water) {
        state.clear_smoothers();
    }
    if toggle {
        state.toggle_enabled();
    }
    if thrust {
        state.toggle_thrust();
    }
    if open {
        state.open_config = true;
    }
    if state.barrel_timer > 0 {
        state.barrel_timer -= 1;
    }
    if on_ground {
        state.second_jump = false;
        state.third_jump = false;
    }
    // `aiStep`'s tail.
    state.was_jumping = state.input_jump;
    state.send_roll();
}
