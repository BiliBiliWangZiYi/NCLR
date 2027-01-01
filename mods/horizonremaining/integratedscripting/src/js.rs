//! Clean-room, sandboxed ECMAScript-subset interpreter for IntegratedScripting.
//!
//! Replaces the JVM-only GraalJS bundle (`META-INF/packageddependencies/*.jar`) in pure Rust
//! with zero external dependencies and zero Horizon types. Enforces `statement_limit`
//! (default 16,384, matching `GeneralConfig.graalStatementLimit`) and prohibits filesystem,
//! process, network, environment, and thread access.

use std::collections::BTreeMap;

/// Runtime value in the IntegratedScripting clean-room JS engine.
/// Mirrors IntegratedDynamics value types (`Boolean`, `Integer`, `Long`, `Double`, `String`,
/// `List`, `Nbt`/`Object`, `Operator`/`Function`).
#[derive(Debug, Clone)]
pub enum JsValue {
    Undefined,
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Array(Vec<JsValue>),
    Object(BTreeMap<String, JsValue>),
    Function(JsFunc),
    NativeFn(&'static str),
}

impl PartialEq for JsValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (JsValue::Undefined, JsValue::Undefined) => true,
            (JsValue::Null, JsValue::Null) => true,
            (JsValue::Bool(a), JsValue::Bool(b)) => a == b,
            (JsValue::Int(a), JsValue::Int(b)) => a == b,
            (JsValue::Float(a), JsValue::Float(b)) => a == b,
            (JsValue::Int(a), JsValue::Float(b)) => (*a as f64) == *b,
            (JsValue::Float(a), JsValue::Int(b)) => *a == (*b as f64),
            (JsValue::Str(a), JsValue::Str(b)) => a == b,
            (JsValue::Array(a), JsValue::Array(b)) => a == b,
            (JsValue::Object(a), JsValue::Object(b)) => a == b,
            _ => false,
        }
    }
}

impl JsValue {
    /// Converts a value to a JS boolean (`ToBoolean`).
    pub fn is_truthy(&self) -> bool {
        match self {
            JsValue::Undefined | JsValue::Null => false,
            JsValue::Bool(b) => *b,
            JsValue::Int(i) => *i != 0,
            JsValue::Float(f) => *f != 0.0 && !f.is_nan(),
            JsValue::Str(s) => !s.is_empty(),
            JsValue::Array(_) | JsValue::Object(_) | JsValue::Function(_) | JsValue::NativeFn(_) => true,
        }
    }

    /// Converts a value to an `f64`.
    pub fn as_f64(&self) -> f64 {
        match self {
            JsValue::Int(i) => *i as f64,
            JsValue::Float(f) => *f,
            JsValue::Bool(b) => if *b { 1.0 } else { 0.0 },
            JsValue::Null => 0.0,
            JsValue::Str(s) => s.trim().parse::<f64>().unwrap_or(f64::NAN),
            _ => f64::NAN,
        }
    }

    /// Converts a value to a JS string (`ToString`).
    pub fn to_js_string(&self) -> String {
        match self {
            JsValue::Undefined => "undefined".to_string(),
            JsValue::Null => "null".to_string(),
            JsValue::Bool(b) => b.to_string(),
            JsValue::Int(i) => i.to_string(),
            JsValue::Float(f) => {
                if f.is_nan() {
                    "NaN".to_string()
                } else if f.is_infinite() {
                    if *f > 0.0 { "Infinity" } else { "-Infinity" }.to_string()
                } else if f.fract() == 0.0 && f.abs() < (i64::MAX as f64) {
                    format!("{}", *f as i64)
                } else {
                    format!("{f}")
                }
            }
            JsValue::Str(s) => s.clone(),
            JsValue::Array(items) => items
                .iter()
                .map(|v| v.to_js_string())
                .collect::<Vec<_>>()
                .join(","),
            JsValue::Object(_) => "[object Object]".to_string(),
            JsValue::Function(f) => format!("function {}()", f.name.as_deref().unwrap_or("")),
            JsValue::NativeFn(n) => format!("function {n}() {{ [native code] }}"),
        }
    }

    /// Serializes a value using `JSON.stringify` rules.
    pub fn to_json_string(&self) -> String {
        match self {
            JsValue::Undefined | JsValue::Function(_) | JsValue::NativeFn(_) => "null".to_string(),
            JsValue::Null => "null".to_string(),
            JsValue::Bool(b) => b.to_string(),
            JsValue::Int(i) => i.to_string(),
            JsValue::Float(f) => {
                if f.is_finite() {
                    self.to_js_string()
                } else {
                    "null".to_string()
                }
            }
            JsValue::Str(s) => {
                let mut out = String::with_capacity(s.len() + 2);
                out.push('"');
                for ch in s.chars() {
                    match ch {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\n' => out.push_str("\\n"),
                        '\r' => out.push_str("\\r"),
                        '\t' => out.push_str("\\t"),
                        c => out.push(c),
                    }
                }
                out.push('"');
                out
            }
            JsValue::Array(items) => {
                let inner = items
                    .iter()
                    .map(|v| v.to_json_string())
                    .collect::<Vec<_>>()
                    .join(",");
                format!("[{inner}]")
            }
            JsValue::Object(map) => {
                let inner = map
                    .iter()
                    .filter(|(_, v)| !matches!(v, JsValue::Undefined | JsValue::Function(_) | JsValue::NativeFn(_)))
                    .map(|(k, v)| format!("{}:{}", JsValue::Str(k.clone()).to_json_string(), v.to_json_string()))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{{{inner}}}")
            }
        }
    }

    /// Returns the JavaScript `typeof` string.
    pub fn type_of(&self) -> &'static str {
        match self {
            JsValue::Undefined => "undefined",
            JsValue::Null => "object",
            JsValue::Bool(_) => "boolean",
            JsValue::Int(_) | JsValue::Float(_) => "number",
            JsValue::Str(_) => "string",
            JsValue::Array(_) | JsValue::Object(_) => "object",
            JsValue::Function(_) | JsValue::NativeFn(_) => "function",
        }
    }

    /// Returns the IntegratedDynamics-style value type label.
    pub fn id_type_name(&self) -> &'static str {
        match self {
            JsValue::Undefined | JsValue::Null => "Null",
            JsValue::Bool(_) => "Boolean",
            JsValue::Int(_) => "Integer",
            JsValue::Float(_) => "Double",
            JsValue::Str(_) => "String",
            JsValue::Array(_) => "List",
            JsValue::Object(map) if map.contains_key("__item_id") => "Item",
            JsValue::Object(map) if map.contains_key("__block_id") => "Block",
            JsValue::Object(_) => "NBT",
            JsValue::Function(_) | JsValue::NativeFn(_) => "Operator",
        }
    }

    /// Builds an IntegratedDynamics-style ItemStack object value.
    pub fn item_stack(id: impl Into<String>, count: i64, max_stack: i64, damageable: bool, plantable: bool, step_sound: impl Into<String>) -> Self {
        let mut map = BTreeMap::new();
        map.insert("__item_id".to_string(), JsValue::Str(id.into()));
        map.insert("count".to_string(), JsValue::Int(count));
        map.insert("maxStackSize".to_string(), JsValue::Int(max_stack));
        map.insert("damageable".to_string(), JsValue::Bool(damageable));
        map.insert("plantable".to_string(), JsValue::Bool(plantable));
        map.insert("stepSound".to_string(), JsValue::Str(step_sound.into()));
        JsValue::Object(map)
    }

    /// Parses a simple literal/JSON argument string (used by `/iscript eval`).
    pub fn parse_literal(s: &str) -> Self {
        let t = s.trim();
        if t == "null" {
            return JsValue::Null;
        }
        if t == "undefined" {
            return JsValue::Undefined;
        }
        if t == "true" {
            return JsValue::Bool(true);
        }
        if t == "false" {
            return JsValue::Bool(false);
        }
        if let Ok(i) = t.parse::<i64>() {
            return JsValue::Int(i);
        }
        if let Ok(f) = t.parse::<f64>() {
            return JsValue::Float(f);
        }
        if (t.starts_with('"') && t.ends_with('"') && t.len() >= 2)
            || (t.starts_with('\'') && t.ends_with('\'') && t.len() >= 2)
        {
            return JsValue::Str(t[1..t.len() - 1].to_string());
        }
        if t.starts_with('[') && t.ends_with(']') {
            let inner = t[1..t.len() - 1].trim();
            if inner.is_empty() {
                return JsValue::Array(Vec::new());
            }
            return JsValue::Array(inner.split(',').map(Self::parse_literal).collect());
        }
        JsValue::Str(t.to_string())
    }
}

/// User-defined JavaScript function (named or arrow).
#[derive(Debug, Clone)]
pub struct JsFunc {
    pub name: Option<String>,
    pub params: Vec<String>,
    pub body: FuncBody,
}

#[derive(Debug, Clone)]
pub enum FuncBody {
    Block(Vec<Stmt>),
    Expr(Box<Expr>),
}

/// Output captured from a script evaluation.
#[derive(Debug, Clone, PartialEq)]
pub struct EvalOutcome {
    pub value: JsValue,
    pub stdout: Vec<String>,
    pub stderr: Vec<String>,
    pub steps_used: usize,
}

