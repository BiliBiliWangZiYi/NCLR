//! 音频分析：时长探测（不解码全曲）、前 15 秒响度均衡 Meter、32 段 FFT 频谱、鼓点冲击检测。
//! 对应上游 `AudioAnalysis.kt`、`Spectrum.kt` 以及 `MusicPlayer.kt` 内的鼓点/节拍段逻辑。

use std::collections::VecDeque;
use std::f64::consts::PI;

use super::decoder::PcmDecoder;

/// 从压缩流头部直接估算总时长（毫秒，未知返回 0），不做全曲 PCM 解码。
pub fn duration_ms(bytes: &[u8]) -> i64 {
    match super::probe::kind(bytes) {
        "flac" => flac_duration(bytes).unwrap_or(0),
        "ogg-vorbis" => vorbis_duration(bytes).unwrap_or(0),
        "id3" | "mpeg-like" => mp3_duration(bytes).unwrap_or(0),
        _ => 0,
    }
}

fn flac_duration(bytes: &[u8]) -> Option<i64> {
    if bytes.len() < 42 || (bytes[4] & 127) != 0 {
        return None;
    }
    let packed = u64::from_be_bytes(bytes[18..26].try_into().ok()?);
    let rate = packed >> 44;
    let samples = packed & ((1u64 << 36) - 1);
    if !(8_000..=192_000).contains(&rate) || samples == 0 {
        return None;
    }
    let ms = (samples / rate) as i64 * 1000 + ((samples % rate) * 1000 / rate) as i64;
    (1..=86_400_000).contains(&ms).then_some(ms)
}

fn vorbis_duration(bytes: &[u8]) -> Option<i64> {
    if bytes.len() < 27 {
        return None;
    }
    let mut offset = 0usize;
    let mut serial = 0i32;
    let mut rate = 0i64;
    let mut last = -1i64;
    while offset + 27 <= bytes.len() {
        if &bytes[offset..offset + 4] != b"OggS" || bytes[offset + 4] != 0 {
            return None;
        }
        let segments = bytes[offset + 26] as usize;
        let start = offset + 27 + segments;
        if start > bytes.len() {
            return None;
        }
        let mut end = start;
        for i in 0..segments {
            end += bytes[offset + 27 + i] as usize;
        }
        if end > bytes.len() {
            return None;
        }
        let page_serial = i32::from_le_bytes(bytes[offset + 14..offset + 18].try_into().ok()?);
        if offset == 0 {
            if end - start < 30 || bytes[start] != 1 || &bytes[start + 1..start + 7] != b"vorbis" {
                return None;
            }
            rate = i32::from_le_bytes(bytes[start + 12..start + 16].try_into().ok()?) as i64;
            if !(8_000..=192_000).contains(&rate) {
                return None;
            }
            serial = page_serial;
        } else if page_serial != serial {
            return None; // 多路复用或链式流不猜时长
        }
        let granule = i64::from_le_bytes(bytes[offset + 6..offset + 14].try_into().ok()?);
        if granule >= 0 {
            last = granule;
        }
        offset = end;
    }
    if offset != bytes.len() || last <= 0 || rate <= 0 {
        return None;
    }
    let ms = last.checked_mul(1000)? / rate;
    (1..=86_400_000).contains(&ms).then_some(ms)
}

