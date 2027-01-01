//! The storage: every ender chest page and backpack side by side, as they were when last open.
//! The page that is open is the game's own, its slots moved into place, so it works as ever.

use crate::field::Field;
use crate::json::{Json, quoted};
use crate::paint::{self, Painter, Rect, around, inside, overlaps};
use crate::data::asked;
use crate::price::Prices;
use crate::theme::tint;
use crate::ui::{Action, World};
use mod_api::ItemStack;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use crate::clock::{Duration, Instant};

/// The nine ender chest pages, then the eighteen backpacks.
const PAGES: usize = 27;
const CELL: f32 = 18.0;
const WIDE: f32 = 9.0 * CELL;
const PAD: f32 = 6.0;
const GAP: f32 = 8.0;
/// A page's name over its slots.
const NAME: f32 = 12.0;
const HEADER: f32 = 20.0;
/// The strip over the player's slots: a row of a page that sticks out of the view ends under it.
const FOOTER: f32 = 18.0;
const BAR: f32 = 4.0;
/// The most columns, and the tallest the whole gets.
const COLUMNS: usize = 3;
const TALLEST: f32 = 360.0;
/// Room for the list of items right of it.
const LIST: f32 = 62.0;
const NOTCH: f32 = 36.0;
/// The search box in the header: at most and at least this wide.
const BOX: [f32; 2] = [170.0, 60.0];
const LONGEST: usize = 60;
/// Closed for longer, the storage forgets what was searched in it, in milliseconds.
const FORGET: u64 = 5000;
/// How often the open page is read, how long a change waits to be written, and how long before
/// the same page is asked for again, in milliseconds.
const LOOK: u64 = 100;
const WAIT: u64 = 1500;
const AGAIN: u64 = 600;
/// How long the values may be looked up in a frame.
const BUDGET: Duration = Duration::from_micros(1500);
/// Different heads drawn at once: the game keeps 128 skins for everything it shows.
const HEADS: usize = 90;
const VEIL: u32 = 0xB818_1818;

