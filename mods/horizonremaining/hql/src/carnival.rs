//! The games of the Carnival: where to dig for the best fruits, the fish worth the most, the goals
//! left, what the token shops still ask, and the next game at a click.
use crate::compat::ClientCompat as _;

use crate::data::{long, plain};
use crate::digs::{CUBE, edges, sees};
use crate::years::Sheet;
use crate::{Game, etherwarp, on, own_place, paint};
use mod_api::{ClientHost, DrawContext, EntityRef, EquipmentSlot, ItemStack, SubmitCustomGeometryEvent, WorldDepth};
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

type Point = [f64; 3];
type Block = [i32; 3];

/// What a square of the sand may hide: its name, how many there are, the points and its skin.
pub const FRUITS: [(&str, usize, f64, &str); 10] = [
    ("Bomb", 10, 0.0, "a76a2811d1e176a07b6d0a657b910f134896ce30850f6e80c7c83732d85381ea"),
    ("Rum", 5, 0.0, "407b275d28b927b1bf7f6dd9f45fbdad2af8571c54c8f027d1bff6956fbf3c16"),
    ("Mango", 10, 300.0, "f363a62126a35537f8189343a22660de75e810c6ac004a7d3da65f1c040a839"),
    ("Apple", 8, 100.0, "17ea278d6225c447c5943d652798d0bbbd1418434ce8c54c54fdac79994ddd6c"),
    ("Watermelon", 4, 100.0, "efe4ef83baf105e8dee6cf03dfe7407f1911b3b9952c891ae34139560f2931d6"),
    ("Pomegranate", 4, 200.0, "40824d18079042d5769f264f44394b95b9b99ce689688cc10c9eec3f882ccc08"),
    ("Coconut", 3, 200.0, "10ceb1455b471d016a9f06d25f6e468df9fcf223e2c1e4795b16e84fcca264ee"),
    ("Cherry", 2, 200.0, "c92b099a62cd2fbf8ada09dec145c75d7fda4dc57b968bea3a8fa11e37aa48b2"),
    ("Durian", 2, 800.0, "ac268d36c2c6047ffeec00124096376b56dbb4d756a55329363a1b27fcd659cd"),
    ("Dragonfruit", 1, 1200.0, "3cc761bcb0579763d9b8ab6b7b96fa77eb6d9605a804d838fec39e7b25f95591"),
];
pub const BOMB: usize = 0;
const RUM: usize = 1;
const APPLE: usize = 3;
const WATERMELON: usize = 4;
const POMEGRANATE: usize = 5;
const COCONUT: usize = 6;
const CHERRY: usize = 7;
const DURIAN: usize = 8;
/// The squares, how many are dug in a game, and where the first is.
const SIDE: usize = 7;
const SQUARES: usize = SIDE * SIDE;
const DIGS: usize = 15;
const FIRST: Block = [-112, 72, 19];
/// The fish worth the most, by its skin, and where they swim.
const YELLOW: &str = "360f4f99c78adddeab276ebdf6ab9a0fcffabd49f0b543e1981ac7bd3d55b18a";
const POND: [Point; 2] = [[-87.0, 65.0, 25.0], [-69.0, 84.0, 52.0]];
/// Those who start the games, and where they stand.
const HOSTS: [(&str, Point); 3] = [
    ("carnival_cowboy", [-103.5, 70.0, 38.5]),
    ("carnival_fisherman", [-81.5, 72.0, 29.5]),
    ("carnival_pirateman", [-107.0, 73.0, 28.0]),
];
/// The Carnival, in the Hub.
const MIDDLE: Point = [-94.0, 72.0, 28.0];
/// What the shops sell for tokens, shop by shop; each asks what `COSTS` says for its place.
const SHOPS: [(&str, [&str; 4]); 6] = [
    ("Spooky Festival", ["Candy Scavenger", "Spooky Savant", "Purple Vogue", "Trick or Treat Enthusiast"]),
    ("Season of Jerry", ["Icy Hook", "Present Connoisseur", "Red Fad", "Professional Gifter"]),
    ("Fishing Festival", ["Fishing Prodigy", "Shark Sonar", "Denture Collector", "Elasmobranchii Affinity"]),
    ("Mining Fiesta", ["Refined Mind", "Fortunate Festivity", "Powder Hoarder", "Titanium Tenacity"]),
    ("Mythological Ritual", ["Storied Stinger", "Deadly Greed", "Diana's Favor", "Elusive Hunter"]),
    ("Harvest Feast", ["Natural Talent", "Fortunate Feasting", "Feast Crashers", "Leftovers"]),
];
const COSTS: [&[u64]; 4] = [&[50, 100, 150, 200, 250], &[50, 100, 150, 200, 250], &[100, 200, 400], &[100, 1000]];

