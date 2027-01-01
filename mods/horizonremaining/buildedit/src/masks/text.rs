//! Reading and writing masks as text.
use super::{Compare, Node, Part, Set};
use crate::world::states::States;
use std::sync::Arc;

struct Text<'a> {
    all: &'a str,
    at: usize,
    states: &'a Arc<States>,
}
pub fn parse(text: &str, states: &Arc<States>) -> Result<Node, String> {
    let mut t = Text { all: text, at: 0, states };
    let list = t.list()?;
    if list.is_empty() && t.rest().is_empty() {
        return Err("the mask is empty".into());
    }
    if !t.rest().is_empty() {
        return Err(t.wrong("a condition"));
    }
    Ok(one(list, Node::And))
}
fn one(mut list: Vec<Node>, join: fn(Vec<Node>) -> Node) -> Node {
    if list.len() == 1 { list.remove(0) } else { join(list) }
}
impl<'a> Text<'a> {
    fn rest(&mut self) -> &'a str {
        let left = &self.all[self.at..];
        let left = left.trim_start();
        self.at = self.all.len() - left.len();
        left
    }
    fn wrong(&mut self, wanted: &str) -> String {
        let rest = self.rest();
        let place = self.all[..self.at].chars().count() + 1;
        let found: String = rest.chars().take(12).collect();
        if found.is_empty() { format!("{wanted} is missing at the end") } else { format!("expected {wanted} at {place}, found \"{found}\"") }
    }
    fn take(&mut self, token: &str) -> bool {
        let yes = self.rest().starts_with(token);
        if yes {
            self.at += token.len();
        }
        yes
    }
    fn need(&mut self, token: &str) -> Result<(), String> {
        if self.take(token) { Ok(()) } else { Err(self.wrong(&format!("\"{token}\""))) }
    }
    fn word(&mut self) -> &'a str {
        let rest = self.rest();
        &rest[..rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len())]
    }
    /// `and` and `or` between conditions; before a brace they are names.
    fn joint(&mut self, sign: &str, word: &str) -> bool {
        if self.take(sign) {
            self.take(sign);
            return true;
        }
        let yes = self.word().eq_ignore_ascii_case(word) && !self.rest()[word.len()..].trim_start().starts_with('{');
        if yes {
            self.at += word.len();
        }
        yes
    }
    /// Conditions with or without commas between them, up to a closing bracket or the end.
    fn list(&mut self) -> Result<Vec<Node>, String> {
        let mut out = Vec::new();
        loop {
            while self.take(",") || self.take(";") {}
            if matches!(self.rest().chars().next(), None | Some('}' | ')')) {
                return Ok(out);
            }
            out.push(self.or()?);
        }
    }
    fn or(&mut self) -> Result<Node, String> {
        let mut l = vec![self.and()?];
        while self.joint("|", "or") {
            l.push(self.and()?);
        }
        Ok(one(l, Node::Or))
    }
    fn and(&mut self) -> Result<Node, String> {
        let mut l = vec![self.single()?];
        while self.joint("&", "and") {
            l.push(self.single()?);
        }
        Ok(one(l, Node::And))
    }
    fn braces(&mut self) -> Result<Vec<Node>, String> {
        self.need("{")?;
        let l = self.list()?;
        if l.is_empty() {
            return Err(self.wrong("a condition"));
        }
        self.need("}")?;
        Ok(l)
    }
    fn single(&mut self) -> Result<Node, String> {
        if self.take("!") {
            return Ok(Node::Not(Box::new(self.single()?)));
        }
        if self.take("(") {
            let n = one(self.list()?, Node::And);
            self.need(")")?;
            return Ok(n);
        }
        let word = self.word();
        let known = self.at;
        self.at += word.len();
        Ok(match word.to_ascii_lowercase().as_str() {
            "or" => Node::Or(self.braces()?),
            "and" => Node::And(self.braces()?),
            "not" => Node::Not(Box::new(one(self.braces()?, Node::And))),
            "offset" => {
                let v = self.numbers(3)?;
                Node::Offset([0, 1, 2].map(|i| v[i] as i32), Box::new(one(self.braces()?, Node::And)))
            }
            "block" => self.set(Node::Block)?,
            "above" => self.set(Node::Above)?,
            "below" => self.set(Node::Below)?,
            "near" => {
                let r = self.numbers(1)?[0].clamp(0.0, 32.0) as i32;
                self.set(|s| Node::Near(r, s))?
            }
            "neighbour" | "neighbor" => self.set(Node::Neighbour)?,
            "adjacent" => self.set(Node::Adjacent)?,
            "y" => Node::Y(self.compare()?, self.number()? as i32),
            "slope" => Node::Slope(self.compare()?, self.number()? as i32),
            "angle" => {
                let v = self.numbers(2)?;
                Node::Angle(v[0], v[1])
            }
            "selection" | "in_selection" => Node::Selection,
            "sky" | "can_see_sky" => Node::Sky,
            "surface" => Node::Surface,
            "random" => {
                let v = self.some(1, 2)?;
                Node::Random(v[0].clamp(0.0, 100.0) as i32, v.get(1).map_or(1, |s| *s as u32))
            }
            "patches" => {
                let v = self.some(2, 3)?;
                Node::Patches(v[0].clamp(1.0, 1_000_000.0) as i32, v[1].clamp(0.0, 100.0) as i32, v.get(2).map_or(1, |s| *s as u32))
            }
            word if Part::ALL.iter().any(|a| a.1 == word) => Node::Part(Part::ALL.iter().find(|a| a.1 == word).map_or(Part::Top, |a| a.0)),
            "lua" => {
                let Some((code, end)) = crate::script::mask::Code::read(self.rest(), self.states) else { return Err(self.wrong("[[ script ]]")) };
                self.at += end;
                Node::Lua(code)
            }
            _ => {
                self.at = known;
                return Err(self.wrong("a condition"));
            }
        })
    }
    fn number(&mut self) -> Result<f32, String> {
        let rest = self.rest();
        let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+')).unwrap_or(rest.len());
        let Ok(n) = rest[..end].parse() else { return Err(self.wrong("a number")) };
        self.at += end;
        Ok(n)
    }
    fn compare(&mut self) -> Result<Compare, String> {
        let how = [("<=", Compare::LessEqual), (">=", Compare::GreaterEqual), ("!=", Compare::NotEqual), ("==", Compare::Equal), ("<", Compare::Less), (">", Compare::Greater), ("=", Compare::Equal)];
        how.into_iter().find(|(sign, _)| self.take(sign)).map(|h| h.1).ok_or_else(|| self.wrong("a comparison"))
    }
    fn numbers(&mut self, n: usize) -> Result<Vec<f32>, String> {
        self.some(n, n)
    }
    /// Numbers in brackets; those past `least` may be left out.
    fn some(&mut self, least: usize, most: usize) -> Result<Vec<f32>, String> {
        self.need("(")?;
        let mut out = vec![self.number()?];
        while out.len() < most {
            if out.len() >= least && !self.rest().starts_with(',') {
                break;
            }
            self.need(",")?;
            out.push(self.number()?);
        }
        self.need(")")?;
        Ok(out)
    }
    fn set(&mut self, node: impl FnOnce(Set) -> Node) -> Result<Node, String> {
        let not = self.take("!=");
        if !not {
            self.need("=")?;
            self.take("=");
        }
        let mut names = Vec::new();
        if self.take("(") {
            while !self.take(")") {
                names.push(self.name()?);
                self.take(",");
            }
        } else {
            names.push(self.name()?);
        }
        let set = node(Set::new(names, self.states)?);
        Ok(if not { Node::Not(Box::new(set)) } else { set })
    }
    /// `stone`, `minecraft:oak_log[axis=y]`, `#logs`, `@logs`
    fn name(&mut self) -> Result<String, String> {
        let rest = self.rest();
        let mut end = rest.find(|c: char| !(c.is_alphanumeric() || "_:/.-#@".contains(c))).unwrap_or(rest.len());
        if rest[end..].starts_with('[') {
            end += rest[end..].find(']').map_or(rest.len() - end, |n| n + 1);
        }
        if end == 0 {
            return Err(self.wrong("a block"));
        }
        self.at += end;
        Ok(rest[..end].to_ascii_lowercase())
    }
}

