// disableDarknessEffect: the lightmap without its darkness.
fn tm_darkness_light(value: (f32, f32)) -> (f32, f32) {
    if mod_tweakermore::flags::on("disableDarknessEffect") { (0.0, 0.0) } else { value }
}
