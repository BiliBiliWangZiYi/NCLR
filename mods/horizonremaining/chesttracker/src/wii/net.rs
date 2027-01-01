//! Where Is It's packets, on Java's channel names and in Java's wire format.
use super::criteria::SearchRequest;
use crate::util::{Pos, as_long, from_long};
use mod_api::*;

/// `ServerboundSearchForItemPacket`.
pub const SEARCH: &str = "whereisit:c2s_searchforitem";
/// `ServerboundClientCapabilitiesPacket`.
pub const CAPABILITIES: &str = "whereisit:c2s_clientcaps";
/// `ClientboundResultsPacket`.
pub const RESULTS: &str = "whereisit:s2c_founditem";
pub const WHEREIS_COMMAND_ID: i64 = -1;

fn string(out: &mut Vec<u8>, s: &str) {
    // `DataOutput.writeUTF`: UTF-16 units one by one, and a zero as two bytes.
    let mut b = Vec::with_capacity(s.len());
    for u in s.encode_utf16() {
        match u {
            1..=0x7f => b.push(u as u8),
            0 | 0x80..=0x7ff => b.extend([0xc0 | (u >> 6) as u8, 0x80 | (u & 0x3f) as u8]),
            _ => b.extend([0xe0 | (u >> 12) as u8, 0x80 | (u >> 6 & 0x3f) as u8, 0x80 | (u & 0x3f) as u8]),
        }
    }
    b.truncate(usize::from(u16::MAX));
    out.extend((b.len() as u16).to_be_bytes());
    out.extend(b);
}

