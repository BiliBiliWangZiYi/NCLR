//! Routes of the player's own: places taken one after the other, each shown when the one before
//! is reached, and the way to one place alone.

use crate::json::{Json, quoted};
use crate::ui::World;

pub const FILE: &str = "routes.json";
type Block = [i32; 3];
/// How near a place is reached.
const THERE: f64 = 3.0;
/// How many a route may have.
const MOST: usize = 500;

/// What `/hql route` is asked.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Help,
    Add,
    Remove,
    Clear,
    Next,
    Back,
    Start,
    Stop,
    Paste,
    Copy,
    Save(String),
    Load(String),
}
/// `/hql route add`, and the like.
pub fn order(command: &str) -> Option<Order> {
    let words: Vec<_> = command.trim().trim_start_matches('/').split_whitespace().collect();
    if words.len() < 2 || !words[0].eq_ignore_ascii_case("hql") || !words[1].eq_ignore_ascii_case("route") {
        return None;
    }
    let name = || words.get(3).map(|n| n.to_lowercase());
    Some(match words.get(2).map(|w| w.to_lowercase()).as_deref() {
        Some("add") => Order::Add,
        Some("remove") => Order::Remove,
        Some("clear") => Order::Clear,
        Some("next") => Order::Next,
        Some("back") => Order::Back,
        Some("start") => Order::Start,
        Some("stop") => Order::Stop,
        Some("paste") => Order::Paste,
        Some("copy") => Order::Copy,
        Some("save") => name().map_or(Order::Help, Order::Save),
        Some("load") => name().map_or(Order::Help, Order::Load),
        _ => Order::Help,
    })
}
/// `/hql way onyx`: the place asked for, or `stop`.
pub fn way(command: &str) -> Option<String> {
    let command = command.trim().trim_start_matches('/');
    let rest = command.get(..7).filter(|c| c.eq_ignore_ascii_case("hql way")).map(|_| &command[7..])?;
    (rest.is_empty() || rest.starts_with(' ')).then(|| rest.trim().to_owned())
}

