// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The list of all the worlds, with the picked one's card on the other side.
use super::{
    Ask, Row, Scene,
    bar::{self, Bar},
    card, icons,
    order::{self, Change, Prefs},
};
use crate::{
    kit::Rect,
    lang::{tr, trf},
    ui::{Button, ERROR, MUTED, Ui, WHITE, half, inside},
};
use mod_api::ClientHost;
use std::time::{Duration, Instant};

const ROW: f32 = 40.0;
const PAD: f32 = 15.0;
const LINE: f32 = 10.0;
const BAR: f32 = 4.0;
/// On screens narrower than this there is no room for the card.
const NARROW: f32 = 440.0;
const DOUBLE: Duration = Duration::from_millis(250);
const GRAY: u32 = 0xFFA0_A0A0;

#[derive(Default)]
pub struct View {
    at: f32,
    to: f32,
    clicked: Option<(String, Instant)>,
    /// The picked world's place when it was last brought into view.
    seen: Option<(String, usize)>,
}

pub fn is_narrow(w: f32) -> bool {
    w < NARROW
}

fn panel([w, h]: [f32; 2]) -> Rect {
    let wide = if is_narrow(w) {
        ((w * 0.52).floor() + 10.0).clamp(180.0, 240.0)
    } else {
        ((w * 0.36).floor() + 10.0).clamp(210.0, 310.0)
    };
    [12.0, 8.0, wide, h - 16.0]
}

/// Whether the panel is there.
pub fn covers(size: [f32; 2], at: [f32; 2]) -> bool {
    inside(panel(size), at)
}

/// Where the rows go, from the top of the panel's list to the buttons.
fn rows_area(size: [f32; 2]) -> Rect {
    let [x, y, w, h] = panel(size);
    let top = y + 31.0 + bar::TALL + 8.0;
    let buttons = if is_narrow(size[0]) { 28.0 + 52.0 } else { 28.0 };
    [x + PAD, top, w - 2.0 * PAD, (y + h - PAD - buttons - top).max(ROW)]
}

pub fn draw(
    ui: &mut Ui<'_>,
    host: &dyn ClientHost,
    scene: &Scene,
    (view, bar, query, prefs): (&mut View, &mut Bar, &mut String, &Prefs),
    asks: &mut Vec<Ask>,
) {
    let size = [ui.w, ui.h];
    let frame @ [x, y, w, h] = panel(size);
    let (left, inner) = (x + PAD, w - 2.0 * PAD);
    let world = scene.selected.as_ref().and_then(|folder| scene.worlds.iter().find(|w| w.folder == *folder));
    backed(ui, frame);
    let shown = scene.rows.len();
    let count = if shown == scene.total { trf("space.count", &[&shown]) } else { trf("space.count_filtered", &[&shown, &scene.total]) };
    let count_wide = ui.width(&count);
    let title = ui.cut(&tr("space.worlds"), inner - count_wide - 6.0, "...");
    ui.draw.text(&title, [left, y + PAD], WHITE, true);
    ui.text(&count, [left + inner - count_wide, y + PAD], MUTED);
    bar.draw(ui, [left, y + 31.0, inner], query, prefs);
    let area = rows_area(size);
    if shown == 0 {
        nothing(ui, host, area, query, prefs);
    } else {
        view.keys(ui, scene, area[3], asks);
        view.draw(ui, host, scene, prefs, area, asks);
    }
    let bottom = y + h - PAD - 20.0;
    if is_narrow(ui.w) {
        card::actions(ui, world, [left, bottom - 52.0, inner], asks);
    }
    let labels = ["back", "planets", "saves_folder"].map(|key| tr(&format!("space.{key}")));
    let back = (ui.width(&labels[0]) + 14.0).max(36.0);
    let planets = (ui.width(&labels[1]) + 14.0).max(46.0);
    let folder = (inner - back - planets - 8.0).max(40.0);
    let places = [(0.0, back, Ask::List), (back + 4.0, planets, Ask::List), (back + planets + 8.0, folder, Ask::Folder)];
    for (label, (across, wide, ask)) in labels.into_iter().zip(places) {
        if ui.button(&Button::new([left + across, bottom, wide, 20.0], label)) {
            asks.push(ask);
        }
    }
    // What is under the panel isn't under the mouse.
    ui.pressed(frame, 0);
    match world {
        _ if is_narrow(ui.w) => {}
        Some(world) => card::draw(ui, world, true, asks),
        None => pick(ui),
    }
}

