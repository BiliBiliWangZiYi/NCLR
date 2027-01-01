//! Port of upstream `Dance.kt` and `DanceRender.kt` (beat-grid lock, 16-tap regression, envelope squash & spin).

use std::f32::consts::PI;

pub const TAP_COUNT: usize = 16;
const STRETCH_PEAK: f32 = 0.35;
const BOUNCE_DEPTH: f32 = 0.2;
const FIRST_LOCK_MS: f64 = 8000.0;
const FINAL_LOCK_MS: f64 = 30000.0;
const LATENCY_MS: f64 = -60.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DancePose {
    pub spin_deg: f32,
    pub squash: f32,
}

#[derive(Debug)]
pub struct DanceState {
    pub enabled: bool,
    pub spin: bool,
    pub amount: f32,
    pub spin_speed: f32,
    pub offset_ms: i32,
    pub auto: bool,
    pub tap: bool,

    period_ms: f64,
    grid_ms: f64,
    lock_level: u8,
    times: Vec<f64>,
    strengths: Vec<f64>,
    song_key: Option<String>,
    last_collect_ms: u64,

    taps: Vec<f64>,
    last_tap_at_ms: u64,
    was_down: bool,
    tapped: bool,
    tap_done_at_ms: u64,

    song_clock: f64,
    clock_valid: bool,
    envelope: f32,
    last_frame_ms: u64,
    spin_angle: f64,
}

impl Default for DanceState {
    fn default() -> Self { Self::new() }
}

impl DanceState {
    pub fn new() -> Self {
        Self {
            enabled: false, spin: false, amount: 1.0, spin_speed: 1.0, offset_ms: 0, auto: true, tap: false,
            period_ms: 0.0, grid_ms: 0.0, lock_level: 0, times: Vec::new(), strengths: Vec::new(), song_key: None,
            last_collect_ms: 0, taps: Vec::new(), last_tap_at_ms: 0, was_down: false, tapped: false, tap_done_at_ms: 0,
            song_clock: 0.0, clock_valid: false, envelope: 0.0, last_frame_ms: 0, spin_angle: 0.0,
        }
    }

    pub fn sync_settings(&mut self, enabled: bool, auto: bool, tap: bool, spin: bool, spin_speed: f32, amount: f32, offset_ms: i32) {
        self.enabled = enabled;
        self.auto = auto;
        self.tap = tap;
        self.spin = spin;
        self.spin_speed = spin_speed.clamp(0.25, 4.0);
        self.amount = amount.clamp(0.2, 2.0);
        self.offset_ms = offset_ms;
    }

    pub fn bpm(&self) -> i32 {
        if self.period_ms > 0.0 { (60000.0 / self.period_ms + 0.5) as i32 } else { 0 }
    }

    fn reset_song(&mut self) {
        self.times.clear();
        self.strengths.clear();
        self.period_ms = 0.0;
        self.grid_ms = 0.0;
        self.lock_level = 0;
        self.clock_valid = false;
        self.taps.clear();
        self.tapped = false;
    }

    fn check_song(&mut self, song_key: Option<&str>) {
        let k = song_key.map(str::to_owned);
        if k != self.song_key {
            self.song_key = k;
            self.reset_song();
        }
    }

    pub fn tap_tick(&mut self, mouse_down: bool, in_game: bool, playing: bool, pos_ms: i64, now_mono_ms: u64) {
        let pressed = mouse_down && !self.was_down;
        self.was_down = mouse_down;
        if !self.enabled || !self.tap || !in_game || !pressed || !playing {
            return;
        }
        let now = now_mono_ms;
        if now.saturating_sub(self.last_tap_at_ms) > 2000 {
            self.taps.clear();
        }
        self.last_tap_at_ms = now;
        self.taps.push(pos_ms as f64);
        if self.taps.len() < TAP_COUNT {
            return;
        }
        let n = self.taps.len();
        let mean_i = (n as f64 - 1.0) * 0.5;
        let mean_t = self.taps.iter().sum::<f64>() / n as f64;
        let mut num = 0.0;
        let mut den = 0.0;
        for i in 0..n {
            num += (i as f64 - mean_i) * (self.taps[i] - mean_t);
            den += (i as f64 - mean_i) * (i as f64 - mean_i);
        }
        let period = num / den;
        self.taps.clear();
        if period < 250.0 || period > 1500.0 {
            return;
        }
        let start = mean_t - mean_i * period + LATENCY_MS;
        self.period_ms = period;
        self.grid_ms = (start % period + period) % period;
        self.lock_level = 2;
        self.tapped = true;
        self.clock_valid = false;
        self.tap_done_at_ms = now;
    }

    pub fn tap_status(&self, now_mono_ms: u64) -> Option<String> {
        if !self.enabled || !self.tap {
            return None;
        }
        if !self.taps.is_empty() && now_mono_ms.saturating_sub(self.last_tap_at_ms) <= 2000 {
            return Some(format!("{} / {}", self.taps.len(), TAP_COUNT));
        }
        if self.tapped && now_mono_ms.saturating_sub(self.tap_done_at_ms) <= 2000 {
            return Some(format!("BPM {}", self.bpm()));
        }
        None
    }

