//! `TagParser.parseCompoundFully`, for saved poses and the clipboard.

use mod_api::{Compound, Tag};

struct Reader<'a> {
    text: &'a [char],
    at: usize,
    depth: u32,
}

fn unquoted(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_-.+".contains(c)
}

impl Reader<'_> {
    fn skip(&mut self) {
        while self.text.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.skip();
        self.text.get(self.at).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.text.get(self.at).copied()?;
        self.at += 1;
        Some(c)
    }

    fn take(&mut self, c: char) -> bool {
        let there = self.peek() == Some(c);
        if there {
            self.at += 1;
        }
        there
    }

    fn word(&mut self) -> String {
        self.skip();
        let start = self.at;
        while self.text.get(self.at).is_some_and(|c| unquoted(*c)) {
            self.at += 1;
        }
        self.text[start..self.at].iter().collect()
    }

    fn quoted(&mut self) -> Option<String> {
        let quote = self.next()?;
        let mut out = String::new();
        loop {
            let c = self.next()?;
            if c == quote {
                return Some(out);
            }
            if c != '\\' {
                out.push(c);
                continue;
            }
            let escaped = self.next()?;
            out.push(match escaped {
                'b' => '\u{8}',
                'f' => '\u{c}',
                'n' => '\n',
                'r' => '\r',
                's' => ' ',
                't' => '\t',
                '\\' | '\'' | '"' => escaped,
                'x' | 'u' | 'U' => {
                    let count = match escaped {
                        'x' => 2,
                        'u' => 4,
                        _ => 8,
                    };
                    let hex: String = (0..count).map(|_| self.next()).collect::<Option<_>>()?;
                    char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?
                }
                _ => return None,
            });
        }
    }

    fn key(&mut self) -> Option<String> {
        if matches!(self.peek(), Some('"' | '\'')) {
            return self.quoted();
        }
        let word = self.word();
        (!word.is_empty()).then_some(word)
    }

    fn value(&mut self) -> Option<Tag> {
        match self.peek()? {
            '{' => self.compound().map(Tag::Compound),
            '[' => self.list(),
            '"' | '\'' => Some(Tag::String(self.quoted()?.as_str().into())),
            _ => {
                let word = self.word();
                if word.is_empty() {
                    return None;
                }
                Some(literal(&word))
            }
        }
    }

    fn compound(&mut self) -> Option<Compound> {
        self.depth += 1;
        if self.depth > 512 || !self.take('{') {
            return None;
        }
        let mut c = Compound::default();
        while !self.take('}') {
            let key = self.key()?;
            if !self.take(':') {
                return None;
            }
            let value = self.value()?;
            c.insert(key.as_str().into(), value);
            if !self.take(',') {
                if !self.take('}') {
                    return None;
                }
                break;
            }
        }
        self.depth -= 1;
        Some(c)
    }

    fn list(&mut self) -> Option<Tag> {
        self.depth += 1;
        if self.depth > 512 || !self.take('[') {
            return None;
        }
        let array = match (self.peek(), self.text.get(self.at + 1)) {
            (Some(kind @ ('B' | 'I' | 'L')), Some(';')) => {
                self.at += 2;
                Some(kind)
            }
            _ => None,
        };
        let mut items = Vec::new();
        while !self.take(']') {
            items.push(self.value()?);
            if !self.take(',') {
                if !self.take(']') {
                    return None;
                }
                break;
            }
        }
        self.depth -= 1;
        let whole = |t: &Tag| match t {
            Tag::Byte(v) => Some(i64::from(*v)),
            Tag::Short(v) => Some(i64::from(*v)),
            Tag::Int(v) => Some(i64::from(*v)),
            Tag::Long(v) => Some(*v),
            _ => None,
        };
        Some(match array {
            None => Tag::List(items),
            Some('B') => Tag::ByteArray(items.iter().map(|t| whole(t).map(|v| v as u8)).collect::<Option<_>>()?),
            Some('I') => Tag::IntArray(items.iter().map(|t| whole(t).and_then(|v| i32::try_from(v).ok())).collect::<Option<_>>()?),
            Some(_) => Tag::LongArray(items.iter().map(whole).collect::<Option<_>>()?),
        })
    }
}

