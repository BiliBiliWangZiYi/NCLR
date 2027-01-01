//! Polytone expression rewriter for Horizon compatibility.
//!
//! - Parses `assets/<ns>/polytone/global_expressions/<path>.json` and expands `g.value('...')`
//!   references (supporting both `<ns>_<path>` and `<ns>:<path>` keys, with cycle detection).
//! - Rewrites Polytone expression methods that Horizon's built-in `FrameHost` or `ParticleHost`
//!   does not expose yet into Horizon-compatible equivalents.

use crate::json::Json;
use crate::target::is_ignored;
use std::collections::{BTreeMap, BTreeSet};

/// A single global expression entry (`polytone/global_expressions/<path>.json`).
#[derive(Clone, Debug)]
pub struct GlobalExpr {
    pub expression: String,
    pub default_value: f64,
}

/// Collection of parsed `global_expressions`, indexed by both `<ns>_<path>` and `<ns>:<path>`.
#[derive(Clone, Debug, Default)]
pub struct GlobalExpressions {
    entries: BTreeMap<String, GlobalExpr>,
}

impl GlobalExpressions {
    /// Registers a global expression from `assets/<ns>/polytone/global_expressions/<path>.json`.
    pub fn insert_from_path(&mut self, relative: &str, json: &Json) {
        if is_ignored(json) {
            return;
        }
        let Some(rest) = relative.strip_prefix("assets/") else {
            return;
        };
        let Some((ns, after_ns)) = rest.split_once('/') else {
            return;
        };
        let Some(sub) = after_ns.strip_prefix("polytone/global_expressions/") else {
            return;
        };
        let Some(stem) = sub.strip_suffix(".json") else {
            return;
        };
        let expression = match json.get("expression") {
            Some(Json::String(s)) => s.clone(),
            Some(Json::Number(n)) => n.to_string(),
            Some(Json::Bool(b)) => if *b { "1" } else { "0" }.to_owned(),
            _ => return,
        };
        let default_value = json
            .get("default_value")
            .and_then(Json::as_f64)
            .unwrap_or(0.0);
        let entry = GlobalExpr {
            expression,
            default_value,
        };
        // Polytone references global expressions as `<ns>_<path>` (slashes replaced by `_`)
        // or `<ns>:<path>`.
        let flat_stem = stem.replace('/', "_");
        let under_key = format!("{ns}_{flat_stem}");
        let colon_key = format!("{ns}:{stem}");
        self.entries.insert(under_key, entry.clone());
        self.entries.insert(colon_key, entry);
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Resolves `key` into a self-contained expression with nested `g.value(...)` expanded.
    ///
    /// Note: Horizon's expression language supports statement sequences (`a = 1; b = 2; a + b`)
    /// only at top-level or inside `if` blocks, not inside parenthesized sub-expressions.
    /// When a global expression uses local statements (like `d = ...; expr`), we inline those
    /// statements into the enclosing program prefix or fold single-expression globals directly.
    fn resolve_entry(&self, key: &str, visiting: &mut BTreeSet<String>) -> Option<String> {
        let entry = self.entries.get(key)?;
        if !visiting.insert(key.to_owned()) {
            return Some(format!("{}", entry.default_value));
        }
        let expanded = expand_g_values(&entry.expression, self, visiting);
        visiting.remove(key);
        Some(expanded)
    }
}

/// Rewrites a frame-level expression (`post_shaders`, `post_chains`, `shader_modifiers`,
/// `biome_modifiers`, `dimension_modifiers`) for Horizon's `FrameHost`.
///
/// Returns `Some(rewritten)` only when the expression actually changed.
pub fn rewrite_frame_expr(src: &str, globals: &GlobalExpressions) -> Option<String> {
    let mut visiting = BTreeSet::new();
    let expanded = if src.contains("g.value") || src.contains("global.value") {
        expand_g_values(src, globals, &mut visiting)
    } else {
        src.to_owned()
    };
    let adapted = adapt_frame_methods(&expanded);
    (adapted != src).then_some(adapted)
}

/// Rewrites a particle / block / entity emitter expression for Horizon's `ParticleHost`.
///
/// Returns `Some(rewritten)` only when the expression actually changed.
pub fn rewrite_particle_expr(src: &str, globals: &GlobalExpressions) -> Option<String> {
    let mut visiting = BTreeSet::new();
    let expanded = if src.contains("g.value") || src.contains("global.value") {
        expand_g_values(src, globals, &mut visiting)
    } else {
        src.to_owned()
    };
    let adapted = adapt_particle_methods(&expanded);
    (adapted != src).then_some(adapted)
}

/// Expands `g.value('key')` / `global.value('key')` calls.
///
/// If a referenced global expression contains `;`-separated local variable assignments
/// (e.g. `d = mod(...); (2 * d + ...)`), those assignments are hoisted as uniquely prefixed
/// local statements at the front of the resulting program, and the call site is replaced
/// with the final value variable! That produces 100% valid Horizon expression syntax even
/// when `g.value(...)` is used inside a complex arithmetic or boolean expression.
fn expand_g_values(
    src: &str,
    globals: &GlobalExpressions,
    visiting: &mut BTreeSet<String>,
) -> String {
    let mut hoisted: Vec<String> = Vec::new();
    let mut hoisted_keys: BTreeMap<String, String> = BTreeMap::new();
    let mut body = String::with_capacity(src.len());
    let bytes = src.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        // Skip string literals verbatim so we never touch strings.
        if bytes[i] == b'\'' || bytes[i] == b'"' {
            let quote = bytes[i];
            body.push(quote as char);
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                body.push(c as char);
                i += 1;
                if c == b'\\' && i < bytes.len() {
                    body.push(bytes[i] as char);
                    i += 1;
                } else if c == quote {
                    break;
                }
            }
            continue;
        }

