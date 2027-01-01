//! Lua as tokens.

use super::*;

// Tokens ------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Name,
    Keyword,
    Number,
    Str,
    Op,
    Eof,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Token {
    pub(super) kind: Kind,
    pub(super) start: usize,
    pub(super) end: usize,
}

pub(super) fn is_name(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

pub(super) fn show(bytes: &[u8]) -> String {
    bytes.iter().take(40).map(|&b| if b < b' ' { ' ' } else { b as char }).collect()
}

/// The end of a long bracket that opens at `at`, after its closing one: None if there's no bracket there,
/// and Err if it never closes.
pub(super) fn long_bracket(src: &[u8], at: usize) -> Option<Result<usize, ()>> {
    let level = src.get(at + 1..)?.iter().take_while(|&&b| b == b'=').count();
    if src.get(at) != Some(&b'[') || src.get(at + 1 + level) != Some(&b'[') {
        return None;
    }
    let mut close = vec![b']'];
    close.extend(std::iter::repeat_n(b'=', level));
    close.push(b']');
    let from = at + 2 + level;
    Some(src[from..].windows(close.len()).position(|w| w == close).map(|n| from + n + close.len()).ok_or(()))
}

/// The tokens, and where the comments are.
pub(super) fn lex(src: &[u8], problems: &mut Vec<Problem>) -> (Vec<Token>, Vec<(usize, usize)>) {
    let (mut tokens, mut comments) = (Vec::new(), Vec::new());
    let mut error = |start, end, text: String| problems.push(Problem { level: 1, start, end, text });
    let mut i = 0;
    while i < src.len() {
        let (b, start) = (src[i], i);
        if b.is_ascii_whitespace() || b == 0x0b {
            i += 1;
            continue;
        }
        let kind = if src[i..].starts_with(b"--") {
            i = match long_bracket(src, i + 2) {
                Some(Ok(end)) => end,
                Some(Err(())) => {
                    error(start, start + 4, "This comment never ends".into());
                    src.len()
                }
                None => src[i..].iter().position(|&b| b == b'\n').map_or(src.len(), |n| i + n),
            };
            comments.push((start, i));
            continue;
        } else if b.is_ascii_alphabetic() || b == b'_' {
            while i < src.len() && is_name(src[i]) {
                i += 1;
            }
            let word = &src[start..i];
            if KEYWORDS.iter().any(|k| k.as_bytes() == word) { Kind::Keyword } else { Kind::Name }
        } else if b.is_ascii_digit() || b == b'.' && src.get(i + 1).is_some_and(u8::is_ascii_digit) {
            while i < src.len() && (is_name(src[i]) || src[i] == b'.' || matches!(src[i], b'+' | b'-') && matches!(src[i - 1], b'e' | b'E') && !src[start..].starts_with(b"0x")) {
                i += 1;
            }
            if !is_number(&src[start..i]) {
                error(start, i, format!("'{}' isn't a number", show(&src[start..i])));
            }
            Kind::Number
        } else if b == b'"' || b == b'\'' {
            i += 1;
            loop {
                match src.get(i) {
                    None | Some(b'\n') => {
                        error(start, i, "This string has no closing quote".into());
                        break;
                    }
                    Some(b'\\') if src.get(i + 1) == Some(&b'\r') && src.get(i + 2) == Some(&b'\n') => i += 3,
                    Some(b'\\') => i = (i + 2).min(src.len()),
                    Some(&c) => {
                        i += 1;
                        if c == b {
                            break;
                        }
                    }
                }
            }
            Kind::Str
        } else if let Some(end) = long_bracket(src, i) {
            i = end.unwrap_or_else(|()| {
                error(start, start + 2, "This string never ends".into());
                src.len()
            });
            Kind::Str
        } else {
            const OPS: [&[u8]; 7] = [b"...", b"..", b"==", b"~=", b"<=", b">=", b"::"];
            // What other languages write.
            const WRONG: [(&[u8], &str); 9] = [
                (b"!=", "Not equal is ~= in Lua"),
                (b"&&", "Lua writes 'and'"),
                (b"||", "Lua writes 'or'"),
                (b"+=", "Lua has no +=: write x = x + 1"),
                (b"-=", "Lua has no -=: write x = x - 1"),
                (b"*=", "Lua has no *=: write x = x * 2"),
                (b"/=", "Lua has no /=: write x = x / 2"),
                (b"++", "Lua has no ++: write x = x + 1"),
                (b"//", "Comments start with -- in Lua"),
            ];
            if let Some((op, text)) = WRONG.iter().find(|(op, _)| src[i..].starts_with(op)) {
                i += op.len();
                error(start, i, (*text).into());
            } else if let Some(op) = OPS.iter().find(|op| src[i..].starts_with(op)) {
                i += op.len();
            } else {
                i += 1;
                if !b"+-*/%^#<>=(){}[];:,.".contains(&b) {
                    let text = if b == b'!' { "Lua writes 'not'".into() } else { format!("Unexpected '{}'", show(&[b])) };
                    error(start, i, text);
                    continue;
                }
            }
            Kind::Op
        };
        tokens.push(Token { kind, start, end: i });
    }
    tokens.push(Token { kind: Kind::Eof, start: src.len(), end: src.len() });
    (tokens, comments)
}

pub(super) fn is_number(s: &[u8]) -> bool {
    let s = String::from_utf8_lossy(s);
    match s.strip_prefix("0x").or(s.strip_prefix("0X")) {
        Some(hex) => !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()),
        None => s.parse::<f64>().is_ok(),
    }
}
