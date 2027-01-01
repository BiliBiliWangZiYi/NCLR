//! The food finder (the foods with the most of a nutrient, or the best for you now) and the food
//! browser (one mod's foods, or everybody's).
use std::cmp::Reverse;
use std::collections::HashMap;

use mod_api::client::widgets::{WidgetId, Widgets};
use mod_api::{ClientHost, Host, Identifier, Tag, Text};

use crate::balance::score;
use crate::client::{client, filled, food_lines, item_name};
use crate::nutrient::{ALL, COUNT, MAX, NOTHING, Values, total};
use crate::screen::{GAP, HOVER, ICON, ImageButton, LINE, PAD, Painter, Rect, TEXT};
use crate::{settings, text};

const MOST: [i32; 2] = [270, 240];
const CHIP: i32 = 20;
const CONTROL: i32 = 16;
const ROW: i32 = 18;
const PIP: [i32; 2] = [3, 14];
const PIP_GAP: i32 = 1;
/// The value that fills a pip.
const PIP_FULL: i32 = 32;
const BAR: i32 = 3;
const DROP: i32 = 110;
const ENTRY: i32 = 12;
const HARMFUL: u32 = 0xFFB0_2020;
const UNVALUED: u32 = 0xFF8A_8A8A;
const SELECTED: u32 = 0x60FF_FFFF;
const TRACK: u32 = 0x3000_0000;
const THUMB: u32 = 0xFF60_6060;
const FIELD: u32 = 0xFF00_0000;
const FIELD_EDGE: u32 = 0xFFA0_A0A0;
const FIELD_TEXT: u32 = 0xFFE0_E0E0;
const FIELD_PICKED: u32 = 0xFFFF_FF55;
const FIELD_HOVER: u32 = 0x40FF_FFFF;
/// Every mod at once.
const EVERY: &str = "*";
const VANILLA: &str = "minecraft";

#[derive(Clone, Debug, PartialEq)]
struct Row {
    item: String,
    name: String,
    /// The name in small letters, for the search.
    lower: String,
    values: Values,
    score: f32,
    harmful: bool,
    unvalued: bool,
}

#[derive(Clone, Debug)]
enum List {
    /// None is "best for me".
    Nutrient(Option<usize>),
    Browser(Drop),
}

/// The browser's list of mods.
#[derive(Clone, Debug, Default)]
struct Drop {
    /// Namespace and name, every mod at once first.
    mods: Vec<(String, String)>,
    picked: usize,
    open: bool,
    scroll: i32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Layout {
    left: i32,
    top: i32,
    width: i32,
    rows: i32,
}

impl Layout {
    fn new([width, height]: [i32; 2]) -> Self {
        let w = MOST[0].min(width - 2 * PAD);
        let head = PAD + LINE + GAP + CHIP + GAP;
        let rows = ((MOST[1].min(height - 2 * PAD) - head - PAD) / ROW).max(1);
        let h = head + rows * ROW + PAD;
        Self { left: (width - w) / 2, top: (height - h) / 2, width: w, rows }
    }

    fn panel(&self) -> Rect {
        let h = self.list() - self.top + self.rows * ROW + PAD;
        Rect { x: self.left, y: self.top, w: self.width, h }
    }

    fn right(&self) -> i32 {
        self.left + self.width - PAD
    }

    fn chips(&self) -> i32 {
        self.top + PAD + LINE + GAP
    }

    fn list(&self) -> i32 {
        self.chips() + CHIP + GAP
    }

    fn chip(&self, n: usize) -> Rect {
        let after = (COUNT - n) as i32;
        let x = self.right() - after * CHIP - (after - 1) * GAP;
        Rect { x, y: self.chips(), w: CHIP, h: CHIP }
    }

    fn drop(&self) -> Rect {
        let y = self.chips() + (CHIP - CONTROL) / 2;
        Rect { x: self.right() - DROP, y, w: DROP, h: CONTROL }
    }

    fn scrollbar(&self) -> Rect {
        Rect { x: self.right() - BAR, y: self.list(), w: BAR, h: self.rows * ROW }
    }

    fn row(&self, index: i32) -> Rect {
        let x = self.left + PAD;
        let w = self.right() - BAR - GAP - x;
        Rect { x, y: self.list() + index * ROW, w, h: ROW }
    }

