// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The shader of the player, the animals and the name tag: Minecraft's own two-light shading.
pub const FIGURE_VERT: &str = r#"struct Params {
    seen: mat4x4<f32>,
    color: vec4<f32>,
    shaded: f32,
}
@group(0) @binding(0) var<uniform> params: Params;

struct Out {
    @location(0) uv: vec2<f32>,
    @location(1) front: vec4<f32>,
    @location(2) back: vec4<f32>,
    @builtin(position) at: vec4<f32>,
}

fn bright(light: vec2<f32>) -> vec4<f32> {
    let sum = max(light.x, 0.0) + max(light.y, 0.0);
    return vec4(vec3(mix(1.0, min(1.0, sum * 0.6 + 0.4), params.shaded)), 1.0);
}

@vertex
fn main(@location(0) pos: vec3<f32>, @location(1) color: vec4<f32>, @location(2) uv: vec2<f32>, @location(4) normal: vec4<f32>) -> Out {
    let light = vec2(
        dot(normalize(vec3(0.2, 1.0, -0.7)), normal.xyz),
        dot(normalize(vec3(-0.2, 1.0, 0.7)), normal.xyz),
    );
    var out: Out;
    out.uv = uv;
    out.front = color * params.color * bright(light);
    out.back = color * params.color * bright(-light);
    out.at = params.seen * vec4(pos, 1.0);
    out.at.y = -out.at.y;
    return out;
}
"#;
pub const FIGURE_FRAG: &str = r#"@group(1) @binding(1) var paint: texture_2d<f32>;
@group(1) @binding(2) var paint_sampler: sampler;

@fragment
fn main(@location(0) uv: vec2<f32>, @location(1) front: vec4<f32>, @location(2) back: vec4<f32>, @builtin(front_facing) facing: bool) -> @location(0) vec4<f32> {
    let color = textureSample(paint, paint_sampler, uv);
    if (color.a < 0.1) {
        discard;
    }
    return color * select(back, front, facing);
}
"#;
