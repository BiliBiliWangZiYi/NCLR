//! What an editor asks about a program: likely mistakes, completion, definitions and its outline.

use super::*;

impl<'a> Lua<'a> {
    // Lint ----------------------------------------------------------------------------------------------

    /// `known` has the globals there are, and "term.write" for what's in them.
    pub(super) fn lint(&mut self, known: &HashSet<String>) {
        let mut found = Vec::new();
        let mut problem = |level, start: usize, len: usize, text| found.push(Problem { level, start, end: start + len, text });
        let written: HashSet<&str> = self.globals.iter().filter(|g| g.2).map(|g| g.0.as_str()).collect();
        let mut told = HashSet::new();
        for (name, at, write) in &self.globals {
            if known.contains(name) || KEYWORDS.contains(&name.as_str()) {
                continue;
            }
            if !write && !written.contains(name.as_str()) {
                let near = nearest(name, known.iter().map(String::as_str).filter(|k| !k.contains('.')).chain(self.locals.iter().map(|l| l.name.as_str())));
                problem(2, *at, name.len(), format!("There's no '{name}'{near}"));
            } else if *write && told.insert(name) {
                problem(3, *at, name.len(), format!("'{name}' is global: other programs see it too. 'local' keeps it here"));
            }
        }
        let tables: HashSet<&str> = known.iter().filter_map(|k| k.split_once('.')).map(|k| k.0).collect();
        for (at, path, write) in &self.paths {
            let Some((table, name)) = path.split_once('.') else { continue };
            let added = self.fields.get(table).is_some_and(|f| f.iter().any(|f| f.name == name));
            if *write || name.contains('.') || added || !tables.contains(table) || written.contains(table) || known.contains(path) {
                continue;
            }
            let near = nearest(name, known.iter().filter_map(|k| k.split_once('.')).filter(|k| k.0 == table).map(|k| k.1));
            problem(2, *at, name.len(), format!("{table} has no '{name}'{near}"));
        }
        for local in self.locals.iter().filter(|l| !l.used && !l.given && !l.name.starts_with('_')) {
            problem(3, local.at, local.name.len(), format!("'{}' is never used", local.name));
        }
        // Code that isn't whole yet has names that aren't used yet.
        if self.problems.iter().any(|p| p.level == 1) {
            found.retain(|p| p.level < 3);
        }
        self.problems.append(&mut found);
        self.problems.sort_by_key(|p| (p.start, p.level));
        self.problems.truncate(MAX_PROBLEMS);
    }

    // Questions about a place ---------------------------------------------------------------------------

    pub(super) fn seen_at(&self, name: &str, at: usize) -> Option<usize> {
        (0..self.locals.len()).rev().find(|&id| {
            let l = &self.locals[id];
            l.name == name && l.from <= at && at <= l.to
        })
    }
    /// Follow what locals stand for: a global's path, or a module and the path inside it, or a local's own path.
    pub(super) fn follow(&self, path: &str) -> (Option<String>, String) {
        let mut path = path.to_string();
        for _ in 0..8 {
            let Some(rest) = path.strip_prefix('#') else { break };
            let (id, inside) = rest.split_once('.').map_or((rest, ""), |(id, inside)| (id, inside));
            let Some(local) = id.parse::<usize>().ok().and_then(|id| self.locals.get(id)) else { break };
            if let Some(module) = &local.module {
                return (Some(module.clone()), inside.into());
            }
            let Some(alias) = &local.alias else { break };
            path = if inside.is_empty() { alias.clone() } else { format!("{alias}.{inside}") };
        }
        (None, path)
    }
    pub(super) fn params_of(&self, path: &str) -> Option<String> {
        if let Some(id) = path.strip_prefix('#').and_then(|p| p.parse::<usize>().ok()) {
            return self.locals.get(id)?.params.clone();
        }
        let (owner, name) = path.rsplit_once('.').unwrap_or(("", path));
        self.fields.get(owner)?.iter().find(|f| f.name == name)?.params.clone()
    }