pub fn fruit(name: &str) -> Option<usize> {
    FRUITS.iter().position(|f| f.0.eq_ignore_ascii_case(name.trim()))
}
fn edible(what: usize) -> bool {
    what > RUM
}
/// How the shovel ranks the fruits.
fn rank(what: usize) -> f64 {
    if what == APPLE { 0.0 } else { FRUITS[what].2 }
}
fn beside(square: usize) -> impl Iterator<Item = usize> {
    let (row, col) = (square / SIDE, square % SIDE);
    (row.saturating_sub(1)..(row + 2).min(SIDE)).flat_map(move |r| (col.saturating_sub(1)..(col + 2).min(SIDE)).map(move |c| r * SIDE + c)).filter(move |s| *s != square)
}
/// Which square is at `at`, and where one is.
pub fn square(at: Block) -> Option<usize> {
    let (col, row) = (at[0] - FIRST[0], at[2] - FIRST[2]);
    ((0..SIDE as i32).contains(&col) && (0..SIDE as i32).contains(&row)).then_some(row as usize * SIDE + col as usize)
}
fn place(square: usize) -> Block {
    [FIRST[0] + (square % SIDE) as i32, FIRST[1], FIRST[2] + (square / SIDE) as i32]
}

/// What the shovel said of the squares beside the last one dug.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Clue {
    Bombs(usize),
    /// The best and the least fruit there, `None` when there is no fruit.
    Best(Option<usize>),
    Least(Option<usize>),
}
/// What a message of the shovel tells.
pub fn clue(said: &str) -> Option<Clue> {
    if let Some(rest) = said.strip_prefix("MINES! There ") {
        return rest.split_whitespace().find_map(|w| w.parse().ok()).map(Clue::Bombs);
    }
    if said.ends_with("! There are no fruits nearby!") {
        return Some(if said.starts_with("ANCHOR") { Clue::Least(None) } else { Clue::Best(None) });
    }
    let name = said.strip_prefix("TREASURE! There is a")?.strip_suffix(" nearby.")?;
    let name = name.strip_prefix("n ").unwrap_or(name);
    fruit(name).map(|f| Clue::Best(Some(f)))
}
/// Where to dig, how likely a bomb is there, what else it may be, and with which power.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Advice {
    pub square: usize,
    pub bomb: f64,
    pub fruit: usize,
    pub chance: f64,
    pub power: &'static str,
}
/// The field of a game.
#[derive(Clone)]
pub struct Field {
    /// What is known of each square, and whether it still can be dug.
    pub known: [Option<usize>; SQUARES],
    pub open: [bool; SQUARES],
    clues: Vec<(Vec<usize>, Clue)>,
    last: Option<usize>,
    pub digs: usize,
}
impl Default for Field {
    fn default() -> Self {
        Self { known: [None; SQUARES], open: [true; SQUARES], clues: Vec::new(), last: None, digs: 0 }
    }
}
impl Field {
    pub fn dig(&mut self, square: usize) {
        self.digs += usize::from(self.open[square]);
        (self.open[square], self.last) = (false, Some(square));
    }
    pub fn hear(&mut self, clue: Clue) {
        let Some(last) = self.last else { return };
        // Only what is still hidden counts.
        self.clues.push((beside(last).filter(|s| self.open[*s]).collect(), clue));
    }
    /// How far `field` is from what the shovel said and from what the bombs did.
    fn wrong(&self, field: &[usize; SQUARES]) -> usize {
        let clues = self.clues.iter().map(|(near, clue)| {
            let of = |test: &dyn Fn(usize) -> bool| near.iter().filter(|s| test(field[**s])).count();
            match *clue {
                Clue::Bombs(n) => of(&|w| w == BOMB).abs_diff(n),
                Clue::Best(None) | Clue::Least(None) => of(&edible),
                Clue::Best(Some(f)) => of(&|w| edible(w) && rank(w) > rank(f)) + usize::from(of(&|w| w == f) == 0),
                Clue::Least(Some(f)) => of(&|w| edible(w) && rank(w) < rank(f)) + usize::from(of(&|w| w == f) == 0),
            }
        });
        // A bomb only blows fruits up.
        let blown = (0..SQUARES).filter(|s| !self.open[*s] && self.known[*s].is_none() && !edible(field[*s]));
        clues.sum::<usize>() + blown.count()
    }
    /// How likely each square holds each thing, over many fields that fit what is known.
    pub fn odds(&self) -> Vec<[f64; FRUITS.len()]> {
        let mut left: Vec<usize> = FRUITS.iter().enumerate().flat_map(|(n, f)| std::iter::repeat_n(n, f.1.saturating_sub(self.known.iter().filter(|k| **k == Some(n)).count()))).collect();
        let hidden: Vec<usize> = (0..SQUARES).filter(|s| self.known[*s].is_none()).collect();
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut roll = |most: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as usize % most.max(1)
        };
        for n in (1..left.len()).rev() {
            left.swap(n, roll(n + 1));
        }
        left.resize(hidden.len(), 2);
        let mut field: [usize; SQUARES] = std::array::from_fn(|s| self.known[s].unwrap_or(0));
        hidden.iter().zip(left).for_each(|(s, what)| field[*s] = what);
        let mut counts = vec![[0.0; FRUITS.len()]; SQUARES];
        let (mut now, mut least, mut taken) = (self.wrong(&field), usize::MAX, 0.0);
        const TURNS: usize = 40_000;
        for turn in 0..if hidden.len() > 1 { TURNS } else { 0 } {
            let (a, b) = (hidden[roll(hidden.len())], hidden[roll(hidden.len())]);
            if field[a] != field[b] {
                field.swap(a, b);
                let next = self.wrong(&field);
                // One step back is taken now and then, else it would stay stuck.
                if next <= now || roll(1000) < [1000, 50, 2][(next - now).min(2)] {
                    now = next;
                } else {
                    field.swap(a, b);
                }
            }
            if now < least {
                (least, taken) = (now, 0.0);
                counts.iter_mut().for_each(|c| *c = [0.0; FRUITS.len()]);
            }
            if now == least && turn % 8 == 0 {
                taken += 1.0;
                hidden.iter().for_each(|s| counts[*s][field[*s]] += 1.0);
            }
        }
        for (s, count) in counts.iter_mut().enumerate() {
            match self.known[s] {
                Some(what) => count[what] = 1.0,
                None => count.iter_mut().for_each(|n| *n /= f64::max(taken, 1.0)),
            }
        }
        counts
    }
    /// How many of `what` were dug or blown up, and how many are still in the sand.
    fn gone(&self, what: usize) -> usize {
        (0..SQUARES).filter(|s| !self.open[*s] && self.known[*s] == Some(what)).count()
    }
    pub fn left(&self, what: usize) -> usize {
        FRUITS[what].1.saturating_sub(self.gone(what))
    }
    fn worth(&self, what: usize) -> f64 {
        match what {
            APPLE => 100.0 * (self.gone(APPLE) + 1) as f64,
            CHERRY => 200.0 + 300.0 * self.gone(CHERRY) as f64,
            // It gives half of a fruit beside it too.
            WATERMELON => 225.0,
            what => FRUITS[what].2,
        }
    }
    pub fn advice(&self, odds: &[[f64; FRUITS.len()]]) -> Option<Advice> {
        let last = self.last.and_then(|s| self.known[s]);
        let by = match last {
            Some(POMEGRANATE) => 1.5,
            Some(DURIAN) => 0.5,
            _ => 1.0,
        };
        let fruits = |s: usize| (RUM + 1..FRUITS.len()).map(|f| odds[s][f] * self.worth(f)).sum::<f64>();
        let hidden = |s: usize| beside(s).filter(|n| self.open[*n] && self.known[*n].is_none());
        let score = |s: usize| {
            let risk = if last == Some(COCONUT) { 0.0 } else { odds[s][BOMB] * beside(s).filter(|n| self.open[*n]).map(fruits).sum::<f64>() * 0.25 };
            // What the last fruit does to this one counts for it, and what it would have given later against it.
            fruits(s) * (2.0 * by - 1.0) - risk - odds[s][RUM] * 60.0 + (odds[s][POMEGRANATE] - odds[s][DURIAN]) * 125.0 + hidden(s).count() as f64 * 4.0
        };
        let square = (0..SQUARES).filter(|s| self.open[*s]).max_by(|a, b| score(*a).total_cmp(&score(*b)))?;
        let fruit = (RUM + 1..FRUITS.len()).max_by(|a, b| odds[square][*a].total_cmp(&odds[square][*b]))?;
        let near: f64 = hidden(square).map(|s| 1.0 - odds[s][BOMB] - odds[s][RUM]).sum();
        Some(Advice { square, bomb: odds[square][BOMB], fruit, chance: odds[square][fruit], power: if near >= 1.0 { "Anchor" } else { "Mines" } })
    }
}

