//! The item search: everything the player has, wherever it is, and the way to it.

use crate::data::{Data, LINE, Words, asked, long, plain, short};
use crate::field::Field;
use crate::paint::{self, Painter, Rect, inside, overlaps};
use crate::places::{self, TABS};
use crate::price::{Prices, coins, market};
use crate::sacks::Sacks;
use crate::storage::Storage;
use crate::ui::{Action, World, drawable};
use mod_api::ItemStack;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use crate::clock::{Duration, Instant};

const LONGEST: usize = 60;
const ROW: f32 = 22.0;
const SPOT: f32 = 12.0;
const BAR: f32 = 4.0;
const NOTCH: f32 = 44.0;
/// How long a frame may spend reading items, and how often the rows are made anew meanwhile.
const BUDGET: Duration = Duration::from_millis(5);
const ANEW: u64 = 150;
/// A key that opens the search types its letter too, this soon after, in milliseconds.
const DEAF: u64 = 60;

/// The item of the table by what the markets call it.
static SOLD: LazyLock<HashMap<String, u32>> = LazyLock::new(|| {
    let mut sold = HashMap::new();
    for i in 0..crate::DATA.items.len() as u32 {
        if let Some(id) = market(&crate::DATA, crate::DATA.item(i).id).into_iter().next() {
            sold.entry(id).or_insert(i);
        }
    }
    sold
});

/// An item as the search needs it.
pub struct Thing {
    pub stack: Option<ItemStack>,
    /// Its name and description, with `§` codes.
    pub lines: Vec<String>,
    pub count: f64,
    /// What one is worth, 0 when nobody knows.
    pub each: f64,
    /// In small letters, to be searched.
    name: String,
    lore: String,
    id: String,
    short: Vec<String>,
}
impl Thing {
    /// `item` is what the table has of it.
    pub fn new(data: &Data, stack: Option<ItemStack>, item: Option<u32>, lines: Vec<String>, count: f64, each: f64) -> Self {
        let name = lines.first().map(|n| plain(n).trim().to_lowercase()).unwrap_or_default();
        let lore = plain(&lines.get(1..).unwrap_or_default().join(" ")).to_lowercase();
        let known = item.map(|i| data.item(i));
        let short = known.map_or_else(|| vec![crate::data::initials(&name)], |i| i.short().to_vec());
        Self { stack, lines, count, each, name, lore, id: known.map_or("", |i| i.low_id()).to_owned(), short }
    }
    fn closest(&self, asked: &[String]) -> Option<u8> {
        Words { name: &self.name, lore: &self.lore, id: &self.id, short: &self.short }.closest(asked, true)
    }
}

/// What the controls of the search do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Find {
    Area,
    Box,
    Clear,
    Tab(usize),
    Sort,
    /// A row, its icon, and one of the places under it.
    Row(usize),
    Icon(usize),
    Spot(usize, usize),
    Bar,
}

/// The same thing in one or more places.
struct Group {
    /// The first of them, whose look it has.
    first: usize,
    count: f64,
    value: f64,
    rank: u8,
    places: Vec<(String, f64)>,
}
enum Source {
    Kept(String, String),
    Sack(String, String, f64),
}

#[derive(Default)]
pub struct Finder {
    pub open: bool,
    query: Field,
    tab: usize,
    /// By amount, not by value.
    by_count: bool,
    /// What is still to be read, the next one last.
    queue: Vec<Source>,
    things: Vec<(String, Thing)>,
    rows: Option<Vec<Group>>,
    made: u64,
    /// The names of the rows whose places show.
    wide: HashSet<String>,
    /// Whether prices were known when the things were read.
    priced: bool,
    scroll: f32,
    total: f32,
    view: Rect,
    held: bool,
    since: u64,
}