fn mp3_duration(bytes: &[u8]) -> Option<i64> {
    let mut offset = 0usize;
    if bytes.len() >= 10 && &bytes[0..3] == b"ID3" {
        let sz = ((bytes[6] & 0x7f) as usize) << 21
            | ((bytes[7] & 0x7f) as usize) << 14
            | ((bytes[8] & 0x7f) as usize) << 7
            | (bytes[9] & 0x7f) as usize;
        offset = 10 + sz + if bytes[5] & 0x10 != 0 { 10 } else { 0 };
    }
    let mut total_ms = 0.0f64;
    let mut valid_frames = 0usize;
    while offset + 4 <= bytes.len() {
        if bytes[offset] != 0xff || (bytes[offset + 1] & 0xe0) != 0xe0 {
            offset += 1;
            continue;
        }
        let b1 = bytes[offset + 1];
        let b2 = bytes[offset + 2];
        let ver = (b1 >> 3) & 3;
        let layer = (b1 >> 1) & 3;
        let br_idx = (b2 >> 4) & 0x0f;
        let sr_idx = (b2 >> 2) & 3;
        let pad = (b2 >> 1) & 1;
        if ver == 1 || layer == 0 || br_idx == 0 || br_idx == 15 || sr_idx == 3 {
            offset += 1;
            continue;
        }
        const V1L1: [u32; 16] = [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448, 0];
        const V1L2: [u32; 16] = [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 0];
        const V1L3: [u32; 16] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0];
        const V2L1: [u32; 16] = [0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256, 0];
        const V2L23: [u32; 16] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0];
        let v1 = ver == 3;
        let br_kbps = match (v1, layer) {
            (true, 3) => V1L1[br_idx as usize],
            (true, 2) => V1L2[br_idx as usize],
            (true, _) => V1L3[br_idx as usize],
            (false, 3) => V2L1[br_idx as usize],
            (false, _) => V2L23[br_idx as usize],
        };
        let base_sr = [44_100u32, 48_000, 32_000][sr_idx as usize];
        let sr = if ver == 3 {
            base_sr
        } else if ver == 2 {
            base_sr / 2
        } else {
            base_sr / 4
        };
        let samples_per_frame: u32 = if layer == 3 {
            384
        } else if layer == 2 || v1 {
            1152
        } else {
            576
        };
        let frame_size = ((samples_per_frame / 8) * br_kbps * 1000 / sr) as usize + pad as usize;
        if frame_size < 4 || sr == 0 {
            offset += 1;
            continue;
        }
        total_ms += samples_per_frame as f64 * 1000.0 / sr as f64;
        valid_frames += 1;
        offset += frame_size;
    }
    let ms = total_ms as i64;
    (valid_frames > 0 && (1..=86_400_000).contains(&ms)).then_some(ms)
}

/// 门控 RMS 响度计量（非 LUFS）：200ms 窗口，忽略低于 -50dBFS 的静音窗，相对门限为可听均值 10%。
pub struct Meter {
    windows: Vec<f64>,
    energy: f64,
    samples: usize,
    frames: usize,
    window_frames: usize,
    rate: u32,
    channels: usize,
    peak: f64,
}

impl Default for Meter {
    fn default() -> Self {
        Self::new()
    }
}

impl Meter {
    pub fn new() -> Self {
        Self {
            windows: Vec::new(),
            energy: 0.0,
            samples: 0,
            frames: 0,
            window_frames: 1,
            rate: 0,
            channels: 0,
            peak: 0.0,
        }
    }

    pub fn add(&mut self, pcm: &[i16], rate: u32, channels: usize) {
        let ch = channels.clamp(1, 2);
        if rate == 0 {
            return;
        }
        if self.rate != rate || self.channels != ch {
            self.flush();
            self.rate = rate;
            self.channels = ch;
            self.window_frames = (rate / 5).max(1) as usize;
        }
        for frame in pcm.chunks_exact(ch) {
            for &s in frame {
                let amp = s as f64 / 32768.0;
                self.energy += amp * amp;
                self.samples += 1;
                if amp.abs() > self.peak {
                    self.peak = amp.abs();
                }
            }
            self.frames += 1;
            if self.frames >= self.window_frames {
                self.flush();
            }
        }
    }

    fn flush(&mut self) {
        if self.samples > 0 {
            self.windows.push(self.energy / self.samples as f64);
        }
        self.energy = 0.0;
        self.samples = 0;
        self.frames = 0;
    }

    pub fn gain(&mut self) -> Option<f32> {
        self.flush();
        let audible: Vec<f64> = self.windows.iter().copied().filter(|&w| w > 0.00001).collect();
        if audible.is_empty() {
            return if self.windows.is_empty() { None } else { Some(1.0) };
        }
        let avg = audible.iter().sum::<f64>() / audible.len() as f64;
        let rel_gate = avg * 0.1;
        let gated: Vec<f64> = audible.into_iter().filter(|&w| w >= rel_gate).collect();
        let rms = (gated.iter().sum::<f64>() / gated.len().max(1) as f64).sqrt();
        let gain = (0.125 / rms).min(if self.peak > 0.0 { 0.98 / self.peak } else { 1.0 });
        Some(gain.clamp(0.05, 2.0) as f32)
    }
}