#[derive(Default)]
struct Carnival {
    field: Option<Field>,
    odds: Vec<[f64; FRUITS.len()]>,
    advice: Option<Advice>,
    stale: bool,
    /// Which heads are the fish worth the most, and those in sight.
    skins: BTreeMap<u32, bool>,
    fish: Vec<EntityRef>,
    /// When the game was offered, and when it was last accepted.
    asked: u64,
    clicked: u64,
}
static CARNIVAL: Mutex<Option<Carnival>> = Mutex::new(None);
fn carnival() -> MutexGuard<'static, Option<Carnival>> {
    CARNIVAL.lock().unwrap_or_else(PoisonError::into_inner)
}
/// The heads that lie on the sand, as the packets tell of them.
static LYING: Mutex<BTreeMap<u32, usize>> = Mutex::new(BTreeMap::new());
fn lying() -> MutexGuard<'static, BTreeMap<u32, usize>> {
    LYING.lock().unwrap_or_else(PoisonError::into_inner)
}
static DIGGING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
use std::sync::atomic::Ordering::Relaxed;

pub fn leave() {
    *carnival() = None;
    DIGGING.store(false, Relaxed);
    lying().clear();
}
pub fn there(feet: Point) -> bool {
    (feet[0] - MIDDLE[0]).hypot(feet[2] - MIDDLE[2]) < 45.0
}
/// The skin of a head, wherever its address is written: in base64, in a long run.
pub fn skin(body: &[u8]) -> Option<String> {
    let sign = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/');
    for run in body.split(|b| !sign(b)).filter(|r| r.len() >= 100) {
        // Its length before it may look like a part of it.
        for from in 0..4 {
            let run = &run[from..];
            let Some(said) = std::str::from_utf8(&run[..run.len() / 4 * 4]).ok().and_then(crate::json::decode) else { continue };
            let said = String::from_utf8_lossy(&said).into_owned();
            if let Some((_, hash)) = said.split_once("/texture/") {
                return Some(hash.chars().take_while(char::is_ascii_hexdigit).collect());
            }
        }
    }
    None
}
/// What an entity wears, as the server told it.
pub fn worn(host: &dyn ClientHost, entity: EntityRef, slot: EquipmentSlot) -> Option<ItemStack> {
    let at = EquipmentSlot::ALL.iter().position(|s| *s == slot)?;
    host.client_living_snapshot(entity)?.equipment?.into_iter().nth(at)?
}
pub fn head(host: &dyn ClientHost, entity: EntityRef) -> Option<String> {
    let stack = worn(host, entity, EquipmentSlot::Head)?;
    skin(host.item_to_snbt(&stack)?.as_bytes())
}
/// Reads the body of a `set_entity_data` packet: the anchor shows a fruit.
pub fn changes(body: &[u8]) {
    if !DIGGING.load(Relaxed) {
        return;
    }
    let mut rest = body;
    if let Some(id) = crate::diana::varint(&mut rest) && let Some(what) = skin(rest).and_then(|s| FRUITS.iter().position(|f| f.3 == s)) {
        lying().insert(u32::from_ne_bytes(id.to_ne_bytes()), what);
    }
}
pub fn changed(host: &dyn ClientHost, at: Block, old: mod_api::BlockState, new: mod_api::BlockState) {
    if !DIGGING.load(Relaxed) || at[1] != FIRST[1] {
        return;
    }
    let Some(square) = square(at) else { return };
    let block = |state| host.block_state_string(state).map(|s| crate::trees::block(&s).to_owned()).unwrap_or_default();
    if block(old) != "sand" {
        return;
    }
    let mut c = carnival();
    let Some(c) = c.as_mut() else { return };
    let Some(field) = &mut c.field else { return };
    match block(new).as_str() {
        "sandstone" => field.dig(square),
        "sandstone_stairs" => field.open[square] = false,
        _ => return,
    }
    c.stale = true;
}
/// Whether `said` is of the games; tells the goal it says was reached.
pub fn hear(host: &dyn ClientHost, said: &str) {
    let mut c = carnival();
    let c = c.get_or_insert_default();
    if said == "[NPC] Carnival Pirateman: Good luck, matey!" {
        (c.field, c.stale) = (Some(Field::default()), true);
        lying().clear();
        DIGGING.store(true, Relaxed);
    } else if said == "Fruit Digging" {
        c.field = None;
        DIGGING.store(false, Relaxed);
    } else if said.starts_with("Select an option:") {
        c.asked = host.millis();
    } else if let Some(field) = &mut c.field && let Some(clue) = clue(said) {
        field.hear(clue);
        c.stale = true;
    }
}
/// The one who starts a game was clicked again: the command that accepts it.
pub fn again(host: &dyn ClientHost, at: Point) -> Option<String> {
    if !on(host, "carnival_again") {
        return None;
    }
    let (now, mut c) = (host.millis(), carnival());
    let c = c.as_mut()?;
    let (name, _) = HOSTS.iter().find(|h| crate::diana::far(h.1, at) < 2.5)?;
    if c.asked == 0 || now.saturating_sub(c.asked) > 5000 || now.saturating_sub(c.clicked) < 1000 {
        return None;
    }
    c.clicked = now;
    Some(format!("selectnpcoption {name} r_2_1"))
}
/// Looks around, a few times a second, and tells what to write in the block of the digging.
pub fn follow(host: &dyn ClientHost, feet: Point, say: &dyn Fn(&str) -> String) -> Vec<String> {
    let mut c = carnival();
    let Some(c) = c.as_mut() else { return Vec::new() };
    let Some(level) = host.client_session().client_level() else { return Vec::new() };
    let within = |p: Point, [from, to]: [Point; 2]| (0..3).all(|n| (from[n]..to[n]).contains(&p[n]));
    let eye = own_place(host).unwrap_or(feet);
    c.fish.clear();
    if within(feet, [POND[0].map(|n| n - 8.0), POND[1].map(|n| n + 8.0)]) && on(host, "fish_marks") {
        for entity in level.entities_in(host, POND[0], POND[1]).unwrap_or_default() {
            if !entity.kind(host).is_some_and(|k| k.id(host).to_string().ends_with("armor_stand")) {
                continue;
            }
            let yellow = match c.skins.get(&entity.id()) {
                Some(yellow) => *yellow,
                // Its head may come after it.
                None => match head(host, entity) {
                    Some(skin) => *c.skins.entry(entity.id()).or_insert(skin == YELLOW),
                    None => false,
                },
            };
            if yellow && let Some([x, y, z]) = entity.position(host) && sees(host, eye, [x, y + 1.8, z]) {
                c.fish.push(entity);
            }
        }
    } else {
        c.skins.clear();
    }
    let Some(field) = &mut c.field else { return Vec::new() };
    if !there(feet) {
        return Vec::new();
    }
    let (from, to) = (FIRST.map(f64::from), [FIRST[0] + 7, FIRST[1] + 4, FIRST[2] + 7].map(f64::from));
    let lies = lying().clone();
    for entity in level.entities_in(host, from, to).unwrap_or_default() {
        let Some(at) = entity.position(host).and_then(|p| square(p.map(|n| n.floor() as i32))) else { continue };
        let name = entity.custom_name(host).ok().flatten().map(|n| plain(&n.plain())).unwrap_or_default();
        let shown = fruit(name.split(" (").next().unwrap_or_default());
        if let Some(what) = shown.or_else(|| lies.get(&entity.id()).copied()) && field.known[at].is_none() {
            field.known[at] = Some(what);
            c.stale = true;
            // It lies there still hidden: the anchor's, the least of those beside.
            if shown.is_none() && field.open[at] {
                field.hear(Clue::Least(Some(what)));
            }
        }
    }
    if std::mem::take(&mut c.stale) {
        c.odds = field.odds();
        c.advice = field.advice(&c.odds).filter(|_| field.digs < DIGS);
    }
    lines(field, c.advice, say)
}
pub fn lines(field: &Field, advice: Option<Advice>, say: &dyn Fn(&str) -> String) -> Vec<String> {
    let mut out = vec![format!("§6§lFruit Digging§7: §b{}§7/{DIGS}", field.digs)];
    if let Some(a) = advice {
        out.push(format!("§e{}§7: §a{} §7({:.0}%) §c{} {:.0}%", say("hql.carn.best"), FRUITS[a.fruit].0, a.chance * 100.0, say("hql.carn.bomb"), a.bomb * 100.0));
        out.push(format!("§e{}§7: §b{}", say("hql.carn.power"), a.power));
    }
    let left: Vec<_> = [9, 8, 2, 7, 5, 6, 4, 3, 0, 1].into_iter().filter(|f| field.left(*f) > 0).map(|f| format!("§{}{} §7x{}", if f == BOMB { 'c' } else if f == RUM { '8' } else { 'f' }, FRUITS[f].0, field.left(f))).collect();
    out.extend(left.chunks(3).map(|c| c.join("§7, ")));
    out
}
pub fn mark(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let Ok(c) = CARNIVAL.try_lock() else { return };
    let Some(c) = c.as_ref() else { return };
    let (mut quads, mut lines) = (Vec::new(), Vec::new());
    for entity in &c.fish {
        let Some([x, y, z]) = entity.position(host) else { continue };
        lines.extend(edges([x - 0.4, y + 1.3, z - 0.4], [x + 0.4, y + 2.1, z + 0.4], 0xFF_FF55, WorldDepth::Tested));
    }
    if let (Some(field), true) = (&c.field, on(host, "dig_marks")) {
        let mut put = |square: usize, rgb: u32, alpha: u32| {
            let (sides, rims) = etherwarp::marked(place(square), CUBE, rgb, alpha, WorldDepth::Tested);
            quads.extend(sides);
            lines.extend(rims);
        };
        for (square, odds) in c.odds.iter().enumerate().filter(|(s, _)| field.open[*s]) {
            if odds[BOMB] > 0.8 {
                put(square, 0xFF_5555, 0x30);
            }
        }
        if let Some(a) = c.advice {
            put(a.square, 0x55_FF55, 0x60);
        }
    }
    let _ = event.draw.quads(&quads);
    let _ = event.draw.lines(&lines);
}
/// What is known or likely, over the squares.
pub fn names(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let Ok(c) = CARNIVAL.try_lock() else { return };
    let Some((c, field)) = c.as_ref().and_then(|c| Some((c, c.field.as_ref()?))).filter(|_| on(host, "dig_marks")) else { return };
    let mut write = |square: usize, label: &str, rgb: u32| {
        let at = place(square).map(|n| f64::from(n) + 0.5);
        if let Some([x, y]) = host.project([at[0], at[1] + 0.9, at[2]]).map(|p| paint::on_screen(p, draw.size())) {
            draw.text(label, [(x - draw.text_width(label) / 2.0).floor(), y.floor() - 4.0], 0xFF00_0000 | rgb, true);
        }
    };
    for square in (0..SQUARES).filter(|s| field.open[*s]) {
        if let Some(what) = field.known[square] {
            write(square, FRUITS[what].0, if edible(what) { 0x55_FF55 } else { 0xFF_5555 });
        }
    }
    if let Some(a) = c.advice.filter(|a| field.known[a.square].is_none()) {
        write(a.square, &format!("{} {:.0}%", FRUITS[a.fruit].0, a.chance * 100.0), 0x55_FF55);
    }
}

