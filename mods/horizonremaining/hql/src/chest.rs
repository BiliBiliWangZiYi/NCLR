//! What the open chest is worth: the whole beside its title, and left of it each item, the most
//! valuable first.

use crate::data::{brief, plain};
use crate::finder::Thing;
use crate::paint::{self, Painter, Rect, inside, overlaps};
use crate::price;
use crate::ui::World;
use mod_api::ItemStack;

/// How often the menu is read, in milliseconds.
const LOOK: u64 = 250;
const ROW: f32 = 10.0;
/// The room an icon takes in a line, and how large it is.
const ICON: [f32; 2] = [13.0, 10.0];
/// The title and the line under it, and the total with the line over it.
const HEAD: f32 = 17.0;
const FOOT: f32 = 15.0;
/// At least and at most this wide.
const WIDE: [f32; 2] = [90.0, 210.0];

/// The same items of a chest.
struct Row {
    stack: Option<ItemStack>,
    /// With `§` codes.
    name: String,
    count: f64,
    each: f64,
}
#[derive(Default)]
pub struct Chest {
    /// What it all comes to, of a menu that tells it.
    pub total: Option<f64>,
    rows: Vec<Row>,
    /// What tells the menu from the one before.
    menu: String,
    looked: u64,
    scroll: usize,
    area: Option<Rect>,
}

/// "12,3M Coins"
pub fn said(value: f64) -> String {
    format!("{} Coins", brief(value))
}
/// What an item is called here: every enchanted book has the same name, so its first line tells.
fn called(lines: &[String]) -> String {
    let first = lines.first().map(String::as_str).unwrap_or_default();
    let second = lines.get(1).filter(|l| plain(first).trim() == "Enchanted Book" && !plain(l).trim().is_empty());
    second.map_or(first, String::as_str).trim().to_owned()
}

impl Chest {
    /// The open menu tells no value.
    pub fn leave(&mut self) {
        if !self.menu.is_empty() {
            *self = Self::default();
        }
    }
    /// Whether it is time to read the menu told by `menu`.
    pub fn looks(&mut self, menu: String, now: u64) -> bool {
        if self.menu != menu {
            *self = Self { menu, ..Self::default() };
        } else if now.saturating_sub(self.looked) < LOOK {
            return false;
        }
        self.looked = now;
        true
    }
    /// What the menu holds; `detail` when each item is to show.
    pub fn learn(&mut self, things: Vec<Thing>, detail: bool) {
        self.total = Some(things.iter().map(|t| t.each * t.count).sum());
        self.rows.clear();
        for thing in things.into_iter().filter(|_| detail) {
            let name = called(&thing.lines);
            match self.rows.iter_mut().find(|r| r.name == name && r.each == thing.each) {
                Some(row) => row.count += thing.count,
                None => self.rows.push(Row { stack: thing.stack, name, count: thing.count, each: thing.each }),
            }
        }
        self.rows.sort_by(|a, b| (b.each * b.count).total_cmp(&(a.each * a.count)).then_with(|| a.name.cmp(&b.name)));
    }
    /// The whole, right of the title `long` wide of the menu at `panel`, or over it without room.
    pub fn draw_total<A>(&self, p: &mut Painter<'_, A>, panel: Rect, long: f32) {
        let Some(total) = self.total.filter(|n| *n > 0.0) else { return };
        let text = said(total);
        let [x, y, w, _] = panel;
        let left = x + w - 8.0 - p.width(&text);
        if left >= x + 8.0 + long + 6.0 {
            p.text(&text, left, y + 6.0, p.either(paint::GOLD, paint::INK));
        } else {
            p.text(&text, x + 1.0, (y - 11.0).max(1.0), paint::GOLD);
        }
    }
    /// Each item, left of the menu at `panel`, clear of `taken`.
    pub fn draw_rows<A>(&mut self, p: &mut Painter<'_, A>, world: &dyn World, panel: Rect, taken: &[Rect]) {
        self.area = None;
        if self.rows.is_empty() {
            return;
        }
        let high = p.draw.size()[1];
        let fit = (((high - 8.0 - HEAD - FOOT) / ROW).floor().max(1.0) as usize).min(self.rows.len());
        self.scroll = self.scroll.min(self.rows.len() - fit);
        let tall = HEAD + fit as f32 * ROW + FOOT;
        let y = (panel[1] + (panel[3] - tall) / 2.0).clamp(4.0, (high - 4.0 - tall).max(4.0)).floor();
        // The player's own buttons may be beside the menu.
        let beside = |t: &&Rect| t[0] < panel[0] && overlaps(**t, [0.0, y, panel[0], tall]);
        let end = taken.iter().filter(beside).map(|t| t[0]).fold(panel[0], f32::min) - 6.0;
        let total = format!("{} Coins", price::figure(self.total.unwrap_or(0.0)));
        let tell = |row: &Row| {
            let many = if row.count > 1.0 { format!("§7x{}", crate::data::long(row.count)) } else { String::new() };
            (many, if row.each > 0.0 { brief(row.each * row.count) } else { "?".to_owned() })
        };
        let long = |p: &Painter<'_, A>, row: &Row| {
            let (many, value) = tell(row);
            ICON[0] + p.width(&plain(&row.name)) + 4.0 + p.width(&plain(&many)) + 8.0 + p.width(&value)
        };
        let widest = self.rows.iter().map(|r| long(p, r)).fold(p.width("Total") + 10.0 + p.width(&total), f32::max);
        let w = widest.clamp(WIDE[0], WIDE[1]).min(end - 4.0).floor();
        if w < WIDE[0] {
            return;
        }
        let x = (end - w).floor();
        self.area = Some([x, y, w, tall]);
        let part = if fit < self.rows.len() { format!("{}-{}/{}", self.scroll + 1, self.scroll + fit, self.rows.len()) } else { String::new() };
        let title = p.fit(&world.say("hql.chest.value"), w - p.width(&part) - 4.0);
        p.text(&title, x, y + 2.0, paint::ORANGE);
        p.text(&part, x + w - p.width(&part), y + 2.0, paint::SOFT);
        p.fill([x, y + 13.0, w, 1.0], paint::EDGE);
        let mut top = y + HEAD;
        for row in self.rows.iter().skip(self.scroll).take(fit) {
            let (many, value) = tell(row);
            let (figure, count) = (p.width(&value), p.width(&plain(&many)));
            let room = (w - figure - 12.0 - ICON[0] - count).max(0.0);
            if let Some(stack) = &row.stack {
                p.draw.item_stack(stack, [x, top - 1.0], ICON[1]);
            }
            p.rich(&row.name, x + ICON[0], top, room);
            if !many.is_empty() {
                p.rich(&many, x + ICON[0] + p.width(&plain(&row.name)).min(room) + 4.0, top, count + 1.0);
            }
            p.text(&value, x + w - figure, top, if row.each > 0.0 { paint::PEACH } else { paint::SOFT });
            top += ROW;
        }
        p.fill([x, top, w, 1.0], paint::EDGE);
        p.text("Total", x, top + 5.0, paint::WHITE);
        p.text(&total, x + w - p.width(&total), top + 5.0, paint::ORANGE);
    }
    /// Something else shows in their place.
    pub fn hide(&mut self) {
        self.area = None;
    }
    pub fn wheel(&mut self, mouse: [f32; 2], up: f32) -> bool {
        let over = self.area.is_some_and(|area| inside(area, mouse));
        if over {
            self.scroll = if up > 0.0 { self.scroll.saturating_sub(3) } else { self.scroll + 3 };
        }
        over
    }
}
