//! The wasmCraft machine interface (ABI v0), shared by the host and guest programs.
//!
//! A guest sees two host functions in the `wc` import module:
//!
//! - `call(dev_ptr, dev_len, method_ptr, method_len, args_ptr, args_len) -> i32`: call `method` on the
//!   device named `dev` with encoded `args`. Returns the byte length of the encoded reply, which the guest
//!   then copies out with `take`. The reply is [`encode_reply`]'s format: `O` followed by the results, or
//!   `E` followed by an error message.
//! - `pull() -> i32`: block until the next event, then return the byte length of the encoded event (a list
//!   of values: the event's name, then its parameters). The guest copies it out with `take`.
//! - `take(ptr)`: copy the last reply or event into guest memory at `ptr`.
//!
//! The guest exports `memory` and `wc_main()`.
//!
//! Values are Lua's types, in a small text format that Lua code can encode and decode too:
//! `_` nil, `T`/`F` booleans, `n<number>;`, `s<len>:<bytes>`, and `{` key value ... `}` tables.

use std::fmt::Write as _;

/// The ABI's version. A guest compiled for another major version is refused.
pub const ABI_VERSION: u32 = 0;
/// The import module guests link against.
pub const IMPORT_MODULE: &str = "wc";
/// The function a guest exports as its entry point.
pub const ENTRY: &str = "wc_main";
/// The function a hibernation-capable guest exports to carry on from a snapshot (`machine::hibernate`).
pub const RESUME_ENTRY: &str = "wc_resume";

/// A value crossing the machine boundary. Mirrors Lua's types; a table keeps its insertion order.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Nil,
    Bool(bool),
    Number(f64),
    String(Vec<u8>),
    Table(Vec<(Value, Value)>),
}

impl Value {
    pub fn str(s: impl AsRef<[u8]>) -> Self {
        Value::String(s.as_ref().to_vec())
    }
    /// A table with keys 1..n, like a Lua list.
    pub fn list(items: impl IntoIterator<Item = Value>) -> Self {
        Value::Table(
            items
                .into_iter()
                .enumerate()
                .map(|(i, v)| (Value::Number((i + 1) as f64), v))
                .collect(),
        )
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(b) => std::str::from_utf8(b).ok(),
            _ => None,
        }
    }
    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Value::String(b) => Some(b),
            _ => None,
        }
    }
    pub fn as_number(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }
    pub fn truthy(&self) -> bool {
        !matches!(self, Value::Nil | Value::Bool(false))
    }
    /// A table field by string key.
    pub fn field(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Table(pairs) => pairs
                .iter()
                .find(|(k, _)| k.as_str() == Some(key))
                .map(|(_, v)| v),
            _ => None,
        }
    }
    /// A table's values at keys 1..n, in order.
    pub fn list_items(&self) -> Vec<&Value> {
        let mut out = Vec::new();
        if let Value::Table(pairs) = self {
            let mut i = 1.0;
            while let Some((_, v)) = pairs.iter().find(|(k, _)| k.as_number() == Some(i)) {
                out.push(v);
                i += 1.0;
            }
        }
        out
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Value::Bool(b)
    }
}
impl From<f64> for Value {
    fn from(n: f64) -> Self {
        Value::Number(n)
    }
}
impl From<i64> for Value {
    fn from(n: i64) -> Self {
        Value::Number(n as f64)
    }
}
impl From<i32> for Value {
    fn from(n: i32) -> Self {
        Value::Number(n as f64)
    }
}
impl From<u32> for Value {
    fn from(n: u32) -> Self {
        Value::Number(n as f64)
    }
}
impl From<usize> for Value {
    fn from(n: usize) -> Self {
        Value::Number(n as f64)
    }
}
impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::str(s)
    }
}
impl From<String> for Value {
    fn from(s: String) -> Self {
        Value::String(s.into_bytes())
    }
}
impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(v: Option<T>) -> Self {
        v.map_or(Value::Nil, Into::into)
    }
}

