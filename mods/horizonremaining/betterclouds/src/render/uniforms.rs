// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! GPU uniform buffer structs and per-frame uniform calculation matching
//! `Blaze3DRenderer#prepare`.

use crate::core::daytime::{
    halo_size, interpolate_day_night_factor, map_time_of_day, sun_axis, sun_dir, world_curvature,
};
use crate::core::settings::CloudConfig;
use crate::core::tint::effect_tint;

/// Near-cloud fade distance in blocks (`NEAR_FADE_DIST = 40` in `Blaze3DRenderer.java`).
pub const NEAR_FADE_DIST: f32 = 40.0;

/// Uniform block for `clouds.wgsl` vertex stage (`CloudVertexData`, 144 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CloudVertexUniforms {
    pub view_proj: [f32; 16],
    /// `[uSizeXZ, uSizeY, uTime, uTransitionRangePercent]`
    pub size_time_trans: [f32; 4],
    /// `[uOriginOffsetX, uOriginOffsetY, uOriginOffsetZ, worldCurvatureSize]`
    pub origin_curvature: [f32; 4],
    /// `[uCameraX, uCameraZ, uBlockDistance, uCloudHeightRange]`
    pub cam_dist_range: [f32; 4],
    /// `[uScaleFalloffMin, uWindEffectFactor, uWindSpeedFactor, nearFadeDist]`
    pub falloff_wind_near: [f32; 4],
    /// `[uFogDensityFactor, uFogRangeFactor, uFogStart, uFogEnd]`
    pub fog: [f32; 4],
}

impl CloudVertexUniforms {
    pub const BYTE_SIZE: usize = 144;

    pub fn to_bytes(&self) -> [u8; Self::BYTE_SIZE] {
        let mut out = [0u8; Self::BYTE_SIZE];
        let mut cursor = 0;
        let mut write = |slice: &[f32]| {
            for &v in slice {
                out[cursor..cursor + 4].copy_from_slice(&v.to_le_bytes());
                cursor += 4;
            }
        };
        write(&self.view_proj);
        write(&self.size_time_trans);
        write(&self.origin_curvature);
        write(&self.cam_dist_range);
        write(&self.falloff_wind_near);
        write(&self.fog);
        out
    }
}

/// Uniform block for `clouds.wgsl` fragment stage (`CloudFragData`, 80 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CloudFragUniforms {
    /// `[opacity, opacityFactor, opacityExponent, celestialBodyHalo]`
    pub opacity_halo: [f32; 4],
    /// `[brightness, gamma, saturation, haloSize]`
    pub light_params: [f32; 4],
    /// `[tintRed, tintGreen, tintBlue, mappedTimeNormalized]`
    pub top_time: [f32; 4],
    /// `[bottomColorRed, bottomColorGreen, bottomColorBlue, sunAxisY]`
    pub bottom_axis_y: [f32; 4],
    /// `[sunX, sunY, sunZ, sunAxisZ]`
    pub sun_dir_axis_z: [f32; 4],
}

impl CloudFragUniforms {
    pub const BYTE_SIZE: usize = 80;

    pub fn to_bytes(&self) -> [u8; Self::BYTE_SIZE] {
        let mut out = [0u8; Self::BYTE_SIZE];
        let mut cursor = 0;
        let mut write = |slice: &[f32]| {
            for &v in slice {
                out[cursor..cursor + 4].copy_from_slice(&v.to_le_bytes());
                cursor += 4;
            }
        };
        write(&self.opacity_halo);
        write(&self.light_params);
        write(&self.top_time);
        write(&self.bottom_axis_y);
        write(&self.sun_dir_axis_z);
        out
    }
}

/// Uniform block for `cloud_composite.wgsl` (`CompositeParams`, 32 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CompositeUniforms {
    /// `[color_w, color_h, world_depth_w, world_depth_h]`
    pub sizes: [f32; 4],
    /// `[cloud_w, cloud_h, linear_output (1.0 or 0.0), 0.0]`
    pub cloud_size_flags: [f32; 4],
}

impl CompositeUniforms {
    pub const BYTE_SIZE: usize = 32;

    pub fn to_bytes(&self) -> [u8; Self::BYTE_SIZE] {
        let mut out = [0u8; Self::BYTE_SIZE];
        let mut cursor = 0;
        for &v in self.sizes.iter().chain(self.cloud_size_flags.iter()) {
            out[cursor..cursor + 4].copy_from_slice(&v.to_le_bytes());
            cursor += 4;
        }
        out
    }
}

/// Per-frame scalar/sky inputs needed to assemble [`CloudVertexUniforms`] and [`CloudFragUniforms`].
#[derive(Clone, Copy, Debug)]
pub struct UniformInputs {
    pub jittered_view_proj: [f32; 16],
    pub camera: [f64; 3],
    pub cloud_height: f32,
    pub render_origin_x: f64,
    pub render_origin_z: f64,
    pub shader_cloud_ticks: i64,
    pub tick_delta: f32,
    pub day_time_24k: i64,
    pub sun_angle_deg: f32,
    pub moon_phase: usize,
    pub rain_level: f32,
    pub thunder_level: f32,
    pub fog_color: Option<[f32; 3]>,
    pub night_vision_scale: Option<f32>,
}

