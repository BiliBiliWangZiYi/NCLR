// disableDarknessEffect: no darkness fog.
fn tm_fog_darkness(value: Option<f32>) -> Option<f32> {
    if mod_tweakermore::flags::on("disableDarknessEffect") { None } else { value }
}
