// disableEntityRenderInterpolation: entities are drawn where this tick put them.
fn tm_entity_alpha(value: f64) -> f64 {
    if ::mod_tweakermore::flags::on("disableEntityRenderInterpolation") { 1.0 } else { value }
}
