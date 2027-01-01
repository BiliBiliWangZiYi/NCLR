// `FogRenderer.computeFogColor` reads the same `nightVisionScale`.
fn fog_night_vision(value: f32) -> f32 {
    if mod_bactromod::night_vision_hidden() { 0.0 } else { value }
}
