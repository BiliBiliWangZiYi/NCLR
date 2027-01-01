//! NBT as text, as commands take it.
use crate::world::nbt::{Compound, Tag};
use std::fmt::Write;

pub fn write(c: &Compound) -> String {
    let mut out = String::new();
    compound(c, None, &mut out);
    out
}
/// The same over several lines, for editing.
pub fn lines(c: &Compound) -> String {
    let mut out = String::new();
    compound(c, Some(0), &mut out);
    out
}
pub fn value(t: &Tag) -> String {
    let mut out = String::new();
    tag(t, None, &mut out);
    out
}
fn new_line(depth: Option<usize>, out: &mut String) {
    if let Some(d) = depth {
        out.push('\n');
        (0..d).for_each(|_| out.push_str("  "));
    }
}
fn compound(c: &Compound, depth: Option<usize>, out: &mut String) {
    out.push('{');
    let inner = depth.map(|d| d + 1);
    for (i, (k, v)) in c.0.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        new_line(inner, out);
        let plain = !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || "_.+-".contains(c));
        if plain { out.push_str(k) } else { quoted(k, out) }
        out.push(':');
        if depth.is_some() {
            out.push(' ');
        }
        tag(v, inner, out);
    }
    if !c.0.is_empty() {
        new_line(depth, out);
    }
    out.push('}');
}
fn quoted(t: &str, out: &mut String) {
    out.push('"');
    for c in t.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
}
fn tag(t: &Tag, depth: Option<usize>, out: &mut String) {
    // Writing into a string does not fail.
    let _ = match t {
        Tag::Byte(v) => write!(out, "{v}b"),
        Tag::Short(v) => write!(out, "{v}s"),
        Tag::Int(v) => write!(out, "{v}"),
        Tag::Long(v) => write!(out, "{v}L"),
        Tag::Float(v) => write!(out, "{v}f"),
        Tag::Double(v) => write!(out, "{v}d"),
        Tag::Text(v) => {
            quoted(v, out);
            Ok(())
        }
        Tag::Bytes(v) => array("B", "b", v, out),
        Tag::Ints(v) => array("I", "", v, out),
        Tag::Longs(v) => array("L", "L", v, out),
        Tag::List(l) => {
            out.push('[');
            // Lists of compounds take lines, lists of numbers do not.
            let inner = depth.map(|d| d + 1).filter(|_| matches!(l.first(), Some(Tag::Compound(_))));
            for (i, t) in l.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                new_line(inner, out);
                tag(t, inner, out);
            }
            new_line(depth.filter(|_| inner.is_some()), out);
            out.push(']');
            Ok(())
        }
        Tag::Compound(c) => {
            compound(c, depth, out);
            Ok(())
        }
    };
}
fn array(kind: &str, end: &str, v: &[impl std::fmt::Display], out: &mut String) -> std::fmt::Result {
    write!(out, "[{kind};")?;
    for (i, v) in v.iter().enumerate() {
        write!(out, "{}{v}{end}", if i > 0 { "," } else { "" })?;
    }
    write!(out, "]")
}