/// 后台加载线程调用：最多解码前 15 秒计算固定增益。`cancel` 返回 true 时立即中止。
pub fn loudness_gain(bytes: &[u8], cancel: &dyn Fn() -> bool) -> Option<f32> {
    let (mut dec, _, first) = PcmDecoder::open_bytes(std::sync::Arc::from(bytes), 0, cancel).ok()?;
    let mut pending = first;
    let mut meter = Meter::new();
    let mut elapsed_ms = 0.0f32;
    while elapsed_ms < 15_000.0 {
        if cancel() {
            return None;
        }
        let frame = match pending.take() {
            Some(f) => f,
            None => dec.next_frame(cancel).ok().flatten()?,
        };
        let remaining_frames = (((15_000.0 - elapsed_ms) * frame.rate as f32 / 1000.0) as usize).max(1);
        let avail = frame.samples.len() / frame.channels;
        let take = avail.min(remaining_frames) * frame.channels;
        meter.add(&frame.samples[..take], frame.rate, frame.channels);
        elapsed_ms += take as f32 * 1000.0 / (frame.rate as f32 * frame.channels as f32);
    }
    meter.gain()
}

pub const SPECTRUM_BANDS: usize = 32;
const FFT_N: usize = 1024;
const SPECTRUM_KEEP: usize = 320;

struct SpectrumFrame {
    time_ms: i64,
    bands: [f32; SPECTRUM_BANDS],
}

/// 32 段对数频谱（45Hz ~ 14kHz）：解码线程喂入 PCM，主线程按播放位置无锁快照读取由外层锁保护。
pub struct Spectrum {
    frames: VecDeque<SpectrumFrame>,
    window: Vec<f32>,
    cos_t: Vec<f32>,
    sin_t: Vec<f32>,
    rev: Vec<usize>,
    re: Vec<f32>,
    im: Vec<f32>,
    edges_rate: u32,
    edges: [usize; SPECTRUM_BANDS + 1],
    acc: Vec<f32>,
    fill: usize,
    acc_time_ms: i64,
    reset: bool,
}

impl Default for Spectrum {
    fn default() -> Self {
        Self::new()
    }
}