/// A card that can be read with the sun behind it.
pub fn backed(ui: &mut Ui<'_>, rect: Rect) {
    crate::tips::step_aside(rect[0] + rect[2]);
    ui.fill(rect, 0xA008_0C16);
    ui.card(rect);
}

/// In place of the card while no world is picked.
fn pick(ui: &mut Ui<'_>) {
    let wide = card::docked_width(ui.w);
    let (x, y) = (ui.w - 12.0 - wide, half(ui.h - 60.0).max(6.0));
    backed(ui, [x, y, wide, 60.0]);
    let lines = ui.split(&tr("space.pick"), wide - 2.0 * PAD);
    let top = y + 30.0 - half(LINE * lines.len() as f32);
    for (i, line) in lines.iter().enumerate() {
        ui.text(line, [x + PAD, top + LINE * i as f32], MUTED);
    }
}

/// When no world is left to show.
fn nothing(ui: &mut Ui<'_>, host: &dyn ClientHost, [x, y, w, _]: Rect, query: &str, prefs: &Prefs) {
    let filtered = prefs.filters() > 0;
    let said = if filtered { tr("space.worlds.none") } else { trf("space.no_match", &[&query]) };
    let mut top = y + 14.0;
    for line in ui.split(&said, w) {
        ui.centered(&line, [x + half(w), top], MUTED);
        top += LINE;
    }
    if filtered {
        clear_button(ui, host, [x + half(w), top + 8.0], w);
    }
}

/// The button that takes the filters off, its middle at `x`.
pub fn clear_button(ui: &mut Ui<'_>, host: &dyn ClientHost, [x, y]: [f32; 2], most: f32) {
    let label = tr("space.worlds.none.clear");
    let wide = (ui.width(&label) + 24.0).max(100.0).min(most);
    if ui.button(&Button::new([x - half(wide), y, wide, 20.0], label)) {
        order::change(host, |prefs| prefs.apply(Change::Clear));
    }
}

impl View {
    fn reveal(&mut self, index: usize, tall: f32) {
        let top = ROW * index as f32;
        self.to = self.to.clamp((top + ROW - tall).min(top), top);
    }

    fn keys(&mut self, ui: &Ui<'_>, scene: &Scene, tall: f32, asks: &mut Vec<Ask>) {
        let last = scene.rows.len() - 1;
        let page = (tall / ROW).max(1.0) as usize;
        let at = scene.selected.as_ref().and_then(|folder| scene.rows.iter().position(|r| r.folder == *folder));
        let free = !ui.is_typing();
        let pressed = |name: &str| ui.key(name).is_some();
        let to = match () {
            () if pressed("down") => at.map_or(0, |i| i + 1),
            () if pressed("up") => at.map_or(last, |i| i.saturating_sub(1)),
            () if pressed("page.down") => at.map_or(0, |i| i + page),
            () if pressed("page.up") => at.map_or(0, |i| i.saturating_sub(page)),
            () if free && pressed("home") => 0,
            () if free && pressed("end") => last,
            () => {
                if at.is_some() && (pressed("enter") || pressed("keypad.enter")) {
                    asks.push(Ask::Play);
                }
                if at.is_some() && free && pressed("delete") {
                    asks.push(Ask::Delete);
                }
                return;
            }
        };
        asks.push(Ask::Select(scene.rows[to.min(last)].folder.clone()));
    }

    fn draw(&mut self, ui: &mut Ui<'_>, host: &dyn ClientHost, scene: &Scene, prefs: &Prefs, area: Rect, asks: &mut Vec<Ask>) {
        let [x, y, w, h] = area;
        let whole = ROW * scene.rows.len() as f32;
        let most = (whole - h).max(0.0);
        let picked = scene.selected.as_ref();
        let place = picked.and_then(|folder| Some((folder.clone(), scene.rows.iter().position(|r| r.folder == *folder)?)));
        if self.seen != place {
            if let Some((_, i)) = &place {
                self.reveal(*i, h);
            }
            self.seen = place;
        }
        self.to = (self.to - ui.scrolled(area) * ROW).clamp(0.0, most);
        let track = [x + w - BAR, y, BAR, h];
        let knob = (h * h / whole).clamp(16.0, h);
        let held = (most > 0.0).then(|| ui.dragged([x + w - BAR - 2.0, y, BAR + 2.0, h])).flatten();
        if let Some([_, my]) = held {
            self.to = ((my - y - knob / 2.0) / (h - knob).max(1.0)).clamp(0.0, 1.0) * most;
            self.at = self.to;
        }
        self.at += (self.to - self.at) * (1.0 - 0.6f32.powf(ui.dt * 60.0));
        if (self.to - self.at).abs() < 0.2 {
            self.at = self.to;
        }
        let at = self.at.clamp(0.0, most).floor();
        let wide = if most > 0.0 { w - BAR - 2.0 } else { w };
        ui.clip(area);
        let first = (at / ROW) as usize;
        for (i, row) in scene.rows.iter().enumerate().skip(first).take((h / ROW) as usize + 2) {
            let rect = [x, y + ROW * i as f32 - at, wide, ROW - 2.0];
            let selected = scene.selected.as_ref() == Some(&row.folder);
            self.row(ui, host, row, rect, [selected, prefs.is_favourite(&row.folder)], asks);
        }
        ui.end_clip();
        if most > 0.0 {
            ui.fill(track, 0x30FF_FFFF);
            let top = y + ((h - knob) * at / most).floor();
            ui.fill([track[0], top, BAR, knob.floor()], if held.is_some() { WHITE } else { 0xB0C4_C4C4 });
        }
    }

