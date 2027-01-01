//! JSON as Jade's `JsonConfig` reads and writes it (Gson, pretty printed), and
//! the iteration order of `java.util.HashMap`, which decides the key order.

#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    /// The number as Java prints it.
    Num(String),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    pub fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(m) => m.iter().find(|e| e.0 == key).map(|e| &e.1),
            _ => None,
        }
    }
    pub fn bool(&self) -> Option<bool> {
        if let J::Bool(b) = self { Some(*b) } else { None }
    }
    pub fn str(&self) -> Option<&str> {
        if let J::Str(s) = self { Some(s) } else { None }
    }
    pub fn f32(&self) -> Option<f32> {
        if let J::Num(n) = self { n.parse().ok() } else { None }
    }
    /// `Number.intValue`.
    pub fn i32(&self) -> Option<i32> {
        if let J::Num(n) = self {
            n.parse::<i64>().map(|v| v as i32).ok().or_else(|| n.parse::<f64>().ok().map(|v| v as i32))
        } else {
            None
        }
    }
    pub fn arr(&self) -> Option<&[J]> {
        if let J::Arr(a) = self { Some(a) } else { None }
    }
    pub fn obj(&self) -> Option<&[(String, J)]> {
        if let J::Obj(a) = self { Some(a) } else { None }
    }
    pub fn float(v: f32) -> J {
        J::Num(float_to_string(v))
    }
    pub fn int(v: i32) -> J {
        J::Num(v.to_string())
    }
    pub fn s(v: impl Into<String>) -> J {
        J::Str(v.into())
    }

    /// `GSON.toJson` with pretty printing and nulls.
    pub fn pretty(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, 0);
        out
    }

    /// `GSON.toJson` on one line.
    pub fn compact(&self) -> String {
        fn go(j: &J, out: &mut String) {
            match j {
                J::Arr(a) => {
                    out.push('[');
                    for (i, v) in a.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        go(v, out);
                    }
                    out.push(']');
                }
                J::Obj(m) => {
                    out.push('{');
                    for (i, (k, v)) in m.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        write_str(out, k);
                        out.push(':');
                        go(v, out);
                    }
                    out.push('}');
                }
                j => j.write(out, 0),
            }
        }
        let mut out = String::new();
        go(self, &mut out);
        out
    }

    fn write(&self, out: &mut String, depth: usize) {
        let line = |out: &mut String, depth: usize| {
            out.push('\n');
            out.push_str(&"  ".repeat(depth));
        };
        match self {
            J::Null => out.push_str("null"),
            J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            J::Num(n) => out.push_str(n),
            J::Str(s) => write_str(out, s),
            J::Arr(a) if a.is_empty() => out.push_str("[]"),
            J::Obj(m) if m.is_empty() => out.push_str("{}"),
            J::Arr(a) => {
                out.push('[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    line(out, depth + 1);
                    v.write(out, depth + 1);
                }
                line(out, depth);
                out.push(']');
            }
            J::Obj(m) => {
                out.push('{');
                for (i, (k, v)) in m.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    line(out, depth + 1);
                    write_str(out, k);
                    out.push_str(": ");
                    v.write(out, depth + 1);
                }
                line(out, depth);
                out.push('}');
            }
        }
    }

    /// Lenient like Gson: comments, single quotes and trailing input are accepted.
    pub fn parse(text: &str) -> Result<J, String> {
        let mut p = Parser { c: text.trim_start_matches('\u{feff}').chars().collect(), i: 0 };
        p.space();
        if p.i >= p.c.len() {
            return Ok(J::Null);
        }
        p.value(0)
    }
}

/// Gson's HTML-safe string escapes.
fn write_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{c}' => out.push_str("\\f"),
            '<' | '>' | '&' | '=' | '\'' | '\u{2028}' | '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", c as u32))
            }
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