    /// How many mods the open list shows.
    fn entries(&self, mods: usize) -> i32 {
        let drop = self.drop();
        let room = self.list() + self.rows * ROW - (drop.y + drop.h);
        (room / ENTRY).min(mods as i32).max(1)
    }

    fn entry(&self, index: i32) -> Rect {
        let drop = self.drop();
        Rect { x: drop.x, y: drop.y + drop.h + index * ENTRY, w: DROP, h: ENTRY }
    }
}

pub struct Finder {
    list: List,
    search: String,
    layout: Layout,
    scroll: i32,
    dragging: bool,
    rows: Vec<Row>,
    /// What the rows were made from.
    made_of: Option<(u32, u64)>,
}

impl Finder {
    pub fn new(nutrient: Option<usize>) -> Self {
        Self::of(List::Nutrient(nutrient))
    }

    pub fn browser() -> Self {
        Self::of(List::Browser(Drop::default()))
    }

    fn of(list: List) -> Self {
        Self {
            list,
            search: String::new(),
            layout: Layout::default(),
            scroll: 0,
            dragging: false,
            rows: Vec::new(),
            made_of: None,
        }
    }

    pub fn back(&self) -> ImageButton {
        ImageButton::back(self.layout.left + PAD, self.layout.top + PAD)
    }

    fn star(&self) -> Option<ImageButton> {
        matches!(self.list, List::Nutrient(_)).then(|| ImageButton::star(self.layout.right(), self.layout.top + PAD))
    }

    pub fn browse(&self) -> Option<ImageButton> {
        let star = self.star()?;
        Some(ImageButton::crate_(star.at.x - GAP, self.layout.top + PAD))
    }

    /// Whether the open list of mods lies over this place.
    pub fn covers(&self, _: [i32; 2]) -> bool {
        matches!(&self.list, List::Browser(drop) if drop.open)
    }

    pub fn search(&mut self, text: &str) {
        self.search = text.to_lowercase();
        self.made_of = None;
    }

    fn most_scroll(&self) -> i32 {
        (self.rows.len() as i32 - self.layout.rows).max(0)
    }

    fn thumb(&self) -> i32 {
        let track = self.layout.rows * ROW;
        (track * self.layout.rows / (self.rows.len() as i32).max(1)).max(8)
    }

    fn scroll_to(&mut self, y: i32) {
        let bar = self.layout.scrollbar();
        let travel = bar.h - self.thumb();
        let share = if travel <= 0 {
            0.0
        } else {
            (f64::from(y - bar.y) - f64::from(self.thumb()) / 2.0) / f64::from(travel)
        };
        self.scroll = (share.clamp(0.0, 1.0) * f64::from(self.most_scroll())).round() as i32;
    }

    /// A left click; whether it did something.
    pub fn press(&mut self, at: [i32; 2]) -> bool {
        let layout = self.layout;
        if let List::Browser(drop) = &mut self.list {
            if drop.open {
                let count = layout.entries(drop.mods.len());
                let picked = (0..count).find(|index| layout.entry(*index).has(at));
                let picked = picked.map(|index| (index + drop.scroll) as usize);
                drop.open = false;
                if let Some(picked) = picked.filter(|picked| *picked < drop.mods.len()) {
                    drop.picked = picked;
                    self.scroll = 0;
                    self.made_of = None;
                }
                return true;
            }
            if layout.drop().has(at) && !drop.mods.is_empty() {
                drop.open = true;
                return true;
            }
        }
        let bar = layout.scrollbar();
        if self.most_scroll() > 0 && (Rect { x: bar.x - 2, w: bar.w + 4, ..bar }).has(at) {
            self.dragging = true;
            self.scroll_to(at[1]);
            return true;
        }
        let best = self.star().is_some_and(|star| star.at.has(at));
        if let List::Nutrient(nutrient) = &mut self.list {
            let chip = (0..COUNT).find(|n| layout.chip(*n).has(at));
            if best || chip.is_some() {
                // A second click on the same one lets go of it.
                *nutrient = chip.filter(|chip| *nutrient != Some(*chip));
                self.scroll = 0;
                self.made_of = None;
                return true;
            }
        }
        false
    }

