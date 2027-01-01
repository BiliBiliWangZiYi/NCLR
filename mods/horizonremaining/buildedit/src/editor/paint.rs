//! egui's shapes as what the game's interface batch takes: triangles with straight
//! alpha in window pixels, cut at the clip rectangles, and item pictures between them.
use crate::api::Icon;
use egui::{ClippedPrimitive, Color32, TextureId, epaint::Primitive};
use std::sync::Mutex;

#[derive(Clone, Copy, Default)]
pub struct Corner {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub rgba: [u8; 4],
}
pub enum Draw {
    /// Three corners each.
    Triangles { texture: String, corners: Vec<Corner> },
    /// `rect` is x, y, width, height; `clip` two corners.
    Icon { item: String, rect: [f32; 4], clip: [f32; 4] },
}
/// The frame the game draws next.
pub static FRAME: Mutex<Vec<Draw>> = Mutex::new(Vec::new());

pub fn texture_name(id: TextureId) -> String {
    match id {
        TextureId::Managed(n) => format!("buildedit:ui/{n}"),
        TextureId::User(n) => format!("buildedit:user/{n}"),
    }
}
pub fn straight(c: Color32) -> [u8; 4] {
    let [r, g, b, a] = c.to_array();
    if a == 0 || a == 255 {
        return [r, g, b, a];
    }
    let part = |v: u8| (u32::from(v) * 255 / u32::from(a)).min(255) as u8;
    [part(r), part(g), part(b), a]
}

fn mix(a: Corner, b: Corner, t: f32) -> Corner {
    let f = |a: f32, b: f32| a + (b - a) * t;
    Corner {
        pos: [f(a.pos[0], b.pos[0]), f(a.pos[1], b.pos[1])],
        uv: [f(a.uv[0], b.uv[0]), f(a.uv[1], b.uv[1])],
        rgba: std::array::from_fn(|i| f(f32::from(a.rgba[i]), f32::from(b.rgba[i])).round() as u8),
    }
}
/// `poly` inside `clip` (x0, y0, x1, y1).
fn cut(poly: &mut Vec<Corner>, clip: [f32; 4]) {
    for (axis, limit, sign) in [(0, clip[0], 1.0f32), (1, clip[1], 1.0), (0, clip[2], -1.0), (1, clip[3], -1.0)] {
        let inside = |c: &Corner| (c.pos[axis] - limit) * sign;
        let from = std::mem::take(poly);
        for (i, &a) in from.iter().enumerate() {
            let b = from[(i + 1) % from.len()];
            let (da, db) = (inside(&a), inside(&b));
            if da >= 0.0 {
                poly.push(a);
            }
            if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
                poly.push(mix(a, b, da / (da - db)));
            }
        }
    }
}
/// The soft edges end in a corner without colour: with straight alpha it takes its neighbours'.
fn tint(c: &mut [Corner]) {
    if let Some([r, g, b, _]) = c.iter().find(|c| c.rgba[3] != 0).map(|c| c.rgba) {
        c.iter_mut().filter(|c| c.rgba[3] == 0).for_each(|c| c.rgba = [r, g, b, 0]);
    }
}

pub fn convert(prims: Vec<ClippedPrimitive>, scale: f32) -> Vec<Draw> {
    let mut out: Vec<Draw> = Vec::new();
    for ClippedPrimitive { clip_rect, primitive } in prims {
        let clip = [clip_rect.min.x, clip_rect.min.y, clip_rect.max.x, clip_rect.max.y].map(|v| (v * scale).round());
        if clip[0] >= clip[2] || clip[1] >= clip[3] {
            continue;
        }
        match primitive {
            // Windows never cut holes into what is below them.
            Primitive::Clear(_) => {}
            Primitive::Callback(c) => {
                if let Some(Icon(item)) = c.callback.downcast_ref::<Icon>() {
                    let r = c.rect;
                    out.push(Draw::Icon { item: item.clone(), rect: [r.min.x * scale, r.min.y * scale, r.width() * scale, r.height() * scale], clip });
                }
            }
            Primitive::Mesh(mesh) => {
                let name = texture_name(mesh.texture_id);
                let corner = |i: u32| {
                    let v = &mesh.vertices[i as usize];
                    Corner { pos: [v.pos.x * scale, v.pos.y * scale], uv: [v.uv.x, v.uv.y], rgba: straight(v.color) }
                };
                if !matches!(out.last(), Some(Draw::Triangles { texture, .. }) if *texture == name) {
                    out.push(Draw::Triangles { texture: name, corners: Vec::new() });
                }
                let Some(Draw::Triangles { corners, .. }) = out.last_mut() else { continue };
                let within = |c: &Corner| c.pos[0] >= clip[0] && c.pos[0] <= clip[2] && c.pos[1] >= clip[1] && c.pos[1] <= clip[3];
                for t in mesh.indices.chunks_exact(3) {
                    let mut c = [corner(t[0]), corner(t[1]), corner(t[2])];
                    if c.iter().all(|c| c.rgba[3] == 0) {
                        continue;
                    }
                    tint(&mut c);
                    if c.iter().all(within) {
                        corners.extend(c);
                        continue;
                    }
                    let mut poly = c.to_vec();
                    cut(&mut poly, clip);
                    for i in 1..poly.len().saturating_sub(1) {
                        corners.extend([poly[0], poly[i], poly[i + 1]]);
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_triangle_is_cut_at_the_clip() {
        let c = |x, y| Corner { pos: [x, y], ..Default::default() };
        let mut p = vec![c(0.0, 0.0), c(10.0, 0.0), c(0.0, 10.0)];
        cut(&mut p, [2.0, 2.0, 4.0, 4.0]);
        assert_eq!(p.len(), 4);
        assert!(p.iter().all(|c| c.pos.iter().all(|v| (2.0..=4.0).contains(v))));
    }
}
