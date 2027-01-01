//! Which computers and turtles can manage which, what they ask of each other, and which players may use them.
//!
//! A computer sees whatever its modems reach. It manages those that were given the same password, and through
//! them others farther away. What they send each other goes from here to the computer it's for: it doesn't travel
//! on a modem channel, where any program could read it or make one up. Lua's side is `lua/apis/remote.lua`.
//!
//! A computer belongs to the player who placed it, or to the first who opens it. They use it freely; once it has a password
//! others have to type it, once. A network has one password: its owner's other computers in reach take it by themselves.
//! Nothing here needs the game.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::computers::addon::{Computer, Peripheral, Power, Value};

use crate::ground::Disc;

/// Between two passwords tried on one computer.
const TRY_AGAIN: Duration = Duration::from_secs(2);
/// How long after a program last looked the network is kept fresh for it.
const WATCHED: Duration = Duration::from_secs(5);
/// How far a wireless modem reaches, which is how much land it shows, and what a computer without one shows.
const REACH: i32 = 64;
const REACH_ALONE: i32 = 16;
const MAX_PASSWORD: usize = 64;
/// The most bytes in one request or answer, and the most of them waiting to go.
const MAX_BYTES: usize = 32 * 1024;
const MAX_WAITING: usize = 512;
/// The most devices one computer is told of.
const MAX_LISTED: usize = 128;
/// How many times a computer that hasn't said its password is asked for it.
const ASKS: u8 = 5;
/// How long a computer may take to have its number after it's placed.
const PLACED: Duration = Duration::from_secs(10);

struct Key {
    password: String,
    /// When it last got one that isn't empty: taking it away doesn't make the next try sooner.
    tried: Option<Instant>,
}

#[derive(Default)]
pub struct Net {
    nodes: HashMap<u32, Computer>,
    keys: HashMap<u32, Key>,
    /// The ones that said it themselves since the world opened, and how often the others were asked.
    said: HashSet<u32>,
    asked: HashMap<u32, u8>,
    /// The ones that tell others where they are, for GPS.
    gps: HashSet<u32>,
    /// What each turtle's command is doing, as its panel says.
    states: HashMap<u32, Vec<(Value, Value)>>,
    /// The floppy disks beside each one, as it says itself.
    disks: HashMap<u32, Value>,
    watched: Option<Instant>,
    /// Whose each computer is.
    owners: HashMap<u32, u128>,
    /// The passwords each player has typed.
    known: HashSet<(u128, String)>,
    /// Computers just placed, until they have a number.
    placed: Vec<(String, [i32; 3], u128, Instant)>,
    /// Who sees a lock now, what they were last told of it, and what to tell them.
    locks: HashMap<(u128, u32), i32>,
    news: Vec<(u128, u32, i32)>,
    guessed: HashMap<u128, Instant>,
    /// Something `save` keeps has changed.
    dirty: bool,
    /// Where each player is, and who used each computer last.
    people: HashMap<u128, (String, [i32; 3])>,
    users: HashMap<u32, u128>,
    /// Events for computers, and what to do to their power.
    out: Vec<(u32, Vec<Value>)>,
    power: Vec<(u32, Power)>,
}

pub static NET: Mutex<Option<Net>> = Mutex::new(None);

pub fn with<R>(f: impl FnOnce(&mut Net) -> R) -> R {
    f(NET.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

/// How far a device is: modems on the way to it, and blocks (none in another dimension).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Way {
    hops: u32,
    /// The device the signal comes through last.
    via: u32,
    distance: Option<f64>,
}

fn text(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) => Some(s.iter().map(|&b| b as char).collect()),
        _ => None,
    }
}
fn id(v: Option<&Value>) -> Option<u32> {
    match v {
        Some(Value::Number(n)) if *n >= 0.0 => Some(*n as u32),
        _ => None,
    }
}
fn bytes(v: &Value) -> usize {
    match v {
        Value::String(s) => s.len() + 8,
        Value::Table(pairs) => pairs.iter().map(|(k, v)| bytes(k) + bytes(v)).sum::<usize>() + 8,
        _ => 8,
    }
}
fn no(why: &str) -> Vec<Value> {
    vec![Value::Nil, Value::str(why)]
}
fn table<const N: usize>(pairs: [(&str, Value); N]) -> Vec<(Value, Value)> {
    pairs.into_iter().filter(|p| p.1 != Value::Nil).map(|(k, v)| (Value::str(k), v)).collect()
}
/// A label as the computer itself has it: one byte for each character.
fn label(c: &Computer) -> Value {
    c.label.as_ref().map_or(Value::Nil, |l| Value::String(l.chars().map(|c| u8::try_from(c as u32).unwrap_or(b'?')).collect()))
}

impl Net {
    /// Lua called the device, if it's one of these.
    pub fn call(&mut self, me: u32, method: &str, args: &[Value]) -> Option<Result<Vec<Value>, String>> {
        Some(Ok(match method {
            "net_join" => self.join_all(me, text(args.first()).unwrap_or_default(), args.get(1).is_some_and(Value::truthy)),
            "net_list" => self.list(me),
            "net_send" => self.send(me, args),
            "net_answer" => self.answer(me, args),
            "net_pair" => self.pair(me, args),
            "net_power" => self.set_power(me, args),
            "net_gps" => self.set_gps(me, args),
            "net_state" => self.set_state(me, args.first()),
            "net_disks" => self.set_disks(me, args.first()),
            "net_where" => self.nodes.get(&me).map_or(vec![Value::Nil], |n| n.pos.iter().map(|&v| Value::from(v)).collect()),
            "net_user" => vec![self.users.get(&me).map_or(Value::Nil, |p| Value::str(&format!("{p:032x}")))],
            "net_person" => self.person(me, args),
            _ => return None,
        }))
    }

