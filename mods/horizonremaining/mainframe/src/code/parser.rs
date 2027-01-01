//! Lua as what its names stand for, with every error on the way.

use super::*;

// The parser --------------------------------------------------------------------------------------------

/// Something a table has, or a global: its last name, and its parameters if it's a function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Field {
    pub(super) name: String,
    pub(super) params: Option<String>,
    pub(super) at: usize,
}

pub(super) struct Local {
    pub(super) name: String,
    pub(super) at: usize,
    /// Where it can be seen.
    pub(super) from: usize,
    pub(super) to: usize,
    pub(super) used: bool,
    /// A parameter or a loop's: it's fine not to use it.
    pub(super) given: bool,
    pub(super) params: Option<String>,
    /// The same thing as this path.
    pub(super) alias: Option<String>,
    pub(super) module: Option<String>,
}

/// What little is known of an expression. A path is "fs.open" for a global, and "#3.name" for local 3.
#[derive(Default)]
pub(super) struct Expr {
    pub(super) path: Option<String>,
    pub(super) params: Option<String>,
    pub(super) module: Option<String>,
    pub(super) fields: Vec<(Field, Expr)>,
    pub(super) call: bool,
    /// A name, or a field: it can be assigned to.
    pub(super) target: bool,
    /// The text of a string.
    pub(super) text: Option<String>,
}

pub(super) struct Call {
    pub(super) path: String,
    pub(super) open: usize,
    pub(super) close: usize,
    pub(super) commas: Vec<usize>,
}

pub(super) struct Module {
    pub(super) name: String,
    pub(super) start: usize,
    pub(super) end: usize,
}

pub(super) struct Function {
    pub(super) vararg: bool,
    pub(super) loops: usize,
}

pub(super) struct Lua<'a> {
    pub(super) src: &'a [u8],
    pub(super) tokens: Vec<Token>,
    pub(super) comments: Vec<(usize, usize)>,
    pub(super) at: usize,
    pub(super) depth: usize,
    pub(super) problems: Vec<Problem>,
    pub(super) locals: Vec<Local>,
    pub(super) scopes: Vec<Vec<usize>>,
    pub(super) functions: Vec<Function>,
    /// By the start of a name: the local it is.
    pub(super) refs: Vec<(usize, usize)>,
    /// (name, where, whether it's assigned)
    pub(super) globals: Vec<(String, usize, bool)>,
    /// What each path was seen to have.
    pub(super) fields: HashMap<String, Vec<Field>>,
    /// By the start of a name that follows a dot: the whole path, and whether it's assigned.
    pub(super) paths: Vec<(usize, String, bool)>,
    pub(super) calls: Vec<Call>,
    pub(super) modules: Vec<Module>,
    /// Functions with a name, to list.
    pub(super) symbols: Vec<(String, usize)>,
    /// What the file returns.
    pub(super) result: Expr,
}

impl<'a> Lua<'a> {
    pub(super) fn new(src: &'a [u8]) -> Self {
        let mut problems = Vec::new();
        let (tokens, comments) = lex(src, &mut problems);
        let mut lua = Lua {
            src, tokens, comments, at: 0, depth: 0, problems, locals: Vec::new(), scopes: vec![Vec::new()],
            functions: vec![Function { vararg: true, loops: 0 }], refs: Vec::new(), globals: Vec::new(), fields: HashMap::new(),
            paths: Vec::new(), calls: Vec::new(), modules: Vec::new(), symbols: Vec::new(), result: Expr::default(),
        };
        loop {
            lua.block();
            if lua.kind() == Kind::Eof {
                break;
            }
            lua.error(format!("This '{}' closes nothing", lua.word()));
            lua.at += 1;
        }
        lua.close_scope();
        lua
    }

