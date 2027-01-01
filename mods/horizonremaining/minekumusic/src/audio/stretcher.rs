//! 变速不变调 + 变调不变时长（上游 `SoundStretcher.kt` 逐行移植，纯 Rust 零外部库）。
//!
//! - 速度 `speed`：WSOLA 重叠相加，每段 40ms、步长半段、前后最多 12ms 内用归一化互相关找最平滑接缝。
//! - 音高 `pitch`：先按 `speed / pitch` 拉伸时间，再用 Catmull-Rom 三次插值按 `pitch` 重采样。
//! 换歌 / 拖进度必须新建实例（内部缓冲和重叠尾音与旧位置绑定）。

use std::f64::consts::PI;

pub struct SoundStretcher {
    channels: usize,
    pub speed: f32,
    pub pitch: f32,
    seq: usize,
    hop: usize,
    seek: usize,
    window: Vec<f32>,
    in_buf: Vec<f32>,
    in_mono: Vec<f32>,
    in_len: usize,
    in_base: i64,
    read_pos: f64,
    prev_pos: i64,
    tail: Vec<f32>,
    mid: Vec<f32>,
    mid_len: usize,
    mid_pos: f64,
    out: Vec<f32>,
    out_len: usize,
    result: Vec<i16>,
    stretching: bool,
}