    pub fn drag(&mut self, y: i32) -> bool {
        if self.dragging {
            self.scroll_to(y);
        }
        self.dragging
    }

    pub fn release(&mut self) {
        self.dragging = false;
    }

    pub fn scroll(&mut self, by: f64) {
        let step = if by == 0.0 { 0 } else { -by.signum() as i32 };
        if let List::Browser(drop) = &mut self.list
            && drop.open
        {
            let most = drop.mods.len() as i32 - self.layout.entries(drop.mods.len());
            drop.scroll = (drop.scroll + step).clamp(0, most.max(0));
            return;
        }
        self.scroll = (self.scroll + step).clamp(0, self.most_scroll());
    }

    /// Make the rows again when the table, or what they are ranked by, has changed.
    fn refresh(&mut self, host: &dyn ClientHost) {
        let (generation, levels) = {
            let client = client();
            (client.generation, fingerprint(&client.nutrition))
        };
        let browser = matches!(self.list, List::Browser(_));
        let made_of = (generation, if browser { 0 } else { levels });
        if self.made_of == Some(made_of) {
            return;
        }
        self.made_of = Some(made_of);
        self.rows = match &mut self.list {
            List::Nutrient(nutrient) => finder_rows(host, *nutrient, &self.search),
            List::Browser(drop) => browser_rows(host, drop, &self.search),
        };
        self.scroll = self.scroll.min(self.most_scroll());
    }

    pub fn draw(&mut self, painter: &mut Painter<'_>, (widgets, field): (&mut Widgets, WidgetId), pointer: [f32; 2], mouse: [i32; 2]) {
        self.layout = Layout::new(painter.draw.size().map(|v| v as i32));
        self.refresh(painter.host);
        let layout = self.layout;
        painter.panel(layout.panel());
        let title = match self.list {
            List::Nutrient(_) => "screen.dynamicnutrition.finder.title",
            List::Browser(_) => "screen.dynamicnutrition.browser.title",
        };
        let title = painter.string(title);
        let title_x = layout.left + (layout.width - painter.width(&title)) / 2;
        painter.text(&title, [title_x, layout.top + PAD], TEXT);

        let covered = self.covers(mouse);
        let on = |index: i32| !covered && layout.row(index).has(mouse);
        let hovered = (0..layout.rows).find(|index| on(*index)).map(|index| (index + self.scroll) as usize);
        let hovered = hovered.filter(|index| *index < self.rows.len());
        self.draw_search(painter, (widgets, field), pointer);
        if let List::Nutrient(nutrient) = self.list {
            let gain = match hovered.filter(|_| settings::PREVIEW.on()) {
                Some(index) => client().gain(&self.rows[index].item),
                None => client().meal,
            };
            draw_chips(painter, layout, nutrient, gain, mouse);
        }
        for index in 0..layout.rows {
            let place = (index + self.scroll) as usize;
            if let Some(row) = self.rows.get(place) {
                self.draw_row(painter, row, layout.row(index), hovered == Some(place));
            }
        }
        if self.rows.is_empty() {
            let none = painter.string("screen.dynamicnutrition.finder.none");
            let x = layout.left + (layout.width - painter.width(&none)) / 2;
            painter.text(&none, [x, layout.list() + GAP], TEXT);
        }
        self.draw_scrollbar(painter);
        let mut tip = Vec::new();
        if let Some(index) = hovered.filter(|_| settings::FINDER_TOOLTIPS.on()) {
            tip = food_tooltip(painter.host, &self.rows[index].item);
        }
        if let List::Browser(drop) = &self.list
            && let Some(cut) = draw_drop(painter, layout, drop, mouse)
        {
            tip = vec![Text::literal(cut)];
        }
        if let List::Nutrient(nutrient) = self.list {
            if let Some(n) = (0..COUNT).find(|n| layout.chip(*n).has(mouse)) {
                tip = vec![text::say(&ALL[n].label())];
            }
            for (button, lit) in [(self.star(), nutrient.is_none()), (self.browse(), false)] {
                button.iter().for_each(|button| painter.button(button, lit, mouse));
            }
        }
        painter.button(&self.back(), false, mouse);
        if !tip.is_empty() {
            painter.tooltip(&tip, mouse);
        }
    }

