// disableHorizonShadingRendering: the void is too far down to darken the fog's colour.
fn tm_fog_min_y(value: i32) -> i32 {
    if mod_tweakermore::flags::on("disableHorizonShadingRendering") { -1_000_000 } else { value }
}
