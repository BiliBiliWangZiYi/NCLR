//! NBT outside the game: entity data in clips, and files. Binary, big-endian, as the game writes it.
//! Written after the format's public description (minecraft.wiki, "NBT format").

#[derive(Clone, Debug, PartialEq)]
pub enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Bytes(Vec<i8>),
    Text(String),
    List(Vec<Tag>),
    Compound(Compound),
    Ints(Vec<i32>),
    Longs(Vec<i64>),
}

/// Keys in the order they were read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Compound(pub Vec<(String, Tag)>);

/// The format's numbers for the kinds of tag, and how deep the game lets them nest.
mod kind {
    pub const END: u8 = 0;
    pub const BYTE: u8 = 1;
    pub const SHORT: u8 = 2;
    pub const INT: u8 = 3;
    pub const LONG: u8 = 4;
    pub const FLOAT: u8 = 5;
    pub const DOUBLE: u8 = 6;
    pub const BYTES: u8 = 7;
    pub const TEXT: u8 = 8;
    pub const LIST: u8 = 9;
    pub const COMPOUND: u8 = 10;
    pub const INTS: u8 = 11;
    pub const LONGS: u8 = 12;
    pub const DEEPEST: u32 = 512;
}

impl Compound {
    fn place(&self, key: &str) -> Option<usize> {
        self.0.iter().position(|(name, _)| name == key)
    }
    pub fn get(&self, key: &str) -> Option<&Tag> {
        self.place(key).map(|i| &self.0[i].1)
    }
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Tag> {
        self.place(key).map(|i| &mut self.0[i].1)
    }
    pub fn put(&mut self, key: &str, tag: Tag) {
        match self.place(key) {
            Some(i) => self.0[i].1 = tag,
            None => self.0.push((key.to_owned(), tag)),
        }
    }
    pub fn remove(&mut self, key: &str) -> Option<Tag> {
        self.place(key).map(|i| self.0.remove(i).1)
    }
    pub fn text(&self, key: &str) -> Option<&str> {
        self.get(key)?.text()
    }
    pub fn compound(&self, key: &str) -> Option<&Compound> {
        self.get(key)?.compound()
    }
    pub fn list(&self, key: &str) -> Option<&[Tag]> {
        if let Tag::List(items) = self.get(key)? { Some(items) } else { None }
    }
    /// Any number.
    pub fn number(&self, key: &str) -> Option<f64> {
        self.get(key)?.number()
    }
    /// A list of numbers or an int array.
    pub fn numbers(&self, key: &str) -> Option<Vec<f64>> {
        match self.get(key)? {
            Tag::Ints(all) => Some(all.iter().copied().map(f64::from).collect()),
            Tag::List(all) => all.iter().map(Tag::number).collect(),
            _ => None,
        }
    }

    /// The network form: a compound without a name, as in [`super::edit::Tile::nbt`].
    pub fn network(&self) -> Vec<u8> {
        let mut w = Writer(vec![kind::COMPOUND]);
        w.fields(self);
        w.0
    }
    pub fn from_network(bytes: &[u8]) -> Option<Self> {
        let mut left = Left(bytes);
        left.starts_compound()?;
        left.fields(0)
    }
    /// The form of files: the root compound has a (usually empty) name.
    pub fn file(&self, name: &str) -> Vec<u8> {
        let mut w = Writer(vec![kind::COMPOUND]);
        w.text(name);
        w.fields(self);
        w.0
    }
    pub fn from_file(bytes: &[u8]) -> Option<Self> {
        let mut left = Left(bytes);
        left.starts_compound()?;
        left.text()?;
        left.fields(0)
    }
}

impl Tag {
    pub fn number(&self) -> Option<f64> {
        Some(match self {
            Tag::Byte(n) => (*n).into(),
            Tag::Short(n) => (*n).into(),
            Tag::Int(n) => (*n).into(),
            Tag::Long(n) => *n as f64,
            Tag::Float(n) => (*n).into(),
            Tag::Double(n) => *n,
            _ => return None,
        })
    }
    pub fn text(&self) -> Option<&str> {
        if let Tag::Text(text) = self { Some(text) } else { None }
    }
    pub fn compound(&self) -> Option<&Compound> {
        if let Tag::Compound(inner) = self { Some(inner) } else { None }
    }
}