    fn draw_search(&self, painter: &mut Painter<'_>, (widgets, id): (&mut Widgets, WidgetId), pointer: [f32; 2]) {
        let layout = self.layout;
        let end = match self.list {
            List::Nutrient(_) => layout.chip(0).x,
            List::Browser(_) => layout.drop().x,
        };
        let x = layout.left + PAD;
        let y = layout.chips() + (CHIP - CONTROL) / 2;
        let at = Rect { x, y, w: end - GAP - x, h: CONTROL };
        if let Some(field) = widgets.text_field_mut(id) {
            field.rect = at.floats();
        }
        let _ = widgets.draw(painter.draw, painter.host, pointer);
        let empty = widgets.text_field(id).is_some_and(|field| field.value().is_empty());
        if empty && widgets.focused().is_none() {
            let hint = painter.string("screen.dynamicnutrition.finder.search");
            let hint = painter.cut(&hint, at.w - 8);
            painter.text(&hint, [at.x + 4, at.y + (CONTROL - 8) / 2], FIELD_EDGE);
        }
    }

    fn draw_row(&self, painter: &mut Painter<'_>, row: &Row, at: Rect, hovered: bool) {
        if hovered {
            painter.fill(at, HOVER);
        }
        painter.item(&row.item, [at.x, at.y + 1]);
        let pips = at.x + at.w - COUNT as i32 * (PIP[0] + PIP_GAP);
        let bottom = at.y + (ROW + PIP[1]) / 2;
        for (n, nutrient) in ALL.iter().enumerate() {
            let x = pips + n as i32 * (PIP[0] + PIP_GAP);
            let tall = (PIP[1] as f32 * row.values[n] as f32 / PIP_FULL as f32).round() as i32;
            let tall = tall.min(PIP[1]);
            painter.fill(Rect { x, y: bottom - PIP[1], w: PIP[0], h: PIP[1] }, TRACK);
            painter.fill(Rect { x, y: bottom - tall, w: PIP[0], h: tall }, nutrient.color);
        }
        let y = at.y + (ROW - 7) / 2;
        let amount = match &self.list {
            List::Browser(_) => (!row.unvalued).then(|| format!("{:.2}", row.score)),
            List::Nutrient(nutrient) => nutrient.map(|n| row.values[n].to_string()),
        };
        let mut end = pips;
        if let Some(amount) = amount {
            end -= painter.width(&amount) + GAP;
            painter.text(&amount, [end, y], TEXT);
        }
        let x = at.x + ICON + GAP;
        let color = match row {
            Row { unvalued: true, .. } => UNVALUED,
            Row { harmful: true, .. } => HARMFUL,
            _ => TEXT,
        };
        let name = painter.cut(&row.name, end - GAP - x);
        painter.text(&name, [x, y], color);
    }

