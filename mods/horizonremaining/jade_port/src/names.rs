//! `ModIdentification` and `WordCutter`: the mod name shown for a namespace.
use crate::cx;
use crate::text::{TokenType, classify, has, i18n, strip_codes};
use mod_api::{ItemStack, Tag, Text};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

pub const NAME_MAX_WIDTH: i32 = 160;

thread_local! {
    static NAMES: RefCell<HashMap<String, Option<String>>> = RefCell::default();
    static CUT: RefCell<HashMap<String, Option<String>>> = RefCell::default();
    static TRANSLATED: Cell<bool> = const { Cell::new(false) };
}

pub fn invalidate() {
    NAMES.with_borrow_mut(HashMap::clear);
    CUT.with_borrow_mut(HashMap::clear);
}

pub fn set_translated(on: bool) {
    if TRANSLATED.replace(on) != on {
        invalidate();
    }
}

fn width(s: &str) -> i32 {
    cx::text_width(&Text::literal(s))
}

struct Token {
    text: String,
    ty: TokenType,
    depth: i32,
    width: i32,
}

struct WordCutter {
    tokens: Vec<Token>,
    max: i32,
    sum: i32,
    has_colon: bool,
}

/// `BreakIterator.getWordInstance`: runs of letters and digits (with an inner
/// apostrophe or full stop), runs of spaces, single marks.
fn words(s: &str) -> Vec<String> {
    let c: Vec<char> = s.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    let word = |c: char| c.is_alphanumeric() || c == '_';
    while i < c.len() {
        let from = i;
        i += 1;
        if word(c[from]) {
            while i < c.len() {
                let joined = matches!(c[i], '\'' | '.' | '\u{2019}') && i + 1 < c.len() && word(c[i + 1]);
                if !word(c[i]) && !joined {
                    break;
                }
                i += 1;
            }
        } else if c[from].is_whitespace() {
            while i < c.len() && c[i].is_whitespace() {
                i += 1;
            }
        }
        out.push(c[from..i].iter().collect());
    }
    out
}

impl WordCutter {
    fn new(text: &str, max: i32) -> Self {
        let mut me = Self { tokens: Vec::new(), max, sum: 0, has_colon: false };
        let mut depth = 0;
        for w in words(text) {
            let ty = classify(&w);
            depth += i32::from(ty == TokenType::LeftBracket);
            let token = Token { width: width(&w), text: w, ty, depth };
            depth -= i32::from(ty == TokenType::RightBracket);
            me.sum += token.width;
            me.has_colon |= ty == TokenType::Colon;
            me.tokens.push(token);
        }
        me
    }
    fn too_long(&self) -> bool {
        self.sum > self.max
    }
    fn remove(&mut self, i: usize) {
        self.sum -= self.tokens.remove(i).width;
    }
    fn trim(&mut self) {
        let sep = |t: Option<&Token>| t.is_some_and(|t| t.ty == TokenType::Separator);
        let mut i = 0;
        while i + 1 < self.tokens.len() {
            if sep(self.tokens.get(i)) && sep(self.tokens.get(i + 1)) {
                self.remove(i + 1);
            } else {
                i += 1;
            }
        }
        if sep(self.tokens.first()) {
            self.remove(0);
        }
        let tail = |t: &Token| matches!(t.ty, TokenType::Separator | TokenType::Symbol | TokenType::Colon);
        while self.tokens.last().is_some_and(tail) {
            self.remove(self.tokens.len() - 1);
        }
    }
    fn remove_bracketed(&mut self) {
        let find = |ty| self.tokens.iter().position(|t: &Token| t.ty == ty && t.depth == 1);
        let (Some(start), Some(end)) = (find(TokenType::LeftBracket), find(TokenType::RightBracket)) else { return };
        if start == 0 && end + 1 == self.tokens.len() {
            return;
        }
        self.remove_range(start, end + 1);
    }
    fn remove_range(&mut self, start: usize, end: usize) {
        for t in self.tokens.drain(start..end.max(start)) {
            self.sum -= t.width;
        }
    }
    fn concat(&self, start: usize) -> String {
        self.tokens.iter().skip(start).map(|t| t.text.as_str()).collect()
    }
    fn cut_to_max_width(&mut self) {
        if !self.too_long() {
            return;
        }
        let mut last = None;
        while self.too_long() {
            let Some(t) = self.tokens.pop() else { break };
            self.sum -= t.width;
            last = Some(t);
        }
        let mut ellipsis = String::from("...");
        if let Some(last) = last.filter(|l| l.ty == TokenType::Word) {
            let expected = (self.max - self.sum - 5).max(0);
            if last.width > expected {
                ellipsis.insert_str(0, &substr_by_width(&last.text, (expected - 5).max(0)));
            }
        } else {
            self.trim();
        }
        self.tokens.push(Token { text: ellipsis, ty: TokenType::Symbol, depth: 0, width: 0 });
    }
}

/// `Font.plainSubstrByWidth`.
pub fn substr_by_width(s: &str, max: i32) -> String {
    let mut out = String::new();
    for c in s.chars() {
        out.push(c);
        if width(&out) > max {
            out.pop();
            break;
        }
    }
    out
}

