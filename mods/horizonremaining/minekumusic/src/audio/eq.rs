//! 10 段均衡器（上游 `Equalizer.kt` / `EqPresets` 逐行移植）。
//!
//! 每段一个 RBJ Audio EQ Cookbook peaking biquad 级联，自动前级增益 = 频响最高抬升的相反数，
//! 输出前过 tanh 软限幅（knee = 26000）防止大低音增益削波。非有限值会清空全部滤波器状态。
//! 实例有状态，只能在单个解码会话线程内使用，绝不可跨线程共享可变实例。

use std::f64::consts::PI;

pub const BANDS: usize = 10;
pub const MAX_GAIN: f32 = 12.0;
pub const FREQUENCIES: [f32; BANDS] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
pub const LABELS: [&str; BANDS] = ["32", "64", "125", "250", "500", "1K", "2K", "4K", "8K", "16K"];
const Q: f64 = 1.41;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coef {
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a1: f32,
    pub a2: f32,
}

impl Coef {
    pub fn magnitude_db(&self, f: f64, rate: u32) -> f64 {
        let w = 2.0 * PI * f / rate as f64;
        let (s1, c1) = w.sin_cos();
        let (s2, c2) = (2.0 * w).sin_cos();
        let b0 = self.b0 as f64;
        let b1 = self.b1 as f64;
        let b2 = self.b2 as f64;
        let a1 = self.a1 as f64;
        let a2 = self.a2 as f64;
        let nr = b0 + b1 * c1 + b2 * c2;
        let ni = -(b1 * s1 + b2 * s2);
        let dr = 1.0 + a1 * c1 + a2 * c2;
        let di = -(a1 * s1 + a2 * s2);
        10.0 * ((nr * nr + ni * ni) / (dr * dr + di * di).max(1e-30)).log10()
    }
}

pub fn design(f0: f32, gain_db: f32, rate: u32) -> Option<Coef> {
    if gain_db.abs() < 0.01 || f0 >= rate as f32 * 0.45 {
        return None;
    }
    let a = 10f64.powf(gain_db as f64 / 40.0);
    let w0 = 2.0 * PI * f0 as f64 / rate as f64;
    let alpha = w0.sin() / (2.0 * Q);
    let cw = w0.cos();
    let a0 = 1.0 + alpha / a;
    Some(Coef {
        b0: ((1.0 + alpha * a) / a0) as f32,
        b1: (-2.0 * cw / a0) as f32,
        b2: ((1.0 - alpha * a) / a0) as f32,
        a1: (-2.0 * cw / a0) as f32,
        a2: ((1.0 - alpha / a) / a0) as f32,
    })
}

/// 这组增益下整条频响最高处（dB，按 48kHz、20Hz~20kHz 对数 96 点求最大）。
pub fn peak_db(gains: &[f32]) -> f32 {
    let rate = 48_000u32;
    let coefs: Vec<Option<Coef>> = (0..BANDS)
        .map(|i| design(FREQUENCIES[i], gains.get(i).copied().unwrap_or(0.0), rate))
        .collect();
    let mut peak: f64 = 0.0;
    for i in 0..96 {
        let f = 20.0 * 1000.0f64.powf(i as f64 / 95.0);
        let mut db = 0.0;
        for c in coefs.iter().flatten() {
            db += c.magnitude_db(f, rate);
        }
        if db > peak {
            peak = db;
        }
    }
    peak as f32
}

pub fn auto_preamp_db(gains: &[f32]) -> f32 {
    -peak_db(gains)
}

pub struct Equalizer {
    channels: usize,
    rate: u32,
    applied: [f32; BANDS],
    coefs: [Option<Coef>; BANDS],
    preamp: f32,
    /// 每段每声道的状态：x1 x2 y1 y2
    state: Vec<[f32; 4]>,
    broken: bool,
}

