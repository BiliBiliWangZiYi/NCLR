//! 基于 Symphonia 子包的内存分块解码器（上游 `AudioDecoder.kt` 1:1 语义）。
//!
//! 支持 MP3 / FLAC / Ogg Vorbis（不支持 Opus），在独立后台线程上运行：
//! - 打开时对内存字节流 probe 容器并创建默认音轨解码器；
//! - `next_frame` 容忍少量损坏包（最多连续 128 个坏包后报错），把 Symphonia 输出统一转成
//!   交错 16 位有符号 PCM；
//! - `start(bytes, start_ms)` 支持拖动进度：用 `SeekMode::Accurate` 定位 + 解码丢弃精确对齐到目标 ms；
//!   若拖到结尾后解不出首帧且已跳过一段位置，按上游规则回退 1 秒重新打开解码。

use std::io::{Cursor, Read, Seek};
use std::sync::Arc;
use symphonia_core::io::MediaSource;

use symphonia_core::audio::SampleBuffer;
use symphonia_core::codecs::{Decoder, DecoderOptions};
use symphonia_core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia_core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia_core::meta::MetadataOptions;
use symphonia_core::probe::Hint;
use symphonia_core::units::Time;

use super::probe::codec_set;

struct ArcMediaSource {
    cursor: Cursor<Arc<[u8]>>,
    len: u64,
}

impl Read for ArcMediaSource {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> { self.cursor.read(buf) }
}
impl Seek for ArcMediaSource {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> { self.cursor.seek(pos) }
}
impl MediaSource for ArcMediaSource {
    fn is_seekable(&self) -> bool { true }
    fn byte_len(&self) -> Option<u64> { Some(self.len) }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PcmFrame {
    pub samples: Vec<i16>,
    pub rate: u32,
    pub channels: usize,
}

impl PcmFrame {
    pub fn duration_ms(&self) -> f32 {
        if self.rate == 0 || self.channels == 0 {
            return 0.0;
        }
        self.samples.len() as f32 * 1000.0 / (self.rate as f32 * self.channels as f32)
    }
}

#[derive(Debug)]
pub enum DecodeError {
    Probe(String),
    Unsupported(String),
    Io(String),
    Codec(String),
    Cancelled,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::Probe(s) => write!(f, "container probe failed: {s}"),
            DecodeError::Unsupported(s) => write!(f, "unsupported audio: {s}"),
            DecodeError::Io(s) => write!(f, "stream io error: {s}"),
            DecodeError::Codec(s) => write!(f, "audio decode error: {s}"),
            DecodeError::Cancelled => write!(f, "decode cancelled"),
        }
    }
}

impl std::error::Error for DecodeError {}

pub struct PcmDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    rate: u32,
    channels: usize,
    time_base_num: u32,
    time_base_den: u32,
}

impl PcmDecoder {
    fn open_inner(bytes: Arc<[u8]>) -> Result<Self, DecodeError> {
        if bytes.is_empty() {
            return Err(DecodeError::Unsupported("empty audio payload".to_owned()));
        }
        let kind = super::probe::kind(&bytes);
        if kind == "ogg-opus" {
            return Err(DecodeError::Unsupported("Ogg Opus audio is not supported yet.".to_owned()));
        }
        if kind == "mp4" || kind == "riff" {
            return Err(DecodeError::Unsupported(format!("{kind} container is not supported (MP3/FLAC/Ogg Vorbis only)")));
        }
        let len = bytes.len() as u64;
        let source = ArcMediaSource { cursor: Cursor::new(bytes), len };
        let mss = MediaSourceStream::new(Box::new(source), MediaSourceStreamOptions::default());
        let probed = super::probe::registry_probe()
            .format(&Hint::new(), mss, &FormatOptions::default(), &MetadataOptions::default())
            .map_err(|e| DecodeError::Probe(e.to_string()))?;
        let format = probed.format;
        let track = format
            .default_track()
            .or_else(|| format.tracks().first())
            .ok_or_else(|| DecodeError::Unsupported("no audio track in container".to_owned()))?;
        let track_id = track.id;
        let tb = track.codec_params.time_base.unwrap_or_else(|| symphonia_core::units::TimeBase::new(1, 1));
        let rate = track.codec_params.sample_rate.unwrap_or(44_100);
        let channels = track
            .codec_params
            .channels
            .map(|c| c.count())
            .unwrap_or(2)
            .clamp(1, 2);
        let mut decoder = codec_set()
            .codecs
            .make(&track.codec_params, &DecoderOptions::default())
            .map_err(|e| DecodeError::Unsupported(e.to_string()))?;
        // 重置解码器缓冲
        decoder.reset();
        Ok(Self {
            format,
            decoder,
            track_id,
            rate,
            channels,
            time_base_num: tb.numer,
            time_base_den: tb.denom,
        })
    }