    fn collect(&mut self, now_mono_ms: u64, song_key: Option<&str>, beats: &[(f64, f32)]) {
        self.check_song(song_key);
        if !self.auto || self.lock_level == 2 || now_mono_ms.saturating_sub(self.last_collect_ms) < 500 {
            return;
        }
        self.last_collect_ms = now_mono_ms;
        let last = self.times.last().copied().unwrap_or(-1.0);
        for &(t, s) in beats {
            if t <= last {
                continue;
            }
            self.times.push(t);
            self.strengths.push(s as f64);
        }
        if self.times.len() < 8 {
            return;
        }
        let span = self.times[self.times.len() - 1] - self.times[0];
        if self.lock_level == 0 && span >= FIRST_LOCK_MS {
            if let Some(fit) = self.fit() {
                self.period_ms = fit[0];
                self.grid_ms = fit[1];
                self.lock_level = 1;
            }
        } else if self.lock_level == 1 && span >= FINAL_LOCK_MS {
            if let Some(fit) = self.fit() {
                self.period_ms = fit[0];
                self.grid_ms = fit[1];
                self.lock_level = 2;
            }
        }
    }

    fn fit(&self) -> Option<[f64; 2]> {
        let mut intervals = Vec::with_capacity(self.times.len());
        for i in 1..self.times.len() {
            let mut d = self.times[i] - self.times[i - 1];
            if d <= 0.0 {
                continue;
            }
            while d > 1000.0 { d *= 0.5; }
            while d < 300.0 { d *= 2.0; }
            intervals.push(d);
        }
        if intervals.len() < 6 {
            return None;
        }
        intervals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let rough = intervals[intervals.len() / 2];
        let mut best = rough;
        let mut best_score = -1.0;
        let mut p = rough * 0.97;
        while p <= rough * 1.03 {
            let a = self.alignment(p);
            let score = a[0].hypot(a[1]);
            if score > best_score {
                best_score = score;
                best = p;
            }
            p += 0.05;
        }
        let a = self.alignment(best);
        Some([best, ((a[1].atan2(a[0]) / (2.0 * std::f64::consts::PI) * best) + best) % best])
    }

    fn alignment(&self, period: f64) -> [f64; 2] {
        let mut sx = 0.0;
        let mut sy = 0.0;
        for i in 0..self.times.len() {
            let w = self.strengths[i] * self.strengths[i];
            let a = 2.0 * std::f64::consts::PI * (self.times[i] % period) / period;
            sx += a.cos() * w;
            sy += a.sin() * w;
        }
        [sx, sy]
    }

    pub fn bounce(phase: f32) -> f32 {
        let p = phase.clamp(0.0, 1.0);
        let w = if p < STRETCH_PEAK { 0.5 * p / STRETCH_PEAK } else { 0.5 + 0.5 * (p - STRETCH_PEAK) / (1.0 - STRETCH_PEAK) };
        -(2.0 * std::f64::consts::PI * w as f64).cos() as f32
    }

    pub fn compute(&mut self, now_mono_ms: u64, playing: bool, pos_ms: i64, song_key: Option<&str>, beats: &[(f64, f32)]) -> Option<DancePose> {
        let dt = if self.last_frame_ms == 0 { 0.0 } else { ((now_mono_ms.saturating_sub(self.last_frame_ms)) as f32 / 1000.0).clamp(0.0, 0.1) };
        self.last_frame_ms = now_mono_ms;
        if !self.enabled {
            self.envelope = 0.0;
            self.spin_angle = 0.0;
            return None;
        }
        self.collect(now_mono_ms, song_key, beats);
        if !self.auto && !self.tapped && self.period_ms > 0.0 {
            self.period_ms = 0.0;
            self.lock_level = 0;
        }
        let active = playing && self.period_ms > 0.0;
        self.envelope += ((if active { 1.0 } else { 0.0 }) - self.envelope) * (1.0 - (-dt / 0.25).exp());
        if !active {
            self.clock_valid = false;
        }
        if self.envelope < 0.01 || self.period_ms <= 0.0 {
            self.spin_angle = 0.0;
            return None;
        }
        let pos = pos_ms as f64;
        if !self.clock_valid || (pos - self.song_clock).abs() > 200.0 {
            self.song_clock = pos;
            self.clock_valid = true;
        } else {
            self.song_clock += dt as f64 * 1000.0;
            self.song_clock += ((pos - self.song_clock) * (dt as f64 * 4.0).min(1.0)).max(-dt as f64 * 500.0);
        }
        let beats_f = (self.song_clock + LATENCY_MS + self.offset_ms as f64 - self.grid_ms) / self.period_ms;
        let phase = (beats_f - beats_f.floor()) as f32;
        let squash = 1.0 + BOUNCE_DEPTH * self.amount * self.envelope * Self::bounce(phase);
        if self.spin {
            self.spin_angle = (self.spin_angle + dt as f64 * 1000.0 / self.period_ms * 90.0 * self.spin_speed.clamp(0.1, 8.0) as f64 * self.envelope as f64) % 360.0;
        } else {
            self.spin_angle = 0.0;
        }
        let _ = PI;
        Some(DancePose { spin_deg: self.spin_angle as f32, squash: squash.max(0.2) })
    }

