//! `/pv`: a player's SkyBlock profiles. The mod can't ask Hypixel itself, which wants a key: a
//! small server that has one does. Without one, the mod writes the name in a file, and the program
//! "HQL Profils", on the same computer, answers in another.

use crate::data::{Data, long, plain, short};
use crate::field::Field;
use crate::json::Json;
use crate::levels::{self, Level};
use crate::paint::{self, Painter, Rect, overlaps};
use crate::price::Prices;
use crate::ui::{Action, World, drawable};
use mod_api::{Compound, GuiEntityLook, GuiEntityView, GuiPlayerProfile, ItemStack, Tag};
use std::collections::HashMap;

#[path = "pages.rs"]
mod pages;
use pages::Fortune;

/// There is no server for `/pv` by default: the file `server.txt` beside the settings names one.
const SERVER: &str = "";
pub const SERVER_FILE: &str = "server.txt";
/// Where to ask for `name`, if there is a server.
fn server(world: &dyn World, name: &str) -> Option<String> {
    base(world).map(|base| format!("{base}/pv?name={name}"))
}
/// The address of the small server, without what is asked of it.
pub fn base(world: &dyn World) -> Option<String> {
    let own = world.load(SERVER_FILE).map(|text| text.trim().to_owned()).filter(|text| !text.is_empty());
    let base = own.unwrap_or_else(|| SERVER.to_owned());
    base.starts_with("https://").then(|| base.trim_end_matches('/').to_owned())
}

pub const ASK: &str = "profile/ask.txt";
pub const ANSWER: &str = "profile/answer.json";
/// How often the answer is looked for, and after how long the program is taken to be closed.
const LOOK: u64 = 300;
const SILENT: u64 = 4000;
const LONGEST: usize = 16;
const BAR: f32 = 4.0;
const HEAD: f32 = 14.0;
const CELL: f32 = 18.0;

pub const TABS: [(&str, &str); 12] = [
    ("hql.pv.general", "minecraft:player_head"),
    ("hql.pv.dungeons", "minecraft:wither_skeleton_skull"),
    ("hql.pv.slayers", "minecraft:diamond_sword"),
    ("hql.pv.items", "minecraft:chest"),
    ("hql.pv.pets", "minecraft:bone"),
    ("hql.pv.collections", "minecraft:painting"),
    ("hql.pv.mining", "minecraft:diamond_pickaxe"),
    ("hql.pv.foraging", "minecraft:jungle_sapling"),
    ("hql.pv.farming", "minecraft:wheat"),
    ("hql.pv.fishing", "minecraft:fishing_rod"),
    ("hql.pv.rift", "minecraft:mycelium"),
    ("hql.pv.attributes", "minecraft:prismarine_shard"),
];
const ATTRIBUTES: usize = TABS.len() - 1;
/// How much may be looked for among the attributes.
const SOUGHT: usize = 40;
/// Hypixel's name of each skill, its icon, its highest level, and whether it counts in the average.
const SKILLS: [(&str, &str, usize, bool); 12] = [
    ("COMBAT", "stone_sword", 60, true),
    ("FARMING", "golden_hoe", 60, true),
    ("FISHING", "fishing_rod", 50, true),
    ("MINING", "stone_pickaxe", 60, true),
    ("FORAGING", "jungle_sapling", 57, true),
    ("ENCHANTING", "enchanting_table", 60, true),
    ("ALCHEMY", "brewing_stand", 50, true),
    ("HUNTING", "lead", 50, true),
    ("CARPENTRY", "crafting_table", 50, true),
    ("RUNECRAFTING", "magma_cream", 25, false),
    ("TAMING", "wolf_spawn_egg", 60, true),
    ("SOCIAL", "emerald", 25, false),
];
const SLAYERS: [(&str, &str); 6] = [
    ("zombie", "zombie_head"),
    ("spider", "cobweb"),
    ("wolf", "mutton"),
    ("enderman", "ender_pearl"),
    ("blaze", "blaze_powder"),
    ("vampire", "redstone"),
];
const CLASSES: [(&str, &str); 5] =
    [("healer", "potion"), ("mage", "blaze_rod"), ("berserk", "iron_sword"), ("archer", "bow"), ("tank", "leather_chestplate")];
