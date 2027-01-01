//! Uncompressed NBT as `NbtIo.write/read` use it, keeping Java's `CompoundTag` key order so
//! a file that is loaded and saved without changes comes back byte for byte.

#[derive(Clone, Debug, PartialEq)]
pub enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<u8>),
    String(String),
    List(u8, Vec<Tag>),
    Compound(Compound),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Tag {
    pub fn id(&self) -> u8 {
        match self {
            Tag::Byte(_) => 1,
            Tag::Short(_) => 2,
            Tag::Int(_) => 3,
            Tag::Long(_) => 4,
            Tag::Float(_) => 5,
            Tag::Double(_) => 6,
            Tag::ByteArray(_) => 7,
            Tag::String(_) => 8,
            Tag::List(..) => 9,
            Tag::Compound(_) => 10,
            Tag::IntArray(_) => 11,
            Tag::LongArray(_) => 12,
        }
    }

    /// A list tag holding `items` (`TAG_End` element type when empty, as Java writes it).
    pub fn list(items: Vec<Tag>) -> Tag {
        Tag::List(items.first().map_or(0, Tag::id), items)
    }

    pub fn str(s: impl Into<String>) -> Tag {
        Tag::String(s.into())
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Tag::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Tag::Byte(v) => Some(v.into()),
            Tag::Short(v) => Some(v.into()),
            Tag::Int(v) => Some(v.into()),
            Tag::Long(v) => Some(v as f64),
            Tag::Float(v) => Some(v.into()),
            Tag::Double(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Tag::Long(v) => Some(v),
            Tag::Float(v) => Some(v.floor() as i64),
            Tag::Double(v) => Some(v.floor() as i64),
            _ => self.as_f64().map(|v| v as i64),
        }
    }

    pub fn as_compound(&self) -> Option<&Compound> {
        match self {
            Tag::Compound(c) => Some(c),
            _ => None,
        }
    }
}

/// Entries in insertion order; [`write`] puts them in Java `HashMap` iteration order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Compound(pub Vec<(String, Tag)>);

impl Compound {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn put(&mut self, key: &str, tag: Tag) -> &mut Self {
        match self.0.iter_mut().find(|(k, _)| k == key) {
            Some(e) => e.1 = tag,
            None => self.0.push((key.to_owned(), tag)),
        }
        self
    }

    pub fn put_int(&mut self, key: &str, v: i32) -> &mut Self {
        self.put(key, Tag::Int(v))
    }
    pub fn put_str(&mut self, key: &str, v: impl Into<String>) -> &mut Self {
        self.put(key, Tag::String(v.into()))
    }

    pub fn get(&self, key: &str) -> Option<&Tag> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
    pub fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }
    pub fn int_or(&self, key: &str, d: i32) -> i32 {
        self.get(key).and_then(Tag::as_i64).map_or(d, |v| v as i32)
    }
    pub fn long_or(&self, key: &str, d: i64) -> i64 {
        self.get(key).and_then(Tag::as_i64).unwrap_or(d)
    }
    pub fn str_or<'a>(&'a self, key: &str, d: &'a str) -> &'a str {
        self.get(key).and_then(Tag::as_str).unwrap_or(d)
    }
    pub fn compound(&self, key: &str) -> Compound {
        self.get(key).and_then(Tag::as_compound).cloned().unwrap_or_default()
    }
    pub fn list(&self, key: &str) -> &[Tag] {
        match self.get(key) {
            Some(Tag::List(_, l)) => l,
            _ => &[],
        }
    }
    pub fn strings(&self, key: &str) -> Vec<String> {
        self.list(key).iter().map(|t| t.as_str().unwrap_or("").to_owned()).collect()
    }
}

/// The iteration order of fastutil's `Object2ObjectOpenHashMap`, which `CompoundTag` keeps its
/// entries in: linear probing on `mix(hashCode)`, read from the top slot down. Insertion order
/// decides collisions, so keys are put in the order Java puts them.
fn java_order(c: &Compound) -> Vec<&(String, Tag)> {
    let home = |i: usize, n: usize| {
        let h = c.0[i].0.encode_utf16().fold(0u32, |h, u| h.wrapping_mul(31).wrapping_add(u.into()));
        let h = h.wrapping_mul(0x9e37_79b9);
        (h ^ (h >> 16)) as usize & (n - 1)
    };
    let insert = |t: &mut Vec<Option<usize>>, i: usize| {
        let n = t.len();
        let mut p = home(i, n);
        while t[p].is_some() {
            p = (p + 1) & (n - 1);
        }
        t[p] = Some(i);
    };
    // Default capacity 16 at load 0.75 gives 32 slots.
    let mut table = vec![None; 32];
    for i in 0..c.0.len() {
        insert(&mut table, i);
        let n = table.len();
        if i + 1 >= (n * 3).div_ceil(4).min(n - 1) {
            let mut bigger = vec![None; n * 2];
            table.iter().rev().flatten().for_each(|&k| insert(&mut bigger, k));
            table = bigger;
        }
    }
    table.iter().rev().flatten().map(|&i| &c.0[i]).collect()
}

pub fn write(root: &Compound) -> Vec<u8> {
    let mut out = vec![10, 0, 0];
    write_compound(&mut out, root);
    out
}

