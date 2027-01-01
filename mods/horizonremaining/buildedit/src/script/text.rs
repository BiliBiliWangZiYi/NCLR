//! A script's text: its pieces (for colours and directives) and the directives between `$`.
use super::Trouble;
use crate::world::states::States;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Comment,
    Text,
    Number,
    Keyword,
    Name,
    Sign,
    /// `$...$`
    Directive,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Piece {
    pub kind: Kind,
    pub from: usize,
    pub to: usize,
}
const KEYWORDS: &[&str] = &["and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in", "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while"];
/// Everything but the white space.
pub fn pieces(s: &str) -> Vec<Piece> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    // The end of a long bracket that opens at `i`.
    let long = |i: usize| -> Option<usize> {
        let level = b[i + 1..].iter().take_while(|c| **c == b'=').count();
        (b.get(i) == Some(&b'[') && b.get(i + 1 + level) == Some(&b'[')).then(|| {
            let close = format!("]{}]", "=".repeat(level));
            s.get(i..).and_then(|r| r.find(&close)).map_or(b.len(), |n| i + n + close.len())
        })
    };
    while i < b.len() {
        let from = i;
        let line_end = |i: usize| b[i..].iter().position(|c| *c == b'\n').map_or(b.len(), |n| i + n);
        let kind = match b[i] {
            c if c.is_ascii_whitespace() => {
                i += 1;
                continue;
            }
            b'-' if b.get(i + 1) == Some(&b'-') => {
                i = if b.get(i + 2) == Some(&b'[') { long(i + 2) } else { None }.unwrap_or_else(|| line_end(i));
                Kind::Comment
            }
            b'[' if long(i).is_some() => {
                i = long(i).unwrap_or(b.len());
                Kind::Text
            }
            q @ (b'"' | b'\'') => {
                i += 1;
                while i < b.len() && b[i] != q && b[i] != b'\n' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i = (i + 1).min(b.len());
                Kind::Text
            }
            b'$' => {
                let end = line_end(i);
                i = b[i + 1..end].iter().position(|c| *c == b'$').map_or(end, |n| i + n + 2);
                Kind::Directive
            }
            c if c.is_ascii_digit() || c == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit) => {
                let hex = c == b'0' && b.get(i + 1).is_some_and(|x| *x | 32 == b'x');
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'.' && b.get(i + 1) != Some(&b'.') || !hex && i > from && b"+-".contains(&b[i]) && b[i - 1] | 32 == b'e') {
                    i += 1;
                }
                Kind::Number
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                if KEYWORDS.contains(&&s[from..i]) { Kind::Keyword } else { Kind::Name }
            }
            _ => {
                // Two and three signs that belong together.
                let two = ["...", "==", "~=", "<=", ">=", "..", "//", "::"].iter().find(|t| b[i..].starts_with(t.as_bytes())).map_or(1, |t| t.len());
                i += two;
                while i < b.len() && !s.is_char_boundary(i) {
                    i += 1;
                }
                Kind::Sign
            }
        };
        out.push(Piece { kind, from, to: i.min(b.len()) });
    }
    out
}
pub fn line_of(s: &str, at: usize) -> usize {
    s.as_bytes()[..at.min(s.len())].iter().filter(|c| **c == b'\n').count() + 1
}