    fn draw_scrollbar(&self, painter: &mut Painter<'_>) {
        let bar = self.layout.scrollbar();
        painter.fill(bar, TRACK);
        if self.most_scroll() > 0 {
            let h = self.thumb();
            let y = bar.y + (bar.h - h) * self.scroll / self.most_scroll();
            painter.fill(Rect { y, h, ..bar }, THUMB);
        }
    }
}

fn draw_chips(painter: &mut Painter<'_>, layout: Layout, picked: Option<usize>, gain: Values, mouse: [i32; 2]) {
    let nutrition = client().nutrition.clone().unwrap_or_default();
    for (n, nutrient) in ALL.iter().enumerate() {
        let at = layout.chip(n);
        if picked == Some(n) {
            painter.fill(at, SELECTED);
        } else if at.has(mouse) {
            painter.fill(at, HOVER);
        }
        painter.item(nutrient.icon, [at.x + (CHIP - ICON) / 2, at.y]);
        let level = nutrition.shown(n) as f32;
        let bar = Rect { x: at.x + 1, y: at.y + CHIP - 3, w: CHIP - 2, h: 2 };
        painter.fill(bar, TRACK);
        painter.fill(Rect { w: filled(CHIP - 2, level), ..bar }, nutrient.color);
        if gain[n] > 0 && level < MAX {
            let x = bar.x + filled(CHIP - 3, level + gain[n] as f32);
            painter.fill(Rect { x, w: 1, ..bar }, 0xFFFF_FFFF);
        }
    }
}

/// Draws the list of mods. A name under the pointer that does not fit is given back in full.
fn draw_drop(painter: &mut Painter<'_>, layout: Layout, drop: &Drop, mouse: [i32; 2]) -> Option<String> {
    let edged = |painter: &mut Painter<'_>, at: Rect| {
        painter.fill(at, FIELD_EDGE);
        painter.fill(Rect { x: at.x + 1, y: at.y + 1, w: at.w - 2, h: at.h - 2 }, FIELD);
    };
    let at = layout.drop();
    edged(painter, at);
    let name = drop.mods.get(drop.picked).map_or("", |(_, name)| name);
    let shown = painter.cut(name, DROP - 16);
    painter.text(&shown, [at.x + 4, at.y + (CONTROL - 8) / 2], FIELD_TEXT);
    let mut cut = (at.has(mouse) && shown != name).then(|| name.to_owned());
    let (x, y) = (at.x + DROP - 8, at.y + CONTROL / 2);
    for i in 0..3 {
        let row = if drop.open { y + 1 - i } else { y - 1 + i };
        painter.fill(Rect { x: x - 2 + i, y: row, w: 5 - 2 * i, h: 1 }, FIELD_TEXT);
    }
    if !drop.open {
        return cut;
    }
    let count = layout.entries(drop.mods.len());
    let first = layout.entry(0);
    edged(painter, Rect { y: first.y - 1, h: count * ENTRY + 2, ..first });
    for index in 0..count {
        let place = (index + drop.scroll) as usize;
        let Some((_, name)) = drop.mods.get(place) else {
            break;
        };
        let at = layout.entry(index);
        let shown = painter.cut(name, DROP - 8);
        if at.has(mouse) {
            painter.fill(Rect { x: at.x + 1, w: at.w - 2, ..at }, FIELD_HOVER);
            cut = (shown != *name).then(|| name.clone());
        }
        let color = if place == drop.picked { FIELD_PICKED } else { FIELD_TEXT };
        painter.text(&shown, [at.x + 4, at.y + (ENTRY - 8) / 2], color);
    }
    cut
}

fn food_tooltip(host: &dyn ClientHost, item: &str) -> Vec<Text> {
    let mut lines = vec![item_name(host, item)];
    if settings::TOOLTIP.on() {
        lines.extend(food_lines(&client(), item, false, |id| Text::literal(id)));
    }
    lines
}

/// Changes when the finder's order may.
fn fingerprint(nutrition: &Option<crate::state::Nutrition>) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    if let Some(nutrition) = nutrition {
        nutrition.meals.hash(&mut hasher);
        (0..COUNT).for_each(|n| nutrition.shown(n).hash(&mut hasher));
    }
    hasher.finish()
}

fn row(host: &dyn ClientHost, item: String, values: Values, score: f32) -> Row {
    let name = host.text_string(&item_name(host, &item)).unwrap_or_else(|_| item.clone());
    let lower = name.to_lowercase();
    let harmful = is_harmful(host, &item);
    Row { harmful, unvalued: values == NOTHING, item, name, lower, values, score }
}

/// Whether eating it gives an effect nobody wants.
fn is_harmful(host: &dyn Host, item: &str) -> bool {
    let key = Identifier::parse(item).ok().and_then(|id| host.item_key(&id));
    let consumable = key.and_then(|key| host.item_default_component(key, "minecraft:consumable"));
    let Some(Tag::List(effects)) = consumable.as_ref().and_then(|c| c.get("on_consume_effects")) else {
        return false;
    };
    let given = effects.iter().filter_map(|effect| match effect.get("effects") {
        Some(Tag::List(given)) => Some(given),
        _ => None,
    });
    given.flatten().any(|effect| {
        let Some(Tag::String(id)) = effect.get("id") else {
            return false;
        };
        let key = id.to_string().ok().and_then(|id| host.effect_key(&id));
        key.and_then(|key| key.category(host)) == Some(mod_api::EffectCategory::Harmful)
    })
}

