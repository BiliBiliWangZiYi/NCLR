//! Just enough JSON and base64 to keep the inventory buttons and to share them.

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Words(String),
    List(Vec<Json>),
    Map(Vec<(String, Json)>),
}

impl Json {
    pub fn parse(text: &str) -> Option<Self> {
        let mut reader = Scan { rest: text };
        let value = reader.value(0)?;
        reader.space();
        reader.rest.is_empty().then_some(value)
    }
    pub fn get(&self, key: &str) -> Option<&Self> {
        match self {
            Self::Map(entries) => entries.iter().find(|e| e.0 == key).map(|e| &e.1),
            _ => None,
        }
    }
    pub fn list(&self) -> Option<&[Self]> {
        if let Self::List(list) = self { Some(list) } else { None }
    }
    pub fn text(&self) -> Option<&str> {
        if let Self::Words(text) = self { Some(text) } else { None }
    }
    pub fn number(&self) -> Option<f64> {
        if let Self::Number(n) = self { Some(*n) } else { None }
    }
    pub fn is_true(&self) -> bool {
        *self == Self::Bool(true)
    }
}

struct Scan<'a> {
    rest: &'a str,
}
impl Scan<'_> {
    fn space(&mut self) {
        self.rest = self.rest.trim_start();
    }
    fn takes(&mut self, what: &str) -> bool {
        self.space();
        let rest = self.rest.strip_prefix(what);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }
    fn value(&mut self, deep: usize) -> Option<Json> {
        if deep > 16 {
            return None;
        }
        self.space();
        if self.rest.starts_with('"') {
            return self.string().map(Json::Words);
        }
        for (word, value) in [("null", Json::Null), ("true", Json::Bool(true)), ("false", Json::Bool(false))] {
            if self.takes(word) {
                return Some(value);
            }
        }
        if self.takes("[") {
            let mut list = Vec::new();
            if self.takes("]") {
                return Some(Json::List(list));
            }
            loop {
                list.push(self.value(deep + 1)?);
                if self.takes("]") {
                    return Some(Json::List(list));
                }
                self.takes(",").then_some(())?;
            }
        }
        if self.takes("{") {
            let mut map = Vec::new();
            if self.takes("}") {
                return Some(Json::Map(map));
            }
            loop {
                self.space();
                let key = self.string()?;
                self.takes(":").then_some(())?;
                map.push((key, self.value(deep + 1)?));
                if self.takes("}") {
                    return Some(Json::Map(map));
                }
                self.takes(",").then_some(())?;
            }
        }
        let end = self.rest.find(|c: char| !matches!(c, '0'..='9' | '-' | '+' | '.' | 'e' | 'E')).unwrap_or(self.rest.len());
        let (number, rest) = self.rest.split_at(end);
        self.rest = rest;
        number.parse().ok().filter(|n: &f64| n.is_finite()).map(Json::Number)
    }
    fn string(&mut self) -> Option<String> {
        let mut chars = self.rest.strip_prefix('"')?.chars();
        let mut out = String::new();
        loop {
            match chars.next()? {
                '"' => break,
                '\\' => match chars.next()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    'b' | 'f' => {}
                    'u' => {
                        let code: String = chars.by_ref().take(4).collect();
                        // Halves of a pair stand for signs no command or icon has.
                        out.push(char::from_u32(u32::from_str_radix(&code, 16).ok()?).unwrap_or('?'));
                    }
                    other => out.push(other),
                },
                c => out.push(c),
            }
        }
        self.rest = chars.as_str();
        Some(out)
    }
}

/// `text` as a JSON string, its quotes included.
pub fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_control() => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}

const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let bits = (0..3).fold(0_u32, |bits, i| bits << 8 | u32::from(three.get(i).copied().unwrap_or(0)));
        for i in 0..4 {
            let sign = SIGNS[(bits >> (18 - 6 * i) & 63) as usize];
            out.push(if i <= three.len() { char::from(sign) } else { '=' });
        }
    }
    out
}
pub fn decode(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut bits, mut held) = (Vec::new(), 0_u32, 0);
    for byte in text.trim().trim_end_matches('=').bytes() {
        let sign = SIGNS.iter().position(|s| *s == byte)?;
        bits = bits << 6 | sign as u32;
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held & 255) as u8);
        }
    }
    Some(out)
}