/// Error returned on lex/parse/runtime/budget failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsError {
    pub message: String,
    pub stdout: Vec<String>,
    pub stderr: Vec<String>,
}

impl std::fmt::Display for JsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

// ============================================================================
// Lexer
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Ident(String),
    Int(i64),
    Float(f64),
    Str(String),
    Const,
    Let,
    Var,
    Function,
    Return,
    If,
    Else,
    While,
    For,
    True,
    False,
    Null,
    Undefined,
    Typeof,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Colon,
    Semicolon,
    Dot,
    Question,
    Arrow,
    Eq,
    EqEq,
    EqEqEq,
    Bang,
    BangEq,
    BangEqEq,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PlusPlus,
    MinusMinus,
    AndAnd,
    OrOr,
    Eof,
}

fn lex(src: &str) -> Result<Vec<Tok>, String> {
    let bytes = src.as_bytes();
    let mut i = 0;
    let mut toks = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Line comment
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Block comment
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        // String literal
        if b == b'\'' || b == b'"' {
            let quote = b;
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 1;
                    match bytes[i] {
                        b'n' => s.push('\n'),
                        b'r' => s.push('\r'),
                        b't' => s.push('\t'),
                        b'\\' => s.push('\\'),
                        b'\'' => s.push('\''),
                        b'"' => s.push('"'),
                        other => s.push(other as char),
                    }
                    i += 1;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    closed = true;
                    break;
                }
                let ch = src[i..].chars().next().unwrap();
                s.push(ch);
                i += ch.len_utf8();
            }
            if !closed {
                return Err("Unterminated string literal".to_string());
            }
            toks.push(Tok::Str(s));
            continue;
        }
        // Number
        if b.is_ascii_digit() {
            let start = i;
            let mut is_float = false;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b'.' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
                is_float = true;
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let num = &src[start..i];
            if is_float {
                let f = num.parse::<f64>().map_err(|_| format!("Invalid float: {num}"))?;
                toks.push(Tok::Float(f));
            } else {
                let n = num.parse::<i64>().map_err(|_| format!("Invalid integer: {num}"))?;
                toks.push(Tok::Int(n));
            }
            continue;
        }
        // Identifier / keyword
        if b.is_ascii_alphabetic() || b == b'_' || b == b'$' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'$') {
                i += 1;
            }
            let word = &src[start..i];
            let tok = match word {
                "const" => Tok::Const,
                "let" => Tok::Let,
                "var" => Tok::Var,
                "function" => Tok::Function,
                "return" => Tok::Return,
                "if" => Tok::If,
                "else" => Tok::Else,
                "while" => Tok::While,
                "for" => Tok::For,
                "true" => Tok::True,
                "false" => Tok::False,
                "null" => Tok::Null,
                "undefined" => Tok::Undefined,
                "typeof" => Tok::Typeof,
                _ => Tok::Ident(word.to_string()),
            };
            toks.push(tok);
            continue;
        }
        // Multi-char operators
        let rest = &src[i..];
        let matched = [
            ("===", Tok::EqEqEq),
            ("!==", Tok::BangEqEq),
            ("==", Tok::EqEq),
            ("!=", Tok::BangEq),
            ("<=", Tok::Le),
            (">=", Tok::Ge),
            ("=>", Tok::Arrow),
            ("&&", Tok::AndAnd),
            ("||", Tok::OrOr),
            ("+=", Tok::PlusEq),
            ("-=", Tok::MinusEq),
            ("*=", Tok::StarEq),
            ("/=", Tok::SlashEq),
            ("++", Tok::PlusPlus),
            ("--", Tok::MinusMinus),
        ]
        .into_iter()
        .find(|(pat, _)| rest.starts_with(pat));
        if let Some((pat, tok)) = matched {
            toks.push(tok);
            i += pat.len();
            continue;
        }
        // Single-char tokens
        let tok = match b {
            b'(' => Tok::LParen,
            b')' => Tok::RParen,
            b'{' => Tok::LBrace,
            b'}' => Tok::RBrace,
            b'[' => Tok::LBracket,
            b']' => Tok::RBracket,
            b',' => Tok::Comma,
            b':' => Tok::Colon,
            b';' => Tok::Semicolon,
            b'.' => Tok::Dot,
            b'?' => Tok::Question,
            b'=' => Tok::Eq,
            b'!' => Tok::Bang,
            b'<' => Tok::Lt,
            b'>' => Tok::Gt,
            b'+' => Tok::Plus,
            b'-' => Tok::Minus,
            b'*' => Tok::Star,
            b'/' => Tok::Slash,
            b'%' => Tok::Percent,
            other => return Err(format!("Unexpected character: '{}'", other as char)),
        };
        toks.push(tok);
        i += 1;
    }
    toks.push(Tok::Eof);
    Ok(toks)
}

// ============================================================================
// AST
// ============================================================================

#[derive(Debug, Clone)]
pub enum Stmt {
    VarDecl { name: String, init: Option<Expr> },
    FnDecl { name: String, params: Vec<String>, body: Vec<Stmt> },
    Return(Option<Expr>),
    If { cond: Expr, then_branch: Vec<Stmt>, else_branch: Vec<Stmt> },
    While { cond: Expr, body: Vec<Stmt> },
    For { init: Option<Box<Stmt>>, cond: Option<Expr>, update: Option<Expr>, body: Vec<Stmt> },
    Block(Vec<Stmt>),
    Expr(Expr),
    Empty,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Lit(JsValue),
    Ident(String),
    Array(Vec<Expr>),
    Object(Vec<(String, Expr)>),
    Arrow { params: Vec<String>, body: FuncBody },
    Unary { op: UnaryOp, expr: Box<Expr> },
    Binary { op: BinOp, left: Box<Expr>, right: Box<Expr> },
    Ternary { cond: Box<Expr>, then_e: Box<Expr>, else_e: Box<Expr> },
    Assign { target: AssignTarget, op: AssignOp, value: Box<Expr> },
    PostInc { target: AssignTarget, delta: i64 },
    Member { obj: Box<Expr>, prop: String },
    Index { obj: Box<Expr>, index: Box<Expr> },
    Call { callee: Box<Expr>, args: Vec<Expr> },
}

#[derive(Debug, Clone)]
pub enum AssignTarget {
    Ident(String),
    Member { obj: Box<Expr>, prop: String },
    Index { obj: Box<Expr>, index: Box<Expr> },
}

#[derive(Debug, Clone, Copy)]
pub enum AssignOp {
    Set,
    Add,
    Sub,
    Mul,
    Div,
}

#[derive(Debug, Clone, Copy)]
pub enum UnaryOp {
    Not,
    Neg,
    Pos,
    Typeof,
}

#[derive(Debug, Clone, Copy)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    StrictEq,
    StrictNe,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