    pub(super) fn token(&self) -> Token {
        self.tokens[self.at.min(self.tokens.len() - 1)]
    }
    pub(super) fn kind(&self) -> Kind {
        self.token().kind
    }
    pub(super) fn text(&self, t: Token) -> String {
        String::from_utf8_lossy(&self.src[t.start..t.end]).into_owned()
    }
    pub(super) fn word(&self) -> String {
        show(&self.src[self.token().start..self.token().end])
    }
    /// Whether the token is this keyword or operator.
    pub(super) fn is(&self, what: &str) -> bool {
        let t = self.token();
        matches!(t.kind, Kind::Keyword | Kind::Op) && &self.src[t.start..t.end] == what.as_bytes()
    }
    pub(super) fn take(&mut self, what: &str) -> bool {
        let is = self.is(what);
        self.at += usize::from(is);
        is
    }
    pub(super) fn next(&mut self) -> Token {
        let t = self.token();
        self.at = (self.at + 1).min(self.tokens.len() - 1);
        t
    }
    pub(super) fn line(&self, at: usize) -> usize {
        1 + self.src[..at].iter().filter(|&&b| b == b'\n').count()
    }
    pub(super) fn same_line(&self, a: usize, b: usize) -> bool {
        !self.src[a.min(b)..a.max(b)].contains(&b'\n')
    }

    pub(super) fn error(&mut self, text: String) {
        let mut t = self.token();
        if t.kind == Kind::Eof && self.at > 0 {
            // The end of the file is a bad place to look at.
            t = self.tokens[self.at.min(self.tokens.len() - 1) - 1];
        }
        self.error_at(t, text);
    }
    pub(super) fn error_at(&mut self, t: Token, text: String) {
        // Only the first one of a line: the rest tends to come from it.
        let known = self.problems.iter().rev().take(20).any(|p| self.same_line(p.start, t.start));
        if !known && self.problems.len() < MAX_PROBLEMS {
            self.problems.push(Problem { level: 1, start: t.start, end: t.end.max(t.start + 1), text });
        }
    }
    /// What's here instead of `wanted`.
    pub(super) fn unexpected(&mut self, wanted: &str) {
        let here = if self.kind() == Kind::Eof { "the file ends".to_string() } else { format!("there's '{}'", self.word()) };
        self.error(format!("Expected {wanted}, but {here}"));
    }
    pub(super) fn expect(&mut self, what: &str) -> bool {
        let took = self.take(what);
        if !took {
            self.unexpected(&format!("'{what}'"));
        }
        took
    }
    pub(super) fn close(&mut self, what: &str, open: Token) {
        if !self.take(what) {
            let (word, line) = (self.text(open), self.line(open.start));
            self.unexpected(&format!("'{what}' to close '{word}' of line {line}"));
        }
    }
    /// After an error: go on at the next line, or where a block ends.
    pub(super) fn recover(&mut self) {
        let from = self.token().start;
        while self.kind() != Kind::Eof && self.same_line(from, self.token().start) && !self.ends_block() && !self.is(";") {
            self.at += 1;
        }
    }

    // Names --------------------------------------------------------------------------------------------