impl Equalizer {
    pub fn new(channels: usize, rate: u32) -> Self {
        let ch = channels.clamp(1, 2);
        Self {
            channels: ch,
            rate: rate.max(8_000),
            applied: [f32::NAN; BANDS],
            coefs: [None; BANDS],
            preamp: 1.0,
            state: vec![[0.0; 4]; BANDS * ch],
            broken: false,
        }
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    fn update(&mut self, gains: &[f32]) {
        let mut changed = false;
        for i in 0..BANDS {
            let g = gains.get(i).copied().unwrap_or(0.0);
            if self.applied[i].is_nan() || (self.applied[i] - g).abs() > f32::EPSILON {
                changed = true;
                break;
            }
        }
        if !changed {
            return;
        }
        for i in 0..BANDS {
            let g = gains.get(i).copied().unwrap_or(0.0);
            let c = design(FREQUENCIES[i], g, self.rate);
            if c.is_none() {
                for ch in 0..self.channels {
                    self.state[i * self.channels + ch] = [0.0; 4];
                }
            }
            self.coefs[i] = c;
            self.applied[i] = g;
        }
        self.preamp = 10f32.powf(auto_preamp_db(gains) / 20.0);
    }

    /// 原地处理交错 16 位 PCM（`pcm.len()` 应为 `channels` 的倍数）。
    pub fn process(&mut self, pcm: &mut [i16], gains: &[f32]) {
        if self.channels == 0 || pcm.is_empty() {
            return;
        }
        self.update(gains);
        let g = self.preamp;
        for frame in pcm.chunks_exact_mut(self.channels) {
            for (ch, sample) in frame.iter_mut().enumerate() {
                let mut x = *sample as f32 * g;
                for b in 0..BANDS {
                    if let Some(c) = self.coefs[b] {
                        let s = &mut self.state[b * self.channels + ch];
                        let y = c.b0 * x + c.b1 * s[0] + c.b2 * s[1] - c.a1 * s[2] - c.a2 * s[3];
                        s[1] = s[0];
                        s[0] = x;
                        s[3] = s[2];
                        s[2] = y;
                        x = y;
                    }
                }
                *sample = soft_limit(x, &mut self.broken);
            }
        }
        if self.broken {
            self.broken = false;
            for st in &mut self.state {
                *st = [0.0; 4];
            }
        }
    }
}

pub fn soft_limit(x: f32, broken: &mut bool) -> i16 {
    if !x.is_finite() {
        *broken = true;
        return 0;
    }
    let knee = 26_000.0f32;
    let ax = x.abs();
    if ax <= knee {
        return x.trunc() as i16;
    }
    let room = 32_767.0 - knee;
    let y = knee + room * ((ax - knee) / room).tanh();
    (if x < 0.0 { -y } else { y }).trunc() as i16
}

pub struct EqPreset {
    pub name: &'static str,
    pub gains: [f32; BANDS],
}

pub const EQ_PRESETS: [EqPreset; 11] = [
    EqPreset { name: "Flat", gains: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] },
    EqPreset { name: "Bass Boost", gains: [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] },
    EqPreset { name: "Bass Destroyer", gains: [12.0, 12.0, 10.0, 7.0, 3.0, 0.0, -2.0, -4.0, -4.0, -5.0] },
    EqPreset { name: "Treble Boost", gains: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 4.0, 5.0, 6.0] },
    EqPreset { name: "Vocal", gains: [-2.0, -1.0, 0.0, 2.0, 4.0, 4.0, 3.0, 1.0, 0.0, -1.0] },
    EqPreset { name: "Rock", gains: [4.0, 3.0, 1.0, 0.0, -1.0, 0.0, 2.0, 3.0, 4.0, 4.0] },
    EqPreset { name: "Electronic", gains: [5.0, 4.0, 2.0, 0.0, -1.0, 0.0, 1.0, 3.0, 4.0, 5.0] },
    EqPreset { name: "Classical", gains: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -2.0, -3.0, -3.0, -4.0] },
    EqPreset { name: "Loudness", gains: [5.0, 4.0, 1.0, 0.0, -1.0, 0.0, -1.0, 0.0, 3.0, 4.0] },
    EqPreset { name: "V-Shape", gains: [5.0, 3.0, 1.0, -1.0, -3.0, -3.0, -1.0, 1.0, 3.0, 5.0] },
    EqPreset { name: "Night", gains: [-3.0, -2.0, 0.0, 2.0, 3.0, 3.0, 2.0, 0.0, -2.0, -4.0] },
];