impl Finder {
    /// Opens on everything the player is known to have, `query` searched for.
    pub fn start(&mut self, now: u64, query: String, rift: bool) {
        *self = Self { open: true, by_count: self.by_count, since: now, tab: if rift { places::RIFT_TAB } else { 0 }, ..Self::default() };
        self.query.set(query);
        self.query.to_end();
    }
    pub fn close(&mut self) {
        if self.open {
            *self = Self { by_count: self.by_count, ..Self::default() };
        }
    }
    /// Reads all the places again, a part each frame.
    pub fn gather(&mut self, kept: &places::Places, storage: &Storage, sacks: &Sacks, prices: &Prices) {
        self.things.clear();
        self.queue = sacks.items().map(|(sack, id, n)| Source::Sack(format!("sack_{sack}"), id.to_owned(), n)).collect();
        self.queue.extend(kept.items().map(|(place, item)| Source::Kept(place.to_owned(), item.to_owned())));
        self.queue.extend(storage.items().map(|(n, item)| Source::Kept(format!("page_{n}"), item.to_owned())));
        (self.rows, self.priced) = (None, prices.known());
    }
    /// Whether the prices came since the things were read.
    pub fn stale(&self, prices: &Prices) -> bool {
        self.open && !self.priced && prices.known()
    }
    pub fn read(&mut self, world: &dyn World, data: &Data, prices: &Prices) {
        if self.queue.is_empty() {
            return;
        }
        let from = Instant::now();
        while from.elapsed() < BUDGET
            && let Some(source) = self.queue.pop()
        {
            let found = match source {
                Source::Kept(place, snbt) => world.thing(&snbt, prices).map(|thing| (place, thing)),
                Source::Sack(place, id, count) => SOLD.get(&id).map(|&i| {
                    let item = data.item(i);
                    let stack = world.stack(&drawable(item.snbt, |model| world.has_model(model)));
                    let lore = item.lore.split(LINE).filter(|_| !item.lore.is_empty()).map(str::to_owned);
                    let lines = std::iter::once(item.name.to_owned()).chain(lore).collect();
                    (place, Thing::new(data, stack, Some(i), lines, count, prices.any(&id).unwrap_or(0.0)))
                }),
            };
            self.things.extend(found);
        }
        if self.queue.is_empty() || world.millis().saturating_sub(self.made) >= ANEW {
            self.rows = None;
        }
    }

    fn groups(&self) -> Vec<Group> {
        let asked = asked(&self.query.text);
        let mut at: HashMap<(&str, &str), usize> = HashMap::new();
        let mut all: Vec<Group> = Vec::new();
        for (n, (place, thing)) in self.things.iter().enumerate() {
            if self.tab != 0 && places::tab(place) != self.tab {
                continue;
            }
            let Some(rank) = (if asked.is_empty() { Some(0) } else { thing.closest(&asked) }) else { continue };
            let i = *at.entry((&thing.name, &thing.id)).or_insert_with(|| {
                all.push(Group { first: n, count: 0.0, value: 0.0, rank, places: Vec::new() });
                all.len() - 1
            });
            let group = &mut all[i];
            group.count += thing.count;
            group.value += thing.count * thing.each;
            group.rank = group.rank.min(rank);
            match group.places.iter_mut().find(|p| p.0 == *place) {
                Some(spot) => spot.1 += thing.count,
                None => group.places.push((place.clone(), thing.count)),
            }
        }
        for group in &mut all {
            group.places.sort_by(|a, b| b.1.total_cmp(&a.1));
        }
        let size = |g: &Group| if self.by_count { g.count } else { g.value };
        all.sort_by(|a, b| {
            let names = || self.things[a.first].1.name.cmp(&self.things[b.first].1.name);
            a.rank.cmp(&b.rank).then_with(|| size(b).total_cmp(&size(a))).then_with(names)
        });
        all
    }
    fn anew(&mut self) {
        (self.rows, self.scroll) = (None, 0.0);
    }

