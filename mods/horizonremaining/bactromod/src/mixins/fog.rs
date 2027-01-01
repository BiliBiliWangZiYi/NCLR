// `MixinFogRenderer`: the first fog environment that applies, pushed out of sight when turned off.
fn fog(fog: &mut FogData, input: &FogInputs<'_>) {
    let environment = match input.fog_type {
        mod_api::client::fog::FogType::Lava => 0,
        mod_api::client::fog::FogType::PowderSnow => 1,
        _ if input.blindness.is_some() => 2,
        _ if input.darkness.is_some() => 3,
        mod_api::client::fog::FogType::Water => 4,
        mod_api::client::fog::FogType::Atmospheric => 5,
    };
    if !mod_bactromod::fog_hidden(environment) {
        return;
    }
    fog.environmental_start = f32::MAX;
    fog.environmental_end = f32::MAX;
    fog.render_distance_start = f32::MAX;
    fog.render_distance_end = f32::MAX;
    let atmospheric = environment == 5;
    fog.sky_end = if atmospheric { (input.render_distance_chunks as f32 * 16.0).clamp(32.0, 512.0) } else { f32::MAX };
    fog.cloud_end = if atmospheric { (input.cloud_range_chunks * 16) as f32 } else { f32::MAX };
}
