// The fog mixins (`MixinAtmosphericFogEnvironment`, `..Darkness..`, `..Lava..`, `..Water..`,
// `MixinFogRenderer`, `MixinGameRenderer_disableFog`) on the finished fog of the frame.
fn tw_fog(mut fog: FogData, game: &Game<'_>, fog_type: FogType) -> FogData {
    use mod_tweakeroo_port::flags::{disabled, tweak};
    use mod_tweakeroo_port::options::{dis, tw};
    let blind = game.potions.effects.get("blindness").is_some();
    let dark = game.darkness_fog().is_some();
    let lava = matches!(fog_type, FogType::Lava);
    let snow = matches!(fog_type, FogType::PowderSnow);
    let water = matches!(fog_type, FogType::Water) && !blind && !dark;
    // `calculateLiquidFogDistance`: further with a helmet, more with its enchantments.
    let liquid = |original: f32, water: bool| -> f32 {
        let Some(head) = game.armor[0].as_ref() else { return original };
        let mut far = if water { original / 4.0 } else if original > 1.0 { 3.3 } else { 1.3 };
        if head.enchantment_level("minecraft:aqua_affinity") > 0 {
            far *= 1.6;
        }
        let respiration = head.enchantment_level("minecraft:respiration");
        if respiration > 0 {
            far *= respiration as f32 * 1.6;
        }
        if water {
            far = (far / 2.8).max(original / 4.4) + original;
        }
        far.max(original)
    };
    if lava && tweak(tw::LAVA_VISIBILITY) {
        if fog.environmental_start == 0.25 {
            fog.environmental_start = 0.0;
        }
        fog.environmental_end = liquid(fog.environmental_end, false);
    }
    if water && tweak(tw::WATER_VISIBILITY) {
        if fog.environmental_start > 0.0 {
            fog.environmental_start = -8.0;
        }
        fog.environmental_end = liquid(fog.environmental_end, true);
    }
    if dark && !blind && !lava && !snow && tweak(tw::DARKNESS_VISIBILITY) {
        let adjusted = fog.sky_end * 3.0;
        fog.environmental_start = adjusted * 0.75;
        fog.environmental_end = adjusted;
        fog.sky_end = adjusted;
        fog.cloud_end = adjusted;
    }
    let atmospheric = matches!(fog_type, FogType::Atmospheric) && !blind && !dark;
    let no_distance = disabled(dis::RENDER_DISTANCE_FOG);
    if atmospheric && disabled(dis::ATMOSPHERIC_FOG) || disabled(dis::ALL_TERRAIN_FOG) {
        fog.environmental_start = f32::MAX - 4.0;
        fog.environmental_end = f32::MAX;
        fog.render_distance_start = f32::MAX - 4.0;
        fog.render_distance_end = f32::MAX;
    } else if no_distance {
        let far = (game.terrain_distance() as f32 * 16.0).max(512.0);
        fog.render_distance_start = far - 4.0;
        fog.render_distance_end = far;
    }
    fog
}
