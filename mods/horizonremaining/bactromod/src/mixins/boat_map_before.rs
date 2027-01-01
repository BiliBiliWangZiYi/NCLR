// `MixinFirstPersonHandsAndItems`: what the hands show before the tick, for the rowing case.
fn boat_map_before(game: &Game<'_>) {
    if mod_bactromod::map_stays_in_boat() && game.hands_busy() {
        mod_bactromod::keep_hands([game.visible_hands[0].clone(), game.visible_hands[1].clone()]);
    }
}
