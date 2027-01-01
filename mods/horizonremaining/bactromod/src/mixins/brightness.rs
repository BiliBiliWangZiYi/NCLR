// `MixinLightmapRenderStateExtractor`: the frame's ambient light moves toward white. The sky is
// sampled for the frame's lightmap just before this.
fn brighten(value: (), sky: &mut horizon_client::environment::Sky) {
    let strength = mod_bactromod::brightness();
    if strength != 0.0 {
        sky.ambient_light_color = sky.ambient_light_color.map(|c| c + (1.0 - c) * strength);
    }
}