    fn row(&mut self, ui: &mut Ui<'_>, host: &dyn ClientHost, row: &Row, rect: Rect, [selected, loved]: [bool; 2], asks: &mut Vec<Ask>) {
        let [x, y, w, _] = rect;
        let over = ui.over(rect);
        if selected {
            ui.fill(rect, 0x30FF_FFFF);
            ui.outline(rect, 0x90FF_FFFF);
        } else if over {
            ui.fill(rect, 0x19FF_FFFF);
        }
        icon(ui, &row.folder, [x + 4.0, y + 3.0]);
        let (left, right) = (x + 42.0, x + w - 4.0);
        let name = ui.cut(&row.name, right - left - 13.0, "...");
        ui.draw.text(&name, [left, y + 5.0], WHITE, true);
        let corner = [right - 13.0, y, 15.0, 16.0];
        let on_star = ui.over(corner);
        if loved || over || selected {
            let color = match (loved, on_star) {
                (true, true) => 0xFFFF_E08A,
                (true, false) => bar::GOLD,
                (false, true) => 0xCDFF_FFFF,
                (false, false) => 0x55FF_FFFF,
            };
            bar::star(ui, [right - 9.0, y + 5.0], color);
        }
        for (i, text) in [&row.second, &row.third].into_iter().enumerate() {
            let text = ui.cut(text, right - left, "...");
            let color = if i == 1 && !row.warning.is_empty() { ERROR } else { GRAY };
            ui.text(&text, [left, y + 16.0 + 11.0 * i as f32], color);
        }
        if on_star {
            ui.tip(tr(if loved { "space.worlds.fav.remove" } else { "space.worlds.fav.add" }));
        } else if !row.warning.is_empty() && ui.over([x + 4.0, y + 3.0, 32.0, 32.0]) {
            ui.tips(row.warning.clone());
        }
        if ui.clicked(corner) {
            order::change(host, |prefs| prefs.toggle_favourite(&row.folder));
        } else if ui.clicked(rect) {
            let now = Instant::now();
            let twice = self.clicked.take().is_some_and(|(folder, at)| folder == row.folder && now - at < DOUBLE);
            if twice {
                asks.push(Ask::Play);
            } else {
                self.clicked = Some((row.folder.clone(), now));
                asks.push(Ask::Select(row.folder.clone()));
            }
        }
    }
}

/// The world's picture, 32 pixels square.
pub fn icon(ui: &mut Ui<'_>, folder: &str, [x, y]: [f32; 2]) {
    let side = icons::SIDE as f32;
    let name = icons::name(folder).unwrap_or_else(|| "misc/unknown_server".into());
    ui.draw.sprite(&name, [0.0, 0.0, side, side], [x, y, 32.0, 32.0], None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_and_the_card_fit_beside_each_other() {
        for size @ [w, h] in [[320.0, 240.0], [427.0, 240.0], [534.0, 300.0], [960.0, 540.0]] {
            let [x, _, wide, _] = panel(size);
            let [_, top, _, tall] = rows_area(size);
            assert!(top + tall <= h - 8.0 - PAD - 28.0 || tall == ROW, "{size:?}");
            assert!(is_narrow(w) || x + wide <= w - 12.0 - card::docked_width(w), "{size:?}");
        }
    }

    #[test]
    fn a_row_is_brought_into_view() {
        let mut view = View::default();
        view.reveal(4, 100.0);
        assert_eq!(view.to, 100.0);
        view.reveal(3, 100.0);
        assert_eq!(view.to, 100.0);
        view.reveal(1, 100.0);
        assert_eq!(view.to, 40.0);
        view.reveal(5, 40.0);
        assert_eq!(view.to, 200.0);
    }
}
