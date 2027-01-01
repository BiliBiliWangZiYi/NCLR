//! What VSCraft, the code editor, knows about code: a Lua 5.1 parser that goes on after an error, with what
//! completion, lint and "go to definition" need from it, and WebAssembly as text. Lua calls it through the
//! `mainframe` device; it runs on the computer's own thread and keeps nothing between calls.

use std::collections::{HashMap, HashSet};

use crate::computers::machine::Value;

mod lexer;
mod parser;
mod analysis;
mod format;
mod wasm;

use lexer::*;
use parser::*;
use format::*;
use wasm::*;

/// The longest text looked at.
const MAX_TEXT: usize = 4 << 20;
const PART: usize = 8 << 10;
const MAX_PROBLEMS: usize = 200;
/// As deep as Lua itself goes.
const MAX_DEPTH: usize = 190;

const KEYWORDS: [&str; 21] = [
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in", "local", "nil", "not", "or", "repeat",
    "return", "then", "true", "until", "while",
];

/// 1: Lua won't run it. 2: likely a mistake. 3: only something to tidy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub level: i32,
    pub start: usize,
    pub end: usize,
    pub text: String,
}

// Values ------------------------------------------------------------------------------------------------

fn show_all(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
fn table<const N: usize>(pairs: [(&str, Value); N]) -> Value {
    Value::Table(pairs.into_iter().filter(|p| !matches!(p.1, Value::Nil)).map(|(k, v)| (Value::str(k), v)).collect())
}
fn list(items: impl IntoIterator<Item = Value>) -> Value {
    Value::Table(items.into_iter().enumerate().map(|(i, v)| (Value::from(i as i32 + 1), v)).collect())
}
/// Line from 1, and bytes before it in the line.
fn place(src: &[u8], at: usize) -> [i32; 2] {
    let before = &src[..at.min(src.len())];
    let start = before.iter().rposition(|&b| b == b'\n').map_or(0, |n| n + 1);
    [1 + before.iter().filter(|&&b| b == b'\n').count() as i32, (before.len() - start) as i32]
}
fn offset(src: &[u8], line: i32, col: i32) -> usize {
    let start = src.iter().enumerate().filter(|b| *b.1 == b'\n').map(|b| b.0 + 1).nth((line.max(1) - 1) as usize - usize::from(line > 1)).filter(|_| line > 1).unwrap_or(0);
    (start + col.max(0) as usize).min(src.len())
}

fn problem_value(src: &[u8], p: &Problem) -> Value {
    let ([line, col], [last, end]) = (place(src, p.start), place(src, p.end));
    table([
        ("level", Value::from(p.level)),
        ("line", Value::from(line)),
        ("col", Value::from(col)),
        ("last", Value::from(if last == line { end } else { i32::MAX })),
        ("text", Value::str(&p.text)),
    ])
}

/// A call of the device, if it's one of these.
pub fn call(method: &str, args: &[Value]) -> Option<Result<Vec<Value>, String>> {
    if !["parts", "lua_check", "lua_at", "lua_name", "lua_outline", "lua_indent", "lua_format", "wasm_build"].contains(&method) {
        return None;
    }
    let Some(Value::String(src)) = args.first() else { return Some(Err("Expected text".into())) };
    if src.len() > MAX_TEXT {
        return Some(Err("This is too long".into()));
    }
    let int = |n: usize| if let Some(Value::Number(v)) = args.get(n) { *v as i32 } else { 0 };
    let place_asked = || offset(src, int(1), int(2));
    Some(Ok(match method {
        // A text in parts, cut after a line. The interpreter copies a string for each look into it: line by
        // line, a long one would take it seconds.
        "parts" => {
            let (mut parts, mut from) = (Vec::new(), 0);
            while src.len() - from > PART {
                let end = src[from + PART..].iter().position(|&b| b == b'\n').map_or(src.len(), |n| from + PART + n + 1);
                parts.push(Value::String(src[from..end].to_vec()));
                from = end;
            }
            parts.push(Value::String(src[from..].to_vec()));
            vec![list(parts)]
        }
        // lua_check(text, "print term term.write ..."): the problems, and the functions there are.
        "lua_check" => {
            let known = match args.get(1) {
                Some(Value::String(s)) => show_all(s).split_whitespace().map(str::to_string).collect(),
                _ => HashSet::new(),
            };
            let mut lua = Lua::new(src);
            lua.lint(&known);
            let at = |at: usize| place(src, at);
            let symbols = lua.symbols.iter().map(|(name, start)| {
                let [line, col] = at(*start);
                table([("name", Value::str(name)), ("line", Value::from(line)), ("col", Value::from(col))])
            });
            let modules = lua.modules.iter().map(|m| {
                let ([line, col], [_, last]) = (at(m.start), at(m.end));
                table([("name", Value::str(&m.name)), ("line", Value::from(line)), ("col", Value::from(col)), ("last", Value::from(last))])
            });
            vec![list(lua.problems.iter().map(|p| problem_value(src, p))), list(symbols), list(modules)]
        }
        "lua_at" => vec![Lua::new(src).complete(place_asked())],
        "lua_name" => vec![Lua::new(src).name_at(place_asked())],
        "lua_outline" => vec![Lua::new(src).outline()],
        // lua_indent(text, line): how many levels in it belongs, or nil.
        "lua_indent" => vec![indents(src).get(int(1).max(1) as usize - 1).copied().flatten().map_or(Value::Nil, |n| Value::from(n as i32))],
        "lua_format" => {
            let unit: &[u8] = if let Some(Value::String(unit)) = args.get(1) { unit } else { b"  " };
            vec![Value::String(formatted(src, unit))]
        }
        // wasm_build(text): the bytes, or nil and { line, col, text }.
        _ => match String::from_utf8(src.clone()).or_else(|_| Ok::<_, ()>(latin(src))).map(|text| build(&text)) {
            Ok(Ok(bytes)) => vec![Value::String(bytes)],
            Ok(Err((line, col, text))) => {
                vec![Value::Nil, table([("line", Value::from(line)), ("col", Value::from(col.max(1) - 1)), ("text", Value::str(&text))])]
            }
            Err(()) => vec![Value::Nil],
        },
    }))
}

#[cfg(test)]
mod tests;