// ============================================================================
// Parser
// ============================================================================

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn new(toks: Vec<Tok>) -> Self {
        Self { toks, pos: 0 }
    }

    fn peek(&self) -> &Tok {
        self.toks.get(self.pos).unwrap_or(&Tok::Eof)
    }

    fn peek_at(&self, offset: usize) -> &Tok {
        self.toks.get(self.pos + offset).unwrap_or(&Tok::Eof)
    }

    fn advance(&mut self) -> Tok {
        let t = self.peek().clone();
        if self.pos < self.toks.len() {
            self.pos += 1;
        }
        t
    }

    fn eat(&mut self, expected: &Tok) -> bool {
        if self.peek() == expected {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, expected: &Tok, msg: &str) -> Result<(), String> {
        if self.eat(expected) {
            Ok(())
        } else {
            Err(format!("{msg} (got {:?})", self.peek()))
        }
    }

    fn expect_ident(&mut self) -> Result<String, String> {
        match self.advance() {
            Tok::Ident(s) => Ok(s),
            other => Err(format!("Expected identifier, got {other:?}")),
        }
    }

    fn parse_program(&mut self) -> Result<Vec<Stmt>, String> {
        let mut stmts = Vec::new();
        while !matches!(self.peek(), Tok::Eof) {
            stmts.push(self.parse_stmt()?);
        }
        Ok(stmts)
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, String> {
        self.expect(&Tok::LBrace, "Expected '{'")?;
        let mut stmts = Vec::new();
        while !matches!(self.peek(), Tok::RBrace | Tok::Eof) {
            stmts.push(self.parse_stmt()?);
        }
        self.expect(&Tok::RBrace, "Expected '}'")?;
        Ok(stmts)
    }

    fn parse_block_or_single(&mut self) -> Result<Vec<Stmt>, String> {
        if matches!(self.peek(), Tok::LBrace) {
            self.parse_block()
        } else {
            Ok(vec![self.parse_stmt()?])
        }
    }

    fn parse_params(&mut self) -> Result<Vec<String>, String> {
        self.expect(&Tok::LParen, "Expected '('")?;
        let mut params = Vec::new();
        if !matches!(self.peek(), Tok::RParen) {
            loop {
                params.push(self.expect_ident()?);
                if !self.eat(&Tok::Comma) {
                    break;
                }
            }
        }
        self.expect(&Tok::RParen, "Expected ')'")?;
        Ok(params)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        match self.peek() {
            Tok::Semicolon => {
                self.advance();
                Ok(Stmt::Empty)
            }
            Tok::LBrace => Ok(Stmt::Block(self.parse_block()?)),
            Tok::Const | Tok::Let | Tok::Var => {
                self.advance();
                let name = self.expect_ident()?;
                let init = if self.eat(&Tok::Eq) {
                    Some(self.parse_expr()?)
                } else {
                    None
                };
                self.eat(&Tok::Semicolon);
                Ok(Stmt::VarDecl { name, init })
            }
            Tok::Function => {
                self.advance();
                let name = self.expect_ident()?;
                let params = self.parse_params()?;
                let body = self.parse_block()?;
                Ok(Stmt::FnDecl { name, params, body })
            }
            Tok::Return => {
                self.advance();
                let expr = if matches!(self.peek(), Tok::Semicolon | Tok::RBrace | Tok::Eof) {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                self.eat(&Tok::Semicolon);
                Ok(Stmt::Return(expr))
            }
            Tok::If => {
                self.advance();
                self.expect(&Tok::LParen, "Expected '(' after if")?;
                let cond = self.parse_expr()?;
                self.expect(&Tok::RParen, "Expected ')' after if condition")?;
                let then_branch = self.parse_block_or_single()?;
                let else_branch = if self.eat(&Tok::Else) {
                    self.parse_block_or_single()?
                } else {
                    Vec::new()
                };
                Ok(Stmt::If { cond, then_branch, else_branch })
            }
            Tok::While => {
                self.advance();
                self.expect(&Tok::LParen, "Expected '(' after while")?;
                let cond = self.parse_expr()?;
                self.expect(&Tok::RParen, "Expected ')' after while condition")?;
                let body = self.parse_block_or_single()?;
                Ok(Stmt::While { cond, body })
            }
            Tok::For => {
                self.advance();
                self.expect(&Tok::LParen, "Expected '(' after for")?;
                let init = if self.eat(&Tok::Semicolon) {
                    None
                } else {
                    let s = self.parse_stmt()?;
                    Some(Box::new(s))
                };
                let cond = if matches!(self.peek(), Tok::Semicolon) {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                self.expect(&Tok::Semicolon, "Expected ';' after for condition")?;
                let update = if matches!(self.peek(), Tok::RParen) {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                self.expect(&Tok::RParen, "Expected ')' after for header")?;
                let body = self.parse_block_or_single()?;
                Ok(Stmt::For { init, cond, update, body })
            }
            _ => {
                let expr = self.parse_expr()?;
                self.eat(&Tok::Semicolon);
                Ok(Stmt::Expr(expr))
            }
        }
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_assign()
    }

    fn try_parse_arrow(&mut self) -> Result<Option<Expr>, String> {
        // Single-ident arrow: `x => ...`
        if let Tok::Ident(name) = self.peek()
            && matches!(self.peek_at(1), Tok::Arrow)
        {
            let param = name.clone();
            self.advance();
            self.advance();
            let body = if matches!(self.peek(), Tok::LBrace) {
                FuncBody::Block(self.parse_block()?)
            } else {
                FuncBody::Expr(Box::new(self.parse_assign()?))
            };
            return Ok(Some(Expr::Arrow { params: vec![param], body }));
        }
        // Parenthesized arrow: `(a, b) => ...` or `() => ...`
        if matches!(self.peek(), Tok::LParen) {
            let mut look = 1;
            let mut valid = true;
            if !matches!(self.peek_at(look), Tok::RParen) {
                loop {
                    if !matches!(self.peek_at(look), Tok::Ident(_)) {
                        valid = false;
                        break;
                    }
                    look += 1;
                    if matches!(self.peek_at(look), Tok::Comma) {
                        look += 1;
                    } else {
                        break;
                    }
                }
            }
            if valid && matches!(self.peek_at(look), Tok::RParen) && matches!(self.peek_at(look + 1), Tok::Arrow) {
                let params = self.parse_params()?;
                self.expect(&Tok::Arrow, "Expected '=>'")?;
                let body = if matches!(self.peek(), Tok::LBrace) {
                    FuncBody::Block(self.parse_block()?)
                } else {
                    FuncBody::Expr(Box::new(self.parse_assign()?))
                };
                return Ok(Some(Expr::Arrow { params, body }));
            }
        }
        Ok(None)
    }

    fn parse_assign(&mut self) -> Result<Expr, String> {
        if let Some(arrow) = self.try_parse_arrow()? {
            return Ok(arrow);
        }
        let expr = self.parse_ternary()?;
        let op = match self.peek() {
            Tok::Eq => Some(AssignOp::Set),
            Tok::PlusEq => Some(AssignOp::Add),
            Tok::MinusEq => Some(AssignOp::Sub),
            Tok::StarEq => Some(AssignOp::Mul),
            Tok::SlashEq => Some(AssignOp::Div),
            _ => None,
        };
        if let Some(op) = op {
            let target = expr_to_target(expr)?;
            self.advance();
            let value = self.parse_assign()?;
            return Ok(Expr::Assign {
                target,
                op,
                value: Box::new(value),
            });
        }
        Ok(expr)
    }

    fn parse_ternary(&mut self) -> Result<Expr, String> {
        let cond = self.parse_or()?;
        if self.eat(&Tok::Question) {
            let then_e = self.parse_assign()?;
            self.expect(&Tok::Colon, "Expected ':' in ternary expression")?;
            let else_e = self.parse_assign()?;
            return Ok(Expr::Ternary {
                cond: Box::new(cond),
                then_e: Box::new(then_e),
                else_e: Box::new(else_e),
            });
        }
        Ok(cond)
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_and()?;
        while self.eat(&Tok::OrOr) {
            let right = self.parse_and()?;
            left = Expr::Binary { op: BinOp::Or, left: Box::new(left), right: Box::new(right) };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_equality()?;
        while self.eat(&Tok::AndAnd) {
            let right = self.parse_equality()?;
            left = Expr::Binary { op: BinOp::And, left: Box::new(left), right: Box::new(right) };
        }
        Ok(left)
    }

    fn parse_equality(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_cmp()?;
        loop {
            let op = match self.peek() {
                Tok::EqEq => BinOp::Eq,
                Tok::BangEq => BinOp::Ne,
                Tok::EqEqEq => BinOp::StrictEq,
                Tok::BangEqEq => BinOp::StrictNe,
                _ => break,
            };
            self.advance();
            let right = self.parse_cmp()?;
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right) };
        }
        Ok(left)
    }

    fn parse_cmp(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_add()?;
        loop {
            let op = match self.peek() {
                Tok::Lt => BinOp::Lt,
                Tok::Le => BinOp::Le,
                Tok::Gt => BinOp::Gt,
                Tok::Ge => BinOp::Ge,
                _ => break,
            };
            self.advance();
            let right = self.parse_add()?;
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right) };
        }
        Ok(left)
    }

    fn parse_add(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                Tok::Plus => BinOp::Add,
                Tok::Minus => BinOp::Sub,
                _ => break,
            };
            self.advance();
            let right = self.parse_mul()?;
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right) };
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Tok::Star => BinOp::Mul,
                Tok::Slash => BinOp::Div,
                Tok::Percent => BinOp::Mod,
                _ => break,
            };
            self.advance();
            let right = self.parse_unary()?;
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right) };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        match self.peek() {
            Tok::Bang => {
                self.advance();
                Ok(Expr::Unary { op: UnaryOp::Not, expr: Box::new(self.parse_unary()?) })
            }
            Tok::Minus => {
                self.advance();
                Ok(Expr::Unary { op: UnaryOp::Neg, expr: Box::new(self.parse_unary()?) })
            }
            Tok::Plus => {
                self.advance();
                Ok(Expr::Unary { op: UnaryOp::Pos, expr: Box::new(self.parse_unary()?) })
            }
            Tok::Typeof => {
                self.advance();
                Ok(Expr::Unary { op: UnaryOp::Typeof, expr: Box::new(self.parse_unary()?) })
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek() {
                Tok::Dot => {
                    self.advance();
                    let prop = match self.advance() {
                        Tok::Ident(s) => s,
                        Tok::Const => "const".into(),
                        Tok::Function => "function".into(),
                        Tok::Return => "return".into(),
                        other => return Err(format!("Expected property name after '.', got {other:?}")),
                    };
                    expr = Expr::Member { obj: Box::new(expr), prop };
                }
                Tok::LBracket => {
                    self.advance();
                    let index = self.parse_expr()?;
                    self.expect(&Tok::RBracket, "Expected ']'")?;
                    expr = Expr::Index { obj: Box::new(expr), index: Box::new(index) };
                }
                Tok::LParen => {
                    self.advance();
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Tok::RParen) {
                        loop {
                            args.push(self.parse_expr()?);
                            if !self.eat(&Tok::Comma) {
                                break;
                            }
                        }
                    }
                    self.expect(&Tok::RParen, "Expected ')' after arguments")?;
                    expr = Expr::Call { callee: Box::new(expr), args };
                }
                Tok::PlusPlus => {
                    self.advance();
                    let target = expr_to_target(expr)?;
                    expr = Expr::PostInc { target, delta: 1 };
                }
                Tok::MinusMinus => {
                    self.advance();
                    let target = expr_to_target(expr)?;
                    expr = Expr::PostInc { target, delta: -1 };
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        match self.advance() {
            Tok::Int(i) => Ok(Expr::Lit(JsValue::Int(i))),
            Tok::Float(f) => Ok(Expr::Lit(JsValue::Float(f))),
            Tok::Str(s) => Ok(Expr::Lit(JsValue::Str(s))),
            Tok::True => Ok(Expr::Lit(JsValue::Bool(true))),
            Tok::False => Ok(Expr::Lit(JsValue::Bool(false))),
            Tok::Null => Ok(Expr::Lit(JsValue::Null)),
            Tok::Undefined => Ok(Expr::Lit(JsValue::Undefined)),
            Tok::Ident(s) => Ok(Expr::Ident(s)),
            Tok::LParen => {
                let e = self.parse_expr()?;
                self.expect(&Tok::RParen, "Expected ')'")?;
                Ok(e)
            }
            Tok::LBracket => {
                let mut items = Vec::new();
                if !matches!(self.peek(), Tok::RBracket) {
                    loop {
                        items.push(self.parse_expr()?);
                        if !self.eat(&Tok::Comma) || matches!(self.peek(), Tok::RBracket) {
                            break;
                        }
                    }
                }
                self.expect(&Tok::RBracket, "Expected ']'")?;
                Ok(Expr::Array(items))
            }
            Tok::LBrace => {
                let mut props = Vec::new();
                if !matches!(self.peek(), Tok::RBrace) {
                    loop {
                        let key = match self.advance() {
                            Tok::Ident(s) | Tok::Str(s) => s,
                            other => return Err(format!("Expected object key, got {other:?}")),
                        };
                        self.expect(&Tok::Colon, "Expected ':' in object literal")?;
                        let val = self.parse_expr()?;
                        props.push((key, val));
                        if !self.eat(&Tok::Comma) || matches!(self.peek(), Tok::RBrace) {
                            break;
                        }
                    }
                }
                self.expect(&Tok::RBrace, "Expected '}'")?;
                Ok(Expr::Object(props))
            }
            Tok::Function => {
                let name = if matches!(self.peek(), Tok::Ident(_)) {
                    Some(self.expect_ident()?)
                } else {
                    None
                };
                let params = self.parse_params()?;
                let body = self.parse_block()?;
                Ok(Expr::Lit(JsValue::Function(JsFunc {
                    name,
                    params,
                    body: FuncBody::Block(body),
                })))
            }
            other => Err(format!("Unexpected token in expression: {other:?}")),
        }
    }
}

fn expr_to_target(expr: Expr) -> Result<AssignTarget, String> {
    match expr {
        Expr::Ident(s) => Ok(AssignTarget::Ident(s)),
        Expr::Member { obj, prop } => Ok(AssignTarget::Member { obj, prop }),
        Expr::Index { obj, index } => Ok(AssignTarget::Index { obj, index }),
        _ => Err("Invalid assignment target".to_string()),
    }
}

// ============================================================================
// Evaluator
// ============================================================================

enum Flow {
    None(JsValue),
    Return(JsValue),
}

struct Runtime {
    scopes: Vec<BTreeMap<String, JsValue>>,
    stdout: Vec<String>,
    stderr: Vec<String>,
    steps: usize,
    limit: usize,
}

impl Runtime {
    fn new(limit: usize) -> Self {
        let mut globals = BTreeMap::new();

        let mut console = BTreeMap::new();
        console.insert("log".to_string(), JsValue::NativeFn("console.log"));
        console.insert("warn".to_string(), JsValue::NativeFn("console.warn"));
        console.insert("error".to_string(), JsValue::NativeFn("console.error"));
        globals.insert("console".to_string(), JsValue::Object(console));

        let mut json = BTreeMap::new();
        json.insert("stringify".to_string(), JsValue::NativeFn("JSON.stringify"));
        json.insert("parse".to_string(), JsValue::NativeFn("JSON.parse"));
        globals.insert("JSON".to_string(), JsValue::Object(json));

        let mut object_ns = BTreeMap::new();
        object_ns.insert("keys".to_string(), JsValue::NativeFn("Object.keys"));
        object_ns.insert("values".to_string(), JsValue::NativeFn("Object.values"));
        object_ns.insert("entries".to_string(), JsValue::NativeFn("Object.entries"));
        globals.insert("Object".to_string(), JsValue::Object(object_ns));

        let mut array_ns = BTreeMap::new();
        array_ns.insert("isArray".to_string(), JsValue::NativeFn("Array.isArray"));
        globals.insert("Array".to_string(), JsValue::Object(array_ns));

        globals.insert("parseInt".to_string(), JsValue::NativeFn("parseInt"));
        globals.insert("parseFloat".to_string(), JsValue::NativeFn("parseFloat"));
        globals.insert("Number".to_string(), JsValue::NativeFn("Number"));
        globals.insert("String".to_string(), JsValue::NativeFn("String"));
        globals.insert("Boolean".to_string(), JsValue::NativeFn("Boolean"));

        let mut math = BTreeMap::new();
        for name in ["abs", "floor", "ceil", "round", "min", "max", "sqrt"] {
            math.insert(
                name.to_string(),
                JsValue::NativeFn(match name {
                    "abs" => "Math.abs",
                    "floor" => "Math.floor",
                    "ceil" => "Math.ceil",
                    "round" => "Math.round",
                    "min" => "Math.min",
                    "max" => "Math.max",
                    _ => "Math.sqrt",
                }),
            );
        }
        globals.insert("Math".to_string(), JsValue::Object(math));

        // idContext.ops matching IntegratedScripting global operator bindings
        let mut ops = BTreeMap::new();
        for (k, v) in [
            ("arithmeticAddition", "id.add"),
            ("arithmeticSubtraction", "id.sub"),
            ("arithmeticMultiplication", "id.mul"),
            ("arithmeticDivision", "id.div"),
            ("arithmeticModulus", "id.mod"),
            ("relationalEquals", "id.eq"),
            ("relationalNotEquals", "id.ne"),
            ("relationalLt", "id.lt"),
            ("relationalLte", "id.lte"),
            ("relationalGt", "id.gt"),
            ("relationalGte", "id.gte"),
            ("logicalAnd", "id.and"),
            ("logicalOr", "id.or"),
            ("logicalNot", "id.not"),
            ("stringConcat", "id.concat"),
            ("stringLength", "id.strlen"),
            ("listLength", "id.listlen"),
            ("listContains", "id.listcontains"),
            ("itemstackStackable", "id.itemstackStackable"),
            ("itemstackCount", "id.itemstackCount"),
            ("itemstackMaxStackSize", "id.itemstackMaxStackSize"),
            ("itemstackMod", "id.itemstackMod"),
            ("itemstackIsDamageable", "id.itemstackIsDamageable"),
        ] {
            ops.insert(k.to_string(), JsValue::NativeFn(v));
        }
        let mut id_ctx = BTreeMap::new();
        id_ctx.insert("ops".to_string(), JsValue::Object(ops));
        globals.insert("idContext".to_string(), JsValue::Object(id_ctx));

        Self {
            scopes: vec![globals],
            stdout: Vec::new(),
            stderr: Vec::new(),
            steps: 0,
            limit: limit.max(1),
        }
    }

    fn tick_step(&mut self) -> Result<(), String> {
        self.steps += 1;
        if self.steps > self.limit {
            Err(format!("Statement limit exceeded ({})", self.limit))
        } else {
            Ok(())
        }
    }

    fn get_var(&self, name: &str) -> JsValue {
        for scope in self.scopes.iter().rev() {
            if let Some(v) = scope.get(name) {
                return v.clone();
            }
        }
        JsValue::Undefined
    }

    fn define_var(&mut self, name: String, val: JsValue) {
        if let Some(top) = self.scopes.last_mut() {
            top.insert(name, val);
        }
    }

    fn set_var(&mut self, name: &str, val: JsValue) {
        for scope in self.scopes.iter_mut().rev() {
            if scope.contains_key(name) {
                scope.insert(name.to_string(), val);
                return;
            }
        }
        self.define_var(name.to_string(), val);
    }

    fn eval_stmts(&mut self, stmts: &[Stmt]) -> Result<Flow, String> {
        let mut last = JsValue::Undefined;
        for s in stmts {
            match self.eval_stmt(s)? {
                Flow::None(v) => last = v,
                Flow::Return(v) => return Ok(Flow::Return(v)),
            }
        }
        Ok(Flow::None(last))
    }

    fn eval_stmt(&mut self, stmt: &Stmt) -> Result<Flow, String> {
        self.tick_step()?;
        match stmt {
            Stmt::Empty => Ok(Flow::None(JsValue::Undefined)),
            Stmt::VarDecl { name, init } => {
                let v = match init {
                    Some(e) => self.eval_expr(e)?,
                    None => JsValue::Undefined,
                };
                self.define_var(name.clone(), v.clone());
                Ok(Flow::None(v))
            }
            Stmt::FnDecl { name, params, body } => {
                let f = JsValue::Function(JsFunc {
                    name: Some(name.clone()),
                    params: params.clone(),
                    body: FuncBody::Block(body.clone()),
                });
                self.define_var(name.clone(), f);
                Ok(Flow::None(JsValue::Undefined))
            }
            Stmt::Return(expr) => {
                let v = match expr {
                    Some(e) => self.eval_expr(e)?,
                    None => JsValue::Undefined,
                };
                Ok(Flow::Return(v))
            }
            Stmt::Block(stmts) => {
                self.scopes.push(BTreeMap::new());
                let res = self.eval_stmts(stmts);
                self.scopes.pop();
                res
            }
            Stmt::If { cond, then_branch, else_branch } => {
                if self.eval_expr(cond)?.is_truthy() {
                    self.eval_stmts(then_branch)
                } else {
                    self.eval_stmts(else_branch)
                }
            }
            Stmt::While { cond, body } => {
                let mut last = JsValue::Undefined;
                while self.eval_expr(cond)?.is_truthy() {
                    self.tick_step()?;
                    match self.eval_stmts(body)? {
                        Flow::None(v) => last = v,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                    }
                }
                Ok(Flow::None(last))
            }
            Stmt::For { init, cond, update, body } => {
                self.scopes.push(BTreeMap::new());
                let res = (|| {
                    if let Some(init) = init {
                        self.eval_stmt(init)?;
                    }
                    let mut last = JsValue::Undefined;
                    loop {
                        self.tick_step()?;
                        if let Some(c) = cond
                            && !self.eval_expr(c)?.is_truthy()
                        {
                            break;
                        }
                        match self.eval_stmts(body)? {
                            Flow::None(v) => last = v,
                            Flow::Return(v) => return Ok(Flow::Return(v)),
                        }
                        if let Some(u) = update {
                            self.eval_expr(u)?;
                        }
                    }
                    Ok(Flow::None(last))
                })();
                self.scopes.pop();
                res
            }
            Stmt::Expr(e) => Ok(Flow::None(self.eval_expr(e)?)),
        }
    }

    fn eval_expr(&mut self, expr: &Expr) -> Result<JsValue, String> {
        self.tick_step()?;
        match expr {
            Expr::Lit(v) => Ok(v.clone()),
            Expr::Ident(name) => Ok(self.get_var(name)),
            Expr::Array(items) => {
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    out.push(self.eval_expr(it)?);
                }
                Ok(JsValue::Array(out))
            }
            Expr::Object(props) => {
                let mut map = BTreeMap::new();
                for (k, v) in props {
                    map.insert(k.clone(), self.eval_expr(v)?);
                }
                Ok(JsValue::Object(map))
            }
            Expr::Arrow { params, body } => Ok(JsValue::Function(JsFunc {
                name: None,
                params: params.clone(),
                body: body.clone(),
            })),
            Expr::Unary { op, expr } => {
                let v = self.eval_expr(expr)?;
                Ok(match op {
                    UnaryOp::Not => JsValue::Bool(!v.is_truthy()),
                    UnaryOp::Neg => match v {
                        JsValue::Int(i) => JsValue::Int(-i),
                        other => JsValue::Float(-other.as_f64()),
                    },
                    UnaryOp::Pos => match v {
                        JsValue::Int(i) => JsValue::Int(i),
                        other => JsValue::Float(other.as_f64()),
                    },
                    UnaryOp::Typeof => JsValue::Str(v.type_of().to_string()),
                })
            }
            Expr::Binary { op, left, right } => {
                // Short-circuit logical ops
                if matches!(op, BinOp::And) {
                    let l = self.eval_expr(left)?;
                    return if !l.is_truthy() { Ok(l) } else { self.eval_expr(right) };
                }
                if matches!(op, BinOp::Or) {
                    let l = self.eval_expr(left)?;
                    return if l.is_truthy() { Ok(l) } else { self.eval_expr(right) };
                }
                let l = self.eval_expr(left)?;
                let r = self.eval_expr(right)?;
                Ok(eval_binary(*op, l, r))
            }
            Expr::Ternary { cond, then_e, else_e } => {
                if self.eval_expr(cond)?.is_truthy() {
                    self.eval_expr(then_e)
                } else {
                    self.eval_expr(else_e)
                }
            }
            Expr::Assign { target, op, value } => {
                let rhs = self.eval_expr(value)?;
                match target {
                    AssignTarget::Ident(name) => {
                        let new_val = apply_assign_op(*op, self.get_var(name), rhs);
                        self.set_var(name, new_val.clone());
                        Ok(new_val)
                    }
                    AssignTarget::Member { obj, prop } => {
                        let Expr::Ident(obj_name) = obj.as_ref() else {
                            return Err("Member assignment requires identifier base".to_string());
                        };
                        let mut container = self.get_var(obj_name);
                        if let JsValue::Object(ref mut map) = container {
                            let cur = map.get(prop).cloned().unwrap_or(JsValue::Undefined);
                            let new_val = apply_assign_op(*op, cur, rhs);
                            map.insert(prop.clone(), new_val.clone());
                            self.set_var(obj_name, container);
                            Ok(new_val)
                        } else {
                            Err("Cannot assign property on non-object".to_string())
                        }
                    }
                    AssignTarget::Index { obj, index } => {
                        let Expr::Ident(obj_name) = obj.as_ref() else {
                            return Err("Index assignment requires identifier base".to_string());
                        };
                        let idx = self.eval_expr(index)?;
                        let mut container = self.get_var(obj_name);
                        match (&mut container, idx) {
                            (JsValue::Array(arr), JsValue::Int(i)) if i >= 0 => {
                                let i = i as usize;
                                if i >= arr.len() {
                                    arr.resize(i + 1, JsValue::Undefined);
                                }
                                let new_val = apply_assign_op(*op, arr[i].clone(), rhs);
                                arr[i] = new_val.clone();
                                self.set_var(obj_name, container);
                                Ok(new_val)
                            }
                            (JsValue::Object(map), key) => {
                                let k = key.to_js_string();
                                let cur = map.get(&k).cloned().unwrap_or(JsValue::Undefined);
                                let new_val = apply_assign_op(*op, cur, rhs);
                                map.insert(k, new_val.clone());
                                self.set_var(obj_name, container);
                                Ok(new_val)
                            }
                            _ => Err("Invalid index assignment".to_string()),
                        }
                    }
                }
            }
            Expr::PostInc { target, delta } => match target {
                AssignTarget::Ident(name) => {
                    let old = self.get_var(name);
                    let next = match old {
                        JsValue::Int(i) => JsValue::Int(i.wrapping_add(*delta)),
                        ref other => JsValue::Float(other.as_f64() + *delta as f64),
                    };
                    self.set_var(name, next);
                    Ok(old)
                }
                _ => Err("++/-- only supported on identifiers".to_string()),
            },
            Expr::Member { obj, prop } => {
                let base = self.eval_expr(obj)?;
                Ok(get_member(&base, prop))
            }
            Expr::Index { obj, index } => {
                let base = self.eval_expr(obj)?;
                let idx = self.eval_expr(index)?;
                Ok(match (&base, idx) {
                    (JsValue::Array(arr), JsValue::Int(i)) if i >= 0 => {
                        arr.get(i as usize).cloned().unwrap_or(JsValue::Undefined)
                    }
                    (JsValue::Str(s), JsValue::Int(i)) if i >= 0 => {
                        s.chars().nth(i as usize).map(|c| JsValue::Str(c.to_string())).unwrap_or(JsValue::Undefined)
                    }
                    (JsValue::Object(map), key) => {
                        map.get(&key.to_js_string()).cloned().unwrap_or(JsValue::Undefined)
                    }
                    _ => JsValue::Undefined,
                })
            }
            Expr::Call { callee, args } => {
                let mut eval_args = Vec::with_capacity(args.len());
                for a in args {
                    eval_args.push(self.eval_expr(a)?);
                }
                // Method calls on values (arrays, strings, items, blocks)
                if let Expr::Member { obj, prop } = callee.as_ref() {
                    let base = self.eval_expr(obj)?;
                    if let Some(res) = self.call_method(base.clone(), prop, &eval_args)? {
                        return Ok(res);
                    }
                    let member = get_member(&base, prop);
                    return self.call_value(member, eval_args);
                }
                let f = self.eval_expr(callee)?;
                self.call_value(f, eval_args)
            }
        }
    }

    fn call_method(&mut self, base: JsValue, prop: &str, args: &[JsValue]) -> Result<Option<JsValue>, String> {
        match base {
            JsValue::Array(items) => match prop {
                "includes" => {
                    let needle = args.first().cloned().unwrap_or(JsValue::Undefined);
                    Ok(Some(JsValue::Bool(items.contains(&needle))))
                }
                "join" => {
                    let sep = args.first().map(|v| v.to_js_string()).unwrap_or_else(|| ",".to_string());
                    Ok(Some(JsValue::Str(
                        items.iter().map(|v| v.to_js_string()).collect::<Vec<_>>().join(&sep),
                    )))
                }
                "map" => {
                    let Some(cb) = args.first().cloned() else {
                        return Ok(Some(JsValue::Array(Vec::new())));
                    };
                    let mut out = Vec::with_capacity(items.len());
                    for (idx, it) in items.into_iter().enumerate() {
                        out.push(self.call_value(cb.clone(), vec![it, JsValue::Int(idx as i64)])?);
                    }
                    Ok(Some(JsValue::Array(out)))
                }
                "filter" => {
                    let Some(cb) = args.first().cloned() else {
                        return Ok(Some(JsValue::Array(Vec::new())));
                    };
                    let mut out = Vec::new();
                    for (idx, it) in items.into_iter().enumerate() {
                        if self.call_value(cb.clone(), vec![it.clone(), JsValue::Int(idx as i64)])?.is_truthy() {
                            out.push(it);
                        }
                    }
                    Ok(Some(JsValue::Array(out)))
                }
                "reduce" => {
                    let Some(cb) = args.first().cloned() else {
                        return Ok(Some(JsValue::Undefined));
                    };
                    let mut iter = items.into_iter();
                    let mut acc = match args.get(1) {
                        Some(init) => init.clone(),
                        None => iter.next().unwrap_or(JsValue::Undefined),
                    };
                    for it in iter {
                        acc = self.call_value(cb.clone(), vec![acc, it])?;
                    }
                    Ok(Some(acc))
                }
                "forEach" => {
                    let Some(cb) = args.first().cloned() else {
                        return Ok(Some(JsValue::Undefined));
                    };
                    for (idx, it) in items.into_iter().enumerate() {
                        self.call_value(cb.clone(), vec![it, JsValue::Int(idx as i64)])?;
                    }
                    Ok(Some(JsValue::Undefined))
                }
                "some" => {
                    let Some(cb) = args.first().cloned() else {
                        return Ok(Some(JsValue::Bool(false)));
                    };
                    for (idx, it) in items.into_iter().enumerate() {
                        if self.call_value(cb.clone(), vec![it, JsValue::Int(idx as i64)])?.is_truthy() {
                            return Ok(Some(JsValue::Bool(true)));
                        }
                    }
                    Ok(Some(JsValue::Bool(false)))
                }
                "every" => {
                    let Some(cb) = args.first().cloned() else {
                        return Ok(Some(JsValue::Bool(true)));
                    };
                    for (idx, it) in items.into_iter().enumerate() {
                        if !self.call_value(cb.clone(), vec![it, JsValue::Int(idx as i64)])?.is_truthy() {
                            return Ok(Some(JsValue::Bool(false)));
                        }
                    }
                    Ok(Some(JsValue::Bool(true)))
                }
                "find" => {
                    let Some(cb) = args.first().cloned() else {
                        return Ok(Some(JsValue::Undefined));
                    };
                    for (idx, it) in items.into_iter().enumerate() {
                        if self.call_value(cb.clone(), vec![it.clone(), JsValue::Int(idx as i64)])?.is_truthy() {
                            return Ok(Some(it));
                        }
                    }
                    Ok(Some(JsValue::Undefined))
                }
                "indexOf" => {
                    let needle = args.first().cloned().unwrap_or(JsValue::Undefined);
                    let pos = items.iter().position(|x| x == &needle).map(|i| i as i64).unwrap_or(-1);
                    Ok(Some(JsValue::Int(pos)))
                }
                "slice" => {
                    let len = items.len() as i64;
                    let norm = |idx: i64| -> usize {
                        if idx < 0 { (len + idx).max(0) as usize } else { idx.min(len) as usize }
                    };
                    let start = args.first().map(|v| norm(v.as_f64() as i64)).unwrap_or(0);
                    let end = args.get(1).map(|v| norm(v.as_f64() as i64)).unwrap_or(items.len());
                    if start >= end {
                        Ok(Some(JsValue::Array(Vec::new())))
                    } else {
                        Ok(Some(JsValue::Array(items[start..end].to_vec())))
                    }
                }
                "concat" => {
                    let mut out = items;
                    for a in args {
                        match a {
                            JsValue::Array(more) => out.extend(more.iter().cloned()),
                            other => out.push(other.clone()),
                        }
                    }
                    Ok(Some(JsValue::Array(out)))
                }
                "reverse" => {
                    let mut out = items;
                    out.reverse();
                    Ok(Some(JsValue::Array(out)))
                }
                _ => Ok(None),
            },
            JsValue::Str(s) => match prop {
                "toUpperCase" => Ok(Some(JsValue::Str(s.to_uppercase()))),
                "toLowerCase" => Ok(Some(JsValue::Str(s.to_lowercase()))),
                "trim" => Ok(Some(JsValue::Str(s.trim().to_string()))),
                "includes" => {
                    let sub = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                    Ok(Some(JsValue::Bool(s.contains(&sub))))
                }
                "startsWith" => {
                    let sub = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                    Ok(Some(JsValue::Bool(s.starts_with(&sub))))
                }
                "endsWith" => {
                    let sub = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                    Ok(Some(JsValue::Bool(s.ends_with(&sub))))
                }
                "split" => {
                    let Some(sep) = args.first().map(|v| v.to_js_string()) else {
                        return Ok(Some(JsValue::Array(vec![JsValue::Str(s)])));
                    };
                    if sep.is_empty() {
                        Ok(Some(JsValue::Array(s.chars().map(|c| JsValue::Str(c.to_string())).collect())))
                    } else {
                        Ok(Some(JsValue::Array(s.split(&sep).map(|p| JsValue::Str(p.to_string())).collect())))
                    }
                }
                "indexOf" => {
                    let sub = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                    let pos = s.find(&sub).map(|b| s[..b].chars().count() as i64).unwrap_or(-1);
                    Ok(Some(JsValue::Int(pos)))
                }
                "replace" => {
                    let pat = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                    let rep = args.get(1).map(|v| v.to_js_string()).unwrap_or_default();
                    Ok(Some(JsValue::Str(s.replacen(&pat, &rep, 1))))
                }
                "slice" | "substring" => {
                    let chars: Vec<char> = s.chars().collect();
                    let len = chars.len() as i64;
                    let norm = |idx: i64| -> usize {
                        if prop == "slice" && idx < 0 {
                            (len + idx).max(0) as usize
                        } else {
                            idx.clamp(0, len) as usize
                        }
                    };
                    let start = args.first().map(|v| norm(v.as_f64() as i64)).unwrap_or(0);
                    let end = args.get(1).map(|v| norm(v.as_f64() as i64)).unwrap_or(chars.len());
                    let (a, b) = if prop == "substring" && start > end {
                        (end, start)
                    } else {
                        (start, end)
                    };
                    if a >= b {
                        Ok(Some(JsValue::Str(String::new())))
                    } else {
                        Ok(Some(JsValue::Str(chars[a..b].iter().collect())))
                    }
                }
                _ => Ok(None),
            },
            JsValue::Object(ref map) if map.contains_key("__item_id") => match prop {
                "id" => Ok(Some(map.get("__item_id").cloned().unwrap_or(JsValue::Str(String::new())))),
                "stacksize" => Ok(Some(map.get("count").cloned().unwrap_or(JsValue::Int(1)))),
                "maxStackSize" => Ok(Some(map.get("maxStackSize").cloned().unwrap_or(JsValue::Int(64)))),
                "stackable" | "isStackable" => {
                    let max = map.get("maxStackSize").map(|v| v.as_f64()).unwrap_or(64.0);
                    Ok(Some(JsValue::Bool(max > 1.0)))
                }
                "isDamageable" => Ok(Some(map.get("damageable").cloned().unwrap_or(JsValue::Bool(false)))),
                "mod" => {
                    let id = map.get("__item_id").map(|v| v.to_js_string()).unwrap_or_default();
                    let ns = id.split_once(':').map(|(n, _)| n).unwrap_or("minecraft");
                    Ok(Some(JsValue::Str(ns.to_string())))
                }
                "block" => {
                    let mut blk = BTreeMap::new();
                    blk.insert("__block_id".to_string(), map.get("__item_id").cloned().unwrap_or(JsValue::Str(String::new())));
                    blk.insert("plantable".to_string(), map.get("plantable").cloned().unwrap_or(JsValue::Bool(false)));
                    blk.insert("stepSound".to_string(), map.get("stepSound").cloned().unwrap_or(JsValue::Str("stone".to_string())));
                    Ok(Some(JsValue::Object(blk)))
                }
                _ => Ok(None),
            },
            JsValue::Object(ref map) if map.contains_key("__block_id") => match prop {
                "id" => Ok(Some(map.get("__block_id").cloned().unwrap_or(JsValue::Str(String::new())))),
                "isPlantable" => Ok(Some(map.get("plantable").cloned().unwrap_or(JsValue::Bool(false)))),
                "stepSound" => Ok(Some(map.get("stepSound").cloned().unwrap_or(JsValue::Str("stone".to_string())))),
                _ => Ok(None),
            },
            _ => Ok(None),
        }
    }

    fn call_value(&mut self, callee: JsValue, args: Vec<JsValue>) -> Result<JsValue, String> {
        self.tick_step()?;
        match callee {
            JsValue::Function(f) => {
                self.scopes.push(BTreeMap::new());
                for (i, param) in f.params.iter().enumerate() {
                    let val = args.get(i).cloned().unwrap_or(JsValue::Undefined);
                    self.define_var(param.clone(), val);
                }
                let res = match f.body {
                    FuncBody::Expr(e) => self.eval_expr(&e),
                    FuncBody::Block(stmts) => match self.eval_stmts(&stmts)? {
                        Flow::None(_) => Ok(JsValue::Undefined),
                        Flow::Return(v) => Ok(v),
                    },
                };
                self.scopes.pop();
                res
            }
            JsValue::NativeFn(name) => Ok(self.call_native(name, &args)),
            other => Err(format!("Value is not callable: {}", other.to_js_string())),
        }
    }

    fn call_native(&mut self, name: &str, args: &[JsValue]) -> JsValue {
        match name {
            "console.log" => {
                let line = args.iter().map(|v| v.to_js_string()).collect::<Vec<_>>().join(" ");
                self.stdout.push(line);
                JsValue::Undefined
            }
            "console.error" | "console.warn" => {
                let line = args.iter().map(|v| v.to_js_string()).collect::<Vec<_>>().join(" ");
                self.stderr.push(line);
                JsValue::Undefined
            }
            "JSON.stringify" => {
                JsValue::Str(args.first().unwrap_or(&JsValue::Undefined).to_json_string())
            }
            "JSON.parse" => {
                let raw = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                parse_json_value(&raw).unwrap_or(JsValue::Undefined)
            }
            "Object.keys" => match args.first() {
                Some(JsValue::Object(map)) => {
                    JsValue::Array(map.keys().map(|k| JsValue::Str(k.clone())).collect())
                }
                _ => JsValue::Array(Vec::new()),
            },
            "Object.values" => match args.first() {
                Some(JsValue::Object(map)) => JsValue::Array(map.values().cloned().collect()),
                _ => JsValue::Array(Vec::new()),
            },
            "Object.entries" => match args.first() {
                Some(JsValue::Object(map)) => JsValue::Array(
                    map.iter()
                        .map(|(k, v)| JsValue::Array(vec![JsValue::Str(k.clone()), v.clone()]))
                        .collect(),
                ),
                _ => JsValue::Array(Vec::new()),
            },
            "Array.isArray" => JsValue::Bool(matches!(args.first(), Some(JsValue::Array(_)))),
            "parseInt" => {
                let raw = args.first().map(|v| v.to_js_string()).unwrap_or_default();
                let s = raw.trim();
                let prefix_len = s
                    .char_indices()
                    .take_while(|(i, c)| c.is_ascii_digit() || (*i == 0 && matches!(c, '+' | '-')))
                    .map(|(i, c)| i + c.len_utf8())
                    .last()
                    .unwrap_or(0);
                s[..prefix_len].parse::<i64>().map(JsValue::Int).unwrap_or(JsValue::Float(f64::NAN))
            }
            "parseFloat" | "Number" => {
                let f = args.first().map(|v| v.as_f64()).unwrap_or(0.0);
                JsValue::Float(f)
            }
            "String" => JsValue::Str(args.first().map(|v| v.to_js_string()).unwrap_or_default()),
            "Boolean" => JsValue::Bool(args.first().is_some_and(|v| v.is_truthy())),
            "Math.abs" => JsValue::Float(args.first().map(|v| v.as_f64().abs()).unwrap_or(f64::NAN)),
            "Math.floor" => JsValue::Int(args.first().map(|v| v.as_f64().floor() as i64).unwrap_or(0)),
            "Math.ceil" => JsValue::Int(args.first().map(|v| v.as_f64().ceil() as i64).unwrap_or(0)),
            "Math.round" => JsValue::Int(args.first().map(|v| v.as_f64().round() as i64).unwrap_or(0)),
            "Math.sqrt" => JsValue::Float(args.first().map(|v| v.as_f64().sqrt()).unwrap_or(f64::NAN)),
            "Math.min" => args
                .iter()
                .map(|v| v.as_f64())
                .reduce(f64::min)
                .map(JsValue::Float)
                .unwrap_or(JsValue::Float(f64::INFINITY)),
            "Math.max" => args
                .iter()
                .map(|v| v.as_f64())
                .reduce(f64::max)
                .map(JsValue::Float)
                .unwrap_or(JsValue::Float(f64::NEG_INFINITY)),
            // IntegratedDynamics operator bindings (`idContext.ops.*`)
            "id.add" => eval_binary(BinOp::Add, args.first().cloned().unwrap_or(JsValue::Int(0)), args.get(1).cloned().unwrap_or(JsValue::Int(0))),
            "id.sub" => eval_binary(BinOp::Sub, args.first().cloned().unwrap_or(JsValue::Int(0)), args.get(1).cloned().unwrap_or(JsValue::Int(0))),
            "id.mul" => eval_binary(BinOp::Mul, args.first().cloned().unwrap_or(JsValue::Int(0)), args.get(1).cloned().unwrap_or(JsValue::Int(0))),
            "id.div" => eval_binary(BinOp::Div, args.first().cloned().unwrap_or(JsValue::Int(0)), args.get(1).cloned().unwrap_or(JsValue::Int(1))),
            "id.mod" => eval_binary(BinOp::Mod, args.first().cloned().unwrap_or(JsValue::Int(0)), args.get(1).cloned().unwrap_or(JsValue::Int(1))),
            "id.eq" => JsValue::Bool(args.first() == args.get(1)),
            "id.ne" => JsValue::Bool(args.first() != args.get(1)),
            "id.lt" => JsValue::Bool(args.first().map(|v| v.as_f64()).unwrap_or(0.0) < args.get(1).map(|v| v.as_f64()).unwrap_or(0.0)),
            "id.lte" => JsValue::Bool(args.first().map(|v| v.as_f64()).unwrap_or(0.0) <= args.get(1).map(|v| v.as_f64()).unwrap_or(0.0)),
            "id.gt" => JsValue::Bool(args.first().map(|v| v.as_f64()).unwrap_or(0.0) > args.get(1).map(|v| v.as_f64()).unwrap_or(0.0)),
            "id.gte" => JsValue::Bool(args.first().map(|v| v.as_f64()).unwrap_or(0.0) >= args.get(1).map(|v| v.as_f64()).unwrap_or(0.0)),
            "id.and" => JsValue::Bool(args.first().is_some_and(|v| v.is_truthy()) && args.get(1).is_some_and(|v| v.is_truthy())),
            "id.or" => JsValue::Bool(args.first().is_some_and(|v| v.is_truthy()) || args.get(1).is_some_and(|v| v.is_truthy())),
            "id.not" => JsValue::Bool(!args.first().is_some_and(|v| v.is_truthy())),
            "id.concat" => JsValue::Str(format!(
                "{}{}",
                args.first().map(|v| v.to_js_string()).unwrap_or_default(),
                args.get(1).map(|v| v.to_js_string()).unwrap_or_default()
            )),
            "id.strlen" => JsValue::Int(args.first().map(|v| v.to_js_string().chars().count() as i64).unwrap_or(0)),
            "id.listlen" => match args.first() {
                Some(JsValue::Array(arr)) => JsValue::Int(arr.len() as i64),
                _ => JsValue::Int(0),
            },
            "id.listcontains" => match (args.first(), args.get(1)) {
                (Some(JsValue::Array(arr)), Some(val)) => JsValue::Bool(arr.contains(val)),
                _ => JsValue::Bool(false),
            },
            "id.itemstackStackable" => match args.first() {
                Some(JsValue::Object(map)) => JsValue::Bool(map.get("maxStackSize").map(|v| v.as_f64()).unwrap_or(64.0) > 1.0),
                _ => JsValue::Bool(false),
            },
            "id.itemstackCount" => match args.first() {
                Some(JsValue::Object(map)) => map.get("count").cloned().unwrap_or(JsValue::Int(0)),
                _ => JsValue::Int(0),
            },
            "id.itemstackMaxStackSize" => match args.first() {
                Some(JsValue::Object(map)) => map.get("maxStackSize").cloned().unwrap_or(JsValue::Int(0)),
                _ => JsValue::Int(0),
            },
            "id.itemstackMod" => match args.first() {
                Some(JsValue::Object(map)) => {
                    let id = map.get("__item_id").map(|v| v.to_js_string()).unwrap_or_default();
                    let ns = id.split_once(':').map(|(n, _)| n).unwrap_or("minecraft");
                    JsValue::Str(ns.to_string())
                }
                _ => JsValue::Str(String::new()),
            },
            "id.itemstackIsDamageable" => match args.first() {
                Some(JsValue::Object(map)) => map.get("damageable").cloned().unwrap_or(JsValue::Bool(false)),
                _ => JsValue::Bool(false),
            },
            _ => JsValue::Undefined,
        }
    }
}

