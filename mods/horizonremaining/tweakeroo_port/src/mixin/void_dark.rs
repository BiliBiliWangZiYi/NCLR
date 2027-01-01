// `MixinFogRenderer.disableSkyDarkness`: the void is too far down to darken the fog.
fn tw_void_dark(value: i32) -> i32 {
    if mod_tweakeroo_port::flags::disabled(mod_tweakeroo_port::options::dis::SKY_DARKNESS) { -1_000_000 } else { value }
}
