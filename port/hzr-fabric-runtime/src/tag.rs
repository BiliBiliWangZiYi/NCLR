//! NBT values retained by client callbacks. The protocol adapter does the
//! network encoding, including string and packet size checks.
use super::*;
use game::TAG;

const KINDS: [&str; 13] = [
    "End",
    "Byte",
    "Short",
    "Int",
    "Long",
    "Float",
    "Double",
    "ByteArray",
    "String",
    "List",
    "Compound",
    "IntArray",
    "LongArray",
];
pub fn kind(vm: &Vm, value: Value) -> Result<u8> {
    let name = vm
        .kind(value)?
        .strip_prefix("net/minecraft/nbt/")
        .and_then(|x| x.strip_suffix("Tag"))
        .ok_or("expected NBT tag")?;
    KINDS
        .iter()
        .position(|&k| k == name)
        .map(|i| i as u8)
        .ok_or_else(|| "unknown NBT type".into())
}
pub fn make(vm: &mut Vm, kind: u8, raw: Value) -> Result<Value> {
    let ty = KINDS.get(usize::from(kind)).ok_or("unknown tag type")?;
    let tag = vm.alloc(&format!("net/minecraft/nbt/{ty}Tag"))?;
    if raw != Null {
        vm.set(tag, "#nbt", raw)?;
    }
    Ok(tag)
}
pub fn put(vm: &mut Vm, tag: Value, key: &str, v: Value) -> Result<Value> {
    if key.len() > 1024 || vm.obj(tag)?.fields.len() >= 1024 {
        return Err("tag limit".into());
    }
    let k = format!("#k/{key}");
    let old = vm.obj(tag)?.get(&k).unwrap_or(Null);
    if v == Null {
        vm.obj_mut(tag)?.fields.remove(&k);
    } else {
        vm.set(tag, &k, v)?;
    }
    Ok(old)
}
pub fn entries(vm: &Vm, tag: Value) -> Result<impl Iterator<Item = (&str, Value)>> {
    Ok(vm
        .obj(tag)?
        .fields
        .iter()
        .filter_map(|(s, v)| s.strip_prefix("#k/").map(|s| (s, *v))))
}
pub fn raw(vm: &Vm, tag: Value) -> Result<Value> {
    vm.obj(tag)?
        .get("#nbt")
        .ok_or_else(|| "invalid nbt value".into())
}

pub fn from_snbt(vm: &mut Vm, text: &str) -> Result<Value> {
    let mut parser = Snbt { src: text.as_bytes(), pos: 0 };
    parser.ws();
    let value = parser.value(vm)?;
    parser.ws();
    if parser.pos != parser.src.len() {
        return Err("trailing SNBT".into());
    }
    if kind(vm, value).ok() != Some(10) {
        return Err("SNBT root is not a compound".into());
    }
    let raw = vm.string(text)?;
    vm.set(value, "#nbt", raw)?;
    Ok(value)
}

pub fn snbt(vm: &Vm, tag: Value) -> Result<String> {
    let ty = kind(vm, tag)?;
    match ty {
        10 => {
            let fields: Vec<(String, Value)> = entries(vm, tag)?
                .map(|(key, value)| (key.to_owned(), value))
                .collect();
            if fields.is_empty() {
                if let Ok(raw) = raw(vm, tag)
                    && let Ok(text) = vm.text(raw)
                {
                    return Ok(text.to_owned());
                }
                return Ok("{}".into());
            }
            let mut out = String::from("{");
            for (index, (key, value)) in fields.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&snbt_key(key));
                out.push(':');
                out.push_str(&snbt(vm, *value)?);
            }
            out.push('}');
            Ok(out)
        }
        8 => {
            let raw = raw(vm, tag)?;
            let text = vm.text(raw).unwrap_or_default();
            Ok(snbt_quote(text))
        }
        1 | 2 | 3 => {
            let value = raw(vm, tag)?;
            let number = value.int().unwrap_or(0);
            Ok(match ty {
                1 => format!("{number}b"),
                2 => format!("{number}s"),
                _ => number.to_string(),
            })
        }
        4 => {
            let value = raw(vm, tag)?;
            Ok(format!("{}L", value.long().unwrap_or(0)))
        }
        5 => {
            let value = raw(vm, tag)?;
            Ok(format!("{}f", vm.display(value).unwrap_or_else(|_| "0.0".into())))
        }
        6 => {
            let value = raw(vm, tag)?;
            Ok(format!("{}d", vm.display(value).unwrap_or_else(|_| "0.0".into())))
        }
        9 | 11 | 12 => {
            if let Ok(raw) = raw(vm, tag)
                && let Ok(text) = vm.text(raw)
            {
                return Ok(text.to_owned());
            }
            Ok("[]".into())
        }
        0 => Ok(String::new()),
        _ => Ok("{}".into()),
    }
}