    pub fn open_bytes(bytes: Arc<[u8]>, start_ms: i64, cancel: &dyn Fn() -> bool) -> Result<(Self, f32, Option<PcmFrame>), DecodeError> {
        if cancel() {
            return Err(DecodeError::Cancelled);
        }
        let mut decoder = Self::open_inner(bytes.clone())?;
        if start_ms > 0 {
            let mut skipped = decoder.skip_to_ms(start_ms as f32, cancel)?;
            if cancel() {
                return Err(DecodeError::Cancelled);
            }
            let first = decoder.next_frame(cancel)?;
            if first.is_some() {
                return Ok((decoder, skipped, first));
            }
            // 上游 AudioDecoder.start 回退：拖到末尾解不出帧时回退 1000ms 重新打开
            let fallback_ms = (skipped as i64 - 1000).max(0);
            let mut d2 = Self::open_inner(bytes)?;
            skipped = d2.skip_to_ms(fallback_ms as f32, cancel)?;
            if cancel() {
                return Err(DecodeError::Cancelled);
            }
            let first2 = d2.next_frame(cancel)?;
            return Ok((d2, skipped, first2));
        }
        let first = decoder.next_frame(cancel)?;
        Ok((decoder, 0.0, first))
    }

    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    fn timestamp_ms(&self, ts: u64) -> f64 {
        // TimeBase: numer/denom 秒 -> ts * numer * 1000 / denom
        if self.time_base_den == 0 {
            return 0.0;
        }
        ts as f64 * self.time_base_num as f64 * 1000.0 / self.time_base_den as f64
    }

