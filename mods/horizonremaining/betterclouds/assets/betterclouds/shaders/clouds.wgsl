// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.
// Translated from assets/betterclouds/shaders/blaze3d/{clouds.vsh, clouds.fsh, cloud_depth.fsh}.

const E_CONST: f32 = 2.71828;

struct CloudVertexData {
    // Camera-relative world to clip matrix (jittered, matching the world pass).
    view_proj: mat4x4<f32>,
    // x: uSizeXZ, y: uSizeY, z: uTime, w: uTransitionRangePercent
    size_time_trans: vec4<f32>,
    // x: uOriginOffsetX, y: uOriginOffsetY, z: uOriginOffsetZ, w: worldCurvatureSize
    origin_curvature: vec4<f32>,
    // x: uCameraX, y: uCameraZ, z: uBlockDistance, w: uCloudHeightRange
    cam_dist_range: vec4<f32>,
    // x: uScaleFalloffMin, y: uWindEffectFactor, z: uWindSpeedFactor, w: nearFadeDist (0 if off)
    falloff_wind_near: vec4<f32>,
    // x: uFogDensityFactor, y: uFogRangeFactor, z: uFogStart, w: uFogEnd
    fog: vec4<f32>,
};

struct CloudFragData {
    // x: opacity, y: opacityFactor, z: opacityExponent, w: celestialBodyHalo (1 or 0)
    opacity_halo: vec4<f32>,
    // x: brightness, y: gamma, z: saturation, w: haloSize
    light_params: vec4<f32>,
    // x: tintRed, y: tintGreen, z: tintBlue, w: mappedTime (normalized 0..1)
    top_time: vec4<f32>,
    // x: bottomColorRed, y: bottomColorGreen, z: bottomColorBlue, w: sunAxisY
    bottom_axis_y: vec4<f32>,
    // x: sunX, y: sunY, z: sunZ, w: sunAxisZ
    sun_dir_axis_z: vec4<f32>,
};

@group(0) @binding(0) var<uniform> v_data: CloudVertexData;
@group(0) @binding(1) var<uniform> f_data: CloudFragData;
@group(0) @binding(2) var noise_texture: texture_2d<f32>;
@group(0) @binding(3) var noise_sampler: sampler;
@group(0) @binding(4) var light_texture: texture_2d<f32>;
@group(0) @binding(5) var light_sampler: sampler;

struct VertexIn {
    @location(0) local_pos: vec3<f32>,
    @location(1) world_pos: vec3<f32>,
};

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) fog_fade: f32,
    @location(1) tint_interp: f32,
    @location(2) light_sample_dir: vec3<f32>,
};

fn calc_fog_fade(dist: f32) -> f32 {
    let near_fade_dist = v_data.falloff_wind_near.w;
    var near_fade: f32 = 1.0;
    if (near_fade_dist > 0.0) {
        near_fade = clamp(dist / near_fade_dist, 0.0, 1.0);
    }
    let fog_density = v_data.fog.x;
    let fog_start = v_data.fog.z;
    let fog_end = v_data.fog.w;
    let fog_span = max(fog_end - fog_start, 1e-4);
    let far_fade = clamp(1.0 / pow(E_CONST, ((dist - fog_start) / fog_span) * fog_density), 0.0, 1.0);
    return near_fade * near_fade * far_fade * far_fade;
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    let size_xz = v_data.size_time_trans.x;
    let size_y = v_data.size_time_trans.y;
    let u_time = v_data.size_time_trans.z;
    let transition_range_pct = v_data.size_time_trans.w;

    let origin_offset = v_data.origin_curvature.xyz;
    let curvature = v_data.origin_curvature.w;

    let cam_xz = v_data.cam_dist_range.xy;
    let block_distance = v_data.cam_dist_range.z;
    let cloud_height_range = v_data.cam_dist_range.w;

    let scale_falloff_min = v_data.falloff_wind_near.x;
    let wind_effect = v_data.falloff_wind_near.y;
    let wind_speed = v_data.falloff_wind_near.z;

    let local_world_pos = in.world_pos - origin_offset;

    // Clouds smaller when farther away.
    let dist_xz_sq = dot(local_world_pos.xz, local_world_pos.xz);
    let block_dist_sq = max(block_distance * block_distance, 1.0);
    let scale_falloff = mix(1.0, scale_falloff_min, dist_xz_sq / block_dist_sq);

    var cloud_pos = in.world_pos;
    cloud_pos.y *= scale_falloff;

    // Sample noise texture to vary cloud size over position, mixing big and small waves.
    let uv_big = (local_world_pos.xz + cam_xz) / 4000.0 + vec2<f32>(wind_speed * (u_time / 800.0));
    let uv_small = (local_world_pos.zx + cam_xz.yx) / 1000.0 + vec2<f32>(wind_speed * (u_time / 200.0));
    var wave_scale = textureSampleLevel(noise_texture, noise_sampler, uv_big, 0.0).r;
    let small_waves = textureSampleLevel(noise_texture, noise_sampler, uv_small, 0.0).r * 1.8 - 0.9;
    wave_scale = mix(mix(wave_scale, 1.0, max(small_waves, 0.0)), 0.0, max(-small_waves, 0.0));

    // Make cloud tops wobble less.
    let f_dyn_scale = 1.0 - smoothstep(0.0, cloud_height_range / 4.0, in.world_pos.y + 0.5);
    let dyn_scale = mix(1.0, wave_scale, f_dyn_scale * wind_effect);
    let scale = vec3<f32>(size_xz, size_y, size_xz) * dyn_scale * scale_falloff;

    let pos = scale * in.local_pos + cloud_pos;
    let local_world_vertex_pos = pos - origin_offset;

    var clip_world_pos = local_world_vertex_pos;
    if (curvature != 0.0) {
        clip_world_pos.y -= dot(local_world_vertex_pos, local_world_vertex_pos) / curvature;
    }

    var out: VertexOut;
    out.fog_fade = calc_fog_fade(length(local_world_vertex_pos));
    out.light_sample_dir = local_world_vertex_pos;
    out.tint_interp = clamp(
        (scale.y * in.local_pos.y + in.world_pos.y + cloud_height_range * 0.3)
            / max(transition_range_pct * cloud_height_range, 1e-4),
        0.0,
        1.0
    );
    out.position = v_data.view_proj * vec4<f32>(clip_world_pos, 1.0);
    return out;
}