fn finder_rows(host: &dyn ClientHost, nutrient: Option<usize>, search: &str) -> Vec<Row> {
    let (foods, levels) = {
        let client = client();
        let nutrition = client.nutrition.clone().unwrap_or_default();
        let levels = std::array::from_fn(|n| nutrition.shown(n) as f32);
        let foods = client.foods.iter().filter(|(_, food)| nutrient.is_none_or(|n| food.values[n] > 0));
        let foods = foods.map(|(item, food)| (item.clone(), food.values, client.multiplier(item)));
        (foods.collect::<Vec<_>>(), levels)
    };
    let rows = foods.into_iter().map(|(item, values, multiplier)| {
        let score = score(&levels, &values, multiplier);
        row(host, item, values, score)
    });
    let mut rows: Vec<Row> = rows.filter(|row| row.lower.contains(search)).collect();
    rank(&mut rows, nutrient);
    rows
}

fn rank(rows: &mut [Row], nutrient: Option<usize>) {
    rows.sort_by(|a, b| {
        let first = match nutrient {
            Some(n) => b.values[n].cmp(&a.values[n]),
            None => b.score.total_cmp(&a.score),
        };
        first.then_with(|| (&a.lower, &a.item).cmp(&(&b.lower, &b.item)))
    });
}

fn browser_rows(host: &dyn ClientHost, drop: &mut Drop, search: &str) -> Vec<Row> {
    let unvalued = settings::BROWSER_UNVALUED.on();
    let values: HashMap<String, Values> =
        client().foods.iter().map(|(item, food)| (item.clone(), food.values)).collect();
    let foods = host.item_keys().into_iter().filter(|key| {
        ["minecraft:food", "minecraft:consumable"]
            .iter()
            .all(|component| host.item_default_component(*key, component).is_some())
    });
    let foods = foods.map(|key| key.id(host));
    let foods: Vec<String> = foods.filter(|id| unvalued || values.contains_key(id)).collect();
    let space = |id: &str| id.split_once(':').map_or(VANILLA, |(space, _)| space).to_owned();
    let before = drop.mods.get(drop.picked).map(|(space, _)| space.clone());
    let loaded = host.mods();
    let name = |id: &str| match id {
        VANILLA => "Minecraft".to_owned(),
        id => loaded.get(id).map_or_else(|| id.to_owned(), |package| package.name().to_owned()),
    };
    let every = host.text_string(&text::say("screen.dynamicnutrition.browser.all"));
    drop.mods = mods(foods.iter().map(|id| space(id)), name, every.unwrap_or_else(|_| "All".into()));
    // Minecraft comes right after "All", and is what shows first.
    let picked = before.and_then(|before| drop.mods.iter().position(|(space, _)| *space == before));
    drop.picked = picked.unwrap_or(1).min(drop.mods.len().saturating_sub(1));
    let Some((picked, _)) = drop.mods.get(drop.picked) else {
        return Vec::new();
    };
    let rows = foods.into_iter().filter(|id| picked == EVERY || space(id) == *picked).map(|id| {
        let values = values.get(&id).copied().unwrap_or(NOTHING);
        row(host, id, values, total(&values) as f32 / 100.0)
    });
    let mut rows: Vec<Row> = rows.filter(|row| row.lower.contains(search)).collect();
    // The unvalued have the lowest score, so they come last by themselves.
    rank(&mut rows, None);
    rows
}