    pub fn draw(&mut self, p: &mut Painter<'_, Action>, world: &dyn World) {
        if self.rows.is_none() {
            self.rows = Some(self.groups());
            self.made = world.millis();
        }
        let zone = Action::Find;
        let [sw, sh] = p.draw.size();
        let (w, h) = ((sw - 16.0).min(330.0), (sh - 16.0).min(300.0));
        let (x, y) = (((sw - w) / 2.0).floor(), ((sh - h) / 2.0).floor());
        p.framed([x, y, w, h], paint::EDGE, paint::WINDOW);
        p.zone([x, y, w, h], zone(Find::Area));

        let search = [x + 6.0, y + 6.0, w - 30.0, 14.0];
        let rows = self.rows.as_deref().unwrap_or_default();
        let some = !self.query.text.is_empty();
        p.framed(search, paint::ORANGE, paint::WELL);
        p.zone(search, zone(Find::Box));
        p.glass(search[0] + 4.0, search[1] + 4.0, paint::ORANGE);
        if !some {
            let hint = p.fit(&world.say("hql.find.hint"), search[2] - 24.0);
            p.text(&hint, search[0] + 18.0, search[1] + 3.0, paint::FAINT);
        }
        let colour = if rows.is_empty() && self.queue.is_empty() { paint::RED } else { paint::WHITE };
        self.query.draw(p, [search[0] + 15.0, search[1] + 3.0], search[2] - 31.0, colour, true, world.millis());
        if some {
            let cross = [search[0] + search[2] - 13.0, search[1] + 1.0, 12.0, 12.0];
            p.zone(cross, zone(Find::Clear));
            p.text("x", cross[0] + 3.0, search[1] + 3.0, if p.hover(cross) { paint::ORANGE } else { paint::SOFT });
        }
        p.button([x + w - 20.0, y + 6.0, 14.0, 14.0], "x", false, Action::Close);

        for (n, (_, icon)) in TABS.iter().enumerate() {
            let rect = [x + 6.0 + n as f32 * 22.0, y + 24.0, 20.0, 18.0];
            p.plate(rect, n == self.tab);
            p.zone(rect, zone(Find::Tab(n)));
            if let Some(stack) = world.stack(&format!("{{id:\"{icon}\"}}")) {
                p.draw.item_stack(&stack, [rect[0] + 3.0, rect[1] + 2.0], 14.0);
            }
        }
        let label = world.say(if self.by_count { "hql.find.by_count" } else { "hql.find.by_value" });
        let left = x + 6.0 + TABS.len() as f32 * 22.0 + 4.0;
        let wide = (p.width(&label) + 10.0).min(x + w - 6.0 - left);
        p.button([x + w - 6.0 - wide, y + 26.0, wide, 14.0], &label, false, zone(Find::Sort));

        let view = [x + 6.0, y + 46.0, w - 12.0, h - 46.0 - 17.0];
        self.view = view;
        let tall = |g: &Group| ROW + if self.wide.contains(&self.things[g.first].1.name) { g.places.len() as f32 * SPOT } else { 0.0 };
        self.total = rows.iter().map(tall).sum();
        let most = (self.total - view[3]).max(0.0);
        self.scroll = self.scroll.clamp(0.0, most).round();
        let room = view[2] - if most > 0.0 { BAR + 3.0 } else { 0.0 };
        if rows.is_empty() {
            let key = if !self.queue.is_empty() { "hql.find.reading" } else if self.things.is_empty() { "hql.find.none" } else { "hql.nothing" };
            for (n, line) in p.wrap(&world.say(key), view[2] - 20.0).iter().enumerate() {
                p.centred(line, [view[0], view[1] + 16.0 + n as f32 * 11.0, view[2], 10.0], paint::FAINT);
            }
        }
        let clipped = p.draw.push_clip(view).is_ok();
        let mut top = view[1] - self.scroll;
        for (n, group) in rows.iter().enumerate() {
            let (all, thing) = (tall(group), &self.things[group.first].1);
            if overlaps([view[0], top, room, all], view) {
                row(p, world, group, thing, n, [view[0], top, room, all], view);
            }
            top += all;
        }
        if clipped {
            let _ = p.draw.pop_clip();
        }
        if most > 0.0 {
            let track = [view[0] + view[2] - BAR, view[1], BAR, view[3]];
            let knob = (track[3] * track[3] / self.total).round().max(12.0);
            p.fill(track, 0x40FF_FFFF);
            p.fill([track[0], track[1] + ((track[3] - knob) * self.scroll / most).round(), BAR, knob], paint::ORANGE);
            p.zone([track[0] - 2.0, track[1], BAR + 4.0, track[3]], zone(Find::Bar));
        }
        let foot = y + h - 13.0;
        let sum: f64 = rows.iter().map(|g| g.value).sum();
        let left = if self.queue.is_empty() { format!("{} items", long(rows.len() as f64)) } else { world.say("hql.find.reading") };
        p.text(&left, x + 8.0, foot, paint::SOFT);
        if sum > 0.0 {
            let sum = format!("Total: {} Coins", coins(sum));
            let sum = p.fit(&sum, w - 24.0 - p.width(&left));
            p.text(&sum, x + w - 8.0 - p.width(&sum), foot, paint::PEACH);
        }
    }

