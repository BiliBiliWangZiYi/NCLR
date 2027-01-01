// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.
// Translated from assets/betterclouds/shaders/blaze3d/{cloud_composite.vsh, cloud_composite.fsh}.

struct CompositeParams {
    // xy: destination color size, zw: world depth size
    sizes: vec4<f32>,
    // xy: cloud offscreen target size, z: linear_output (1.0 for float/HDR target, 0.0 for SDR), w: unused
    cloud_size_flags: vec4<f32>,
};

@group(0) @binding(0) var<uniform> params: CompositeParams;
@group(0) @binding(1) var cloud_accumulation: texture_2d<f32>;
@group(0) @binding(2) var cloud_depth: texture_depth_2d;
@group(0) @binding(3) var world_depth: texture_depth_2d;

fn srgb_to_linear_channel(c: f32) -> f32 {
    let x = max(c, 0.0);
    if (x <= 0.04045) {
        return x / 12.92;
    }
    return pow((x + 0.055) / 1.055, 2.4);
}

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32> {
    // Fullscreen triangle covering [-1, 1] x [-1, 1]; no vertex buffer needed.
    let x = f32((idx << 1u) & 2u);
    let y = f32(idx & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) frag_pos: vec4<f32>) -> @location(0) vec4<f32> {
    let cloud_scale = params.cloud_size_flags.xy / max(params.sizes.xy, vec2<f32>(1.0));
    let max_cloud = vec2<i32>(params.cloud_size_flags.xy) - vec2<i32>(1, 1);
    let cloud_coord = clamp(vec2<i32>(frag_pos.xy * cloud_scale), vec2<i32>(0, 0), max_cloud);

    let clouds = textureLoad(cloud_accumulation, cloud_coord, 0);
    if (clouds.a == 0.0) {
        discard;
    }

    let c_depth = textureLoad(cloud_depth, cloud_coord, 0);

    let depth_scale = params.sizes.zw / max(params.sizes.xy, vec2<f32>(1.0));
    let max_depth = vec2<i32>(params.sizes.zw) - vec2<i32>(1, 1);
    let world_coord = clamp(vec2<i32>(frag_pos.xy * depth_scale), vec2<i32>(0, 0), max_depth);
    let w_depth = textureLoad(world_depth, world_coord, 0);

    // Reverse-Z: 0.0 is sky/far, larger is nearer. Keep clouds when c_depth >= w_depth.
    if (c_depth < w_depth) {
        discard;
    }

    if (params.cloud_size_flags.z > 0.5) {
        let a = max(clouds.a, 1e-6);
        let unpremul = max(clouds.rgb / a, vec3<f32>(0.0));
        let lin = vec3<f32>(
            srgb_to_linear_channel(unpremul.r),
            srgb_to_linear_channel(unpremul.g),
            srgb_to_linear_channel(unpremul.b)
        );
        return vec4<f32>(lin * clouds.a, clouds.a);
    }

    return clouds;
}