impl Spectrum {
    pub fn new() -> Self {
        let window: Vec<f32> = (0..FFT_N)
            .map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / (FFT_N - 1) as f64).cos()) as f32)
            .collect();
        let cos_t: Vec<f32> = (0..FFT_N / 2)
            .map(|i| (2.0 * PI * i as f64 / FFT_N as f64).cos() as f32)
            .collect();
        let sin_t: Vec<f32> = (0..FFT_N / 2)
            .map(|i| (2.0 * PI * i as f64 / FFT_N as f64).sin() as f32)
            .collect();
        let rev: Vec<usize> = (0..FFT_N)
            .map(|mut i| {
                let mut r = 0usize;
                let mut bit = 1usize;
                while bit < FFT_N {
                    r = (r << 1) | (i & 1);
                    i >>= 1;
                    bit <<= 1;
                }
                r
            })
            .collect();
        Self {
            frames: VecDeque::new(),
            window,
            cos_t,
            sin_t,
            rev,
            re: vec![0.0; FFT_N],
            im: vec![0.0; FFT_N],
            edges_rate: 0,
            edges: [0; SPECTRUM_BANDS + 1],
            acc: vec![0.0; FFT_N],
            fill: 0,
            acc_time_ms: 0,
            reset: false,
        }
    }

    pub fn clear(&mut self) {
        self.frames.clear();
        self.reset = true;
    }

    fn compute_edges(&mut self, rate: u32) {
        self.edges_rate = rate;
        let lo = 45.0f64;
        let hi = 14_000f64.min(rate as f64 / 2.0 * 0.95);
        for b in 0..=SPECTRUM_BANDS {
            let f = lo * (hi / lo).powf(b as f64 / SPECTRUM_BANDS as f64);
            let bin = ((f * FFT_N as f64 / rate as f64).round() as usize).clamp(1, FFT_N / 2 - 1);
            self.edges[b] = if b == 0 {
                bin
            } else {
                (self.edges[b - 1] + 1).max(bin).min(FFT_N / 2)
            };
        }
    }

    pub fn push(&mut self, time_ms: i64, pcm: &[i16], channels: usize, rate: u32) {
        let ch = channels.max(1);
        let total = pcm.len() / ch;
        if total == 0 || rate == 0 {
            return;
        }
        if rate != self.edges_rate {
            self.compute_edges(rate);
        }
        if self.reset {
            self.reset = false;
            self.fill = 0;
        }
        for i in 0..total {
            let mut sum = 0.0f32;
            for c in 0..ch {
                sum += pcm[i * ch + c] as f32;
            }
            if self.fill == 0 {
                self.acc_time_ms = time_ms + i as i64 * 1000 / rate as i64;
            }
            self.acc[self.fill] = sum / (ch as f32 * 32768.0);
            self.fill += 1;
            if self.fill == FFT_N {
                self.fill = 0;
                self.analyse();
            }
        }
    }

    fn analyse(&mut self) {
        let full = (FFT_N as f32 / 4.0).powi(2);
        for i in 0..FFT_N {
            self.re[self.rev[i]] = self.acc[i] * self.window[i];
            self.im[self.rev[i]] = 0.0;
        }
        self.fft();
        let mut out = [0.0f32; SPECTRUM_BANDS];
        for b in 0..SPECTRUM_BANDS {
            let mut peak = 0.0f32;
            let to = (self.edges[b] + 1).max(self.edges[b + 1]).min(FFT_N / 2);
            for k in self.edges[b]..to {
                let m = self.re[k] * self.re[k] + self.im[k] * self.im[k];
                if m > peak {
                    peak = m;
                }
            }
            let db = 10.0 * (peak / full + 1e-9).log10() + b as f32 * 0.5;
            out[b] = ((db + 50.0) / 50.0).clamp(0.0, 1.0);
        }
        self.frames.push_back(SpectrumFrame { time_ms: self.acc_time_ms, bands: out });
        while self.frames.len() > SPECTRUM_KEEP {
            self.frames.pop_front();
        }
    }

    fn fft(&mut self) {
        let mut size = 2usize;
        while size <= FFT_N {
            let half = size / 2;
            let step = FFT_N / size;
            let mut i = 0usize;
            while i < FFT_N {
                let mut k = 0usize;
                for j in i..i + half {
                    let wr = self.cos_t[k];
                    let wi = -self.sin_t[k];
                    let tr = self.re[j + half] * wr - self.im[j + half] * wi;
                    let ti = self.re[j + half] * wi + self.im[j + half] * wr;
                    self.re[j + half] = self.re[j] - tr;
                    self.im[j + half] = self.im[j] - ti;
                    self.re[j] += tr;
                    self.im[j] += ti;
                    k += step;
                }
                i += size;
            }
            size <<= 1;
        }
    }

    pub fn at(&self, pos_ms: i64) -> Option<[f32; SPECTRUM_BANDS]> {
        let f = self.frames.iter().rev().find(|f| f.time_ms <= pos_ms)?;
        if pos_ms - f.time_ms > 250 {
            return None;
        }
        Some(f.bands)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Beat {
    pub time_ms: i64,
    pub strength: f32,
}

/// 鼓点冲击检测（上游 `decodeLoop` 低频能量突增检测 + `beatPulse` 衰减曲线）。
pub struct BeatDetector {
    low_pass: f32,
    avg_energy: f32,
    last_beat_ms: f32,
    decoded_ms: f32,
    beats: VecDeque<Beat>,
}

impl Default for BeatDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl BeatDetector {
    pub fn new() -> Self {
        Self {
            low_pass: 0.0,
            avg_energy: 0.0,
            last_beat_ms: -1000.0,
            decoded_ms: 0.0,
            beats: VecDeque::new(),
        }
    }

    pub fn reset_at(&mut self, start_ms: f32) {
        self.low_pass = 0.0;
        self.avg_energy = 0.0;
        self.last_beat_ms = -1000.0;
        self.decoded_ms = start_ms;
        self.beats.clear();
    }

    /// 喂入一帧解码后的原始 PCM（在音量均衡、变速、EQ、混响之前调用）。
    pub fn push(&mut self, pcm: &[i16], channels: usize, rate: u32) {
        let ch = channels.max(1);
        let frames = pcm.len() / ch;
        if frames == 0 || rate == 0 {
            return;
        }
        let mut energy = 0.0f32;
        for frame in pcm.chunks_exact(ch) {
            let mut mono = 0.0f32;
            for &s in frame {
                mono += s as f32;
            }
            mono /= ch as f32 * 32768.0;
            self.low_pass += (mono - self.low_pass) * 0.04;
            energy += self.low_pass * self.low_pass;
        }
        energy /= frames as f32;
        let frame_ms = frames as f32 * 1000.0 / rate as f32;
        if self.avg_energy > 0.0
            && energy > self.avg_energy * 1.7
            && energy > 2e-4
            && self.decoded_ms - self.last_beat_ms > 170.0
        {
            let strength = (((energy / self.avg_energy - 1.7) / 2.0) + 0.45).clamp(0.0, 1.0);
            self.beats.push_back(Beat { time_ms: self.decoded_ms as i64, strength });
            while self.beats.len() > 48 {
                self.beats.pop_front();
            }
            self.last_beat_ms = self.decoded_ms;
        }
        self.avg_energy = if self.avg_energy == 0.0 {
            energy
        } else {
            self.avg_energy + (energy - self.avg_energy) * (frame_ms / 1000.0).min(1.0)
        };
        self.decoded_ms += frame_ms;
    }

    pub fn pulse_at(&self, pos_ms: i64) -> f32 {
        let mut best = 0.0f32;
        for b in &self.beats {
            let dt = pos_ms - b.time_ms;
            if !(0..=600).contains(&dt) {
                continue;
            }
            best = best.max(b.strength * (-(dt as f32) / 110.0).exp());
        }
        best
    }

    pub fn snapshot(&self) -> Vec<Beat> {
        self.beats.iter().copied().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flac_and_vorbis_durations_match_real_fixtures() {
        let flac = include_bytes!("../../tests/fixtures/stereo16.flac");
        let ogg = include_bytes!("../../tests/fixtures/stereo.ogg");
        let fd = duration_ms(flac);
        let vd = duration_ms(ogg);
        assert!(fd > 500 && fd < 10_000, "flac duration {fd}");
        assert!(vd > 100 && vd < 10_000, "ogg duration {vd}");
        assert_eq!(duration_ms(b"not audio"), 0);
    }

    #[test]
    fn spectrum_finds_1khz_energy_and_at_respects_250ms_window() {
        let mut sp = Spectrum::new();
        let rate = 48_000u32;
        // 连续 200ms 1kHz 正弦
        for block in 0..5i64 {
            let pcm: Vec<i16> = (0..1920)
                .map(|i| {
                    let t = (block * 1920 + i as i64) as f64 / rate as f64;
                    ((2.0 * PI * 1000.0 * t).sin() * 20_000.0) as i16
                })
                .collect();
            sp.push(block * 40, &pcm, 1, rate);
        }
        let bands = sp.at(180).expect("spectrum available");
        // 1kHz 对应的频段应显著高于最高频段和最低 32Hz 段
        let peak_band = bands.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal)).map(|(i, _)| i).unwrap_or(0);
        assert!((7..=18).contains(&peak_band), "unexpected peak band {peak_band}: {bands:?}");
        assert!(sp.at(5000).is_none(), "stale data >250ms must not return");
        sp.clear();
        assert!(sp.at(180).is_none());
    }

    #[test]
    fn meter_ignores_silence_and_limits_gain() {
        let mut m = Meter::new();
        // 100ms 静音 + 1s -18dBFS 正弦（幅度约 4100）
        m.add(&vec![0i16; 4800], 48_000, 1);
        let tone: Vec<i16> = (0..48_000)
            .map(|i| ((2.0 * PI * 440.0 * i as f64 / 48_000.0).sin() * 4100.0) as i16)
            .collect();
        m.add(&tone, 48_000, 1);
        let gain = m.gain().unwrap_or(0.0);
        // 目标 0.125 RMS，4100/32768≈0.125 峰值 -> RMS≈0.088 -> gain ≈ 1.42
        assert!(gain > 1.2 && gain < 1.7, "meter gain {gain}");
        let mut silent = Meter::new();
        silent.add(&vec![0i16; 48000], 48_000, 1);
        assert_eq!(silent.gain(), Some(1.0));
    }

    #[test]
    fn beat_detector_detects_periodic_kicks_and_pulse_decays() {
        let mut bd = BeatDetector::new();
        let rate = 48_000usize;
        // 按真实解码粒度每次喂 20ms（960 帧）：250ms 一次底鼓，期间低幅度直流/背景
        for _b in 0..8 {
            for frame_idx in 0..(250 / 20) {
                let n = rate / 50;
                let mut pcm = Vec::with_capacity(n);
                for i in 0..n {
                    let global_i = frame_idx * n + i;
                    if frame_idx < 3 {
                        // 60ms 衰减底鼓
                        let env = (-(global_i as f64) / 600.0).exp();
                        pcm.push(((2.0 * std::f64::consts::PI * 120.0 * global_i as f64 / rate as f64).sin() * env * 26_000.0) as i16);
                    } else {
                        pcm.push(150);
                    }
                }
                bd.push(&pcm, 1, rate as u32);
            }
        }
        let snap = bd.snapshot();
        assert!(snap.len() >= 3, "expected several beats detected, got {}", snap.len());
        let t0 = snap[0].time_ms;
        assert!(bd.pulse_at(t0) > 0.3);
        let last_t = snap.last().unwrap().time_ms;
        assert!(snap.len() <= 8);
        assert_eq!(bd.pulse_at(last_t + 1000), 0.0);
    }
}