    pub(super) fn open_scope(&mut self) {
        self.scopes.push(Vec::new());
    }
    pub(super) fn close_scope(&mut self) {
        let to = if self.kind() == Kind::Eof { usize::MAX } else { self.token().start };
        for id in self.scopes.pop().unwrap_or_default() {
            self.locals[id].to = to;
        }
    }
    /// A local, seen from the next token on.
    pub(super) fn declare(&mut self, name: Token, given: bool) -> usize {
        let id = self.locals.len();
        let text = self.text(name);
        let from = self.tokens[self.at.saturating_sub(1)].end;
        self.locals.push(Local { name: text, at: name.start, from, to: usize::MAX, used: false, given, params: None, alias: None, module: None });
        if self.scopes.is_empty() {
            self.scopes.push(Vec::new());
        }
        self.scopes.last_mut().unwrap().push(id);
        self.refs.push((name.start, id));
        id
    }
    pub(super) fn find(&self, name: &str) -> Option<usize> {
        self.scopes.iter().rev().flat_map(|s| s.iter().rev()).copied().find(|&id| self.locals[id].name == name)
    }
    /// The path of a name used here.
    pub(super) fn resolve(&mut self, t: Token) -> String {
        let name = self.text(t);
        if let Some(id) = self.find(&name) {
            self.refs.push((t.start, id));
            return format!("#{id}");
        }
        self.globals.push((name.clone(), t.start, false));
        name
    }
    pub(super) fn read(&mut self, path: &str) {
        if let Some(id) = path.strip_prefix('#').and_then(|p| p.split('.').next()?.parse::<usize>().ok()) {
            self.locals[id].used = true;
        }
    }
    pub(super) fn add_field(&mut self, owner: &str, field: Field) {
        let all = self.fields.entry(owner.to_string()).or_default();
        match all.iter_mut().find(|f| f.name == field.name) {
            Some(known) => known.params = known.params.take().or(field.params),
            None => all.push(field),
        }
    }
    /// `path` was given this value.
    pub(super) fn assign(&mut self, path: &str, at: usize, value: Expr) {
        if let Some((owner, name)) = path.rsplit_once('.') {
            self.add_field(owner, Field { name: name.into(), params: value.params.clone(), at });
        } else if let Some(id) = path.strip_prefix('#').and_then(|p| p.parse::<usize>().ok()) {
            let local = &mut self.locals[id];
            local.params = local.params.take().or(value.params);
            local.module = local.module.take().or(value.module);
            local.alias = local.alias.take().or(value.path.filter(|p| !value.call && p != path));
        } else {
            self.add_field("", Field { name: path.into(), params: value.params, at });
        }
        for (field, inner) in value.fields {
            let (inside, at) = (format!("{path}.{}", field.name), field.at);
            self.add_field(path, field);
            if !inner.fields.is_empty() {
                self.assign(&inside, at, inner);
            }
        }
    }

    // Statements ---------------------------------------------------------------------------------------

    pub(super) fn ends_block(&self) -> bool {
        self.kind() == Kind::Eof || ["end", "else", "elseif", "until"].iter().any(|k| self.is(k))
    }
    pub(super) fn block(&mut self) {
        while !self.ends_block() {
            let before = self.at;
            let last = self.is("return") || self.is("break");
            self.statement();
            self.take(";");
            if last && !self.ends_block() {
                let word = self.text(self.tokens[before]);
                self.error(format!("Nothing can follow '{word}' in its block"));
            }
            if self.at == before {
                self.unexpected("a statement");
                self.at += 1;
                self.recover();
            }
        }
    }
    pub(super) fn scoped_block(&mut self) {
        self.open_scope();
        self.block();
        self.close_scope();
    }
    pub(super) fn deeper(&mut self) -> bool {
        if self.depth >= MAX_DEPTH {
            self.error("This is nested too deeply".into());
            self.at = self.tokens.len() - 1;
            return false;
        }
        self.depth += 1;
        true
    }

