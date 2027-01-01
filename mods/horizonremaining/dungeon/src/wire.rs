//! Reads the bodies of the server's packets: only what no list of the game tells.

use crate::json;

/// What is left to read of a body.
#[derive(Clone, Copy)]
pub struct Body<'a>(pub &'a [u8]);
impl<'a> Body<'a> {
    pub fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (own, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*own)
    }
    pub fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let (own, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(own)
    }
    pub fn byte(&mut self) -> Option<u8> {
        self.take::<1>().map(|b| b[0])
    }
    pub fn varint(&mut self) -> Option<i32> {
        let mut out = 0u32;
        for n in 0..5 {
            let byte = self.byte()?;
            out |= u32::from(byte & 0x7F) << (7 * n);
            if byte & 0x80 == 0 {
                return Some(out as i32);
            }
        }
        None
    }
    /// The number of an entity.
    pub fn id(&mut self) -> Option<u32> {
        self.varint().map(|n| n as u32)
    }
    pub fn double(&mut self) -> Option<f64> {
        self.take().map(f64::from_be_bytes)
    }
    pub fn float(&mut self) -> Option<f32> {
        self.take().map(f32::from_be_bytes)
    }
    pub fn point(&mut self) -> Option<[f64; 3]> {
        Some([self.double()?, self.double()?, self.double()?])
    }
    pub fn text(&mut self) -> Option<String> {
        let n = usize::try_from(self.varint()?).ok()?;
        Some(String::from_utf8_lossy(self.bytes(n)?).into_owned())
    }
    /// A chat text, with `§` codes.
    pub fn chat(&mut self) -> Option<String> {
        let kind = self.byte()?;
        let mut out = String::new();
        self.tag(kind, 0)?.flat(&mut out);
        Some(out)
    }
    fn tag(&mut self, kind: u8, deep: usize) -> Option<Tag> {
        if deep > 32 {
            return None;
        }
        let bytes = match kind {
            0 => 0,
            1 => 1,
            2 => 2,
            3 | 5 => 4,
            4 | 6 => 8,
            7 => self.long()?,
            11 => self.long()?.checked_mul(4)?,
            12 => self.long()?.checked_mul(8)?,
            8 => return self.name().map(Tag::Text),
            9 => {
                let (kind, n) = (self.byte()?, self.long()?);
                return (0..n.min(4096)).map(|_| self.tag(kind, deep + 1)).collect::<Option<_>>().map(Tag::List);
            }
            10 => {
                let mut all = Vec::new();
                loop {
                    let kind = self.byte()?;
                    if kind == 0 {
                        return Some(Tag::Map(all));
                    }
                    all.push((self.name()?, self.tag(kind, deep + 1)?));
                }
            }
            _ => return None,
        };
        self.bytes(bytes)?;
        Some(Tag::Other)
    }
    fn long(&mut self) -> Option<usize> {
        self.take().map(|n| u32::from_be_bytes(n) as usize)
    }
    fn name(&mut self) -> Option<String> {
        let n = usize::from(u16::from_be_bytes(self.take()?));
        Some(String::from_utf8_lossy(self.bytes(n)?).into_owned())
    }
}
enum Tag {
    Text(String),
    List(Vec<Tag>),
    Map(Vec<(String, Tag)>),
    Other,
}
impl Tag {
    fn flat(&self, out: &mut String) {
        const NAMES: [&str; 16] = [
            "black", "dark_blue", "dark_green", "dark_aqua", "dark_red", "dark_purple", "gold", "gray", "dark_gray", "blue", "green", "aqua", "red", "light_purple", "yellow", "white",
        ];
        match self {
            Self::Text(text) => out.push_str(text),
            Self::List(all) => all.iter().for_each(|n| n.flat(out)),
            Self::Map(all) => {
                let of = |key: &str| all.iter().find(|e| e.0 == key).map(|e| &e.1);
                if let Some(Self::Text(name)) = of("color") && let Some(n) = NAMES.iter().position(|c| c == name) {
                    out.extend(['§', char::from_digit(n as u32, 16).unwrap_or('f')]);
                }
                // One of a list that is no compound by itself is under an empty name.
                ["", "text", "extra"].iter().filter_map(|key| of(key)).for_each(|n| n.flat(out));
            }
            Self::Other => {}
        }
    }
}