/// Computes both cloud shader uniform blocks from the active configuration, generator snapshot,
/// and per-frame inputs (`Blaze3DRenderer#prepare`).
pub fn build_cloud_uniforms(
    config: &CloudConfig,
    generator_config: &CloudConfig,
    inputs: &UniformInputs,
) -> (CloudVertexUniforms, CloudFragUniforms) {
    let sp = &config.shader_preset;

    let cloud_time_seconds = (inputs.shader_cloud_ticks as f32) / 20.0 + inputs.tick_delta / 20.0;
    let day_time_f = inputs.day_time_24k as f32;

    let day_night = interpolate_day_night_factor(
        day_time_f,
        sp.sunrise_start_time as f32,
        sp.sunrise_end_time as f32,
        sp.sunset_start_time as f32,
        sp.sunset_end_time as f32,
    );
    let brightness = (1.0 - day_night) * sp.night_brightness + day_night * sp.day_brightness;

    let tint = effect_tint(
        inputs.rain_level,
        inputs.thunder_level,
        inputs.sun_angle_deg,
        inputs.fog_color,
        inputs.night_vision_scale,
    );

    let sky_angle_rad = inputs.sun_angle_deg.to_radians();
    let (sun_axis_y, sun_axis_z) = sun_axis(sp.sun_path_angle);
    let s_dir = sun_dir(sky_angle_rad, sp.sun_path_angle);
    let mapped_time = map_time_of_day(
        day_time_f,
        sp.sunrise_start_time as f32,
        sp.sunrise_end_time as f32,
        sp.sunset_start_time as f32,
        sp.sunset_end_time as f32,
    );

    let halo = halo_size(
        inputs.day_time_24k,
        sp.sunset_end_time,
        config.sun_halo_size_multiplier,
        config.moon_halo_size_multiplier,
        inputs.moon_phase,
    );

    let gen_block_dist = generator_config.block_distance() as f32;
    let cfg_block_dist = config.block_distance() as f32;

    let vertex = CloudVertexUniforms {
        view_proj: inputs.jittered_view_proj,
        size_time_trans: [
            config.size_xz,
            config.size_y,
            cloud_time_seconds,
            sp.color_transition_end,
        ],
        origin_curvature: [
            (-inputs.render_origin_x) as f32,
            (inputs.camera[1] as f32) - inputs.cloud_height,
            (-inputs.render_origin_z) as f32,
            world_curvature(sp.world_curvature_size),
        ],
        cam_dist_range: [
            inputs.camera[0] as f32,
            inputs.camera[2] as f32,
            gen_block_dist - (generator_config.chunk_size as f32) / 2.0,
            generator_config.y_range + config.size_y,
        ],
        falloff_wind_near: [
            config.scale_falloff_min,
            config.wind_effect_factor,
            config.wind_speed_factor,
            if config.near_cloud_fade { NEAR_FADE_DIST } else { 0.0 },
        ],
        fog: [
            config.fog_density_factor,
            config.fog_range_factor,
            0.0,
            cfg_block_dist * config.fog_end_factor,
        ],
    };

    let frag = CloudFragUniforms {
        opacity_halo: [
            sp.opacity,
            sp.opacity_factor,
            sp.opacity_exponent,
            if config.celestial_body_halo { 1.0 } else { 0.0 },
        ],
        light_params: [brightness, sp.effective_gamma(), sp.saturation, halo],
        top_time: [
            sp.top_color[0] * tint[0],
            sp.top_color[1] * tint[1],
            sp.top_color[2] * tint[2],
            mapped_time / 24000.0,
        ],
        bottom_axis_y: [
            sp.bottom_color[0] * tint[0],
            sp.bottom_color[1] * tint[1],
            sp.bottom_color[2] * tint[2],
            sun_axis_y,
        ],
        sun_dir_axis_z: [s_dir[0], s_dir[1], s_dir[2], sun_axis_z],
    };

    (vertex, frag)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_byte_sizes_match_wgsl_layout() {
        assert_eq!(std::mem::size_of::<CloudVertexUniforms>(), CloudVertexUniforms::BYTE_SIZE);
        assert_eq!(std::mem::size_of::<CloudFragUniforms>(), CloudFragUniforms::BYTE_SIZE);
        assert_eq!(std::mem::size_of::<CompositeUniforms>(), CompositeUniforms::BYTE_SIZE);
        assert_eq!(CloudVertexUniforms::BYTE_SIZE % 16, 0);
        assert_eq!(CloudFragUniforms::BYTE_SIZE % 16, 0);
        assert_eq!(CompositeUniforms::BYTE_SIZE % 16, 0);
    }

    #[test]
    fn build_cloud_uniforms_noon_defaults() {
        let cfg = CloudConfig::default();
        let inputs = UniformInputs {
            jittered_view_proj: [0.0; 16],
            camera: [10.0, 70.0, -20.0],
            cloud_height: 192.33,
            render_origin_x: -5.0,
            render_origin_z: 12.0,
            shader_cloud_ticks: 400,
            tick_delta: 0.5,
            day_time_24k: 6000,
            sun_angle_deg: 0.0,
            moon_phase: 0,
            rain_level: 0.0,
            thunder_level: 0.0,
            fog_color: Some([0.75, 0.85, 1.0]),
            night_vision_scale: None,
        };
        let (v, f) = build_cloud_uniforms(&cfg, &cfg, &inputs);
        assert_eq!(v.size_time_trans[0], 16.0);
        assert_eq!(v.size_time_trans[1], 8.0);
        assert!((v.size_time_trans[2] - 20.025).abs() < 1e-6);
        assert_eq!(v.origin_curvature[0], 5.0);
        assert!((v.origin_curvature[1] - (70.0 - 192.33)).abs() < 1e-4);
        assert_eq!(v.origin_curvature[2], -12.0);
        assert_eq!(v.cam_dist_range[2], 512.0 - 32.0);
        assert_eq!(v.cam_dist_range[3], 64.0 + 8.0);
        assert_eq!(f.top_time[3], 6000.0 / 24000.0);
        assert!((f.sun_dir_axis_z[1] - 1.0).abs() < 1e-6);
    }
}