struct Writer(Vec<u8>);
impl Writer {
    /// A length, then every number.
    fn array<T: Copy, const N: usize>(&mut self, all: &[T], bytes: impl Fn(T) -> [u8; N]) {
        self.0.extend((all.len() as i32).to_be_bytes());
        self.0.reserve(all.len() * N);
        all.iter().for_each(|&n| self.0.extend(bytes(n)));
    }
    /// Java's own UTF-8: characters past U+FFFF as two halves, U+0000 as two bytes. Its length is
    /// a 16-bit number, so what does not fit is cut off.
    fn text(&mut self, text: &str) {
        let start = self.0.len();
        self.0.extend([0, 0]);
        for unit in text.encode_utf16() {
            let low = |shift: u16| 0x80 | (unit >> shift & 0x3F) as u8;
            let (bytes, n) = match unit {
                1..=0x7F => ([unit as u8, 0, 0], 1),
                0..=0x7FF => ([0xC0 | (unit >> 6) as u8, low(0), 0], 2),
                _ => ([0xE0 | (unit >> 12) as u8, low(6), low(0)], 3),
            };
            if self.0.len() - start - 2 + n > usize::from(u16::MAX) {
                break;
            }
            self.0.extend(&bytes[..n]);
        }
        let long = (self.0.len() - start - 2) as u16;
        self.0[start..start + 2].copy_from_slice(&long.to_be_bytes());
    }
    fn fields(&mut self, c: &Compound) {
        for (name, tag) in &c.0 {
            // The kind stands before the name and is known once the tag is written.
            let at = self.0.len();
            self.0.push(kind::END);
            self.text(name);
            self.0[at] = self.tag(tag);
        }
        self.0.push(kind::END);
    }
    /// What a tag holds; answers its kind.
    fn tag(&mut self, tag: &Tag) -> u8 {
        match tag {
            Tag::Byte(n) => {
                self.0.extend(n.to_be_bytes());
                kind::BYTE
            }
            Tag::Short(n) => {
                self.0.extend(n.to_be_bytes());
                kind::SHORT
            }
            Tag::Int(n) => {
                self.0.extend(n.to_be_bytes());
                kind::INT
            }
            Tag::Long(n) => {
                self.0.extend(n.to_be_bytes());
                kind::LONG
            }
            Tag::Float(n) => {
                self.0.extend(n.to_be_bytes());
                kind::FLOAT
            }
            Tag::Double(n) => {
                self.0.extend(n.to_be_bytes());
                kind::DOUBLE
            }
            Tag::Bytes(all) => {
                self.array(all, i8::to_be_bytes);
                kind::BYTES
            }
            Tag::Ints(all) => {
                self.array(all, i32::to_be_bytes);
                kind::INTS
            }
            Tag::Longs(all) => {
                self.array(all, i64::to_be_bytes);
                kind::LONGS
            }
            Tag::Text(text) => {
                self.text(text);
                kind::TEXT
            }
            Tag::Compound(inner) => {
                self.fields(inner);
                kind::COMPOUND
            }
            Tag::List(items) => {
                // One kind for all of them; an empty list has none.
                let at = self.0.len();
                self.0.push(kind::END);
                self.0.extend((items.len() as i32).to_be_bytes());
                for item in items {
                    self.0[at] = self.tag(item);
                }
                kind::LIST
            }
        }
    }
}