fn write_str(out: &mut Vec<u8>, s: &str) {
    let mut b = Vec::with_capacity(s.len());
    for u in s.encode_utf16() {
        match u {
            0x01..=0x7f => b.push(u as u8),
            0 | 0x80..=0x7ff => b.extend([0xc0 | (u >> 6) as u8, 0x80 | (u & 0x3f) as u8]),
            _ => b.extend([0xe0 | (u >> 12) as u8, 0x80 | ((u >> 6) & 0x3f) as u8, 0x80 | (u & 0x3f) as u8]),
        }
    }
    let len = b.len().min(u16::MAX as usize);
    out.extend((len as u16).to_be_bytes());
    out.extend(&b[..len]);
}

fn write_compound(out: &mut Vec<u8>, c: &Compound) {
    for (k, v) in java_order(c) {
        out.push(v.id());
        write_str(out, k);
        write_payload(out, v);
    }
    out.push(0);
}

fn write_payload(out: &mut Vec<u8>, tag: &Tag) {
    let len = |out: &mut Vec<u8>, n: usize| out.extend((n as i32).to_be_bytes());
    match tag {
        Tag::Byte(v) => out.push(*v as u8),
        Tag::Short(v) => out.extend(v.to_be_bytes()),
        Tag::Int(v) => out.extend(v.to_be_bytes()),
        Tag::Long(v) => out.extend(v.to_be_bytes()),
        Tag::Float(v) => out.extend(v.to_be_bytes()),
        Tag::Double(v) => out.extend(v.to_be_bytes()),
        Tag::ByteArray(v) => {
            len(out, v.len());
            out.extend(v);
        }
        Tag::String(v) => write_str(out, v),
        Tag::List(id, v) => {
            out.push(if v.is_empty() { 0 } else { *id });
            len(out, v.len());
            v.iter().for_each(|t| write_payload(out, t));
        }
        Tag::Compound(c) => write_compound(out, c),
        Tag::IntArray(v) => {
            len(out, v.len());
            v.iter().for_each(|x| out.extend(x.to_be_bytes()));
        }
        Tag::LongArray(v) => {
            len(out, v.len());
            v.iter().for_each(|x| out.extend(x.to_be_bytes()));
        }
    }
}

struct Reader<'a> {
    b: &'a [u8],
    depth: u32,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let (a, rest) = self.b.split_at_checked(n)?;
        self.b = rest;
        Some(a)
    }
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }
    fn len(&mut self) -> Option<usize> {
        usize::try_from(i32::from_be_bytes(self.array()?)).ok()
    }
    fn string(&mut self) -> Option<String> {
        let n = u16::from_be_bytes(self.array()?) as usize;
        let b = self.take(n)?;
        let mut units = Vec::with_capacity(n);
        let mut i = 0;
        while i < b.len() {
            let c = b[i] as u16;
            let next = |k: usize| b.get(i + k).map(|&x| (x & 0x3f) as u16);
            let (u, n) = if c < 0x80 {
                (c, 1)
            } else if c >> 5 == 6 {
                (((c & 0x1f) << 6) | next(1)?, 2)
            } else {
                (((c & 0x0f) << 12) | (next(1)? << 6) | next(2)?, 3)
            };
            units.push(u);
            i += n;
        }
        Some(String::from_utf16_lossy(&units))
    }
    fn payload(&mut self, id: u8) -> Option<Tag> {
        Some(match id {
            1 => Tag::Byte(self.array::<1>()?[0] as i8),
            2 => Tag::Short(i16::from_be_bytes(self.array()?)),
            3 => Tag::Int(i32::from_be_bytes(self.array()?)),
            4 => Tag::Long(i64::from_be_bytes(self.array()?)),
            5 => Tag::Float(f32::from_be_bytes(self.array()?)),
            6 => Tag::Double(f64::from_be_bytes(self.array()?)),
            7 => {
                let n = self.len()?;
                Tag::ByteArray(self.take(n)?.to_vec())
            }
            8 => Tag::String(self.string()?),
            9 => {
                let et = self.array::<1>()?[0];
                let n = self.len()?;
                self.depth += 1;
                if self.depth > 512 {
                    return None;
                }
                let mut v = Vec::with_capacity(n.min(1024));
                for _ in 0..n {
                    v.push(self.payload(et)?);
                }
                self.depth -= 1;
                Tag::List(et, v)
            }
            10 => {
                self.depth += 1;
                if self.depth > 512 {
                    return None;
                }
                let mut c = Compound::new();
                loop {
                    let t = self.array::<1>()?[0];
                    if t == 0 {
                        break;
                    }
                    let k = self.string()?;
                    let v = self.payload(t)?;
                    c.put(&k, v);
                }
                self.depth -= 1;
                // The file lists slots top down, so reversing restores which key of a collision
                // was put first, and an unchanged compound is written back in the same order.
                c.0.reverse();
                Tag::Compound(c)
            }
            11 => {
                let n = self.len()?;
                (0..n).map(|_| self.array().map(i32::from_be_bytes)).collect::<Option<Vec<_>>>().map(Tag::IntArray)?
            }
            12 => {
                let n = self.len()?;
                (0..n).map(|_| self.array().map(i64::from_be_bytes)).collect::<Option<Vec<_>>>().map(Tag::LongArray)?
            }
            _ => return None,
        })
    }
}

pub fn read(bytes: &[u8]) -> Option<Compound> {
    let mut r = Reader { b: bytes, depth: 0 };
    if r.array::<1>()?[0] != 10 {
        return None;
    }
    r.string()?;
    match r.payload(10)? {
        Tag::Compound(c) => Some(c),
        _ => None,
    }
}