    // People ----------------------------------------------------------------------------------------------

    /// A player did something on a computer.
    pub fn used(&mut self, computer: u32, player: u128) {
        self.users.insert(computer, player);
    }
    /// The dimensions that have a loaded computer.
    pub fn dimensions(&self) -> Vec<&'static str> {
        let all: HashSet<&'static str> = self.nodes.values().map(|n| n.dimension).collect();
        all.into_iter().collect()
    }
    /// Where they all are now.
    pub fn people<S: Into<String>>(&mut self, all: impl Iterator<Item = (u128, S, [i32; 3])>) {
        self.people = all.map(|(id, dimension, at)| (id, (dimension.into(), at))).collect();
    }
    /// net_person(id): where a player is, for a turtle that goes to them; or nil and why not. Only its owner, or who used it or
    /// another of its network last: nobody else can be followed.
    fn person(&self, me: u32, args: &[Value]) -> Vec<Value> {
        let Some(who) = text(args.first()).and_then(|t| u128::from_str_radix(&t, 16).ok()) else { return no("Nobody called") };
        let known = self.owners.get(&me) == Some(&who) || self.users.iter().any(|(c, p)| *p == who && (*c == me || self.together(me, *c)));
        if !known {
            return no("I don't know who called: call me again");
        }
        match (self.people.get(&who), self.nodes.get(&me)) {
            (Some((dimension, at)), Some(node)) if dimension == node.dimension => at.iter().map(|&v| Value::from(v)).collect(),
            _ => no("I lost you"),
        }
    }

    /// net_join(password, all): `join`, and with `all` the devices it manages change with it.
    fn join_all(&mut self, me: u32, password: String, all: bool) -> Vec<Value> {
        let ours: Vec<u32> = match all && !password.is_empty() {
            true => self.ways(me).into_keys().filter(|id| self.together(me, *id) && self.nodes[id].on).collect(),
            false => Vec::new(),
        };
        let done = self.join(me, password.clone());
        if done.len() == 1 {
            ours.into_iter().for_each(|id| drop(self.give(id, &password)));
        }
        done
    }

    /// Another computer's password is this from now on. It hears "mainframe_net", "pair", password.
    fn give(&mut self, to: u32, password: &str) -> Vec<Value> {
        let told = self.event(to, vec![Value::str("pair"), Value::str(password)]);
        if told.len() == 1 {
            self.keys.insert(to, Key { password: password.to_string(), tried: None });
            self.dirty = true;
        }
        told
    }

    /// A computer's password, if it has one.
    fn key(&self, id: u32) -> Option<&str> {
        self.keys.get(&id).map(|k| k.password.as_str()).filter(|p| !p.is_empty())
    }
    fn same_owner(&self, a: u32, b: u32) -> bool {
        self.owners.contains_key(&a) && self.owners.get(&a) == self.owners.get(&b)
    }

    /// net_join(password): from now on this computer's password is that; an empty one is none.
    fn join(&mut self, me: u32, password: String) -> Vec<Value> {
        if password.chars().count() > MAX_PASSWORD {
            return no("That password is too long");
        }
        if password.contains(char::is_control) {
            return no("A password can't have that");
        }
        self.said.insert(me);
        let before = self.keys.get(&me);
        if before.is_some_and(|k| k.password == password) {
            return vec![Value::Bool(true)];
        }
        let mut tried = before.and_then(|k| k.tried);
        if !password.is_empty() {
            if tried.is_some_and(|at| at.elapsed() < TRY_AGAIN) {
                return no("Wait a moment before another password");
            }
            tried = Some(Instant::now());
        }
        self.keys.insert(me, Key { password, tried });
        self.dirty = true;
        vec![Value::Bool(true)]
    }

    /// net_gps(on): this computer is a GPS base from now on, or no longer. The part of it beside the shell hears
    /// "mainframe_net", "gps", on.
    fn set_gps(&mut self, me: u32, args: &[Value]) -> Vec<Value> {
        let on = args.first().is_some_and(Value::truthy);
        if on { self.gps.insert(me) } else { self.gps.remove(&me) };
        self.event(me, vec![Value::str("gps"), on.into()])
    }
    fn is_base(&self, c: &Computer) -> Value {
        let modem = c.peripherals.iter().any(|p| p.kind == "modem");
        if c.on && modem && self.gps.contains(&c.id) { Value::Bool(true) } else { Value::Nil }
    }

    /// What this computer is to GPS: 0 nothing, 1 a base that waits for others, 2 one of four that aren't in one plane
    /// and hear each other.
    pub fn station(&self, me: u32) -> i32 {
        let Some(node) = self.nodes.get(&me).filter(|n| self.is_base(n) != Value::Nil) else { return 0 };
        let bases = node.reaches.iter().filter_map(|(id, _)| self.nodes.get(id)).filter(|n| n.dimension == node.dimension && self.is_base(n) != Value::Nil);
        let at: Vec<[i64; 3]> = bases.map(|n| std::array::from_fn(|i| i64::from(n.pos[i] - node.pos[i]))).take(32).collect();
        let solid = |a: [i64; 3], b: [i64; 3], c: [i64; 3]| {
            a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0]) != 0
        };
        let n = at.len();
        let whole = (0..n).any(|i| (i + 1..n).any(|j| (j + 1..n).any(|k| solid(at[i], at[j], at[k]))));
        1 + i32::from(whole)
    }

    /// Whether two computers were given the same password.
    fn together(&self, a: u32, b: u32) -> bool {
        match (self.key(a), self.key(b)) {
            (None, None) => self.beside(a, b),
            (a, b) => a == b,
        }
    }
    /// Two of the same player's against each other: they need no password while neither has one.
    fn beside(&self, a: u32, b: u32) -> bool {
        self.same_owner(a, b) && self.nodes.get(&a).zip(self.nodes.get(&b)).is_some_and(|(a, b)| touching(a, b))
    }

    /// Everything `me` reaches: what its modems do, and what those of its own devices do, one after another.
    fn ways(&self, me: u32) -> HashMap<u32, Way> {
        let mut ways = HashMap::new();
        let mut next = VecDeque::from([(me, 0)]);
        while let Some((at, hops)) = next.pop_front() {
            let Some(node) = self.nodes.get(&at) else { continue };
            // Side by side they need no modem.
            let beside = self.nodes.values().filter(|n| touching(node, n)).map(|n| (n.id, Some(1.0)));
            for (to, distance) in &beside.chain(node.reaches.iter().copied()).collect::<Vec<_>>() {
                if *to == me || ways.contains_key(to) {
                    continue;
                }
                let Some(other) = self.nodes.get(to) else { continue };
                let ours = self.together(me, *to);
                // Past the first modem only one's own devices are any business of ours.
                if hops > 0 && !ours {
                    continue;
                }
                let distance = if hops == 0 { *distance } else { self.nodes.get(&me).and_then(|m| apart(m, other)) };
                ways.insert(*to, Way { hops: hops + 1, via: at, distance });
                if ours && other.on {
                    next.push_back((*to, hops + 1));
                }
            }
        }
        ways
    }

    /// net_list(): this computer, and a list of the others.
    fn list(&mut self, me: u32) -> Vec<Value> {
        self.watched = Some(Instant::now());
        let Some(node) = self.nodes.get(&me) else { return vec![Value::Nil] };
        let mut mine = describe(node);
        mine.extend(self.state(node));
        let modem = node.peripherals.iter().any(|p| p.kind == "modem");
        mine.extend(table([("modem", modem.into()), ("password", self.together(me, me).into()), ("gps", self.is_base(node))]));
        let mut all: Vec<(u32, Way)> = self.ways(me).into_iter().collect();
        all.sort_by(|a, b| (a.1.distance.unwrap_or(f64::MAX)).total_cmp(&b.1.distance.unwrap_or(f64::MAX)).then(a.0.cmp(&b.0)));
        let others = all.into_iter().take(MAX_LISTED).map(|(id, way)| {
            let node = &self.nodes[&id];
            let ours = self.together(me, id);
            // Of somebody else's there's only what one would see walking up to it.
            let mut out = if ours { describe(node) } else { brief(node) };
            if ours {
                out.extend(self.state(node));
            }
            out.extend(table([
                ("mine", ours.into()),
                ("locked", (!ours && self.key(id).is_some()).into()),
                ("own", self.same_owner(me, id).into()),
                ("hops", Value::from(way.hops)),
                ("via", Value::from(way.via)),
                ("touching", touching(&self.nodes[&me], node).into()),
                ("gps", if ours { self.is_base(node) } else { Value::Nil }),
                ("distance", way.distance.map_or(Value::Nil, Value::Number)),
            ]));
            // Which side of this computer it's on is plain to see, whoever it is.
            let me = &self.nodes[&me];
            if touching(me, node) {
                let side = |i: usize| Value::from(node.pos[i] - me.pos[i]);
                out.extend(table([("dx", side(0)), ("dy", side(1)), ("dz", side(2))]));
            }
            Value::Table(out)
        });
        vec![Value::Table(mine), Value::list(others)]
    }

    /// Whether `me` may ask something of `to` now, or why not.
    fn set_state(&mut self, me: u32, state: Option<&Value>) -> Vec<Value> {
        let Some(Value::Table(all)) = state else { return Vec::new() };
        let kept = ["running", "last", "said", "asks", "failed"].iter().filter_map(|name| {
            let value = match &all.iter().find(|(k, _)| k.as_str() == Some(name))?.1 {
                Value::String(s) => Value::String(s.iter().take(400).copied().collect()),
                Value::Bool(b) => Value::Bool(*b),
                _ => return None,
            };
            Some((Value::str(name), value))
        });
        let mut kept: Vec<_> = kept.collect();
        // What it does next: paths. What its slots are for: "12 fuel minecraft:coal".
        for (name, most) in [("queue", 20), ("marks", 16)] {
            if let Some((_, Value::Table(list))) = all.iter().find(|(k, _)| k.as_str() == Some(name)) {
                let texts = list.iter().take(most).filter_map(|(_, text)| match text {
                    Value::String(s) => Some(Value::String(s.iter().take(100).copied().collect())),
                    _ => None,
                });
                kept.push((Value::str(name), Value::list(texts)));
            }
        }
        self.states.insert(me, kept);
        Vec::new()
    }
    fn state(&self, node: &Computer) -> Vec<(Value, Value)> {
        let mut all = self.states.get(&node.id).filter(|_| node.on).cloned().unwrap_or_default();
        all.extend(self.disks.get(&node.id).filter(|_| node.on).map(|d| (Value::str("disks"), d.clone())));
        all
    }
    /// net_disks({ { path, name } }): the disks in this computer's drives.
    fn set_disks(&mut self, me: u32, list: Option<&Value>) -> Vec<Value> {
        let Some(Value::Table(all)) = list else { return Vec::new() };
        let disks = all.iter().take(6).filter_map(|(_, disk)| {
            let Value::Table(disk) = disk else { return None };
            let part = |name: &str| match &disk.iter().find(|(k, _)| k.as_str() == Some(name))?.1 {
                Value::String(s) => Some(Value::String(s.iter().take(32).copied().collect())),
                _ => None,
            };
            Some(Value::Table(table([("path", part("path")?), ("name", part("name")?)])))
        });
        self.disks.insert(me, Value::list(disks));
        Vec::new()
    }
    /// A computer started over: its command is gone.
    pub fn reset(&mut self, computer: u32) {
        self.states.remove(&computer);
        self.disks.remove(&computer);
    }
    /// Whether a computer reaches a turtle it can manage, or one of its owner's stands against it.
    pub fn turtles(&self, me: u32) -> bool {
        self.ways(me).keys().any(|id| self.nodes.get(id).is_some_and(|n| n.turtle.is_some()) && (self.together(me, *id) || self.beside(me, *id)))
    }

    fn may(&self, me: u32, to: u32) -> Result<&Computer, &'static str> {
        let node = self.ways(me).contains_key(&to).then(|| self.nodes.get(&to)).flatten().ok_or("No signal")?;
        if self.together(me, to) { Ok(node) } else { Err("It has another password") }
    }

    fn event(&mut self, to: u32, args: Vec<Value>) -> Vec<Value> {
        if self.out.len() >= MAX_WAITING {
            return no("The network is busy");
        }
        if args.iter().map(bytes).sum::<usize>() > MAX_BYTES {
            return no("That's too long to send");
        }
        self.out.push((to, args));
        vec![Value::Bool(true)]
    }

    /// net_send(to, request, what, ...): the other computer gets the event "mainframe_net", "do", from, request, what, ...
    fn send(&mut self, me: u32, args: &[Value]) -> Vec<Value> {
        let Some(to) = id(args.first()) else { return no("No signal") };
        match self.may(me, to) {
            Err(why) => return no(why),
            Ok(node) if !node.on => return no("It's off"),
            Ok(_) => {}
        }
        let mut event = vec![Value::str("do"), Value::from(me)];
        event.extend(args[1..].iter().cloned());
        self.event(to, event)
    }

    /// net_answer(to, request, ok, ...): the same back, as "answer".
    fn answer(&mut self, me: u32, args: &[Value]) -> Vec<Value> {
        let Some(to) = id(args.first()).filter(|to| self.together(me, *to)) else { return no("No signal") };
        let mut event = vec![Value::str("answer"), Value::from(me)];
        event.extend(args[1..].iter().cloned());
        self.event(to, event)
    }

    /// net_pair(to, its password): give this computer's password to another, that leaves its own network if it's on one.
    /// The same player's is given it at once. Of the others, one without a password has to touch this computer, and one
    /// with one needs it told.
    fn pair(&mut self, me: u32, args: &[Value]) -> Vec<Value> {
        let Some(password) = self.key(me).map(str::to_string) else { return no("This computer has no password yet") };
        let there = id(args.first()).filter(|to| self.ways(me).contains_key(to)).and_then(|to| self.nodes.get(&to));
        let Some(other) = there else { return no("No signal") };
        let (to, on, beside) = (other.id, other.on, self.nodes.get(&me).is_some_and(|m| touching(m, other)));
        if !self.same_owner(me, to) && !self.together(me, to) {
            match self.key(to).map(str::to_string) {
                None if !beside => return no("It isn't against this computer"),
                None => {}
                Some(its) => {
                    let Some(told) = text(args.get(1)) else { return no("It has another password") };
                    let key = self.keys.get_mut(&me).expect("it has a password");
                    if key.tried.is_some_and(|at| at.elapsed() < TRY_AGAIN) {
                        return no("Wait a moment before another password");
                    }
                    key.tried = Some(Instant::now());
                    if told != its {
                        return no("That isn't its password");
                    }
                }
            }
        }
        if !on {
            return no("It's off");
        }
        self.give(to, &password)
    }

    /// net_power(to, "on" or "off" or "reboot").
    fn set_power(&mut self, me: u32, args: &[Value]) -> Vec<Value> {
        let power = match text(args.get(1)).as_deref() {
            Some("on") => Power::On,
            Some("off") => Power::Off,
            Some("reboot") => Power::Reboot,
            _ => return no("on, off or reboot"),
        };
        let Some(to) = id(args.first()) else { return no("No signal") };
        // One that touches this computer can be turned on by whoever is there, as by opening it.
        let there = power == Power::On && self.nodes.get(&me).zip(self.nodes.get(&to)).is_some_and(|(a, b)| touching(a, b));
        if let Err(why) = self.may(me, to)
            && !there
        {
            return no(why);
        }
        if self.power.len() < MAX_WAITING {
            self.power.push((to, power));
        }
        vec![Value::Bool(true)]
    }

    /// Whether a player at `me` may move the items of `to`, or why not; and whether they touch: then it needs no modem.
    pub fn items(&self, me: u32, to: u32) -> Result<bool, &'static str> {
        // On its own screen the player stands before it.
        let node = if me == to { self.nodes.get(&me).ok_or("No signal")? } else { self.may(me, to)? };
        if node.turtle.is_none() {
            return Err("It carries nothing");
        }
        Ok(me == to || self.nodes.get(&me).is_some_and(|m| touching(m, node)))
    }

    /// Where the map of `me` looks down from, and the land its own devices see: as far as their modems reach.
    pub fn land(&self, me: u32) -> Option<(&'static str, [i32; 3], Vec<Disc>)> {
        let node = self.nodes.get(&me)?;
        let disc = |c: &Computer| {
            let modem = c.peripherals.iter().any(|p| p.kind == "modem");
            Disc { x: c.pos[0], z: c.pos[2], reach: if modem { REACH } else { REACH_ALONE } }
        };
        let ours = self.ways(me).into_keys().filter(|id| self.together(me, *id)).map(|id| &self.nodes[&id]);
        let ours = ours.filter(|c| c.on && c.dimension == node.dimension).map(disc);
        Some((node.dimension, node.pos, std::iter::once(disc(node)).chain(ours).collect()))
    }

    // The game's side ------------------------------------------------------------------------------------

    /// Whether to look at the computers again on this tick: often while somebody watches.
    pub fn due(&self, tick: u64) -> bool {
        tick.is_multiple_of(if self.watched.is_some_and(|at| at.elapsed() < WATCHED) { 4 } else { 20 })
    }

    /// The loaded computers, as they are now.
    pub fn update(&mut self, computers: Vec<Computer>) {
        self.nodes = computers.into_iter().map(|c| (c.id, c)).collect();
        // One that carried on from a save doesn't start over, and so didn't say its password, nor that it's a GPS base.
        self.asked.retain(|id, _| self.nodes.contains_key(id));
        for (id, _) in self.nodes.iter().filter(|(id, c)| c.on && !self.said.contains(id)) {
            let asks = self.asked.entry(*id).or_default();
            if *asks < ASKS {
                *asks += 1;
                self.out.push((*id, vec![Value::str("join")]));
            }
        }
        for (dimension, pos, player, at) in std::mem::take(&mut self.placed).into_iter().filter(|p| p.3.elapsed() < PLACED) {
            match self.nodes.values().find(|n| n.dimension == dimension && n.pos == pos).map(|n| n.id) {
                Some(id) => self.own(id, player),
                None => self.placed.push((dimension, pos, player, at)),
            }
        }
        self.inherit();
    }

    /// A computer without a password takes that of its owner's network, if it reaches it. Not one it was taken from by hand.
    fn inherit(&mut self) {
        let mut new: Vec<u32> = self.nodes.values().filter(|n| n.on && self.keys.get(&n.id).is_some_and(|k| k.password.is_empty() && k.tried.is_none())).map(|n| n.id).collect();
        new.sort_unstable();
        for id in new {
            let node = &self.nodes[&id];
            let near = self.nodes.values().filter(|n| touching(node, n)).map(|n| (n.id, 1.0));
            let far = node.reaches.iter().map(|(id, d)| (*id, d.unwrap_or(f64::MAX)));
            let ours = near.chain(far).filter(|(other, _)| self.key(*other).is_some() && self.same_owner(id, *other));
            if let Some(password) = ours.min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0))).and_then(|(other, _)| self.key(other)) {
                let password = password.to_string();
                self.give(id, &password);
            }
        }
    }

    // Whose they are -------------------------------------------------------------------------------------

    /// A player placed a computer there.
    pub fn place(&mut self, dimension: &str, pos: [i32; 3], player: u128) {
        self.placed.push((dimension.to_string(), pos, player, Instant::now()));
    }

    /// The computer is this player's, if it was nobody's.
    pub fn own(&mut self, computer: u32, player: u128) {
        if let std::collections::hash_map::Entry::Vacant(e) = self.owners.entry(computer) {
            e.insert(player);
            self.dirty = true;
        }
    }

    pub fn may_use(&self, player: u128, computer: u32) -> bool {
        let Some(password) = self.key(computer) else { return true };
        self.owners.get(&computer).is_none_or(|o| *o == player) || self.known.contains(&(player, password.to_string()))
    }

    /// Whether a computer may have the files of a turtle against it, its password among them.
    pub fn may_mount(&self, computer: u32, turtle: u32) -> bool {
        self.key(turtle).is_none() || self.together(computer, turtle) || self.same_owner(computer, turtle)
    }

    /// A player typed a password at a lock.
    pub fn unlock(&mut self, player: u128, computer: u32, told: &str) {
        let Some(password) = self.key(computer).filter(|_| !self.may_use(player, computer)).map(str::to_string) else { return };
        let soon = self.guessed.get(&player).is_some_and(|at| at.elapsed() < TRY_AGAIN);
        if !soon {
            self.guessed.insert(player, Instant::now());
            if told == password {
                self.known.insert((player, password));
                self.dirty = true;
                return;
            }
        }
        self.news.push((player, computer, if soon { 3 } else { 2 }));
    }

    /// The viewers that may see their computer, and what to tell of locks: 0 it's open, 1 it needs the password, 2 that
    /// wasn't it, 3 too soon after another.
    pub fn gate(&mut self, viewers: &[(u128, u32)]) -> (Vec<(u128, u32)>, Vec<(u128, u32, i32)>) {
        self.locks.retain(|key, _| viewers.contains(key));
        let (mut open, mut news) = (Vec::new(), std::mem::take(&mut self.news));
        for &(player, computer) in viewers {
            if self.may_use(player, computer) {
                open.push((player, computer));
                if self.locks.remove(&(player, computer)).is_some() {
                    news.push((player, computer, 0));
                }
            } else if self.locks.insert((player, computer), 1).is_none() {
                news.push((player, computer, 1));
            }
        }
        (open, news)
    }

    /// A player opens a computer again: they are told again.
    pub fn forget(&mut self, player: u128, computer: u32) {
        self.locks.remove(&(player, computer));
    }

    /// What to keep with the world, if it changed: a line for each computer and each password a player typed. The computers'
    /// own files beside it have the same passwords.
    pub fn save(&mut self) -> Option<String> {
        if !std::mem::take(&mut self.dirty) {
            return None;
        }
        let ids: std::collections::BTreeSet<u32> = self.owners.keys().chain(self.keys.keys()).copied().collect();
        let computers = ids.into_iter().map(|id| {
            let owner = self.owners.get(&id).map_or("-".to_string(), |o| format!("{o:032x}"));
            format!("computer {id} {owner} {}\n", self.key(id).unwrap_or_default())
        });
        let mut known: Vec<String> = self.known.iter().map(|(player, password)| format!("knows {player:032x} {password}\n")).collect();
        known.sort_unstable();
        Some(computers.chain(known).collect())
    }

    /// What `save` gave. What is already known since is newer.
    pub fn load(&mut self, saved: &str) {
        for line in saved.lines() {
            if let Some(rest) = line.strip_prefix("computer ") {
                let mut parts = rest.splitn(3, ' ');
                let Some(id) = parts.next().and_then(|n| n.parse().ok()) else { continue };
                if let Some(owner) = parts.next().and_then(|o| u128::from_str_radix(o, 16).ok()) {
                    self.owners.entry(id).or_insert(owner);
                }
                if let Some(password) = parts.next().filter(|p| !p.is_empty()) {
                    self.keys.entry(id).or_insert(Key { password: password.to_string(), tried: None });
                }
            } else if let Some((player, password)) = line.strip_prefix("knows ").and_then(|r| r.split_once(' ')) {
                if let Ok(player) = u128::from_str_radix(player, 16) {
                    self.known.insert((player, password.to_string()));
                }
            }
        }
    }

    /// What to do now: the events "mainframe_net" to queue, and the power to change.
    pub fn take(&mut self) -> (Vec<(u32, Vec<Value>)>, Vec<(u32, Power)>) {
        (std::mem::take(&mut self.out), std::mem::take(&mut self.power))
    }
}