const COLOURS: [&str; 6] = ["§f", "§a", "§9", "§5", "§6", "§d"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pv {
    Area,
    Box,
    Go,
    Tab(usize),
    /// Opens the list of the profiles, and one of them.
    Profile,
    Pick(usize),
    /// Another member of the profile, by their place in the answer.
    Mate(usize),
    /// One of the parts of a tab.
    Place(usize),
    /// The box that searches the attributes.
    Seek,
    /// Something with a tooltip.
    Hint(usize),
    Bar,
}

#[derive(Debug, Default, PartialEq)]
enum State {
    #[default]
    Idle,
    Asked,
    /// The program is at it.
    Reading,
    /// A key of the language file.
    Failed(String),
    Ready,
}

enum Hint {
    Lines(Vec<String>),
    /// An item of a place.
    Goods(String, usize),
}

#[derive(Default)]
pub struct Viewer {
    pub open: bool,
    query: Field,
    /// What is looked for among the attributes, and whether what is typed goes there.
    seek: Field,
    seeking: bool,
    /// The number of the question, and when it was put.
    asked: (u64, u64),
    state: State,
    looked: u64,
    name: String,
    profiles: Vec<Json>,
    chosen: usize,
    tab: usize,
    place: usize,
    scroll: f32,
    total: f32,
    view: Rect,
    held: bool,
    hints: Vec<Hint>,
    chips: Vec<String>,
    stacks: HashMap<String, Option<ItemStack>>,
    /// Whether the list of the profiles is down.
    menu: bool,
    /// The question that asks for more of a profile, and the profiles already asked for.
    more: Option<u64>,
    whole: Vec<String>,
    fortune: Option<Fortune>,
}

/// What is at `path` in `from`, its parts apart by `/`.
fn at<'a>(from: &'a Json, path: &str) -> Option<&'a Json> {
    path.split('/').try_fold(from, |json, key| json.get(key))
}
fn number(from: &Json, path: &str) -> f64 {
    at(from, path).and_then(Json::number).unwrap_or(0.0)
}
fn entries(from: Option<&Json>) -> &[(String, Json)] {
    if let Some(Json::Map(entries)) = from { entries } else { &[] }
}
fn count(from: Option<&Json>) -> usize {
    from.and_then(Json::list).map_or(0, <[Json]>::len)
}
/// "ENDER_DRAGON" as "Ender Dragon".
fn nice(id: &str) -> String {
    let word = |w: &str| {
        let mut chars = w.chars();
        chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars.flat_map(char::to_lowercase)).collect())
    };
    id.split(['_', ' ']).filter(|w| !w.is_empty()).map(word).collect::<Vec<_>>().join(" ")
}
fn big(n: f64) -> String {
    if n < 1_000_000.0 { long(n.floor()) } else { short(n).to_uppercase() }
}
/// `1:05.3` from milliseconds.
fn clock(millis: f64) -> String {
    let tenths = (millis / 100.0).floor() as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}
fn skill(member: &Json, (name, _, cap, _): (&str, &str, usize, bool)) -> Level {
    let more = |path: &str, of: usize| of + number(member, path) as usize;
    let cap = match name {
        "FARMING" => more("jacobs_contest/perks/farming_level_cap", 50).min(cap),
        "TAMING" => (50 + count(at(member, "pets_data/pet_care/pet_types_sacrificed"))).min(cap),
        _ => cap,
    };
    levels::skill(name, number(member, &format!("player_data/experience/SKILL_{name}")), cap)
}
fn progress(name: &str, level: &Level) -> Vec<String> {
    let rest = if level.need > 0.0 {
        format!("§7{} / {} XP §8({:.1}%)", big(level.have), big(level.need), level.part * 100.0)
    } else {
        format!("§6MAX §7+{} XP", big(level.have))
    };
    vec![format!("§f{name} §e{}", level.level), rest]
}
/// The level with its first two decimals, `42.57`.
fn exact(level: &Level) -> String {
    format!("{:.2}", f64::from(level.level) + (level.part * 100.0).floor() / 100.0)
}

