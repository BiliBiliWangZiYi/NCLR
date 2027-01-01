//! The item list beside an inventory, its search box, and the window of recipes over it.

use crate::buttons::{Buttons, Edit};
use crate::field::Field;
use crate::data::{Data, Kind, LINE, Part, Crafting, Way, asked, long, short, time};
use crate::price::{self, Prices};
use crate::finder::{Find, Finder, Target, Thing};
use crate::places::{self, Places};
use crate::profile::{Pv, Viewer};
use crate::paint::{self, Painter, Rect, inside, overlaps, styled};
use crate::storage::{Search, Storage, Store};
use mod_api::{Compound, DrawContext, ItemStack, Text};
use std::collections::HashMap;

/// What the interface needs of the game.
pub trait World {
    fn stack(&self, snbt: &str) -> Option<ItemStack>;
    /// Whether a loaded pack has this item model (`namespace:path`).
    fn has_model(&self, model: &str) -> bool;
    fn say(&self, key: &str) -> String;
    fn millis(&self) -> u64;
    /// How wide a tooltip's line is drawn, its bold parts included.
    fn width(&self, text: &Text) -> f32;
    /// Keeps the mod's setting `key`.
    fn set(&self, key: &str, value: &str);
    /// Puts the recipes (0), the uses (1), the lock (2), the search (3) or the bond (4) on key `key`.
    fn bind(&self, which: usize, key: &str);
    /// Asks the player whether to open this page.
    fn browse(&self, url: &str) -> bool;
    /// Whether shift is held.
    fn shift(&self) -> bool;
    /// The clipboard's text, and a text for it.
    fn paste(&self) -> Option<String>;
    fn copy(&self, text: &str) -> bool;
    /// Runs a command, given without its slash.
    fn run(&self, command: &str);
    /// The mod's own file `name`.
    fn load(&self, name: &str) -> Option<String>;
    fn keep(&self, name: &str, text: &str);
    /// An item as text, which `stack` reads back.
    fn snbt(&self, stack: &ItemStack) -> Option<String>;
    /// Its tooltip's lines, with `§` codes.
    fn lines(&self, stack: &ItemStack) -> Vec<String>;
    /// Whether the item kept as `snbt` is what is searched for, in its description too with `lore`.
    fn wanted(&self, snbt: &str, stack: Option<&ItemStack>, asked: &[String], lore: bool) -> bool;
    /// The item kept as `snbt`, ready to be searched.
    fn thing(&self, snbt: &str, prices: &Prices) -> Option<Thing>;
    /// Whether the mod's switch `key` is on.
    fn is(&self, key: &str) -> bool;
    /// Asks a page of the web; its answer goes to the profiles, with this number.
    fn fetch(&self, url: &str, number: u64);
    /// The part of SkyBlock the player is in, "" when unknown.
    fn area(&self) -> String;
}

/// Where the search box is: under the inventory, in the left corner, or under the list. It goes
/// under the list where it doesn't fit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Mid,
    Left,
    Right,
}