/// A malformed encoding.
#[derive(Debug, PartialEq, Eq)]
pub struct DecodeError(pub usize);

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "malformed value at byte {}", self.0)
    }
}
impl std::error::Error for DecodeError {}

/// How deep tables may nest when decoding.
const MAX_DEPTH: usize = 128;

fn encode_number(n: f64, out: &mut Vec<u8>) {
    out.push(b'n');
    if n.is_nan() {
        out.extend_from_slice(b"nan");
    } else if n.is_infinite() {
        out.extend_from_slice(if n > 0.0 { b"inf" } else { b"-inf" });
    } else if n == n.trunc() && n.abs() < 1e15 {
        let mut s = String::new();
        let _ = write!(s, "{}", n as i64);
        out.extend_from_slice(s.as_bytes());
    } else {
        // Rust's shortest round-trip form; Lua's tonumber reads it.
        let mut s = String::new();
        let _ = write!(s, "{n:e}");
        out.extend_from_slice(s.as_bytes());
    }
    out.push(b';');
}

pub fn encode_into(v: &Value, out: &mut Vec<u8>) {
    match v {
        Value::Nil => out.push(b'_'),
        Value::Bool(true) => out.push(b'T'),
        Value::Bool(false) => out.push(b'F'),
        Value::Number(n) => encode_number(*n, out),
        Value::String(b) => {
            out.push(b's');
            out.extend_from_slice(b.len().to_string().as_bytes());
            out.push(b':');
            out.extend_from_slice(b);
        }
        Value::Table(pairs) => {
            out.push(b'{');
            for (k, v) in pairs {
                encode_into(k, out);
                encode_into(v, out);
            }
            out.push(b'}');
        }
    }
}

/// Encode a sequence of values (call arguments, results or an event).
pub fn encode_values(values: &[Value]) -> Vec<u8> {
    let mut out = Vec::new();
    for v in values {
        encode_into(v, &mut out);
    }
    out
}

/// A call's reply: `O` and the results, or `E` and the message.
pub fn encode_reply(reply: &Result<Vec<Value>, String>) -> Vec<u8> {
    match reply {
        Ok(values) => {
            let mut out = vec![b'O'];
            out.extend(encode_values(values));
            out
        }
        Err(msg) => {
            let mut out = vec![b'E'];
            out.extend_from_slice(msg.as_bytes());
            out
        }
    }
}

/// A call that will finish later: `P` and its task ID. Its result arrives as a
/// `task_complete` event: the ID, whether it succeeded, then the results or the error.
pub fn encode_pending(id: u32) -> Vec<u8> {
    format!("P{id}").into_bytes()
}

/// The task ID of a pending reply.
pub fn pending_id(bytes: &[u8]) -> Option<u32> {
    std::str::from_utf8(bytes.strip_prefix(b"P")?).ok()?.parse().ok()
}

pub fn decode_reply(bytes: &[u8]) -> Result<Result<Vec<Value>, String>, DecodeError> {
    match bytes.first() {
        Some(b'O') => Ok(Ok(decode_values(&bytes[1..])?)),
        Some(b'E') => Ok(Err(String::from_utf8_lossy(&bytes[1..]).into_owned())),
        _ => Err(DecodeError(0)),
    }
}

