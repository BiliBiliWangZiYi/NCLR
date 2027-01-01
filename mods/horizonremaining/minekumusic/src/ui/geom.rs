//! Logical rectangles and a 2D affine matrix stack used to emulate upstream's
//! `pushTranslate` / `pushRotate` / `pushScale` on Horizon's vertex-based `DrawContext`.

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };

    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 { self.x + self.w }
    pub fn bottom(self) -> f32 { self.y + self.h }
    pub fn center_x(self) -> f32 { self.x + self.w * 0.5 }
    pub fn center_y(self) -> f32 { self.y + self.h * 0.5 }

    pub fn contains(self, px: f32, py: f32) -> bool {
        self.w > 0.0 && self.h > 0.0 && px >= self.x && px <= self.right() && py >= self.y && py <= self.bottom()
    }

    pub fn scaled_about_center(self, k: f32) -> Self {
        Self::new(
            self.x + self.w * (1.0 - k) * 0.5,
            self.y + self.h * (1.0 - k) * 0.5,
            self.w * k,
            self.h * k,
        )
    }

    pub fn expand(self, dx: f32, dy: f32) -> Self {
        Self::new(self.x - dx, self.y - dy, (self.w + dx * 2.0).max(0.0), (self.h + dy * 2.0).max(0.0))
    }

    pub fn intersect(self, o: Self) -> Self {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let r = self.right().min(o.right());
        let b = self.bottom().min(o.bottom());
        Self::new(x, y, (r - x).max(0.0), (b - y).max(0.0))
    }

    pub fn lerp(self, o: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self::new(
            self.x + (o.x - self.x) * t,
            self.y + (o.y - self.y) * t,
            self.w + (o.w - self.w) * t,
            self.h + (o.h - self.h) * t,
        )
    }
}

/// Row-vector 2D affine matrix `[x, y, 1] * M`, where `m` is `[a, b, tx, ty, c, d]` mapped as
/// `x' = a*x + c*y + tx`, `y' = b*x + d*y + ty`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat2 {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Default for Mat2 {
    fn default() -> Self { Self::IDENTITY }
}

impl Mat2 {
    pub const IDENTITY: Self = Self { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 };

    pub fn apply(self, x: f32, y: f32) -> (f32, f32) {
        (self.a * x + self.c * y + self.tx, self.b * x + self.d * y + self.ty)
    }

    /// Post-compose `other` so it applies in local (pre-transformed) space, like a canvas push.
    pub fn then(self, o: Self) -> Self {
        Self {
            a: self.a * o.a + self.c * o.b,
            b: self.b * o.a + self.d * o.b,
            c: self.a * o.c + self.c * o.d,
            d: self.b * o.c + self.d * o.d,
            tx: self.a * o.tx + self.c * o.ty + self.tx,
            ty: self.b * o.tx + self.d * o.ty + self.ty,
        }
    }

    pub fn translated(tx: f32, ty: f32) -> Self {
        Self { tx, ty, ..Self::IDENTITY }
    }

    pub fn scaled_about(sx: f32, sy: f32, cx: f32, cy: f32) -> Self {
        Self { a: sx, b: 0.0, c: 0.0, d: sy, tx: cx - cx * sx, ty: cy - cy * sy }
    }

    pub fn rotated_about_deg(deg: f32, cx: f32, cy: f32) -> Self {
        let rad = deg.to_radians();
        let (s, co) = rad.sin_cos();
        Self { a: co, b: s, c: -s, d: co, tx: cx - co * cx + s * cy, ty: cy - s * cx - co * cy }
    }

    pub fn map_rect(self, r: Rect) -> Rect {
        let pts = [
            self.apply(r.x, r.y),
            self.apply(r.right(), r.y),
            self.apply(r.right(), r.bottom()),
            self.apply(r.x, r.bottom()),
        ];
        let min_x = pts.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
        let max_x = pts.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
        let min_y = pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let max_y = pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        Rect::new(min_x, min_y, max_x - min_x, max_y - min_y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotate_and_translate_matches_composition_order() {
        let m = Mat2::IDENTITY.then(Mat2::translated(100.0, 50.0)).then(Mat2::rotated_about_deg(90.0, 0.0, 0.0));
        let (x, y) = m.apply(10.0, 0.0);
        assert!((x - 100.0).abs() < 1e-4 && (y - 60.0).abs() < 1e-4, "got {x},{y}");
        let r = m.map_rect(Rect::new(-10.0, -10.0, 20.0, 20.0));
        assert!((r.center_x() - 100.0).abs() < 1e-3 && (r.center_y() - 50.0).abs() < 1e-3);
    }
}
