// SPDX-License-Identifier: MPL-2.0
// Elytra Contrails for Horizon: a trail with a flag texture, tinted by the quad's colour. Along
// the trail the texture repeats; across it runs 0 to 1 (0 to -1 mirrored on the right trail), or
// 2 to 3 on an edge-faded quad, which fades toward both edges. As the original's translucent
// pipelines do, what is nearly clear (alpha under 0.1) is not drawn.
fn pipeline_fragment(input: PipelineInput) -> vec4<f32> {
    var uv = input.uv;
    var fade = 1.0;
    let across = abs(uv.y);
    if (across >= 1.5) {
        let t = clamp(across - 2.0, 0.0, 0.9999);
        fade = 1.0 - abs(2.0 * clamp(across - 2.0, 0.0, 1.0) - 1.0);
        uv.y = t;
    }
    let color = pipeline_texture(uv) * input.color;
    let alpha = color.a * fade;
    if (alpha < 0.1) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    return vec4<f32>(color.rgb, alpha);
}