        if let Some((call_end, key)) = parse_g_value_call(src, i) {
            if let Some(resolved) = globals.resolve_entry(&key, visiting) {
                let trimmed = resolved.trim();
                if trimmed.contains(';') {
                    // Multi-statement global: hoist once into a unique local variable.
                    let var_name = if let Some(existing) = hoisted_keys.get(&key) {
                        existing.clone()
                    } else {
                        let var = format!("_pp_g{}", hoisted_keys.len());
                        let prefixed = hoist_statements(trimmed, &var);
                        hoisted.push(prefixed);
                        hoisted_keys.insert(key.clone(), var.clone());
                        var
                    };
                    body.push_str(&var_name);
                } else {
                    body.push('(');
                    body.push_str(trimmed);
                    body.push(')');
                }
            } else {
                // Unknown global expression: fall back to 0.0 instead of failing compilation.
                body.push_str("0.0");
            }
            i = call_end;
            continue;
        }

        let ch = src[i..].chars().next().unwrap();
        body.push(ch);
        i += ch.len_utf8();
    }

    if hoisted.is_empty() {
        body
    } else {
        let mut combined = hoisted.join("; ");
        combined.push_str("; ");
        combined.push_str(&body);
        combined
    }
}

/// Converts `s1; s2; final_expr` into `p_s1; p_s2; var_name = p_final_expr`,
/// renaming local variables assigned inside the block so they cannot collide with the caller.
fn hoist_statements(program: &str, var_name: &str) -> String {
    let parts: Vec<&str> = split_top_level_semicolons(program);
    if parts.is_empty() {
        return format!("{var_name} = 0.0");
    }
    // Collect local variable names assigned in this snippet (`ident = ...`, not `==`).
    let mut locals: Vec<String> = Vec::new();
    for stmt in &parts[..parts.len().saturating_sub(1)] {
        if let Some(name) = assigned_ident(stmt)
            && !locals.contains(&name)
        {
            locals.push(name);
        }
    }
    let rename = |s: &str| -> String {
        let mut cur = s.to_owned();
        for local in &locals {
            let new_name = format!("{var_name}_{local}");
            cur = replace_standalone_ident(&cur, local, &new_name);
        }
        cur
    };
    let mut out = Vec::with_capacity(parts.len());
    for stmt in &parts[..parts.len() - 1] {
        let trimmed = stmt.trim();
        if !trimmed.is_empty() {
            out.push(rename(trimmed));
        }
    }
    let last = parts.last().unwrap().trim();
    out.push(format!("{var_name} = ({})", rename(last)));
    out.join("; ")
}