/// What a frame draws with, further and further down.
struct Page<'a, 'b> {
    p: &'a mut Painter<'b, Action>,
    world: &'a dyn World,
    data: &'a Data,
    stacks: &'a mut HashMap<String, Option<ItemStack>>,
    hints: &'a mut Vec<Hint>,
    /// The names of the parts of the tab.
    chips: &'a mut Vec<String>,
    view: Rect,
}
impl Page<'_, '_> {
    fn hint(&mut self, [x, y, w, h]: Rect, hint: Hint) {
        let (top, end) = (y.max(self.view[1]), (y + h).min(self.view[1] + self.view[3]));
        if end > top {
            self.p.zone([x, top, w, end - top], Action::Profile(Pv::Hint(self.hints.len())));
            self.hints.push(hint);
        }
    }
    /// The title of a box as wide as `w`; what goes in it starts below.
    fn head(&mut self, title: &str, x: f32, y: f32, w: f32) -> f32 {
        let title = if title.starts_with("hql.") { self.world.say(title) } else { title.to_owned() };
        self.p.framed([x, y, w, HEAD], paint::ORANGE, paint::RAISED);
        self.p.centred(&title, [x, y, w, HEAD], paint::PEACH);
        y + HEAD + 3.0
    }
    fn lines(&mut self, lines: &[(String, String)], x: f32, mut y: f32, w: f32) -> f32 {
        for (name, value) in lines {
            self.p.rich(&format!("§7{name}: {value}"), x + 3.0, y, w - 6.0);
            y += 11.0;
        }
        y + 4.0
    }
    /// An item of the table (`BAT;4`) or of the game (`minecraft:bone`).
    fn icon(&mut self, id: &str, name: &str, at: [f32; 2], size: f32) {
        if !overlaps([at[0], at[1], size, size], self.view) {
            return;
        }
        if !self.stacks.contains_key(id) {
            let snbt = match self.data.find(id) {
                _ if id.starts_with("minecraft:") => Some(format!("{{id:\"{id}\"}}")),
                found => found.map(|i| drawable(self.data.item(i).snbt, |model| self.world.has_model(model))),
            };
            let stack = snbt.and_then(|snbt| self.world.stack(&snbt));
            self.stacks.insert(id.to_owned(), stack);
        }
        match &self.stacks[id] {
            Some(stack) => {
                self.p.draw.item_stack(stack, at, size);
            }
            None => {
                let first: String = name.chars().find(|c| c.is_alphanumeric()).into_iter().flat_map(char::to_uppercase).collect();
                self.p.centred(&first, [at[0], at[1], size, size], paint::SOFT);
            }
        }
    }
    /// Small boxes of an icon and a number, side by side in as many lines as they take.
    fn cells(&mut self, cells: Vec<(String, String, Vec<String>)>, x: f32, mut y: f32, w: f32) -> f32 {
        let wide = cells.iter().map(|c| self.p.width(&plain(&c.1))).fold(12.0, f32::max) + 19.0;
        let across = ((w / (wide + 2.0)).floor() as usize).max(1);
        for line in cells.chunks(across) {
            let left = x + ((w - line.len() as f32 * (wide + 2.0) + 2.0) / 2.0).floor().max(0.0);
            for (n, (icon, text, tip)) in line.iter().enumerate() {
                let rect = [left + n as f32 * (wide + 2.0), y, wide, 15.0];
                let lit = self.p.hover(rect);
                self.p.framed(rect, if lit { paint::ORANGE } else { paint::EDGE }, paint::WELL);
                self.icon(icon, &plain(tip.first().map_or("", String::as_str)), [rect[0] + 2.0, y + 2.0], 11.0);
                self.p.rich(text, rect[0] + 15.0, y + 4.0, wide - 15.0);
                self.hint(rect, Hint::Lines(tip.clone()));
            }
            y += 17.0;
        }
        y + 4.0
    }
    /// The slots of a place, nine to a line; `order` tells which of them goes where.
    fn grid(&mut self, place: &str, slots: &[Json], order: &[usize], across: usize, x: f32, y: f32) -> f32 {
        for (n, &i) in order.iter().enumerate() {
            let (left, top) = (x + (n % across) as f32 * CELL, y + (n / across) as f32 * CELL);
            if !overlaps([left, top, CELL, CELL], self.view) {
                continue;
            }
            crate::gear::slot(self.p.draw, [left + 1.0, top + 1.0], false);
            let Some([Json::Words(id), Json::Number(many), Json::Words(name), ..]) = slots.get(i).and_then(Json::list) else { continue };
            if let Some(span) = paint::spans(name).first().filter(|s| s.rgb != 0xFF_FFFF) {
                self.p.fill([left + 1.0, top + 1.0, 16.0, 16.0], 0x6000_0000 | span.rgb);
            }
            self.icon(id, &plain(name), [left + 1.0, top + 1.0], 16.0);
            if *many > 1.0 {
                let many = format!("{many}");
                let wide = self.p.width(&many);
                self.p.text(&many, left + 18.0 - wide, top + 10.0, paint::WHITE);
            }
            self.hint([left, top, CELL, CELL], Hint::Goods(place.to_owned(), i));
        }
        y + order.len().div_ceil(across) as f32 * CELL + 6.0
    }
    fn note(&mut self, key: &str, x: f32, mut y: f32, w: f32) -> f32 {
        for line in self.p.wrap(&self.world.say(key), w - 8.0) {
            self.p.centred(&line, [x, y, w, 10.0], paint::SOFT);
            y += 11.0;
        }
        y + 4.0
    }
}