fn body(out: &mut Vec<u8>, t: &Tag) {
    match t {
        Tag::End => {}
        Tag::Byte(v) => out.push(*v as u8),
        Tag::Short(v) => out.extend(v.to_be_bytes()),
        Tag::Int(v) => out.extend(v.to_be_bytes()),
        Tag::Long(v) => out.extend(v.to_be_bytes()),
        Tag::Float(v) => out.extend(v.to_be_bytes()),
        Tag::Double(v) => out.extend(v.to_be_bytes()),
        Tag::ByteArray(v) => {
            out.extend((v.len() as i32).to_be_bytes());
            out.extend(v);
        }
        Tag::String(v) => string(out, &v.to_string_lossy()),
        Tag::List(v) => {
            // A list of several kinds has each entry in a compound under an empty name.
            let first = v.first().map_or(0, Tag::id);
            let mixed = v.iter().any(|t| t.id() != first);
            out.push(if mixed { 10 } else { first });
            out.extend((v.len() as i32).to_be_bytes());
            for t in v {
                let wrap = mixed && !matches!(t, Tag::Compound(c) if !(c.len() == 1 && c.contains_key(&"".into())));
                if wrap {
                    out.push(t.id());
                    string(out, "");
                }
                body(out, t);
                if wrap {
                    out.push(0);
                }
            }
        }
        Tag::Compound(c) => {
            for (k, t) in c {
                out.push(t.id());
                string(out, &k.to_string_lossy());
                body(out, t);
            }
            out.push(0);
        }
        Tag::IntArray(v) => {
            out.extend((v.len() as i32).to_be_bytes());
            v.iter().for_each(|v| out.extend(v.to_be_bytes()));
        }
        Tag::LongArray(v) => {
            out.extend((v.len() as i32).to_be_bytes());
            v.iter().for_each(|v| out.extend(v.to_be_bytes()));
        }
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (a, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*a)
    }
    fn len(&mut self, size: usize) -> Option<usize> {
        let n = usize::try_from(i32::from_be_bytes(self.take()?)).ok()?;
        (n.checked_mul(size)? <= self.0.len()).then_some(n)
    }
    fn string(&mut self) -> Option<String> {
        let n = usize::from(u16::from_be_bytes(self.take()?));
        let (b, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        let mut units = Vec::with_capacity(n);
        let mut i = b.iter().map(|b| u16::from(*b));
        while let Some(a) = i.next() {
            units.push(match a {
                0..=0x7f => a,
                0xc0..=0xdf => (a & 0x1f) << 6 | i.next()? & 0x3f,
                _ => (a & 0xf) << 12 | (i.next()? & 0x3f) << 6 | i.next()? & 0x3f,
            });
        }
        Some(String::from_utf16_lossy(&units))
    }
    fn body(&mut self, id: u8, depth: u32) -> Option<Tag> {
        if depth > 512 {
            return None;
        }
        Some(match id {
            1 => Tag::Byte(i8::from_be_bytes(self.take()?)),
            2 => Tag::Short(i16::from_be_bytes(self.take()?)),
            3 => Tag::Int(i32::from_be_bytes(self.take()?)),
            4 => Tag::Long(i64::from_be_bytes(self.take()?)),
            5 => Tag::Float(u32::from_be_bytes(self.take()?)),
            6 => Tag::Double(u64::from_be_bytes(self.take()?)),
            7 => {
                let n = self.len(1)?;
                let (a, rest) = self.0.split_at(n);
                self.0 = rest;
                Tag::ByteArray(a.to_vec())
            }
            8 => Tag::String(self.string()?.as_str().into()),
            9 => {
                let [kind] = self.take()?;
                let n = self.len(usize::from(kind != 0))?;
                let one = |t: Tag| match t {
                    Tag::Compound(mut c) if c.len() == 1 && c.contains_key(&"".into()) => {
                        c.remove(&"".into()).unwrap_or(Tag::End)
                    }
                    t => t,
                };
                let list: Option<Vec<Tag>> = (0..n).map(|_| self.body(kind, depth + 1).map(one)).collect();
                Tag::List(list?)
            }
            10 => {
                let mut c = Compound::new();
                loop {
                    let [kind] = self.take()?;
                    if kind == 0 {
                        break;
                    }
                    let name = self.string()?;
                    c.insert(name.as_str().into(), self.body(kind, depth + 1)?);
                }
                Tag::Compound(c)
            }
            11 => {
                let n = self.len(4)?;
                Tag::IntArray((0..n).map(|_| self.take().map(i32::from_be_bytes)).collect::<Option<_>>()?)
            }
            12 => {
                let n = self.len(8)?;
                Tag::LongArray((0..n).map(|_| self.take().map(i64::from_be_bytes)).collect::<Option<_>>()?)
            }
            _ => return None,
        })
    }
}


/// `ByteBufCodecs.TAG`.
fn write_tag(out: &mut Vec<u8>, t: &Tag) {
    out.push(t.id());
    body(out, t);
}

/// `ByteBufCodecs.optional(TAG)` with a value.
pub fn optional_tag(t: &Tag) -> Vec<u8> {
    let mut out = vec![1];
    write_tag(&mut out, t);
    out
}

impl Reader<'_> {
    fn tag(&mut self) -> Option<Tag> {
        let [id] = self.take()?;
        self.body(id, 0)
    }
    fn var(&mut self) -> Option<i64> {
        let mut v = 0u64;
        for shift in (0..70).step_by(7) {
            let [b] = self.take()?;
            v |= u64::from(b & 0x7F).checked_shl(shift)?;
            if b & 0x80 == 0 {
                return Some(v as i64);
            }
        }
        None
    }
    fn optional<T>(&mut self, f: impl FnOnce(&mut Self) -> Option<T>) -> Option<Option<T>> {
        let [there] = self.take()?;
        if there == 0 { Some(None) } else { f(self).map(Some) }
    }
}

fn var(out: &mut Vec<u8>, v: i64) {
    let mut v = v as u64;
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// `SearchResult`. Nothing reads the found stack back, so it is not kept.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchResult {
    pub pos: Pos,
    pub name: Option<Text>,
    pub name_offset: Option<[f64; 3]>,
    pub other_positions: Vec<Pos>,
    pub entity_id: Option<i32>,
}

