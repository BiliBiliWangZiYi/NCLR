// fakeNightVision: `FogRenderer.computeFogColor` as with the effect, which darkness takes back.
fn tm_fog_night_vision(value: f32, game: &Game<'_>) -> f32 {
    if mod_tweakermore::flags::on("fakeNightVision") && game.potions.effects.get("darkness").is_none() { 1.0 } else { value }
}
