// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The field to search in, with the two buttons beside it that order and filter the worlds.
use super::order::{Change, MODES, Prefs, SORTS, STATES};
use crate::{
    kit::Rect,
    lang::{game, tr, trf},
    ui::{BODY, Button, MUTED, Ui, WHITE, half, inside},
};

pub const TALL: f32 = 20.0;
/// How much of its width the two buttons take, with the space before them.
const BUTTONS: f32 = 46.0;
const LONGEST: usize = 64;
const PAD: f32 = 15.0;
const EDGE: f32 = 5.0;
const CHIP: f32 = 14.0;
const PICKED: u32 = 0xFF3E_7050;
const PLAIN: u32 = 0x25FF_FFFF;
const LIT: u32 = 0x41FF_FFFF;
pub const GOLD: u32 = 0xFFFF_C83D;
pub const DIM: u32 = 0x66FF_FFFF;
const STAR: [&str; 9] =
    ["....#....", "...###...", "...###...", "#########", ".#######.", "..#####..", "..#####..", ".###.###.", ".##...##."];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Open {
    #[default]
    Closed,
    Sort,
    Filter,
}

#[derive(Default)]
pub struct Bar {
    open: Open,
    scroll: f32,
    /// Where its two buttons were drawn.
    at: [f32; 2],
}

/// Something to press under the buttons, from the corner inside.
#[derive(Clone, Debug, PartialEq)]
struct Cell {
    rect: Rect,
    label: String,
    on: bool,
    /// Nothing for a heading.
    change: Option<Change>,
}

pub fn star(ui: &mut Ui<'_>, [x, y]: [f32; 2], color: u32) {
    for (row, line) in STAR.iter().enumerate() {
        for run in line.split('.').filter(|run| !run.is_empty()) {
            // Where the piece of the line begins in it.
            let col = run.as_ptr() as usize - line.as_ptr() as usize;
            ui.fill([x + col as f32, y + row as f32, run.len() as f32, 1.0], color);
        }
    }
}

fn arrow(ui: &mut Ui<'_>, [x, y]: [f32; 2], up: bool) {
    for i in 0..3 {
        let row = if up { i } else { 2 - i } as f32;
        ui.fill([x + 2.0 - i as f32, y + row, 1.0 + 2.0 * i as f32, 1.0], WHITE);
    }
}

fn sort_name(sort: usize) -> String {
    tr(&format!("space.worlds.sort.{}", SORTS[sort]))
}

fn mode_name(mode: usize) -> String {
    game(&format!("selectWorld.gameMode.{}", MODES[mode]))
}

fn state_name(state: usize) -> String {
    tr(&format!("space.worlds.state.{}", STATES[state]))
}

/// The names of the filters that are on.
fn picked(prefs: &Prefs) -> String {
    let modes = (0..MODES.len()).filter(|&i| prefs.modes[i]).map(mode_name);
    let states = (0..STATES.len()).filter(|&i| prefs.states[i]).map(state_name);
    let favourites = prefs.favourites_only.then(|| tr("space.worlds.fav.only"));
    modes.chain(states).chain(favourites).collect::<Vec<_>>().join(", ")
}

impl Bar {
    pub fn is_open(&self) -> bool {
        self.open != Open::Closed
    }
    pub fn close(&mut self) {
        self.open = Open::Closed;
    }

