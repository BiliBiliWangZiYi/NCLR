// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Sounds as samples: files read a bit at a time, and loops without a seam.
use super::vorbis::Decoder;
use std::sync::Arc;

/// Samples from first to last, those of one moment beside each other.
pub trait Pcm: Send {
    fn channels(&self) -> usize;
    fn rate(&self) -> u32;
    /// How many moments there are, if it ends.
    fn length(&self) -> Option<u64>;
    /// Fills as much of `out` as there is; how many moments that were, 0 at the end.
    fn read(&mut self, out: &mut [f32]) -> usize;
    fn seek(&mut self, frame: u64);
}

#[derive(Clone)]
pub struct Samples {
    pub samples: Arc<Vec<f32>>,
    pub channels: usize,
    pub rate: u32,
    at: usize,
}

impl Samples {
    pub fn new(samples: Vec<f32>, channels: usize, rate: u32) -> Self {
        Self { samples: Arc::new(samples), channels, rate, at: 0 }
    }
}

impl Pcm for Samples {
    fn channels(&self) -> usize {
        self.channels
    }
    fn rate(&self) -> u32 {
        self.rate
    }
    fn length(&self) -> Option<u64> {
        Some((self.samples.len() / self.channels) as u64)
    }
    fn read(&mut self, out: &mut [f32]) -> usize {
        let left = &self.samples[self.at.min(self.samples.len())..];
        let n = left.len().min(out.len() / self.channels * self.channels);
        out[..n].copy_from_slice(&left[..n]);
        self.at += n;
        n / self.channels
    }
    fn seek(&mut self, frame: u64) {
        self.at = frame as usize * self.channels;
    }
}

/// An Ogg Vorbis file.
pub struct Ogg {
    decoder: Decoder,
    /// What was decoded and not read yet.
    ready: Vec<f32>,
    at: usize,
}

impl Ogg {
    pub fn new(file: Vec<u8>) -> Option<Self> {
        let decoder = Decoder::new(file.into()).filter(|d| d.length > 0)?;
        Some(Self { decoder, ready: Vec::new(), at: 0 })
    }
    /// Decodes the next piece; false at the end.
    fn more(&mut self) -> bool {
        let next = self.decoder.next();
        let more = next.is_some();
        (self.ready, self.at) = (next.unwrap_or_default(), 0);
        more
    }
}

impl Pcm for Ogg {
    fn channels(&self) -> usize {
        self.decoder.channels
    }
    fn rate(&self) -> u32 {
        self.decoder.rate
    }
    fn length(&self) -> Option<u64> {
        Some(self.decoder.length)
    }
    fn read(&mut self, out: &mut [f32]) -> usize {
        let channels = self.channels();
        let want = out.len() / channels * channels;
        let mut got = 0;
        while got < want {
            if self.at >= self.ready.len() && !self.more() {
                break;
            }
            let n = (self.ready.len() - self.at).min(want - got);
            out[got..got + n].copy_from_slice(&self.ready[self.at..self.at + n]);
            (self.at, got) = (self.at + n, got + n);
        }
        got / channels
    }
    fn seek(&mut self, frame: u64) {
        // From the start again: loops go back to their beginning.
        self.decoder.rewind();
        (self.ready, self.at) = (Vec::new(), 0);
        let mut left = frame as usize * self.channels();
        while left > 0 && (self.at < self.ready.len() || self.more()) {
            let n = (self.ready.len() - self.at).min(left);
            (self.at, left) = (self.at + n, left - n);
        }
    }
}

/// How a sound goes on after its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Loop {
    /// Between two places in it.
    Points { start: u64, end: u64 },
    /// The end is mixed into the start for so long.
    Mixed { end: u64, fade: u64 },
    Hard { end: u64 },
}

impl Loop {
    /// `points` in seconds, with nothing below 0.
    pub fn of(total: u64, rate: u32, points: [f64; 2], fade: f64) -> Self {
        let r = f64::from(rate);
        if points[0] >= 0.0 || points[1] > 0.0 {
            let start = (points[0].max(0.0) * r).round() as u64;
            let end = if points[1] > 0.0 { total.min((points[1] * r).round() as u64) } else { total };
            if end.saturating_sub(start) as f64 >= 0.5 * r {
                return Self::Points { start, end };
            }
        }
        let fade = ((fade * r).round() as u64).min(total / 3);
        if fade < 64 { Self::Hard { end: total } } else { Self::Mixed { end: total, fade } }
    }
    fn end(self) -> u64 {
        match self {
            Self::Points { end, .. } | Self::Mixed { end, .. } | Self::Hard { end } => end,
        }
    }
}