/// A compound, or why it is none.
pub fn read(text: &str) -> Result<Compound, String> {
    match any(text)? {
        Tag::Compound(c) => Ok(c),
        _ => Err("it must begin with {".into()),
    }
}
pub fn any(text: &str) -> Result<Tag, String> {
    let mut r = Read { all: text.chars().collect(), at: 0 };
    let t = r.tag(0)?;
    r.space();
    if r.at < r.all.len() { Err(r.wrong("the end")) } else { Ok(t) }
}
struct Read {
    all: Vec<char>,
    at: usize,
}
impl Read {
    fn wrong(&self, what: &str) -> String {
        format!("{what} expected at character {}", self.at + 1)
    }
    fn space(&mut self) {
        while self.all.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
    }
    fn look(&mut self) -> Option<char> {
        self.space();
        self.all.get(self.at).copied()
    }
    fn take(&mut self, c: char) -> bool {
        let yes = self.look() == Some(c);
        self.at += usize::from(yes);
        yes
    }
    fn need(&mut self, c: char) -> Result<(), String> {
        if self.take(c) { Ok(()) } else { Err(self.wrong(&c.to_string())) }
    }
    /// A string in quotes, or a bare word; true for one in quotes.
    fn word(&mut self) -> Result<(String, bool), String> {
        let mut out = String::new();
        match self.look() {
            Some(q @ ('"' | '\'')) => {
                self.at += 1;
                loop {
                    let c = *self.all.get(self.at).ok_or_else(|| self.wrong("a closing quote"))?;
                    self.at += 1;
                    match c {
                        '\\' => {
                            let c = *self.all.get(self.at).ok_or_else(|| self.wrong("a character"))?;
                            self.at += 1;
                            out.push(if c == 'n' { '\n' } else { c });
                        }
                        c if c == q => return Ok((out, true)),
                        c => out.push(c),
                    }
                }
            }
            _ => {
                while let Some(&c) = self.all.get(self.at).filter(|c| c.is_alphanumeric() || "_.+-".contains(**c)) {
                    out.push(c);
                    self.at += 1;
                }
                if out.is_empty() { Err(self.wrong("a value")) } else { Ok((out, false)) }
            }
        }
    }
    fn tag(&mut self, depth: usize) -> Result<Tag, String> {
        if depth > 128 {
            return Err("it is nested too deeply".into());
        }
        if self.take('{') {
            let mut c = Compound::default();
            while !self.take('}') {
                let key = self.word()?.0;
                self.need(':')?;
                let v = self.tag(depth + 1)?;
                c.put(&key, v);
                if !self.take(',') {
                    self.need('}')?;
                    break;
                }
            }
            return Ok(Tag::Compound(c));
        }
        if self.take('[') {
            let kind = self.look().filter(|c| "BIL".contains(*c) && self.all.get(self.at + 1) == Some(&';'));
            if kind.is_some() {
                self.at += 2;
            }
            let mut l = Vec::new();
            while !self.take(']') {
                l.push(self.tag(depth + 1)?);
                if !self.take(',') {
                    self.need(']')?;
                    break;
                }
            }
            let whole = |l: &[Tag]| l.iter().map(|t| t.number().map(|n| n as i64)).collect::<Option<Vec<i64>>>().ok_or_else(|| "an array holds only numbers".to_owned());
            return Ok(match kind {
                Some('B') => Tag::Bytes(whole(&l)?.iter().map(|v| *v as i8).collect()),
                Some('I') => Tag::Ints(whole(&l)?.iter().map(|v| *v as i32).collect()),
                Some(_) => Tag::Longs(l.iter().map(|t| if let Tag::Long(v) = t { *v } else { t.number().unwrap_or(0.0) as i64 }).collect()),
                None => Tag::List(alike(l)),
            });
        }
        let (word, quoted) = self.word()?;
        Ok(if quoted { Tag::Text(word) } else { number(&word).unwrap_or(Tag::Text(word)) })
    }
}
/// A list holds one kind: what differs is wrapped, as the game itself does.
fn alike(l: Vec<Tag>) -> Vec<Tag> {
    if l.windows(2).all(|p| std::mem::discriminant(&p[0]) == std::mem::discriminant(&p[1])) {
        return l;
    }
    l.into_iter().map(|t| if let Tag::Compound(_) = t { t } else { Tag::Compound(Compound(vec![(String::new(), t)])) }).collect()
}
fn number(w: &str) -> Option<Tag> {
    match w {
        "true" => return Some(Tag::Byte(1)),
        "false" => return Some(Tag::Byte(0)),
        _ => {}
    }
    let (body, end) = w.split_at(w.len() - w.chars().last().filter(char::is_ascii_alphabetic).map_or(0, |_| 1));
    // "infinity" and "nan" are words here.
    if !body.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c)) {
        return None;
    }
    match end.to_ascii_lowercase().as_str() {
        "b" => body.parse().ok().map(Tag::Byte),
        "s" => body.parse().ok().map(Tag::Short),
        "l" => body.parse().ok().map(Tag::Long),
        "f" => body.parse().ok().map(Tag::Float),
        "d" => body.parse().ok().map(Tag::Double),
        "" => body.parse().ok().map(Tag::Int).or_else(|| body.parse().ok().map(Tag::Double)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_and_back() {
        let t = r#"{a:1b,"b c":[1.5f,2.0f],d:[I;1,-2],e:{f:"x\"y\n",g:-3L},h:[{i:2s},{}],j:0.25d,k:[]}"#;
        let c = read(t).unwrap();
        assert_eq!(read(&write(&c)).unwrap(), c);
        assert_eq!(read(&lines(&c)).unwrap(), c);
        assert_eq!(c.get("a"), Some(&Tag::Byte(1)));
        assert_eq!(read("{min:['~-1',2,~]}").is_err(), true);
        assert_eq!(read("{x:true, y: minecraft , z:1.5}").unwrap().get("z"), Some(&Tag::Double(1.5)));
        assert_eq!(read("{l:[1,\"~\"]}").unwrap().list("l").unwrap()[0].compound().unwrap().number(""), Some(1.0));
        assert!(read("{a:1").is_err() && read("[1]").is_err() && read("{a:1}x").is_err());
    }
}