fn snbt_quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn snbt_key(key: &str) -> String {
    if !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'+' | b':'))
    {
        key.to_owned()
    } else {
        snbt_quote(key)
    }
}

struct Snbt<'a> {
    src: &'a [u8],
    pos: usize,
}

impl Snbt<'_> {
    fn ws(&mut self) {
        while let Some(&b) = self.src.get(self.pos) {
            if matches!(b, b' ' | b'\n' | b'\r' | b'\t') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }
    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }
    fn value(&mut self, vm: &mut Vm) -> Result<Value> {
        self.ws();
        match self.peek() {
            Some(b'{') => self.compound(vm),
            Some(b'[') => {
                let raw = self.bracket();
                let ty = if raw.starts_with("[I;") || raw.starts_with("[I;") {
                    11
                } else if raw.starts_with("[L;") {
                    12
                } else {
                    9
                };
                let text = vm.string(&raw)?;
                make(vm, ty, text)
            }
            Some(b'"' | b'\'') => {
                let text = self.quoted()?;
                let value = vm.string(&text)?;
                make(vm, 8, value)
            }
            Some(_) => {
                let token = self.bare();
                self.scalar(vm, &token)
            }
            None => Err("unexpected end of SNBT".into()),
        }
    }
    fn compound(&mut self, vm: &mut Vm) -> Result<Value> {
        self.pos += 1;
        let tag = make(vm, 10, Null)?;
        loop {
            self.ws();
            match self.peek() {
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                None => return Err("unterminated SNBT compound".into()),
                _ => {}
            }
            let key = if matches!(self.peek(), Some(b'"' | b'\'')) {
                self.quoted()?
            } else {
                let start = self.pos;
                while let Some(b) = self.peek() {
                    if b == b':' {
                        break;
                    }
                    self.pos += 1;
                }
                String::from_utf8_lossy(&self.src[start..self.pos]).trim().to_owned()
            };
            self.ws();
            if self.peek() != Some(b':') {
                return Err("expected SNBT ':'".into());
            }
            self.pos += 1;
            let value = self.value(vm)?;
            put(vm, tag, &key, value)?;
            self.ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err("expected SNBT ',' or '}'".into()),
            }
        }
        Ok(tag)
    }
    fn bracket(&mut self) -> String {
        let start = self.pos;
        let mut depth = 0usize;
        let mut quote = None;
        while let Some(b) = self.peek() {
            self.pos += 1;
            match quote {
                Some(q) if b == b'\\' => {
                    self.pos += 1;
                }
                Some(q) if b == q => quote = None,
                Some(_) => {}
                None if b == b'"' || b == b'\'' => quote = Some(b),
                None if b == b'[' => depth += 1,
                None if b == b']' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        break;
                    }
                }
                None => {}
            }
        }
        String::from_utf8_lossy(&self.src[start..self.pos]).into_owned()
    }
    fn quoted(&mut self) -> Result<String> {
        let quote = self.peek().ok_or("missing SNBT quote")?;
        self.pos += 1;
        let mut out = String::new();
        while let Some(b) = self.peek() {
            self.pos += 1;
            if b == b'\\' {
                let Some(next) = self.peek() else { break };
                self.pos += 1;
                match next {
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'"' => out.push('"'),
                    b'\'' => out.push('\''),
                    b'\\' => out.push('\\'),
                    other => out.push(other as char),
                }
            } else if b == quote {
                return Ok(out);
            } else {
                out.push(b as char);
            }
        }
        Err("unterminated SNBT string".into())
    }
    fn bare(&mut self) -> String {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if matches!(b, b',' | b'}' | b']') {
                break;
            }
            self.pos += 1;
        }
        String::from_utf8_lossy(&self.src[start..self.pos]).trim().to_owned()
    }
    fn scalar(&mut self, vm: &mut Vm, token: &str) -> Result<Value> {
        if token == "true" {
            return make(vm, 1, I(1));
        }
        if token == "false" {
            return make(vm, 1, I(0));
        }
        let number = token
            .trim_end_matches(['b', 'B', 's', 'S', 'l', 'L', 'f', 'F', 'd', 'D']);
        let suffix = token.chars().last().map(|c| c.to_ascii_lowercase());
        let parsed_int = number.parse::<i64>().ok();
        let is_float = number.contains('.') || number.contains('e') || number.contains('E');
        let value = match (suffix, parsed_int, is_float) {
            (Some('b'), Some(n), _) => make(vm, 1, I(n as i32))?,
            (Some('s'), Some(n), _) => make(vm, 2, I(n as i32))?,
            (Some('l'), Some(n), _) => make(vm, 4, J(n))?,
            (Some('f'), _, true) => make(vm, 5, F(number.parse::<f32>().unwrap_or(0.0)))?,
            (Some('d'), _, true) => make(vm, 6, D(number.parse::<f64>().unwrap_or(0.0)))?,
            (_, Some(n), false) if n >= i32::MIN as i64 && n <= i32::MAX as i64 => {
                make(vm, 3, I(n as i32))?
            }
            (_, Some(n), false) => make(vm, 4, J(n))?,
            (_, _, true) => make(vm, 6, D(number.parse::<f64>().unwrap_or(0.0)))?,
            _ => {
                let original = vm.string(token)?;
                make(vm, 8, original)?
            }
        };
        Ok(value)
    }
}

