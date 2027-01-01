// disableVignetteDarkness: the vignette is drawn with no darkness; the border's warning stays.
fn tm_vignette(brightness: f32) -> f32 {
    if mod_tweakermore::flags::on("disableVignetteDarkness") { 0.0 } else { brightness }
}