/// The goals of the menu "Carnival Goals": which game, what to do, and whether it is done.
pub fn goals(items: &[(String, Vec<String>)]) -> Vec<(String, bool)> {
    let games = [("sand", "Fruit Digging"), ("cod", "Catch a Fish"), ("arrow", "Zombie Shootout")];
    let mut out = Vec::new();
    for (id, lines) in items {
        let Some((_, game)) = games.iter().find(|g| id.trim_start_matches("minecraft:") == g.0) else { continue };
        let Some(first) = lines.get(1).map(|l| l.trim()).filter(|l| !l.is_empty()) else { continue };
        let goal = first.split([',', '.']).next().filter(|s| !s.ends_with(|c: char| c.is_ascii_digit())).unwrap_or(first);
        let goal = ["in a single", "of Fruit", "of Catch", "of Zombie"].iter().filter_map(|w| goal.find(w)).min().map_or(goal, |at| &goal[..at]).trim();
        out.push((format!("{game}: {goal}"), lines.last().is_some_and(|l| l.trim() == "COMPLETE")));
    }
    out
}
/// Whether the line of the chat `said` tells that `goal` is reached.
pub fn reached(goal: &str, said: &str) -> bool {
    let Some((game, what)) = goal.split_once(": ") else { return false };
    said.strip_prefix("- ").is_some_and(|rest| rest.starts_with(what) && (rest.contains(game) || what.contains("Dragonfruit")))
}
pub fn goal_lines(goals: &[(String, bool)], say: &dyn Fn(&str) -> String) -> Vec<String> {
    let left: Vec<_> = goals.iter().filter(|g| !g.1).filter_map(|g| g.0.split_once(": ")).collect();
    let mut out = vec![format!("§6§l{}§7: §b{}§7/{}", say("hql.carn.goals"), goals.len() - left.len(), goals.len())];
    for (game, colour) in [("Fruit Digging", '6'), ("Catch a Fish", '3'), ("Zombie Shootout", 'c')] {
        let own: Vec<_> = left.iter().filter(|g| g.0 == game).collect();
        if !own.is_empty() {
            out.push(format!("§{colour}{game}"));
            out.extend(own.iter().map(|g| format!(" §7- §f{}", g.1)));
        }
    }
    out
}