fn get_member(base: &JsValue, prop: &str) -> JsValue {
    match base {
        JsValue::Object(map) => map.get(prop).cloned().unwrap_or(JsValue::Undefined),
        JsValue::Array(arr) if prop == "length" => JsValue::Int(arr.len() as i64),
        JsValue::Str(s) if prop == "length" => JsValue::Int(s.chars().count() as i64),
        _ => JsValue::Undefined,
    }
}

/// Safe, non-executing recursive-descent JSON parser for `JSON.parse`.
fn parse_json_value(src: &str) -> Option<JsValue> {
    struct JsonParser<'a> {
        bytes: &'a [u8],
        src: &'a str,
        pos: usize,
    }
    impl<'a> JsonParser<'a> {
        fn ws(&mut self) {
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
                self.pos += 1;
            }
        }
        fn parse_str(&mut self) -> Option<String> {
            self.ws();
            if self.bytes.get(self.pos) != Some(&b'"') {
                return None;
            }
            self.pos += 1;
            let mut out = String::new();
            while self.pos < self.bytes.len() {
                let b = self.bytes[self.pos];
                if b == b'"' {
                    self.pos += 1;
                    return Some(out);
                }
                if b == b'\\' {
                    self.pos += 1;
                    let esc = *self.bytes.get(self.pos)?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        _ => return None,
                    }
                    continue;
                }
                let ch = self.src[self.pos..].chars().next()?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
            None
        }
        fn parse_val(&mut self, depth: usize) -> Option<JsValue> {
            if depth > 64 {
                return None;
            }
            self.ws();
            let rest = &self.src[self.pos..];
            if rest.starts_with("null") {
                self.pos += 4;
                return Some(JsValue::Null);
            }
            if rest.starts_with("true") {
                self.pos += 4;
                return Some(JsValue::Bool(true));
            }
            if rest.starts_with("false") {
                self.pos += 5;
                return Some(JsValue::Bool(false));
            }
            match self.bytes.get(self.pos)? {
                b'"' => self.parse_str().map(JsValue::Str),
                b'[' => {
                    self.pos += 1;
                    self.ws();
                    let mut arr = Vec::new();
                    if self.bytes.get(self.pos) == Some(&b']') {
                        self.pos += 1;
                        return Some(JsValue::Array(arr));
                    }
                    loop {
                        arr.push(self.parse_val(depth + 1)?);
                        self.ws();
                        match self.bytes.get(self.pos)? {
                            b',' => self.pos += 1,
                            b']' => {
                                self.pos += 1;
                                return Some(JsValue::Array(arr));
                            }
                            _ => return None,
                        }
                    }
                }
                b'{' => {
                    self.pos += 1;
                    self.ws();
                    let mut map = BTreeMap::new();
                    if self.bytes.get(self.pos) == Some(&b'}') {
                        self.pos += 1;
                        return Some(JsValue::Object(map));
                    }
                    loop {
                        let k = self.parse_str()?;
                        self.ws();
                        if self.bytes.get(self.pos) != Some(&b':') {
                            return None;
                        }
                        self.pos += 1;
                        let v = self.parse_val(depth + 1)?;
                        map.insert(k, v);
                        self.ws();
                        match self.bytes.get(self.pos)? {
                            b',' => self.pos += 1,
                            b'}' => {
                                self.pos += 1;
                                return Some(JsValue::Object(map));
                            }
                            _ => return None,
                        }
                    }
                }
                b'-' | b'0'..=b'9' => {
                    let start = self.pos;
                    while self.pos < self.bytes.len()
                        && matches!(self.bytes[self.pos], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                    {
                        self.pos += 1;
                    }
                    let num = &self.src[start..self.pos];
                    if let Ok(i) = num.parse::<i64>() {
                        Some(JsValue::Int(i))
                    } else {
                        num.parse::<f64>().ok().map(JsValue::Float)
                    }
                }
                _ => None,
            }
        }
    }
    let mut p = JsonParser { bytes: src.as_bytes(), src, pos: 0 };
    let val = p.parse_val(0)?;
    p.ws();
    (p.pos == p.bytes.len()).then_some(val)
}

