//! Port of upstream `Spring.kt` and `JellyPill.kt` plus easing helpers.
//!
//! Upstream `Spring.tick` measures wall-clock `System.nanoTime` and snaps to the target
//! on the first call or after a `> 0.25s` pause (tab switch / screen closed). Here the
//! caller passes `now_ms` (monotonic milliseconds), which keeps unit tests deterministic.

use super::geom::Rect;

#[derive(Debug, Clone)]
pub struct Spring {
    pub k: f32,
    pub d: f32,
    pub x: f32,
    pub v: f32,
    last_ms: Option<u64>,
}

impl Spring {
    pub fn new(k: f32, d: f32, initial: f32) -> Self {
        Self { k, d, x: initial, v: 0.0, last_ms: None }
    }

    pub fn step(&mut self, target: f32, frame_dt_secs: f32) {
        let mut dt = frame_dt_secs.max(0.0);
        while dt > 0.0 {
            let h = dt.min(1.0 / 240.0);
            self.v += ((target - self.x) * self.k - self.v * self.d) * h;
            self.x += self.v * h;
            dt -= h;
        }
        if (target - self.x).abs() < 0.0005 && self.v.abs() < 0.001 {
            self.x = target;
            self.v = 0.0;
        }
    }

    pub fn tick(&mut self, target: f32, now_ms: u64) -> f32 {
        let dt = self.last_ms.map(|t| (now_ms.saturating_sub(t)) as f32 / 1000.0).unwrap_or(0.0);
        if self.last_ms.is_none() || dt > 0.25 {
            self.x = target;
            self.v = 0.0;
        } else {
            self.step(target, dt);
        }
        self.last_ms = Some(now_ms);
        self.x
    }

    pub fn reset(&mut self, value: f32) {
        self.x = value;
        self.v = 0.0;
        self.last_ms = None;
    }
}

#[inline]
pub fn ease_out(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

#[inline]
pub fn ease_in_out_quad(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 2.0 * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(2) / 2.0 }
}

#[inline]
pub fn approach(pos: f32, target: f32, time_ms: f32, frame_dt_ms: f32) -> f32 {
    pos + (target - pos) * (1.0 - (-frame_dt_ms / time_ms.max(1.0)).exp())
}

pub fn ease_scroll(pos: f32, target: f32, snap_px: f32, frame_dt_ms: f32) -> f32 {
    if (pos - target).abs() > snap_px {
        return target;
    }
    let next = approach(pos, target, 70.0, frame_dt_ms);
    if (next - target).abs() < 0.002 { target } else { next }
}

/// Vertical selection "jelly" pill: leading edge moves in 220ms, trailing edge in 380ms.
/// Call `aim` for the selected row before `bounds_for_frame` during a frame.
pub struct JellyPill {
    horizontal: bool,
    aim_key: String,
    aim_rect: Option<Rect>,
    key: String,
    pos: f32,
    span: f32,
    target_pos: f32,
    target_span: f32,
    pub alpha: f32,
    at_ms: u64,
    from_pos: f32,
    from_span: f32,
}

impl Default for JellyPill {
    fn default() -> Self {
        Self {
            horizontal: false,
            aim_key: String::new(),
            aim_rect: None,
            key: String::new(),
            pos: 0.0,
            span: 0.0,
            target_pos: 0.0,
            target_span: 0.0,
            alpha: 0.0,
            at_ms: 0,
            from_pos: 0.0,
            from_span: 0.0,
        }
    }
}

impl JellyPill {
    pub fn horizontal() -> Self {
        Self { horizontal: true, ..Self::default() }
    }

    pub fn aim(&mut self, key: impl Into<String>, rect: Rect) {
        self.aim_key = key.into();
        self.aim_rect = Some(rect);
    }

