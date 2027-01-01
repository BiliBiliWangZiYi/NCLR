//! `ChatCopyUtil.copyImage`'s off-screen draw, done on the CPU: the game's own text geometry
//! (triangles of a HUD batch) sampled from its font atlas, over a transparent picture.

/// One vertex of the batch: GUI position, atlas coordinate (0..1) and colour as `0xAABBGGRR`.
#[derive(Clone, Copy)]
pub struct Vertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: u32,
}

pub struct Atlas<'a> {
    pub rgba: &'a [u8],
    pub width: u32,
    pub height: u32,
}

/// Twice the signed area of `a b p`.
fn edge(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

/// A pixel centre on an edge belongs to the triangle only on its top or left edges, so the
/// two halves of a quad never both blend it.
fn owns(a: [f32; 2], b: [f32; 2], w: f32) -> bool {
    w > 0.0 || (w == 0.0 && ((a[1] == b[1] && b[0] > a[0]) || b[1] < a[1]))
}

/// RGBA pixels of `width` x `height`, `scale` pixels to a GUI unit.
pub fn draw(vertices: &[Vertex], atlas: &Atlas<'_>, width: u32, height: u32, scale: f32) -> Vec<u8> {
    let mut out = vec![0u8; (width * height * 4) as usize];
    for triangle in vertices.chunks_exact(3) {
        let [a, mut b, mut c] = [triangle[0], triangle[1], triangle[2]];
        let mut area = edge(a.pos, b.pos, c.pos);
        if area == 0.0 || !area.is_finite() {
            continue;
        }
        if area < 0.0 {
            std::mem::swap(&mut b, &mut c);
            area = -area;
        }
        let low = |axis: usize| (a.pos[axis].min(b.pos[axis]).min(c.pos[axis]) * scale).floor().max(0.0) as u32;
        let high = |axis: usize, end: u32| {
            ((a.pos[axis].max(b.pos[axis]).max(c.pos[axis]) * scale).ceil().max(0.0) as u32).min(end)
        };
        for y in low(1)..high(1, height) {
            for x in low(0)..high(0, width) {
                let p = [(x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale];
                let w = [edge(b.pos, c.pos, p), edge(c.pos, a.pos, p), edge(a.pos, b.pos, p)];
                if !(owns(b.pos, c.pos, w[0]) && owns(c.pos, a.pos, w[1]) && owns(a.pos, b.pos, w[2])) {
                    continue;
                }
                let at = |axis: usize| (w[0] * a.uv[axis] + w[1] * b.uv[axis] + w[2] * c.uv[axis]) / area;
                let u = ((at(0) * atlas.width as f32).floor().max(0.0) as u32).min(atlas.width - 1);
                let v = ((at(1) * atlas.height as f32).floor().max(0.0) as u32).min(atlas.height - 1);
                let t = ((v * atlas.width + u) * 4) as usize;
                let Some(texel) = atlas.rgba.get(t..t + 4) else { continue };
                let tint = a.color.to_le_bytes();
                let source: [f32; 4] = std::array::from_fn(|i| f32::from(texel[i]) * f32::from(tint[i]) / 65025.0);
                // The HUD shader's `discard`.
                if source[3] < 0.004 {
                    continue;
                }
                let o = ((y * width + x) * 4) as usize;
                for i in 0..4 {
                    let under = f32::from(out[o + i]) / 255.0;
                    let over = if i == 3 { source[3] } else { source[i] * source[3] };
                    out[o + i] = ((over + under * (1.0 - source[3])) * 255.0).round() as u8;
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
    fn a_quad_blends_every_pixel_once() {
        let atlas = Atlas { rgba: &[255, 255, 255, 255], width: 1, height: 1 };
        let corner = |x, y| Vertex { pos: [x, y], uv: [0.0, 0.0], color: 0x8000_00FF };
        let p = [corner(0.0, 0.0), corner(0.0, 2.0), corner(2.0, 2.0), corner(2.0, 0.0)];
        let quad = [p[0], p[1], p[2], p[0], p[2], p[3]];
        let pixels = draw(&quad, &atlas, 4, 4, 2.0);
        // Half-transparent red, once on each pixel, the diagonal included.
        assert!(pixels.chunks(4).all(|c| c == [128, 0, 0, 128]), "{pixels:?}");
    }
}