    /// The item shown at row `n`.
    pub fn stack(&self, n: usize) -> Option<&ItemStack> {
        self.things[self.rows.as_ref()?.get(n)?.first].1.stack.as_ref()
    }
    /// The rest of a tooltip: the item itself over its icon, else where it is.
    pub fn tip(&self, world: &dyn World, prices: &Prices, data: &Data, on: Find) -> Vec<String> {
        let row = |n: usize| self.rows.as_ref().and_then(|r| r.get(n));
        match on {
            Find::Tab(n) => vec![world.say(TABS[n].0)],
            Find::Sort => vec![world.say("hql.find.sort")],
            Find::Icon(n) => {
                let Some(thing) = row(n).map(|g| &self.things[g.first].1) else { return Vec::new() };
                let mut lines = thing.lines.clone();
                let tag = thing.stack.as_ref().and_then(crate::stack::tag);
                lines.extend(prices.stack(data, tag, &thing.lines, thing.count, &|key| world.say(key)));
                lines
            }
            Find::Row(n) => {
                let Some(group) = row(n) else { return Vec::new() };
                let mut lines = vec![self.things[group.first].1.lines.first().cloned().unwrap_or_default()];
                let spots = group.places.iter().take(10);
                lines.extend(spots.map(|(place, n)| format!("§7{} §8x{}", places::label(world, place), long(*n))));
                if group.places.len() > 10 {
                    lines.push(format!("§8+{}", group.places.len() - 10));
                }
                lines.push(format!("§e{}", world.say(if group.places.len() > 1 { "hql.find.places" } else { "hql.find.go" })));
                lines
            }
            Find::Spot(..) => vec![format!("§e{}", world.say("hql.find.go"))],
            _ => Vec::new(),
        }
    }

    /// A press on `what`: the name of the item to go to and its place, if that is what it asks.
    pub fn press(&mut self, what: Find, mouse: [f32; 2], right: bool) -> Option<(String, String)> {
        match what {
            Find::Area => {}
            Find::Box if !right => self.query.to_end(),
            Find::Box | Find::Clear => {
                self.query.set(String::new());
                self.anew();
            }
            Find::Tab(n) => {
                self.tab = n;
                self.anew();
            }
            Find::Sort => {
                self.by_count = !self.by_count;
                self.anew();
            }
            Find::Bar => {
                self.held = true;
                self.drag(mouse);
            }
            Find::Row(n) | Find::Icon(n) => {
                let group = self.rows.as_ref()?.get(n)?;
                let name = self.things[group.first].1.name.clone();
                if let [only] = &group.places[..] {
                    return Some((name, only.0.clone()));
                }
                if !self.wide.remove(&name) {
                    self.wide.insert(name);
                }
            }
            Find::Spot(n, i) => {
                let group = self.rows.as_ref()?.get(n)?;
                return Some((self.things[group.first].1.name.clone(), group.places.get(i)?.0.clone()));
            }
        }
        None
    }
    pub fn drag(&mut self, mouse: [f32; 2]) -> bool {
        if self.held {
            let tall = self.view[3];
            let knob = (tall * tall / self.total.max(1.0)).round().max(12.0);
            let part = ((mouse[1] - self.view[1] - knob / 2.0) / (tall - knob).max(1.0)).clamp(0.0, 1.0);
            self.scroll = (part * (self.total - tall).max(0.0)).round();
        }
        self.held
    }
    pub fn release(&mut self) {
        self.held = false;
    }
    pub fn wheel(&mut self, up: f32) {
        self.scroll = (self.scroll - up * NOTCH).max(0.0);
    }
    pub fn typed(&mut self, now: u64, c: char) {
        if now.saturating_sub(self.since) >= DEAF {
            self.query.insert(c.encode_utf8(&mut [0; 4]), LONGEST);
            self.anew();
        }
    }
    pub fn key(&mut self, key: &str, control: bool, paste: impl FnOnce() -> Option<String>) {
        match key {
            "escape" => self.close(),
            "up" => self.wheel(0.5),
            "down" => self.wheel(-0.5),
            "page.up" => self.wheel(4.0),
            "page.down" => self.wheel(-4.0),
            _ if self.query.edit(key, control, paste, LONGEST) => self.anew(),
            _ => {}
        }
    }
}

