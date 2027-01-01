//! 手写最小 JSON 解析器。
//!
//! 硬要求是零外部依赖（不能用 serde / serde_json），所以这里只实现布娃娃定义
//! 真正需要的那部分 JSON：对象、数组、字符串、数字、布尔、null，
//! 字符串支持 `\" \\ \/ \b \f \n \r \t` 与 `\uXXXX`（含代理对）转义。
//!
//! 与 Gson 的行为对齐说明：
//! * 未知字段被**忽略**（Java 版用 Gson，缺失/多余字段不报错；
//!   `player6.json` 里的 `_comment` 就是被忽略的），因此这里同样忽略未知字段；
//! * 缺少数值字段按 `0.0` 处理、缺失字符串按 `None` 处理、缺失数组按 `None` 处理，
//!   由上层校验函数给出与 Java 一致的错误信息。

use std::fmt;

/// 解析出来的 JSON 值。对象保持插入顺序（便于错误信息定位）。
#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    /// 取对象字段；同名重复时取最后一个（与 Gson 一致）。
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(entries) => entries
                .iter()
                .rev()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            JsonValue::String(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            JsonValue::Number(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            JsonValue::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&[(String, JsonValue)]> {
        match self {
            JsonValue::Object(entries) => Some(entries),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, JsonValue::Null)
    }
}

/// JSON 语法错误，带出错位置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsonError {
    pub message: String,
    /// 字符下标（不是字节下标）。
    pub position: usize,
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "JSON error at {}: {}", self.position, self.message)
    }
}

impl std::error::Error for JsonError {}

/// 解析一段 JSON 文本。
pub fn parse(text: &str) -> Result<JsonValue, JsonError> {
    let mut parser = Parser {
        chars: text.chars().collect(),
        pos: 0,
    };
    parser.skip_whitespace();
    let value = parser.parse_value()?;
    parser.skip_whitespace();
    if parser.pos < parser.chars.len() {
        return Err(parser.error("unexpected trailing content"));
    }
    Ok(value)
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn error(&self, message: &str) -> JsonError {
        JsonError {
            message: message.to_string(),
            position: self.pos,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.chars.get(self.pos).copied();
        if ch.is_some() {
            self.pos += 1;
        }
        ch
    }

    fn skip_whitespace(&mut self) {
        while let Some(ch) = self.peek() {
            if ch == ' ' || ch == '\t' || ch == '\n' || ch == '\r' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn expect(&mut self, expected: char) -> Result<(), JsonError> {
        match self.bump() {
            Some(ch) if ch == expected => Ok(()),
            Some(ch) => Err(self.error(&format!("expected '{expected}' but found '{ch}'"))),
            None => Err(self.error(&format!("expected '{expected}' but reached end of input"))),
        }
    }

    fn parse_value(&mut self) -> Result<JsonValue, JsonError> {
        self.skip_whitespace();
        match self.peek() {
            None => Err(self.error("unexpected end of input")),
            Some('{') => self.parse_object(),
            Some('[') => self.parse_array(),
            Some('"') => Ok(JsonValue::String(self.parse_string()?)),
            Some('t') => self.parse_literal("true", JsonValue::Bool(true)),
            Some('f') => self.parse_literal("false", JsonValue::Bool(false)),
            Some('n') => self.parse_literal("null", JsonValue::Null),
            Some(ch) if ch == '-' || ch == '+' || ch.is_ascii_digit() => self.parse_number(),
            Some(ch) => Err(self.error(&format!("unexpected character '{ch}'"))),
        }
    }

    fn parse_literal(&mut self, literal: &str, value: JsonValue) -> Result<JsonValue, JsonError> {
        for expected in literal.chars() {
            self.expect(expected)?;
        }
        Ok(value)
    }

    fn parse_object(&mut self) -> Result<JsonValue, JsonError> {
        self.expect('{')?;
        let mut entries = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some('}') {
            self.pos += 1;
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_whitespace();
            let key = self.parse_string()?;
            self.skip_whitespace();
            self.expect(':')?;
            let value = self.parse_value()?;
            entries.push((key, value));
            self.skip_whitespace();
            match self.bump() {
                Some(',') => continue,
                Some('}') => break,
                Some(ch) => return Err(self.error(&format!("expected ',' or '}}' but found '{ch}'"))),
                None => return Err(self.error("unterminated object")),
            }
        }
        Ok(JsonValue::Object(entries))
    }

    fn parse_array(&mut self) -> Result<JsonValue, JsonError> {
        self.expect('[')?;
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            let value = self.parse_value()?;
            items.push(value);
            self.skip_whitespace();
            match self.bump() {
                Some(',') => continue,
                Some(']') => break,
                Some(ch) => return Err(self.error(&format!("expected ',' or ']' but found '{ch}'"))),
                None => return Err(self.error("unterminated array")),
            }
        }
        Ok(JsonValue::Array(items))
    }

    fn parse_string(&mut self) -> Result<String, JsonError> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            let ch = match self.bump() {
                Some(ch) => ch,
                None => return Err(self.error("unterminated string")),
            };
            match ch {
                '"' => break,
                '\\' => {
                    let escape = match self.bump() {
                        Some(escape) => escape,
                        None => return Err(self.error("unterminated escape sequence")),
                    };
                    match escape {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{0008}'),
                        'f' => out.push('\u{000C}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let first = self.parse_hex4()?;
                            if (0xD800..0xDC00).contains(&first) {
                                // 高代理：期待紧跟一个低代理，拼成完整码点。
                                let save = self.pos;
                                if self.peek() == Some('\\') {
                                    self.pos += 1;
                                    if self.peek() == Some('u') {
                                        self.pos += 1;
                                        let second = self.parse_hex4()?;
                                        if (0xDC00..0xE000).contains(&second) {
                                            let code = 0x1_0000
                                                + ((first - 0xD800) << 10)
                                                + (second - 0xDC00);
                                            out.push(
                                                char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER),
                                            );
                                            continue;
                                        }
                                    }
                                }
                                self.pos = save;
                                out.push(char::REPLACEMENT_CHARACTER);
                            } else if (0xDC00..0xE000).contains(&first) {
                                out.push(char::REPLACEMENT_CHARACTER);
                            } else {
                                out.push(char::from_u32(first).unwrap_or(char::REPLACEMENT_CHARACTER));
                            }
                        }
                        other => {
                            return Err(
                                self.error(&format!("invalid escape sequence '\\{other}'"))
                            )
                        }
                    }
                }
                other => out.push(other),
            }
        }
        Ok(out)
    }

    fn parse_hex4(&mut self) -> Result<u32, JsonError> {
        let mut value = 0u32;
        for _ in 0..4 {
            let ch = match self.bump() {
                Some(ch) => ch,
                None => return Err(self.error("unterminated unicode escape")),
            };
            let digit = match ch.to_digit(16) {
                Some(digit) => digit,
                None => {
                    return Err(self.error(&format!("invalid unicode escape character '{ch}'")))
                }
            };
            value = value * 16 + digit;
        }
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<JsonValue, JsonError> {
        let start = self.pos;
        if let Some('+') | Some('-') = self.peek() {
            self.pos += 1;
        }
        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() || ch == '.' || ch == 'e' || ch == 'E' || ch == '+' || ch == '-' {
                self.pos += 1;
            } else {
                break;
            }
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        match text.parse::<f64>() {
            Ok(value) => Ok(JsonValue::Number(value)),
            Err(_) => Err(self.error(&format!("invalid number literal '{text}'"))),
        }
    }
}