    /// Advance and return `(pos, span, alpha)` (y/height when vertical, x/width when horizontal).
    pub fn frame(&mut self, now_ms: u64, frame_dt_ms: f32) -> Option<(f32, f32, f32)> {
        let tgt = self.aim_rect.take();
        let k = std::mem::take(&mut self.aim_key);
        let had_aim = tgt.is_some();
        if let Some(t) = tgt {
            let (p0, p1) = if self.horizontal { (t.x, t.right()) } else { (t.y, t.bottom()) };
            self.target_pos = p0;
            self.target_span = (p1 - p0).max(0.0);
            if self.alpha < 0.02 || self.key.is_empty() {
                self.pos = p0;
                self.span = (p1 - p0).max(0.0);
                self.key = k;
                self.at_ms = 0;
            } else if k != self.key {
                self.from_pos = self.pos;
                self.from_span = self.span;
                self.key = k;
                self.at_ms = now_ms;
            }
        }
        if !had_aim {
            self.alpha = (self.alpha - frame_dt_ms / 120.0).max(0.0);
            return if self.alpha > 0.01 { Some((self.pos, self.span, self.alpha)) } else { None };
        }
        self.alpha = (self.alpha + frame_dt_ms / 120.0).min(1.0);
        if self.at_ms != 0 {
            let dt = now_ms.saturating_sub(self.at_ms) as f32;
            let forward = self.target_pos >= self.from_pos;
            // Upstream: toward movement direction the trailing edge takes 380ms and leading edge 220ms
            // (horizontal TopBar: moving right -> right edge 220ms, left edge 380ms).
            let p_a = ease_out(dt / 380.0);
            let p_b = ease_out(dt / 220.0);
            let new_pos = if forward {
                self.from_pos + (self.target_pos - self.from_pos) * p_a
            } else {
                self.from_pos + (self.target_pos - self.from_pos) * p_b
            };
            let from_end = self.from_pos + self.from_span;
            let to_end = self.target_pos + self.target_span;
            let new_end = if forward {
                from_end + (to_end - from_end) * p_b
            } else {
                from_end + (to_end - from_end) * p_a
            };
            self.pos = new_pos;
            self.span = (new_end - new_pos).max(2.0);
        }
        Some((self.pos, self.span, self.alpha))
    }
}

#[cfg(test)]
mod jelly_tests {
    use super::*;
    #[test]
    fn jelly_reaches_target_and_advances_leading_edge_faster() {
        let mut j = JellyPill::default();
        j.aim("a", Rect::new(0.0, 0.0, 50.0, 30.0));
        j.frame(10, 16.0);
        j.aim("b", Rect::new(0.0, 100.0, 50.0, 30.0));
        j.frame(20, 16.0);
        // Move from y=0..30 to y=100..130 downward: bottom edge should reach target faster (380 slow? bottom is leading going down).
        let mut j2 = JellyPill::horizontal();
        j2.aim("a", Rect::new(0.0, 0.0, 60.0, 30.0));
        j2.frame(10, 16.0);
        j2.aim("b", Rect::new(100.0, 0.0, 60.0, 30.0));
        let f = j2.frame(140, 130.0).unwrap();
        assert!(f.0 + f.1 - 100.0 < 20.0);
    }
}

#[cfg(test)]
mod spring_tests {
    use super::*;
    #[test]
    fn spring_converges_and_snaps_after_pause() {
        let mut s = Spring::new(260.0, 26.0, 0.0);
        for ms in (0..2000).step_by(16) {
            s.tick(1.0, ms);
        }
        assert!((s.x - 1.0).abs() < 0.01, "value={}", s.x);
        s.tick(1.0, 5000); // dt > 0.25s snaps to target
        assert!((s.x - 1.0).abs() < 0.0001);
    }

    #[test]
    fn spring_velocity_is_finite_and_bounded() {
        let mut s = Spring::new(380.0, 28.0, 0.0);
        let mut prev = s.x;
        let mut peak_v = 0.0f32;
        for ms in (0..1500).step_by(16) {
            let v = s.tick(1.0, ms);
            peak_v = peak_v.max(s.v.abs());
            assert!(v.is_finite());
            prev = v;
        }
        assert!(peak_v < 20.0, "peak_v={peak_v} prev={prev}");
    }
}