    pub(super) fn statement(&mut self) {
        if !self.deeper() {
            return;
        }
        let open = self.token();
        if open.kind == Kind::Keyword {
            match self.text(open).as_str() {
                "if" => {
                    self.at += 1;
                    self.expr();
                    self.condition_end("then");
                    self.scoped_block();
                    loop {
                        if self.take("elseif") {
                            self.expr();
                            self.condition_end("then");
                            self.scoped_block();
                        } else if self.take("else") {
                            self.scoped_block();
                            break;
                        } else {
                            break;
                        }
                    }
                    self.close("end", open);
                }
                "while" => {
                    self.at += 1;
                    self.expr();
                    self.condition_end("do");
                    self.looped(|p| p.scoped_block());
                    self.close("end", open);
                }
                "do" => {
                    self.at += 1;
                    self.scoped_block();
                    self.close("end", open);
                }
                "for" => self.for_loop(open),
                "repeat" => {
                    self.at += 1;
                    self.open_scope();
                    self.looped(|p| p.block());
                    let closed = self.is("until");
                    self.close("until", open);
                    if closed {
                        self.expr();
                    }
                    self.close_scope();
                }
                "function" => self.function_statement(open),
                "local" => self.local(),
                "return" => {
                    self.at += 1;
                    if !self.ends_block() && !self.is(";") {
                        let first = self.expr_list().into_iter().next().unwrap_or_default();
                        if self.functions.len() == 1 {
                            self.result = first;
                        }
                    }
                }
                "break" => {
                    if self.functions.last().is_none_or(|f| f.loops == 0) {
                        self.error("There's no loop here to break".into());
                    }
                    self.at += 1;
                }
                _ => {}
            }
        } else if !self.is(";") {
            self.expr_statement();
        }
        self.depth -= 1;
    }
    pub(super) fn looped(&mut self, f: impl FnOnce(&mut Self)) {
        self.functions.last_mut().unwrap().loops += 1;
        f(self);
        self.functions.last_mut().unwrap().loops -= 1;
    }
    /// The `then` or `do` after a condition.
    pub(super) fn condition_end(&mut self, word: &str) {
        if self.is("=") {
            self.error("= gives a value: == compares".into());
            self.at += 1;
            self.expr();
            self.take(word);
        } else {
            self.expect(word);
        }
    }

    pub(super) fn name(&mut self) -> Option<Token> {
        if self.kind() == Kind::Name {
            return Some(self.next());
        }
        self.unexpected("a name");
        None
    }

    pub(super) fn for_loop(&mut self, open: Token) {
        self.at += 1;
        let mut names: Vec<Token> = self.name().into_iter().collect();
        if self.take("=") {
            self.expr();
            if self.expect(",") {
                self.expr();
            }
            if self.take(",") {
                self.expr();
            }
        } else {
            while self.take(",") {
                names.extend(self.name());
            }
            if self.take("in") {
                self.expr_list();
            } else {
                self.unexpected(if names.len() == 1 { "'=' or 'in'" } else { "'in'" });
                self.recover();
            }
        }
        self.expect("do");
        self.open_scope();
        for name in names {
            self.declare(name, true);
        }
        self.looped(|p| p.scoped_block());
        self.close_scope();
        self.close("end", open);
    }

    pub(super) fn function_statement(&mut self, open: Token) {
        self.at += 1;
        let Some(first) = self.name() else {
            self.body(open, false);
            return;
        };
        let mut path = self.resolve(first);
        let (mut label, mut last, mut method) = (self.text(first), first, false);
        let mut dotted = false;
        while !method && (self.is(".") || self.is(":")) {
            method = self.next().end - 1 == self.tokens[self.at - 1].start && self.src[self.tokens[self.at - 1].start] == b':';
            self.read(&path.clone());
            let Some(name) = self.name() else { break };
            let text = self.text(name);
            path = format!("{path}.{text}");
            label = format!("{label}{}{text}", if method { ":" } else { "." });
            self.paths.push((name.start, path.clone(), true));
            (last, dotted) = (name, true);
        }
        if !dotted && !path.starts_with('#') {
            self.globals.last_mut().unwrap().2 = true;
        }
        self.symbols.push((label, last.start));
        let params = self.body(open, method);
        self.assign(&path, last.start, Expr { params: Some(params), ..Expr::default() });
    }