    /// Upstream `DanceRender.squash`: volume-preserving horizontal factor `1/sqrt(squash)`.
    pub fn horizontal_scale(squash: f32) -> f32 {
        1.0 / squash.max(0.05).sqrt()
    }
}

/// Apply Dance pose to a `FrameModelPoseEdit` on its root/body part (keeps feet planted by adjusting y offset).
pub fn apply_to_model(model: &mut mod_api::FrameModelPoseEdit, pose: DancePose) {
    let wide = DanceState::horizontal_scale(pose.squash);
    let root_idx = model.index("root").or_else(|| model.index("body"));
    if let Some(i) = root_idx {
        if let Some(mut p) = model.pose(i) {
            // Upstream rotates and scales around the feet (root origin). ModelPart y grows downward in texels,
            // so scaling y about the pivot naturally keeps the pivot point fixed.
            p.y_rot += pose.spin_deg.to_radians();
            p.x_scale = (p.x_scale * wide).max(0.05);
            p.z_scale = (p.z_scale * wide).max(0.05);
            p.y_scale = (p.y_scale * pose.squash).max(0.05);
            let _ = model.set_pose(i, p);
        }
    }
    // Head gets partial spin so head-only children (hats) follow when root was `body`.
    if root_idx.map(|i| model.name(i)) == Some(Some("body")) {
        if let Some(hi) = model.index("head") {
            if let Some(mut hp) = model.pose(hi) {
                hp.y_rot += pose.spin_deg.to_radians();
                let _ = model.set_pose(hi, hp);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounce_extrema_at_beat_and_stretch_peak() {
        assert!((DanceState::bounce(0.0) + 1.0).abs() < 1e-4);
        assert!((DanceState::bounce(0.35) - 1.0).abs() < 1e-4);
        assert!((DanceState::bounce(1.0) + 1.0).abs() < 1e-4);
        assert!(DanceState::bounce(0.175) > -0.5);
    }

    #[test]
    fn tap_regression_locks_period_and_resets_on_gap() {
        let mut d = DanceState::new();
        d.sync_settings(true, true, true, false, 1.0, 1.0, 0);
        let t0 = 10_000u64;
        for i in 0..TAP_COUNT {
            let now = t0 + i as u64 * 500;
            d.tap_tick(true, true, true, (i * 500) as i64, now);
            d.tap_tick(false, true, true, (i * 500) as i64, now + 20);
        }
        assert!((d.period_ms - 500.0).abs() < 1.0);
        assert_eq!(d.lock_level, 2);
        assert_eq!(d.bpm(), 120);
        assert!(d.tap_status(t0 + 8000).is_some());
        assert!(d.tap_status(t0 + 20_000).is_none());
    }

    #[test]
    fn tap_out_of_range_period_rejected() {
        let mut d = DanceState::new();
        d.sync_settings(true, true, true, false, 1.0, 1.0, 0);
        let t0 = 50_000u64;
        for i in 0..TAP_COUNT {
            d.tap_tick(true, true, true, (i * 100) as i64, t0 + i as u64 * 100);
            d.tap_tick(false, true, true, (i * 100) as i64, t0 + i as u64 * 100 + 10);
        }
        assert_eq!(d.period_ms, 0.0);
        assert!(!d.tapped);
    }

    #[test]
    fn auto_fit_finds_120_bpm_and_final_lock() {
        let mut d = DanceState::new();
        d.sync_settings(true, true, false, false, 1.0, 1.0, 0);
        let mut beats: Vec<(f64, f32)> = (0..40).map(|i| (i as f64 * 500.0, 1.0)).collect();
        d.collect(10_000, Some("a"), &beats[..20]);
        assert!(d.lock_level >= 1);
        assert!((d.period_ms - 500.0).abs() < 5.0);
        beats.extend((40..70).map(|i| (i as f64 * 500.0, 1.0)));
        d.collect(45_000, Some("a"), &beats);
        assert_eq!(d.lock_level, 2);
        assert!((d.period_ms - 500.0).abs() < 5.0);
    }

    #[test]
    fn squash_volume_preserving_and_disabled_returns_none() {
        let mut d = DanceState::new();
        assert!(d.compute(1000, true, 0, Some("x"), &[]).is_none());
        let s = DanceState::horizontal_scale(1.25);
        assert!((s * s * 1.25 - 1.0).abs() < 1e-4);
    }
}
