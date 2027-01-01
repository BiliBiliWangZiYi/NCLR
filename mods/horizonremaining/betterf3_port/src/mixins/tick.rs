// What the mod asks of the game: `ModConfigScreen.init` opening the debug screen, the end of the
// slide-out, `hide_debug_crosshair`'s save and `DebugOptionMixin`'s automatic F3.
fn tick(game: &mut Game<'_>) {
    let asked = mod_betterf3_port::requests::take();
    if asked.show && !game.debug {
        game.set_debug_overlay(true);
    }
    if asked.tps_graph {
        game.debug_charts.fps = true;
    }
    if asked.ping_graph {
        game.debug_charts.network = true;
    }
    if asked.close {
        mod_betterf3_port::requests::set_closing_now(true);
        game.set_debug_overlay(false);
        mod_betterf3_port::requests::set_closing_now(false);
    }
    if asked.hide_crosshair {
        game.debug_entries.set_status("3d_crosshair", horizon_client::debug_entries::Status::Never);
        game.debug_entries.save();
    }
}
