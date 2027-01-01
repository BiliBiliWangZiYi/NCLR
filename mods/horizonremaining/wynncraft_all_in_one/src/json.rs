//! A small JSON reader for the answers of Wynncraft's API.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    /// In the order they came.
    Object(Vec<(String, Json)>),
}

const DEEPEST: usize = 64;

impl Json {
    pub fn parse(text: &str) -> Option<Self> {
        let mut reader = Reader { rest: text };
        let value = reader.value(0)?;
        reader.rest.trim_start().is_empty().then_some(value)
    }
    /// The value at a path of keys, `Null` where there is none.
    pub fn at(&self, path: &[&str]) -> &Json {
        path.iter().fold(self, |value, key| value.entries().iter().find(|(name, _)| name == key).map_or(&Json::Null, |(_, inner)| inner))
    }
    pub fn entries(&self) -> &[(String, Json)] {
        if let Json::Object(entries) = self { entries } else { &[] }
    }
    pub fn items(&self) -> &[Json] {
        if let Json::List(items) = self { items } else { &[] }
    }
    pub fn text(&self) -> Option<&str> {
        if let Json::Text(text) = self { Some(text) } else { None }
    }
    pub fn number(&self) -> Option<f64> {
        if let Json::Number(number) = self { Some(*number) } else { None }
    }
}

struct Reader<'a> {
    rest: &'a str,
}

impl Reader<'_> {
    fn take(&mut self, sign: &str) -> Option<()> {
        self.rest = self.rest.trim_start().strip_prefix(sign)?;
        Some(())
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        self.rest = self.rest.trim_start();
        if depth > DEEPEST {
            return None;
        }
        match self.rest.chars().next()? {
            '{' => {
                let mut entries = Vec::new();
                self.take("{")?;
                while self.take("}").is_none() {
                    if !entries.is_empty() {
                        self.take(",")?;
                    }
                    self.rest = self.rest.trim_start();
                    let name = self.string()?;
                    self.take(":")?;
                    entries.push((name, self.value(depth + 1)?));
                }
                Some(Json::Object(entries))
            }
            '[' => {
                let mut items = Vec::new();
                self.take("[")?;
                while self.take("]").is_none() {
                    if !items.is_empty() {
                        self.take(",")?;
                    }
                    items.push(self.value(depth + 1)?);
                }
                Some(Json::List(items))
            }
            '"' => self.string().map(Json::Text),
            't' => self.take("true").map(|()| Json::Bool(true)),
            'f' => self.take("false").map(|()| Json::Bool(false)),
            'n' => self.take("null").map(|()| Json::Null),
            _ => {
                let end = self.rest.find(|c: char| !matches!(c, '0'..='9' | '-' | '+' | '.' | 'e' | 'E')).unwrap_or(self.rest.len());
                let number = self.rest[..end].parse().ok()?;
                self.rest = &self.rest[end..];
                Some(Json::Number(number))
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        let mut out = String::new();
        let mut chars = self.rest.strip_prefix('"')?.chars();
        loop {
            match chars.next()? {
                '"' => break,
                '\\' => match chars.next()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' | 'b' | 'f' => {}
                    'u' => {
                        let unit = |chars: &mut std::str::Chars<'_>| -> Option<u32> { (0..4).try_fold(0, |sum, _| Some(sum * 16 + chars.next()?.to_digit(16)?)) };
                        let first = unit(&mut chars)?;
                        let code = if (0xD800..0xDC00).contains(&first) {
                            if (chars.next()?, chars.next()?) != ('\\', 'u') {
                                return None;
                            }
                            0x1_0000 + ((first - 0xD800) << 10) + unit(&mut chars)?.checked_sub(0xDC00)?
                        } else {
                            first
                        };
                        out.push(char::from_u32(code).unwrap_or('?'));
                    }
                    other => out.push(other),
                },
                other => out.push(other),
            }
        }
        self.rest = chars.as_str();
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_read_and_nonsense_is_not() {
        let json = Json::parse(r#" {"a": [1, -2.5e1, {"b": null}], "c": "x\"\u2605\ud83d\ude00", "d": {}} "#).unwrap();
        assert_eq!(json.at(&["a"]).items()[1].number(), Some(-25.0));
        assert_eq!(json.at(&["c"]).text(), Some("x\"★😀"));
        assert_eq!(json.at(&["d", "e", "f"]), &Json::Null);
        for bad in ["", "{", "[1,]", "[1 2]", "{\"a\" 1}", "\"\\ud800\"", "1 2", &"[".repeat(1000)] {
            assert_eq!(Json::parse(bad), None, "{bad}");
        }
    }
}