    /// What could be written at `at`.
    pub(super) fn complete(&self, at: usize) -> Value {
        let nothing = || table([("kind", Value::str("none"))]);
        if self.comments.iter().any(|&(from, to)| from < at && (at < to || at == to && !self.src[from..to].ends_with(b"]"))) {
            return nothing();
        }
        let before = &self.src[..at];
        let from = at - before.iter().rev().take_while(|&&b| is_name(b)).count();
        let n = self.tokens.iter().position(|t| t.kind != Kind::Eof && t.start < at && at <= t.end);
        let mut call = Value::Nil;
        if let Some(c) = self.calls.iter().filter(|c| c.open <= at && at <= c.close && !c.path.is_empty()).max_by_key(|c| c.open) {
            let (module, path) = self.follow(&c.path);
            call = table([
                ("label", Value::str(&self.label(&c.path))),
                ("path", if path.starts_with('#') { Value::Nil } else { Value::str(&path) }),
                ("module", module.as_deref().map_or(Value::Nil, Value::str)),
                ("params", self.params_of(&c.path).or_else(|| self.params_of(&path)).as_deref().map_or(Value::Nil, Value::str)),
                ("arg", Value::from(1 + c.commas.iter().filter(|&&p| p < at).count() as i32)),
            ]);
        }
        if let Some(n) = n
            && self.tokens[n].kind == Kind::Str
        {
            let t = self.tokens[n];
            let closed = at == t.end && t.end - t.start > 1 && self.src[t.end - 1] == self.src[t.start];
            let of = |back: usize| n.checked_sub(back).map(|n| self.tokens[n]).map(|t| self.text(t)).unwrap_or_default();
            if closed {
                return nothing();
            }
            let name = if of(1) == "(" { of(2) } else { of(1) };
            if name == "require" {
                return table([("kind", Value::str("module")), ("prefix", Value::str(&show_all(&self.src[t.start + 1..at]))), ("call", call)]);
            }
            return table([("kind", Value::str("none")), ("call", call)]);
        }
        let prefix = show_all(&self.src[from..at]);
        if prefix.starts_with(|c: char| c.is_ascii_digit()) {
            return nothing();
        }
        // The token before the word.
        let last = self.tokens.iter().rposition(|t| t.kind != Kind::Eof && t.end <= from);
        let word = |back: usize| last.and_then(|l| l.checked_sub(back)).map(|n| self.text(self.tokens[n])).unwrap_or_default();
        if from > 0 && matches!(self.src[from - 1], b'.' | b':') && matches!(word(0).as_str(), "." | ":") {
            let start = from - 1 - self.src[..from - 1].iter().rev().take_while(|&&b| is_name(b) || b == b'.').count();
            let base = show_all(&self.src[start..from - 1]);
            let (first, rest) = base.split_once('.').map_or((base.as_str(), ""), |(f, r)| (f, r));
            if first.is_empty() || first.starts_with(|c: char| c.is_ascii_digit()) {
                return table([("kind", Value::str("none")), ("call", call)]);
            }
            let mut path = self.seen_at(first, start).map_or(first.to_string(), |id| format!("#{id}"));
            if !rest.is_empty() {
                path = format!("{path}.{rest}");
            }
            let (module, followed) = self.follow(&path);
            let mut fields = self.fields.get(&path).cloned().unwrap_or_default();
            if module.is_none() && followed != path {
                fields.extend(self.fields.get(&followed).cloned().unwrap_or_default());
            }
            // The word being written isn't a field yet.
            fields.retain(|f| f.at != from);
            return table([
                ("kind", Value::str("field")),
                ("prefix", Value::str(&prefix)),
                ("path", if followed.starts_with('#') { Value::Nil } else { Value::str(&followed) }),
                ("module", module.as_deref().map_or(Value::Nil, Value::str)),
                ("items", list(fields.iter().map(|f| self.field(f)))),
                ("call", call),
            ]);
        }
        if matches!(word(0).as_str(), "local" | "function" | "for") || word(0) == "," && self.declaring(last) {
            return table([("kind", Value::str("none")), ("call", call)]);
        }
        let mut names = HashSet::new();
        let mut items = Vec::new();
        for l in self.locals.iter().rev().filter(|l| l.from <= from && from <= l.to && l.at != from) {
            if names.insert(l.name.as_str()) {
                items.push(table([("name", Value::str(&l.name)), ("params", l.params.as_deref().map_or(Value::Nil, Value::str))]));
            }
        }
        for f in self.fields.get("").into_iter().flatten().filter(|f| f.at != from) {
            if names.insert(f.name.as_str()) {
                items.push(self.field(f));
            }
        }
        table([("kind", Value::str("name")), ("prefix", Value::str(&prefix)), ("items", list(items)), ("call", call)])
    }
    /// Whether this comma is between the names after `local` or `for`.
    pub(super) fn declaring(&self, comma: Option<usize>) -> bool {
        let Some(mut n) = comma else { return false };
        while n > 0 && (self.tokens[n].kind == Kind::Name || self.text(self.tokens[n]) == ",") {
            n -= 1;
        }
        matches!(self.text(self.tokens[n]).as_str(), "local" | "for")
    }
    pub(super) fn field(&self, f: &Field) -> Value {
        let [line, col] = place(self.src, f.at);
        table([
            ("name", Value::str(&f.name)),
            ("params", f.params.as_deref().map_or(Value::Nil, Value::str)),
            ("line", Value::from(line)),
            ("col", Value::from(col)),
        ])
    }

