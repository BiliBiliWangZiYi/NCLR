// fakeNightVision: `GameRenderer.nightVisionScale` is 1.
fn tm_night_vision(value: f32) -> f32 {
    if mod_tweakermore::flags::on("fakeNightVision") { 1.0 } else { value }
}