/// The bytes not read yet.
struct Left<'a>(&'a [u8]);
impl<'a> Left<'a> {
    fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let (now, later) = self.0.split_at_checked(n)?;
        self.0 = later;
        Some(now)
    }
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.bytes(N)?.try_into().ok()
    }
    fn starts_compound(&mut self) -> Option<()> {
        (self.array()? == [kind::COMPOUND]).then_some(())
    }
    fn length(&mut self) -> Option<usize> {
        i32::from_be_bytes(self.array()?).try_into().ok()
    }
    /// A length, then so many numbers.
    fn numbers<T, const N: usize>(&mut self, number: fn([u8; N]) -> T) -> Option<Vec<T>> {
        let size = self.length()?.checked_mul(N)?;
        Some(self.bytes(size)?.as_chunks::<N>().0.iter().map(|b| number(*b)).collect())
    }
    fn text(&mut self) -> Option<String> {
        let size = u16::from_be_bytes(self.array()?);
        let mut bytes = self.bytes(size.into())?.iter().map(|b| u16::from(*b));
        let mut units = Vec::with_capacity(size.into());
        while let Some(first) = bytes.next() {
            let mut more = |high: u16| bytes.next().filter(|b| b >> 6 == 2).map(|b| high << 6 | b & 0x3F);
            units.push(match first >> 4 {
                0..=7 => first,
                12 | 13 => more(first & 0x1F)?,
                14 => {
                    let high = more(first & 0x0F)?;
                    more(high)?
                }
                _ => return None,
            });
        }
        // Halves without their partner are allowed in Java's texts.
        Some(String::from_utf16_lossy(&units))
    }
    fn fields(&mut self, depth: u32) -> Option<Compound> {
        let mut out = Compound::default();
        loop {
            let [kind] = self.array()?;
            if kind == kind::END {
                return Some(out);
            }
            let name = self.text()?;
            out.0.push((name, self.tag(kind, depth)?));
        }
    }
    fn tag(&mut self, kind: u8, depth: u32) -> Option<Tag> {
        if depth > kind::DEEPEST {
            return None;
        }
        Some(match kind {
            kind::BYTE => Tag::Byte(i8::from_be_bytes(self.array()?)),
            kind::SHORT => Tag::Short(i16::from_be_bytes(self.array()?)),
            kind::INT => Tag::Int(i32::from_be_bytes(self.array()?)),
            kind::LONG => Tag::Long(i64::from_be_bytes(self.array()?)),
            kind::FLOAT => Tag::Float(f32::from_be_bytes(self.array()?)),
            kind::DOUBLE => Tag::Double(f64::from_be_bytes(self.array()?)),
            kind::BYTES => Tag::Bytes(self.numbers(i8::from_be_bytes)?),
            kind::INTS => Tag::Ints(self.numbers(i32::from_be_bytes)?),
            kind::LONGS => Tag::Longs(self.numbers(i64::from_be_bytes)?),
            kind::TEXT => Tag::Text(self.text()?),
            kind::COMPOUND => Tag::Compound(self.fields(depth + 1)?),
            kind::LIST => {
                let [of] = self.array()?;
                // A list of "nothing" is empty whatever length it claims.
                let n = self.length()?;
                let n = if of == kind::END { 0 } else { n };
                (0..n).map(|_| self.tag(of, depth + 1)).collect::<Option<_>>().map(Tag::List)?
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn everything_comes_back_and_bad_data_is_refused() {
        let mut c = Compound::default();
        c.put("text", Tag::Text("a\0ü€😀".into()));
        c.put("list", Tag::List(vec![Tag::Double(1.5), Tag::Double(-2.0)]));
        c.put("ints", Tag::Ints(vec![1, -2]));
        c.put("longs", Tag::Longs(vec![i64::MIN]));
        c.put("in", Tag::Compound(Compound(vec![("b".into(), Tag::Bytes(vec![-1, 2])), ("s".into(), Tag::Short(-3))])));
        c.put("none", Tag::List(vec![]));
        assert_eq!(Compound::from_network(&c.network()), Some(c.clone()));
        let f = c.file("root");
        assert_eq!(Compound::from_file(&f), Some(c));
        assert!((0..f.len()).all(|n| Compound::from_file(&f[..n]).is_none()));
    }
}
