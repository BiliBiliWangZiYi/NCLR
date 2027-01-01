//! What a custom tool says about itself in `tool { ... }`: name, kind and options.
use super::icon::{Line, lines};
use super::lua::{number, show};
use crate::tuning::script as t;
use crate::world::AIR;
use crate::world::states::States;
use piccolo::{Context, Table, Value};
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// `paint` for each block, or `touch` for each place of a stroke.
    Brush,
    /// `run` with this many points, least and most.
    Points(usize, usize),
    /// `run` with a box of two corners.
    Box,
    /// `run` with the selection; stands in the Operations menu.
    Operation,
}
#[derive(Clone, PartialEq, Debug)]
pub enum What {
    Number { min: f64, max: f64, whole: bool },
    Switch,
    Choice(Vec<String>),
    /// Without a default it follows the active block.
    Block,
    Blocks,
    Text,
}
/// The value of an option; states by number, in presets by name.
#[derive(Clone, PartialEq, Debug)]
pub enum Val {
    Number(f64),
    Switch(bool),
    Text(String),
    Block(Option<u32>),
    Blocks(Vec<(u32, f32)>),
}
#[derive(Clone, PartialEq, Debug)]
pub struct Opt {
    pub id: String,
    pub name: String,
    /// What it does, in a sentence or two.
    pub about: String,
    pub what: What,
    pub first: Val,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Spec {
    pub name: String,
    pub about: String,
    pub icon: Vec<Line>,
    pub key: String,
    pub group: String,
    pub kind: Kind,
    pub reach: i32,
    pub options: Vec<Opt>,
}
/// Chosen values by the ids of their options.
pub type Chosen = BTreeMap<String, Val>;

fn text(v: Value<'_>, what: &str, most: usize) -> Result<String, String> {
    match v {
        Value::String(s) => {
            let s = s.to_str_lossy();
            if s.chars().count() > most { Err(format!("{what} is longer than {most} letters")) } else { Ok(s.into_owned()) }
        }
        v => Err(format!("{what} should be a text, not {}", v.type_name())),
    }
}
fn or<'gc>(v: Value<'gc>, other: &str, what: &str, most: usize) -> Result<String, String> {
    if v.is_nil() { Ok(other.to_owned()) } else { text(v, what, most) }
}
/// Names written wrong show at once.
fn only(t: Table<'_>, known: &[&str], of: &str) -> Result<(), String> {
    for (k, _) in t.iter() {
        let k = show(k);
        if !known.contains(&k.as_str()) {
            return Err(format!("{of} knows no `{k}`; it can have {}", known.join(", ")));
        }
    }
    Ok(())
}
fn list<'gc>(v: Value<'gc>, what: &str, most: i64) -> Result<Vec<Value<'gc>>, String> {
    match v {
        Value::Nil => Ok(vec![]),
        Value::Table(t) if t.length() <= most => Ok((1..=t.length()).map(|i| t.get_value(Value::Integer(i))).collect()),
        Value::Table(_) => Err(format!("{what} has more than {most} entries")),
        v => Err(format!("{what} should be a list in {{ }}, not {}", v.type_name())),
    }
}
fn block(v: Value<'_>, states: &States) -> Result<u32, String> {
    if let Some(n) = number(v).filter(|n| *n >= 0.0 && *n < states.states.len() as f64) {
        return Ok(n as u32);
    }
    let name = text(v, "a block", 200)?;
    states.parse(&name).or_else(|| super::text::block(states, &name)).ok_or_else(|| format!("there is no block {name}"))
}
/// `icon = { light = "M4 20V8", amber = "M8 8H16V16H8Z" }`
fn picture<'gc>(ctx: Context<'gc>, v: Value<'gc>) -> Result<Vec<Line>, String> {
    let of = match v {
        Value::Nil => return Ok(Vec::new()),
        Value::Table(of) => of,
        _ => return Err("icon should be { light = \"...\", amber = \"...\" }".into()),
    };
    only(of, &["light", "amber"], "icon")?;
    let part = |name: &'static str| or(of.get(ctx, name), "", name, 4000).and_then(|p| lines(&p, name == "amber"));
    Ok([part("light")?, part("amber")?].concat())
}
impl Spec {
    /// The first thing that has no `about`, for a hint to its writer.
    pub fn untold(&self) -> Option<String> {
        if self.about.is_empty() {
            return Some("the tool".into());
        }
        self.options.iter().find(|o| o.about.is_empty()).map(|o| format!("the option \"{}\"", o.id))
    }
    pub fn read<'gc>(ctx: Context<'gc>, v: Value<'gc>, states: &States) -> Result<Self, String> {
        let Value::Table(of) = v else { return Err("tool should be followed by { }".into()) };
        only(of, &["name", "about", "icon", "key", "group", "kind", "points", "reach", "options"], "tool")?;
        let get = |k: &'static str| of.get(ctx, k);
        let points = match get("points") {
            Value::Nil => (2, 2),
            Value::Table(p) => {
                let n = |i| number(p.get_value(Value::Integer(i))).map(|n| n as usize);
                n(1).zip(n(2)).ok_or("points should be a number or { least, most }")?
            }
            v => number(v).map(|n| (n as usize, n as usize)).ok_or("points should be a number or { least, most }")?,
        };
        let kind = match text(get("kind"), "kind", 20)?.as_str() {
            "brush" => Kind::Brush,
            "points" if points.0 >= 1 && points.0 <= points.1 && points.1 <= 100 => Kind::Points(points.0, points.1),
            "points" => return Err("points should lie between 1 and 100".into()),
            "box" => Kind::Box,
            "operation" => Kind::Operation,
            k => return Err(format!("kind should be brush, points, box or operation, not {k}")),
        };
        let mut options: Vec<Opt> = Vec::new();
        for (i, v) in list(get("options"), "options", 60)?.into_iter().enumerate() {
            let o = Opt::read(ctx, v, states).map_err(|e| format!("option {}: {e}", i + 1))?;
            if options.iter().any(|p| p.id == o.id) {
                return Err(format!("two options have the id {}", o.id));
            }
            options.push(o);
        }
        Ok(Self {
            name: text(get("name"), "name", 40)?,
            about: or(get("about"), "", "about", 300)?,
            icon: picture(ctx, get("icon"))?,
            key: or(get("key"), "", "key", 40)?.to_lowercase(),
            group: or(get("group"), "Custom", "group", 30)?,
            kind,
            reach: if get("reach").is_nil() { t::REACH } else { number(get("reach")).ok_or("reach should be a number")? as i32 }.clamp(0, t::REACH_MOST),
            options,
        })
    }
    /// What to give a script: the chosen values, as far as they still fit their options.
    pub fn values(&self, chosen: &Chosen, active: u32) -> Chosen {
        self.options.iter().map(|o| (o.id.clone(), match o.value(chosen) {
            Val::Block(None) => Val::Block(Some(active)),
            v => v,
        })).collect()
    }
}
impl Opt {
    fn read<'gc>(ctx: Context<'gc>, v: Value<'gc>, states: &States) -> Result<Self, String> {
        let Value::Table(of) = v else { return Err("it should be a table in { }".into()) };
        only(of, &["id", "name", "type", "default", "min", "max", "choices", "about"], "an option")?;
        let get = |k: &'static str| of.get(ctx, k);
        let id = text(get("id"), "id", 40)?;
        let first = get("default");
        let (what, first) = match text(get("type"), "type", 20)?.as_str() {
            "number" => {
                let n = |k: &'static str, other: f64| if get(k).is_nil() { Ok(other) } else { number(get(k)).filter(|n| n.is_finite()).ok_or(format!("{k} should be a number")) };
                let (min, max) = (n("min", 0.0)?, n("max", 100.0)?);
                if min > max {
                    return Err("min is larger than max".into());
                }
                // `min = 1, max = 8` goes in whole steps, `max = 8.0` does not.
                let whole = ["min", "max", "default"].iter().all(|k| matches!(get(k), Value::Integer(_) | Value::Nil));
                (What::Number { min, max, whole }, Val::Number(n("default", min)?.clamp(min, max)))
            }
            "switch" => (What::Switch, Val::Switch(first.to_bool())),
            "choice" => {
                let all = list(get("choices"), "choices", 100)?.into_iter().map(|c| text(c, "a choice", 60)).collect::<Result<Vec<_>, _>>()?;
                let Some(one) = all.first() else { return Err("a choice needs choices = { ... }".into()) };
                let now = or(first, one, "default", 60)?;
                if !all.contains(&now) {
                    return Err(format!("the default {now} is none of the choices"));
                }
                (What::Choice(all), Val::Text(now))
            }
            "block" => (What::Block, Val::Block(if first.is_nil() { None } else { Some(block(first, states)?) })),
            "blocks" => {
                let mut all = Vec::new();
                for e in list(first, "default", 100)? {
                    // `"stone"` or `{ "stone", 3 }`.
                    all.push(if let Value::Table(e) = e {
                        (block(e.get_value(Value::Integer(1)), states)?, number(e.get_value(Value::Integer(2))).unwrap_or(1.0).max(0.0) as f32)
                    } else {
                        (block(e, states)?, 1.0)
                    });
                }
                (What::Blocks, Val::Blocks(all))
            }
            "text" => (What::Text, Val::Text(or(first, "", "default", 1000)?)),
            k => return Err(format!("type should be number, switch, choice, block, blocks or text, not {k}")),
        };
        // `max_length` reads "Max length" without a name of its own.
        let plain: String = id.replace('_', " ").chars().enumerate().map(|(i, c)| if i == 0 { c.to_ascii_uppercase() } else { c }).collect();
        Ok(Self { name: or(get("name"), &plain, "name", 60)?, about: or(get("about"), "", "about", 300)?, id, what, first })
    }
    /// The chosen value, or the first one where that does not fit (any more).
    pub fn value(&self, chosen: &Chosen) -> Val {
        match (chosen.get(&self.id), &self.what) {
            (Some(Val::Number(n)), What::Number { min, max, whole }) if n.is_finite() => Val::Number(if *whole { n.round() } else { *n }.clamp(*min, *max)),
            (Some(v @ Val::Switch(_)), What::Switch) | (Some(v @ Val::Block(_)), What::Block) | (Some(v @ Val::Blocks(_)), What::Blocks) | (Some(v @ Val::Text(_)), What::Text) => v.clone(),
            (Some(Val::Text(s)), What::Choice(all)) if all.contains(s) => Val::Text(s.clone()),
            _ => self.first.clone(),
        }
    }
}
/// For presets: blocks as texts, since their numbers change with the game's version.
pub fn save(chosen: &Chosen, states: &States) -> serde_json::Value {
    let one = |v: &Val| match v {
        Val::Number(n) => json!(n),
        Val::Switch(b) => json!(b),
        Val::Text(s) => json!(s),
        Val::Block(None) => json!({ "block": null }),
        Val::Block(Some(s)) => json!({ "block": states.text(*s) }),
        Val::Blocks(l) => l.iter().map(|(s, n)| json!({ "block": states.text(*s), "share": n })).collect(),
    };
    chosen.iter().map(|(k, v)| (k.clone(), one(v))).collect::<serde_json::Map<_, _>>().into()
}
pub fn load(v: &serde_json::Value, states: &States) -> Chosen {
    let state = |v: &serde_json::Value| v["block"].as_str().map(|b| states.parse(b).unwrap_or(AIR));
    let one = |v: &serde_json::Value| {
        Some(match v {
            serde_json::Value::Number(n) => Val::Number(n.as_f64()?),
            serde_json::Value::Bool(b) => Val::Switch(*b),
            serde_json::Value::String(s) => Val::Text(s.clone()),
            serde_json::Value::Array(l) => Val::Blocks(l.iter().filter_map(|e| Some((state(e)?, e["share"].as_f64().unwrap_or(1.0) as f32))).collect()),
            v @ serde_json::Value::Object(_) => Val::Block(state(v)),
            serde_json::Value::Null => return None,
        })
    };
    v.as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), one(v)?))).collect()
}