    /// The name at `at`: where it's defined and everywhere it's used, if it's of this file.
    pub(super) fn name_at(&self, at: usize) -> Value {
        if let Some(m) = self.modules.iter().find(|m| m.start <= at && at <= m.end) {
            return table([("module", Value::str(&m.name))]);
        }
        let Some(t) = self.tokens.iter().find(|t| t.kind == Kind::Name && t.start <= at && at <= t.end) else { return Value::Nil };
        let spot = |at: usize| {
            let [line, col] = place(self.src, at);
            list([Value::from(line), Value::from(col)])
        };
        let name = ("name", Value::str(&self.text(*t)));
        if let Some(&(_, id)) = self.refs.iter().find(|r| r.0 == t.start) {
            let mut uses: Vec<usize> = self.refs.iter().filter(|r| r.1 == id).map(|r| r.0).collect();
            uses.sort_unstable();
            uses.dedup();
            let module = self.locals[id].module.as_deref().map_or(Value::Nil, Value::str);
            return table([name, ("at", spot(self.locals[id].at)), ("uses", list(uses.into_iter().map(spot))), ("module", module)]);
        }
        let path = self.paths.iter().find(|p| p.0 == t.start).map(|p| p.1.clone()).unwrap_or_else(|| self.text(*t));
        let (module, followed) = self.follow(&path);
        if let Some(module) = module {
            return table([name, ("module", Value::str(&module)), ("field", Value::str(&followed))]);
        }
        for path in [path, followed.clone()] {
            let (owner, last) = path.rsplit_once('.').unwrap_or(("", &path));
            if let Some(f) = self.fields.get(owner).and_then(|f| f.iter().find(|f| f.name == last)) {
                return table([name, ("at", spot(f.at))]);
            }
        }
        table([name, ("path", if followed.starts_with('#') { Value::Nil } else { Value::str(&followed) })])
    }

    /// What this file gives to others: what it returns, and the globals it sets.
    pub(super) fn outline(&self) -> Value {
        let mut exports: Vec<Field> = self.result.fields.iter().map(|f| f.0.clone()).collect();
        if let Some(path) = &self.result.path {
            exports.extend(self.fields.get(path).into_iter().flatten().cloned());
        }
        let mut globals = Vec::new();
        for (owner, fields) in &self.fields {
            if !owner.starts_with('#') {
                let dot = if owner.is_empty() { "" } else { "." };
                globals.extend(fields.iter().map(|f| self.field(&Field { name: format!("{owner}{dot}{}", f.name), ..f.clone() })));
            }
        }
        let params = self.result.params.clone().or_else(|| self.params_of(self.result.path.as_deref()?));
        table([
            ("exports", list(exports.iter().map(|f| self.field(f)))),
            ("params", params.as_deref().map_or(Value::Nil, Value::str)),
            ("globals", list(globals)),
        ])
    }
}

/// ": did you mean 'x'?", for the closest one if it's close.
pub(super) fn nearest<'a>(name: &str, all: impl Iterator<Item = &'a str>) -> String {
    let most = match name.len() {
        0..=2 => return String::new(),
        3..=4 => 1,
        _ => 2,
    };
    let best = all.filter(|k| k.len().abs_diff(name.len()) <= most).map(|k| (distance(name.as_bytes(), k.as_bytes()), k)).min();
    best.filter(|b| (1..=most).contains(&b.0)).map_or(String::new(), |b| format!(": did you mean '{}'?", b.1))
}

/// Letters to change, add, take out or swap to get from one word to the other.
pub(super) fn distance(a: &[u8], b: &[u8]) -> usize {
    let mut rows = vec![vec![0; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            rows[i][j] = if i == 0 || j == 0 {
                i + j
            } else {
                let mut d = (rows[i - 1][j] + 1).min(rows[i][j - 1] + 1).min(rows[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]));
                if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                    d = d.min(rows[i - 2][j - 2] + 1);
                }
                d
            };
        }
    }
    rows[a.len()][b.len()]
}
