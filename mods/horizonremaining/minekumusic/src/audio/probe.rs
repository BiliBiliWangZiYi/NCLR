//! 音频容器真实解码探测（对应上游 `Mp3Probe.decodable`）：
//! 用 Symphonia 具体子包构建局部 `Probe` 与 `CodecRegistry`（`OnceLock` 只读不可变单例，无全局可变注册表），
//! 注册 MP3（MpaReader/MpaDecoder）、FLAC（FlacReader/FlacDecoder）、Ogg 容器与 Vorbis 解码（OggReader/VorbisDecoder），
//! 与游戏锁文件中已有的 Symphonia 配置完全一致（不支持 Opus，符合上游 Ogg Opus 报不支持的设计）。
//! 找到容器后跳过非目标轨包，尝试解码出至少 1 个非空音频帧才返回 `true`。

use std::io::{Cursor, Read, Seek, SeekFrom};
use std::sync::OnceLock;

use symphonia_bundle_flac::{FlacDecoder, FlacReader};
use symphonia_bundle_mp3::{MpaDecoder, MpaReader};
use symphonia_format_ogg::OggReader;
use symphonia_codec_vorbis::VorbisDecoder;
use symphonia_core::codecs::{CodecRegistry, DecoderOptions};
use symphonia_core::formats::{FormatOptions, FormatReader};
use symphonia_core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia_core::meta::MetadataOptions;
use symphonia_core::probe::{Hint, Probe};

pub(crate) struct CodecSet {
    pub(crate) codecs: CodecRegistry,
}

pub(crate) fn codec_set() -> &'static CodecSet {
    static SET: OnceLock<CodecSet> = OnceLock::new();
    SET.get_or_init(|| {
        let mut codecs = CodecRegistry::new();
        codecs.register_all::<MpaDecoder>();
        codecs.register_all::<FlacDecoder>();
        codecs.register_all::<VorbisDecoder>();
        CodecSet { codecs }
    })
}

struct FormatProbeSet {
    probe: Probe,
}

fn probe_set() -> &'static FormatProbeSet {
    static SET: OnceLock<FormatProbeSet> = OnceLock::new();
    SET.get_or_init(|| {
        let mut probe = Probe::default();
        probe.register_all::<MpaReader>();
        probe.register_all::<FlacReader>();
        probe.register_all::<OggReader>();
        FormatProbeSet { probe }
    })
}

pub(crate) struct MemMediaSource {
    pub(crate) cursor: Cursor<Vec<u8>>,
    pub(crate) len: u64,
}

impl Read for MemMediaSource {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.cursor.read(buf)
    }
}

impl Seek for MemMediaSource {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.cursor.seek(pos)
    }
}

impl MediaSource for MemMediaSource {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

/// 探测内存音频是否能被 Symphonia 解码出非空首帧（上游 `Mp3Probe.decodable`）。
pub fn decodable(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    let len = bytes.len() as u64;
    let source = MemMediaSource { cursor: Cursor::new(bytes.to_vec()), len };
    let _ = MediaSourceStreamOptions::default();
    let mss = MediaSourceStream::new(Box::new(source), MediaSourceStreamOptions::default());
    let probed = match probe_set().probe.format(
        &Hint::new(),
        mss,
        &FormatOptions::default(),
        &MetadataOptions::default(),
    ) {
        Ok(res) => res,
        Err(_) => return false,
    };
    let mut format = probed.format;
    try_decode_first_frame(&mut *format)
}

fn try_decode_first_frame(format: &mut dyn FormatReader) -> bool {
    use std::collections::HashMap;
    let mut decoders: HashMap<u32, Box<dyn symphonia_core::codecs::Decoder>> = HashMap::new();
    for t in format.tracks() {
        if let Ok(dec) = codec_set().codecs.make(&t.codec_params, &DecoderOptions::default()) {
            decoders.insert(t.id, dec);
        }
    }
    if decoders.is_empty() {
        return false;
    }
    // 同一解码器连续解码最多 32 个数据包，兼容 Vorbis/FLAC/MP3 帧间延迟与交织轨。
    for _ in 0..32 {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(_) => return false,
        };
        let Some(dec) = decoders.get_mut(&packet.track_id()) else { continue };
        match dec.decode(&packet) {
            Ok(buf) if buf.frames() > 0 => return true,
            Ok(_) => continue,
            Err(_) => continue,
        }
    }
    false
}

/// 暴露只读 Probe 句柄供 M3 流式解码器复用（不可变共享）。
pub fn registry_probe() -> &'static Probe {
    &probe_set().probe
}

/// 上游 `Mp3Probe.kind`：按文件头魔数与 Ogg 首个识别包内容判断容器/编码名。
pub fn kind(bytes: &[u8]) -> &'static str {
    let tag = |offset: usize, text: &[u8]| -> bool {
        bytes.len() >= offset + text.len() && &bytes[offset..offset + text.len()] == text
    };
    if tag(0, b"fLaC") {
        "flac"
    } else if tag(0, b"OggS") {
        let packet = if bytes.len() > 26 { 27 + bytes[26] as usize } else { bytes.len() };
        if tag(packet, b"\x01vorbis") {
            "ogg-vorbis"
        } else if tag(packet, b"OpusHead") {
            "ogg-opus"
        } else {
            "ogg"
        }
    } else if tag(4, b"ftyp") {
        "mp4"
    } else if tag(0, b"RIFF") {
        "riff"
    } else if tag(0, b"ID3") {
        "id3"
    } else if bytes.first() == Some(&0xff) {
        "mpeg-like"
    } else {
        "unknown"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symphonia_decodes_real_flac_and_vorbis_and_rejects_non_audio() {
        let flac = include_bytes!("../../tests/fixtures/stereo16.flac");
        let ogg = include_bytes!("../../tests/fixtures/stereo.ogg");
        assert!(decodable(flac), "stereo16.flac must decode a non-empty frame");
        assert!(decodable(ogg), "stereo.ogg must decode a non-empty frame");

        assert!(!decodable(b""));
        assert!(!decodable(b"not an audio stream at all".repeat(64).as_slice()));
        assert!(!decodable(&include_bytes!("../../icon.png")[..]));
    }
}