/// A value an option gives to a script.
#[derive(Clone, PartialEq, Debug)]
pub enum Asked {
    State { default: Option<u32> },
    Int { default: i64, min: i64, max: i64 },
    Float { default: f64, min: f64, max: f64 },
    Boolean { default: bool },
    /// A heading; what comes after belongs to it.
    Category,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Ask {
    pub title: String,
    pub what: Asked,
}
#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    State(u32),
    /// A block from a preset, not looked up yet: [`found`].
    Named(String),
    Int(i64),
    Float(f64),
    Boolean(bool),
}
pub type Values = BTreeMap<String, Value>;
impl Ask {
    pub fn first(&self, active: u32) -> Option<Value> {
        Some(match self.what {
            Asked::State { default } => Value::State(default.unwrap_or(active)),
            Asked::Int { default, .. } => Value::Int(default),
            Asked::Float { default, .. } => Value::Float(default),
            Asked::Boolean { default } => Value::Boolean(default),
            Asked::Category => return None,
        })
    }
    /// The chosen value if it is of the right kind, else the first one.
    pub fn value(&self, chosen: &Values, active: u32) -> Option<Value> {
        let first = self.first(active)?;
        Some(chosen.get(&self.title).filter(|v| std::mem::discriminant(*v) == std::mem::discriminant(&first)).cloned().unwrap_or(first))
    }
}
/// Looks up blocks that came from a preset.
pub fn found(v: &mut Values, states: &States) {
    for v in v.values_mut() {
        if let Value::Named(n) = v {
            *v = Value::State(block(states, n).unwrap_or(0));
        }
    }
}
/// The kind of a value and the value, for presets; a block as its text.
impl crate::tools::keep::Field for Values {
    fn get(&self) -> serde_json::Value {
        serde_json::Value::Object(self.iter().map(|(k, v)| (k.clone(), match v {
            Value::State(s) => serde_json::json!({ "state": s }),
            Value::Named(n) => serde_json::json!({ "block": n }),
            Value::Int(i) => serde_json::json!(i),
            Value::Float(f) => serde_json::json!({ "float": f }),
            Value::Boolean(b) => serde_json::json!(b),
        })).collect())
    }
    fn set(&mut self, v: &serde_json::Value) {
        let Some(all) = v.as_object() else { return };
        *self = all
            .iter()
            .filter_map(|(k, v)| {
                let v = if let Some(b) = v.as_bool() {
                    Value::Boolean(b)
                } else if let Some(i) = v.as_i64() {
                    Value::Int(i)
                } else if let Some(f) = v["float"].as_f64() {
                    Value::Float(f)
                } else {
                    Value::Named(v["block"].as_str()?.into())
                };
                Some((k.clone(), v))
            })
            .collect();
    }
}
/// Names of blocks that were called something else in the versions scripts were written for.
pub fn block(states: &States, name: &str) -> Option<u32> {
    let name = name.trim();
    states.parse(name).or_else(|| {
        let (id, rest) = name.split_once('[').map_or((name, String::new()), |(a, b)| (a, format!("[{b}")));
        let new = match id.trim_start_matches("minecraft:") {
            "grass" => "short_grass",
            "grass_path" => "dirt_path",
            "chain" => "iron_chain",
            "sign" => "oak_sign",
            _ => return None,
        };
        states.parse(&format!("{new}{rest}"))
    })
}
/// The directives of a script in their order, and whether it runs only once.
pub fn asks(source: &str, states: &States) -> Result<(Vec<Ask>, bool), Trouble> {
    let (mut out, mut once) = (Vec::<Ask>::new(), false);
    for p in pieces(source).iter().filter(|p| p.kind == Kind::Directive) {
        match read(&source[p.from..p.to], states).map_err(|e| Trouble::new(Some(line_of(source, p.from)), e))? {
            None => once = true,
            Some(a) if out.iter().any(|o| o.title == a.title && a.what != Asked::Category) => {}
            Some(a) => out.push(a),
        }
    }
    Ok((out, once))
}
/// None is `$once$`.
fn read(text: &str, states: &States) -> Result<Option<Ask>, String> {
    let inner = text.strip_prefix('$').and_then(|t| t.strip_suffix('$')).filter(|_| text.len() > 1).ok_or("'$' without an end")?.trim();
    if inner.eq_ignore_ascii_case("once") {
        return Ok(None);
    }
    let (name, args) = inner.split_once('(').and_then(|(n, a)| Some((n.trim(), a.trim_end().strip_suffix(')')?))).ok_or_else(|| format!("directive {text} is not understood"))?;
    // Commas within the brackets of a state are part of it.
    let mut depth = 0;
    let args: Vec<&str> = args
        .split(|c| {
            depth += match c { '[' | '(' => 1, ']' | ')' => -1, _ => 0 };
            c == ',' && depth == 0
        })
        .map(str::trim)
        .collect();
    let title = args[0].trim_matches(['"', '\'']).to_owned();
    let number = |i: usize, or: f64| args.get(i).filter(|a| !a.is_empty()).map_or(Ok(or), |a| a.parse::<f64>().map_err(|_| format!("{a} is not a number")));
    let what = match name.to_ascii_lowercase().as_str() {
        "blockstate" | "block" => Asked::State { default: args.get(1).filter(|a| !a.is_empty()).map(|a| block(states, &args[1..].join(",")).ok_or_else(|| format!("no block {a}"))).transpose()? },
        "int" | "integer" => {
            let d = number(1, 0.0)?;
            Asked::Int { default: d as i64, min: number(2, 0.0f64.min(d))? as i64, max: number(3, 100.0f64.max(d))? as i64 }
        }
        "float" | "number" => {
            let d = number(1, 0.0)?;
            Asked::Float { default: d, min: number(2, 0.0f64.min(d))?, max: number(3, 1.0f64.max(d))? }
        }
        "boolean" | "bool" => Asked::Boolean { default: args.get(1).is_some_and(|a| a.eq_ignore_ascii_case("true")) },
        "category" => Asked::Category,
        _ => return Err(format!("no directive {name}")),
    };
    Ok(Some(Ask { title, what }))
}
/// The script with values in the place of its directives; lines stay lines.
pub fn filled(source: &str, chosen: &Values, active: u32, states: &States) -> Result<String, Trouble> {
    let mut out = String::with_capacity(source.len());
    let mut last = 0;
    for p in pieces(source).iter().filter(|p| p.kind == Kind::Directive) {
        out.push_str(&source[last..p.from]);
        last = p.to;
        let ask = read(&source[p.from..p.to], states).map_err(|e| Trouble::new(Some(line_of(source, p.from)), e))?;
        match ask.and_then(|a| a.value(chosen, active)) {
            Some(Value::State(s)) => out.push_str(&s.to_string()),
            Some(Value::Int(i)) => out.push_str(&format!("({i})")),
            Some(Value::Float(f)) => out.push_str(&format!("({f:?})")),
            Some(Value::Boolean(b)) => out.push_str(&b.to_string()),
            Some(Value::Named(_)) | None => {}
        }
    }
    out.push_str(&source[last..]);
    Ok(out)
}
/// The script with `__at(line) ` before its statements: tells where it is when something fails.
/// Two names in a row are never one expression, so a name after something that can end one is a
/// new statement.
pub fn marked(source: &str) -> String {
    const STARTS: &[&str] = &["local", "if", "for", "while", "repeat", "function", "return", "break", "goto"];
    let mut out = String::with_capacity(source.len() * 2);
    let (mut last, mut before, mut depth) = (0, None::<Piece>, vec![0i32]);
    let (mut line, mut counted) = (1, 0);
    // Within `::name::`.
    let mut label = false;
    for p in pieces(source).into_iter().filter(|p| p.kind != Kind::Comment) {
        let text = &source[p.from..p.to];
        let prev = before.map_or("", |b| &source[b.from..b.to]);
        let opens = ["", "then", "do", "else", "repeat", ";"].contains(&prev);
        let ends = before.is_some_and(|b| match b.kind {
            Kind::Name | Kind::Text | Kind::Number => true,
            Kind::Keyword => ["end", "nil", "true", "false", "break"].contains(&prev),
            _ => [")", "]", "}", "...", "::"].contains(&prev),
        });
        let starts = p.kind == Kind::Name || p.kind == Kind::Keyword && STARTS.contains(&text);
        // `goto name`, `local function`, `function name` and `local name` have no end before them.
        if starts && !label && (opens || ends) && depth.last() == Some(&0) {
            out.push_str(&source[last..p.from]);
            last = p.from;
            line += source[counted..p.from].matches('\n').count();
            counted = p.from;
            out.push_str(&format!("__at({line}) "));
        }
        match text {
            "::" if p.kind == Kind::Sign => label = !label,
            "(" | "{" | "[" if p.kind == Kind::Sign => *depth.last_mut().unwrap_or(&mut 0) += 1,
            ")" | "}" | "]" if p.kind == Kind::Sign => *depth.last_mut().unwrap_or(&mut 0) -= 1,
            // The body of a function in brackets has statements again.
            "function" | "if" | "do" | "repeat" if p.kind == Kind::Keyword => depth.push(0),
            "end" | "until" if p.kind == Kind::Keyword && depth.len() > 1 => drop(depth.pop()),
            _ => {}
        }
        before = Some(p);
    }
    out.push_str(&source[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::states::sample;
    #[test]
    fn directives_become_values() {
        let s = sample();
        let src = "$once$\n-- $int(no)$\nlocal a = $int(Size, 4, 1, 8)$ + $float(Chance,0.5,0,1)$\nif $boolean(On,true)$ then return $blockState(Top, oak_stairs[facing=south,half=top])$ end\n$category(More)$";
        let (all, once) = asks(src, &s).unwrap();
        assert!(once);
        assert_eq!(all.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Size", "Chance", "On", "Top", "More"]);
        assert_eq!(all[0].what, Asked::Int { default: 4, min: 1, max: 8 });
        let chosen = Values::from([("Size".to_owned(), Value::Int(7)), ("On".to_owned(), Value::Int(3))]);
        let out = filled(src, &chosen, 1, &s).unwrap();
        assert!(out.contains("local a = (7) + (0.5)\nif true then return 4 end"), "{out}");
        assert_eq!(asks("x\n$foo(1)$", &s).unwrap_err().line, Some(2));
        assert!(asks("$int(A,1", &s).is_err());
    }
    #[test]
    fn statements_get_marks() {
        let m = marked("local a = b\nfoo(1,\n x)\nif a then b = 2 else c() end\nlocal f = g(function(v) return v end)\nx.y = 3; z = {\n a\n}\nreturn a");
        assert_eq!(m, "__at(1) local a = b\n__at(2) foo(1,\n x)\n__at(4) if a then __at(4) b = 2 else __at(4) c() end\n__at(5) local f = g(function(v) __at(5) return v end)\n__at(6) x.y = 3; __at(6) z = {\n a\n}\n__at(9) return a");
        assert_eq!(pieces("a..b--[[x\ny]] 0x1F 1e-5 [==[q]]]==] 'a\\'b'").iter().map(|p| p.kind).collect::<Vec<_>>(), [Kind::Name, Kind::Sign, Kind::Name, Kind::Comment, Kind::Number, Kind::Number, Kind::Text, Kind::Text]);
    }
}