    pub(super) fn local(&mut self) {
        self.at += 1;
        if self.is("function") {
            let open = self.next();
            let Some(name) = self.name() else {
                self.body(open, false);
                return;
            };
            let id = self.declare(name, false);
            let text = self.text(name);
            self.symbols.push((text, name.start));
            let params = self.body(open, false);
            self.locals[id].params = Some(params);
            return;
        }
        let mut names: Vec<Token> = self.name().into_iter().collect();
        while !names.is_empty() && self.take(",") {
            names.extend(self.name());
        }
        let values = if self.take("=") {
            self.expr_list()
        } else {
            // `local x 5`: two statements to Lua, and neither right.
            let last = self.tokens[self.at.saturating_sub(1)];
            if matches!(self.kind(), Kind::Number | Kind::Str) && self.same_line(last.start, self.token().start) {
                self.unexpected("'='");
                self.recover();
            }
            Vec::new()
        };
        let mut values = values.into_iter();
        for name in names {
            let id = self.declare(name, false);
            if let Some(value) = values.next() {
                if value.params.is_some() {
                    let text = self.text(name);
                    self.symbols.push((text, name.start));
                }
                self.assign(&format!("#{id}"), name.start, value);
            }
        }
    }

    pub(super) fn expr_statement(&mut self) {
        let first = self.token();
        if first.kind != Kind::Name && !self.is("(") {
            return;
        }
        let globals = self.globals.len();
        let before = self.at;
        let expr = self.suffixed();
        if !self.is("=") && !self.is(",") {
            if !expr.call {
                let text = if self.is("==") {
                    "== compares: = gives a value".into()
                } else if self.kind() == Kind::Name && self.at == before + 1 && self.same_line(first.start, self.token().start) {
                    format!("'{}' isn't a word Lua knows here", self.text(first))
                } else {
                    "This does nothing: expected a call or '='".into()
                };
                self.error_at(first, text);
                self.recover();
            }
            return;
        }
        let mut targets = Vec::new();
        self.target(first, expr, globals, &mut targets);
        while self.take(",") {
            let (t, globals) = (self.token(), self.globals.len());
            if t.kind != Kind::Name && !self.is("(") {
                self.unexpected("a name");
                break;
            }
            let expr = self.suffixed();
            self.target(t, expr, globals, &mut targets);
        }
        if !self.expect("=") {
            self.recover();
            return;
        }
        let mut values = self.expr_list().into_iter();
        for (path, at) in targets {
            let value = values.next();
            if let Some(path) = path {
                if value.as_ref().is_some_and(|v| v.params.is_some()) {
                    let label = self.label(&path);
                    self.symbols.push((label, at));
                }
                self.assign(&path, at, value.unwrap_or_default());
            }
        }
    }
    pub(super) fn target(&mut self, t: Token, expr: Expr, globals: usize, targets: &mut Vec<(Option<String>, usize)>) {
        if !expr.target {
            self.error_at(t, "This can't be given a value".into());
        }
        let Some(path) = expr.path else {
            targets.push((None, t.start));
            return;
        };
        let last = self.tokens[self.at - 1];
        if !path.contains('.') && last.start == t.start {
            if let Some(global) = self.globals.get_mut(globals) {
                global.2 = true;
            }
        } else {
            self.read(&path);
            if let Some(p) = self.paths.iter_mut().rev().find(|p| p.0 == last.start) {
                p.2 = true;
            }
        }
        targets.push((Some(path), last.start));
    }
    /// A path as it's written.
    pub(super) fn label(&self, path: &str) -> String {
        let Some(rest) = path.strip_prefix('#') else { return path.into() };
        let (id, rest) = rest.split_once('.').map_or((rest, String::new()), |(id, r)| (id, format!(".{r}")));
        id.parse::<usize>().ok().and_then(|id| self.locals.get(id)).map_or(String::new(), |l| l.name.clone()) + &rest
    }

    // Expressions ---------------------------------------------------------------------------------------