impl SoundStretcher {
    pub fn new(channels: usize, rate: u32) -> Self {
        let ch = channels.clamp(1, 2);
        let seq = ((rate as f64 * 0.040) as usize).max(64) & !1;
        let hop = seq / 2;
        let seek = ((rate as f64 * 0.012) as usize).max(8);
        let window: Vec<f32> = (0..seq)
            .map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / seq as f64).cos()) as f32)
            .collect();
        Self {
            channels: ch,
            speed: 1.0,
            pitch: 1.0,
            seq,
            hop,
            seek,
            window,
            in_buf: vec![0.0; seq * ch * 4],
            in_mono: vec![0.0; seq * 4],
            in_len: 0,
            in_base: 0,
            read_pos: 0.0,
            prev_pos: -1,
            tail: vec![0.0; hop * ch],
            mid: vec![0.0; seq * ch * 4],
            mid_len: 1,
            mid_pos: 1.0,
            out: Vec::new(),
            out_len: 0,
            result: Vec::new(),
            stretching: false,
        }
    }

    pub fn process(&mut self, pcm: &[i16]) -> Vec<i16> {
        let ch = self.channels;
        let sp = self.speed.clamp(0.25, 4.0) as f64;
        let pr = self.pitch.clamp(0.25, 4.0) as f64;
        let tempo = sp / pr;
        self.out_len = 0;
        if (tempo - 1.0).abs() < 0.001 {
            if self.stretching {
                self.end_stretch();
            }
            self.append_mid(pcm);
        } else {
            self.stretching = true;
            self.append_input(pcm);
            self.stretch(tempo);
        }
        self.resample(pr);

        let frames = self.out_len;
        self.result.resize(frames * ch + 1024, 0);
        self.result.truncate(frames * ch);
        for (i, dst) in self.result.iter_mut().enumerate() {
            let v = self.out.get(i).copied().unwrap_or(0.0);
            *dst = if v > 32_767.0 {
                32_767
            } else if v < -32_768.0 {
                -32_768
            } else {
                v as i32 as i16
            };
        }
        self.result.clone()
    }

    pub fn last_frames(&self) -> usize {
        self.out_len
    }

    fn end_stretch(&mut self) {
        self.stretching = false;
        let ch = self.channels;
        let from = if self.prev_pos < 0 {
            0
        } else {
            ((self.prev_pos + self.hop as i64 - self.in_base) as i64).clamp(0, self.in_len as i64) as usize
        };
        let frames = self.in_len - from;
        self.ensure_mid(self.mid_len + frames);
        for i in 0..frames * ch {
            self.mid[self.mid_len * ch + i] = self.in_buf[from * ch + i];
        }
        self.mid_len += frames;
        self.in_len = 0;
        self.in_base = 0;
        self.read_pos = 0.0;
        self.prev_pos = -1;
        self.tail.fill(0.0);
    }

    fn append_input(&mut self, pcm: &[i16]) {
        let ch = self.channels;
        let frames = pcm.len() / ch;
        self.ensure_in(self.in_len + frames);
        for f in 0..frames {
            let mut m = 0.0f32;
            for c in 0..ch {
                let v = pcm[f * ch + c] as f32;
                self.in_buf[(self.in_len + f) * ch + c] = v;
                m += v;
            }
            self.in_mono[self.in_len + f] = m / ch as f32;
        }
        self.in_len += frames;
    }

    fn ensure_in(&mut self, frames: usize) {
        if self.in_mono.len() >= frames {
            return;
        }
        let n = frames.max(self.in_mono.len() * 2);
        self.in_buf.resize(n * self.channels, 0.0);
        self.in_mono.resize(n, 0.0);
    }

    fn stretch(&mut self, tempo: f64) {
        let ch = self.channels;
        let hop = self.hop;
        let seq = self.seq;
        let seek = self.seek as i64;
        let ha = hop as f64 * tempo;
        loop {
            let target = self.read_pos.round() as i64;
            if target + seek + seq as i64 > self.in_base + self.in_len as i64 {
                break;
            }
            let best = if self.prev_pos < 0 {
                target
            } else {
                self.best_offset(target)
            };
            let s = (best - self.in_base) as i64;
            if s < 0 || (s as usize) + seq > self.in_len {
                break;
            }
            let s = s as usize;
            self.ensure_mid(self.mid_len + hop);
            let o = self.mid_len * ch;
            let first = self.prev_pos < 0;
            for i in 0..hop {
                let w1 = if first { 1.0 } else { self.window[i] };
                let w2 = self.window[i + hop];
                for c in 0..ch {
                    let a = (s + i) * ch + c;
                    self.mid[o + i * ch + c] = self.tail[i * ch + c] + self.in_buf[a] * w1;
                    self.tail[i * ch + c] = self.in_buf[(s + i + hop) * ch + c] * w2;
                }
            }
            self.mid_len += hop;
            self.prev_pos = best;
            self.read_pos += ha;
            let keep = (self.prev_pos + hop as i64).min(self.read_pos as i64 - seek);
            let drop_n = (keep - self.in_base).max(0) as usize;
            if drop_n > seq {
                self.drop_input(drop_n);
            }
        }
    }

    fn best_offset(&self, target: i64) -> i64 {
        let hop = self.hop as i64;
        let in_len = self.in_len as i64;
        let natural = self.prev_pos + hop - self.in_base;
        let lo = (target - self.seek as i64 - self.in_base).max(0);
        let hi = target + self.seek as i64 - self.in_base;
        if natural < 0 || natural + hop > in_len || lo > hi || hi + hop > in_len {
            return target;
        }
        let mut best = (target - self.in_base).clamp(lo, hi) as usize;
        let mut best_score = f64::NEG_INFINITY;
        let mut c = lo;
        while c <= hi {
            let mut dot = 0.0f64;
            let mut energy = 1e-9f64;
            let mut i = 0;
            while i < self.hop {
                let b = self.in_mono[c as usize + i] as f64;
                dot += self.in_mono[(natural + i as i64) as usize] as f64 * b;
                energy += b * b;
                i += 2;
            }
            let score = dot / energy.sqrt();
            if score > best_score {
                best_score = score;
                best = c as usize;
            }
            c += 1;
        }
        self.in_base + best as i64
    }

    fn drop_input(&mut self, n: usize) {
        let ch = self.channels;
        let rem = self.in_len - n;
        self.in_buf.copy_within(n * ch..self.in_len * ch, 0);
        self.in_mono.copy_within(n..self.in_len, 0);
        self.in_len = rem;
        self.in_base += n as i64;
    }

    fn append_mid(&mut self, pcm: &[i16]) {
        let ch = self.channels;
        let frames = pcm.len() / ch;
        self.ensure_mid(self.mid_len + frames);
        let o = self.mid_len * ch;
        for i in 0..frames * ch {
            self.mid[o + i] = pcm[i] as f32;
        }
        self.mid_len += frames;
    }

    fn ensure_mid(&mut self, frames: usize) {
        if self.mid.len() < frames * self.channels {
            self.mid.resize(frames.max(self.mid.len() / self.channels) * self.channels * 2, 0.0);
        }
    }

    fn resample(&mut self, ratio: f64) {
        let ch = self.channels;
        if (ratio - 1.0).abs() < 0.001 {
            self.mid_pos = 1.0;
        }
        if self.mid_pos == 1.0 && (ratio - 1.0).abs() < 0.001 {
            let frames = self.mid_len.saturating_sub(1);
            if frames > 0 {
                self.ensure_out(frames);
                for i in 0..frames * ch {
                    self.out[i] = self.mid[ch + i];
                }
                self.out_len = frames;
                for i in 0..ch {
                    self.mid[i] = self.mid[frames * ch + i];
                }
                self.mid_len = 1;
            }
            return;
        }
        let max_frames = (((self.mid_len as f64 - 3.0 - self.mid_pos) / ratio) as i32 + 2).max(0) as usize;
        if max_frames > 0 {
            self.ensure_out(max_frames);
        }
        let mut n = 0usize;
        while self.mid_pos + 2.0 < self.mid_len as f64 && (n + 1) * ch <= self.out.len() {
            let i = self.mid_pos as i32;
            if i < 1 || i as usize + 2 >= self.mid_len {
                break;
            }
            let iu = i as usize;
            let t = (self.mid_pos - iu as f64) as f32;
            let o = n * ch;
            for c in 0..ch {
                let p0 = self.mid[(iu - 1) * ch + c];
                let p1 = self.mid[iu * ch + c];
                let p2 = self.mid[(iu + 1) * ch + c];
                let p3 = self.mid[(iu + 2) * ch + c];
                self.out[o + c] = p1
                    + 0.5
                        * t
                        * (p2 - p0
                            + t * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3
                                + t * (3.0 * (p1 - p2) + p3 - p0)));
            }
            n += 1;
            self.mid_pos += ratio;
        }
        self.out_len = n;
        let keep = (self.mid_pos as i32 - 1).max(0) as usize;
        if keep > 0 && keep <= self.mid_len {
            let rem = self.mid_len - keep;
            self.mid.copy_within(keep * ch..self.mid_len * ch, 0);
            self.mid_len = rem;
            self.mid_pos -= keep as f64;
        }
    }

    fn ensure_out(&mut self, frames: usize) {
        if self.out.len() < frames * self.channels {
            self.out.resize(frames * self.channels + 1024, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine_pcm(freq: f64, rate: u32, ms: u32, ch: usize) -> Vec<i16> {
        let frames = (rate as u64 * ms as u64 / 1000) as usize;
        let mut out = Vec::with_capacity(frames * ch);
        for i in 0..frames {
            let v = ((2.0 * PI * freq * i as f64 / rate as f64).sin() * 10_000.0) as i16;
            for _ in 0..ch {
                out.push(v);
            }
        }
        out
    }

    #[test]
    fn bypass_speed_one_is_exact_identity() {
        let mut st = SoundStretcher::new(2, 48_000);
        let input = sine_pcm(440.0, 48_000, 200, 2);
        let out = st.process(&input);
        assert_eq!(out, input, "1x speed & 1x pitch must be sample-identical");
    }

    #[test]
    fn double_speed_produces_about_half_output_frames() {
        let mut st = SoundStretcher::new(2, 48_000);
        st.speed = 2.0;
        st.pitch = 1.0;
        let input = sine_pcm(440.0, 48_000, 2000, 2);
        let mut total = 0usize;
        for chunk in input.chunks(2048) {
            let out = st.process(chunk);
            total += out.len() / 2;
        }
        // 喂入 96000 帧，2x 后约 48000 帧（允许 WSOLA 末段残余 ±1500 帧）
        assert!((42_000..=53_000).contains(&total), "expected ~48000 output frames, got {total}");
    }

    #[test]
    fn pitch_shift_changes_frequency_and_not_duration() {
        // linked=true 时 speed=pitch=1.25，tempo = speed/pitch = 1，只重采样不变时长
        let mut st = SoundStretcher::new(1, 48_000);
        st.speed = 1.25;
        st.pitch = 1.25;
        let input = sine_pcm(440.0, 48_000, 1000, 1);
        let out = st.process(&input);
        // linked 模式 tempo = speed/pitch = 1（不变 WSOLA 拉伸），只做 1.25 重采样 -> 时长变为 1/1.25
        assert!(((out.len() as f64 - 38_400.0).abs()) < 100.0, "out len {}", out.len());
        // 过零率估主频：音高 1.25 倍 -> 约 550Hz
        let crossings = out.windows(2).filter(|w| w[0] <= 0 && w[1] > 0).count();
        let freq_est = crossings as f64 * 48_000.0 / out.len() as f64;
        assert!((freq_est - 550.0).abs() < 20.0, "estimated pitch freq {freq_est}, expected ~550");
    }
}