@fragment
fn fs_depth() -> @location(0) vec4<f32> {
    // Color writes are disabled for the depth pass.
    return vec4<f32>(0.0, 0.0, 0.0, 0.0);
}

@fragment
fn fs_color(in: VertexOut) -> @location(0) vec4<f32> {
    let opacity = f_data.opacity_halo.x;
    let opacity_factor = f_data.opacity_halo.y;
    let opacity_exponent = f_data.opacity_halo.z;
    let celestial_body_halo = f_data.opacity_halo.w;

    let brightness = f_data.light_params.x;
    let gamma = f_data.light_params.y;
    let saturation = f_data.light_params.z;
    let halo_size = f_data.light_params.w;

    let top_color = f_data.top_time.xyz;
    let mapped_time = f_data.top_time.w;

    let bottom_color = f_data.bottom_axis_y.xyz;
    let sun_axis_y = f_data.bottom_axis_y.w;

    let sun_dir = f_data.sun_dir_axis_z.xyz;
    let sun_axis_z = f_data.sun_dir_axis_z.w;

    let frag_len = max(length(in.light_sample_dir), 1e-6);
    let frag_dir = in.light_sample_dir / frag_len;
    var light_uv_x = dot(sun_dir, frag_dir) * 0.9;

    if (celestial_body_halo > 0.5) {
        let sphere = dot(sun_dir, frag_dir);
        let xz_proj = frag_dir - sun_dir * sphere;
        let proj_dir = xz_proj / max(length(xz_proj), 1e-6);
        // Exact trigonometric identity: cos(2 * acos(x)) == 2 * x^2 - 1 (avoids acos + cos per fragment).
        let proj_cos = clamp(dot(proj_dir, vec3<f32>(0.0, sun_axis_y, sun_axis_z)), -1.0, 1.0);
        let cosine = 2.0 * proj_cos * proj_cos - 1.0;
        let superellipse = (
            (1.0 + (1.0 / 3.0) * (cosine * cosine)) * halo_size * (1.0 - abs(sphere)) - 1.0
        ) * sign(-sphere);
        light_uv_x = mix(sphere, superellipse, smoothstep(0.75, 1.0, abs(sphere)));
    }

    // (1, 0) to (0.5, 1)
    if (light_uv_x > 0.5) {
        light_uv_x = (-2.0 * light_uv_x + 2.0) * 0.375;
    // (0.5, 0) to (-0.5, 1)
    } else if (light_uv_x > -0.5) {
        light_uv_x = 0.375 + (-1.0 * light_uv_x + 0.5) * 0.25;
    // (-0.5, 0) to (-1, 1)
    } else {
        light_uv_x = 0.625 + (-2.0 * light_uv_x - 1.0) * 0.375;
    }

    var light_uv = vec2<f32>(light_uv_x, mapped_time);
    let light_tex_w = f32(textureDimensions(light_texture, 0).x);
    // Prevent sampling the horizontally interpolated vertical edges.
    light_uv.x -= (light_uv.x - 0.5) / light_tex_w;

    let light_color_raw = textureSample(light_texture, light_sampler, light_uv).rgb;
    let light_luma_raw = dot(light_color_raw, vec3<f32>(0.2126, 0.7152, 0.072)) + 0.001;
    let light_chroma_raw = light_color_raw / light_luma_raw;

    let light_chroma_adjusted = mix(vec3<f32>(1.0), light_chroma_raw, saturation);

    var light_luma_adjusted = max(light_luma_raw * brightness, 0.0);
    light_luma_adjusted = pow(light_luma_adjusted, 1.0 / gamma);

    let light_color = light_chroma_adjusted * light_luma_adjusted;

    let raw_color = in.tint_interp * top_color + (1.0 - in.tint_interp) * bottom_color;
    let color = light_color * raw_color;
    let alpha = opacity_factor * opacity * pow(max(in.fog_fade, 0.0), opacity_exponent);
    return vec4<f32>(color, alpha);
}
