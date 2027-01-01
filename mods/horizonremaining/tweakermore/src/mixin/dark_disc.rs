// disableDarkSkyRendering: the horizon is infinitely far down.
fn tm_dark_disc(value: bool) -> bool {
    value && !mod_tweakermore::flags::on("disableDarkSkyRendering")
}
