// `MixinGameRenderer.nightVisionScale`: nothing from the effect. Conduit power is a different branch.
fn night_vision(value: f32, game: &Game<'_>) -> f32 {
    if mod_bactromod::night_vision_hidden() && game.potions.effects.get("night_vision").is_some() {
        0.0
    } else {
        value
    }
}
