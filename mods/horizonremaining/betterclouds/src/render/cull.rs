// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Reverse-Z view-frustum extraction and consecutive-chunk instanced draw-run merging
//! matching `Blaze3DRenderer#drawWithFrustumCulling`.

use crate::core::generator::{Aabb, ChunkIndex};

/// Contiguous range of instances in the vertex buffer to issue as one `draw_indexed` call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawRun {
    pub first_instance: u32,
    pub instance_count: u32,
}

/// Six half-space planes `(a, b, c, d)` in camera-relative world space where points inside
/// the frustum satisfy `a*x + b*y + c*z + d >= 0`.
#[derive(Clone, Copy, Debug)]
pub struct Frustum {
    planes: [[f32; 4]; 6],
}

impl Frustum {
    /// Extracts the six frustum planes from a column-major 4x4 WebGPU reverse-Z
    /// `view_proj` matrix (NDC `x, y in [-1, 1]`, `z in [0, 1]` with `0` = far, `1` = near).
    pub fn from_view_proj_reverse_z(cols: [f32; 16]) -> Self {
        let row = |r: usize| -> [f32; 4] {
            [cols[r], cols[4 + r], cols[8 + r], cols[12 + r]]
        };
        let r0 = row(0);
        let r1 = row(1);
        let r2 = row(2);
        let r3 = row(3);

        let add = |a: [f32; 4], b: [f32; 4]| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]];
        let sub = |a: [f32; 4], b: [f32; 4]| [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]];

        // Left:   w + x >= 0
        // Right:  w - x >= 0
        // Bottom: w + y >= 0
        // Top:    w - y >= 0
        // Far:    z >= 0       (reverse-Z: far plane is z = 0)
        // Near:   w - z >= 0   (reverse-Z: near plane is z = w)
        Self {
            planes: [
                add(r3, r0),
                sub(r3, r0),
                add(r3, r1),
                sub(r3, r1),
                r2,
                sub(r3, r2),
            ],
        }
    }

    /// Returns `true` if the camera-relative AABB `[min, max]` intersects or lies inside
    /// the frustum.
    #[inline]
    pub fn intersects_aabb(&self, min: [f32; 3], max: [f32; 3]) -> bool {
        for p in &self.planes {
            let px = if p[0] >= 0.0 { max[0] } else { min[0] };
            let py = if p[1] >= 0.0 { max[1] } else { min[1] };
            let pz = if p[2] >= 0.0 { max[2] } else { min[2] };
            if p[0] * px + p[1] * py + p[2] * pz + p[3] < 0.0 {
                return false;
            }
        }
        true
    }
}

/// Tests every cloud chunk's expanded bounds against `frustum` and merges adjacent visible
/// chunks into minimal instanced draw runs (`Blaze3DRenderer#drawWithFrustumCulling`).
pub fn build_visible_runs(
    chunks: &[ChunkIndex],
    frustum: &Frustum,
    cloud_height: f32,
    size_xz: f32,
    size_y: f32,
    camera: [f64; 3],
    origin_x: f64,
    origin_z: f64,
) -> Vec<DrawRun> {
    let shift_x = origin_x - camera[0];
    let shift_y = -camera[1];
    let shift_z = origin_z - camera[2];

    let mut runs = Vec::new();
    let mut run_start: Option<usize> = None;
    let mut run_count: usize = 0;

    for chunk in chunks {
        let expanded: Aabb = chunk.expanded_bounds(cloud_height, size_xz, size_y);
        let rel_min = [
            (expanded.min[0] + shift_x) as f32,
            (expanded.min[1] + shift_y) as f32,
            (expanded.min[2] + shift_z) as f32,
        ];
        let rel_max = [
            (expanded.max[0] + shift_x) as f32,
            (expanded.max[1] + shift_y) as f32,
            (expanded.max[2] + shift_z) as f32,
        ];

        if frustum.intersects_aabb(rel_min, rel_max) {
            if run_start.is_none() {
                run_start = Some(chunk.start);
            }
            run_count += chunk.count;
        } else if let Some(start) = run_start.take() {
            if run_count > 0 {
                runs.push(DrawRun {
                    first_instance: start as u32,
                    instance_count: run_count as u32,
                });
            }
            run_count = 0;
        }
    }

    if let Some(start) = run_start {
        if run_count > 0 {
            runs.push(DrawRun {
                first_instance: start as u32,
                instance_count: run_count as u32,
            });
        }
    }

    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a standard right-handed perspective reverse-Z projection looking down `-Z`.
    fn reverse_z_proj(fov_y_rad: f32, aspect: f32, near: f32, far: f32) -> [f32; 16] {
        let f = 1.0 / (fov_y_rad * 0.5).tan();
        let nf = 1.0 / (far - near);
        // Column-major:
        // x' = (f/aspect) * x
        // y' = f * y
        // z' = (near / (far - near)) * z + (far * near) / (far - near)  (at z=-near -> z'=near=w; at z=-far -> z'=0)
        // w' = -z
        [
            f / aspect, 0.0, 0.0, 0.0,
            0.0, f, 0.0, 0.0,
            0.0, 0.0, near * nf, -1.0,
            0.0, 0.0, far * near * nf, 0.0,
        ]
    }

    #[test]
    fn frustum_culls_behind_and_merges_contiguous_visible_chunks() {
        let proj = reverse_z_proj(90.0_f32.to_radians(), 1.0, 0.05, 1000.0);
        let frustum = Frustum::from_view_proj_reverse_z(proj);

        // Box directly in front at z = -100 is visible
        assert!(frustum.intersects_aabb([-5.0, -5.0, -105.0], [5.0, 5.0, -95.0]));
        // Box behind camera at z = +50 is culled
        assert!(!frustum.intersects_aabb([-5.0, -5.0, 45.0], [5.0, 5.0, 55.0]));
        // Box far off to the right at x = 500, z = -100 (outside 90 deg FOV) is culled
        assert!(!frustum.intersects_aabb([495.0, -5.0, -105.0], [505.0, 5.0, -95.0]));
        // Box past far plane z = -1200 is culled
        assert!(!frustum.intersects_aabb([-5.0, -5.0, -1205.0], [5.0, 5.0, -1195.0]));

        // Test run merging: chunks 0 & 1 visible, chunk 2 behind camera, chunk 3 visible
        let chunks = vec![
            ChunkIndex { start: 0, count: 10, bounds: Aabb::point(0.0, 0.0, -100.0) },
            ChunkIndex { start: 10, count: 15, bounds: Aabb::point(10.0, 0.0, -120.0) },
            ChunkIndex { start: 25, count: 8, bounds: Aabb::point(0.0, 0.0, 100.0) },
            ChunkIndex { start: 33, count: 12, bounds: Aabb::point(-10.0, 0.0, -200.0) },
        ];
        let runs = build_visible_runs(&chunks, &frustum, 0.0, 16.0, 8.0, [0.0, 0.0, 0.0], 0.0, 0.0);
        assert_eq!(
            runs,
            vec![
                DrawRun { first_instance: 0, instance_count: 25 },
                DrawRun { first_instance: 33, instance_count: 12 },
            ]
        );
    }
}