fn apply_assign_op(op: AssignOp, cur: JsValue, rhs: JsValue) -> JsValue {
    match op {
        AssignOp::Set => rhs,
        AssignOp::Add => eval_binary(BinOp::Add, cur, rhs),
        AssignOp::Sub => eval_binary(BinOp::Sub, cur, rhs),
        AssignOp::Mul => eval_binary(BinOp::Mul, cur, rhs),
        AssignOp::Div => eval_binary(BinOp::Div, cur, rhs),
    }
}

fn eval_binary(op: BinOp, l: JsValue, r: JsValue) -> JsValue {
    match op {
        BinOp::Add => {
            if matches!(l, JsValue::Str(_)) || matches!(r, JsValue::Str(_)) {
                JsValue::Str(format!("{}{}", l.to_js_string(), r.to_js_string()))
            } else if let (JsValue::Int(a), JsValue::Int(b)) = (&l, &r) {
                JsValue::Int(a.wrapping_add(*b))
            } else {
                JsValue::Float(l.as_f64() + r.as_f64())
            }
        }
        BinOp::Sub => match (l, r) {
            (JsValue::Int(a), JsValue::Int(b)) => JsValue::Int(a.wrapping_sub(b)),
            (a, b) => JsValue::Float(a.as_f64() - b.as_f64()),
        },
        BinOp::Mul => match (l, r) {
            (JsValue::Int(a), JsValue::Int(b)) => JsValue::Int(a.wrapping_mul(b)),
            (a, b) => JsValue::Float(a.as_f64() * b.as_f64()),
        },
        BinOp::Div => {
            let b = r.as_f64();
            JsValue::Float(l.as_f64() / b)
        }
        BinOp::Mod => match (l, r) {
            (JsValue::Int(a), JsValue::Int(b)) if b != 0 => JsValue::Int(a % b),
            (a, b) => JsValue::Float(a.as_f64() % b.as_f64()),
        },
        BinOp::Eq | BinOp::StrictEq => JsValue::Bool(l == r),
        BinOp::Ne | BinOp::StrictNe => JsValue::Bool(l != r),
        BinOp::Lt => JsValue::Bool(l.as_f64() < r.as_f64()),
        BinOp::Le => JsValue::Bool(l.as_f64() <= r.as_f64()),
        BinOp::Gt => JsValue::Bool(l.as_f64() > r.as_f64()),
        BinOp::Ge => JsValue::Bool(l.as_f64() >= r.as_f64()),
        BinOp::And | BinOp::Or => unreachable!("short-circuited"),
    }
}