/// An unquoted token: a boolean, a number with its optional suffix, else a string.
fn literal(word: &str) -> Tag {
    let text = || Tag::String(word.into());
    if word.eq_ignore_ascii_case("true") {
        return Tag::Byte(1);
    }
    if word.eq_ignore_ascii_case("false") {
        return Tag::Byte(0);
    }
    if !word.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c)) {
        return text();
    }
    let number = word.replace('_', "");
    let lower = number.to_ascii_lowercase();
    let unsigned = lower.trim_start_matches(['+', '-']);
    let negative = lower.starts_with('-');
    let radix = if unsigned.starts_with("0x") {
        16
    } else if unsigned.starts_with("0b") && unsigned[2..].starts_with(['0', '1']) {
        // `0b` on its own is the byte zero.
        2
    } else {
        10
    };
    let body = if radix == 10 { unsigned } else { &unsigned[2..] };
    // In hexadecimal, `b`, `d` and `f` are digits unless a sign letter precedes them.
    let mut digits = body;
    let mut suffix = None;
    // Decimal literals are signed unless they say otherwise, hexadecimal and binary ones are not.
    let mut is_unsigned = radix != 10;
    if let Some(last) = body.chars().last()
        && "bsilfd".contains(last)
    {
        let rest = &body[..body.len() - 1];
        let signed = rest.ends_with(['s', 'u']);
        if radix != 16 || signed || matches!(last, 's' | 'i' | 'l') {
            suffix = Some(last);
            digits = if signed { &rest[..rest.len() - 1] } else { rest };
            if signed {
                is_unsigned = rest.ends_with('u');
            }
        }
    }
    let decimal = radix == 10
        && (digits.contains(['.', 'e']) || matches!(suffix, Some('f' | 'd')))
        && digits.chars().all(|c| c.is_ascii_digit() || ".e+-".contains(c))
        && digits.contains(|c: char| c.is_ascii_digit());
    if decimal {
        let Ok(v) = digits.parse::<f64>() else { return text() };
        let v = if negative { -v } else { v };
        return match suffix {
            Some('f') => Tag::Float((v as f32).to_bits()),
            None | Some('d') => Tag::Double(v.to_bits()),
            _ => text(),
        };
    }
    let Ok(v) = i128::from_str_radix(digits, radix) else { return text() };
    if digits.is_empty() || digits.starts_with(['+', '-']) {
        return text();
    }
    let v = if negative { -v } else { v };
    // An unsigned literal covers the whole width and keeps its bits.
    let tag = match suffix {
        Some('b') if is_unsigned => u8::try_from(v).ok().map(|v| Tag::Byte(v as i8)),
        Some('b') => i8::try_from(v).ok().map(Tag::Byte),
        Some('s') if is_unsigned => u16::try_from(v).ok().map(|v| Tag::Short(v as i16)),
        Some('s') => i16::try_from(v).ok().map(Tag::Short),
        None | Some('i') if is_unsigned => u32::try_from(v).ok().map(|v| Tag::Int(v as i32)),
        None | Some('i') => i32::try_from(v).ok().map(Tag::Int),
        Some('l') if is_unsigned => u64::try_from(v).ok().map(|v| Tag::Long(v as i64)),
        Some('l') => i64::try_from(v).ok().map(Tag::Long),
        _ => None,
    };
    tag.unwrap_or_else(text)
}

pub fn parse(text: &str) -> Option<Compound> {
    let chars: Vec<char> = text.chars().collect();
    let mut reader = Reader { text: &chars, at: 0, depth: 0 };
    let compound = reader.compound()?;
    reader.peek().is_none().then_some(compound)
}