fn touching(a: &Computer, b: &Computer) -> bool {
    a.dimension == b.dimension && (0..3).map(|i| (a.pos[i] - b.pos[i]).abs()).sum::<i32>() == 1
}

fn apart(a: &Computer, b: &Computer) -> Option<f64> {
    let square = |i: usize| f64::from(a.pos[i] - b.pos[i]).powi(2);
    (a.dimension == b.dimension).then(|| (square(0) + square(1) + square(2)).sqrt())
}

fn brief(c: &Computer) -> Vec<(Value, Value)> {
    table([("id", Value::from(c.id)), ("label", label(c)), ("turtle", c.turtle.is_some().into()), ("on", c.on.into())])
}

fn describe(c: &Computer) -> Vec<(Value, Value)> {
    let mut out = brief(c);
    let side = |p: &Peripheral| {
        let at = |i: usize| p.pos.map_or(Value::Nil, |pos| Value::from(pos[i]));
        Value::Table(table([("side", Value::str(p.side)), ("type", Value::str(p.kind)), ("x", at(0)), ("y", at(1)), ("z", at(2))]))
    };
    out.extend(table([
        ("x", Value::from(c.pos[0])),
        ("y", Value::from(c.pos[1])),
        ("z", Value::from(c.pos[2])),
        ("dimension", Value::str(c.dimension)),
        ("front", Value::str(c.front)),
        ("peripherals", Value::list(c.peripherals.iter().map(side))),
    ]));
    if let Some(t) = &c.turtle {
        let items = t.slots.iter().enumerate().filter_map(|(i, s)| s.as_ref().map(|s| (i, s)));
        let items = items.map(|(i, s)| {
            Value::Table(table([("slot", Value::from(i as i32 + 1)), ("name", Value::str(&s.item)), ("count", Value::from(s.count))]))
        });
        out.extend(table([
            ("facing", Value::str(t.facing.name())),
            ("fuel", Value::from(t.fuel)),
            ("fuelLimit", Value::from(t.fuel_limit)),
            ("speed", Value::from(t.times() as u32)),
            ("processor", t.processor.as_ref().map_or(Value::Nil, |s| Value::str(&s.item))),
            ("anchor", t.anchor.as_ref().map_or(Value::Nil, |s| Value::str(&s.item))),
            ("selected", Value::from(t.selected as i32 + 1)),
            ("left", t.left.as_ref().map_or(Value::Nil, |s| Value::str(&s.item))),
            ("right", t.right.as_ref().map_or(Value::Nil, |s| Value::str(&s.item))),
            ("items", Value::list(items)),
        ]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Computers along a line, a modem's 64 blocks each.
    fn line(at: &[(u32, i32)]) -> Vec<Computer> {
        at.iter()
            .map(|&(id, x)| Computer {
                id,
                label: None,
                on: true,
                dimension: "minecraft:overworld",
                pos: [x, 64, 0],
                front: "north",
                turtle: None,
                peripherals: vec![Peripheral { side: "top", kind: "modem", pos: None }],
                reaches: at.iter().filter(|o| o.0 != id && (o.1 - x).abs() <= 64).map(|o| (o.0, Some(f64::from((o.1 - x).abs())))).collect(),
            })
            .collect()
    }
    fn net(at: &[(u32, i32)], passwords: &[(u32, &str)]) -> Net {
        let mut net = Net::default();
        for (id, password) in passwords {
            assert_eq!(net.join(*id, (*password).into()), [Value::Bool(true)]);
        }
        net.update(line(at));
        net.take();
        net
    }
    #[test]
    fn the_same_players_side_by_side_need_no_password() {
        let mut net = net(&[(1, 0), (2, 1), (3, 2), (4, -1)], &[]);
        for (id, player) in [(1, 7), (2, 7), (3, 7), (4, 8)] {
            net.own(id, player);
        }
        assert!(net.together(1, 2) && !net.together(1, 1));
        assert!(!net.together(1, 3) && !net.together(1, 4), "not against it, and somebody else's");
        net.join(2, "secret".into());
        assert!(!net.together(1, 2), "one with a password asks for it");
    }

    fn listed(net: &mut Net, me: u32) -> Vec<(u32, bool, u32, bool)> {
        let all = net.list(me);
        let get = |v: &Value, k: &str| v.field(k).cloned();
        let number = |v: Option<Value>| v.and_then(|v| v.as_number()).unwrap() as u32;
        all[1].list_items().into_iter().map(|v| (number(get(v, "id")), get(v, "mine").unwrap().truthy(), number(get(v, "hops")), get(v, "x").is_some())).collect()
    }

    #[test]
    fn it_sees_what_is_near_and_what_its_own_devices_reach() {
        let mut net = net(&[(1, 0), (2, 60), (3, 120), (4, 180), (5, 50), (6, 125)], &[(1, "a"), (2, "a"), (3, "a"), (4, "a"), (5, "b"), (6, "")]);
        // 5 is somebody else's: seen, without where it is. 6 is past the first modem, and not ours: not seen.
        assert_eq!(listed(&mut net, 1), [(5, false, 1, false), (2, true, 1, true), (3, true, 2, true), (4, true, 3, true)]);
        assert_eq!(listed(&mut net, 6).iter().filter(|d| d.1).count(), 0, "no password is nobody's");
        // One that's off carries nothing.
        let mut all = line(&[(1, 0), (2, 60), (3, 120)]);
        all[1].on = false;
        net.update(all);
        assert_eq!(listed(&mut net, 1), [(2, true, 1, true)]);
    }

    #[test]
    fn only_the_same_password_is_obeyed() {
        let mut net = net(&[(1, 0), (2, 10), (3, 20), (4, 500)], &[(1, "a"), (2, "a"), (3, "b"), (4, "a")]);
        let why = |v: Vec<Value>| v.get(1).and_then(Value::as_str).unwrap_or("done").to_string();
        let ask = |to: u32| vec![Value::from(to), Value::from(9), Value::str("forward")];
        assert_eq!(why(net.send(1, &ask(2))), "done");
        assert_eq!(why(net.send(1, &ask(3))), "It has another password");
        assert_eq!(why(net.send(1, &ask(4))), "No signal");
        assert_eq!(why(net.set_power(3, &[Value::from(1), Value::str("off")])), "It has another password");
        assert_eq!(why(net.set_power(2, &[Value::from(1), Value::str("off")])), "done");
        assert_eq!(why(net.answer(3, &ask(1))), "No signal");
        assert_eq!(why(net.send(1, &[Value::from(2), Value::from(1), Value::String(vec![b'x'; MAX_BYTES])])), "That's too long to send");
        let (events, power) = net.take();
        assert_eq!(events, [(2, vec![Value::str("do"), Value::from(1), Value::from(9), Value::str("forward")])]);
        assert_eq!(power, [(1, Power::Off)]);
    }

    #[test]
    fn a_turtle_finds_only_who_uses_its_network() {
        let mut n = net(&[(1, 0), (2, 5), (3, 9)], &[(1, "a"), (2, "a"), (3, "b")]);
        n.people([(7, "minecraft:overworld", [4, 64, -2]), (8, "minecraft:overworld", [1, 1, 1]), (9, "nether", [0; 3])].into_iter());
        let mut ask = |me: u32, who: u128| n.call(me, "net_person", &[Value::str(&format!("{who:032x}"))]).unwrap().unwrap();
        assert_eq!(ask(2, 7)[0], Value::Nil, "nobody called");
        n.used(1, 7);
        n.used(3, 8);
        let mut ask = |me: u32, who: u128| n.call(me, "net_person", &[Value::str(&format!("{who:032x}"))]).unwrap().unwrap();
        assert_eq!(ask(2, 7), [4, 64, -2].map(Value::from));
        assert_eq!((ask(2, 8)[0].clone(), ask(3, 7)[0].clone()), (Value::Nil, Value::Nil), "another network");
        n.used(1, 9);
        assert_eq!(n.call(2, "net_person", &[Value::str("9")]).unwrap().unwrap()[1], Value::str("I lost you"), "in another world");
    }

    #[test]
    fn passwords_are_not_guessed_quickly() {
        let mut net = net(&[(1, 0), (2, 10)], &[(1, "x"), (2, "secret")]);
        assert_eq!(net.join(1, "secret".into()).len(), 2);
        assert!(!net.together(1, 2));
        assert_eq!(net.join(1, "x".into()), [Value::Bool(true)], "the one it has is fine");
        assert_eq!(net.join(1, String::new()), [Value::Bool(true)]);
        assert_eq!(net.join(1, "secret".into()).len(), 2, "none in between doesn't help");
        assert_eq!(net.join(3, String::new()), [Value::Bool(true)]);
        assert_eq!(net.join(3, "secret".into()), [Value::Bool(true)], "the first doesn't wait");
    }

    #[test]
    fn a_computer_that_did_not_say_its_password_is_asked() {
        let mut net = Net::default();
        for _ in 0..10 {
            net.update(line(&[(1, 0)]));
        }
        assert_eq!(net.take().0.len(), usize::from(ASKS));
        net.join(1, String::new());
        net.update(line(&[(1, 0)]));
        assert!(net.take().0.is_empty());
    }

    #[test]
    fn one_beside_needs_no_modem_and_can_be_given_the_password() {
        let mut net = Net::default();
        net.join(1, "a".into());
        net.join(2, "z".into());
        let mut all = line(&[(1, 0), (2, 1), (3, 2)]);
        all.iter_mut().for_each(|c| (c.reaches, c.peripherals) = (vec![], vec![]));
        net.update(all);
        net.take();
        assert_eq!(listed(&mut net, 1), [(2, false, 1, false)]);
        assert_eq!(net.pair(1, &[Value::from(3)]).len(), 2, "not touching");
        assert_eq!(net.pair(3, &[Value::from(2)]).len(), 2, "no password to give");
        assert_eq!(net.set_power(1, &[Value::from(2), Value::str("on")]), [Value::Bool(true)]);
        assert_eq!(net.set_power(1, &[Value::from(2), Value::str("off")]).len(), 2, "it isn't ours yet");
        assert_eq!(net.pair(1, &[Value::from(2)]).len(), 2, "it has its own");
        net.keys.get_mut(&1).unwrap().tried = None;
        assert_eq!(net.pair(1, &[Value::from(2), Value::str("y")]).len(), 2);
        net.keys.get_mut(&1).unwrap().tried = None;
        assert_eq!(net.pair(1, &[Value::from(2), Value::str("z")]), [Value::Bool(true)]);
        assert_eq!(net.take().0, [(2, vec![Value::str("pair"), Value::str("a")])]);
        // Now it's ours, and what touches it can be seen.
        assert_eq!(listed(&mut net, 1), [(2, true, 1, true)]);
        assert_eq!(net.land(1).unwrap().2.iter().map(|d| (d.x, d.reach)).collect::<Vec<_>>(), [(0, 16), (1, 16)]);
    }

    #[test]
    fn the_map_grows_with_our_devices() {
        let net = net(&[(1, 0), (2, 60), (3, 120), (5, 50)], &[(1, "a"), (2, "a"), (3, "a"), (5, "b")]);
        let mut at: Vec<_> = net.land(1).unwrap().2.iter().map(|d| (d.x, d.reach)).collect();
        at.sort_unstable();
        assert_eq!(at, [(0, 64), (60, 64), (120, 64)]);
        assert_eq!(net.ways(1)[&3].via, 2);
    }

    #[test]
    fn its_owner_types_no_password() {
        let mut net = net(&[(1, 0), (2, 10), (3, 20), (4, 200)], &[(1, "a"), (2, ""), (3, "b"), (4, "")]);
        for id in 1..=4 {
            net.own(id, 7);
        }
        net.own(1, 8);
        net.take();
        net.update(line(&[(1, 0), (2, 10), (3, 20), (4, 200)]));
        // The nearest network's password goes to the one without; not out of reach, and not over another's.
        assert_eq!(net.take().0, [(2, vec![Value::str("pair"), Value::str("a")])]);
        assert_eq!((net.key(2), net.key(3), net.key(4)), (Some("a"), Some("b"), None));
        assert_eq!(net.pair(1, &[Value::from(3)]), [Value::Bool(true)], "asked to, that one comes too");
        // A new password reaches all of them.
        net.keys.get_mut(&1).unwrap().tried = None;
        assert_eq!(net.join_all(1, "new".into(), true), [Value::Bool(true)]);
        assert_eq!((net.key(2), net.key(3), net.key(4)), (Some("new"), Some("new"), None));
        // Taken away by hand, it stays without.
        net.keys.get_mut(&2).unwrap().tried = None;
        net.join(2, "x".into());
        net.join(2, String::new());
        net.update(line(&[(1, 0), (2, 10)]));
        assert_eq!(net.key(2), None);
    }

    #[test]
    fn others_type_it_once() {
        let mut net = net(&[(1, 0), (2, 1), (3, 2)], &[(1, "a"), (2, "a"), (3, "")]);
        net.place("minecraft:overworld", [0, 64, 0], 7);
        net.update(line(&[(1, 0), (2, 1), (3, 2)]));
        net.own(2, 7);
        net.own(3, 8);
        assert!(net.may_use(7, 1) && !net.may_use(8, 1) && net.may_use(9, 3), "without a password it's open");
        assert!(!net.may_mount(3, 2) && net.may_mount(1, 2) && net.may_mount(2, 3));
        assert_eq!(net.gate(&[(7, 1), (8, 1)]), (vec![(7, 1)], vec![(8, 1, 1)]));
        net.unlock(8, 1, "b");
        assert_eq!(net.gate(&[(8, 1)]).1, [(8, 1, 2)]);
        net.unlock(8, 1, "a");
        assert_eq!(net.gate(&[(8, 1)]).1, [(8, 1, 3)], "not that soon");
        net.guessed.clear();
        net.unlock(8, 1, "a");
        assert_eq!(net.gate(&[(8, 1)]), (vec![(8, 1)], vec![(8, 1, 0)]));
        assert!(net.may_use(8, 2), "nor for the rest of the network");
        // It's all kept.
        let saved = net.save().unwrap();
        assert_eq!(net.save(), None);
        let mut again = Net::default();
        again.load(&saved);
        assert!(again.may_use(8, 2) && !again.may_use(9, 2) && again.may_use(7, 2) && again.together(1, 2));
        again.update(line(&[(1, 0)]));
        assert_eq!(again.take().0, [(1, vec![Value::str("join")])], "what's kept doesn't tell if it's a GPS base");
        again.join(1, "c".into());
        assert!(!again.may_use(8, 1), "a new password is typed again");
    }
}
