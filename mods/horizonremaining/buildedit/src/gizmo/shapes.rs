//! Handles as triangles on the screen: every [`Shape`] is seen through the camera of the frame and
//! laid down flat, in one colour, with an edge that fades over one pixel. Heads and knobs have
//! their size on the screen, however near they are.
use crate::api::Shape;
use glam::{DVec2, DVec3, Mat4};

/// A corner as the shader takes it: where on the screen (-1 to 1, up is 1), and its colour.
pub const CORNER: usize = 12;
/// What sets white knobs off from snow, in points round them.
const RIM: (f64, [u8; 3], f64) = (1.0, [24, 24, 24], 0.55);
type Rgba = [u8; 4];

struct Paint<'a> {
    out: &'a mut Vec<u8>,
    view: Mat4,
    eye: DVec3,
    /// Half the picture, in pixels.
    half: DVec2,
    /// Pixels in a point.
    point: f64,
}

fn normal(way: DVec2) -> DVec2 {
    DVec2::new(way.y, -way.x).normalize_or_zero()
}
/// The way out of a corner between two sides, longer where they turn.
fn corner(a: DVec2, b: DVec2) -> DVec2 {
    let m = (a + b).normalize_or(a);
    m / m.dot(a).max(0.4)
}
fn fade(c: Rgba) -> Rgba {
    [c[0], c[1], c[2], 0]
}

