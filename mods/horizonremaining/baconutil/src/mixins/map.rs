fn minimap_rotation(drawn: bool, batch: &mut HudBatch, name: &str) -> bool {
    if drawn
        && name == "baconutil:terrain"
        && let Some([sin, cos]) = mod_baconutil::map_rotation()
    {
        // The last two triangles are the map
        // Rotate the UVs so the frame stays put
        let end = batch.vertices.len();
        if end >= 6 {
            let quad = &mut batch.vertices[end - 6..];
            let [left, top] = quad[0].uv;
            let [right, bottom] = quad[2].uv;
            let (center_u, center_v) = ((left + right) * 0.5, (top + bottom) * 0.5);
            // The atlas isn't square so undo the UV scaling before rotating
            let (width, height) = (right - left, bottom - top);
            if width == 0. || height == 0. {
                return drawn;
            }
            for vertex in quad {
                let x = (vertex.uv[0] - center_u) / width;
                let y = (vertex.uv[1] - center_v) / height;
                vertex.uv = [
                    center_u + width * (x * cos - y * sin),
                    center_v + height * (x * sin + y * cos),
                ];
            }
        }
    }
    drawn
}