    /// Draws the field and the buttons; the words in it are changed as they are typed.
    pub fn draw(&mut self, ui: &mut Ui<'_>, [x, y, w]: [f32; 3], query: &mut String, prefs: &Prefs) {
        let field = [x, y, w - BUTTONS, TALL];
        // There is nothing else to type into, so it needs no click.
        if !ui.input().typed.trim().is_empty() || ui.key("backspace").is_some() {
            ui.type_into(field);
        }
        ui.field(field, &tr("space.worlds.search_hint"), query, LONGEST, 1.0);
        self.at = [x + w - 42.0, y];
        let direction = tr(if prefs.ascending { "space.worlds.sort.asc" } else { "space.worlds.sort.desc" });
        let sorted = trf("space.worlds.sort.tip", &[&sort_name(prefs.sort), &direction]);
        let on = prefs.filters();
        let filtered = if on == 0 { tr("space.worlds.filter.tip") } else { trf("space.worlds.filter.tip_on", &[&picked(prefs)]) };
        for (i, (icon, tip, open)) in [("sort", sorted, Open::Sort), ("filter", filtered, Open::Filter)].into_iter().enumerate() {
            let rect = [self.at[0] + 22.0 * i as f32, y, TALL, TALL];
            if ui.button(&Button::new(rect, "").icon(icon).tip(tip).primary(open == Open::Filter && on > 0)) {
                (self.open, self.scroll) = (open, 0.0);
            }
        }
        if on > 0 {
            let count = on.to_string();
            let wide = ui.width(&count) + 3.0;
            let badge = [self.at[0] + 43.0 - wide, y - 3.0, wide, 9.0];
            ui.fill(badge, 0xFF14_1C28);
            ui.text(&count, [badge[0] + 2.0, y - 2.0], GOLD);
        }
    }

    fn cells(&self, ui: &Ui<'_>, prefs: &Prefs) -> (Vec<Cell>, [f32; 2]) {
        if self.open == Open::Sort {
            let names: Vec<_> = (0..SORTS.len()).map(sort_name).collect();
            let widest = names.iter().map(|n| ui.width(n)).fold(0.0, f32::max);
            let wide = (widest + 50.0).clamp(128.0, (ui.w - 8.0).max(128.0));
            let cell = |(i, label)| Cell {
                rect: [0.0, CHIP * i as f32, wide - 2.0 * PAD, CHIP],
                label,
                on: prefs.sort == i,
                change: Some(Change::Sort(i)),
            };
            let tall = CHIP * names.len() as f32 + 2.0 * PAD;
            return (names.into_iter().enumerate().map(cell).collect(), [wide, tall]);
        }
        let wide = (ui.w - 8.0).clamp(158.0, 214.0);
        let modes = (0..MODES.len()).map(|i| (mode_name(i), prefs.modes[i], Change::Mode(i))).collect();
        let mut states: Vec<_> = (0..STATES.len()).map(|i| (state_name(i), prefs.states[i], Change::State(i))).collect();
        states.push((tr("space.worlds.fav.only"), prefs.favourites_only, Change::FavouritesOnly));
        let groups = [(tr("space.worlds.group.mode"), modes), (tr("space.worlds.group.state"), states)];
        let (mut cells, y) = chips(groups, wide - 2.0 * PAD, |text| ui.width(text));
        let clear = tr("space.worlds.filter.clear");
        let across = ui.width(&clear) + 14.0;
        let rect = [wide - 2.0 * PAD - across, y, across, 16.0];
        cells.push(Cell { rect, label: clear, on: false, change: Some(Change::Clear) });
        (cells, [wide, y + 16.0 + 2.0 * PAD])
    }

    /// Draws what is open under the buttons, over everything else; what was picked in it.
    pub fn popup(&mut self, ui: &mut Ui<'_>, prefs: &Prefs) -> Option<Change> {
        let (cells, [wide, whole]) = self.cells(ui, prefs);
        let top = self.at[1] + 22.0;
        let tall = whole.min((ui.h - top - 4.0).max(60.0));
        let left = (self.at[0] + 42.0 - wide).clamp(4.0, (ui.w - wide - 4.0).max(4.0));
        let panel = [left, top, wide, tall];
        let most = whole - tall;
        self.scroll = (self.scroll - ui.scrolled(panel) * CHIP).clamp(0.0, most);
        crate::tips::step_aside(left + wide);
        ui.fill(panel, 0xF010_1420);
        ui.card(panel);
        let mut change = None;
        ui.clip([left + EDGE, top + EDGE, wide - 2.0 * EDGE, tall - 2.0 * EDGE]);
        for cell in cells {
            let [x, y, w, h] = cell.rect;
            let rect = [left + PAD + x, (top + PAD + y - self.scroll).floor(), w, h];
            if cell_look(ui, &cell, rect, prefs) {
                change = cell.change;
            }
        }
        ui.end_clip();
        if most > 0.0 {
            ui.scrollbar([left + wide - 9.0, top + PAD, tall - 2.0 * PAD], self.scroll, tall, whole);
        }
        ui.pressed(panel, 0);
        self.press_outside(ui);
        change
    }

