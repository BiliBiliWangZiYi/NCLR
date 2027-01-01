//! `ObjectSelectionList` as the pose and stand lists use it, and their armor stand previews.

use cloth::gfx::{Gfx, MouseEvent};
use mod_api::{Compound, Tag};
use mod_api::{GuiEntity, GuiEntityLook, GuiEntityView, Text};

use crate::client::widgets::WHITE;
use crate::nbt;

/// `itemHeight`: two text lines and 16.
const ITEM: i32 = 34;
const Y: i32 = 16;
const BAR: i32 = 6;

pub struct List {
    pub x: i32,
    pub width: i32,
    /// The screen's height, which the Java gives the list too.
    pub height: i32,
    pub bar_x: i32,
    scroll: f64,
    pub selected: Option<usize>,
    dragging: bool,
}

/// Where one entry's content is.
#[derive(Clone, Copy)]
pub struct Row {
    pub index: usize,
    pub x: i32,
    pub y: i32,
    pub width: i32,
}

impl List {
    pub fn new(x: i32, width: i32, height: i32, bar_x: i32) -> Self {
        List { x, width, height, bar_x, scroll: 0.0, selected: None, dragging: false }
    }

    pub fn is_over(&self, x: f64, y: f64) -> bool {
        x >= f64::from(self.x) && x < f64::from(self.x + self.width) && y >= f64::from(Y) && y < f64::from(Y + self.height)
    }

    fn content(&self, count: usize) -> i32 {
        count as i32 * ITEM + 4
    }

    fn max_scroll(&self, count: usize) -> f64 {
        f64::from((self.content(count) - self.height).max(0))
    }

    fn top(&self, index: usize) -> i32 {
        Y + 2 - self.scroll as i32 + index as i32 * ITEM
    }

    /// The entry under the point.
    pub fn entry_at(&self, count: usize, x: f64, y: f64) -> Option<usize> {
        if !self.is_over(x, y) {
            return None;
        }
        (0..count).find(|i| {
            let top = f64::from(self.top(*i));
            y >= top && y < top + f64::from(ITEM)
        })
    }

    pub fn refreshed(&mut self, count: usize) {
        self.selected = None;
        self.scroll = self.scroll.clamp(0.0, self.max_scroll(count));
    }

    pub fn mouse_scrolled(&mut self, count: usize, x: f64, y: f64, amount: f64) -> bool {
        if !self.is_over(x, y) {
            return false;
        }
        self.scroll = (self.scroll - amount * f64::from(ITEM / 2)).clamp(0.0, self.max_scroll(count));
        true
    }

    /// A left click on the list: the scrollbar starts a drag; an entry is returned.
    pub fn mouse_clicked(&mut self, count: usize, e: &MouseEvent) -> Option<usize> {
        if e.button != 0 || !self.is_over(e.x, e.y) {
            return None;
        }
        if self.max_scroll(count) > 0.0 && e.x >= f64::from(self.bar_x) && e.x < f64::from(self.bar_x + BAR) {
            self.dragging = true;
            return None;
        }
        self.entry_at(count, e.x, e.y)
    }

    pub fn mouse_released(&mut self) {
        self.dragging = false;
    }

    fn thumb(&self, count: usize) -> i32 {
        (self.height * self.height / self.content(count)).clamp(32, (self.height - 8).max(32))
    }

    pub fn mouse_dragged(&mut self, count: usize, e: &MouseEvent, drag_y: f64) {
        if !self.dragging {
            return;
        }
        let max = self.max_scroll(count);
        self.scroll = if e.y < f64::from(Y) {
            0.0
        } else if e.y > f64::from(Y + self.height) {
            max
        } else {
            let ratio = (max / f64::from((self.height - self.thumb(count)).max(1))).max(1.0);
            (self.scroll + drag_y * ratio).clamp(0.0, max)
        };
    }

    /// The list; `row` draws an entry's content.
    pub fn render(&mut self, g: &mut Gfx, title: &Text, count: usize, mut row: impl FnMut(&mut Gfx, Row)) {
        let (x, width, height) = (self.x, self.width, self.height);
        let right = x + width;
        // The Java's `fillGradient` down the whole screen, then `AbstractSelectionList`.
        g.fill_gradient(x, 0, right, g.cx.height, 0x8C10_1010, 0x9C10_1010);
        self.scroll = self.scroll.clamp(0.0, self.max_scroll(count));
        let scroll = self.scroll as i32;
        g.blit("gui/inworld_menu_list_background", x, Y, [right as f32, (Y + height + scroll) as f32], width, height, [32, 32], WHITE);
        if g.enable_scissor(x, Y, right, Y + height) {
            for index in 0..count {
                let top = self.top(index);
                if top + ITEM < Y || top > Y + height {
                    continue;
                }
                if self.selected == Some(index) {
                    g.fill_gradient(x, top, right, top + ITEM, 0x8C10_6010, 0x9C10_6010);
                }
                row(g, Row { index, x: x + 2, y: top + 2, width });
            }
            g.disable_scissor();
        }
        g.blit("gui/inworld_header_separator", x, Y - 2, [0.0, 0.0], width, 2, [32, 2], WHITE);
        if self.max_scroll(count) > 0.0 {
            let thumb = self.thumb(count);
            let y = (scroll * (height - thumb) / self.max_scroll(count) as i32 + Y).max(Y);
            g.blit_sprite("widget/scroller_background", self.bar_x, Y, BAR, height);
            g.blit_sprite("widget/scroller", self.bar_x, y, BAR, thumb);
        }
        g.centered_text(title, x + width / 2, 2, WHITE);
    }

    /// `extractScrollingStringOverContents` of the list itself, moved up to the entry.
    pub fn entry_name(&self, g: &mut Gfx, name: &Text, row: Row) {
        let centred = (Y + Y + self.height - 9) / 2 + 1;
        let y = (centred as f32 + row.y as f32 - self.height as f32 / 2.0).floor() as i32;
        g.scrolling_text(name, self.x + 18, self.x + self.width - 18, y - 1, y + 8, WHITE);
    }
}

/// The preview stand of a list entry: `bodyRot` 210, tilted 25 degrees, feet at (`x`, `y`).
pub fn preview(g: &mut Gfx, data: &Compound, x: i32, y: i32) {
    let small = nbt::boolean(data, "Small");
    let height: f32 = if small { 0.9875 } else { 1.975 };
    let (x, y) = (x as f32, y as f32);
    // `GuiEntityLook::At` turns the body by 20 atan(dx / 40) and tilts by 20 atan(dy / 40):
    // these points give 30 and -25 degrees.
    let look = GuiEntityLook::At([x - 564.04, y + 120.38]);
    let view = GuiEntityView::new([x - 40.0, y - 60.0, x + 40.0, y + 60.0], 20.0, -height / 2.0, look);
    let mut data = data.clone();
    // The pose's own `id`, `Pos` or `equipment` are not the preview's.
    data.remove(&"equipment".into());
    nbt::put(&mut data, "id", Tag::String("minecraft:armor_stand".into()));
    let _ = g.draw.entity(&GuiEntity::Kind { kind: "minecraft:armor_stand".into(), data }, view);
}