fn row(p: &mut Painter<'_, Action>, world: &dyn World, group: &Group, thing: &Thing, n: usize, rect: Rect, view: Rect) {
    let [x, y, w, tall] = rect;
    // Only what shows can be pointed at.
    let seen = |[x, y, w, h]: Rect| {
        let top = y.max(view[1]);
        [x, top, w, ((y + h).min(view[1] + view[3]) - top).max(0.0)]
    };
    let hovers = |p: &Painter<'_, Action>, rect: Rect| p.hover(rect) && inside(view, p.mouse);
    let line = [x, y, w, ROW - 1.0];
    p.fill(line, if hovers(p, line) { 0x80_644030 } else { 0x40_000000 });
    p.zone(seen(line), Action::Find(Find::Row(n)));
    let icon = [x + 1.0, y + 1.0, 19.0, 19.0];
    p.zone(seen(icon), Action::Find(Find::Icon(n)));
    match &thing.stack {
        Some(stack) => p.draw.gui_draw_item_with(stack, [x + 2.0, y + 2.0], Some("")),
        None => {
            let first: String = thing.name.chars().find(|c| c.is_alphanumeric()).into_iter().flat_map(char::to_uppercase).collect();
            p.centred(&first, icon, paint::SOFT);
        }
    }
    let count = format!("x{}", long(group.count));
    let value = if group.value > 0.0 { short(group.value).to_uppercase() } else { String::new() };
    let right = p.width(&count).max(p.width(&value)) + 4.0;
    let room = (w - 24.0 - right - 4.0).max(0.0);
    p.rich(thing.lines.first().map_or("", String::as_str), x + 24.0, y + 2.0, room);
    let open = tall > ROW;
    let place = match &group.places[..] {
        [only] => places::label(world, &only.0),
        many => format!("{} {} {}", if open { "▼" } else { "▶" }, many.len(), world.say("hql.find.spots")),
    };
    let place = p.fit(&place, room);
    p.text(&place, x + 24.0, y + 12.0, paint::SOFT);
    p.text(&count, x + w - 4.0 - p.width(&count), y + 2.0, paint::WHITE);
    p.text(&value, x + w - 4.0 - p.width(&value), y + 12.0, paint::PEACH);
    if !open {
        return;
    }
    for (i, (place, count)) in group.places.iter().enumerate() {
        let line = [x + 20.0, y + ROW + i as f32 * SPOT, w - 20.0, SPOT - 1.0];
        if !overlaps(line, view) {
            continue;
        }
        let on = hovers(p, line);
        p.fill(line, if on { 0x80_644030 } else { 0x28_000000 });
        p.zone(seen(line), Action::Find(Find::Spot(n, i)));
        let count = format!("x{}", long(*count));
        let wide = p.width(&count);
        let place = p.fit(&places::label(world, place), line[2] - wide - 14.0);
        p.text(&place, line[0] + 4.0, line[1] + 2.0, if on { paint::PEACH } else { paint::SOFT });
        p.text(&count, x + w - 4.0 - wide, line[1] + 2.0, paint::SOFT);
    }
}

/// What the player went to look for: it is marked until they take it, or for a while.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    /// Its name in small letters, and where it is.
    pub name: String,
    pub place: String,
    pub until: u64,
    /// Whether it was marked in a menu.
    pub seen: bool,
}
impl Target {
    /// Whether a slot with an item called `name` is it, or the sack it is in.
    pub fn is(&self, name: &str) -> bool {
        plain(name).trim().to_lowercase() == self.name
            || self.place.strip_prefix("sack_").is_some_and(|sack| crate::sacks::family(name).as_deref() == Some(sack))
    }
}
/// Marks the slot whose item is at `at`.
pub fn mark(draw: &mut dyn mod_api::DrawContext, [x, y]: [f32; 2]) {
    for edge in [[x - 1.0, y - 1.0, 18.0, 2.0], [x - 1.0, y + 15.0, 18.0, 2.0], [x - 1.0, y + 1.0, 2.0, 14.0], [x + 15.0, y + 1.0, 2.0, 14.0]] {
        draw.fill(edge, paint::GOLD);
    }
}
/// Where a mark over the world goes on a screen of `size`: `at` is what the game says of the
/// place, `None` behind the player, and `turn` how far right of the view it is, in degrees.
pub fn sign(at: Option<[f32; 3]>, turn: f32, [w, h]: [f32; 2]) -> ([f32; 2], &'static str) {
    if let Some([x, y, _]) = at.filter(|a| a[0].abs() <= 0.95 && a[1].abs() <= 0.9) {
        return ([(x + 1.0) / 2.0 * w, (1.0 - y) / 2.0 * h], "");
    }
    let turn = (turn + 180.0).rem_euclid(360.0) - 180.0;
    if turn > 0.0 { ([w * 0.75, h / 2.0], "▶") } else { ([w * 0.25, h / 2.0], "◀") }
}
