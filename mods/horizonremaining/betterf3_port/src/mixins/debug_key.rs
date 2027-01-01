// `KeyboardMixin.processF3`: F3+M opens BetterF3's screen, F3+F cycles the render distance
// (Ctrl: simulation distance; Shift: downwards).
fn debug_key(game: &mut Game<'_>, key: KeyCode, action: KeyAction) -> ::core::ops::ControlFlow<bool> {
    if action == KeyAction::Release || !game.debug_keys.modifier_down || !matches!(key, KeyCode::KeyM | KeyCode::KeyF) {
        return ::core::ops::ControlFlow::Continue(());
    }
    // The key was used with F3, so releasing F3 does not toggle the overlay.
    game.debug_keys.used_debug_key_as_modifier = true;
    if key == KeyCode::KeyM {
        game.native_mod_screen = Some(mod_betterf3_port::MOD_ID.to_owned());
        game.native_replaced_screen = None;
        game.set_screen(Screen::Mod);
        if game.screen != Screen::Mod {
            game.native_mod_screen = None;
        }
    } else {
        let step = if game.physical_keys.contains(&KeyCode::ShiftLeft) || game.physical_keys.contains(&KeyCode::ShiftRight) {
            -1
        } else {
            1
        };
        let control = game.physical_keys.contains(&KeyCode::ControlLeft) || game.physical_keys.contains(&KeyCode::ControlRight);
        let message = if control {
            game.settings.simulation_distance = (game.settings.simulation_distance + step).clamp(5, 32);
            format!("Simulation Distance: {}", game.settings.simulation_distance)
        } else {
            game.settings.render_distance = (game.settings.render_distance + step).clamp(2, 32);
            format!("Render Distance: {}", game.settings.render_distance)
        };
        game.settings.save(&Game::options_path());
        game.apply_settings();
        game.debug_feedback(Text::literal(message));
    }
    ::core::ops::ControlFlow::Break(true)
}