/// A key of the player's choice.
#[derive(Clone, Debug, Default)]
pub struct Key {
    /// `key.keyboard.r`
    pub name: String,
    /// Shift 1, control 2, alt 4.
    pub held: u32,
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct Options {
    pub place: Place,
    /// The keys that show how an item is made and what it is used in, the one that locks it, and the
    /// one that searches all the player has; the last binds two places of the inventory.
    pub keys: [Key; 14],
    /// The inventory buttons show in chests and menus too.
    pub everywhere: bool,
    /// The game's own containers are painted in the mod's colours; without, which is the theme
    /// Vanilla, all is in the game's greys.
    pub colours: bool,
    /// The place of the theme among the presets, and the player's own colour after them.
    pub theme: usize,
    pub accent: u32,
    /// Which of Diana's counts show.
    pub span: crate::mytho::Span,
    /// How long the marks of the chat stay, by its place among the choices.
    pub stays: usize,
    /// Which explosions are left out, by its place among the choices.
    pub blasts: usize,
    /// The places chosen among the settings' `PICKS`.
    pub picks: [usize; crate::settings::PICKS.len()],
    /// What items sell for shows in their tooltips, and what is on them beside.
    pub prices: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Slot(Part),
    /// The list's or the window's own area: a click there goes no further.
    List,
    Window,
    Search,
    Page(i32),
    Filter(usize),
    Settings,
    /// Keeps this value of a setting.
    Set(&'static str, &'static str),
    /// The next key pressed is to be this one of the two.
    Bind(usize),
    Wiki,
    /// How the price went, instead of the recipes.
    Graph,
    /// The way to the NPC of the page.
    Pin,
    /// One of the player's own buttons.
    Tile(usize),
    /// Opens their editor, and what its controls do.
    Buttons,
    Edit(Edit),
    /// The storage's pages and controls.
    Store(Store),
    /// The search of all the player has.
    Find(Find),
    /// The window of a player's profiles.
    Profile(Pv),
    /// A piece of the player's equipment beside them.
    Gear(usize),
    /// What shows over the world, and its editor.
    Hud(crate::hud::Move),
    Layout,
    /// The next event, over the inventory.
    Calendar,
    /// What is missing goes by its price, or by that of each point.
    Missing(bool),
    /// A button under one of the trackers, by its place among them.
    Track(usize, crate::hud::Track),
    /// The settings: a section, a theme, and the bars that mix a colour.
    Section(usize),
    /// A category of the settings, by its place; and what folds, by its name.
    Category(usize),
    Fold(&'static str),
    /// The search box of the settings.
    Look,
    Theme(usize),
    Mixer(usize),
    /// The lines of the scoreboard.
    Board(crate::board::Change),
    /// Starts the session of Diana's trackers again.
    Restart,
    /// The same for those of the mines, and for those of the forests.
    Dig,
    Chop,
    Slay,
    Farm,
    /// Those of the fishing, and of the events and the experimentation table.
    Sea,
    Fest,
    Zone,
    /// Silences a sound that was heard, or lets it be heard again.
    Hush(&'static str),
    /// The player's own shortcuts.
    Short(crate::shortcuts::Edit),
    /// The item that stands for an event, to be changed.
    Emblem(crate::settings::Emblem),
    /// A second more or less for a popup.
    Stretch(usize, bool),
    /// Opens the bazaar at this product.
    Bazaar(&'static str),
    Turn(i32),
    Tab(usize),
    Mode(bool),
    Back,
    Close,
}

/// The recipes shown for an item.
struct View {
    item: u32,
    uses: bool,
    tabs: Vec<(Way, Vec<u32>)>,
    tab: usize,
    page: usize,
}

const CELL: f32 = 18.0;
const WINDOW: f32 = 200.0;
const COLUMNS: usize = 14;
/// The kinds of items: which, its name and its icon.
const FILTERS: [(Option<Kind>, &str, &str); 5] = [
    (None, "hql.filter.all", "minecraft:nether_star"),
    (Some(Kind::Goods), "hql.filter.items", "minecraft:iron_sword"),
    (Some(Kind::Pet), "hql.filter.pets", "minecraft:bone"),
    (Some(Kind::Book), "hql.filter.books", "minecraft:enchanted_book"),
    (Some(Kind::Being), "hql.filter.beings", "minecraft:zombie_head"),
];
/// The detail of an item's value: its name, each part with its price, and the total.
struct Sheet {
    area: Rect,
    title: String,
    rows: Vec<Line>,
    total: String,
}
struct Line {
    name: String,
    /// Its icon, left of the name.
    item: Option<u32>,
    /// How many, and what one is worth.
    many: String,
    value: String,
}
/// The room an icon takes in a line, and how large it is.
const ICON: [f32; 2] = [13.0, 10.0];
fn wide(p: &Painter<'_, Action>, text: &str) -> f32 {
    paint::spans(text).iter().map(|s| p.width(&s.text)).sum()
}
/// How tall its lines are.
const ROW: f32 = 10.0;
/// How long "no recipe" shows, in milliseconds.
const NOTICE: u64 = 1500;
/// The longest between the two presses of a double click, in milliseconds.
const DOUBLE: u64 = 400;
/// How long the slots found stay found before they are looked at again, in milliseconds.
const LOOK: u64 = 50;
const VEIL: u32 = 0xB818_1818;
/// The most heads on a page: the game keeps 128 skins at once, for everything it shows, and the
/// players around need some.
const HEADS: usize = 72;
/// The most characters a search holds.
const LONGEST: usize = 60;

/// How high a line of the sacks' panel is, its picture included.
const SACK_LINE: f32 = 14.0;
const MISS_LINE: f32 = 12.0;
/// "- 93 (29,5M)"
fn sack_line(line: &crate::sacks::Line) -> String {
    let value = if line.value > 0.0 { crate::data::brief(line.value) } else { "?".into() };
    let what = if line.count > 0.0 { crate::data::long(line.count) } else { line.name.strip_suffix(" Sack").unwrap_or(&line.name).to_owned() };
    format!("§f- {what} §7(§6{value}§7)")
}
fn sack_total(world: &dyn World, total: f64) -> String {
    format!("§7{}: §6{} Coins", world.say("hql.sack.total"), crate::data::brief(total))
}

/// Where each page of `items` starts, with `room` places on each.
fn list_pages(data: &Data, items: &[u32], room: usize) -> Vec<usize> {
    let (mut starts, mut heads) = (vec![0], 0);
    for (n, &item) in items.iter().enumerate() {
        let head = usize::from(data.item(item).head);
        if n - starts[starts.len() - 1] == room || heads + head > HEADS {
            starts.push(n);
            heads = 0;
        }
        heads += head;
    }
    starts
}

/// Where the list's parts are.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub area: Rect,
    /// The places for items, those that something else covers left out.
    pub cells: Vec<[f32; 2]>,
    pub nav: Rect,
    pub search: Rect,
    /// The button right of the search box.
    pub settings: Rect,
    /// The buttons under the list, one for each kind of item.
    pub filters: [Rect; 5],
}

/// The list right of `window`, clear of `taken`; `None` without room for three columns.
pub fn layout([w, h]: [f32; 2], window: Rect, taken: &[Rect], place: Place) -> Option<Layout> {
    // As far as the window of recipes would reach, so opening it moves nothing.
    let from = (window[0] + window[2]).max(((w + WINDOW) / 2.0).ceil()) + 4.0;
    let columns = (((w - 4.0 - from) / CELL).floor().max(0.0) as usize).min(COLUMNS);
    if columns < 3 {
        return None;
    }
    let wide = columns as f32 * CELL;
    let x = (w - 4.0 - wide).floor();
    let corner = (window[0].min((w - WINDOW) / 2.0) - 8.0).floor().min(WINDOW);
    let apart = match place {
        Place::Mid if window[1] + window[3] + 20.0 <= h => {
            let bar = window[2].min(WINDOW);
            Some([(window[0] + (window[2] - bar) / 2.0).floor(), h - 19.0, bar, 16.0])
        }
        Place::Left if corner >= 80.0 => Some([4.0, h - 19.0, corner, 16.0]),
        _ => None,
    };
    let apart = apart.filter(|bar| !taken.iter().any(|&t| overlaps(t, *bar)));
    let bar = apart.unwrap_or([x, h - 19.0, wide, 16.0]);
    let foot = if apart.is_some() { h - 19.0 } else { h - 38.0 };
    let bottom = foot - 3.0;
    let each = ((wide + 2.0) / FILTERS.len() as f32).floor().min(26.0);
    let left = x + ((wide + 2.0 - each * FILTERS.len() as f32) / 2.0).floor();
    let top = 22.0;
    let rows = ((bottom - top) / CELL).floor().max(0.0) as usize;
    let cells: Vec<_> = (0..rows * columns)
        .map(|n| [x + (n % columns) as f32 * CELL, top + (n / columns) as f32 * CELL])
        .filter(|&[x, y]| !taken.iter().any(|&t| overlaps(t, [x, y, CELL, CELL])))
        .collect();
    (!cells.is_empty()).then_some(Layout {
        area: [x, 0.0, w - x, h],
        cells,
        nav: [x, 4.0, wide, 14.0],
        search: [bar[0], bar[1], bar[2] - 18.0, bar[3]],
        settings: [bar[0] + bar[2] - 16.0, bar[1], 16.0, bar[3]],
        filters: std::array::from_fn(|n| [left + n as f32 * each, foot, each - 2.0, 16.0]),
    })
}

/// The tooltip shown, one with more lines than the screen has room for.
#[derive(Default)]
struct Tip {
    key: String,
    /// The first line shown, and the furthest it goes: 0 when all of it fits.
    at: f32,
    end: usize,
    seen: u64,
}
/// How long after it was drawn a tooltip still counts as shown, in milliseconds.
const SHOWN: u64 = 200;
/// Lines a notch of the wheel moves.
const NOTCH: f32 = 3.0;

/// The part of a tooltip to show, and how many lines are above and below it.
#[derive(Clone, Debug, PartialEq)]
pub struct TipPart {
    pub lines: std::ops::Range<usize>,
    pub above: usize,
    pub below: usize,
    /// How far it is scrolled, from 0 to 1.
    pub at: f32,
}
/// Room kept at the right of a tooltip's lines for the bar.
pub const BAR: f32 = 6.0;

/// The bar that shows which part of a tooltip is on screen. Only to look at: the wheel moves it.
pub struct Bar {
    /// The tooltip's own size, without its frame.
    pub size: [f32; 2],
    pub at: f32,
    /// How much of the tooltip shows, from 0 to 1.
    pub part: f32,
}
impl Bar {
    pub fn draw(&self, draw: &mut dyn DrawContext, [x, y]: [f32; 2]) {
        let [w, h] = self.size;
        let left = x + w - 2.0;
        let tall = (h * self.part).round().clamp(8.0, h);
        draw.fill([left, y, 2.0, h], 0x60FF_FFFF);
        draw.fill([left, y + ((h - tall) * self.at).round(), 2.0, tall], paint::ink(paint::ORANGE));
    }
}
/// Where the game puts the tooltip of an item in a slot, with the pointer at `mouse`.
pub fn slot_tip([mx, my]: [f32; 2], [width, height]: [f32; 2], [w, h]: [f32; 2]) -> [f32; 2] {
    let (mut x, y) = (mx.trunc() + 12.0, my.trunc() - 12.0);
    if x + w > width - 4.0 {
        x = (x - 28.0 - w).max(4.0);
    }
    if x + w > width - 4.0 {
        x = (width - w - 4.0).max(4.0);
    }
    [x, y.min(height - h - 3.0).max(4.0)]
}
/// Where it puts one a mod asks for.
fn list_tip([mx, my]: [f32; 2], [width, height]: [f32; 2], [w, h]: [f32; 2]) -> [f32; 2] {
    let x = if mx + 12.0 + w > width { (mx - 24.0 - w).max(4.0) } else { mx + 12.0 };
    [x, (my - 12.0).min(height - h - 3.0)]
}

#[derive(Default)]
pub struct Ui {
    tip: Tip,
    /// The bar of the tooltip the game draws this frame, to go over it.
    pub bar: Option<Bar>,
    pub prices: Prices,
    pub sacks: crate::sacks::Sacks,
    pub chest: crate::chest::Chest,
    /// What the item pointed at is worth, this frame.
    sheet: Option<Sheet>,
    query: Field,
    pub buttons: Buttons,
    pub storage: Storage,
    pub finder: Finder,
    pub places: Places,
    pub missing: crate::missing::Missing,
    pub viewer: Viewer,
    /// The popups asked for with `/hql notif`.
    pub reminders: crate::remind::Reminders,
    pub hud: crate::hud::Hud,
    pub pets: crate::pet::Pets,
    pub bait: crate::bait::Bait,
    pub binds: crate::binds::Binds,
    pub mytho: crate::mytho::Mytho,
    pub party: crate::party::Party,
    /// The items the blocks of these two show, by what they were made from.
    pub looks: HashMap<String, Option<ItemStack>>,
    gear: crate::gear::Gear,
    /// What the player went to look for.
    pub target: Option<Target>,
    /// The button went down on something of ours: the game must not hear it go up, or it would
    /// throw what the pointer holds.
    pub held: bool,
    /// It went up on the storage's window with an item held, on no slot.
    pub astray: bool,
    focused: bool,
    filter: usize,
    page: usize,
    found: Option<Vec<u32>>,
    /// What the text comes to, when it is a calculation.
    answer: Option<String>,
    /// Everything of the inventory but what is searched is greyed.
    pub only: bool,
    pressed: Option<u64>,
    /// When the slots were last looked at, and where those searched are.
    lit: Option<(u64, Vec<[f32; 2]>)>,
    pub hidden: bool,
    view: Option<View>,
    graph: bool,
    /// The settings show, over the recipes if any.
    settings: bool,
    pub menu: crate::settings::Menu,
    /// The experimentation table's game, and the items it uncovered.
    pub table: crate::experiment::Table,
    pub uncovered: HashMap<usize, ItemStack>,
    /// What each of those is worth, once the prices are known.
    pub values: HashMap<usize, f64>,
    /// The chain that gives three clicks at the Superpairs, by the title of the game; until when to
    /// tell that it was reached.
    pub goals: HashMap<String, usize>,
    pub prize: u64,
    /// Whether the open menu is a minion's, and who is traded with.
    pub minion: bool,
    pub partner: Option<String>,
    /// The essence shop last seen and whether it shows over the open menu, and the attribute shards.
    pub shop: Option<crate::essence::Shop>,
    pub shop_shows: bool,
    pub shards: crate::shards::Shards,
    /// Whether the player has no booster cookie: the bazaar opens from afar with one alone.
    pub cookieless: bool,
    /// Where the bobber a fish bites is.
    pub bite: Option<[f64; 3]>,
    /// Which key waits for the player to press one.
    binding: Option<usize>,
    /// The player left for a link and comes back to what was open.
    away: bool,
    before: Vec<View>,
    stacks: HashMap<&'static str, Option<ItemStack>>,
    zones: Vec<(Rect, Action)>,
    drawn: bool,
    frame: u64,
    notice: Option<(String, u64)>,
    /// Where the list's pages start, for this many places.
    starts: (usize, Vec<usize>),
    size: [f32; 2],
    /// The screen the window was last drawn on.
    screen: [f32; 2],
}

impl Ui {
    /// Whether a window of ours is open in the place of the inventory.
    /// Whether something is being written.
    pub fn writes(&self) -> bool {
        self.focused || self.storage.focused
    }
    pub fn covers(&self) -> bool {
        self.view.is_some() || self.settings || self.buttons.editing() || self.hud.editing() || self.finder.open || self.viewer.open
    }
    /// Whether that window leaves no room for the list.
    pub fn fills(&self) -> bool {
        self.settings || self.buttons.editing() || self.hud.editing() || self.finder.open || self.viewer.open
    }
    /// Opens the editor of what shows over the world, on the next screen.
    pub fn show_hud(&mut self) {
        self.show(false);
        self.settings = false;
        self.hud.edit();
    }
    /// Opens the profiles of player `name` on the next screen.
    pub fn show_profile(&mut self, world: &dyn World, name: &str) {
        self.show(false);
        self.settings = false;
        self.viewer.start(world, name);
    }
    /// The player's equipment, in their inventory at `rect`.
    pub fn draw_gear(&mut self, draw: &mut dyn DrawContext, world: &dyn World, rect: Rect, mouse: [f32; 2], plain: bool, tints: bool) {
        let place = if world.area() == places::RIFT { "rift_equipment" } else { "equipment" };
        self.gear.read(world, &self.prices, self.places.of(place));
        self.gear.draw(&mut Painter { draw, mouse, zones: &mut self.zones, plain }, rect, tints);
    }
    /// What the essence shop and the attribute shards of the open menu at `rect` come to.
    pub fn draw_markets(&mut self, draw: &mut dyn DrawContext, world: &dyn World, rect: Rect, mouse: [f32; 2], taken: &[Rect], plain: bool) {
        let mut p = Painter { draw, mouse, zones: &mut self.zones, plain };
        if let Some(shop) = self.shop.as_ref().filter(|_| self.shop_shows) {
            shop.draw(&mut p, world, rect, self.prices.bazaar(&crate::essence::market(shop.which)), !self.cookieless);
        }
        self.shards.draw(&mut p, world, rect, taken, &self.prices, !self.cookieless);
    }
    /// What the open chest at `rect` is worth, its title `long` wide. The detail of one item goes
    /// where those of the chest are: they step aside.
    pub fn draw_chest(&mut self, draw: &mut dyn DrawContext, world: &dyn World, rect: Rect, long: f32, taken: &[Rect], plain: bool) {
        let mut p = Painter { draw, mouse: [-1.0; 2], zones: &mut self.zones, plain };
        self.chest.draw_total(&mut p, rect, long);
        if self.sheet.as_ref().is_some_and(|sheet| sheet.area[0] < rect[0]) {
            self.chest.hide();
        } else {
            self.chest.draw_rows(&mut p, world, rect, taken);
        }
    }
    /// Finds what the Accessory Bag or the Museum misses its place left of the menu at `menu`.
    pub fn place_missing(&mut self, draw: &dyn DrawContext, world: &dyn World, data: &Data, menu: Rect, taken: &[Rect]) {
        self.missing.panel = None;
        self.missing.load(world);
        if self.missing.looks(world.millis()) {
            let kept = self.places.items().map(|(place, item)| (place.to_owned(), item));
            let stored = self.storage.items().map(|(n, item)| (format!("page_{n}"), item));
            let prices = &self.prices;
            self.missing.count(data, |id| prices.any(id).filter(|p| *p > 0.0), kept.chain(stored));
        }
        if self.missing.open.is_none() {
            return;
        }
        let mut right = menu[0] - 3.0;
        // The player's own buttons may be beside the menu.
        for _ in 0..3 {
            if taken.iter().any(|&t| overlaps(t, [right - 18.0, menu[1], 18.0, menu[3]])) {
                right -= 20.0;
            }
        }
        let wide = (right - 3.0).min(190.0).floor();
        if wide < 90.0 {
            return;
        }
        let h = draw.size()[1];
        let lines = self.missing.lines().len().max(1);
        let base = 59.0 + if self.missing.partly { 20.0 } else { 0.0 };
        // Half of the screen at most.
        let fit = (((h / 2.0 - base) / MISS_LINE).floor().max(1.0) as usize).min(lines);
        let tall = base + fit as f32 * MISS_LINE;
        let y = (menu[1] + (menu[3] - tall) / 2.0).clamp(6.0, (h - 6.0 - tall).max(6.0)).floor();
        let rect = [right - wide, y, wide, tall];
        // The detail of a value goes there.
        if self.sheet.as_ref().is_some_and(|sheet| overlaps(sheet.area, rect)) {
            return;
        }
        self.missing.scroll = self.missing.scroll.min(lines - fit);
        self.missing.panel = Some(crate::missing::Panel { rect, fit });
    }
    /// The buttons of the trackers that show, over the player's own inventory at `menu`.
    pub fn draw_trackers(&mut self, draw: &mut dyn DrawContext, world: &dyn World, options: &Options, menu: Rect, taken: &[Rect], mouse: [f32; 2]) {
        let mut p = Painter { draw, mouse, zones: &mut self.zones, plain: !options.colours };
        self.hud.draw_trackers(&mut p, world, options.span, menu, taken);
    }
    pub fn draw_missing(&mut self, draw: &mut dyn DrawContext, world: &dyn World, data: &'static Data, mouse: [f32; 2], plain: bool) {
        let Some(crate::missing::Panel { rect, fit }) = self.missing.panel else { return };
        let mut p = Painter { draw, mouse, zones: &mut self.zones, plain };
        let [x, y, w, h] = rect;
        p.zone(rect, Action::Window);
        let bag = self.missing.open == Some(crate::missing::Place::Bag);
        p.text(&world.say(if bag { "hql.miss.bag" } else { "hql.miss.museum" }), x + 5.0, y + 5.0, paint::ORANGE);
        let done = format!("{}/{}", self.missing.done, self.missing.all);
        p.text(&done, x + w - 5.0 - p.width(&done), y + 5.0, paint::SOFT);
        p.rich(&format!("\u{a7}7{} : \u{a7}6{} Coins", world.say("hql.miss.total"), crate::data::brief(self.missing.total)), x + 5.0, y + 16.0, w - 8.0);
        // The two orders, the one chosen lit.
        let each = self.missing.by_point();
        let half = ((w - 13.0) / 2.0).floor();
        for (n, key) in ["hql.miss.price", if bag { "hql.miss.by_mp" } else { "hql.miss.by_xp" }].into_iter().enumerate() {
            let on = each == (n == 1);
            p.button([x + 5.0 + n as f32 * (half + 3.0), y + 27.0, half, 13.0], &world.say(key), on, Action::Missing(n == 1));
        }
        let unit = if bag { "MP" } else { "XP" };
        let lines = self.missing.lines();
        if lines.is_empty() {
            p.rich(&format!("\u{a7}a{}", world.say("hql.miss.none")), x + 5.0, y + 48.0, w - 8.0);
        }
        for (n, line) in lines.iter().skip(self.missing.scroll).take(fit).enumerate() {
            let area = [x + 2.0, y + 46.0 + n as f32 * MISS_LINE, w - 6.0, MISS_LINE];
            let row = match line {
                Ok(row) => row,
                Err((key, count)) => {
                    p.rich(&format!("\u{a7}e{} \u{a7}7({count})", world.say(key)), area[0] + 3.0, area[1] + 3.0, area[2] - 4.0);
                    continue;
                }
            };
            if p.hover(area) {
                p.fill(area, paint::RAISED);
            }
            let made = row.item.map(|i| data.item(i)).and_then(|item| self.stacks.entry(item.id).or_insert_with(|| world.stack(&drawable(item.snbt, |model| world.has_model(model)))).as_ref());
            if let Some(stack) = made {
                p.draw.item_stack(stack, [area[0] + 2.0, area[1]], MISS_LINE);
            }
            let (cost, colour) = match row.price {
                _ if row.held => (world.say("hql.miss.held"), 0xFF55_FF55),
                Some(price) => (row.each().filter(|_| each).map_or_else(|| crate::data::brief(price), |one| format!("{}/{unit}", crate::data::brief(one.round()))), paint::GOLD),
                None => (String::new(), paint::FAINT),
            };
            let long = p.width(&cost);
            p.text(&cost, area[0] + area[2] - 2.0 - long, area[1] + 2.0, colour);
            p.rich(&row.name, area[0] + MISS_LINE + 5.0, area[1] + 2.0, area[2] - MISS_LINE - 12.0 - long);
            p.zone(area, Action::Slot(Part { item: row.item, id: row.id, count: 1.0, chance: "" }));
        }
        if lines.len() > fit {
            let track = [x + w - 3.0, y + 46.0, 1.0, fit as f32 * MISS_LINE];
            let knob = (track[3] * fit as f32 / lines.len() as f32).max(6.0);
            let at = self.missing.scroll as f32 / (lines.len() - fit) as f32;
            p.fill([track[0], track[1] + ((track[3] - knob) * at).round(), 1.0, knob], paint::ORANGE);
        }
        if self.missing.partly {
            let note = p.wrap(&world.say(if bag { "hql.miss.pages" } else { "hql.miss.rooms" }), w - 10.0);
            for (n, line) in note.iter().take(2).enumerate() {
                p.text(line, x + 5.0, y + h - 24.0 + n as f32 * 10.0, paint::FAINT);
            }
        }
    }
    /// Finds the panel of the open sack its place right of the menu at `menu`, clear of `taken`.
    pub fn place_sacks(&mut self, draw: &dyn DrawContext, world: &dyn World, data: &Data, menu: Rect, taken: &[Rect], show: bool) -> Option<Rect> {
        self.sacks.panel = None;
        if !show || !self.prices.known() {
            return None;
        }
        let lines = self.sacks.list(data, &self.prices);
        if lines.is_empty() {
            return None;
        }
        if self.sacks.about != self.sacks.open {
            (self.sacks.about, self.sacks.scroll) = (self.sacks.open.clone(), 0);
        }
        let total: f64 = lines.iter().map(|l| l.value).sum();
        let [w, h] = draw.size();
        let long = |text: String| draw.text_width(&crate::data::plain(&text));
        let widest = lines.iter().map(|l| long(sack_line(l)) + SACK_LINE + 2.0).fold(0.0, f32::max);
        let wide = widest.max(long(world.say("hql.sack.value"))).max(long(sack_total(world, total))).ceil() + 12.0;
        let mut left = (menu[0] + menu[2] + 4.0).ceil();
        // Between what is over the list of items and what is under it.
        let (top, end) = (22.0, h - 42.0);
        let fit = (((end - top - 34.0) / SACK_LINE).floor().max(1.0) as usize).min(lines.len());
        let tall = 34.0 + fit as f32 * SACK_LINE;
        let y = (menu[1] + (menu[3] - tall) / 2.0).clamp(top, (end - tall).max(top)).floor();
        // The player's own buttons may be beside the menu.
        for _ in 0..3 {
            if taken.iter().any(|&t| overlaps(t, [left, y, 18.0, tall])) {
                left += 20.0;
            }
        }
        let wide = wide.min(w - 4.0 - left);
        if wide < 60.0 {
            return None;
        }
        let rect = [left, y, wide, tall];
        // The detail of a value goes there.
        if self.sheet.as_ref().is_some_and(|sheet| overlaps(sheet.area, rect)) {
            return None;
        }
        self.sacks.scroll = self.sacks.scroll.min(lines.len() - fit);
        self.sacks.panel = Some(crate::sacks::Panel { rect, total, lines, fit });
        Some(rect)
    }
    /// That panel, over the list's own zone.
    pub fn draw_sacks(&mut self, draw: &mut dyn DrawContext, world: &dyn World, data: &'static Data, mouse: [f32; 2], plain: bool) {
        let Some(panel) = &self.sacks.panel else { return };
        let mut p = Painter { draw, mouse, zones: &mut self.zones, plain };
        let [x, y, w, h] = panel.rect;
        p.framed(panel.rect, paint::EDGE, paint::WINDOW);
        p.zone(panel.rect, Action::Window);
        p.text(&world.say("hql.sack.value"), x + 5.0, y + 5.0, paint::ORANGE);
        p.rich(&sack_total(world, panel.total), x + 5.0, y + 16.0, w - 8.0);
        p.fill([x + 5.0, y + 27.0, w - 10.0, 1.0], paint::EDGE);
        let mut over = None;
        for (n, line) in panel.lines.iter().skip(self.sacks.scroll).take(panel.fit).enumerate() {
            let row = [x + 2.0, y + 30.0 + n as f32 * SACK_LINE, w - 6.0, SACK_LINE];
            if p.hover(row) {
                p.fill(row, paint::RAISED);
                over = Some(line);
            }
            let item = line.item.map(|i| data.item(i));
            let made = item.and_then(|item| self.stacks.entry(item.id).or_insert_with(|| world.stack(&drawable(item.snbt, |model| world.has_model(model)))).as_ref());
            match made {
                Some(stack) => {
                    p.draw.item_stack(stack, [row[0] + 2.0, row[1] + 1.0], SACK_LINE - 2.0);
                }
                None => {
                    let first: String = crate::data::plain(&line.name).chars().take(1).collect();
                    p.centred(&first, [row[0] + 2.0, row[1] + 1.0, SACK_LINE - 2.0, SACK_LINE - 2.0], paint::SOFT);
                }
            }
            p.rich(&sack_line(line), row[0] + SACK_LINE + 3.0, row[1] + 3.0, w - SACK_LINE - 9.0);
            if line.sold && !self.cookieless && let Some(item) = item {
                // Its colour is the only code in a name.
                let name = item.name.rsplit_once('§').and_then(|n| n.1.get(1..)).unwrap_or(item.name);
                p.zone(row, Action::Bazaar(name));
            }
        }
        if panel.lines.len() > panel.fit {
            let track = [x + w - 3.0, y + 30.0, 1.0, h - 34.0];
            let knob = (track[3] * panel.fit as f32 / panel.lines.len() as f32).max(6.0);
            let at = self.sacks.scroll as f32 / (panel.lines.len() - panel.fit) as f32;
            p.fill([track[0], track[1] + ((track[3] - knob) * at).round(), 1.0, knob], paint::ORANGE);
        }
        if let Some(line) = over {
            let coins = |n: f64| if n > 0.0 { format!("§6{} Coins", crate::data::long(n.round())) } else { "§8?".into() };
            let mut tip = vec![line.name.clone()];
            if line.count > 0.0 {
                tip.push(format!("§7{} : §f{}", world.say("hql.sack.count"), crate::data::long(line.count)));
                let each = line.value / line.count;
                tip.push(format!("§7{} : §6{} Coins", world.say("hql.sack.each"), crate::price::coins(each)));
            }
            tip.push(format!("§7Total : {}", coins(line.value)));
            if line.sold {
                tip.extend([String::new(), if self.cookieless { format!("§c{}", world.say("hql.essence.cookie")) } else { format!("§e{}", world.say("hql.shards.click")) }]);
            }
            let lines: Vec<_> = tip.iter().map(|line| paint::styled(line)).collect();
            let _ = p.draw.gui_tooltip(&lines, p.mouse);
        }
    }
    /// Opens the search of all the player has, for `query`, on the next screen.
    pub fn find(&mut self, world: &dyn World, query: String) {
        self.show(false);
        self.settings = false;
        self.finder.start(world.millis(), query, world.area() == places::RIFT);
        self.finder.gather(&self.places, &self.storage, &self.sacks, &self.prices);
    }
    /// The name of the list's item under the pointer.
    pub fn listed(&self, data: &Data, mouse: [f32; 2]) -> Option<String> {
        match self.at(mouse)? {
            Action::Slot(part) => Some(data.item(part.item?).name.to_owned()),
            _ => None,
        }
    }
    /// Leads the player to item `name` in `place`, or says why it can't.
    fn go(&mut self, world: &dyn World, name: String, place: String) {
        match places::way(&place, &world.area()) {
            Ok(command) => {
                // A chest may be a walk away.
                let long = if place.starts_with("chest_") { 300_000 } else { 60_000 };
                self.target = Some(Target { name, place, until: world.millis() + long, seen: false });
                command.iter().for_each(|command| world.run(command));
                self.close();
            }
            Err(why) => self.notice = Some((world.say(why), world.millis())),
        }
    }
    /// Opens the settings, or the editor of the inventory buttons, on the next screen.
    pub fn show(&mut self, editor: bool) {
        self.close();
        self.settings = !editor;
        if editor {
            self.buttons.edit();
        }
        (self.away, self.frame) = (true, 0);
    }

    #[cfg(test)]
    pub fn recipes_open(&self) -> bool {
        self.view.is_some()
    }

    #[cfg(test)]
    pub fn zones(&self) -> &[(Rect, Action)] {
        &self.zones
    }
    #[cfg(test)]
    pub fn window_rect(&self) -> Rect {
        window(self.size)
    }
    #[cfg(test)]
    pub fn tabs(&self) -> usize {
        self.view.as_ref().map_or(0, |v| v.tabs.len())
    }
    #[cfg(test)]
    pub fn pick(&mut self, tab: usize) {
        if let Some(view) = self.view.as_mut() {
            (view.tab, view.page) = (tab, 0);
        }
    }

    pub fn notify(&mut self, text: String, now: u64) {
        self.notice = Some((text, now));
    }

    /// A frame starts over an inventory.
    pub fn begin(&mut self, now: u64) {
        // Another inventory was opened since: packs may have changed, and nothing stays open.
        if now.saturating_sub(self.frame) > 400 {
            self.stacks.clear();
            self.buttons.forget_items();
            if !std::mem::take(&mut self.away) {
                self.close();
            }
            self.focused = false;
            self.held = false;
            self.storage.closed(now);
            self.sacks.open = None;
            self.missing.open = None;
            self.binds.from = None;
        }
        self.frame = now;
        if !self.settings {
            self.menu.forget();
        }
        self.zones.clear();
        self.drawn = false;
        self.bar = None;
        self.sheet = None;
    }
    fn close(&mut self) {
        self.settings = false;
        self.binding = None;
        self.menu.release();
        self.buttons.leave();
        self.hud.leave();
        self.finder.close();
        self.viewer.close();
        self.view = None;
        self.before.clear();
    }

    /// Which of the `total` lines of tooltip `key` to show on a screen this high; `None` when
    /// they all fit. A line of each end that is cut tells how much is missing.
    pub fn tip_part(&mut self, key: String, total: usize, height: f32, now: u64) -> Option<TipPart> {
        let room = (((height - 7.0) / 10.0).floor() as usize).max(4);
        let tip = &mut self.tip;
        if tip.key != key || now.saturating_sub(tip.seen) > SHOWN {
            (tip.key, tip.at) = (key, 0.0);
        }
        tip.seen = now;
        tip.end = if total > room { total - room + 1 } else { 0 };
        tip.at = tip.at.min(tip.end as f32);
        if tip.end == 0 {
            return None;
        }
        let from = tip.at.round() as usize;
        let to = if from == tip.end { total } else { (from + room - 1 - usize::from(from > 0)).min(total) };
        Some(TipPart { lines: from..to, above: from, below: total - to, at: from as f32 / tip.end as f32 })
    }
    /// The wheel over an item: true when its tooltip had more to show.
    pub fn wheel_tip(&mut self, up: f32, now: u64) -> bool {
        let tip = &mut self.tip;
        let more = tip.end > 0 && now.saturating_sub(tip.seen) <= SHOWN;
        if more {
            tip.at = (tip.at - up * NOTCH).clamp(0.0, tip.end as f32);
        }
        more
    }
    /// Whether an inventory was drawn just now.
    pub fn shown(&self, now: u64) -> bool {
        now.saturating_sub(self.frame) <= SHOWN
    }

    fn at(&self, mouse: [f32; 2]) -> Option<Action> {
        self.zones.iter().rev().find(|(rect, _)| inside(*rect, mouse)).map(|z| z.1)
    }

    /// The player's own buttons, on a screen that has them.
    pub fn draw_buttons(
        &mut self,
        draw: &mut dyn DrawContext,
        world: &dyn World,
        data: &Data,
        window: Rect,
        covered: &[Rect],
        mouse: [f32; 2],
        show: bool,
        plain: bool,
    ) {
        self.buttons.shown.clear();
        if show {
            let mut p = Painter { draw, mouse, zones: &mut self.zones, plain };
            self.buttons.draw(&mut p, world, data, window, covered);
        }
    }

    /// The countdown to the next event, over the inventory at `panel`.
    pub fn draw_next(&mut self, draw: &mut dyn DrawContext, world: &dyn World, panel: Rect, mouse: [f32; 2], unix: u64) {
        let taken = &self.buttons.shown;
        crate::calendar::draw(&mut Painter { draw, mouse, zones: &mut self.zones, plain: false }, world, unix, panel, taken);
    }
    /// Finds the storage its place over the game's `panel`.
    pub fn arrange(&mut self, world: &dyn World, size: [f32; 2], panel: Rect) {
        let asked = if self.answer.is_some() { Vec::new() } else { asked(&self.query.text) };
        self.storage.arrange(world, size, panel, !self.hidden, &Search { asked: &asked, lore: true, only: self.only });
        if self.storage.values {
            self.storage.weigh(world, &self.prices);
        }
    }
    /// The storage, under the game's slots.
    pub fn draw_storage(&mut self, draw: &mut dyn DrawContext, world: &dyn World, mouse: [f32; 2], plain: bool) {
        let mut p = Painter { draw, mouse, zones: &mut self.zones, plain };
        self.storage.draw(&mut p, world);
    }
    /// What goes over them: with `whole`, everything again.
    pub fn cover_storage(
        &mut self,
        draw: &mut dyn DrawContext,
        world: &dyn World,
        mouse: [f32; 2],
        plain: bool,
        whole: bool,
        live: &[([f32; 2], ItemStack)],
    ) {
        let asked = if self.answer.is_some() { Vec::new() } else { asked(&self.query.text) };
        let mut p = Painter { draw, mouse, zones: &mut self.zones, plain };
        self.storage.patch(&mut p, world, whole, live);
        self.storage.mark(&mut p, world, &Search { asked: &asked, lore: true, only: self.only });
    }
    /// The way back from the server's own storage menu, over its `panel`.
    pub fn draw_way_back(&mut self, draw: &mut dyn DrawContext, world: &dyn World, panel: Rect, mouse: [f32; 2], plain: bool) {
        let mut p = Painter { draw, mouse, zones: &mut self.zones, plain };
        let label = world.say("hql.storage.all");
        let wide = p.width(&label) + 10.0;
        let rect = [panel[0] + panel[2] - wide, (panel[1] - 17.0).max(1.0), wide, 14.0];
        p.button(rect, &label, false, Action::Store(Store::Plain));
    }

    /// The list and its search box.
    pub fn draw_list(
        &mut self,
        draw: &mut dyn DrawContext,
        world: &dyn World,
        data: &Data,
        options: &Options,
        window: Rect,
        taken: &[Rect],
        mouse: [f32; 2],
    ) {
        if std::mem::replace(&mut self.drawn, true) {
            return;
        }
        self.size = draw.size();
        let Some(at) = layout(self.size, window, taken, options.place) else { return };
        if self.found.is_none() {
            // A calculation asks for no item.
            let query = if self.answer.is_some() { "" } else { &self.query.text };
            self.found = Some(data.search(query, FILTERS[self.filter].0, true));
            self.starts.1.clear();
        }
        let mut zones = std::mem::take(&mut self.zones);
        let mut p = Painter { draw, mouse, zones: &mut zones, plain: !options.colours };
        p.zone(at.area, Action::List);
        let found = self.found.as_deref().unwrap_or_default();
        if self.starts.0 != at.cells.len() || self.starts.1.is_empty() {
            self.starts = (at.cells.len(), list_pages(data, found, at.cells.len()));
        }
        let pages = self.starts.1.len();
        self.page = self.page.min(pages - 1);

        // The detail of a value has nothing behind it: what it goes over steps aside.
        let hidden = |rect: Rect| self.sheet.as_ref().is_some_and(|sheet| overlaps(sheet.area, rect));
        let [x, y, w, h] = at.nav;
        if !hidden(at.nav) {
            p.turn([x, y, 16.0, h], true, Action::Page(-1));
            p.turn([x + w - 16.0, y, 16.0, h], false, Action::Page(1));
            p.centred(&format!("{}/{pages}", self.page + 1), [x + 16.0, y, w - 32.0, h], paint::WHITE);
        }

        let from = self.starts.1[self.page];
        let to = self.starts.1.get(self.page + 1).copied().unwrap_or(found.len());
        for (&item, &[x, y]) in found[from..to].iter().zip(&at.cells) {
            if hidden([x, y, CELL, CELL]) {
                continue;
            }
            let part = Part { item: Some(item), id: data.item(item).id, count: 1.0, chance: "" };
            slot(&mut p, &mut self.stacks, world, data, part, [x, y], false);
        }
        if found.is_empty() && !hidden([x, 30.0, w, 10.0]) {
            p.centred(&world.say("hql.nothing"), [x, 30.0, w, 10.0], paint::FAINT);
        }

        self.draw_search(&mut p, world, at.search, found.is_empty());
        p.plate(at.settings, self.settings);
        p.zone(at.settings, Action::Settings);
        let hole = if p.hover(at.settings) && !self.settings { paint::HOVERED } else { paint::RAISED };
        p.gear(at.settings[0] + 3.0, at.settings[1] + 3.0, if self.settings { paint::ORANGE } else { paint::WHITE }, hole);
        for (n, (rect, (_, _, icon))) in at.filters.into_iter().zip(FILTERS).enumerate() {
            p.plate(rect, n == self.filter);
            p.zone(rect, Action::Filter(n));
            let size = (rect[2] - 2.0).min(12.0);
            let place = [rect[0] + ((rect[2] - size) / 2.0).floor(), rect[1] + ((rect[3] - size) / 2.0).floor()];
            icon_at(&mut p, &mut self.stacks, world, icon, place, size);
        }
        self.zones = zones;
    }

    fn draw_search(&self, p: &mut Painter<'_, Action>, world: &dyn World, rect: Rect, empty: bool) {
        let [x, y, w, h] = rect;
        let edge = match self.only {
            true => paint::GOLD,
            false if self.focused || p.hover(rect) => paint::ORANGE,
            false => paint::EDGE,
        };
        p.framed(rect, edge, if self.only { paint::LIT } else { paint::WELL });
        p.zone(rect, Action::Search);
        p.glass(x + 4.0, y + 5.0, if self.focused { paint::ORANGE } else { paint::FAINT });
        let (left, mut room, line) = (x + 15.0, w - 19.0, y + ((h - 8.0) / 2.0).floor());
        if let Some(answer) = &self.answer {
            let text = format!("= {answer}");
            let wide = p.width(&text);
            if p.width(&self.query.text) + wide + 8.0 <= room {
                p.text(&text, x + w - 4.0 - wide, line, paint::GOLD);
                room -= wide + 6.0;
            } else {
                // Too long to go beside what it comes from.
                let text = p.fit(&text, w - 8.0);
                let wide = p.width(&text) + 8.0;
                p.framed([x + w - wide, y - 15.0, wide, 14.0], paint::EDGE, paint::WELL);
                p.text(&text, x + w - wide + 4.0, y - 12.0, paint::GOLD);
            }
        }
        if self.query.text.is_empty() && !self.focused {
            let hint = p.fit(&world.say("hql.search"), room);
            p.text(&hint, left, line, paint::FAINT);
            return;
        }
        let colour = if empty { paint::RED } else { paint::WHITE };
        self.query.draw(p, [left, line], room, colour, self.focused, world.millis());
    }

    /// Greys the inventory `panel` but for the slots `find` finds what is asked in; it gives the
    /// places of their items. Nothing is greyed while nothing is asked.
    pub fn draw_veil(
        &mut self,
        draw: &mut dyn DrawContext,
        now: u64,
        panel: Rect,
        find: impl FnOnce(&[String]) -> Vec<[f32; 2]>,
    ) {
        let asked = asked(&self.query.text);
        if !self.only || asked.is_empty() || self.answer.is_some() {
            return;
        }
        if self.lit.as_ref().is_none_or(|(at, _)| now.saturating_sub(*at) >= LOOK) {
            self.lit = Some((now, find(&asked)));
        }
        let lit = self.lit.as_ref().map_or(&[][..], |l| &l.1);
        for rect in paint::around(panel, lit) {
            draw.fill(rect, VEIL);
        }
    }

    /// The window that is open, in the place of the inventory.
    pub fn draw_window(&mut self, draw: &mut dyn DrawContext, world: &dyn World, data: &Data, options: &Options, mouse: [f32; 2]) {
        self.screen = draw.size();
        if self.finder.open {
            if self.finder.stale(&self.prices) {
                self.finder.gather(&self.places, &self.storage, &self.sacks, &self.prices);
            }
            self.finder.read(world, data, &self.prices);
            let mut p = Painter { draw, mouse, zones: &mut self.zones, plain: false };
            return self.finder.draw(&mut p, world);
        }
        if self.viewer.open {
            self.viewer.read(world);
            let mut p = Painter { draw, mouse, zones: &mut self.zones, plain: false };
            return self.viewer.draw(&mut p, world, data, &self.prices);
        }
        if self.buttons.editing() {
            let mut p = Painter { draw, mouse, zones: &mut self.zones, plain: false };
            return self.buttons.draw_editor(&mut p, world, data, options.everywhere);
        }
        if self.hud.editing() {
            let mut p = Painter { draw, mouse, zones: &mut self.zones, plain: false };
            return self.hud.draw_editor(&mut p, world);
        }
        match self.settings {
            true => {
                self.hud.load(world);
                self.hud.board.drag(world, mouse[1]);
                self.hud.picture_all(world);
                let mut p = Painter { draw, mouse, zones: &mut self.zones, plain: false };
                self.menu.draw(&mut p, world, options, self.binding, &self.hud);
            }
            false => self.draw_recipes(draw, world, data, mouse),
        }
    }

    fn draw_recipes(&mut self, draw: &mut dyn DrawContext, world: &dyn World, data: &Data, mouse: [f32; 2]) {
        let Some(view) = self.view.as_mut() else { return };
        let mut zones = std::mem::take(&mut self.zones);
        let mut p = Painter { draw, mouse, zones: &mut zones, plain: false };
        let stacks = &mut self.stacks;
        let window = window(p.draw.size());
        let [x, y, w, h] = window;
        p.framed(window, paint::EDGE, paint::WINDOW);
        p.zone(window, Action::Window);

        let item = data.item(view.item);
        let subject = Part { item: Some(view.item), id: item.id, count: 1.0, chance: "" };
        let mut left = x + 6.0;
        if !self.before.is_empty() {
            p.turn([left, y + 6.0, 14.0, 14.0], true, Action::Back);
            left += 18.0;
        }
        slot(&mut p, stacks, world, data, subject, [left, y + 4.0], false);
        let label = world.say("hql.wiki");
        // The sign of a link, then the word.
        let wide = p.width(&label) + 21.0;
        let wiki = x + w - 23.0 - wide;
        p.button([wiki, y + 6.0, wide, 14.0], "", false, Action::Wiki);
        p.link(wiki + 5.0, y + 10.0, paint::WHITE);
        p.text(&label, wiki + 17.0, y + 9.0, paint::WHITE);
        let being = item.kind == crate::data::Kind::Being;
        let stands = if being { crate::aids::stands(item.id) } else { Vec::new() };
        let sign = wiki - 17.0;
        if !stands.is_empty() {
            let lit = crate::aids::pinned(item.id);
            p.button([sign, y + 6.0, 14.0, 14.0], "", lit, Action::Pin);
            // A pin: its head, its collar, its point.
            let ink = if lit { paint::GOLD } else { paint::WHITE };
            for part in [[5.0, 2.0, 4.0, 4.0], [4.0, 6.0, 6.0, 1.0], [6.0, 7.0, 2.0, 5.0]] {
                p.fill([sign + part[0], y + 6.0 + part[1], part[2], part[3]], ink);
            }
        } else if !being {
            p.button([sign, y + 6.0, 14.0, 14.0], "", self.graph, Action::Graph);
            for (n, high) in [3.0, 6.0, 4.0, 8.0].into_iter().enumerate() {
                p.fill([sign + 3.0 + n as f32 * 2.0, y + 17.0 - high, 1.0, high], paint::WHITE);
            }
        }
        p.rich(item.name, left + 21.0, y + 9.0, sign - 4.0 - left - 21.0);
        p.button([x + w - 20.0, y + 6.0, 14.0, 14.0], "x", false, Action::Close);

        let half = ((w - 15.0) / 2.0).floor();
        for (i, (uses, key)) in [(false, "hql.recipes"), (true, "hql.uses")].into_iter().enumerate() {
            let rect = [x + 6.0 + i as f32 * (half + 3.0), y + 25.0, half, 14.0];
            let label = world.say(key);
            if data.ways(view.item, uses).is_empty() {
                p.disabled(rect, &label);
            } else {
                p.button(rect, &label, view.uses == uses, Action::Mode(uses));
            }
        }
        for (i, (way, recipes)) in view.tabs.iter().enumerate() {
            let rect = [x + 6.0 + i as f32 * 31.0, y + 42.0, 29.0, 16.0];
            p.plate(rect, i == view.tab);
            p.zone(rect, Action::Tab(i));
            icon_at(&mut p, stacks, world, way_icon(*way), [rect[0] + 2.0, rect[1] + 2.0], 12.0);
            let count = short(recipes.len() as f64);
            p.text(&count, rect[0] + 27.0 - p.width(&count), rect[1] + 4.0, paint::SOFT);
        }

        if self.graph && !being {
            crate::market::draw_graph(&mut p, world, data, item.id, [x + 6.0, y + 62.0, w - 12.0, h - 68.0]);
            self.zones = zones;
            return;
        }
        if let Some((island, at)) = stands.first() {
            p.centred(&format!("{island}  {} {} {}{}", at[0], at[1], at[2], if stands.len() > 1 { "  +" } else { "" }), [x + 6.0, y + h - 30.0, w - 12.0, 10.0], paint::PEACH);
        }
        let Some((_, recipes)) = view.tabs.get(view.tab) else {
            let key = if view.uses { "hql.no_uses" } else { "hql.no_recipes" };
            p.centred(&world.say(key), [x + 6.0, y + 62.0, w - 12.0, 20.0], paint::FAINT);
            self.zones = zones;
            return;
        };
        let top = y + 62.0;
        let starts = pages(data, recipes, h - 62.0 - 21.0 - if stands.is_empty() { 0.0 } else { 10.0 });
        view.page = view.page.min(starts.len() - 1);
        let from = starts[view.page];
        let to = starts.get(view.page + 1).copied().unwrap_or(recipes.len());
        let mut line = top;
        for &n in &recipes[from..to] {
            let recipe = &data.recipes[n as usize];
            card(&mut p, stacks, world, data, &self.prices, recipe, view.item, [x + 6.0, line, w - 12.0, height(recipe) - 2.0]);
            line += height(recipe);
        }
        let foot = [x + 6.0, y + h - 18.0, w - 12.0, 14.0];
        if starts.len() > 1 {
            p.turn([foot[0], foot[1], 16.0, 14.0], true, Action::Turn(-1));
            p.turn([foot[0] + foot[2] - 16.0, foot[1], 16.0, 14.0], false, Action::Turn(1));
        }
        p.centred(&format!("{}/{}", view.page + 1, starts.len()), foot, paint::SOFT);
        self.zones = zones;
    }

    /// The tooltip of what the pointer is on, drawn last so nothing covers it.
    pub fn draw_tip(&mut self, draw: &mut dyn DrawContext, world: &dyn World, data: &Data, options: &Options, mouse: [f32; 2]) {
        let now = world.millis();
        if let Some((text, at)) = &self.notice
            && now.saturating_sub(*at) < NOTICE
        {
            let ([w, h], wide) = (draw.size(), draw.text_width(text) + 12.0);
            let (x, y) = (((w - wide) / 2.0).floor(), h - 40.0);
            draw.fill([x, y, wide, 16.0], paint::ink(paint::EDGE));
            draw.fill([x + 1.0, y + 1.0, wide - 2.0, 14.0], paint::ink(paint::WELL));
            draw.text(text, [x + 6.0, y + 4.0], paint::ink(paint::PEACH), true);
        }
        let under = self.at(mouse);
        let lines: Vec<String> = match under {
            Some(Action::Slot(part)) => self.describe(world, data, options, part),
            Some(Action::Filter(n)) => vec![world.say(FILTERS[n].1)],
            Some(Action::Settings) => vec![world.say("hql.settings")],
            Some(Action::Tile(n)) => vec![format!("§6/{}", self.buttons.command(n).unwrap_or_default())],
            Some(Action::Edit(edit)) => match self.buttons.tip(world, data, edit) {
                Some(line) => vec![line],
                None => return,
            },
            Some(Action::Store(Store::Page(_))) => match self.storage.under(mouse) {
                Some((_, stack)) => {
                    let mut lines = world.lines(stack);
                    enchanted(world, stack, &mut lines);
                    if options.prices {
                        let more = self.prices.stack(data, crate::stack::tag(stack), &lines, f64::from(stack.count()), &|key| world.say(key));
                        lines.extend(more);
                    }
                    lines
                }
                None => return,
            },
            Some(Action::Find(on)) => match self.finder.tip(world, &self.prices, data, on) {
                lines if lines.is_empty() => return,
                lines => lines,
            },
            Some(Action::Profile(on)) => match self.viewer.tip(world, data, options.prices.then_some(&self.prices), on).0 {
                lines if lines.is_empty() => return,
                lines => lines,
            },
            Some(Action::Gear(n)) => match self.gear.lines(n) {
                Some(lines) => {
                    let mut lines = lines.to_vec();
                    if let Some(stack) = self.gear.stack(n) {
                        enchanted(world, stack, &mut lines);
                    }
                    if options.prices {
                        let tag = self.gear.stack(n).and_then(crate::stack::tag);
                        lines.extend(self.prices.stack(data, tag, &lines, 1.0, &|key| world.say(key)));
                    }
                    lines
                }
                None => vec![world.say("hql.gear.none")],
            },
            Some(Action::Calendar) => crate::calendar::tip(world, crate::hud::unix()),
            Some(Action::Wiki) => vec![world.say("hql.wiki.hint")],
            Some(Action::Graph) => vec![world.say("hql.graph.hint")],
            Some(Action::Pin) => {
                let id = self.view.as_ref().map_or("", |v| data.item(v.item).id);
                let mut lines = vec![world.say(if crate::aids::pinned(id) { "hql.pin.off" } else { "hql.pin.on" })];
                lines.extend(crate::aids::stands(id).iter().map(|(island, at)| format!("§b{island} §7{} {} {}", at[0], at[1], at[2])));
                lines
            }
            Some(Action::Bind(_)) => vec![world.say("hql.keys.hint")],
            Some(Action::Emblem(crate::settings::Emblem::Open(_))) => vec![world.say("hql.notif.icon")],
            Some(Action::Emblem(crate::settings::Emblem::Take(crate::buttons::Icon::Goods(i)))) => vec![data.item(i).name.to_owned()],
            Some(Action::Tab(i)) => {
                let Some((way, recipes)) = self.view.as_ref().and_then(|v| v.tabs.get(i)) else { return };
                vec![world.say(way_name(*way)), format!("§7{}", recipes.len())]
            }
            Some(Action::Search) if !self.focused => {
                ["1", "2", "3", "4", "5"].iter().map(|n| format!("§7{}", world.say(&format!("hql.search.hint{n}")))).collect()
            }
            _ => return,
        };
        let mut lines = lines;
        if world.is("museum_tip") || world.is("bag_tip") {
            let stack = match under {
                Some(Action::Store(Store::Page(_))) => self.storage.under(mouse).map(|(_, stack)| stack),
                Some(Action::Find(Find::Icon(n))) => self.finder.stack(n),
                Some(Action::Gear(n)) => self.gear.stack(n),
                _ => None,
            };
            let id = match under {
                Some(Action::Slot(part)) => Some(part.id.to_owned()),
                _ => stack.and_then(crate::stack::tag).and_then(|tag| crate::stack::text(tag, "id")),
            };
            let given = stack.and_then(crate::stack::tag).is_some_and(|tag| crate::stack::entry(tag, crate::missing::GIVEN).and_then(crate::stack::whole) == Some(1));
            if let Some(id) = id {
                self.missing.owned.learn(now, self.places.items());
                if given {
                    self.missing.owned.gave(&id);
                }
                self.missing.owned.tell(&id, &mut lines, &|key| world.is(key), &|key| world.say(key));
            }
        }
        let long = match under {
            Some(Action::Slot(part)) => Some(format!("list {}", part.id)),
            Some(Action::Store(_)) => self.storage.under(mouse).map(|(n, _)| format!("storage {n}")),
            Some(Action::Find(Find::Icon(n))) => Some(format!("find {n}")),
            Some(Action::Profile(on)) => self.viewer.tip(world, data, None, on).1,
            Some(Action::Gear(n)) => Some(format!("gear {n}")),
            _ => None,
        };
        if let Some(key) = long
            && let Some(cut) = self.tip_part(key, lines.len(), draw.size()[1], now)
        {
            let ends = cut.ends(world, lines.iter().map(|l| world.width(&styled(l))).fold(0.0, f32::max));
            let (bar, [above, below]) = (cut.bar(&ends), ends.lines);
            let shown: Vec<_> = above.into_iter().chain(lines.drain(cut.lines).map(|l| styled(&l))).chain(below).collect();
            // This tooltip isn't kept under the screen's top as a slot's is.
            let mouse = [mouse[0], mouse[1].max(16.0)];
            if draw.gui_tooltip(&shown, mouse).is_ok() {
                let at = list_tip(mouse, draw.size(), bar.size);
                bar.draw(draw, at);
            }
            return;
        }
        let lines: Vec<_> = lines.iter().map(|l| styled(l)).collect();
        // Refused only for text nested deeper than any of these.
        let _ = draw.gui_tooltip(&lines, mouse);
    }

    fn describe(&self, world: &dyn World, data: &Data, options: &Options, part: Part) -> Vec<String> {
        let Some(i) = part.item else { return vec![nice(part.id)] };
        let item = data.item(i);
        let mut lines = vec![item.name.to_owned()];
        if part.count > 99.0 || part.id == "SKYBLOCK_COIN" {
            lines.push(format!("§6x {}", long(part.count)));
        }
        if !part.chance.is_empty() {
            lines.push(format!("§e{} {}", world.say("hql.chance"), part.chance));
        }
        if !item.lore.is_empty() {
            lines.extend(item.lore.split(LINE).map(str::to_owned));
        }
        if options.prices {
            lines.extend(self.prices.listed(data, i, part.count, &|key| world.say(key)));
        }
        lines
    }

    /// Works out what everything on the item pointed at is worth, for the top left corner:
    /// `tag` is what the server says of it, `lines` its name and description. Before the list,
    /// which leaves it the room.
    pub fn weigh(
        &mut self,
        draw: &mut dyn DrawContext,
        world: &dyn World,
        data: &Data,
        (tag, lines): (&Compound, &[String]),
        window: Rect,
        mouse: [f32; 2],
    ) {
        let Some(worth) = self.prices.worth(data, tag, lines) else { return };
        let parts: Vec<_> = worth.parts.iter().filter(|part| part.each.is_some() && !part.minor()).collect();
        if parts.iter().all(|part| part.name == price::BASE) {
            return;
        }
        let [w, h] = draw.size();
        let room = ((h - 8.0 - 34.0) / ROW).floor().max(2.0) as usize;
        let shown = if parts.len() > room { room - 1 } else { parts.len() };
        let mut rows: Vec<Line> = Vec::new();
        for part in &parts[..shown] {
            let known = part.item.map(|i| data.item(i)).filter(|item| item.kind != Kind::Pet);
            let name = if part.name == price::BASE {
                // A pet's level is in its own name only.
                known.map_or_else(|| lines.first().cloned().unwrap_or_default(), |item| item.name.trim().to_owned())
            } else if part.name.starts_with("hql.") { format!("§f{}", world.say(&part.name)) } else { part.name.clone() };
            let many = match part.each {
                Some(each) if part.count > 1.0 => format!("§7x{} ({})", price::figure(part.count), short(each).to_uppercase()),
                _ => String::new(),
            };
            rows.push(Line { name, item: part.item, many, value: price::rounded(part.total()) });
        }
        let rest = &parts[shown..];
        if !rest.is_empty() {
            let sum = rest.iter().map(|part| part.total()).sum();
            let name = format!("§7+{} {}", rest.len(), world.say("hql.value.more"));
            rows.push(Line { name, item: None, many: String::new(), value: price::rounded(sum) });
        }
        let p = Painter { draw, mouse, zones: &mut self.zones, plain: false };
        let title = lines.first().cloned().unwrap_or_default();
        let widest = rows.iter().map(|l| wide(&p, &l.name) + ICON[0] + wide(&p, &l.many) + p.width(&l.value) + 12.0).fold(wide(&p, &title), f32::max);
        // Nothing is behind the text: it stays beside the window, and its buttons, where there is room.
        let edge = self.buttons.shown.iter().map(|b| b[0]).filter(|&x| x >= 148.0).fold(window[0], f32::min);
        let across = widest.ceil().max(110.0).min((edge - 8.0).floor().max(110.0));
        let mut area = [4.0, 4.0, across, 34.0 + rows.len() as f32 * ROW];
        // The other corner when the pointer is in this one.
        if inside(area, mouse) {
            area[0] = w - 4.0 - across;
        }
        self.sheet = Some(Sheet { area, title, rows, total: format!("{} Coins", price::figure(worth.total)) });
    }
    pub fn draw_sheet(&mut self, draw: &mut dyn DrawContext, world: &dyn World, data: &Data, mouse: [f32; 2], plain: bool) {
        let Some(sheet) = &self.sheet else { return };
        let mut p = Painter { draw, mouse, zones: &mut self.zones, plain };
        let [x, y, w, _] = sheet.area;
        p.rich(&sheet.title, x, y + 2.0, w);
        p.fill([x, y + 13.0, w, 1.0], paint::EDGE);
        let mut top = y + 17.0;
        for line in &sheet.rows {
            let (figure, many) = (p.width(&line.value), wide(&p, &line.many));
            let room = (w - figure - 10.0 - ICON[0] - many).max(0.0);
            p.rich(&line.name, x + ICON[0], top, room);
            let after = x + ICON[0] + wide(&p, &line.name).min(room);
            if let Some(item) = line.item.map(|i| data.item(i)) {
                let stack = self.stacks.entry(item.id).or_insert_with(|| world.stack(&drawable(item.snbt, |model| world.has_model(model))));
                if let Some(stack) = stack {
                    p.draw.item_stack(stack, [x, top - 1.0], ICON[1]);
                }
            }
            p.rich(&line.many, after + 4.0, top, many + 1.0);
            p.text(&line.value, x + w - figure, top, paint::PEACH);
            top += ROW;
        }
        p.fill([x, top, w, 1.0], paint::EDGE);
        p.text("Total", x, top + 5.0, paint::WHITE);
        let figure = p.width(&sheet.total);
        p.text(&sheet.total, x + w - figure, top + 5.0, paint::ORANGE);
    }
    /// Shows how item `item` is made or, with `uses`, what it goes in.
    pub fn open(&mut self, data: &Data, item: u32, uses: bool) {
        let mut tabs: Vec<(Way, Vec<u32>)> = Vec::new();
        for &n in data.ways(item, uses) {
            let way = data.recipes[n as usize].way;
            match tabs.iter_mut().find(|t| t.0 == way) {
                Some(tab) => tab.1.push(n),
                None => tabs.push((way, vec![n])),
            }
        }
        tabs.sort_by_key(|t| t.0);
        self.settings = false;
        self.binding = None;
        let view = View { item, uses, tabs, tab: 0, page: 0 };
        if let Some(old) = self.view.replace(view)
            && old.item != item
        {
            self.before.push(old);
            let extra = self.before.len().saturating_sub(64);
            self.before.drain(..extra);
        }
    }
    fn open_or_say(&mut self, world: &dyn World, data: &Data, part: Part, uses: bool) {
        match part.item {
            Some(item) => self.open(data, item, uses),
            None => {
                let key = if uses { "hql.no_uses" } else { "hql.no_recipes" };
                self.notice = Some((world.say(key), world.millis()));
            }
        }
    }
    fn back(&mut self) {
        self.view = self.before.pop();
    }
    fn turn(&mut self, data: &Data, by: i32) {
        let size = self.size;
        let Some(view) = self.view.as_mut() else { return };
        let Some((_, recipes)) = view.tabs.get(view.tab) else { return };
        let count = pages(data, recipes, window(size)[3] - 83.0).len();
        view.page = (view.page as i32 + by).rem_euclid(count as i32) as usize;
    }
    fn turn_list(&mut self, by: i32) {
        let pages = self.starts.1.len().max(1);
        self.page = (self.page as i32 + by).rem_euclid(pages as i32) as usize;
    }

    /// A press; true when it was on something of ours and must go no further.
    pub fn press(&mut self, world: &dyn World, data: &Data, options: &Options, mouse: [f32; 2], button: i32) -> bool {
        let action = self.at(mouse);
        self.focused = action == Some(Action::Search);
        self.storage.focused = false;
        // A button of the mouse may be what copies: any but the left one, which chooses.
        if self.binding.take() == Some(crate::settings::COPY) && button > 0 {
            world.bind(crate::settings::COPY, &button_name(button));
            return true;
        }
        self.menu.focus(self.settings && action == Some(Action::Look), button == 1);
        if self.buttons.editing() {
            let edit = if let Some(Action::Edit(edit)) = action { Some(edit) } else { None };
            if button <= 1
                && let Some(said) = self.buttons.press(world, data, edit, mouse, button == 1)
            {
                self.notice = Some((world.say(said), world.millis()));
            }
            return true;
        }
        if self.hud.editing() {
            let what = if let Some(Action::Hud(what)) = action { Some(what) } else { None };
            if button <= 1 {
                self.hud.press(world, what, self.screen, mouse, button == 1);
            }
            return true;
        }
        let Some(action) = action else { return self.covers() };
        let right = button == 1;
        if action == Action::Store(Store::Through) {
            return false;
        }
        if button > 1 {
            return true;
        }
        match action {
            Action::Slot(part) => self.open_or_say(world, data, part, right),
            Action::Search if right => {
                self.query.set(String::new());
                self.asked_anew();
            }
            Action::Tile(n) => world.run(self.buttons.command(n).unwrap_or_default()),
            Action::Buttons => self.buttons.edit(),
            Action::Restart => self.mytho.restart(),
            Action::Dig => crate::later().dig = true,
            Action::Chop => crate::later().chop = true,
            Action::Slay => crate::later().slay = true,
            Action::Farm => crate::later().farm = true,
            Action::Sea => crate::later().sea = true,
            Action::Fest => crate::later().fest = true,
            Action::Zone => crate::later().zone = true,
            Action::Short(what) => self.menu.shorten(what, right),
            Action::Emblem(what) => self.menu.emblem(world, &mut self.hud, what),
            Action::Stretch(which, more) => self.hud.stretch(world, which, more),
            Action::Hush(id) => crate::sounds::turn(world, id),
            Action::Layout => {
                self.settings = false;
                self.hud.edit();
            }
            Action::Store(what) => return self.storage.press(world, what, mouse, right),
            Action::Find(what) => {
                if let Some((name, place)) = self.finder.press(what, mouse, right) {
                    self.go(world, name, place);
                }
            }
            Action::Profile(what) => self.viewer.press(world, what, mouse, right),
            Action::Gear(_) => world.run("equipment"),
            Action::Calendar => world.run("calendar"),
            Action::Track(n, what) => self.hud.track(world, n, what),
            Action::Missing(each) => self.missing.order(world, each),
            Action::Section(n) => self.menu.visit(n),
            Action::Category(n) => self.menu.category(n),
            Action::Fold(key) => self.menu.fold(key),
            Action::Theme(n) => {
                // The player's own colour goes on from the one chosen.
                if let Some(preset) = paint::PRESETS.get(n) {
                    world.set("theme_color", &format!("#{:06x}", preset.2 & 0xFF_FFFF));
                }
                world.set("theme", &n.to_string());
            }
            Action::Board(what) => self.hud.board.change(world, what),
            Action::Bazaar(name) => {
                if let Some(shop) = self.shop.as_mut().filter(|s| s.essence() == name) {
                    shop.away = true;
                }
                world.run(&format!("bz {name}"));
            }
            Action::Mixer(which) => self.menu.hold(world, options, which, mouse),
            Action::Hud(crate::hud::Move::Flip(n)) => self.hud.flip(world, n),
            Action::Search => {
                self.query.to_end();
                let now = world.millis();
                if self.pressed.take().is_some_and(|before| now.saturating_sub(before) <= DOUBLE) {
                    self.only = !self.only;
                    self.lit = None;
                } else {
                    self.pressed = Some(now);
                }
            }
            Action::Page(by) => self.turn_list(by),
            Action::Turn(by) => self.turn(data, by),
            Action::Filter(n) => {
                self.filter = n;
                (self.found, self.page) = (None, 0);
            }
            Action::Settings => self.settings = !self.settings,
            Action::Set(key, value) => world.set(key, value),
            Action::Bind(which) => self.binding = Some(which),
            Action::Graph => self.graph = !self.graph,
            Action::Pin => {
                if let Some(view) = &self.view {
                    crate::aids::turn_pin(data.item(view.item).id);
                }
            }
            Action::Wiki => {
                if let Some(view) = &self.view {
                    self.away = world.browse(&data.item(view.item).wiki());
                }
            }
            Action::Tab(i) => {
                if let Some(view) = self.view.as_mut() {
                    (view.tab, view.page) = (i, 0);
                }
            }
            Action::Mode(uses) => {
                if let Some(item) = self.view.as_ref().map(|v| v.item) {
                    self.open(data, item, uses);
                }
            }
            Action::Back => self.back(),
            Action::Close if self.settings => self.settings = false,
            Action::Close => self.close(),
            Action::List | Action::Window | Action::Look | Action::Edit(_) | Action::Hud(_) => {}
        }
        true
    }

    pub fn wheel(&mut self, data: &Data, mouse: [f32; 2], up: f32) -> bool {
        if self.hud.editing() {
            return true;
        }
        if self.buttons.editing() {
            self.buttons.wheel(up);
            return true;
        }
        if self.finder.open {
            self.finder.wheel(up);
            return true;
        }
        if self.viewer.open {
            self.viewer.wheel(up);
            return true;
        }
        if self.settings {
            self.menu.wheel(mouse, up);
            return true;
        }
        let by = if up > 0.0 { -1 } else { 1 };
        // It may be over the list.
        if self.view.is_none() && (self.sacks.wheel(mouse, up) || self.missing.wheel(mouse, up) || self.chest.wheel(mouse, up)) {
            return true;
        }
        if self.view.is_some() && inside(window(self.size), mouse) {
            self.turn(data, by);
        } else if self.zones.iter().any(|(rect, a)| *a == Action::List && inside(*rect, mouse)) {
            self.turn_list(by);
        } else {
            return self.covers() || self.shards.wheel(mouse, up) || self.storage.wheel(mouse, up);
        }
        true
    }

    /// The search changed.
    fn asked_anew(&mut self) {
        self.answer = crate::sum::answer(&self.query.text);
        self.lit = None;
        (self.found, self.page) = (None, 0);
    }

    pub fn typed(&mut self, world: &dyn World, c: char) -> bool {
        if self.hud.editing() {
            return true;
        }
        if self.finder.open {
            self.finder.typed(world.millis(), c);
            return true;
        }
        if self.viewer.open {
            self.viewer.typed(c);
            return true;
        }
        if self.buttons.editing() {
            self.buttons.typed(world, c);
            return true;
        }
        if self.settings && self.menu.typed(c) {
            return true;
        }
        if self.storage.typing() {
            self.storage.typed(c.encode_utf8(&mut [0; 4]));
            return true;
        }
        if self.focused {
            self.query.insert(c.encode_utf8(&mut [0; 4]), LONGEST);
            self.asked_anew();
        }
        self.focused
    }

    fn edit(&mut self, key: &str, control: bool, paste: impl FnOnce() -> Option<String>) {
        if matches!(key, "enter" | "keypad.enter" | "tab" | "escape") {
            self.focused = false;
        } else if self.query.edit(key, control, paste, LONGEST) {
            self.asked_anew();
        }
    }
    /// A key went down (`key.keyboard.r`): true when it must go no further. `slot` tells the
    /// SkyBlock item in the inventory slot under the pointer.
    #[allow(clippy::too_many_arguments)]
    pub fn key(
        &mut self,
        world: &dyn World,
        data: &Data,
        options: &Options,
        mouse: [f32; 2],
        name: &str,
        held: u32,
        repeat: bool,
        slot: impl FnOnce() -> Option<u32>,
        paste: impl FnOnce() -> Option<String>,
    ) -> bool {
        let key = name.strip_prefix("key.keyboard.").unwrap_or(name);
        let control = held & 2 != 0;
        if self.settings && self.menu.catch(name, held, repeat) {
            return true;
        }
        if let Some(which) = self.binding.take() {
            // Shift, control and alt go with a key, they aren't one.
            if repeat || ["shift", "control", "alt"].iter().any(|k| key.ends_with(&format!(".{k}"))) {
                self.binding = Some(which);
            } else if key != "escape" {
                // Two things on one key would hide one of them: the other takes the old one.
                for (other, _) in options.keys.iter().enumerate().filter(|(n, k)| *n != which && ![*n, which].contains(&crate::settings::COPY) && k.name == name && !(*n.min(&which) == crate::settings::WARP && *n.max(&which) == crate::settings::SHAFT)) {
                    world.bind(other, &options.keys[which].name);
                }
                world.bind(which, name);
            }
            return true;
        }
        if self.hud.editing() {
            if key != "escape" {
                return true;
            }
            self.close();
            return true;
        }
        if self.buttons.editing() {
            self.buttons.key(world, key, control, paste);
            return true;
        }
        if self.finder.open {
            self.finder.key(key, control, paste);
            return true;
        }
        if self.viewer.open {
            self.viewer.key(world, key, control, paste);
            return true;
        }
        if self.settings {
            self.settings = self.menu.key(key, control, paste);
            return true;
        }
        if control && key == "o" {
            self.hidden = !self.hidden;
            self.focused = false;
            self.close();
            return true;
        }
        if self.storage.typing() && !self.covers() && !(control && key == "f") {
            self.storage.key(key, control, paste);
            return true;
        }
        if self.hidden {
            return false;
        }
        if control && key == "f" {
            self.focused = true;
            self.storage.focused = false;
            self.query.to_end();
            return true;
        }
        if self.focused {
            self.edit(key, control, paste);
            return true;
        }
        let asked = options.keys[..2].iter().position(|k| k.name == name && k.held == held & 7);
        if let Some(uses) = asked.map(|which| which == 1) {
            // A key held down opens one page, not one after another.
            if repeat {
                return self.covers();
            }
            if let Some(Action::Slot(part)) = self.at(mouse) {
                self.open_or_say(world, data, part, uses);
                return true;
            }
            if !self.covers() {
                // With nothing to show, the key does what it does in the game.
                return slot().map(|item| self.open(data, item, uses)).is_some();
            }
        }
        if !self.covers() {
            return false;
        }
        match key {
            "escape" | "e" => self.close(),
            "backspace" => self.back(),
            "left" | "page.up" => self.turn(data, -1),
            "right" | "page.down" => self.turn(data, 1),
            _ => {}
        }
        true
    }
}

/// The lines that stand for what is above and below, and how wide the tooltip is with them.
pub struct Ends {
    pub lines: [Option<Text>; 2],
    wide: f32,
}
impl TipPart {
    /// For a tooltip whose lines, those not shown too, are at most `wide`: its box stays as it is
    /// while it scrolls.
    pub fn ends(&self, world: &dyn World, wide: f32) -> Ends {
        let space = world.width(&Text::literal(" ")).max(1.0);
        let lines = [("▲", self.above), ("▼", self.below)].map(|(sign, n)| {
            let text = format!("§8{sign} {n} ({})", world.say("hql.wheel"));
            let room = wide + BAR - world.width(&styled(&text));
            (n > 0).then(|| styled(&(text + &" ".repeat((room / space).ceil().max(0.0) as usize))))
        });
        let wide = lines.iter().flatten().map(|l| world.width(l)).fold(wide, f32::max);
        Ends { lines, wide }
    }
    pub fn bar(&self, ends: &Ends) -> Bar {
        let rows = self.lines.len() + ends.lines.iter().flatten().count();
        let total = self.above + self.lines.len() + self.below;
        Bar { size: [ends.wide, rows as f32 * 10.0], at: self.at, part: self.lines.len() as f32 / total as f32 }
    }
}
/// The window of recipes, over the middle of the screen.
fn window([w, h]: [f32; 2]) -> Rect {
    let tall = (h - 28.0).clamp(150.0, 268.0);
    [((w - WINDOW) / 2.0).floor(), ((h - 20.0 - tall) / 2.0).floor().max(2.0), WINDOW, tall]
}

fn height(recipe: &Crafting) -> f32 {
    match recipe.way {
        Way::Craft | Way::Forge => 62.0,
        Way::Kat => 36.0,
        Way::Shop | Way::Trade | Way::Drop => 24.0,
    }
}
/// Where each page of `recipes` starts, in a room this high.
fn pages(data: &Data, recipes: &[u32], room: f32) -> Vec<usize> {
    let (mut starts, mut filled) = (vec![0], 0.0);
    for (i, &n) in recipes.iter().enumerate() {
        let tall = height(&data.recipes[n as usize]);
        if filled > 0.0 && filled + tall - 2.0 > room {
            starts.push(i);
            filled = 0.0;
        }
        filled += tall;
    }
    starts
}

fn way_icon(way: Way) -> &'static str {
    match way {
        Way::Craft => "minecraft:crafting_table",
        Way::Forge => "minecraft:anvil",
        Way::Shop => "minecraft:emerald",
        Way::Trade => "minecraft:chest",
        Way::Kat => "minecraft:bone",
        Way::Drop => "minecraft:iron_sword",
    }
}
fn way_name(way: Way) -> &'static str {
    match way {
        Way::Craft => "hql.way.craft",
        Way::Forge => "hql.way.forge",
        Way::Shop => "hql.way.shop",
        Way::Trade => "hql.way.trade",
        Way::Kat => "hql.way.kat",
        Way::Drop => "hql.way.drop",
    }
}

/// `EMAN_4` as "Eman 4".
fn nice(id: &str) -> String {
    let word = |w: &str| {
        let mut chars = w.chars();
        chars.next().map_or(String::new(), |c| format!("{c}{}", chars.as_str().to_lowercase()))
    };
    id.split(['_', ';', '-']).map(word).collect::<Vec<_>>().join(" ")
}

/// Colours the enchantments in the tooltip of `stack`, and says which are missing.
fn enchanted(world: &dyn World, stack: &ItemStack, lines: &mut Vec<String>) {
    if let Some(tag) = crate::stack::tag(stack) {
        crate::enchants::change(tag, lines, world.is("enchant_colors"), world.is("enchant_missing"), world.shift()).apply(lines);
    }
}
/// Items without the model of a server pack that isn't loaded, which would show as missing.
pub fn drawable(snbt: &str, has_model: impl FnOnce(&str) -> bool) -> String {
    const KEY: &str = "\"minecraft:item_model\":\"";
    let whole = snbt.to_owned();
    let Some(start) = snbt.find(KEY) else { return whole };
    let Some(long) = snbt[start + KEY.len()..].find('"') else { return whole };
    let end = start + KEY.len() + long + 1;
    if has_model(&snbt[start + KEY.len()..end - 1]) {
        return whole;
    }
    let (before, after) = (&snbt[..start], &snbt[end..]);
    match after.strip_prefix(',') {
        Some(after) => format!("{before}{after}"),
        None => format!("{}{after}", before.strip_suffix(',').unwrap_or(before)),
    }
}

type Stacks = HashMap<&'static str, Option<ItemStack>>;

fn icon_at(p: &mut Painter<'_, Action>, stacks: &mut Stacks, world: &dyn World, item: &'static str, at: [f32; 2], size: f32) {
    let stack = stacks.entry(item).or_insert_with(|| world.stack(&format!("{{id:\"{item}\"}}")));
    if let Some(stack) = stack {
        p.draw.item_stack(stack, at, size);
    }
}

/// A slot's 18 pixel square, its item, and the zone that tells about it.
fn slot(p: &mut Painter<'_, Action>, stacks: &mut Stacks, world: &dyn World, data: &Data, part: Part, [x, y]: [f32; 2], well: bool) {
    let rect = [x, y, CELL, CELL];
    if well {
        p.framed(rect, paint::EDGE, paint::WELL);
    }
    let count = if part.count == 1.0 { String::new() } else { short(part.count) };
    let item = part.item.map(|i| data.item(i));
    let stack = item.and_then(|item| {
        stacks
            .entry(item.id)
            .or_insert_with(|| world.stack(&drawable(item.snbt, |model| world.has_model(model))))
            .as_ref()
    });
    match stack {
        Some(stack) => p.draw.gui_draw_item_with(stack, [x + 1.0, y + 1.0], Some(&count)),
        None => {
            let name = item.map_or_else(|| nice(part.id), |item| crate::data::plain(item.name));
            let first: String = name.chars().find(|c| c.is_alphanumeric()).into_iter().collect();
            p.centred(&first, rect, paint::SOFT);
            let wide = p.width(&count);
            p.text(&count, x + CELL - wide, y + 10.0, paint::WHITE);
        }
    }
    if p.hover(rect) {
        p.fill([x + 1.0, y + 1.0, 16.0, 16.0], 0x60FF_FFFF);
    }
    p.zone(rect, Action::Slot(part));
}

/// One recipe in `rect`, on the page of item `subject`.
fn card(p: &mut Painter<'_, Action>, stacks: &mut Stacks, world: &dyn World, data: &Data, prices: &Prices, recipe: &Crafting, subject: u32, rect: Rect) {
    let [x, y, w, h] = rect;
    p.fill(rect, 0x40_000000);
    let mut put = |p: &mut Painter<'_, Action>, part: Part, x: f32, y: f32| slot(p, stacks, world, data, part, [x, y], true);
    let empty = |p: &mut Painter<'_, Action>, x: f32, y: f32| p.framed([x, y, CELL, CELL], paint::EDGE, paint::WELL);
    let profit = if world.is("craft_profit") { crate::market::makes(data, prices, recipe) } else { None };
    match recipe.way {
        Way::Craft | Way::Forge => {
            for n in 0..9 {
                let (cx, cy) = (x + 3.0 + (n % 3) as f32 * CELL, y + 3.0 + (n / 3) as f32 * CELL);
                match recipe.parts.get(n).copied().flatten() {
                    Some(part) => put(p, part, cx, cy),
                    None => empty(p, cx, cy),
                }
            }
            p.arrow(x + 62.0, y + 25.0);
            put(p, recipe.made, x + 83.0, y + 21.0);
            let mut lines = Vec::new();
            if let Some((cost, made)) = profit {
                lines.push(format!("{} {}", world.say("hql.craft.cost"), crate::data::brief(cost)));
                lines.push(format!("Profit {}{}", if made < cost { "-" } else { "+" }, crate::data::brief((made - cost).abs())));
            }
            if recipe.seconds > 0.0 {
                lines.push(time(recipe.seconds));
            }
            if !recipe.note.is_empty() {
                lines.extend(p.wrap(&crate::data::plain(recipe.note), w - 109.0));
            }
            lines.truncate(6);
            let top = y + ((h - lines.len() as f32 * 9.0) / 2.0).floor();
            for (i, line) in lines.iter().enumerate() {
                let line = p.fit(line, w - 109.0);
                p.text(&line, x + 106.0, top + i as f32 * 9.0, paint::SOFT);
            }
        }
        Way::Shop | Way::Trade | Way::Kat => {
            let mut left = x + 2.0;
            for part in recipe.parts.iter().flatten().take(6) {
                put(p, *part, left, y + 2.0);
                left += CELL;
            }
            p.arrow(left + 4.0, y + 6.0);
            put(p, recipe.made, left + 24.0, y + 2.0);
            if let Some(owner) = recipe.owner {
                put(p, owner, x + w - CELL - 2.0, y + 2.0);
            }
            if recipe.way == Way::Kat {
                let mut line = format!("{} {}", world.say("hql.duration"), time(recipe.seconds));
                if let Some((cost, made)) = profit {
                    line += &format!("  Profit {}{}", if made < cost { "-" } else { "+" }, crate::data::brief((made - cost).abs()));
                }
                p.text(&line, x + 3.0, y + 23.0, paint::SOFT);
            }
        }
        Way::Drop => {
            let Some(owner) = recipe.owner else { return };
            // On a mob's page, what it drops; on an item's, who drops it.
            let other = if owner.item == Some(subject) { recipe.made } else { Part { chance: recipe.made.chance, ..owner } };
            put(p, other, x + 2.0, y + 2.0);
            let chance = p.width(other.chance);
            p.text(other.chance, x + w - 4.0 - chance, y + 7.0, paint::PEACH);
            let name = other.item.map_or_else(|| nice(other.id), |i| data.item(i).name.to_owned());
            p.rich(&name, x + 25.0, y + 7.0, w - 33.0 - chance);
        }
    }
}

/// What the game calls a button of the mouse among its keys.
pub fn button_name(button: i32) -> String {
    match button {
        0 => "key.mouse.left".into(),
        1 => "key.mouse.right".into(),
        2 => "key.mouse.middle".into(),
        n => format!("key.mouse.{}", n + 1),
    }
}