/// The places of a text: the lists other mods share, or three numbers a line.
pub fn read(text: &str) -> Vec<Block> {
    fn walk(json: &Json, out: &mut Vec<Block>) {
        let number = |key: &str| json.get(key).and_then(Json::number).map(|n| n.floor() as i32);
        if let (Some(x), Some(y), Some(z)) = (number("x"), number("y"), number("z")) {
            return out.push([x, y, z]);
        }
        match json {
            Json::List(all) => match all.iter().map(Json::number).collect::<Option<Vec<_>>>().as_deref() {
                Some([x, y, z]) => out.push([x, y, z].map(|n| n.floor() as i32)),
                _ => all.iter().for_each(|j| walk(j, out)),
            },
            Json::Map(all) => all.iter().for_each(|j| walk(&j.1, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    match Json::parse(text.trim()).filter(|j| matches!(j, Json::List(_) | Json::Map(_))) {
        Some(json) => walk(&json, &mut out),
        None => out.extend(text.lines().filter_map(|line| {
            let clean: String = line.chars().map(|c| if c.is_ascii_digit() || matches!(c, '-' | '.') { c } else { ' ' }).collect();
            let all: Vec<f64> = clean.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            (all.len() >= 3).then(|| [all[0], all[1], all[2]].map(|n| n.floor() as i32))
        })),
    }
    out.retain(|[x, y, z]| x.abs() < 30_000 && z.abs() < 30_000 && (-64..=400).contains(y));
    out.truncate(MOST);
    out
}
/// A route as Coleweight and the mods after it write it.
pub fn write(all: &[Block]) -> String {
    let one = |(n, [x, y, z]): (usize, &Block)| format!("{{\"x\":{x},\"y\":{y},\"z\":{z},\"r\":0,\"g\":1,\"b\":0,\"options\":{{\"name\":{}}}}}", n + 1);
    format!("[{}]", all.iter().enumerate().map(one).collect::<Vec<_>>().join(","))
}

#[derive(Default)]
pub struct Routes {
    read: bool,
    saved: Vec<(String, Vec<Block>)>,
    pub places: Vec<Block>,
    at: usize,
    pub runs: bool,
}
impl Routes {
    fn load(&mut self, world: &dyn World) {
        if !std::mem::replace(&mut self.read, true)
            && let Some(Json::Map(all)) = world.load(FILE).and_then(|text| Json::parse(&text))
        {
            let points = |json: &Json| -> Vec<Block> {
                json.list().unwrap_or_default().iter().filter_map(|at| {
                    let at: Vec<_> = at.list()?.iter().filter_map(Json::number).map(|n| n as i32).collect();
                    at.try_into().ok()
                }).collect()
            };
            self.saved = all.iter().map(|(name, json)| (name.clone(), points(json))).collect();
        }
    }
    /// Does what is asked at `feet`: what to say of it, and what goes to the clipboard.
    pub fn order(&mut self, world: &dyn World, order: Order, feet: Block) -> String {
        self.load(world);
        let count = |routes: &Self| format!("{} ({})", world.say("hql.route.has"), routes.places.len());
        match order {
            Order::Help => world.say("hql.route.help"),
            Order::Add => {
                // What one stands on.
                if self.places.len() < MOST {
                    self.places.push([feet[0], feet[1] - 1, feet[2]]);
                }
                self.runs = true;
                count(self)
            }
            Order::Remove => {
                self.places.pop();
                self.at = self.at.min(self.places.len().saturating_sub(1));
                count(self)
            }
            Order::Clear => {
                (self.places, self.at) = (Vec::new(), 0);
                count(self)
            }
            Order::Next | Order::Back if self.places.is_empty() => world.say("hql.route.none"),
            Order::Next => {
                self.at = (self.at + 1) % self.places.len();
                self.now()
            }
            Order::Back => {
                self.at = (self.at + self.places.len() - 1) % self.places.len();
                self.now()
            }
            Order::Start if self.places.is_empty() => world.say("hql.route.none"),
            Order::Start => {
                (self.at, self.runs) = (0, true);
                self.now()
            }
            Order::Stop => {
                self.runs = false;
                world.say("hql.route.stops")
            }
            Order::Paste => {
                let places = world.paste().map(|text| read(&text)).unwrap_or_default();
                if places.is_empty() {
                    return world.say("hql.route.unread");
                }
                (self.places, self.at, self.runs) = (places, 0, true);
                count(self)
            }
            Order::Copy => {
                world.copy(&write(&self.places));
                world.say("hql.route.copied")
            }
            Order::Save(name) => {
                self.saved.retain(|s| s.0 != name);
                self.saved.push((name.clone(), self.places.clone()));
                let one = |(name, all): &(String, Vec<Block>)| {
                    let all: Vec<_> = all.iter().map(|[x, y, z]| format!("[{x},{y},{z}]")).collect();
                    format!("{}:[{}]", quoted(name), all.join(","))
                };
                world.keep(FILE, &format!("{{{}}}", self.saved.iter().map(one).collect::<Vec<_>>().join(",")));
                format!("{name} : {}", count(self))
            }
            Order::Load(name) => {
                let Some((_, places)) = self.saved.iter().find(|s| s.0 == name) else {
                    let all: Vec<_> = self.saved.iter().map(|s| s.0.as_str()).collect();
                    return format!("{} {}", world.say("hql.route.unknown"), all.join(", "));
                };
                (self.places, self.at, self.runs) = (places.clone(), 0, true);
                format!("{name} : {}", count(self))
            }
        }
    }
    fn now(&self) -> String {
        format!("{}/{}", self.at + 1, self.places.len())
    }
    /// The player's feet are at `feet`: the next place shows once this one is reached.
    pub fn track(&mut self, feet: [f64; 3]) {
        if self.runs && self.places.len() > 1 && crate::dwarven::far(self.places[self.at], [feet[0], feet[1] - 0.5, feet[2]]) < THERE {
            self.at = (self.at + 1) % self.places.len();
        }
    }
    /// The one before, the one to go to and the one after, each with its number.
    pub fn shown(&self) -> Vec<(usize, Block)> {
        let count = self.places.len();
        if !self.runs || count == 0 {
            return Vec::new();
        }
        let mut all = vec![self.at];
        for n in [(self.at + 1) % count, (self.at + count - 1) % count] {
            if !all.contains(&n) {
                all.push(n);
            }
        }
        all.into_iter().map(|n| (n + 1, self.places[n])).collect()
    }
}