    fn press_outside(&mut self, ui: &mut Ui<'_>) {
        let Some((_, at)) = ui.input().pressed.pop() else { return };
        ui.input().pressed.clear();
        let on = |i: f32| inside([self.at[0] + 22.0 * i, self.at[1], TALL, TALL], at);
        let next = if on(0.0) { Open::Sort } else if on(1.0) { Open::Filter } else { Open::Closed };
        (self.open, self.scroll) = (if next == self.open { Open::Closed } else { next }, 0.0);
    }
}

/// Lays the filters out in rows under their headings, and where the next thing goes.
fn chips(groups: [(String, Vec<(String, bool, Change)>); 2], inner: f32, width: impl Fn(&str) -> f32) -> (Vec<Cell>, f32) {
    let mut cells = Vec::new();
    let mut y = 0.0;
    for (heading, filters) in groups {
        cells.push(Cell { rect: [0.0, y, inner, 10.0], label: heading, on: false, change: None });
        y += 13.0;
        let mut x = 0.0;
        for (label, on, change) in filters {
            let star = if change == Change::FavouritesOnly { 12.0 } else { 0.0 };
            let wide = (width(&label) + 10.0 + star).min(inner);
            if x > 0.0 && x + wide > inner {
                (x, y) = (0.0, y + CHIP + 4.0);
            }
            cells.push(Cell { rect: [x, y, wide, CHIP], label, on, change: Some(change) });
            x += wide + 4.0;
        }
        y += CHIP + 10.0;
    }
    (cells, y)
}

/// Draws one of them; whether it was picked.
fn cell_look(ui: &mut Ui<'_>, cell: &Cell, rect: Rect, prefs: &Prefs) -> bool {
    let [x, y, w, h] = rect;
    let Some(change) = cell.change else {
        ui.text(&cell.label, [x, y], MUTED);
        return false;
    };
    let over = ui.over(rect);
    let color = if cell.on { WHITE } else { BODY };
    match change {
        Change::Sort(_) => {
            if over {
                ui.fill([x - 2.0, y, w + 4.0, h], PLAIN);
            }
            ui.text(&cell.label, [x, y + 3.0], color);
            if cell.on {
                arrow(ui, [x + w - 6.0, y + 5.0], prefs.ascending);
            }
        }
        Change::Clear => {
            let active = prefs.filters() > 0;
            ui.fill(rect, if over && active { LIT } else { 0x21FF_FFFF });
            ui.text(&cell.label, [x + 7.0, y + 4.0], if active { WHITE } else { 0xFF6B_7488 });
        }
        _ => {
            ui.fill(rect, if cell.on { PICKED } else if over { LIT } else { PLAIN });
            let mut left = x + 5.0;
            if change == Change::FavouritesOnly {
                star(ui, [x + 3.0, y + half(h - 9.0)], if cell.on { GOLD } else { DIM });
                left += 12.0;
            }
            let label = ui.cut(&cell.label, w - (left - x) - 4.0, "...");
            ui.text(&label, [left, y + 3.0], color);
        }
    }
    ui.clicked(rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filters_stay_inside_and_apart() {
        let filter = |i: usize, label: &str| (label.to_owned(), false, Change::Mode(i));
        let groups = [
            ("Mode".to_owned(), vec![filter(0, "Survival"), filter(1, "Creative"), filter(2, "Quite a long name for one of them")]),
            ("State".to_owned(), vec![("Favourites only".to_owned(), true, Change::FavouritesOnly)]),
        ];
        let (cells, end) = chips(groups, 128.0, |text| text.len() as f32 * 6.0);
        for (i, a) in cells.iter().enumerate() {
            let [x, y, w, h] = a.rect;
            assert!(x >= 0.0 && x + w <= 128.0 && y + h <= end, "{a:?}");
            for b in &cells[i + 1..] {
                assert!(b.rect[1] >= y + h || b.rect[0] >= x + w, "{a:?} {b:?}");
            }
        }
    }
}