/// The mods with food, as the list shows them: all at once, the game, then by name.
fn mods(spaces: impl Iterator<Item = String>, name: impl Fn(&str) -> String, every: String) -> Vec<(String, String)> {
    let spaces: std::collections::BTreeSet<String> = spaces.collect();
    let mut mods: Vec<_> = spaces.into_iter().map(|space| (name(&space), space)).collect();
    mods.sort_by_key(|(name, space)| (Reverse(space == VANILLA), name.to_lowercase(), space.clone()));
    let mods = mods.into_iter().map(|(name, space)| (space, name));
    let all = Some((EVERY.to_owned(), every)).filter(|_| mods.len() > 0);
    all.into_iter().chain(mods).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn food(name: &str, values: Values, score: f32) -> Row {
        let name = name.to_owned();
        let (item, lower) = (format!("a:{name}"), name.to_lowercase());
        Row { item, lower, name, values, score, harmful: false, unvalued: values == NOTHING }
    }

    fn finder(list: List, rows: usize) -> Finder {
        let rows = (0..rows).map(|n| food(&n.to_string(), [1; COUNT], 0.0)).collect();
        Finder { rows, layout: Layout::new([427, 240]), ..Finder::of(list) }
    }

    #[test]
    fn the_layout_is_the_java_editions() {
        let layout = Layout::new([427, 240]);
        assert_eq!((layout.left, layout.width, layout.rows), (78, 270, 9));
        assert_eq!(layout.panel(), Rect { x: 78, y: 12, w: 270, h: 215 });
        assert_eq!(layout.chip(4).x + CHIP, layout.right());
        assert_eq!(layout.chip(0).x, layout.right() - 5 * CHIP - 4 * GAP);
        // A tiny window still shows a row.
        assert_eq!(Layout::new([200, 60]).rows, 1);
    }

    #[test]
    fn rows_are_ranked_by_the_nutrient_or_by_the_score() {
        let mut rows = [
            food("b", [1, 9, 0, 0, 0], 1.0),
            food("A", [1, 0, 0, 0, 0], 3.0),
            food("c", [5, 0, 0, 0, 0], 2.0),
        ];
        let mut order = |nutrient| {
            rank(&mut rows, nutrient);
            rows.iter().map(|row| row.name.as_str()).collect::<String>()
        };
        assert_eq!([order(None), order(Some(0)), order(Some(1))], ["Acb", "cAb", "bAc"]);
    }

    #[test]
    fn the_wheel_and_the_bar_stop_at_the_ends() {
        let mut finder = finder(List::Nutrient(None), 20);
        finder.scroll(1.0);
        assert_eq!(finder.scroll, 0);
        (0..50).for_each(|_| finder.scroll(-1.0));
        assert_eq!(finder.scroll, 11);
        let bar = finder.layout.scrollbar();
        assert!(finder.press([bar.x, bar.y]) && finder.scroll == 0);
        assert!(finder.drag(bar.y + bar.h) && finder.scroll == 11);
        finder.release();
        assert!(!finder.drag(bar.y) && finder.scroll == 11);
    }

    #[test]
    fn a_chip_picks_its_nutrient_and_lets_go_of_it() {
        let mut finder = finder(List::Nutrient(None), 3);
        let at = |at: Rect| [at.x + 1, at.y + 1];
        let chip = at(finder.layout.chip(2));
        assert!(finder.press(chip) && matches!(finder.list, List::Nutrient(Some(2))));
        assert!(finder.press(chip) && matches!(finder.list, List::Nutrient(None)));
        finder.press(chip);
        let star = at(finder.star().unwrap().at);
        assert!(finder.press(star) && matches!(finder.list, List::Nutrient(None)));
        assert!(!finder.press([0, 0]));
    }

    #[test]
    fn a_mod_is_picked_from_the_open_list() {
        let mods = ["*", "minecraft", "b"].map(|id| (id.to_owned(), id.to_owned())).to_vec();
        let mut finder = finder(List::Browser(Drop { mods, picked: 1, ..Drop::default() }), 3);
        let drop = finder.layout.drop();
        assert!(finder.press([drop.x, drop.y]) && finder.covers([0, 0]));
        let entry = finder.layout.entry(2);
        assert!(finder.press([entry.x, entry.y]) && !finder.covers([0, 0]));
        assert!(matches!(&finder.list, List::Browser(drop) if drop.picked == 2));
        assert!(finder.star().is_none() && finder.browse().is_none());
    }

    #[test]
    fn minecraft_leads_the_mods() {
        let spaces = ["z", "b", "minecraft", "b"].map(str::to_owned).into_iter();
        let name = |id: &str| if id == "z" { "Apples".to_owned() } else { id.to_owned() };
        let mods = mods(spaces, name, "All".into());
        let order: Vec<_> = mods.iter().map(|(space, _)| space.as_str()).collect();
        assert_eq!(order, ["*", "minecraft", "z", "b"]);
    }
}