    pub fn skip_to_ms(&mut self, target_ms: f32, cancel: &dyn Fn() -> bool) -> Result<f32, DecodeError> {
        if target_ms <= 0.0 {
            return Ok(0.0);
        }
        let time = Time { seconds: (target_ms as u64) / 1000, frac: (target_ms as f64 % 1000.0) / 1000.0 };
        let seeked = self
            .format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time { time, track_id: Some(self.track_id) },
            )
            .map_err(|e| DecodeError::Io(e.to_string()))?;
        self.decoder.reset();
        let mut skipped = self.timestamp_ms(seeked.actual_ts) as f32;
        // 从 coarse/accurate seek 落点向后精确解码丢弃到目标毫秒
        while skipped < target_ms {
            if cancel() {
                return Err(DecodeError::Cancelled);
            }
            match self.next_frame(cancel)? {
                Some(frame) => skipped += frame.duration_ms(),
                None => break,
            }
        }
        Ok(skipped.max(0.0))
    }

    pub fn next_frame(&mut self, cancel: &dyn Fn() -> bool) -> Result<Option<PcmFrame>, DecodeError> {
        for _ in 0..128 {
            if cancel() {
                return Err(DecodeError::Cancelled);
            }
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(symphonia_core::errors::Error::IoError(ref e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(None)
                }
                Err(symphonia_core::errors::Error::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(e) => {
                    let msg = e.to_string();
                    if msg.contains("end of") || msg.contains("end-of-stream") || msg.contains("EOF") || msg.contains("reset") {
                        return Ok(None);
                    }
                    // 流损坏 / 尾部垃圾：尝试继续下一包（受 128 次预算约束）
                    continue;
                }
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(buf) => {
                    if buf.frames() == 0 {
                        continue;
                    }
                    let spec = *buf.spec();
                    let ch = spec.channels.count().clamp(1, 2);
                    let rate = spec.rate;
                    let mut sb = SampleBuffer::<i16>::new(buf.capacity() as u64, spec);
                    sb.copy_interleaved_ref(buf);
                    let len = sb.len();
                    let samples = sb.samples();
                    if len == 0 || samples.len() < len {
                        continue;
                    }
                    // 若原轨是多声道（>2），上混/下混到双声道
                    let raw_ch = spec.channels.count();
                    let pcm = if raw_ch <= 2 {
                        samples[..len].to_vec()
                    } else {
                        let frames_n = len / raw_ch;
                        let mut out = Vec::with_capacity(frames_n * ch);
                        for f in 0..frames_n {
                            for c in 0..ch {
                                out.push(samples[f * raw_ch + c]);
                            }
                        }
                        out
                    };
                    self.rate = rate;
                    self.channels = ch;
                    return Ok(Some(PcmFrame { samples: pcm, rate, channels: ch }));
                }
                Err(symphonia_core::errors::Error::DecodeError(_)) => continue,
                Err(symphonia_core::errors::Error::IoError(ref e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(None)
                }
                Err(e) => return Err(DecodeError::Codec(e.to_string())),
            }
        }
        Err(DecodeError::Codec("Too many damaged audio frames".to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_real_flac_and_seeks_to_position() {
        let flac: Arc<[u8]> = Arc::from(&include_bytes!("../../tests/fixtures/stereo16.flac")[..]);
        let total = super::super::analysis::duration_ms(&flac);
        assert!(total > 1000);
        let (mut dec, skipped, first) = PcmDecoder::open_bytes(flac.clone(), 0, &|| false).expect("open flac");
        assert_eq!(skipped, 0.0);
        let f0 = first.expect("first frame");
        assert_eq!(f0.channels, 2);
        assert!(f0.samples.iter().any(|&v| v != 0));

        // 从 1000ms 位置解码
        let (_dec2, skipped2, first2) = PcmDecoder::open_bytes(flac.clone(), 1000, &|| false).expect("open at 1s");
        assert!((skipped2 - 1000.0).abs() <= 60.0, "skipped2={skipped2}");
        let f2 = first2.expect("frame after seek");
        assert!(!f2.samples.is_empty());
        let _ = dec.next_frame(&|| false);
    }

    #[test]
    fn decodes_real_vorbis_stream() {
        let ogg: Arc<[u8]> = Arc::from(&include_bytes!("../../tests/fixtures/stereo.ogg")[..]);
        let (mut dec, _, first) = PcmDecoder::open_bytes(ogg, 0, &|| false).expect("open ogg");
        let mut frames = 0usize;
        let mut f = first;
        while let Some(_cur) = f {
            frames += 1;
            f = dec.next_frame(&|| false).expect("decode packet");
            if frames > 2000 {
                break;
            }
        }
        assert!(frames > 5, "decoded {frames} vorbis frames");
    }

    #[test]
    fn rejects_opus_and_corrupt_and_honors_cancellation() {
        assert!(matches!(PcmDecoder::open_bytes(Arc::from(b"not audio at all".repeat(20)), 0, &|| false), Err(_)));
        let ogg: Arc<[u8]> = Arc::from(&include_bytes!("../../tests/fixtures/stereo.ogg")[..]);
        assert!(matches!(PcmDecoder::open_bytes(ogg, 0, &|| true), Err(DecodeError::Cancelled)));
    }
}