/// Evaluates a JavaScript snippet and returns the value of its final expression/statement.
pub fn eval_script(source: &str, statement_limit: usize) -> Result<EvalOutcome, JsError> {
    let toks = lex(source).map_err(|message| JsError { message, stdout: vec![], stderr: vec![] })?;
    let stmts = Parser::new(toks)
        .parse_program()
        .map_err(|message| JsError { message, stdout: vec![], stderr: vec![] })?;
    let mut rt = Runtime::new(statement_limit);
    let flow = rt.eval_stmts(&stmts).map_err(|message| JsError {
        message,
        stdout: rt.stdout.clone(),
        stderr: rt.stderr.clone(),
    })?;
    let value = match flow {
        Flow::None(v) | Flow::Return(v) => v,
    };
    Ok(EvalOutcome {
        value,
        stdout: rt.stdout,
        stderr: rt.stderr,
        steps_used: rt.steps,
    })
}

/// Evaluates a script and reads or invokes a named top-level member (variable or function).
pub fn eval_member(
    source: &str,
    member: &str,
    args: Vec<JsValue>,
    statement_limit: usize,
) -> Result<EvalOutcome, JsError> {
    let toks = lex(source).map_err(|message| JsError { message, stdout: vec![], stderr: vec![] })?;
    let stmts = Parser::new(toks)
        .parse_program()
        .map_err(|message| JsError { message, stdout: vec![], stderr: vec![] })?;
    let mut rt = Runtime::new(statement_limit);
    rt.eval_stmts(&stmts).map_err(|message| JsError {
        message,
        stdout: rt.stdout.clone(),
        stderr: rt.stderr.clone(),
    })?;
    let target = rt.get_var(member);
    if matches!(target, JsValue::Undefined) {
        return Err(JsError {
            message: format!("Member \"{member}\" was not found in script"),
            stdout: rt.stdout,
            stderr: rt.stderr,
        });
    }
    let value = match target {
        JsValue::Function(_) | JsValue::NativeFn(_) => rt.call_value(target, args).map_err(|message| JsError {
            message,
            stdout: rt.stdout.clone(),
            stderr: rt.stderr.clone(),
        })?,
        other => other,
    };
    Ok(EvalOutcome {
        value,
        stdout: rt.stdout,
        stderr: rt.stderr,
        steps_used: rt.steps,
    })
}

/// Executes the built-in smoke script matching upstream `CommandTestScript`.
pub fn run_test_script(statement_limit: usize) -> Result<EvalOutcome, JsError> {
    let src = r#"
function testFunction(a, b, c, d, e, f) {
    console.log('Args: ' + JSON.stringify(a) + JSON.stringify(b) + JSON.stringify(c) + JSON.stringify(d));
    console.log(typeof d);
    console.log(JSON.stringify(e));
    console.log(Object.keys(idContext.ops));
    console.log(idContext.ops.itemstackStackable(e));
    console.log(f.block().isPlantable());
    console.log(f.block().stepSound());
    return 10;
}
"#;
    let args = vec![
        JsValue::Int(10),
        JsValue::Bool(true),
        JsValue::Array(vec![JsValue::Int(10), JsValue::Bool(true)]),
        JsValue::Array(vec![JsValue::Int(1), JsValue::Int(2), JsValue::Int(3)]),
        JsValue::item_stack("minecraft:stone", 1, 64, false, false, "stone"),
        JsValue::item_stack("minecraft:acacia_sapling", 1, 64, false, true, "grass"),
    ];
    eval_member(src, "testFunction", args, statement_limit)
}