    pub(super) fn expr_list(&mut self) -> Vec<Expr> {
        let mut all = vec![self.expr()];
        while self.take(",") {
            all.push(self.expr());
        }
        all
    }
    pub(super) fn expr(&mut self) -> Expr {
        let e = self.binary(0);
        if let Some(path) = &e.path {
            self.read(&path.clone());
        }
        e
    }
    pub(super) fn binary(&mut self, limit: u8) -> Expr {
        if !self.deeper() {
            return Expr::default();
        }
        let mut left = if self.is("not") || self.is("#") || self.is("-") {
            self.at += 1;
            let e = self.binary(8);
            if let Some(path) = e.path {
                self.read(&path);
            }
            Expr::default()
        } else {
            self.simple()
        };
        loop {
            let t = self.token();
            if !matches!(t.kind, Kind::Op | Kind::Keyword) {
                break;
            }
            let (l, r) = match &self.src[t.start..t.end] {
                b"or" => (1, 1),
                b"and" => (2, 2),
                b"<" | b">" | b"<=" | b">=" | b"~=" | b"==" | b"!=" => (3, 3),
                b".." => (5, 4),
                b"+" | b"-" => (6, 6),
                b"*" | b"/" | b"%" => (7, 7),
                b"^" => (10, 9),
                b"&&" | b"||" => (1, 1),
                _ => break,
            };
            if l <= limit {
                break;
            }
            self.at += 1;
            let right = self.binary(r);
            for path in [left.path.take(), right.path].into_iter().flatten() {
                self.read(&path);
            }
            // `x or {}`: likely still what the left one is; its fields are all that's known.
            left = Expr { fields: left.fields, ..Expr::default() };
        }
        self.depth -= 1;
        left
    }
    pub(super) fn simple(&mut self) -> Expr {
        let t = self.token();
        match t.kind {
            Kind::Number => {
                self.at += 1;
                return Expr::default();
            }
            Kind::Str => {
                self.at += 1;
                let text = &self.src[t.start..t.end];
                let text = if text.starts_with(b"[") { None } else { Some(show_all(&text[1..text.len().max(2) - 1])) };
                return Expr { text, ..Expr::default() };
            }
            Kind::Name => return self.suffixed(),
            _ => {}
        }
        if self.is("(") {
            return self.suffixed();
        } else if self.is("{") {
            return self.table();
        } else if self.is("function") {
            self.at += 1;
            let params = self.body(t, false);
            return Expr { params: Some(params), ..Expr::default() };
        } else if self.is("nil") || self.is("true") || self.is("false") {
            self.at += 1;
        } else if self.is("...") {
            if self.functions.last().is_none_or(|f| !f.vararg) {
                self.error("'...' is only for functions that take it".into());
            }
            self.at += 1;
        } else {
            self.unexpected("a value");
        }
        Expr::default()
    }

    pub(super) fn suffixed(&mut self) -> Expr {
        let t = self.token();
        let mut e = if self.take("(") {
            let inner = self.expr();
            self.close(")", t);
            Expr { fields: inner.fields, ..Expr::default() }
        } else {
            self.at += 1;
            Expr { path: Some(self.resolve(t)), target: true, ..Expr::default() }
        };
        loop {
            if self.is(".") || self.is(":") {
                let method = self.is(":");
                let dot = self.next();
                if let Some(path) = &e.path {
                    self.read(&path.clone());
                }
                // A name on the next line is another statement's: this one is still being written.
                if self.kind() != Kind::Name || !self.same_line(dot.start, self.token().start) {
                    self.error_at(dot, "Expected a name after this".into());
                    return Expr { call: true, target: true, ..Expr::default() };
                }
                let name = self.next();
                let path = e.path.map(|p| format!("{p}.{}", self.text(name)));
                if let Some(path) = &path {
                    self.paths.push((name.start, path.clone(), false));
                }
                e = Expr { path, target: true, ..Expr::default() };
                if method {
                    if !self.is("(") && !self.is("{") && self.kind() != Kind::Str {
                        self.error_at(name, "A method must be called: expected '('".into());
                        return Expr { call: true, ..Expr::default() };
                    }
                    e = self.arguments(e);
                }
            } else if self.is("[") {
                let open = self.next();
                if let Some(path) = &e.path {
                    self.read(&path.clone());
                }
                self.expr();
                self.close("]", open);
                e = Expr { target: true, ..Expr::default() };
            } else if self.is("(") || self.is("{") || self.kind() == Kind::Str {
                let last = self.tokens[self.at - 1];
                if self.is("(") && !self.same_line(last.start, self.token().start) {
                    self.error("Lua can't tell if this calls the line above: end that one with ';'".into());
                }
                e = self.arguments(e);
            } else {
                return e;
            }
        }
    }

