// Crosshair Addons for Horizon: `FireworkRocketEntityMixin` reads each rocket boosting the local
// player, its `life` and its item's flight duration. No mod call gives a client either, so they are
// read from the game's own rockets at the end of the client tick.
fn crosshairaddons_boost_rockets(game: &Game<'_>) {
    let me = game.remote.as_ref().map(|r| u32::from_ne_bytes(r.entity_id.to_ne_bytes()));
    let mut boosting = ::std::vec::Vec::new();
    for r in game.rockets.iter() {
        // On a server the rocket names the player it follows; in your own world it is just
        // attached, and not a guest's.
        let mine = match me {
            Some(id) => r.attached_to == Some(id),
            None => r.attached && r.guest.is_none(),
        };
        if mine {
            boosting.push((r.life, horizon_gameplay::fireworks::fireworks_of(&r.item).0));
        }
    }
    mod_crosshairaddons::boost_rockets(boosting);
}