pub(super) fn binding(vm: &mut Vm, m: &Method, o: Value, a: &[Value]) -> Result<Option<Value>> {
    let (c, n) = (m.owner.as_str(), m.name.as_str());
    if c != TAG {
        return Ok(None);
    }
    let suffix = |s: &str| {
        KINDS
            .iter()
            .position(|&k| k == if s == "Boolean" { "Byte" } else { s })
            .map(|i| i as u8)
    };
    let ret = match (n, a) {
        ("<init>", []) => Void,
        ("isEmpty", []) => I(entries(vm, o)?.next().is_none() as i32),
        ("size", []) => I(entries(vm, o)?.count() as i32),
        ("put", [k, v]) => {
            kind(vm, *v)?;
            put(vm, o, &vm.text(*k)?.to_owned(), *v)?
        }
        ("remove", [k]) => {
            put(vm, o, &vm.text(*k)?.to_owned(), Null)?;
            Void
        }
        (n, [k, v]) if n.starts_with("put") && suffix(&n[3..]).is_some() => {
            let tag = make(vm, suffix(&n[3..]).ok_or("tag type")?, *v)?;
            put(vm, o, &vm.text(*k)?.to_owned(), tag)?;
            Void
        }
        (_, [k, ..]) => {
            let value = vm
                .obj(o)?
                .get(&format!("#k/{}", vm.text(*k)?))
                .unwrap_or(Null);
            match n {
                "get" => value,
                "contains" => I((value != Null) as i32),
                "getCompoundOrEmpty" => {
                    if kind(vm, value).ok() == Some(10) {
                        value
                    } else {
                        vm.alloc(TAG)?
                    }
                }
                "getString" | "getInt" | "getLong" | "getShort" | "getByte" | "getFloat"
                | "getDouble" | "getBoolean" | "getCompound" | "getList" => {
                    let expected = match n {
                        "getString" => 8,
                        "getInt" => 3,
                        "getLong" => 4,
                        "getShort" => 2,
                        "getByte" => 1,
                        "getFloat" => 5,
                        "getDouble" => 6,
                        "getBoolean" => 1,
                        "getCompound" => 10,
                        _ => 9,
                    };
                    let opt = vm.alloc("java/util/Optional")?;
                    if kind(vm, value).ok() == Some(expected) {
                        let inner = if n == "getBoolean" {
                            I((raw(vm, value)?.int().unwrap_or(0) != 0) as i32)
                        } else {
                            raw(vm, value)?
                        };
                        vm.set(opt, "#some", inner)?;
                    }
                    opt
                }
                _ if n.starts_with("get") && n.ends_with("Or") && n.len() > 5 => {
                    let Some(ty) = suffix(&n[3..n.len() - 2]) else {
                        return Ok(None);
                    };
                    if kind(vm, value).ok() == Some(ty) {
                        raw(vm, value)?
                    } else {
                        *a.get(1).ok_or("tag default")?
                    }
                }
                _ => return Ok(None),
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(ret))
}
