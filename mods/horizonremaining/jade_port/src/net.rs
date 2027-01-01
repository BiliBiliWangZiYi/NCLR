//! The packets of `network/*` on Java's channel names. A tag travels as the binary NBT of
//! `ByteBufCodecs.COMPOUND_TAG`; the two requests carry their fields in one tag, as they
//! only ever reach a Horizon server.
use mod_api::{ClientHost, Compound, PayloadBytes, PayloadId, PlayerRef, ServerHost, Tag};

pub const HELLO: &str = "jade:client_handshake";
pub const REQUEST_BLOCK: &str = "jade:request_block";
pub const REQUEST_ENTITY: &str = "jade:request_entity";
pub const SERVERBOUND: [&str; 3] = [HELLO, REQUEST_BLOCK, REQUEST_ENTITY];
pub const WELCOME: &str = "jade:server_handshake";
pub const DATA: &str = "jade:receive_data";
pub const SHOW: &str = "jade:show_overlay";
pub const CLIENTBOUND: [&str; 3] = [WELCOME, DATA, SHOW];
/// `Jade.PROTOCOL_VERSION`.
pub const PROTOCOL: &str = "9";
/// `ReceiveDataPacket.MAX_SIZE`.
const MAX_SIZE: usize = 16 * 1024;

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

/// `FriendlyByteBuf.writeNbt`.
pub fn write(c: Compound) -> Vec<u8> {
    let mut out = vec![10];
    body(&mut out, &Tag::Compound(c));
    out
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

pub fn read(bytes: &[u8]) -> Option<Compound> {
    let mut r = Reader(bytes);
    let [id] = r.take()?;
    match r.body(id, 0)? {
        Tag::Compound(c) => Some(c),
        _ => None,
    }
}

pub fn to_server(host: &dyn ClientHost, channel: &str, c: Compound) {
    if let Err(e) = host.queue_payload_to_server(&PayloadId(channel.to_owned()), PayloadBytes(write(c))) {
        log::debug!("{channel} not sent: {e:?}");
    }
}

pub fn to_player(host: &mut dyn ServerHost, player: PlayerRef, channel: &str, bytes: Vec<u8>) {
    if let Err(e) = player.send_payload(host, &PayloadId(channel.to_owned()), PayloadBytes(bytes)) {
        log::debug!("{channel} not sent: {e:?}");
    }
}

fn size(t: &Tag) -> usize {
    let mut out = Vec::new();
    body(&mut out, t);
    out.len()
}

/// `ReceiveDataPacket.removeLargest`.
fn remove_largest(c: &mut Compound, depth: u32) -> bool {
    let Some(key) = c.iter().max_by_key(|(_, t)| size(t)).map(|(k, _)| k.clone()) else { return false };
    let smaller = match c.get_mut(&key) {
        Some(Tag::Compound(inner)) if depth < 1 => remove_largest(inner, depth + 1),
        _ => false,
    };
    if !smaller {
        c.remove(&key);
    }
    true
}

/// `ReceiveDataPacket.send`.
pub fn send_data(host: &mut dyn ServerHost, player: PlayerRef, mut c: Compound) {
    let mut bytes = write(c.clone());
    for _ in 0..10 {
        if bytes.len() <= MAX_SIZE {
            break;
        }
        remove_largest(&mut c, 0);
        bytes = write(c.clone());
    }
    if bytes.len() <= MAX_SIZE {
        to_player(host, player, DATA, bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_comes_back_as_it_was() {
        let list = Tag::List(vec![Tag::Int(4), Tag::String("é\u{1f600}\0".into()), Tag::compound([("a", Tag::Byte(1))])]);
        let Tag::Compound(c) = Tag::compound([
            ("list", list),
            ("ints", Tag::IntArray(vec![1, -2])),
            ("f", Tag::Float(1.5f32.to_bits())),
            ("empty", Tag::List(Vec::new())),
        ]) else {
            unreachable!()
        };
        assert_eq!(read(&write(c.clone())), Some(c));
    }

    #[test]
    fn the_largest_part_goes_first() {
        let mut c = Compound::new();
        c.insert("big".into(), Tag::ByteArray(vec![0; 100]));
        c.insert("x".into(), Tag::Int(1));
        assert!(remove_largest(&mut c, 0));
        assert_eq!(c.len(), 1);
        assert!(c.contains_key(&"x".into()));
    }
}