pub struct Looped<P> {
    source: P,
    plan: Loop,
    head: Vec<f32>,
    at: u64,
}

impl<P: Pcm> Looped<P> {
    pub fn new(mut source: P, mut plan: Loop) -> Self {
        let mut head = Vec::new();
        if let Loop::Mixed { fade, .. } = &mut plan {
            head = vec![0.0; *fade as usize * source.channels()];
            let got = source.read(&mut head);
            *fade = got as u64;
            source.seek(0);
        }
        Self { source, plan, head, at: 0 }
    }
    fn mix(&self, out: &mut [f32]) {
        let Loop::Mixed { end, fade } = self.plan else { return };
        let channels = self.source.channels();
        for (i, moment) in out.chunks_mut(channels).enumerate() {
            let Some(k) = (self.at + i as u64).checked_sub(end - fade).filter(|&k| k < fade) else { continue };
            let t = (k as f64 + 0.5) / fade as f64 * std::f64::consts::FRAC_PI_2;
            for (c, v) in moment.iter_mut().enumerate() {
                *v = *v * t.cos() as f32 + self.head[k as usize * channels + c] * t.sin() as f32;
            }
        }
    }
}

impl<P: Pcm> Pcm for Looped<P> {
    fn channels(&self) -> usize {
        self.source.channels()
    }
    fn rate(&self) -> u32 {
        self.source.rate()
    }
    fn length(&self) -> Option<u64> {
        None
    }
    fn read(&mut self, out: &mut [f32]) -> usize {
        let channels = self.channels();
        let frames = out.len() / channels;
        let (mut done, mut stalls) = (0, 0);
        while done < frames && stalls < 5 {
            let end = self.plan.end();
            if self.at >= end {
                stalls += 1;
                let to = match self.plan {
                    Loop::Points { start, .. } => start,
                    Loop::Mixed { fade, .. } => fade,
                    Loop::Hard { .. } => 0,
                };
                self.source.seek(to);
                self.at = to;
                continue;
            }
            let want = (frames - done).min((end - self.at) as usize);
            let part = &mut out[done * channels..(done + want) * channels];
            let got = self.source.read(part);
            if got > 0 {
                stalls = 0;
                self.mix(&mut out[done * channels..(done + got) * channels]);
                self.at += got as u64;
                done += got;
            }
            if got < want {
                self.at = end;
            }
        }
        done
    }
    fn seek(&mut self, frame: u64) {
        self.source.seek(frame);
        self.at = frame;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loops_end_where_they_begin() {
        assert_eq!(Loop::of(1000, 100, [0.0, 5.0], 3.0), Loop::Points { start: 0, end: 500 });
        assert_eq!(Loop::of(600, 100, [-1.0, -1.0], 3.0), Loop::Mixed { end: 600, fade: 200 });
        let ramp = Samples::new((0..8).map(|v| v as f32).collect(), 1, 1);
        let mut looped = Looped::new(ramp, Loop::Points { start: 2, end: 5 });
        let mut out = [0.0; 10];
        assert_eq!(looped.read(&mut out), 10);
        assert_eq!(out, [0.0, 1.0, 2.0, 3.0, 4.0, 2.0, 3.0, 4.0, 2.0, 3.0]);
    }

    #[test]
    fn reads_the_music() {
        let file = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/dreamsmenu/music/wintery_loop.ogg")).unwrap();
        let mut ogg = Ogg::new(file).unwrap();
        assert_eq!((ogg.channels(), ogg.rate()), (2, 44100));
        let mut out = vec![0.0; 44100 * 2];
        let mut total = 0;
        let mut loud = 0.0_f32;
        loop {
            let n = ogg.read(&mut out);
            if n == 0 {
                break;
            }
            total += n as u64;
            loud = out.iter().fold(loud, |l, v| l.max(v.abs()));
        }
        assert!(loud > 0.05 && total.abs_diff(ogg.length().unwrap()) < 8192, "{loud} {total} {:?}", ogg.length());
        if let Ok(to) = std::env::var("DREAMS_PCM_OUT") {
            ogg.seek(0);
            let mut all = vec![0.0; total as usize * 2];
            ogg.read(&mut all);
            std::fs::write(to, all.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>()).unwrap();
        }
        // Going back gives the same samples again.
        ogg.seek(5000);
        let mut again = [0.0; 200];
        ogg.read(&mut again);
        ogg.seek(0);
        ogg.read(&mut out);
        assert_eq!(out[10_000..10_200], again);
    }
}