struct ValueReader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl ValueReader<'_> {
    fn value(&mut self, depth: usize) -> Result<Value, DecodeError> {
        let start = self.pos;
        let tag = *self.b.get(self.pos).ok_or(DecodeError(start))?;
        self.pos += 1;
        match tag {
            b'_' => Ok(Value::Nil),
            b'T' => Ok(Value::Bool(true)),
            b'F' => Ok(Value::Bool(false)),
            b'n' => {
                let end = self.b[self.pos..]
                    .iter()
                    .position(|&c| c == b';')
                    .ok_or(DecodeError(start))?;
                let text = std::str::from_utf8(&self.b[self.pos..self.pos + end])
                    .map_err(|_| DecodeError(start))?;
                self.pos += end + 1;
                let n = match text {
                    "nan" | "-nan" => f64::NAN,
                    "inf" => f64::INFINITY,
                    "-inf" => f64::NEG_INFINITY,
                    t => t.parse::<f64>().map_err(|_| DecodeError(start))?,
                };
                Ok(Value::Number(n))
            }
            b's' => {
                let colon = self.b[self.pos..]
                    .iter()
                    .position(|&c| c == b':')
                    .ok_or(DecodeError(start))?;
                let len: usize = std::str::from_utf8(&self.b[self.pos..self.pos + colon])
                    .ok()
                    .and_then(|t| t.parse().ok())
                    .ok_or(DecodeError(start))?;
                self.pos += colon + 1;
                let end = self.pos.checked_add(len).ok_or(DecodeError(start))?;
                let bytes = self.b.get(self.pos..end).ok_or(DecodeError(start))?;
                self.pos = end;
                Ok(Value::String(bytes.to_vec()))
            }
            b'{' => {
                if depth >= MAX_DEPTH {
                    return Err(DecodeError(start));
                }
                let mut pairs = Vec::new();
                loop {
                    match self.b.get(self.pos) {
                        Some(b'}') => {
                            self.pos += 1;
                            return Ok(Value::Table(pairs));
                        }
                        Some(_) => {
                            let k = self.value(depth + 1)?;
                            let v = self.value(depth + 1)?;
                            pairs.push((k, v));
                        }
                        None => return Err(DecodeError(start)),
                    }
                }
            }
            _ => Err(DecodeError(start)),
        }
    }
}

pub fn decode_values(bytes: &[u8]) -> Result<Vec<Value>, DecodeError> {
    let mut r = ValueReader { b: bytes, pos: 0 };
    let mut out = Vec::new();
    while r.pos < bytes.len() {
        out.push(r.value(0)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let vals = vec![
            Value::Nil,
            Value::Bool(true),
            Value::Bool(false),
            Value::Number(3.0),
            Value::Number(-0.1),
            Value::Number(1e300),
            Value::Number(f64::INFINITY),
            Value::str("hé:llo;{}"),
            Value::Table(vec![
                (Value::str("a"), Value::Number(1.0)),
                (Value::Number(1.0), Value::list([Value::str("x"), Value::Nil])),
            ]),
        ];
        let enc = encode_values(&vals);
        assert_eq!(decode_values(&enc).unwrap(), vals);
    }

    #[test]
    fn nan_round_trips_as_nan() {
        let enc = encode_values(&[Value::Number(f64::NAN)]);
        assert!(matches!(decode_values(&enc).unwrap()[0], Value::Number(n) if n.is_nan()));
    }

    #[test]
    fn integers_are_plain() {
        assert_eq!(encode_values(&[Value::Number(42.0)]), b"n42;");
        assert_eq!(encode_values(&[Value::Number(-7.0)]), b"n-7;");
    }

    #[test]
    fn replies() {
        let ok = encode_reply(&Ok(vec![Value::Bool(true)]));
        assert_eq!(decode_reply(&ok).unwrap(), Ok(vec![Value::Bool(true)]));
        let err = encode_reply(&Err("no such file".into()));
        assert_eq!(decode_reply(&err).unwrap(), Err("no such file".into()));
        assert_eq!(pending_id(&encode_pending(42)), Some(42));
        assert_eq!(pending_id(b"O"), None);
    }

    #[test]
    fn rejects_garbage_and_deep_nesting() {
        assert!(decode_values(b"s99:abc").is_err());
        assert!(decode_values(b"x").is_err());
        assert!(decode_values(b"n12").is_err());
        let deep = "{".repeat(200);
        assert!(decode_values(deep.as_bytes()).is_err());
    }

    #[test]
    fn list_and_field_helpers() {
        let t = Value::Table(vec![
            (Value::str("name"), Value::str("bob")),
            (Value::Number(2.0), Value::str("b")),
            (Value::Number(1.0), Value::str("a")),
        ]);
        assert_eq!(t.field("name").and_then(Value::as_str), Some("bob"));
        let items: Vec<_> = t.list_items().iter().filter_map(|v| v.as_str()).collect();
        assert_eq!(items, ["a", "b"]);
    }
}