pub fn cut_name(full: &str, max: i32) -> String {
    let full = full.trim();
    if max <= 0 || width(full) <= max {
        return full.into();
    }
    let mut c = WordCutter::new(full, max);
    loop {
        let n = c.tokens.len();
        c.remove_bracketed();
        c.trim();
        if n == c.tokens.len() || !c.too_long() {
            break;
        }
    }
    if c.has_colon && c.too_long() {
        if let Some(start) = c.tokens.iter().position(|t| t.ty == TokenType::Colon) {
            let s = c.concat(start + 1).trim().to_lowercase();
            let short = !s.contains(' ') && (s == "legacy" || s.starts_with("re"));
            if s.ends_with("edition") || s.ends_with("version") || short {
                c.remove_range(start, c.tokens.len());
                c.trim();
            }
        }
    }
    let ends_in_mod = |t: &Token| t.ty == TokenType::Word && t.text.eq_ignore_ascii_case("mod");
    if c.too_long() && c.tokens.last().is_some_and(ends_in_mod) {
        c.remove(c.tokens.len() - 1);
        c.trim();
    }
    c.cut_to_max_width();
    c.concat(0)
}

/// `ClientProxy.getModName`: the name in the mod's own metadata.
fn from_loader(namespace: &str, translate: bool) -> Option<String> {
    if translate {
        let key = format!("modmenu.nameTranslation.{namespace}");
        if has(&key) {
            return Some(i18n(&key));
        }
    }
    if namespace == "minecraft" {
        return Some("Minecraft".into());
    }
    let name = cx::host(|h| h.mods().get(namespace).map(|m| m.name().to_string())).flatten()?;
    Some(name).filter(|n| !n.is_empty())
}

pub fn full_name(namespace: &str) -> Option<String> {
    if let Some(n) = NAMES.with_borrow(|m| m.get(namespace).cloned()) {
        return n;
    }
    let keys = [format!("jade.modName.{namespace}"), format!("itemGroup.{namespace}")];
    let translation = keys.iter().find(|k| has(k)).map(|k| i18n(k));
    let translated = TRANSLATED.get();
    let loader = from_loader(namespace, translated).map(|n| strip_codes(&n));
    let out = if translated { translation.or(loader) } else { loader.or(translation) };
    NAMES.with_borrow_mut(|m| m.insert(namespace.into(), out.clone()));
    out
}

/// `getModName(String)`, or the namespace itself.
pub fn mod_name(namespace: &str) -> String {
    if let Some(n) = CUT.with_borrow(|m| m.get(namespace).cloned()) {
        return n.unwrap_or_else(|| namespace.into());
    }
    let out = full_name(namespace).map(|n| cut_name(&n, NAME_MAX_WIDTH));
    CUT.with_borrow_mut(|m| m.insert(namespace.into(), out.clone()));
    out.unwrap_or_else(|| namespace.into())
}

/// `getModName(Identifier)`.
pub fn mod_name_of(id: &str) -> String {
    mod_name(id.split_once(':').map_or("minecraft", |p| p.0))
}

pub const JADE_STACK: &str = "$jade:stack";
pub const POLYMER_STACK: &str = "$polymer:stack";

pub fn custom_data(stack: &ItemStack) -> Option<&Tag> {
    component(stack, "minecraft:custom_data")
}

pub fn component<'a>(stack: &'a ItemStack, id: &str) -> Option<&'a Tag> {
    stack.components()?.as_nbt().get(&id.into())
}

pub fn tag_str(t: &Tag) -> Option<String> {
    match t {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// `getSpecialId`.
pub fn special_id(stack: &ItemStack) -> Option<String> {
    let data = custom_data(stack)?;
    let t = data.get(JADE_STACK).or_else(|| data.get(POLYMER_STACK))?;
    t.get("id").and_then(tag_str)
}

/// The one namespace of all ids, if there is just one.
fn common(ids: impl Iterator<Item = String>) -> Option<String> {
    let mut out: Option<String> = None;
    for id in ids {
        let ns = id.split_once(':').map_or("minecraft", |p| p.0).to_string();
        match &out {
            None => out = Some(ns),
            Some(o) if *o != ns => return None,
            _ => {}
        }
    }
    out
}

/// `CommonProxy.getModIdFromItem`.
pub fn mod_id_of_item(stack: &ItemStack) -> String {
    let creator = cx::host(|h| mod_api::ItemResource::of(stack).creator_mod_id(h)).flatten();
    let own = creator.unwrap_or_else(|| {
        let id = cx::host(|h| stack.item().id(h)).unwrap_or_default();
        id.split_once(':').map_or("minecraft", |p| p.0).to_string()
    });
    if own != "minecraft" {
        return own;
    }
    if let Some(ns) = common(stack.stored_enchantments().into_iter().map(|e| e.0)) {
        return ns;
    }
    if let Some(Tag::List(effects)) = component(stack, "minecraft:potion_contents").and_then(|p| p.get("custom_effects")) {
        if let Some(ns) = common(effects.iter().filter_map(|e| e.get("id").and_then(tag_str))) {
            return ns;
        }
    }
    if let Some(v) = component(stack, "minecraft:painting/variant").and_then(tag_str) {
        return v.split_once(':').map_or("minecraft", |p| p.0).to_string();
    }
    "minecraft".into()
}

/// `getModName(ItemStack)`.
pub fn mod_name_of_stack(stack: &ItemStack) -> String {
    match special_id(stack) {
        Some(id) => mod_name_of(&id),
        None => mod_name(&mod_id_of_item(stack)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_break_as_in_java() {
        assert_eq!(words("Farmer's Delight: v1.2 (Re)"), ["Farmer's", " ", "Delight", ":", " ", "v1.2", " ", "(", "Re", ")"]);
    }
}
