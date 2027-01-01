//! CraftEngine custom payload wire codec and visual-state batch assembler.
//!
//! Channel names and byte layouts match `NetworkManager.java` and
//! `ClientCustomPacket` records in `fabric/26.3` (`0fbbcf8bf9`).

pub const PROTOCOL_VERSION: i32 = 1;

pub const NS: &str = "craftengine";
pub const CH_HANDSHAKE: &str = "craftengine:handshake";
pub const CH_ENABLE_CUSTOM_BLOCK: &str = "craftengine:enable_client_custom_block";
pub const CH_CANCEL_UPDATE_REQ: &str = "craftengine:cancel_block_update_request";
pub const CH_VISUAL_BLOCK_STATES: &str = "craftengine:visual_block_states";
pub const CH_VISUAL_BATCH_START: &str = "craftengine:visual_block_state_batch_start";
pub const CH_VISUAL_BATCH_FINISHED: &str = "craftengine:visual_block_state_batch_finished";
pub const CH_CANCEL_UPDATE_RESP: &str = "craftengine:cancel_block_update_response";
pub const CH_CREATIVE_TAB_ITEMS: &str = "craftengine:creative_mode_tab_items";

pub const MAX_BATCH_STATES: usize = 2_000_000;
pub const MAX_TAB_ITEMS: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    Eof,
    VarIntTooLong,
    NegativeLength(&'static str),
    LengthOutOfBounds(&'static str),
    InvalidBool(u8),
    InvalidUtf8,
    TrailingBytes(usize),
    InvalidAction(i32),
    SizeOutOfBounds(i64),
    UnsupportedComponent(i32),
    Nbt(&'static str),
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Eof => write!(f, "unexpected end of payload"),
            Self::VarIntTooLong => write!(f, "VarInt exceeds 5 bytes"),
            Self::NegativeLength(what) => write!(f, "negative length for {what}"),
            Self::LengthOutOfBounds(what) => write!(f, "length out of bounds for {what}"),
            Self::InvalidBool(v) => write!(f, "invalid boolean byte {v}"),
            Self::InvalidUtf8 => write!(f, "invalid UTF-8 string"),
            Self::TrailingBytes(n) => write!(f, "{n} trailing bytes left unread"),
            Self::InvalidAction(a) => write!(f, "invalid creative tab action {a}"),
            Self::SizeOutOfBounds(s) => write!(f, "declared size {s} out of bounds"),
            Self::UnsupportedComponent(k) => write!(f, "unsupported data component id {k}"),
            Self::Nbt(m) => write!(f, "network NBT error: {m}"),
        }
    }
}

pub fn push_varint(out: &mut Vec<u8>, value: i32) {
    let mut v = value as u32;
    loop {
        if (v & !0x7F) == 0 {
            out.push(v as u8);
            return;
        }
        out.push(((v & 0x7F) | 0x80) as u8);
        v >>= 7;
    }
}

