// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Unit cube mesh matching `Blaze3DRenderer.CUBE_VERTICES` and `CUBE_INDICES`.

/// 8 vertices of a unit cube centered at the origin (`[-0.5, +0.5]^3`).
pub const CUBE_VERTICES: [[f32; 3]; 8] = [
    [-0.5, -0.5, -0.5], // 0: left  bottom back
    [0.5, -0.5, -0.5],  // 1: right bottom back
    [0.5, 0.5, -0.5],   // 2: right top    back
    [-0.5, 0.5, -0.5],  // 3: left  top    back
    [-0.5, -0.5, 0.5],  // 4: left  bottom front
    [0.5, -0.5, 0.5],   // 5: right bottom front
    [0.5, 0.5, 0.5],    // 6: right top    front
    [-0.5, 0.5, 0.5],   // 7: left  top    front
];

/// 36 triangle indices (12 triangles, 6 faces).
pub const CUBE_INDICES: [u16; 36] = [
    // back face, z = -1
    2, 1, 0, 0, 3, 2,
    // front face, z = +1
    4, 5, 6, 6, 7, 4,
    // left face, x = -1
    3, 0, 4, 4, 7, 3,
    // right face, x = +1
    6, 5, 1, 1, 2, 6,
    // bottom face, y = -1
    1, 5, 4, 4, 0, 1,
    // top face, y = +1
    6, 2, 3, 3, 7, 6,
];

/// Encodes [`CUBE_VERTICES`] as little-endian bytes for GPU vertex buffer upload.
pub fn cube_vertex_bytes() -> Vec<u8> {
    let mut out = Vec::with_capacity(CUBE_VERTICES.len() * 12);
    for v in CUBE_VERTICES {
        for c in v {
            out.extend_from_slice(&c.to_le_bytes());
        }
    }
    out
}

/// Encodes [`CUBE_INDICES`] as little-endian bytes for GPU index buffer upload.
pub fn cube_index_bytes() -> Vec<u8> {
    let mut out = Vec::with_capacity(CUBE_INDICES.len() * 2);
    for idx in CUBE_INDICES {
        out.extend_from_slice(&idx.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_buffers_have_expected_sizes() {
        assert_eq!(cube_vertex_bytes().len(), 8 * 3 * 4);
        assert_eq!(cube_index_bytes().len(), 36 * 2);
        assert!(CUBE_INDICES.iter().all(|&i| (i as usize) < CUBE_VERTICES.len()));
    }
}