impl SearchResult {
    pub fn new(pos: Pos) -> Self {
        Self { pos, name: None, name_offset: None, other_positions: Vec::new(), entity_id: None }
    }
    /// `withOtherPositions`.
    pub fn with_others(mut self, others: &[Pos]) -> Self {
        self.other_positions = others.iter().copied().filter(|p| *p != self.pos).collect();
        self
    }
    /// `nameOffset`.
    pub fn offset(&self) -> [f64; 3] {
        self.name_offset.unwrap_or_else(|| {
            let mut sum = self.pos.map(f64::from);
            for p in &self.other_positions {
                (0..3).for_each(|i| sum[i] += f64::from(p[i]));
            }
            let factor = 1.0 / (self.other_positions.len() + 1) as f64;
            let mean = |i: usize| sum[i] * factor - f64::from(self.pos[i]);
            [mean(0), mean(1) + 1.0, mean(2)]
        })
    }
}

pub fn write_search(h: &dyn Host, id: i64, request: &SearchRequest) -> Vec<u8> {
    let mut out = Vec::new();
    var(&mut out, id);
    write_tag(&mut out, &request.save(h));
    out
}
pub fn read_search(h: &dyn Host, bytes: &[u8]) -> Option<(i64, SearchRequest)> {
    let mut r = Reader(bytes);
    Some((r.var()?, SearchRequest::load(h, &r.tag()?)?))
}

/// `ClientboundResultsPacket.STREAM_CODEC`; `legacy` leaves the entity ids out.
pub fn write_results(h: &dyn Host, id: i64, results: &[SearchResult], request: &SearchRequest, legacy: bool) -> Vec<u8> {
    let mut out = Vec::new();
    var(&mut out, id);
    var(&mut out, results.len() as i64);
    for r in results {
        out.extend(as_long(r.pos).to_be_bytes());
        out.push(0);
        let name = r.name.as_ref().and_then(|t| h.text_to_nbt(t).ok());
        out.push(name.is_some().into());
        name.iter().for_each(|t| write_tag(&mut out, t));
        out.push(r.name_offset.is_some().into());
        r.name_offset.iter().flatten().for_each(|v| out.extend(v.to_be_bytes()));
        var(&mut out, r.other_positions.len() as i64);
        r.other_positions.iter().for_each(|p| out.extend(as_long(*p).to_be_bytes()));
        if !legacy {
            out.push(r.entity_id.is_some().into());
            r.entity_id.iter().for_each(|id| var(&mut out, i64::from(*id as u32)));
        }
    }
    write_tag(&mut out, &request.save(h));
    out
}

pub struct Results {
    pub id: i64,
    pub results: Vec<SearchResult>,
    pub request: SearchRequest,
}

/// How many bytes an `ItemStack.STREAM_CODEC` value takes; set by the game module, which has the
/// protocol's reader. Only a Java server sends one.
pub type StackLength = fn(&dyn Host, &[u8]) -> Option<usize>;

fn read_as(h: &dyn Host, bytes: &[u8], legacy: bool, stack: StackLength) -> Option<Results> {
    let mut r = Reader(bytes);
    let id = r.var()?;
    let count = r.var()?;
    let mut results = Vec::new();
    for _ in 0..count {
        let pos = from_long(i64::from_be_bytes(r.take()?));
        r.optional(|r| {
            r.0 = r.0.get(stack(h, r.0)?..)?;
            Some(())
        })?;
        let name = r.optional(|r| h.text_from_nbt(&r.tag()?).ok()?)?;
        let double = |r: &mut Reader<'_>| r.take().map(f64::from_be_bytes);
        let name_offset = r.optional(|r| Some([double(r)?, double(r)?, double(r)?]))?;
        let others = r.var()?;
        let other_positions =
            (0..others).map(|_| r.take().map(|b| from_long(i64::from_be_bytes(b)))).collect::<Option<Vec<_>>>()?;
        let entity_id = if legacy { None } else { r.optional(|r| r.var().map(|v| v as i32))? };
        results.push(SearchResult { pos, name, name_offset, other_positions, entity_id });
    }
    let request = SearchRequest::load(h, &r.tag()?)?;
    // `!buf.isReadable()`: only a packet read to its end was in this format.
    r.0.is_empty().then_some(Results { id, results, request })
}

pub fn read_results(h: &dyn Host, bytes: &[u8], stack: StackLength) -> Option<Results> {
    read_as(h, bytes, true, stack).or_else(|| read_as(h, bytes, false, stack))
}