impl Paint<'_> {
    /// In pixels from the middle; None behind the camera.
    fn see(&self, p: DVec3) -> Option<DVec2> {
        let c = self.view * (p - self.eye).as_vec3().extend(1.0);
        (c.w > 0.02).then(|| DVec2::new(f64::from(c.x / c.w), f64::from(c.y / c.w)) * self.half)
    }
    fn put(&mut self, p: DVec2, c: Rgba) {
        let p = (p / self.half).as_vec2();
        self.out.extend(p.x.to_le_bytes());
        self.out.extend(p.y.to_le_bytes());
        self.out.extend(c);
    }
    fn three(&mut self, p: [DVec2; 3], c: [Rgba; 3]) {
        (0..3).for_each(|i| self.put(p[i], c[i]));
    }
    /// From one side to the other: a, b along the first, c, d along the second.
    fn four(&mut self, [a, b, c, d]: [DVec2; 4], [i, j, k, l]: [Rgba; 4]) {
        self.three([a, b, c], [i, j, k]);
        self.three([b, d, c], [j, l, k]);
    }
    /// A line through points, `wide` pixels across.
    fn line(&mut self, p: &[DVec2], closed: bool, wide: f64, c: Rgba) {
        let (n, solid, clear) = (p.len(), (wide - 1.0).max(0.0) / 2.0, fade(c));
        if n < 2 {
            return;
        }
        let way = |i: usize| normal(p[(i + 1) % n] - p[i % n]);
        let out = |i: usize| match (closed, i) {
            (false, 0) => way(0),
            (false, i) if i == n - 1 => way(n - 2),
            _ => corner(way((i + n - 1) % n), way(i)),
        };
        let rows = |at: DVec2, o: DVec2| [at - o * (solid + 1.0), at - o * solid, at + o * solid, at + o * (solid + 1.0)];
        for i in 0..if closed { n } else { n - 1 } {
            let (a, b) = (rows(p[i], out(i)), rows(p[(i + 1) % n], out((i + 1) % n)));
            self.four([a[0], b[0], a[1], b[1]], [clear, clear, c, c]);
            self.four([a[1], b[1], a[2], b[2]], [c; 4]);
            self.four([a[2], b[2], a[3], b[3]], [c, c, clear, clear]);
        }
    }
    /// A surface without hollows.
    fn fill(&mut self, p: &[DVec2], c: Rgba) {
        let n = p.len();
        let around: f64 = (0..n).map(|i| p[i].perp_dot(p[(i + 1) % n])).sum();
        // Seen from behind its corners go round the other way.
        let side = if around < 0.0 { -0.5 } else { 0.5 };
        let out: Vec<DVec2> = (0..n).map(|i| corner(normal(p[i] - p[(i + n - 1) % n]), normal(p[(i + 1) % n] - p[i])) * side).collect();
        for i in 1..n.max(1) - 1 {
            self.three([p[0] - out[0], p[i] - out[i], p[i + 1] - out[i + 1]], [c; 3]);
        }
        for (i, j) in (0..n).map(|i| (i, (i + 1) % n)) {
            self.four([p[i] - out[i], p[j] - out[j], p[i] + out[i], p[j] + out[j]], [c, c, fade(c), fade(c)]);
        }
    }
    /// A disc or an upright square round a place on the screen.
    fn knob(&mut self, at: DVec2, half: f64, round: bool, c: Rgba) {
        // Edges on whole pixels.
        let (at, half) = if round { (at, half) } else { (at.round(), half.round()) };
        let n = if round { 32 } else { 4 };
        let p: Vec<_> = (0..n).map(|i| {
            let a = DVec2::from_angle((f64::from(i) + 0.5) / f64::from(n) * std::f64::consts::TAU);
            at + if round { a * half } else { a.signum() * half }
        }).collect();
        self.fill(&p, c);
    }
    fn shape(&mut self, shape: &Shape) {
        match *shape {
            Shape::Arrow { from, tip, width, head: (long, half), rgba } => {
                let (Some(a), Some(b)) = (self.see(from), self.see(tip)) else { return };
                let way = (b - a).normalize_or_zero();
                // One that is seen nearly from its end has a smaller head.
                let size = ((b - a).length() * 0.6 / (long * self.point)).min(1.0);
                let (neck, side) = (b - way * long * self.point * size, normal(way) * half * self.point * size);
                self.line(&[a, neck + way], false, width * self.point, rgba);
                self.fill(&[neck - side, b, neck + side], rgba);
            }
            Shape::Arc { at, u, v, from, to, width, rgba } => {
                let n = ((to - from).abs() / std::f64::consts::TAU * 128.0).ceil().max(2.0) as usize;
                let p: Vec<_> = (0..=n).map_while(|i| self.see(at + DVec2::from_angle(from + (to - from) * i as f64 / n as f64).to_array().into_iter().zip([u, v]).map(|(k, w)| w * k).sum::<DVec3>())).collect();
                if p.len() == n + 1 {
                    let round = (to - from).abs() > std::f64::consts::TAU - 1e-6;
                    self.line(if round { &p[..n] } else { &p }, round, (width * self.point).max(1.0), rgba);
                }
            }
            Shape::Square { at, u, v, rgba } => {
                if let [Some(a), Some(b), Some(c), Some(d)] = [at, at + u, at + u + v, at + v].map(|p| self.see(p)) {
                    self.fill(&[a, b, c, d], rgba);
                }
            }
            Shape::Knob { at, half, round, rim, rgba } => {
                let Some(at) = self.see(at) else { return };
                if rim {
                    let (wide, [r, g, b], part) = RIM;
                    self.knob(at, (half + wide) * self.point, round, [r, g, b, (f64::from(rgba[3]) * part) as u8]);
                }
                self.knob(at, half * self.point, round, rgba);
            }
        }
    }
}
/// The triangles of the shapes, the first ones furthest back, [`CORNER`] bytes for each corner. `size`
/// is the picture's, in pixels.
pub fn paint(shapes: &[Shape], view_proj: [f32; 16], eye: [f64; 3], size: [f64; 2]) -> Vec<u8> {
    let mut out = Vec::with_capacity(shapes.len() * CORNER * 256);
    let mut p = Paint { out: &mut out, view: Mat4::from_cols_array(&view_proj), eye: DVec3::from_array(eye), half: DVec2::from_array(size) / 2.0, point: size[1] / 900.0 };
    shapes.iter().for_each(|s| p.shape(s));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Square pixels covered, as each triangle's area times its alpha.
    fn area(s: Shape) -> f64 {
        let view = Mat4::perspective_infinite_reverse_rh(1.0, 1.0, 0.05) * Mat4::look_to_rh(glam::Vec3::ZERO, glam::Vec3::NEG_Z, glam::Vec3::Y);
        let all = paint(&[s], view.to_cols_array(), [0.0; 3], [900.0; 2]);
        assert_eq!(all.len() % (CORNER * 3), 0);
        let f = |b: &[u8]| f64::from(f32::from_le_bytes(b.try_into().unwrap())) * 450.0;
        all.chunks(CORNER * 3).map(|t| {
            let p: Vec<_> = t.chunks(CORNER).map(|c| (DVec2::new(f(&c[..4]), f(&c[4..8])), f64::from(c[11]) / 255.0)).collect();
            (p[1].0 - p[0].0).perp_dot(p[2].0 - p[0].0).abs() / 2.0 * (p[0].1 + p[1].1 + p[2].1) / 3.0
        }).sum()
    }
    #[test]
    fn heads_and_knobs_are_as_large_near_and_far() {
        for z in [-3.0, -10.0, -400.0] {
            // As long on the screen at each distance.
            let long = 0.3 * z;
            let arrow = |head| area(Shape::Arrow { from: DVec3::new(0.0, 0.0, z), tip: DVec3::new(long, 0.0, z), width: 2.0, head, rgba: [255; 4] });
            let shaft = 0.3 * 450.0 / 0.5_f64.tan() - 16.0;
            assert!((arrow((16.0, 6.0)) / (shaft * 2.0 + 96.0) - 1.0).abs() < 0.05, "{}", arrow((16.0, 6.0)));
            let knob = |round| area(Shape::Knob { at: DVec3::new(0.0, 1.0, z), half: 5.0, round, rim: false, rgba: [255; 4] });
            assert!((knob(false) - 100.0).abs() < 4.0 && (knob(true) - 78.5).abs() < 4.0, "{} {}", knob(false), knob(true));
        }
        assert_eq!(area(Shape::Knob { at: DVec3::new(0.0, 0.0, 10.0), half: 5.0, round: true, rim: true, rgba: [200; 4] }), 0.0, "behind the camera");
    }
    #[test]
    fn a_ring_is_as_wide_as_it_says_everywhere() {
        let (r, width) = (3.0, 4.0);
        let ring = |to: f64| area(Shape::Arc { at: DVec3::new(0.0, 0.0, -10.0), u: DVec3::X * r, v: DVec3::Y * r, from: 0.0, to, width, rgba: [200, 200, 200, 255] });
        let long = std::f64::consts::TAU * r * 450.0 / 0.5_f64.tan() / 10.0;
        assert!((ring(std::f64::consts::TAU) / (long * width) - 1.0).abs() < 0.01);
        assert!((ring(std::f64::consts::PI) / (long * width / 2.0) - 1.0).abs() < 0.02);
    }
}