/// Which of the storage's menus is open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shown {
    /// The one that lists the pages.
    Overview,
    Page(usize),
}
/// The storage menu titled `title`, if it is one.
pub fn shown(title: &str) -> Option<Shown> {
    let title = title.trim();
    if title == "Storage" {
        return Some(Shown::Overview);
    }
    let (name, rest) = title.rsplit_once('(')?;
    let rest = rest.strip_suffix(')')?;
    let (first, number, most) = if name.starts_with("Ender Chest") {
        (0, rest.split_once('/')?.0, 9)
    } else if name.contains("Backpack") {
        (9, rest.strip_prefix("Slot #")?, 18)
    } else {
        return None;
    };
    let number: usize = number.trim().parse().ok()?;
    (1..=most).contains(&number).then(|| Shown::Page(first + number - 1))
}
pub fn name(page: usize) -> String {
    if page < 9 { format!("Ender Chest {}", page + 1) } else { format!("Backpack {}", page - 8) }
}
/// What opens a page.
pub fn command(page: usize) -> String {
    if page < 9 { format!("enderchest {}", page + 1) } else { format!("backpack {}", page - 8) }
}
/// Whether `command` opens a page, or another menu of the server's.
pub fn opens(command: &str) -> bool {
    let mut words = command.split_whitespace();
    matches!(words.next(), Some("enderchest" | "ec" | "backpack" | "bp" | "storage" | "sacks" | "bank" | "accessories" | "wd" | "eq" | "stats")) && words.next().is_none_or(|n| n.parse::<u8>().is_ok())
}
/// The profile a line of the chat names, which Hypixel says on the way into SkyBlock.
pub fn profile(line: &str) -> Option<&str> {
    let id = line.trim().strip_prefix("Profile ID: ")?.trim();
    (id.len() >= 8 && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then_some(id)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Store {
    /// The window itself: a click there goes no further.
    Area,
    /// The game's own slots: a click there is the game's.
    Through,
    Page(usize),
    /// Between this view and the menu as the server made it.
    Plain,
    Bar,
    /// The storage's own search box, and what empties it.
    Search,
    Clear,
}

#[derive(Default)]
struct Cell {
    /// The item as it is kept; `None` for an empty slot.
    snbt: Option<String>,
    /// The item itself, once it was needed.
    stack: Option<Option<ItemStack>>,
    /// What it is worth, once it was looked up at the prices of now.
    worth: Option<f64>,
}
impl Cell {
    fn stack(&mut self, world: &dyn World) -> Option<&ItemStack> {
        let snbt = self.snbt.as_deref()?;
        self.stack.get_or_insert_with(|| world.stack(snbt)).as_ref()
    }
}
#[derive(Default)]
struct Page {
    /// Whether it was ever open: what is in it is known.
    known: bool,
    cells: Vec<Cell>,
    /// Which slots hold what was asked last, by the list's search box and by the storage's own.
    lit: [Lit; 2],
    /// What it all is worth, as last known.
    worth: Option<f64>,
}
type Lit = Option<(Vec<String>, bool, Vec<usize>)>;
const LIST_BOX: usize = 0;
const OWN_BOX: usize = 1;
impl Page {
    fn rows(&self) -> usize {
        if self.cells.is_empty() { 3 } else { self.cells.len().div_ceil(9) }
    }
    fn lit(&mut self, world: &dyn World, which: usize, asked: &[String], lore: bool) -> &[usize] {
        if self.lit[which].as_ref().is_none_or(|(a, l, _)| a != asked || *l != lore) {
            let cells = self.cells.iter_mut().enumerate();
            let found = cells.filter_map(|(n, c)| {
                c.stack(world);
                let stack = c.stack.as_ref().and_then(Option::as_ref);
                world.wanted(c.snbt.as_deref()?, stack, asked, lore).then_some(n)
            }).collect();
            self.lit[which] = Some((asked.to_vec(), lore, found));
        }
        self.lit[which].as_ref().map_or(&[], |l| &l.2)
    }
}

/// Where everything is, for one frame.
#[derive(Clone, Debug)]
struct Frame {
    rect: Rect,
    /// The part the pages scroll in.
    view: Rect,
    /// The top left of the player's slots.
    own: [f32; 2],
    /// Each page's place, from the view's top left before it scrolls.
    pages: Vec<(usize, [f32; 2])>,
    total: f32,
    /// The game's own panel, whose titles must not show.
    panel: Rect,
}

/// What is searched for.
pub struct Search<'a> {
    pub asked: &'a [String],
    pub lore: bool,
    /// Everything else is greyed, and pages without any of it left out.
    pub only: bool,
}

#[derive(Default)]
pub struct Storage {
    /// Items have the colour of their rarity behind them.
    pub tints: bool,
    /// Each page tells what it is worth, at the prices that came after as much news as this.
    pub values: bool,
    news: u64,
    profile: Option<String>,
    loaded: bool,
    pages: BTreeMap<usize, Page>,
    /// The pages to write, whether their list is to be too, and since when.
    changed: BTreeSet<usize>,
    listed: bool,
    since: u64,
    open: Option<Shown>,
    /// How many slots the open menu has over the player's.
    size: usize,
    /// The player asked for the server's own menu.
    plain: bool,
    frame: Option<Frame>,
    scroll: f32,
    /// The page last scrolled to.
    followed: Option<usize>,
    looked: u64,
    pressed: Option<(usize, u64)>,
    held: bool,
    /// What the storage's own box searches: only the pages that hold it show.
    pub query: Field,
    pub focused: bool,
    /// The open page, once it held what is searched: it stays when that is taken out of it.
    stays: Option<usize>,
}

impl Storage {
    /// Whether the storage shows in the place of the menu.
    pub fn on(&self) -> bool {
        self.open.is_some() && !self.plain && self.frame.is_some()
    }
    /// Whether the open menu is one of the storage's, shown as the server made it.
    pub fn off(&self) -> bool {
        self.open.is_some() && self.plain
    }
    pub fn rect(&self) -> Option<Rect> {
        self.frame.as_ref().filter(|_| self.on()).map(|f| f.rect)
    }
    /// The player's slots.
    pub fn own(&self) -> Rect {
        self.frame.as_ref().map_or([0.0; 4], |f| [f.own[0], f.own[1], WIDE, 4.0 * CELL + 4.0])
    }
    pub fn turn(&mut self) {
        self.plain = !self.plain;
    }
    /// Another menu, or none, is open.
    pub fn leave(&mut self) {
        (self.open, self.frame, self.held) = (None, None, false);
    }
    /// The screen was closed; another opens `now`.
    pub fn closed(&mut self, now: u64) {
        self.leave();
        // One page gives way to another: what is searched stays.
        if self.pressed.is_none_or(|(_, at)| now.saturating_sub(at) > FORGET) {
            self.query.set(String::new());
            self.searched();
        }
        (self.plain, self.followed, self.pressed, self.focused) = (false, None, None, false);
    }
    /// What is searched changed.
    fn searched(&mut self) {
        (self.stays, self.scroll) = (None, 0.0);
    }
    /// Whether typing goes to the storage's own box.
    pub fn typing(&self) -> bool {
        self.focused && self.on()
    }
    pub fn typed(&mut self, text: &str) {
        self.query.insert(text, LONGEST);
        self.searched();
    }
    /// A key while typing.
    pub fn key(&mut self, key: &str, control: bool, paste: impl FnOnce() -> Option<String>) {
        if matches!(key, "enter" | "keypad.enter" | "tab" | "escape") {
            self.focused = false;
        } else if self.query.edit(key, control, paste, LONGEST) {
            self.searched();
        }
    }

    /// The player is on profile `id`: another one has its own storage.
    pub fn enter(&mut self, world: &dyn World, id: &str) {
        if self.profile.as_deref() == Some(id) {
            return;
        }
        self.save(world, true);
        self.profile = Some(id.to_owned());
        (self.loaded, self.pages, self.scroll) = (false, BTreeMap::new(), 0.0);
        world.keep("storage/last.txt", id);
    }
    pub fn file(&self, name: &str) -> String {
        format!("storage/{}/{name}.json", self.profile.as_deref().unwrap_or("default"))
    }
    pub fn load(&mut self, world: &dyn World) {
        if std::mem::replace(&mut self.loaded, true) {
            return;
        }
        if self.profile.is_none() {
            // Hypixel hasn't said which: the one before.
            let last = world.load("storage/last.txt").map(|id| format!("Profile ID: {id}"));
            self.profile = last.as_deref().and_then(profile).map(str::to_owned);
        }
        let list = world.load(&self.file("pages")).and_then(|text| Json::parse(&text));
        for page in list.as_ref().and_then(|l| l.get("pages")?.list()).unwrap_or_default() {
            let Some(n) = page.number().filter(|n| (0.0..PAGES as f64).contains(n)) else { continue };
            let n = n as usize;
            let kept = world.load(&self.file(&n.to_string())).and_then(|text| Json::parse(&text));
            let slots = kept.as_ref().and_then(|k| k.get("slots")?.list());
            let cells = slots.unwrap_or_default().iter().take(54);
            let cells = cells.map(|s| Cell { snbt: s.text().map(str::to_owned), ..Cell::default() }).collect();
            self.pages.insert(n, Page { known: slots.is_some(), cells, ..Page::default() });
        }
    }
    /// Every item kept, as text, with the page it is on.
    pub fn items(&self) -> impl Iterator<Item = (usize, &str)> {
        self.pages.iter().flat_map(|(n, page)| page.cells.iter().filter_map(move |c| Some((*n, c.snbt.as_deref()?))))
    }
    /// Writes what changed: a moment after it did, or `now` at once.
    pub fn save(&mut self, world: &dyn World, now: bool) {
        if (self.changed.is_empty() && !self.listed) || (!now && world.millis().saturating_sub(self.since) < WAIT) {
            return;
        }
        for n in std::mem::take(&mut self.changed) {
            let Some(page) = self.pages.get(&n) else { continue };
            let slots: Vec<_> = page.cells.iter().map(|c| c.snbt.as_deref().map_or("null".into(), quoted)).collect();
            world.keep(&self.file(&n.to_string()), &format!("{{\"slots\":[\n{}\n]}}\n", slots.join(",\n")));
        }
        if std::mem::take(&mut self.listed) {
            let pages: Vec<_> = self.pages.keys().map(usize::to_string).collect();
            world.keep(&self.file("pages"), &format!("{{\"pages\":[{}]}}\n", pages.join(",")));
        }
    }

    /// One of the storage's menus is open, with `size` slots over the player's.
    pub fn enter_menu(&mut self, world: &dyn World, open: Shown, size: usize) {
        self.load(world);
        if self.open != Some(open) {
            self.looked = 0;
        }
        (self.open, self.size) = (Some(open), size);
        if let Shown::Page(n) = open {
            let page = self.pages.entry(n).or_insert_with(|| {
                self.listed = true;
                Page::default()
            });
            page.cells.resize_with(size.saturating_sub(9), Cell::default);
        }
    }
    /// Whether it is time to read the open menu again.
    pub fn looks(&mut self, now: u64) -> bool {
        let time = now.saturating_sub(self.looked) >= LOOK;
        if time {
            self.looked = now;
        }
        time
    }
    /// What the overview's slots hold, by the items' names (`minecraft:ender_chest`).
    pub fn learn_pages(&mut self, world: &dyn World, slots: &[Option<String>]) {
        // The server sends what is in a menu after the menu.
        if slots.len() < 45 || slots.iter().all(Option::is_none) {
            return;
        }
        for n in 0..PAGES {
            let slot = if n < 9 { 9 + n } else { 27 + n - 9 };
            // The menu comes in parts, and says what isn't there with an item of its own: a slot with
            // nothing has yet to come, and tells nothing.
            let Some(id) = slots[slot].as_deref() else { continue };
            let there = !["red_stained_glass_pane", "brown_stained_glass_pane", "gray_dye"].iter().any(|none| id.ends_with(none));
            if there != self.pages.contains_key(&n) {
                if there {
                    self.pages.insert(n, Page::default());
                } else {
                    self.pages.remove(&n);
                }
                (self.listed, self.since) = (true, world.millis());
            }
        }
    }
    /// What the open page's own slots hold.
    pub fn learn(&mut self, world: &dyn World, stacks: Vec<Option<ItemStack>>) {
        let Some(Shown::Page(n)) = self.open else { return };
        let Some(page) = self.pages.get_mut(&n) else { return };
        let mut new = !std::mem::replace(&mut page.known, true);
        page.cells.resize_with(stacks.len(), Cell::default);
        for (cell, stack) in page.cells.iter_mut().zip(stacks) {
            let same = match &stack {
                None => cell.snbt.is_none(),
                Some(stack) => cell.snbt.is_some() && matches!(&cell.stack, Some(Some(old)) if old == stack),
            };
            if !same {
                let snbt = stack.as_ref().and_then(|s| world.snbt(s));
                new |= snbt != cell.snbt;
                *cell = Cell { snbt, stack: Some(stack), worth: None };
                page.lit = [None, None];
            }
        }
        if new {
            self.changed.insert(n);
            self.since = world.millis();
        }
    }

    /// Finds everything its place on a screen of `size`, over the game's `panel`. With `beside`,
    /// the list of items goes on the right.
    pub fn arrange(&mut self, world: &dyn World, size: [f32; 2], panel: Rect, beside: bool, search: &Search<'_>) {
        if self.open.is_none() || self.plain {
            self.frame = None;
            return;
        }
        let [w, h] = size;
        let around = 2.0 * PAD + BAR + 4.0;
        let room = if beside { w - LIST - 4.0 } else { w - 4.0 };
        let columns = (((room - around + GAP) / (WIDE + GAP)).floor().max(1.0) as usize).min(COLUMNS);
        let wide = columns as f32 * (WIDE + GAP) - GAP + around;
        let left = ((w - wide) / 2.0).floor().min(room - wide).max(2.0).min(panel[0]);
        let wide = wide.max(panel[0] + panel[2] - left);
        let tall = (h - 24.0).min(TALLEST);
        let top = ((h - 20.0 - tall) / 2.0).floor().max(2.0).min(panel[1]);
        let tall = tall.max(panel[1] + panel[3] - top);
        let foot = top + tall - PAD - 4.0 * CELL - 4.0;
        let view = [left + PAD, top + HEADER, wide - 2.0 * PAD, foot - FOOTER - top - HEADER];

        let filter = search.only && !search.asked.is_empty();
        let open = self.open;
        let own = asked(&self.query.text);
        let mut show = Vec::new();
        for (&n, page) in &mut self.pages {
            let opened = open == Some(Shown::Page(n));
            if !own.is_empty() {
                let holds = !page.lit(world, OWN_BOX, &own, search.lore).is_empty();
                if holds && opened {
                    self.stays = Some(n);
                }
                if !holds && !(opened && self.stays == Some(n)) {
                    continue;
                }
            }
            if !filter || opened || !page.lit(world, LIST_BOX, search.asked, search.lore).is_empty() {
                show.push((n, page.rows()));
            }
        }
        let (mut pages, mut y) = (Vec::new(), 2.0);
        for row in show.chunks(columns) {
            pages.extend(row.iter().enumerate().map(|(i, &(n, _))| (n, [1.0 + i as f32 * (WIDE + GAP), y])));
            y += row.iter().map(|r| r.1).max().unwrap_or(0) as f32 * CELL + NAME + 6.0;
        }
        let own = [view[0] + ((columns as f32 * (WIDE + GAP) - GAP - WIDE) / 2.0).floor(), foot];
        // A page opened by a command may be out of sight.
        if let Some(Shown::Page(n)) = open
            && self.followed != Some(n)
        {
            self.followed = Some(n);
            if let Some((_, [_, at])) = pages.iter().find(|p| p.0 == n) {
                let end = at + NAME + self.pages[&n].rows() as f32 * CELL + 4.0;
                self.scroll = self.scroll.max(end - view[3]).min(at - 2.0);
            }
        }
        self.scroll = self.scroll.clamp(0.0, (y - view[3]).max(0.0)).round();
        self.frame = Some(Frame { rect: [left, top, wide, tall], view, own, pages, total: y, panel });
    }
    fn place(&self, frame: &Frame, [x, y]: [f32; 2]) -> [f32; 2] {
        [frame.view[0] + x, frame.view[1] + y - self.scroll]
    }

    /// Where the menu's slots go: each item's place on the screen, or `None` for one that hides.
    pub fn slots(&self) -> Vec<Option<[f32; 2]>> {
        let Some(frame) = &self.frame else { return Vec::new() };
        let mut slots = vec![None; self.size + 36];
        if let Some(Shown::Page(n)) = self.open
            && let Some(&(_, at)) = frame.pages.iter().find(|p| p.0 == n)
        {
            let [x, y] = self.place(frame, at);
            for i in 0..self.size.saturating_sub(9) {
                let at = [x + (i % 9) as f32 * CELL, y + NAME + (i / 9) as f32 * CELL];
                if overlaps([at[0], at[1], CELL, CELL], frame.view) {
                    slots[9 + i] = Some([at[0] + 1.0, at[1] + 1.0]);
                }
            }
        }
        for i in 0..36 {
            let gap = if i < 27 { 0.0 } else { 4.0 };
            slots[self.size + i] =
                Some([frame.own[0] + (i % 9) as f32 * CELL + 1.0, frame.own[1] + (i / 9) as f32 * CELL + gap + 1.0]);
        }
        slots
    }

    /// Looks up what the pages are worth, a part each frame; what was known shows meanwhile.
    pub fn weigh(&mut self, world: &dyn World, prices: &Prices) {
        if !prices.known() || !self.on() {
            return;
        }
        let anew = std::mem::replace(&mut self.news, prices.news) != prices.news;
        let from = Instant::now();
        for page in self.pages.values_mut() {
            if anew {
                page.cells.iter_mut().for_each(|c| c.worth = None);
            }
            for cell in &mut page.cells {
                if cell.worth.is_none() && from.elapsed() < BUDGET {
                    let thing = cell.snbt.as_deref().and_then(|snbt| world.thing(snbt, prices));
                    cell.worth = Some(thing.map_or(0.0, |t| t.each * t.count));
                }
            }
            page.worth = page.cells.iter().map(|c| c.worth).sum::<Option<f64>>().or(page.worth);
        }
    }

    /// The window and all that isn't the game's own, before the game draws its slots.
    pub fn draw(&mut self, p: &mut Painter<'_, Action>, world: &dyn World) {
        if let Some(rect) = self.rect() {
            self.draw_part(p, world, rect);
        }
    }
    /// The parts the game drew over: its titles, and rows that stick out of the view.
    pub fn patches(&self, whole: bool) -> Vec<Rect> {
        let Some(frame) = &self.frame else { return Vec::new() };
        let [x, y, w, _] = frame.rect;
        if whole {
            return vec![frame.rect];
        }
        let [left, top, wide, _] = frame.panel;
        let rows = (self.size / 9) as f32;
        vec![
            [left, top + 4.0, wide, 12.0],
            [left, top + 18.0 + rows * CELL, wide, 12.0],
            [x, y, w, HEADER],
            [x, frame.own[1] - FOOTER, w, FOOTER],
        ]
    }
    /// Draws those parts again, with the game's items that are in them.
    pub fn patch(&mut self, p: &mut Painter<'_, Action>, world: &dyn World, whole: bool, live: &[([f32; 2], ItemStack)]) {
        for part in self.patches(whole) {
            let mut zones = Vec::new();
            let mut p = Painter { draw: &mut *p.draw, mouse: p.mouse, zones: &mut zones, plain: p.plain };
            let clipped = p.draw.push_clip(part).is_ok();
            self.draw_part(&mut p, world, part);
            let view = self.frame.as_ref().map_or(part, |f| f.view);
            for (at, stack) in live {
                let rect = [at[0] - 1.0, at[1] - 1.0, CELL, CELL];
                // One that sticks out of the view is what the strips are to cover.
                let sticks = overlaps(rect, view) && (rect[1] < view[1] || rect[1] + CELL > view[1] + view[3]);
                if overlaps(rect, part) && !(sticks && !overlaps(part, view)) {
                    if self.tints {
                        tint(&mut *p.draw, stack, *at);
                    }
                    item(&mut p, stack, *at);
                    if p.hover(rect) {
                        p.fill([at[0], at[1], 16.0, 16.0], 0x60FF_FFFF);
                    }
                }
            }
            if clipped {
                let _ = p.draw.pop_clip();
            }
        }
    }

    fn draw_part(&mut self, p: &mut Painter<'_, Action>, world: &dyn World, part: Rect) {
        let Some(frame) = self.frame.clone() else { return };
        let [x, y, w, _] = frame.rect;
        p.framed(frame.rect, p.either(paint::EDGE, paint::LINE), p.either(paint::FLOOR, paint::PANEL));
        p.zone(frame.rect, Action::Store(Store::Area));
        if overlaps(part, frame.view) {
            let clipped = p.draw.push_clip(frame.view).is_ok();
            self.draw_pages(p, world, &frame, part);
            if clipped {
                let _ = p.draw.pop_clip();
            }
        }
        let most = frame.total - frame.view[3];
        if most > 0.0 {
            let track = [x + w - PAD - BAR, frame.view[1], BAR, frame.view[3]];
            let tall = (track[3] * track[3] / frame.total).round().max(12.0);
            p.fill(track, p.either(0x40FF_FFFF, paint::HOLE));
            let at = ((track[3] - tall) * self.scroll / most).round();
            p.fill([track[0], track[1] + at, BAR, tall], paint::ORANGE);
            p.zone([track[0] - 2.0, track[1], BAR + 4.0, track[3]], Action::Store(Store::Bar));
        }
        let label = world.say("hql.storage.plain");
        let wide = p.width(&label) + 10.0;
        let button = x + w - PAD - wide;
        p.button([button, y + 3.0, wide, 14.0], &label, false, Action::Store(Store::Plain));
        let title = world.say("hql.storage");
        let mut left = x + PAD + p.width(&title) + 8.0;
        if button - 6.0 - left < BOX[1] {
            // No room for both: the box says what this is.
            left = x + PAD;
        } else {
            p.text(&title, x + PAD, y + 6.0, p.either(paint::PEACH, paint::INK));
        }
        self.draw_box(p, world, [left, y + 3.0, (button - 6.0 - left).min(BOX[0]), 14.0]);
        let [left, top] = frame.own;
        p.fill([x + PAD, top - FOOTER + 2.0, w - 2.0 * PAD, 1.0], p.either(paint::EDGE, paint::HOLE));
        p.text(&world.say("hql.storage.inventory"), left, top - 11.0, p.either(paint::SOFT, paint::INK));
        for (top, rows) in [(top, 3), (top + 3.0 * CELL + 4.0, 1)] {
            wells(p, [left, top], rows * 9, part);
            p.zone([left, top, WIDE, rows as f32 * CELL], Action::Store(Store::Through));
        }
    }

    fn draw_box(&self, p: &mut Painter<'_, Action>, world: &dyn World, rect: Rect) {
        let [x, y, w, _] = rect;
        let some = !self.query.text.is_empty();
        let edge = if some { paint::GOLD } else if self.focused || p.hover(rect) { paint::ORANGE } else { paint::EDGE };
        p.framed(rect, edge, if some { paint::LIT } else { paint::WELL });
        p.zone(rect, Action::Store(Store::Search));
        p.glass(x + 4.0, y + 4.0, if self.focused { paint::ORANGE } else { paint::FAINT });
        let room = w - 19.0 - if some { 10.0 } else { 0.0 };
        if !some && !self.focused {
            let hint = p.fit(&world.say("hql.storage.search"), room);
            p.text(&hint, x + 15.0, y + 3.0, paint::FAINT);
            return;
        }
        let colour = if self.frame.as_ref().is_some_and(|f| f.pages.is_empty()) { paint::RED } else { paint::WHITE };
        self.query.draw(p, [x + 15.0, y + 3.0], room, colour, self.focused, world.millis());
        if some {
            let cross = [x + w - 13.0, y + 1.0, 12.0, 12.0];
            p.zone(cross, Action::Store(Store::Clear));
            p.text("x", cross[0] + 3.0, y + 3.0, if p.hover(cross) { paint::ORANGE } else { paint::SOFT });
        }
    }

    fn draw_pages(&mut self, p: &mut Painter<'_, Action>, world: &dyn World, frame: &Frame, part: Rect) {
        let (view, mut heads) = (frame.view, HashSet::new());
        if frame.pages.is_empty() {
            let why = if self.pages.is_empty() { "hql.storage.none" } else { "hql.storage.nothing" };
            p.centred(&world.say(why), [view[0], view[1] + 20.0, view[2], 10.0], p.either(paint::FAINT, paint::INK));
        }
        for &(n, at) in &frame.pages {
            let [x, y] = self.place(frame, at);
            let Some(page) = self.pages.get_mut(&n) else { continue };
            let tall = page.rows() as f32 * CELL;
            let block = [x, y, WIDE, NAME + tall];
            if !overlaps(block, view) || !overlaps([x - 1.0, y - 1.0, WIDE + 2.0, NAME + tall + 2.0], part) {
                continue;
            }
            let open = self.open == Some(Shown::Page(n));
            let slots = [x, y + NAME, WIDE, tall];
            // Only what shows can be clicked.
            let top = slots[1].max(view[1]);
            let seen = [x, top, WIDE, ((slots[1] + tall).min(view[1] + view[3]) - top).max(0.0)];
            let hovered = p.hover(block) && inside(view, p.mouse);
            let colour = if open { paint::ORANGE } else if hovered { paint::PEACH } else { paint::SOFT };
            // On the light panel the frame alone tells them apart.
            p.text(&name(n), x + 1.0, y + 2.0, p.either(colour, paint::INK));
            if let Some(worth) = page.worth.filter(|n| self.values && *n > 0.0) {
                let said = crate::chest::said(worth);
                p.text(&said, x + WIDE - 1.0 - p.width(&said), y + 2.0, p.either(paint::GOLD, paint::INK));
            }
            if open || hovered {
                let edge = if open { paint::ORANGE } else { p.either(paint::PEACH, paint::INK) };
                p.fill([x - 1.0, slots[1] - 1.0, WIDE + 2.0, tall + 2.0], edge);
            }
            if open || page.known {
                wells(p, [x, slots[1]], page.rows() * 9, part);
            } else {
                p.framed(slots, p.either(paint::EDGE, paint::LINE), p.either(paint::WELL, paint::HOLE));
            }
            if open {
                p.zone(seen, Action::Store(Store::Through));
                continue;
            }
            p.zone([x, y.max(view[1]), WIDE, (seen[1] + seen[3] - y.max(view[1])).max(0.0)], Action::Store(Store::Page(n)));
            if !page.known {
                p.centred(&world.say("hql.storage.unknown"), slots, p.either(paint::FAINT, paint::WHITE));
                continue;
            }
            for (i, cell) in page.cells.iter_mut().enumerate() {
                let rect = [x + (i % 9) as f32 * CELL, slots[1] + (i / 9) as f32 * CELL, CELL, CELL];
                if cell.snbt.is_none() || !overlaps(rect, view) || !overlaps(rect, part) {
                    continue;
                }
                let id = cell.snbt.as_deref().unwrap_or_default();
                let head = id.contains("player_head");
                let fits = !head || heads.len() < HEADS || heads.contains(id);
                if head && fits {
                    heads.insert(id.to_owned());
                }
                let letter = letter(id);
                match cell.stack(world).filter(|_| fits) {
                    Some(stack) => {
                        let at = [rect[0] + 1.0, rect[1] + 1.0];
                        if self.tints {
                            tint(&mut *p.draw, stack, at);
                        }
                        item(p, stack, at);
                    }
                    None => p.centred(&letter, rect, paint::SOFT),
                }
                if inside(view, p.mouse) && p.hover(rect) {
                    p.fill([rect[0] + 1.0, rect[1] + 1.0, 16.0, 16.0], 0x60FF_FFFF);
                }
            }
        }
    }

    /// Shows which slots of the pages hold what is searched for, over the items.
    pub fn mark(&mut self, p: &mut Painter<'_, Action>, world: &dyn World, search: &Search<'_>) {
        let own = asked(&self.query.text);
        self.mark_box(p, world, LIST_BOX, search);
        self.mark_box(p, world, OWN_BOX, &Search { asked: &own, lore: search.lore, only: false });
    }
    fn mark_box(&mut self, p: &mut Painter<'_, Action>, world: &dyn World, which: usize, search: &Search<'_>) {
        let Some(frame) = self.frame.clone().filter(|_| !search.asked.is_empty()) else { return };
        let clipped = p.draw.push_clip(frame.view).is_ok();
        for &(n, at) in &frame.pages {
            let [x, y] = self.place(&frame, at);
            let Some(page) = self.pages.get_mut(&n) else { continue };
            let slots = [x, y + NAME, WIDE, page.rows() as f32 * CELL];
            if !overlaps(slots, frame.view) {
                continue;
            }
            let lit = page.lit(world, which, search.asked, search.lore).iter();
            let lit: Vec<_> = lit.map(|i| [x + (i % 9) as f32 * CELL + 1.0, slots[1] + (i / 9) as f32 * CELL + 1.0]).collect();
            if search.only {
                for rect in around(slots, &lit) {
                    p.fill(rect, VEIL);
                }
            }
            for [x, y] in lit {
                for edge in [[x, y, 16.0, 1.0], [x, y + 15.0, 16.0, 1.0], [x, y + 1.0, 1.0, 14.0], [x + 15.0, y + 1.0, 1.0, 14.0]] {
                    p.fill(edge, paint::GOLD);
                }
            }
        }
        if clipped {
            let _ = p.draw.pop_clip();
        }
    }

    /// The kept item under the pointer, and which it is; those of the open page are the game's.
    pub fn under(&self, mouse: [f32; 2]) -> Option<(usize, &ItemStack)> {
        let frame = self.frame.as_ref().filter(|f| self.on() && inside(f.view, mouse))?;
        frame.pages.iter().filter(|p| self.open != Some(Shown::Page(p.0))).find_map(|&(n, at)| {
            let [x, y] = self.place(frame, at);
            let page = self.pages.get(&n).filter(|_| inside([x, y + NAME, WIDE, 6.0 * CELL], mouse))?;
            let i = ((mouse[1] - y - NAME) / CELL) as usize * 9 + ((mouse[0] - x) / CELL) as usize;
            Some((n * 54 + i, page.cells.get(i)?.stack.as_ref()?.as_ref()?))
        })
    }

    /// A press on `what`; true when the game must not hear of it.
    pub fn press(&mut self, world: &dyn World, what: Store, mouse: [f32; 2], right: bool) -> bool {
        match what {
            Store::Search if !right => {
                self.query.to_end();
                self.focused = true;
            }
            Store::Search | Store::Clear => {
                self.query.set(String::new());
                self.searched();
                self.focused = true;
            }
            Store::Through => return false,
            Store::Area => {}
            Store::Plain => self.turn(),
            Store::Bar => {
                self.held = true;
                self.drag(mouse);
            }
            Store::Page(n) => {
                let now = world.millis();
                if !self.pressed.is_some_and(|(page, at)| page == n && now.saturating_sub(at) < AGAIN) {
                    self.pressed = Some((n, now));
                    world.run(&command(n));
                }
            }
        }
        true
    }
    /// The pointer moves with the button down: true when it holds the bar.
    pub fn drag(&mut self, mouse: [f32; 2]) -> bool {
        let Some(frame) = self.frame.as_ref().filter(|_| self.held) else { return false };
        let (top, tall) = (frame.view[1], frame.view[3]);
        let knob = (tall * tall / frame.total).round().max(12.0);
        let part = ((mouse[1] - top - knob / 2.0) / (tall - knob).max(1.0)).clamp(0.0, 1.0);
        self.scroll = (part * (frame.total - tall).max(0.0)).round();
        true
    }
    pub fn release(&mut self) {
        self.held = false;
    }
    /// The wheel: true when the pointer is on the window.
    pub fn wheel(&mut self, mouse: [f32; 2], up: f32) -> bool {
        let Some(frame) = self.frame.as_ref().filter(|f| self.on() && inside(f.rect, mouse)) else { return false };
        self.scroll = (self.scroll - up * NOTCH).clamp(0.0, (frame.total - frame.view[3]).max(0.0)).round();
        true
    }
}

/// The empty slots, `many` in rows of nine, those in `part`.
fn wells(p: &mut Painter<'_, Action>, [x, y]: [f32; 2], many: usize, part: Rect) {
    p.fill([x, y, WIDE, many.div_ceil(9) as f32 * CELL], p.either(paint::EDGE, paint::LINE));
    for i in 0..many {
        let rect = [x + (i % 9) as f32 * CELL + 1.0, y + (i / 9) as f32 * CELL + 1.0, 16.0, 16.0];
        if overlaps(rect, part) {
            p.fill(rect, p.either(paint::WELL, paint::HOLE));
        }
    }
}
fn item(p: &mut Painter<'_, Action>, stack: &ItemStack, at: [f32; 2]) {
    let count = if stack.count() > 1 { stack.count().to_string() } else { String::new() };
    p.draw.gui_draw_item_with(stack, at, Some(&count));
}
/// What stands for an item that can't be drawn: the first letter of its name in the game.
fn letter(snbt: &str) -> String {
    let id = snbt.split_once("minecraft:").map_or("", |(_, id)| id);
    id.chars().next().map_or_else(|| "?".into(), |c| c.to_uppercase().collect())
}