impl Viewer {
    /// `name` may be the id of the player, 32 signs long, whose name comes with the answer.
    pub fn start(&mut self, world: &dyn World, name: &str) {
        *self = Self { open: true, tab: self.tab, seeking: self.tab == ATTRIBUTES && !name.is_empty(), ..Self::default() };
        if name.len() == 32 {
            return self.put(world, name.to_owned());
        }
        self.query.set(name.to_owned());
        self.query.to_end();
        self.ask(world);
    }
    pub fn close(&mut self) {
        if self.open {
            *self = Self { tab: self.tab, ..Self::default() };
        }
    }
    fn ask(&mut self, world: &dyn World) {
        let name = self.query.text.trim().to_owned();
        self.profiles.clear();
        self.whole.clear();
        (self.more, self.fortune, self.menu) = (None, None, false);
        (self.chosen, self.place, self.scroll) = (0, 0, 0.0);
        if name.is_empty() {
            self.state = State::Idle;
            return;
        }
        if name.len() > LONGEST || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            self.state = State::Failed("player".into());
            return;
        }
        self.put(world, name);
    }
    fn put(&mut self, world: &dyn World, name: String) {
        // A token persisted across launches: read the wall clock, not the per-session game clock.
        #[cfg(not(target_arch = "wasm32"))]
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        #[cfg(target_arch = "wasm32")]
        let now = crate::clock::unix_millis().max(world.millis());
        self.asked = (now.max(self.asked.0 + 1), world.millis());
        self.state = State::Asked;
        if let Some(url) = server(world, &name) {
            self.state = State::Reading;
            world.fetch(&url, self.asked.0);
        } else {
            world.keep(ASK, &format!("{} {name}", self.asked.0));
        }
        self.name = name;
    }
    /// Asks for the items and the garden of the chosen profile, which only one of an answer has.
    fn complete(&mut self, world: &dyn World) {
        let Some(profile) = self.profiles.get(self.chosen) else { return };
        let Some(name) = profile.get("name").and_then(Json::text) else { return };
        if profile.get("garden").is_some() || self.whole.iter().any(|w| w == name) || !name.chars().all(|c| c.is_ascii_alphabetic() || c == ' ') {
            return;
        }
        if let Some(url) = server(world, &self.name) {
            self.whole.push(name.to_owned());
            self.asked.0 += 1;
            self.more = Some(self.asked.0);
            world.fetch(&format!("{url}&profile={}", name.replace(' ', "%20")), self.asked.0);
        }
    }
    /// What the server said to question `asked`, `None` when it couldn't be reached.
    pub fn hear(&mut self, asked: u64, said: Option<Json>) {
        if self.more == Some(asked) {
            self.more = None;
            let Some(found) = said.as_ref().and_then(|s| s.get("profiles")?.list()) else { return };
            let wanted = self.whole.last();
            let name = |p: &Json| p.get("name").and_then(Json::text).map(str::to_owned);
            if let Some(new) = found.iter().find(|p| name(p).as_ref() == wanted)
                && let Some(old) = self.profiles.iter_mut().find(|p| name(p).as_ref() == wanted)
            {
                *old = new.clone();
                self.fortune = None;
            }
            return;
        }
        if asked == self.asked.0 && self.state == State::Reading {
            match said {
                Some(answer) => self.take(answer),
                None => self.state = State::Failed("server".into()),
            }
        }
    }
    #[cfg(test)]
    pub fn question(&self) -> u64 {
        self.asked.0
    }
    /// Looks whether the answer came.
    pub fn read(&mut self, world: &dyn World) {
        let now = world.millis();
        if !matches!(self.state, State::Asked | State::Reading) || now.saturating_sub(self.looked) < LOOK {
            return;
        }
        self.looked = now;
        // Another question's may be long: its first word is enough.
        let Some(text) = world.load(ANSWER).filter(|t| t.starts_with(&format!("{{\"asked\":\"{}\"", self.asked.0))) else { return };
        let Some(answer) = Json::parse(&text) else { return };
        self.take(answer);
    }
    fn take(&mut self, mut answer: Json) {
        if let Some(error) = answer.get("error").and_then(Json::text) {
            let known = ["player", "empty", "key", "limit", "net"].contains(&error);
            self.state = State::Failed(if known { error } else { "read" }.to_owned());
        } else if answer.get("state").is_some() {
            self.state = State::Reading;
        } else if let Json::Map(parts) = &mut answer {
            for (key, value) in parts.drain(..) {
                match (key.as_str(), value) {
                    ("name", Json::Words(name)) => {
                        if self.query.text.is_empty() {
                            self.query.set(name.clone());
                            self.query.to_end();
                        }
                        self.name = name;
                    }
                    ("profiles", Json::List(profiles)) => self.profiles = profiles,
                    _ => {}
                }
            }
            self.chosen = self.profiles.iter().position(|p| p.get("selected").is_some_and(Json::is_true)).unwrap_or(0);
            self.fortune = None;
            self.state = if self.profiles.is_empty() { State::Failed("empty".into()) } else { State::Ready };
        }
    }

    /// The places of the chosen profile that go in `tab`, in their order.
    fn places(&self, rift: bool) -> Vec<(&str, &[Json])> {
        let order = ["armor", "equipment", "inventory", "ender", "backpack", "wardrobe", "accessories", "vault"];
        let all = entries(self.profiles.get(self.chosen).and_then(|p| p.get("items")));
        let mut found: Vec<_> = all
            .iter()
            .filter_map(|(name, slots)| {
                let own = name.strip_prefix("rift_");
                let (kind, n) = own.unwrap_or(name).split_once('_').unwrap_or((own.unwrap_or(name), "0"));
                let rank = order.iter().position(|o| *o == kind)?;
                (own.is_some() == rift).then_some(((rank, n.parse::<u32>().unwrap_or(0)), (name.as_str(), slots.list()?)))
            })
            .collect();
        found.sort_by_key(|f| f.0);
        found.into_iter().map(|f| f.1).collect()
    }

    pub fn draw(&mut self, p: &mut Painter<'_, Action>, world: &dyn World, data: &Data, prices: &Prices) {
        let zone = Action::Profile;
        if self.fortune.is_none() && prices.known() {
            self.fortune = self.profiles.get(self.chosen).map(|profile| pages::fortune(prices, data, profile));
        }
        let [sw, sh] = p.draw.size();
        let (w, h) = ((sw - 16.0).min(480.0), (sh - 16.0).min(320.0));
        let (x, y) = (((sw - w) / 2.0).floor(), ((sh - h) / 2.0).floor());
        p.framed([x, y, w, h], paint::EDGE, paint::WINDOW);
        p.zone([x, y, w, h], zone(Pv::Area));
        p.fill([x + 1.0, y + 1.0, w - 2.0, 25.0], paint::WELL);
        p.fill([x + 1.0, y + 26.0, w - 2.0, 1.0], paint::ORANGE);
        for (n, (_, icon)) in TABS.iter().enumerate() {
            let rect = [x + 6.0 + n as f32 * 22.0, y + 5.0, 20.0, 18.0];
            p.plate(rect, n == self.tab);
            p.zone(rect, zone(Pv::Tab(n)));
            if let Some(stack) = world.stack(&format!("{{id:\"{icon}\"}}")) {
                p.draw.item_stack(&stack, [rect[0] + 3.0, rect[1] + 2.0], 14.0);
            }
        }
        p.button([x + w - 20.0, y + 6.0, 14.0, 14.0], "x", false, Action::Close);

        // The foot: which profile, which tab, and the name to look for.
        let foot = y + h - 20.0;
        let wide = (w * 0.3).floor();
        let label = |profile: &Json| {
            let mode = match profile.get("mode").and_then(Json::text) {
                Some("ironman") => " ♲",
                Some("bingo") => " Ⓑ",
                Some("island") => " ☀",
                _ => "",
            };
            format!("{}{mode}", profile.get("name").and_then(Json::text).unwrap_or("?"))
        };
        let pick = [x + 6.0, foot, wide, 14.0];
        if let Some(profile) = self.profiles.get(self.chosen) {
            p.button(pick, "", self.menu, zone(Pv::Profile));
            p.centred(&label(profile), [pick[0], foot, wide - 14.0, 14.0], if self.menu { paint::PEACH } else { paint::WHITE });
            for i in 0..4 {
                let i = i as f32;
                let line = if self.menu { 3.0 - i } else { i };
                p.fill([pick[0] + wide - 13.0 + i, foot + 5.0 + line, 7.0 - 2.0 * i, 1.0], paint::ORANGE);
            }
        }
        p.centred(&world.say(TABS[self.tab].0), [x + 6.0 + wide, foot, w - 2.0 * wide - 12.0, 14.0], paint::SOFT);
        let search = [x + w - 6.0 - wide, foot, wide - 16.0, 14.0];
        p.framed(search, paint::ORANGE, paint::WELL);
        p.zone(search, zone(Pv::Box));
        self.query.draw(p, [search[0] + 3.0, search[1] + 3.0], search[2] - 6.0, paint::WHITE, !self.seeking, world.millis());
        let go = [search[0] + search[2] + 2.0, foot, 14.0, 14.0];
        p.plate(go, false);
        p.glass(go[0] + 3.0, go[1] + 3.0, paint::ORANGE);
        p.zone(go, zone(Pv::Go));

        self.view = [x + 6.0, y + 32.0, w - 12.0, h - 32.0 - 24.0];
        self.hints.clear();
        self.chips.clear();
        let view = self.view;
        let most = (self.total - view[3]).max(0.0);
        self.scroll = self.scroll.clamp(0.0, most).round();
        let room = view[2] - if most > 0.0 { BAR + 3.0 } else { 0.0 };
        let clipped = p.draw.push_clip(view).is_ok();
        let (mut hints, mut chips, mut stacks) = (Vec::new(), Vec::new(), std::mem::take(&mut self.stacks));
        let mut page = Page { p: &mut *p, world, data, stacks: &mut stacks, hints: &mut hints, chips: &mut chips, view };
        let top = view[1] - self.scroll;
        let end = match self.profiles.get(self.chosen) {
            Some(profile) => self.content(&mut page, profile, [view[0], top, room]),
            None => {
                let silent = world.millis().saturating_sub(self.asked.1) > SILENT;
                let key = match &self.state {
                    State::Asked if silent => "hql.pv.silent".to_owned(),
                    State::Asked | State::Reading => "hql.pv.reading".to_owned(),
                    State::Failed(why) => format!("hql.pv.error.{why}"),
                    State::Idle | State::Ready => "hql.pv.hint".to_owned(),
                };
                page.note(&key, view[0], top + 20.0, room)
            }
        };
        self.total = end - top;
        (self.hints, self.chips, self.stacks) = (hints, chips, stacks);
        if clipped {
            let _ = p.draw.pop_clip();
        }
        if most > 0.0 {
            let track = [view[0] + view[2] - BAR, view[1], BAR, view[3]];
            let knob = (track[3] * track[3] / self.total.max(track[3])).round().max(12.0);
            p.fill(track, 0x40FF_FFFF);
            p.fill([track[0], track[1] + ((track[3] - knob) * self.scroll / most).round(), BAR, knob], paint::ORANGE);
            p.zone([track[0] - 2.0, track[1], BAR + 4.0, track[3]], zone(Pv::Bar));
        }
        // The profiles to choose from, over all the rest.
        if self.menu {
            let tall = self.profiles.len() as f32 * 15.0 + 2.0;
            let wide = wide.max(120.0);
            let list = [pick[0], foot - tall - 1.0, wide, tall];
            p.framed(list, paint::ORANGE, paint::FLOOR);
            p.zone(list, zone(Pv::Area));
            for (n, profile) in self.profiles.iter().enumerate() {
                let row = [list[0] + 1.0, list[1] + 1.0 + n as f32 * 15.0, wide - 2.0, 15.0];
                let (chosen, lit) = (n == self.chosen, p.hover(row));
                if chosen || lit {
                    p.fill(row, if lit { paint::HOVERED } else { paint::RAISED });
                }
                let level = format!("[{}]", (number(profile, "member/leveling/experience") / 100.0).floor());
                let room = p.width(&level);
                let played = if profile.get("selected").is_some_and(Json::is_true) { " §a✔" } else { "" };
                p.rich(&format!("{}{}{played}", if chosen { "§6" } else { "§f" }, label(profile)), row[0] + 5.0, row[1] + 4.0, wide - room - 14.0);
                p.text(&level, row[0] + wide - 7.0 - room, row[1] + 4.0, paint::SOFT);
                p.zone(row, zone(Pv::Pick(n)));
            }
        }
    }

    /// The tooltip of what is pointed at, and whether it may be too long for the screen.
    pub fn tip(&self, world: &dyn World, data: &Data, prices: Option<&Prices>, on: Pv) -> (Vec<String>, Option<String>) {
        let lines = match on {
            Pv::Tab(n) => vec![world.say(TABS[n].0)],
            Pv::Profile if !self.menu => vec![world.say("hql.pv.next")],
            Pv::Pick(n) if self.profiles.get(n).is_some_and(|p| p.get("selected").is_some_and(Json::is_true)) => vec![world.say("hql.pv.played")],
            Pv::Place(n) => self.chips.get(n).cloned().into_iter().collect(),
            Pv::Go => vec![world.say("hql.pv.go")],
            Pv::Hint(n) => match self.hints.get(n) {
                Some(Hint::Lines(lines)) => lines.clone(),
                Some(Hint::Goods(place, n)) => {
                    let item = self.profiles.get(self.chosen).and_then(|p| pages::read_item(p, place, *n));
                    let Some((id, many, mut lines, on)) = item else { return (Vec::new(), None) };
                    if let Some(on) = &on {
                        crate::enchants::change(on, &lines, world.is("enchant_colors"), world.is("enchant_missing"), world.shift()).apply(&mut lines);
                    }
                    if let Some(prices) = prices {
                        let more = match (&on, data.find(&id)) {
                            (Some(on), _) => prices.stack(data, Some(on), &lines, many, &|key| world.say(key)),
                            (None, Some(item)) => prices.listed(data, item, many, &|key| world.say(key)),
                            _ => Vec::new(),
                        };
                        lines.extend(more);
                    }
                    return (lines, Some(format!("pv {place} {n}")));
                }
                None => Vec::new(),
            },
            _ => Vec::new(),
        };
        (lines, None)
    }

    pub fn press(&mut self, world: &dyn World, what: Pv, mouse: [f32; 2], right: bool) {
        let open = std::mem::take(&mut self.menu);
        match what {
            Pv::Box => {
                self.seeking = false;
                if right { self.query.set(String::new()) } else { self.query.to_end() }
            }
            Pv::Seek => {
                self.seeking = true;
                if right { self.sought(|seek| seek.set(String::new())) } else { self.seek.to_end() }
            }
            Pv::Go => self.ask(world),
            Pv::Mate(n) => {
                let mates = self.profiles.get(self.chosen).and_then(|p| p.get("coop")).and_then(Json::list);
                if let Some(name) = mates.and_then(|m| m.get(n)?.get("name")?.text()).map(str::to_owned) {
                    self.query.set(name);
                    self.query.to_end();
                    self.ask(world);
                }
            }
            Pv::Tab(n) => (self.tab, self.place, self.scroll, self.seeking) = (n, 0, 0.0, n == ATTRIBUTES),
            Pv::Place(n) => (self.place, self.scroll) = (n, 0.0),
            Pv::Profile => self.menu = !open && !self.profiles.is_empty(),
            Pv::Pick(n) if n != self.chosen && n < self.profiles.len() => {
                (self.chosen, self.scroll, self.fortune) = (n, 0.0, None);
                self.complete(world);
            }
            Pv::Bar => {
                self.held = true;
                self.drag(mouse);
            }
            Pv::Area | Pv::Hint(_) | Pv::Pick(_) => {}
        }
    }
    pub fn drag(&mut self, mouse: [f32; 2]) -> bool {
        if self.held {
            let tall = self.view[3];
            let knob = (tall * tall / self.total.max(tall).max(1.0)).round().max(12.0);
            let part = ((mouse[1] - self.view[1] - knob / 2.0) / (tall - knob).max(1.0)).clamp(0.0, 1.0);
            self.scroll = (part * (self.total - tall).max(0.0)).round();
        }
        self.held
    }
    pub fn release(&mut self) {
        self.held = false;
    }
    pub fn wheel(&mut self, up: f32) {
        self.scroll = (self.scroll - up * 36.0).max(0.0);
    }
    /// Changes what is looked for among the attributes: what is found shows from its start.
    fn sought(&mut self, change: impl FnOnce(&mut Field)) {
        let before = self.seek.text.clone();
        change(&mut self.seek);
        if self.seek.text != before {
            self.scroll = 0.0;
        }
    }
    pub fn typed(&mut self, c: char) {
        if self.seeking {
            if !c.is_control() {
                self.sought(|seek| seek.insert(c.encode_utf8(&mut [0; 4]), SOUGHT));
            }
        } else if c.is_ascii_alphanumeric() || c == '_' {
            self.query.insert(c.encode_utf8(&mut [0; 4]), LONGEST);
        }
    }
    pub fn key(&mut self, world: &dyn World, key: &str, control: bool, paste: impl FnOnce() -> Option<String>) {
        match key {
            "escape" if self.menu => self.menu = false,
            "escape" => self.close(),
            // The name is typed again.
            "enter" | "keypad.enter" if self.seeking => self.seeking = false,
            "enter" | "keypad.enter" => self.ask(world),
            "up" => self.wheel(0.5),
            "down" => self.wheel(-0.5),
            "page.up" => self.wheel(4.0),
            "page.down" => self.wheel(-4.0),
            _ if self.seeking => self.sought(|seek| {
                seek.edit(key, control, paste, SOUGHT);
            }),
            _ => {
                self.query.edit(key, control, paste, LONGEST);
            }
        }
    }
}

/// How a place's slots are shown: worn from the head down, and the hotbar under the rest.
fn order(place: &str, count: usize) -> Vec<usize> {
    match place {
        "armor" | "rift_armor" => (0..count).rev().collect(),
        "inventory" | "rift_inventory" if count > 9 => (9..count).chain(0..9).collect(),
        _ => (0..count).collect(),
    }
}
fn place_name(world: &dyn World, place: &str) -> String {
    let place = place.strip_prefix("rift_").unwrap_or(place);
    match place.split_once('_') {
        Some(("backpack", n)) => format!("Backpack {n}"),
        _ if place == "ender" => "Ender Chest".into(),
        _ => world.say(&format!("hql.place.{place}")).trim().to_owned(),
    }
}
