// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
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
//! `_` nil, `T`/`F` booleans, `n<number>;`, `s<len>:<bytes>`, and `{` key value ... `}` tables. `&` value is one that
//! `r<n>;` names again later, `n` counting them from 0: only a peripheral's [`Value::Shared`] is written so.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Arc;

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
    /// A value many others hold. It crosses once, and Lua gets the same table wherever it was.
    Shared(Arc<Value>),
}

impl Value {
    /// The value itself, when it's shared.
    fn plain(&self) -> &Self {
        match self {
            Value::Shared(v) => v.plain(),
            v => v,
        }
    }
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
        match self.plain() {
            Value::String(b) => std::str::from_utf8(b).ok(),
            _ => None,
        }
    }
    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self.plain() {
            Value::String(b) => Some(b),
            _ => None,
        }
    }
    pub fn as_number(&self) -> Option<f64> {
        match self.plain() {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }
    pub fn truthy(&self) -> bool {
        !matches!(self.plain(), Value::Nil | Value::Bool(false))
    }
    /// A table field by string key.
    pub fn field(&self, key: &str) -> Option<&Value> {
        match self.plain() {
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
        if let Value::Table(pairs) = self.plain() {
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

/// Writes values, and remembers the shared ones it has written.
#[derive(Default)]
struct Writer {
    out: Vec<u8>,
    shared: HashMap<*const Value, usize>,
}

impl Writer {
    fn value(&mut self, v: &Value) {
        match v {
            Value::Nil => self.out.push(b'_'),
            Value::Bool(true) => self.out.push(b'T'),
            Value::Bool(false) => self.out.push(b'F'),
            Value::Number(n) => encode_number(*n, &mut self.out),
            Value::String(b) => {
                self.out.push(b's');
                self.out.extend_from_slice(b.len().to_string().as_bytes());
                self.out.push(b':');
                self.out.extend_from_slice(b);
            }
            Value::Table(pairs) => {
                self.out.push(b'{');
                for (k, v) in pairs {
                    self.value(k);
                    self.value(v);
                }
                self.out.push(b'}');
            }
            Value::Shared(v) => {
                if let Some(n) = self.shared.get(&Arc::as_ptr(v)) {
                    self.out.extend_from_slice(format!("r{n};").as_bytes());
                } else {
                    self.out.push(b'&');
                    self.value(v);
                    // Counted once whole, as the reader does: one inside it comes first.
                    self.shared.insert(Arc::as_ptr(v), self.shared.len());
                }
            }
        }
    }
}

/// Encode a sequence of values (call arguments, results or an event).
pub fn encode_values(values: &[Value]) -> Vec<u8> {
    let mut writer = Writer::default();
    for v in values {
        writer.value(v);
    }
    writer.out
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

/// What the reader makes values with: [`Value`]s here, Lua's own in the Lua OS.
pub trait Builder {
    type Item: Clone;
    type Table;
    fn nil(&mut self) -> Self::Item;
    fn boolean(&mut self, b: bool) -> Self::Item;
    fn number(&mut self, n: f64) -> Self::Item;
    fn string(&mut self, bytes: &[u8]) -> Self::Item;
    fn table(&mut self) -> Self::Table;
    fn put(&mut self, table: &mut Self::Table, key: Self::Item, value: Self::Item);
    fn finish(&mut self, table: Self::Table) -> Self::Item;
    /// A value that will be used again.
    fn share(&mut self, value: Self::Item) -> Self::Item {
        value
    }
}

struct Values;

impl Builder for Values {
    type Item = Value;
    type Table = Vec<(Value, Value)>;
    fn nil(&mut self) -> Value {
        Value::Nil
    }
    fn boolean(&mut self, b: bool) -> Value {
        Value::Bool(b)
    }
    fn number(&mut self, n: f64) -> Value {
        Value::Number(n)
    }
    fn string(&mut self, bytes: &[u8]) -> Value {
        Value::String(bytes.to_vec())
    }
    fn table(&mut self) -> Self::Table {
        Vec::new()
    }
    fn put(&mut self, table: &mut Self::Table, key: Value, value: Value) {
        table.push((key, value));
    }
    fn finish(&mut self, table: Self::Table) -> Value {
        Value::Table(table)
    }
    fn share(&mut self, value: Value) -> Value {
        Value::Shared(Arc::new(value))
    }
}

struct Reader<'a, B: Builder> {
    b: &'a [u8],
    pos: usize,
    build: &'a mut B,
    shared: Vec<B::Item>,
}

impl<B: Builder> Reader<'_, B> {
    /// The text up to `end`, which is passed.
    fn until(&mut self, end: u8) -> Option<&str> {
        let from = self.pos;
        let len = self.b[from..].iter().position(|&c| c == end)?;
        self.pos += len + 1;
        std::str::from_utf8(&self.b[from..from + len]).ok()
    }

    fn value(&mut self, depth: usize) -> Result<B::Item, DecodeError> {
        let start = self.pos;
        let bad = DecodeError(start);
        let Some(tag) = self.b.get(self.pos) else { return Err(bad) };
        self.pos += 1;
        match tag {
            b'_' => Ok(self.build.nil()),
            b'T' => Ok(self.build.boolean(true)),
            b'F' => Ok(self.build.boolean(false)),
            b'n' => {
                let n = match self.until(b';') {
                    Some("nan" | "-nan") => f64::NAN,
                    Some("inf") => f64::INFINITY,
                    Some("-inf") => f64::NEG_INFINITY,
                    text => text.and_then(|t| t.parse().ok()).ok_or(bad)?,
                };
                Ok(self.build.number(n))
            }
            b's' => {
                let len: usize = self.until(b':').and_then(|t| t.parse().ok()).ok_or(DecodeError(start))?;
                let end = self.pos.checked_add(len).ok_or(DecodeError(start))?;
                let bytes = self.b.get(self.pos..end).ok_or(bad)?;
                self.pos = end;
                Ok(self.build.string(bytes))
            }
            b'{' if depth < MAX_DEPTH => {
                let mut table = self.build.table();
                while *self.b.get(self.pos).ok_or(DecodeError(start))? != b'}' {
                    let k = self.value(depth + 1)?;
                    let v = self.value(depth + 1)?;
                    self.build.put(&mut table, k, v);
                }
                self.pos += 1;
                Ok(self.build.finish(table))
            }
            b'&' if depth < MAX_DEPTH => {
                let value = self.value(depth + 1)?;
                let value = self.build.share(value);
                self.shared.push(value.clone());
                Ok(value)
            }
            b'r' => {
                let n: Option<usize> = self.until(b';').and_then(|t| t.parse().ok());
                n.and_then(|n| self.shared.get(n)).cloned().ok_or(bad)
            }
            _ => Err(bad),
        }
    }
}

/// Decode a sequence of values with `build`.
pub fn read_values<B: Builder>(bytes: &[u8], build: &mut B) -> Result<Vec<B::Item>, DecodeError> {
    let mut r = Reader { b: bytes, pos: 0, build, shared: Vec::new() };
    let mut out = Vec::new();
    while r.pos < bytes.len() {
        out.push(r.value(0)?);
    }
    Ok(out)
}

pub fn decode_values(bytes: &[u8]) -> Result<Vec<Value>, DecodeError> {
    read_values(bytes, &mut Values)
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
    fn a_shared_value_crosses_once() {
        let inner = Value::Shared(Arc::new(Value::str("inner")));
        let tags = Value::Shared(Arc::new(Value::list([Value::str("a"), inner.clone()])));
        let vals = [Value::list([tags.clone(), tags.clone(), inner])];
        let enc = encode_values(&vals);
        assert_eq!(enc, b"{n1;&{n1;s1:an2;&s5:inner}n2;r1;n3;r0;}");
        assert_eq!(decode_values(&enc).unwrap(), vals);
        assert_eq!(tags.list_items().len(), 2, "it reads as what it is");
        assert!(decode_values(b"r0;").is_err());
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
