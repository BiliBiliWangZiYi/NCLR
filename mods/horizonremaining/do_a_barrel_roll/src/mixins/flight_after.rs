// The glider a refused start took off goes back on.
fn barrel_roll_flight_after(game: &mut Game<'_>) {
    let mut state = mod_do_a_barrel_roll::state();
    if std::mem::take(&mut state.glider_off) {
        if let Some(p) = game.player.as_mut() {
            p.glider = true;
        }
    }
}