/// The name of the team of a `set_player_team` packet, and what it writes around its names: a line of
/// the scoreboard.
pub fn team(body: &[u8]) -> Option<(String, String)> {
    let mut body = Body(body);
    let team = body.text()?;
    if !matches!(body.byte()?, 0 | 2) {
        return None;
    }
    body.chat()?;
    Some((team, body.chat()? + &body.chat()?))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pin {
    /// The kind of it: 1 for the player's own.
    pub kind: i32,
    pub at: [f32; 2],
    pub yaw: f32,
}
/// A `map_item_data` packet: the map's number, and who is on it when it says.
pub fn map(body: &[u8]) -> Option<(i32, Option<Vec<Pin>>)> {
    let mut body = Body(body);
    let id = body.varint()?;
    body.take::<2>()?;
    if body.byte()? == 0 {
        return Some((id, None));
    }
    let count = body.varint()?;
    let mut pins = Vec::new();
    for _ in 0..count.min(64) {
        let kind = body.varint()?;
        let [x, y, turn] = body.take::<3>()?.map(|b| b as i8);
        if body.byte()? != 0 {
            body.chat()?;
        }
        // From -128 to 127 on the wire, two to a pixel.
        let place = |n: i8| (f32::from(n) + 128.0) / 2.0;
        pins.push(Pin { kind, at: [place(x), place(y)], yaw: f32::from(turn as u8 & 15) * 22.5 });
    }
    Some((id, Some(pins)))
}

/// A `level_particles` packet.
#[derive(Clone, Copy, Debug)]
pub struct Puff {
    /// Whether it shows from afar.
    pub far: bool,
    pub at: [f64; 3],
    pub spread: [f32; 3],
    pub speed: [f32; 3],
    pub count: i32,
}
/// A `boss_event` packet: whose bar, its new name and how full it is, when it says; none when it goes.
pub fn bar(body: &[u8]) -> Option<(u128, Option<String>, Option<f32>)> {
    let mut body = Body(body);
    let id = u128::from_be_bytes(body.take()?);
    Some(match body.varint()? {
        0 => (id, Some(body.chat()?), Some(body.float()?)),
        2 => (id, None, Some(body.float()?)),
        3 => (id, Some(body.chat()?), None),
        _ => (id, None, None),
    })
}
/// A `sound` packet of one the game has no number for: its name, where, how loud, how high.
pub fn sound(body: &[u8]) -> Option<(String, [f64; 3], f32, f32)> {
    let mut body = Body(body);
    if body.varint()? != 0 {
        return None;
    }
    let name = body.text()?;
    if body.byte()? != 0 {
        body.float()?;
    }
    body.varint()?;
    let mut n = || Some(f64::from(i32::from_be_bytes(body.take()?)) / 8.0);
    let at = [n()?, n()?, n()?];
    Some((name, at, body.float()?, body.float()?))
}
pub fn puff(body: &[u8]) -> Option<Puff> {
    let mut body = Body(body);
    body.varint()?;
    let [far, _] = body.take()?;
    let at = body.point()?;
    let mut three = || Some([body.float()?, body.float()?, body.float()?]);
    Some(Puff { far: far != 0, at, spread: three()?, speed: three()?, count: body.varint()? })
}
/// An `add_entity` packet: its number, its kind and where it is.
pub fn comes(body: &[u8]) -> Option<(u32, i32, [f64; 3])> {
    let mut body = Body(body);
    let id = body.id()?;
    body.take::<16>()?;
    Some((id, body.varint()?, body.point()?))
}
/// A `remove_entities` packet.
pub fn goes(body: &[u8]) -> Vec<u32> {
    let mut body = Body(body);
    let count = body.varint().unwrap_or(0).clamp(0, 4096);
    (0..count).map_while(|_| body.id()).collect()
}
/// An `entity_event` packet: whose, and which.
pub fn event(body: &[u8]) -> Option<(u32, u8)> {
    let mut body = Body(body);
    Some((u32::from_be_bytes(body.take()?), body.byte()?))
}

/// The skin of a head, wherever its address is written: in base64, in a long run.
pub fn skin(body: &[u8]) -> Option<String> {
    let sign = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/');
    for run in body.split(|b| !sign(b)).filter(|r| r.len() >= 100) {
        // Its length before it may look like a part of it.
        for from in 0..4 {
            let run = &run[from..];
            let Some(said) = std::str::from_utf8(&run[..run.len() / 4 * 4]).ok().and_then(json::decode) else { continue };
            let said = String::from_utf8_lossy(&said).into_owned();
            if let Some((_, hash)) = said.split_once("/texture/") {
                return Some(hash.chars().take_while(char::is_ascii_hexdigit).collect());
            }
        }
    }
    None
}
/// Whether `body` holds the text `id`, whole: its length comes first, on two bytes.
pub fn holds(body: &[u8], id: &str) -> bool {
    let long = (id.len() as u16).to_be_bytes();
    body.windows(id.len() + 2).any(|w| w[..2] == long && w[2..] == *id.as_bytes())
}