#[derive(Clone)]
pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    pub fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    pub fn is_empty(&self) -> bool {
        self.remaining() == 0
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        if self.remaining() < n {
            return Err(DecodeError::Eof);
        }
        let out = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(out)
    }

    pub fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.take(1)?[0])
    }

    pub fn bool(&mut self) -> Result<bool, DecodeError> {
        let b = self.u8()?;
        match b {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(DecodeError::InvalidBool(other)),
        }
    }

    pub fn varint(&mut self) -> Result<i32, DecodeError> {
        let mut result: u32 = 0;
        for shift in (0..35).step_by(7) {
            let b = self.u8()?;
            result |= ((b & 0x7F) as u32) << shift;
            if (b & 0x80) == 0 {
                return Ok(result as i32);
            }
        }
        Err(DecodeError::VarIntTooLong)
    }

    pub fn count(&mut self, max: usize, what: &'static str) -> Result<usize, DecodeError> {
        let n = self.varint()?;
        if n < 0 {
            return Err(DecodeError::NegativeLength(what));
        }
        let n = n as usize;
        if n > max {
            return Err(DecodeError::LengthOutOfBounds(what));
        }
        Ok(n)
    }

    pub fn i32_be(&mut self) -> Result<i32, DecodeError> {
        let b = self.take(4)?;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn i64_be(&mut self) -> Result<i64, DecodeError> {
        let b = self.take(8)?;
        Ok(i64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    pub fn f32_be(&mut self) -> Result<f32, DecodeError> {
        Ok(f32::from_bits(self.i32_be()? as u32))
    }

    pub fn u64_be(&mut self) -> Result<u64, DecodeError> {
        Ok(self.i64_be()? as u64)
    }

    pub fn string(&mut self, max_chars: usize) -> Result<String, DecodeError> {
        let byte_len = self.varint()?;
        if byte_len < 0 || (byte_len as usize) > max_chars.saturating_mul(4) {
            return Err(DecodeError::LengthOutOfBounds("string byte length"));
        }
        let slice = self.take(byte_len as usize)?;
        std::str::from_utf8(slice)
            .map(|s| s.to_owned())
            .map_err(|_| DecodeError::InvalidUtf8)
    }
}

pub fn encode_handshake(block_list_size: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(10);
    push_varint(&mut out, PROTOCOL_VERSION);
    push_varint(&mut out, block_list_size);
    out
}

pub fn encode_enable_client_custom_block(vanilla_size: i32, block_list_size: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(10);
    push_varint(&mut out, vanilla_size);
    push_varint(&mut out, block_list_size);
    out
}

pub fn encode_cancel_block_update_request() -> Vec<u8> {
    Vec::new()
}

pub fn decode_batch_start(data: &[u8]) -> Result<usize, DecodeError> {
    let mut r = Reader::new(data);
    let size = r.varint()?;
    if size < 0 || (size as usize) > MAX_BATCH_STATES {
        return Err(DecodeError::SizeOutOfBounds(size as i64));
    }
    Ok(size as usize)
}

/// Decode `ClientboundVisualBlockStatesPacket`:
/// `startIndex` VarInt, `data.length` VarInt, BitSet bytes (VarInt length + bytes),
/// followed by one VarInt per set bit (missing entries decode as `-1`).
pub fn decode_visual_chunk(data: &[u8]) -> Result<(usize, Vec<i32>), DecodeError> {
    let mut r = Reader::new(data);
    let start = r.varint()?;
    if start < 0 {
        return Err(DecodeError::NegativeLength("startIndex"));
    }
    let len = r.count(MAX_BATCH_STATES, "visual chunk length")?;
    let bits_len = r.count(MAX_BATCH_STATES / 8 + 64, "visual chunk bitset length")?;
    if bits_len > len.div_ceil(8) + 8 {
        return Err(DecodeError::LengthOutOfBounds("visual chunk bitset overhang"));
    }
    let bits = r.take(bits_len)?;
    let mut out = vec![-1i32; len];
    let bit_at = |i: usize| -> bool {
        if i / 8 >= bits.len() {
            false
        } else {
            (bits[i / 8] >> (i % 8)) & 1 != 0
        }
    };
    for (i, slot) in out.iter_mut().enumerate().take(len) {
        if bit_at(i) {
            *slot = r.varint()?;
        }
    }
    if !r.is_empty() {
        return Err(DecodeError::TrailingBytes(r.remaining()));
    }
    Ok((start as usize, out))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabAction {
    Add,
    Clear,
    Set,
}

pub fn decode_tab_header(data: &[u8]) -> Result<(TabAction, &[u8]), DecodeError> {
    let mut r = Reader::new(data);
    let action = match r.varint()? {
        0 => TabAction::Add,
        1 => TabAction::Clear,
        2 => TabAction::Set,
        other => return Err(DecodeError::InvalidAction(other)),
    };
    let consumed = r.position();
    if action == TabAction::Clear {
        Ok((action, &[]))
    } else {
        Ok((action, &data[consumed..]))
    }
}

/// Mirrors upstream `BlockManager`'s batch state:
/// - `handleVisualBlockStateBatchStart` is ignored while a previous batch is unfinished;
/// - chunks arriving after `finish` or with no open batch are ignored;
/// - chunks whose range exceeds the batch array are ignored rather than panicking.
#[derive(Debug, Default)]
pub struct VisualAssembler {
    data: Option<Vec<i32>>,
    received: bool,
    batch_open: bool,
}

impl VisualAssembler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn batch_start(&mut self, size: usize) -> bool {
        if self.batch_open || size > MAX_BATCH_STATES {
            return false;
        }
        self.data = Some(vec![-1i32; size]);
        self.received = false;
        self.batch_open = true;
        true
    }

    pub fn receive_chunk(&mut self, start_index: usize, values: &[i32]) -> bool {
        if !self.batch_open || self.received {
            return false;
        }
        let Some(buf) = self.data.as_mut() else {
            return false;
        };
        if start_index > buf.len() || values.len() > buf.len() - start_index {
            return false;
        }
        buf[start_index..start_index + values.len()].copy_from_slice(values);
        true
    }

    pub fn finish(&mut self) -> Option<Vec<i32>> {
        if !self.batch_open || self.received {
            return None;
        }
        self.received = true;
        self.batch_open = false;
        self.data.take()
    }

    pub fn reset(&mut self) {
        self.data = None;
        self.received = false;
        self.batch_open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_roundtrip_including_negative() {
        for v in [0, 1, 127, 128, 255, 300, 8192, 2_147_483_647, -1, -2, i32::MIN] {
            let mut buf = Vec::new();
            push_varint(&mut buf, v);
            let mut r = Reader::new(&buf);
            assert_eq!(r.varint().unwrap(), v, "value {v}");
            assert!(r.is_empty());
        }
        let mut neg1 = Vec::new();
        push_varint(&mut neg1, -1);
        assert_eq!(neg1.len(), 5);
        assert_eq!(neg1, vec![0xFF, 0xFF, 0xFF, 0xFF, 0x0F]);
    }

    #[test]
    fn varint_truncated_and_overlong_are_errors() {
        let mut r = Reader::new(&[0x80]);
        assert_eq!(r.varint(), Err(DecodeError::Eof));
        let mut r2 = Reader::new(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x00]);
        assert_eq!(r2.varint(), Err(DecodeError::VarIntTooLong));
    }

    #[test]
    fn handshake_and_enable_payload_layout() {
        let hs = encode_handshake(12345);
        let mut r = Reader::new(&hs);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.varint().unwrap(), 12345);
        assert!(r.is_empty());

        let en = encode_enable_client_custom_block(24576, 34576);
        let mut r2 = Reader::new(&en);
        assert_eq!(r2.varint().unwrap(), 24576);
        assert_eq!(r2.varint().unwrap(), 34576);
        assert!(r2.is_empty());
        assert!(encode_cancel_block_update_request().is_empty());
    }

    fn build_visual_packet(start: i32, values: &[i32]) -> Vec<u8> {
        let mut bits = vec![0u8; values.len().div_ceil(8)];
        let mut out = Vec::new();
        push_varint(&mut out, start);
        push_varint(&mut out, values.len() as i32);
        for (i, v) in values.iter().enumerate() {
            if *v != -1 {
                bits[i / 8] |= 1 << (i % 8);
            }
        }
        // trim trailing zero bitset bytes like Java BitSet.toByteArray()
        while bits.last() == Some(&0) {
            bits.pop();
        }
        push_varint(&mut out, bits.len() as i32);
        out.extend_from_slice(&bits);
        for v in values {
            if *v != -1 {
                push_varint(&mut out, *v);
            }
        }
        out
    }

    #[test]
    fn visual_chunk_decodes_little_endian_bitset_sparse_values() {
        let vals: Vec<i32> = (0..20).map(|i| if i % 3 == 0 { 100 + i } else { -1 }).collect();
        let pkt = build_visual_packet(64, &vals);
        let (start, decoded) = decode_visual_chunk(&pkt).unwrap();
        assert_eq!(start, 64);
        assert_eq!(decoded, vals);
    }

    #[test]
    fn visual_chunk_rejects_truncation_and_trailing_bytes() {
        let vals: Vec<i32> = vec![1, -1, 5, 6, -1, 9];
        let pkt = build_visual_packet(0, &vals);
        for cut in 0..pkt.len() {
            let _ = decode_visual_chunk(&pkt[..cut]);
        }
        assert!(decode_visual_chunk(&pkt[..pkt.len() - 1]).is_err());
        let mut extra = pkt.clone();
        extra.push(0);
        assert_eq!(
            decode_visual_chunk(&extra),
            Err(DecodeError::TrailingBytes(1))
        );
    }

    #[test]
    fn assembler_follows_upstream_lifecycle_and_bounds() {
        let mut a = VisualAssembler::new();
        assert!(!a.receive_chunk(0, &[1]));
        assert!(a.batch_start(8));
        assert!(!a.batch_start(8), "second batch_start ignored while open");
        assert!(a.receive_chunk(4, &[40, 41]));
        assert!(a.receive_chunk(0, &[10, 11, 12, 13]));
        assert!(!a.receive_chunk(7, &[1, 2]), "overrun chunk ignored");
        assert!(!a.receive_chunk(usize::MAX, &[1]), "overflow start ignored");
        let finished = a.finish().unwrap();
        assert_eq!(finished, vec![10, 11, 12, 13, 40, 41, -1, -1]);
        assert!(a.finish().is_none(), "second finish ignored");
        assert!(!a.receive_chunk(0, &[99]), "chunk after finish ignored");
        assert!(a.batch_start(2));
        assert_eq!(a.finish().unwrap(), vec![-1, -1]);
        a.reset();
        assert!(a.finish().is_none());
    }

    #[test]
    fn batch_start_size_bounds_checked() {
        assert!(decode_batch_start(&[0]).is_ok());
        let mut too_big = Vec::new();
        push_varint(&mut too_big, (MAX_BATCH_STATES + 1) as i32);
        assert!(matches!(
            decode_batch_start(&too_big),
            Err(DecodeError::SizeOutOfBounds(_))
        ));
        let mut neg = Vec::new();
        push_varint(&mut neg, -1);
        assert!(decode_batch_start(&neg).is_err());
    }

    #[test]
    fn tab_header_actions_and_clear_truncation() {
        let mut add = vec![0];
        push_varint(&mut add, 123);
        let (act, rest) = decode_tab_header(&add).unwrap();
        assert_eq!(act, TabAction::Add);
        assert_eq!(rest, &[123]);

        let (act2, rest2) = decode_tab_header(&[1, 99, 99]).unwrap();
        assert_eq!(act2, TabAction::Clear);
        assert!(rest2.is_empty());

        assert_eq!(decode_tab_header(&[2, 0]).unwrap().0, TabAction::Set);
        assert_eq!(
            decode_tab_header(&[3]),
            Err(DecodeError::InvalidAction(3))
        );
        assert_eq!(decode_tab_header(&[]), Err(DecodeError::Eof));
    }

    #[test]
    fn negative_chunk_length_rejected() {
        let mut buf = Vec::new();
        push_varint(&mut buf, 0);
        push_varint(&mut buf, -1);
        assert!(decode_visual_chunk(&buf).is_err());
    }
}