fn sign(how: Compare) -> &'static str {
    match how {
        Compare::Less => "<",
        Compare::LessEqual => "<=",
        Compare::Equal => "=",
        Compare::NotEqual => "!=",
        Compare::GreaterEqual => ">=",
        Compare::Greater => ">",
    }
}
pub fn write(n: &Node) -> String {
    let list = |l: &[Node]| l.iter().map(write).collect::<Vec<_>>().join(", ");
    let set = |s: &Set| if s.names.len() == 1 { s.names[0].clone() } else { format!("({})", s.names.join(", ")) };
    match n {
        Node::Or(l) => format!("or{{ {} }}", list(l)),
        Node::And(l) => format!("and{{ {} }}", list(l)),
        Node::Not(n) => format!("not{{ {} }}", write(n)),
        Node::Offset(p, n) => format!("offset({}, {}, {}){{ {} }}", p[0], p[1], p[2], write(n)),
        Node::Block(s) => format!("block = {}", set(s)),
        Node::Above(s) => format!("above = {}", set(s)),
        Node::Below(s) => format!("below = {}", set(s)),
        Node::Near(r, s) => format!("near({r}) = {}", set(s)),
        Node::Neighbour(s) => format!("neighbour = {}", set(s)),
        Node::Adjacent(s) => format!("adjacent = {}", set(s)),
        Node::Y(how, y) => format!("y {} {y}", sign(*how)),
        Node::Slope(how, a) => format!("slope {} {a}", sign(*how)),
        Node::Angle(a, r) => format!("angle({a}, {r})"),
        Node::Selection => "selection".into(),
        Node::Sky => "sky".into(),
        Node::Surface => "surface".into(),
        Node::Part(p) => Part::ALL.iter().find(|a| a.0 == *p).map_or("", |a| a.1).into(),
        Node::Random(part, 1) => format!("random({part})"),
        Node::Random(part, seed) => format!("random({part}, {seed})"),
        Node::Patches(size, part, 1) => format!("patches({size}, {part})"),
        Node::Patches(size, part, seed) => format!("patches({size}, {part}, {seed})"),
        Node::Lua(c) => c.write(),
    }
}
