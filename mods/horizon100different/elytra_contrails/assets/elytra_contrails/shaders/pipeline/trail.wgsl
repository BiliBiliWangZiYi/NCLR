// SPDX-License-Identifier: MPL-2.0
// Elytra Contrails for Horizon: a plain trail, the quad's colour. On an edge-faded quad the
// across coordinate runs 2 to 3 and the trail fades toward both edges; as the original's
// translucent pipelines do, what is nearly clear (alpha under 0.1) is not drawn.
fn pipeline_fragment(input: PipelineInput) -> vec4<f32> {
    var fade = 1.0;
    let across = abs(input.uv.y);
    if (across >= 1.5) {
        let t = clamp(across - 2.0, 0.0, 1.0);
        fade = 1.0 - abs(2.0 * t - 1.0);
    }
    let alpha = input.color.a * fade;
    if (alpha < 0.1) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    return vec4<f32>(input.color.rgb, alpha);
}