    pub(super) fn arguments(&mut self, of: Expr) -> Expr {
        let open = self.token();
        let path = of.path.unwrap_or_default();
        self.read(&path);
        let mut commas = Vec::new();
        let first;
        if self.kind() == Kind::Str {
            first = Some((open, self.simple()));
        } else if self.is("{") {
            self.table();
            first = None;
        } else {
            self.at += 1;
            let mut args = Vec::new();
            if !self.is(")") {
                loop {
                    let t = self.token();
                    args.push((t, self.expr()));
                    if !self.is(",") {
                        break;
                    }
                    commas.push(self.next().start);
                }
            }
            let close = if self.is(")") { self.token().start } else { self.line_end(self.tokens[self.at.saturating_sub(1)].end) };
            self.calls.push(Call { path: path.clone(), open: open.end, close, commas });
            self.close(")", open);
            first = args.into_iter().next();
        }
        let mut module = None;
        if path == "require"
            && let Some((t, Expr { text: Some(name), .. })) = first
        {
            self.modules.push(Module { name: name.clone(), start: t.start, end: t.end });
            module = Some(name);
        }
        Expr { module, call: true, ..Expr::default() }
    }
    pub(super) fn line_end(&self, at: usize) -> usize {
        self.src[at..].iter().position(|&b| b == b'\n').map_or(self.src.len(), |n| at + n)
    }

    pub(super) fn table(&mut self) -> Expr {
        let open = self.next();
        let mut fields = Vec::new();
        while !self.is("}") && self.kind() != Kind::Eof {
            let before = self.at;
            let named = self.kind() == Kind::Name && self.tokens.get(self.at + 1).is_some_and(|t| &self.src[t.start..t.end] == b"=");
            if named {
                let name = self.next();
                self.at += 1;
                let value = self.expr();
                fields.push((Field { name: self.text(name), params: value.params.clone(), at: name.start }, value));
            } else if self.is("[") {
                let open = self.next();
                self.expr();
                self.close("]", open);
                self.expect("=");
                self.expr();
            } else {
                self.expr();
            }
            if !self.take(",") && !self.take(";") {
                break;
            }
            if self.at == before {
                break;
            }
        }
        self.close("}", open);
        Expr { fields, ..Expr::default() }
    }

    /// A function from its parameters on: what they are.
    pub(super) fn body(&mut self, open: Token, method: bool) -> String {
        self.open_scope();
        self.functions.push(Function { vararg: false, loops: 0 });
        let mut params = Vec::new();
        if self.expect("(") {
            if method {
                // `self` comes without being written.
                let at = self.tokens[self.at - 1];
                let id = self.declare(at, true);
                self.locals[id].name = "self".into();
                self.refs.pop();
            }
            let paren = self.tokens[self.at - 1];
            if !self.is(")") {
                loop {
                    if self.take("...") {
                        self.functions.last_mut().unwrap().vararg = true;
                        params.push("...".to_string());
                        break;
                    }
                    let Some(name) = self.name() else { break };
                    self.declare(name, true);
                    params.push(self.text(name));
                    if !self.take(",") {
                        break;
                    }
                }
            }
            self.close(")", paren);
        }
        self.scoped_block();
        self.functions.pop();
        self.close_scope();
        self.close("end", open);
        params.join(", ")
    }
}