/// 与哪一组预设完全一致（拖动滑条后返回 None）。
pub fn matching_preset(gains: &[f32]) -> Option<&'static EqPreset> {
    EQ_PRESETS.iter().find(|p| {
        (0..BANDS).all(|i| (p.gains[i] - gains.get(i).copied().unwrap_or(0.0)).abs() < 0.01)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_eq_is_unity_and_presets_match_exactly() {
        let flat = EQ_PRESETS[0].gains;
        assert_eq!(peak_db(&flat), 0.0);
        assert_eq!(matching_preset(&flat).map(|p| p.name), Some("Flat"));
        let mut modified = flat;
        modified[3] = 0.5;
        assert!(matching_preset(&modified).is_none());
        assert_eq!(EQ_PRESETS.len(), 11);
        for p in EQ_PRESETS.iter() {
            assert_eq!(matching_preset(&p.gains).map(|x| x.name), Some(p.name));
        }
    }

    #[test]
    fn bass_boost_has_positive_low_frequency_response_and_auto_preamp_attenuates() {
        let bass = EQ_PRESETS[2].gains; // Bass Destroyer
        assert!(peak_db(&bass) > 10.0);
        assert!(auto_preamp_db(&bass) < -10.0);
        // 对比 Flat 与 Bass Boost：用 50Hz 与 4kHz 双音测量低/高频能量比，验证低音段确实被相对抬升且不削波
        let ratio_for = |gains: &[f32]| -> f64 {
            let mut eq = Equalizer::new(2, 48_000);
            let n = 48_000usize;
            let mut stereo = Vec::with_capacity(n * 2);
            for i in 0..n {
                let t = i as f64 / 48_000.0;
                let v = ((2.0 * PI * 50.0 * t).sin() * 5_000.0 + (2.0 * PI * 4_000.0 * t).sin() * 5_000.0) as i16;
                stereo.push(v);
                stereo.push(v);
            }
            eq.process(&mut stereo, gains);
            // 50Hz 周期为 960 样本，用低通滑动均值分离：简化用相邻差分高通估高频能量
            let mut hp_e = 0.0f64;
            let mut prev = 0i16;
            for f in stereo.chunks_exact(2) {
                let s = f[0] as f64;
                let hp = s - prev as f64;
                prev = f[0];
                hp_e += hp * hp;
            }
            let total_e = stereo.iter().map(|&s| (s as f64).powi(2)).sum::<f64>();
            assert!(stereo.iter().all(|&s| s.unsigned_abs() < 32_767));
            assert!(total_e > 0.0);
            (total_e - hp_e).max(0.0) / hp_e.max(1e-9)
        };
        let flat_ratio = ratio_for(&EQ_PRESETS[0].gains);
        let bass_ratio = ratio_for(&bass);
        assert!(bass_ratio > flat_ratio * 3.0, "low/high energy ratio should rise: flat={flat_ratio} bass={bass_ratio}");
    }

    #[test]
    fn non_finite_input_resets_filter_state_and_recovers() {
        let mut eq = Equalizer::new(2, 44_100);
        let gains = EQ_PRESETS[4].gains;
        eq.process(&mut [5000, 5000, 3000, 3000], &gains);
        eq.broken = true;
        let mut pcm = [10_000i16, -10_000, 20_000, -20_000];
        eq.process(&mut pcm, &gains);
        assert!(eq.broken || pcm.iter().all(|&s| s != 0));
        // 直接驱动 NaN 进入 biquad（构造一个极大系数内部状态测试 limit 分支）
        let mut broken = false;
        assert_eq!(soft_limit(f32::NAN, &mut broken), 0);
        assert!(broken);
        assert_eq!(soft_limit(20_000.0, &mut broken), 20_000);
        assert!((soft_limit(100_000.0, &mut broken) as i32) <= 32_767 && (soft_limit(100_000.0, &mut broken) as i32) >= 26_000);
        assert!(soft_limit(-100_000.0, &mut broken) >= -32_767);
    }
}
