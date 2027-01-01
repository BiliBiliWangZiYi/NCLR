//! The seven payloads, in the Java stream codecs' bytes.

use mod_api::{Compound, Tag};

pub const SYNC: &str = "armorposer:sync_packet/v1";
pub const SWAP: &str = "armorposer:swap_packet/v1";
pub const RENAME: &str = "armorposer:rename_packet/v1";
pub const SCREEN: &str = "armorposer:screen_packet/v1";
pub const LOCKED: &str = "armorposer:locked_packet/v1";
pub const UPDATE_GROUP: &str = "armorposer:update_group_packet/v1";
pub const SYNC_GROUP: &str = "armorposer:sync_group_packet/v1";

#[derive(Default)]
pub struct Out(pub Vec<u8>);

impl Out {
    pub fn var_int(mut self, v: i32) -> Self {
        let mut v = v as u32;
        loop {
            let byte = (v & 0x7F) as u8;
            v >>= 7;
            if v == 0 {
                self.0.push(byte);
                return self;
            }
            self.0.push(byte | 0x80);
        }
    }
    pub fn int(mut self, v: i32) -> Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn double(mut self, v: f64) -> Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn boolean(mut self, v: bool) -> Self {
        self.0.push(u8::from(v));
        self
    }
    pub fn uuid(mut self, v: u128) -> Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn utf(self, s: &str) -> Self {
        let mut out = self.var_int(s.len() as i32);
        out.0.extend_from_slice(s.as_bytes());
        out
    }
    pub fn strings(self, s: &[String]) -> Self {
        s.iter().fold(self.var_int(s.len() as i32), |out, s| out.utf(s))
    }
    /// `ByteBufCodecs.COMPOUND_TAG`.
    pub fn compound(mut self, c: &Compound) -> Self {
        match Vec::<u8>::try_from(&Tag::Compound(c.clone())) {
            Ok(bytes) => self.0.extend(bytes),
            Err(e) => eprintln!("[armorposer] tag not written: {e}"),
        }
        self
    }
}

pub struct In<'a>(pub &'a [u8]);

impl In<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }
    pub fn var_int(&mut self) -> Option<i32> {
        let mut out = 0u32;
        for i in 0..5 {
            let [byte] = self.take()?;
            out |= u32::from(byte & 0x7F) << (7 * i);
            if byte & 0x80 == 0 {
                return Some(out as i32);
            }
        }
        None
    }
    pub fn int(&mut self) -> Option<i32> {
        self.take().map(i32::from_be_bytes)
    }
    pub fn double(&mut self) -> Option<f64> {
        self.take().map(f64::from_be_bytes)
    }
    pub fn boolean(&mut self) -> Option<bool> {
        self.take::<1>().map(|[b]| b != 0)
    }
    pub fn uuid(&mut self) -> Option<u128> {
        self.take().map(u128::from_be_bytes)
    }
    pub fn utf(&mut self, max: usize) -> Option<String> {
        let len = usize::try_from(self.var_int()?).ok()?;
        if len > max * 3 || len > self.0.len() {
            return None;
        }
        let (head, rest) = self.0.split_at(len);
        self.0 = rest;
        let s = String::from_utf8(head.to_vec()).ok()?;
        (s.encode_utf16().count() <= max).then_some(s)
    }
    pub fn strings(&mut self) -> Option<Vec<String>> {
        let n = usize::try_from(self.var_int()?).ok()?;
        (0..n).map(|_| self.utf(32767)).collect()
    }
    pub fn compound(&mut self) -> Option<Compound> {
        // The compound is the packet's last field.
        let tag = Tag::try_from(std::mem::take(&mut self.0).to_vec()).ok()?;
        match tag {
            Tag::Compound(c) => Some(c),
            _ => None,
        }
    }
}