/// What the shop of tokens `title` still asks for each of its perks, and the tokens there are.
pub fn shop(title: &str, items: &[Option<Vec<String>>]) -> Option<(Vec<(String, usize, usize, u64)>, u64)> {
    let (_, perks) = SHOPS.iter().find(|s| s.0.eq_ignore_ascii_case(title))?;
    let tokens = items.iter().flatten().flatten().find_map(|l| l.trim().strip_prefix("Your Tokens: ")?.replace(',', "").parse().ok())?;
    let mut out = Vec::new();
    for (n, perk) in perks.iter().enumerate() {
        let Some(lines) = items.iter().flatten().find(|l| l.first().is_some_and(|f| f.trim().starts_with(perk))) else { continue };
        let level = lines[0].trim()[perk.len()..].trim();
        let level = crate::essence::unroman(level).unwrap_or(1) as usize;
        let whole = lines.iter().any(|l| ["UNLOCKED", "MAXED"].iter().any(|w| l.contains(w)));
        // The one it sells is the one it names, unless all are had.
        let had = if whole { COSTS[n].len() } else { level.saturating_sub(1).min(COSTS[n].len()) };
        out.push(((*perk).to_owned(), had, COSTS[n].len(), COSTS[n][had..].iter().sum()));
    }
    Some((out, tokens)).filter(|o| !o.0.is_empty())
}
pub fn sheet(host: &dyn ClientHost, title: &str, items: &[Option<Vec<String>>]) -> Option<Sheet> {
    let (perks, tokens) = shop(title, items).filter(|_| on(host, "token_shop"))?;
    let game = Game(host);
    let mut lines: Vec<_> = perks.iter().map(|(perk, had, all, cost)| (format!("§f{perk} §7{had}/{all}"), if *cost == 0 { "§a✔".to_owned() } else { format!("§e{}", long(*cost as f64)) })).collect();
    let whole: u64 = perks.iter().map(|p| p.3).sum();
    lines.push((format!("§6{}", crate::ui::World::say(&game, "hql.carn.total")), format!("§6{}", long(whole as f64))));
    lines.push((format!("§7{}", crate::ui::World::say(&game, "hql.carn.tokens")), format!("§a{}", long(tokens as f64))));
    if whole > tokens {
        lines.push((format!("§7{}", crate::ui::World::say(&game, "hql.carn.short")), format!("§c{}", long((whole - tokens) as f64))));
    }
    Some(Sheet { frames: Vec::new(), panel: Some(("Carnival Tokens".into(), lines)) })
}