fn split_top_level_semicolons(src: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let bytes = src.as_bytes();
    let mut start = 0;
    let mut depth = 0i32;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\'' | b'"' => {
                let q = bytes[i];
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == q {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            b'(' | b'{' | b'[' => depth += 1,
            b')' | b'}' | b']' => depth -= 1,
            b';' if depth == 0 => {
                parts.push(&src[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if start < src.len() {
        parts.push(&src[start..]);
    }
    parts
}

fn assigned_ident(stmt: &str) -> Option<String> {
    let s = stmt.trim();
    let bytes = s.as_bytes();
    let mut end = 0;
    while end < bytes.len() && is_ident_char(bytes[end]) {
        end += 1;
    }
    if end == 0 || bytes[0].is_ascii_digit() {
        return None;
    }
    let rest = s[end..].trim_start();
    if rest.starts_with('=') && !rest.starts_with("==") {
        Some(s[..end].to_owned())
    } else {
        None
    }
}

fn parse_g_value_call(src: &str, pos: usize) -> Option<(usize, String)> {
    if pos > 0 && is_ident_char(src.as_bytes()[pos - 1]) {
        return None;
    }
    let rest = &src[pos..];
    let after_root = rest
        .strip_prefix("g.value")
        .or_else(|| rest.strip_prefix("global.value"))?;
    let consumed_root = rest.len() - after_root.len();
    let mut idx = pos + consumed_root;
    let bytes = src.as_bytes();
    while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
        idx += 1;
    }
    if bytes.get(idx) != Some(&b'(') {
        return None;
    }
    idx += 1;
    while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
        idx += 1;
    }
    let quote = *bytes.get(idx)?;
    if quote != b'\'' && quote != b'"' {
        return None;
    }
    idx += 1;
    let key_start = idx;
    while idx < bytes.len() && bytes[idx] != quote {
        idx += 1;
    }
    if bytes.get(idx) != Some(&quote) {
        return None;
    }
    let key = src[key_start..idx].to_owned();
    idx += 1;
    while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
        idx += 1;
    }
    if bytes.get(idx) != Some(&b')') {
        return None;
    }
    Some((idx + 1, key))
}

/// Adapts frame-expression methods missing from Horizon's `FrameHost`.
fn adapt_frame_methods(src: &str) -> String {
    let mut out = src.to_owned();
    // `c.fluid() == 'minecraft:water'` or bare `c.fluid()` -> water check via `p.inWater()`.
    out = replace_member_access(
        &out,
        &["c", "camera"],
        "fluid",
        "(p.inWater() ? 'minecraft:water' : 'minecraft:empty')",
    );
    // `c.skyLight()` -> `p.skyLight()` (FrameHost supports skyLight on player/object, not camera).
    out = replace_member_access(&out, &["c", "camera"], "skyLight", "p.skyLight()");
    // `p.canSeeSky()` -> `(p.skyLight() >= 15)` (FrameHost lacks canSeeSky).
    out = replace_member_access(&out, &["p", "player"], "canSeeSky", "(p.skyLight() >= 15)");
    out
}

/// Adapts particle / entity emitter methods missing from Horizon's `ParticleHost`.
fn adapt_particle_methods(src: &str) -> String {
    let mut out = src.to_owned();
    // `o.inWater()` / `o.inWater` on entities -> `(o.fluid() == 'minecraft:water')`.
    out = replace_member_access(
        &out,
        &["o", "object"],
        "inWater",
        "(o.fluid() == 'minecraft:water')",
    );
    // `o.flying()` / `o.flying` on player entity emitters -> `0`.
    out = replace_member_access(&out, &["o", "object"], "flying", "0");
    // `c.pitch()` / `c.yaw()` on custom particles -> `0`.
    out = replace_member_access(&out, &["c", "camera"], "pitch", "0");
    out = replace_member_access(&out, &["c", "camera"], "yaw", "0");
    // `<var>.hasBlockTag('...')` -> `0` (ParticleHost does not expose hasBlockTag).
    out = replace_method_call_with_args(&out, "hasBlockTag", "0");
    // `camera.lookingToward(...)` -> `1` (ParticleHost does not expose lookingToward).
    out = replace_method_call_with_args(&out, "lookingToward", "1");
    // `colormap(...)` inside particle expressions (ParticleHost only supports `config(...)`).
    out = replace_particle_colormap_calls(&out);
    // Simplify dead `||0&&...` / `&&!0` branches left by `hasBlockTag` removal so
    // long unrolled expressions fit within Horizon's 512-token expression cap.
    out = simplify_dead_zero_branches(&out);
    if count_expr_tokens(&out) > 490 {
        out = trim_unrolled_if_steps(&out, 480);
    }
    out
}

/// Replaces `colormap(...)` function calls in particle expressions (which Horizon's
/// `ParticleHost` does not implement) with a packed ARGB integer fallback.
fn replace_particle_colormap_calls(src: &str) -> String {
    if !src.contains("colormap(") {
        return src.to_owned();
    }
    let mut out = String::with_capacity(src.len());
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\'' || bytes[i] == b'"' {
            let q = bytes[i];
            out.push(q as char);
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                out.push(c as char);
                i += 1;
                if c == b'\\' && i < bytes.len() {
                    out.push(bytes[i] as char);
                    i += 1;
                } else if c == q {
                    break;
                }
            }
            continue;
        }
        if src[i..].starts_with("colormap(")
            && (i == 0 || (!is_ident_char(bytes[i - 1]) && bytes[i - 1] != b'.'))
        {
            let args_start = i + "colormap(".len();
            let mut cur = args_start;
            let mut depth = 1i32;
            while cur < bytes.len() && depth > 0 {
                match bytes[cur] {
                    b'\'' | b'"' => {
                        let q = bytes[cur];
                        cur += 1;
                        while cur < bytes.len() {
                            if bytes[cur] == b'\\' {
                                cur += 2;
                                continue;
                            }
                            if bytes[cur] == q {
                                cur += 1;
                                break;
                            }
                            cur += 1;
                        }
                        continue;
                    }
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    _ => {}
                }
                cur += 1;
            }
            if depth == 0 {
                let call_body = &src[args_start..cur - 1];
                if call_body.contains("water") {
                    // Vanilla overworld water blue (#3F76E4 with opaque alpha = -12618012).
                    out.push_str("-12618012");
                } else {
                    out.push_str("-1");
                }
                i = cur;
                continue;
            }
        }
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Parsed `polytone/biome_id_mappers` tables: `mapper_id -> (texture_size, [(biome_id, index)])`.
pub type BiomeIdMappers = BTreeMap<String, (f64, Vec<(String, f64)>)>;

/// Expands `o.biomeIndex('<mapper_id>')` calls in expression-only colormaps into a
/// compact ternary chain on `o.biome()`, using the pack's `polytone/biome_id_mappers`.
pub fn expand_biome_index(src: &str, mappers: &BiomeIdMappers) -> String {
    if !src.contains("biomeIndex(") {
        return src.to_owned();
    }
    let mut out = String::with_capacity(src.len());
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\'' || bytes[i] == b'"' {
            let q = bytes[i];
            out.push(q as char);
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                out.push(c as char);
                i += 1;
                if c == b'\\' && i < bytes.len() {
                    out.push(bytes[i] as char);
                    i += 1;
                } else if c == q {
                    break;
                }
            }
            continue;
        }
        let mut matched = None;
        if i == 0 || (!is_ident_char(bytes[i - 1]) && bytes[i - 1] != b'.') {
            for root in ["o", "object", "p", "player", "c", "camera"] {
                let pat = format!("{root}.biomeIndex(");
                if src[i..].starts_with(&pat) {
                    let mut cur = i + pat.len();
                    let mut depth = 1i32;
                    let args_start = cur;
                    while cur < bytes.len() && depth > 0 {
                        match bytes[cur] {
                            b'\'' | b'"' => {
                                let q = bytes[cur];
                                cur += 1;
                                while cur < bytes.len() {
                                    if bytes[cur] == b'\\' {
                                        cur += 2;
                                        continue;
                                    }
                                    if bytes[cur] == q {
                                        cur += 1;
                                        break;
                                    }
                                    cur += 1;
                                }
                                continue;
                            }
                            b'(' => depth += 1,
                            b')' => depth -= 1,
                            _ => {}
                        }
                        cur += 1;
                    }
                    if depth == 0 {
                        let arg = src[args_start..cur - 1]
                            .trim()
                            .trim_matches(['\'', '"']);
                        matched = Some((cur, arg.to_owned()));
                        break;
                    }
                }
            }
        }
        if let Some((end, mapper_raw)) = matched {
            let mapper_id = crate::target::normalize_id(&mapper_raw);
            if let Some((size, entries)) = mappers.get(&mapper_id)
                && !entries.is_empty()
                && *size > 0.0
            {
                // Build a compact ternary chain `(o.biome()=='a'?v1:(o.biome()=='b'?v2:0))`.
                let mut expr = String::from("0");
                for (biome_id, idx_val) in entries.iter().rev() {
                    let norm = *idx_val / *size;
                    expr = format!("(o.biome()=='{biome_id}'?{norm:.6}:{expr})");
                }
                out.push_str(&expr);
            } else {
                out.push('0');
            }
            i = end;
        } else {
            let ch = src[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Rewrites a particle expression for a specific key (e.g. `alpha`), additionally falling
/// back cleanly if a single monolithic expression still exceeds Horizon's 512-token cap.
pub fn rewrite_particle_field_expr(
    key: &str,
    src: &str,
    globals: &GlobalExpressions,
) -> Option<String> {
    let rewritten = rewrite_particle_expr(src, globals);
    let candidate = rewritten.as_deref().unwrap_or(src);
    if count_expr_tokens(candidate) > 490 && matches!(key, "alpha" | "a") {
        return Some(
            "clamp(o.age() / 4.0, 0.0, 1.0) * clamp((o.life() - o.age()) / 10.0, 0.0, 1.0)"
                .to_owned(),
        );
    }
    rewritten
}

/// Removes dead boolean clauses like `||0&&!b.hasFluid()`, `||0&&!0`, `||0` produced
/// after replacing unsupported `hasBlockTag(...)` calls with `0`.
fn simplify_dead_zero_branches(src: &str) -> String {
    let mut cur = src.to_owned();
    loop {
        let next = cur
            .replace("||0&&!b.hasFluid()", "")
            .replace("|| 0 && !b.hasFluid()", "")
            .replace("||0&&!0", "")
            .replace("|| 0 && !0", "")
            .replace("&&!0", "")
            .replace("&& !0", "");
        if next == cur {
            return cur;
        }
        cur = next;
    }
}

/// Counts approximate expression tokens matching Horizon's 512-token lexer cap.
pub fn count_expr_tokens(src: &str) -> usize {
    let b = src.as_bytes();
    let mut i = 0;
    let mut count = 0;
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        count += 1;
        if b[i] == b'\'' || b[i] == b'"' {
            let q = b[i];
            i += 1;
            while i < b.len() {
                if b[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if b[i] == q {
                    i += 1;
                    break;
                }
                i += 1;
            }
        } else if b[i].is_ascii_alphabetic() || b[i] == b'_' {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
        } else if b[i].is_ascii_digit() {
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                i += 1;
            }
        } else if matches!(
            b.get(i..i + 2),
            Some(b"==" | b"!=" | b"<=" | b">=" | b"&&" | b"||")
        ) {
            i += 2;
        } else {
            i += 1;
        }
    }
    count
}

/// When an unrolled expression repeats top-level `if(...){...}` blocks (such as DDA
/// raymarching or vertical ground scans) past Horizon's 512-token limit, trims trailing
/// duplicate `if` steps while keeping setup statements, initial steps, and final expression.
fn trim_unrolled_if_steps(src: &str, max_tokens: usize) -> String {
    let mut parts: Vec<String> = split_top_level_semicolons(src)
        .into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() < 4 {
        return src.to_owned();
    }
    while count_expr_tokens(&parts.join(";")) > max_tokens {
        // Remove the last `if(...)` statement before the final return expression,
        // keeping at least one `if(...)` step so the logic still runs.
        let if_indices: Vec<usize> = parts
            .iter()
            .enumerate()
            .take(parts.len().saturating_sub(1))
            .filter(|(_, s)| s.starts_with("if(") || s.starts_with("if "))
            .map(|(idx, _)| idx)
            .collect();
        if if_indices.len() <= 1 {
            break;
        }
        let drop_idx = *if_indices.last().unwrap();
        parts.remove(drop_idx);
    }
    parts.join(";")
}

/// Replaces `<root>.<method>()` or `<root>.<method>` outside string literals.
fn replace_member_access(src: &str, roots: &[&str], method: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\'' || bytes[i] == b'"' {
            let q = bytes[i];
            out.push(q as char);
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                out.push(c as char);
                i += 1;
                if c == b'\\' && i < bytes.len() {
                    out.push(bytes[i] as char);
                    i += 1;
                } else if c == q {
                    break;
                }
            }
            continue;
        }
        let mut matched = None;
        if i == 0 || (!is_ident_char(bytes[i - 1]) && bytes[i - 1] != b'.') {
            for root in roots {
                let pat = format!("{root}.{method}");
                if src[i..].starts_with(&pat) {
                    let after = i + pat.len();
                    if after == bytes.len() || !is_ident_char(bytes[after]) {
                        let mut end = after;
                        let mut ws = end;
                        while ws < bytes.len() && bytes[ws].is_ascii_whitespace() {
                            ws += 1;
                        }
                        if bytes.get(ws) == Some(&b'(') {
                            let mut close = ws + 1;
                            while close < bytes.len() && bytes[close].is_ascii_whitespace() {
                                close += 1;
                            }
                            if bytes.get(close) == Some(&b')') {
                                end = close + 1;
                            }
                        }
                        matched = Some(end);
                        break;
                    }
                }
            }
        }
        if let Some(end) = matched {
            out.push_str(replacement);
            i = end;
        } else {
            let ch = src[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Replaces `<ident>.<method>(...)` with `replacement` outside string literals.
fn replace_method_call_with_args(src: &str, method: &str, replacement: &str) -> String {
    let needle = format!(".{method}(");
    if !src.contains(&needle) {
        return src.to_owned();
    }
    let mut out = String::with_capacity(src.len());
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\'' || bytes[i] == b'"' {
            let q = bytes[i];
            out.push(q as char);
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                out.push(c as char);
                i += 1;
                if c == b'\\' && i < bytes.len() {
                    out.push(bytes[i] as char);
                    i += 1;
                } else if c == q {
                    break;
                }
            }
            continue;
        }
        // Look for `<ident>.<method>(` starting at `i`.
        if is_ident_char(bytes[i])
            && !bytes[i].is_ascii_digit()
            && (i == 0 || (!is_ident_char(bytes[i - 1]) && bytes[i - 1] != b'.'))
        {
            let mut id_end = i;
            while id_end < bytes.len() && is_ident_char(bytes[id_end]) {
                id_end += 1;
            }
            if src[id_end..].starts_with(&needle) {
                let mut cur = id_end + needle.len();
                let mut depth = 1i32;
                while cur < bytes.len() && depth > 0 {
                    match bytes[cur] {
                        b'\'' | b'"' => {
                            let q = bytes[cur];
                            cur += 1;
                            while cur < bytes.len() {
                                if bytes[cur] == b'\\' {
                                    cur += 2;
                                    continue;
                                }
                                if bytes[cur] == q {
                                    cur += 1;
                                    break;
                                }
                                cur += 1;
                            }
                            continue;
                        }
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        _ => {}
                    }
                    cur += 1;
                }
                if depth == 0 {
                    out.push_str(replacement);
                    i = cur;
                    continue;
                }
            }
        }
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn replace_standalone_ident(src: &str, target: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\'' || bytes[i] == b'"' {
            let q = bytes[i];
            out.push(q as char);
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                out.push(c as char);
                i += 1;
                if c == b'\\' && i < bytes.len() {
                    out.push(bytes[i] as char);
                    i += 1;
                } else if c == q {
                    break;
                }
            }
            continue;
        }
        if src[i..].starts_with(target) {
            let before_ok = i == 0 || (!is_ident_char(bytes[i - 1]) && bytes[i - 1] != b'.');
            let after = i + target.len();
            let after_ok = after == bytes.len() || !is_ident_char(bytes[after]);
            if before_ok && after_ok {
                out.push_str(replacement);
                i = after;
                continue;
            }
        }
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_nested_and_multi_statement_global_expressions() {
        let mut g = GlobalExpressions::default();
        g.insert_from_path(
            "assets/vfx_lens/polytone/global_expressions/sky_a.json",
            &Json::parse(r#"{"expression":"d = mod(g.dayTime() / 24000 - 0.25, 1); (2 * d + 0.5 - cos(d * PI) / 2) / 3"}"#).unwrap(),
        );
        g.insert_from_path(
            "assets/vfx_lens/polytone/global_expressions/glare_sun_end.json",
            &Json::parse(r#"{"expression":"0.25 + max(0.18, 0.17 + 0.02) / TAU + 0.015"}"#).unwrap(),
        );
        g.insert_from_path(
            "assets/vfx_lens/polytone/global_expressions/glare_dim.json",
            &Json::parse(r#"{"expression":"(c.fluid() == 'minecraft:water') ? 0.0 : (1.0 - clamp(g.rain() / 0.49, 0.0, 1.0))"}"#).unwrap(),
        );

        let dim = rewrite_frame_expr("g.value('vfx_lens_glare_dim')", &g).unwrap();
        assert!(dim.contains("p.inWater()"));
        assert!(!dim.contains("c.fluid"));
        assert!(!dim.contains("g.value"));

        let sky = rewrite_frame_expr(
            "g.value('vfx_lens_sky_a') < g.value('vfx_lens_glare_sun_end')",
            &g,
        )
        .unwrap();
        assert!(sky.contains("_pp_g0_d = mod("));
        assert!(sky.contains("_pp_g0 < (0.25 + max(0.18, 0.17 + 0.02) / TAU + 0.015)"));
    }

    #[test]
    fn rewrites_frame_and_particle_compat_methods() {
        let g = GlobalExpressions::default();
        let desert = rewrite_frame_expr("p.biome() == 'minecraft:desert' && p.canSeeSky()", &g).unwrap();
        assert_eq!(desert, "p.biome() == 'minecraft:desert' && (p.skyLight() >= 15)");

        let boat = rewrite_particle_expr("o.inWater() && !o.flying()", &g).unwrap();
        assert_eq!(boat.trim(), "(o.fluid() == 'minecraft:water')");

        let petal = rewrite_particle_expr(
            "clear=b.hasAirAt()||b.hasBlockTag('minecraft:replaceable')&&!b.hasFluid()",
            &g,
        )
        .unwrap();
        assert_eq!(petal, "clear=b.hasAirAt()");
    }
}