struct Parser {
    c: Vec<char>,
    i: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn space(&mut self) {
        while let Some(c) = self.peek() {
            let next = self.c.get(self.i + 1).copied();
            if c.is_whitespace() {
                self.i += 1;
            } else if c == '#' || (c == '/' && next == Some('/')) {
                while self.peek().is_some_and(|c| c != '\n') {
                    self.i += 1;
                }
            } else if c == '/' && next == Some('*') {
                self.i += 2;
                while self.i < self.c.len() && !(self.c[self.i] == '*' && self.c.get(self.i + 1) == Some(&'/')) {
                    self.i += 1;
                }
                self.i += 2;
            } else {
                break;
            }
        }
    }
    fn value(&mut self, depth: usize) -> Result<J, String> {
        if depth > 255 {
            return Err("nested too deeply".into());
        }
        self.space();
        match self.peek().ok_or("unexpected end")? {
            '{' => {
                self.i += 1;
                let mut m: Vec<(String, J)> = Vec::new();
                loop {
                    self.space();
                    match self.peek().ok_or("unexpected end")? {
                        '}' => {
                            self.i += 1;
                            return Ok(J::Obj(m));
                        }
                        ',' | ';' => {
                            self.i += 1;
                            continue;
                        }
                        _ => {}
                    }
                    let k = self.string()?;
                    self.space();
                    if !matches!(self.peek(), Some(':' | '=')) {
                        return Err(format!("expected ':' at {}", self.i));
                    }
                    self.i += 1;
                    let v = self.value(depth + 1)?;
                    match m.iter_mut().find(|e| e.0 == k) {
                        Some(e) => e.1 = v,
                        None => m.push((k, v)),
                    }
                }
            }
            '[' => {
                self.i += 1;
                let mut a = Vec::new();
                loop {
                    self.space();
                    match self.peek().ok_or("unexpected end")? {
                        ']' => {
                            self.i += 1;
                            return Ok(J::Arr(a));
                        }
                        ',' | ';' => self.i += 1,
                        _ => a.push(self.value(depth + 1)?),
                    }
                }
            }
            '"' | '\'' => Ok(J::Str(self.string()?)),
            _ => {
                let w = self.string()?;
                Ok(match w.as_str() {
                    "true" => J::Bool(true),
                    "false" => J::Bool(false),
                    "null" => J::Null,
                    w if w.starts_with(['-', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9'])
                        && w.parse::<f64>().is_ok() =>
                    {
                        J::Num(w.into())
                    }
                    w => J::Str(w.into()),
                })
            }
        }
    }
    fn string(&mut self) -> Result<String, String> {
        let q = self.peek().ok_or("unexpected end")?;
        let mut s = String::new();
        if q != '"' && q != '\'' {
            while let Some(c) = self.peek() {
                if c.is_whitespace() || "{}[]:,;=#/\\\"'".contains(c) {
                    break;
                }
                s.push(c);
                self.i += 1;
            }
            return if s.is_empty() { Err(format!("unexpected '{q}' at {}", self.i)) } else { Ok(s) };
        }
        self.i += 1;
        let mut units: Vec<u16> = Vec::new();
        let mut buf = [0u16; 2];
        loop {
            let c = self.peek().ok_or("unterminated string")?;
            self.i += 1;
            if c == q {
                return Ok(String::from_utf16_lossy(&units));
            }
            let c = if c == '\\' {
                let e = self.peek().ok_or("unterminated string")?;
                self.i += 1;
                match e {
                    'u' => {
                        let end = self.i + 4;
                        let hex: String = self.c.get(self.i..end).ok_or("bad escape")?.iter().collect();
                        units.push(u16::from_str_radix(&hex, 16).map_err(|e| e.to_string())?);
                        self.i = end;
                        continue;
                    }
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    'b' => '\u{8}',
                    'f' => '\u{c}',
                    e => e,
                }
            } else {
                c
            };
            units.extend_from_slice(c.encode_utf16(&mut buf));
        }
    }
}

/// `Float.toString`.
pub fn float_to_string(v: f32) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    let a = v.abs();
    if a == 0.0 || (1e-3..1e7).contains(&a) {
        let s = format!("{v}");
        return if s.contains('.') { s } else { s + ".0" };
    }
    let s = format!("{v:E}");
    let (m, e) = s.split_once('E').unwrap_or((&s, "0"));
    if m.contains('.') { format!("{m}E{e}") } else { format!("{m}.0E{e}") }
}
