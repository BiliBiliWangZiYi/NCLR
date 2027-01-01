fn chat_lines_after(batch: &mut HudBatch) {
    use mod_chatanimation::mixin::chat_component_mixin as mixin;
    let start = mixin::first_vertex().min(batch.vertices.len());
    // A quad is two triangles: six vertices.
    for quad in batch.vertices[start..].chunks_exact_mut(6) {
        let (top, bottom) = quad.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.pos[1]), b.max(v.pos[1])));
        let Some(factor) = mixin::line_factor((top + bottom) / 2.0) else { continue };
        for v in quad {
            let alpha = (f32::from((v.color >> 24) as u8) * factor).round().clamp(0.0, 255.0) as u32;
            v.color = v.color & 0x00FF_FFFF | alpha << 24;
        }
    }
}
