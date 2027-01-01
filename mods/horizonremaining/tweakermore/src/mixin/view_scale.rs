// unlimitedEntityRenderDistance: `Entity.shouldRenderAtSqrDistance` holds at any distance.
fn tm_view_scale(value: f64) -> f64 {
    if mod_tweakermore::flags::on("unlimitedEntityRenderDistance") { 1.0e6 } else { value }
}
