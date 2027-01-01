// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The list of all the servers, with the picked one's card on the other side.
use super::{Ask, SHIFT, Scene, Server, Status, card, look, names, question, twice};
use crate::{
    kit::Rect,
    lang::{game, tr},
    ui::{Button, ERROR, MUTED, Ui, WHITE, half, inside},
    worlds::list::backed,
};
use std::time::{Duration, Instant};

const PAD: f32 = 15.0;
/// On screens narrower than this there is no room for the card.
const NARROW: f32 = 470.0;
const ROW: f32 = 42.0;
const LAN_ROW: f32 = 36.0;
const HEADER: f32 = 28.0;
const MESSAGE: f32 = 44.0;
const BAR: f32 = 3.0;
const QUERY: usize = 64;
/// How far the mouse goes with a row before the row goes with it.
const LOOSE: f32 = 4.0;

#[derive(Default)]
pub struct View {
    query: String,
    at: f32,
    to: f32,
    clicked: (String, Option<Instant>),
    /// The picked server's place when it was last brought into view.
    seen: Option<(String, f32)>,
    drag: Option<Drag>,
}

struct Drag {
    key: String,
    from: f32,
    is_loose: bool,
}

/// What is in the list, from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Server(usize),
    Message,
    /// Over the worlds on the local network.
    Header,
    Lan(usize),
}

impl Item {
    fn tall(self) -> f32 {
        match self {
            Self::Server(_) => ROW,
            Self::Message => MESSAGE,
            Self::Header => HEADER,
            Self::Lan(_) => LAN_ROW,
        }
    }
    fn index(self) -> Option<usize> {
        match self {
            Self::Server(i) | Self::Lan(i) => Some(i),
            _ => None,
        }
    }
}

/// Everything the search leaves, and where each starts.
fn arrange(servers: &[Server], query: &str, hides: bool) -> Vec<(Item, f32)> {
    let found = |server: &Server| {
        let motd: String = server.motd.iter().map(|(text, _)| text.as_str()).collect();
        names::matches(query, &[&server.name, if hides { "" } else { &server.address }, &motd])
    };
    let rows = |lan: bool| servers.iter().enumerate().filter(move |(_, s)| s.lan == lan && found(s)).map(|(i, _)| i);
    let mut items: Vec<_> = rows(false).map(Item::Server).collect();
    if items.is_empty() {
        items.push(Item::Message);
    }
    items.push(Item::Header);
    items.extend(rows(true).map(Item::Lan));
    items
        .into_iter()
        .scan(0.0, |next, item| {
            let top = *next;
            *next += item.tall();
            Some((item, top))
        })
        .collect()
}

fn is_narrow(w: f32) -> bool {
    w < NARROW
}

fn panel([w, h]: [f32; 2]) -> Rect {
    let wide = if is_narrow(w) { w - 24.0 } else { (w * 0.55).floor().clamp(254.0, 414.0) };
    [12.0, 10.0, wide, h - 20.0]
}

fn beside(w: f32) -> f32 {
    let [x, _, wide, _] = panel([w, 0.0]);
    x + wide + 10.0
}

fn footer(w: f32) -> f32 {
    if is_narrow(w) { 44.0 } else { 20.0 }
}

fn rows_area(size: [f32; 2]) -> Rect {
    let [x, y, w, h] = panel(size);
    let top = y + PAD + 42.0;
    [x + PAD, top, w - 2.0 * PAD, (y + h - PAD - footer(size[0]) - 8.0 - top).max(ROW)]
}

/// Whether the panel or the card is there.
pub fn covers(size: [f32; 2], at: [f32; 2]) -> bool {
    inside(panel(size), at) || !is_narrow(size[0]) && inside(card::beside(size, beside(size[0])), at)
}

impl View {
    pub fn draw(&mut self, ui: &mut Ui<'_>, scene: &Scene, selected: Option<&Server>, asked: Option<(&str, Duration)>, asks: &mut Vec<Ask>) {
        let size = [ui.w, ui.h];
        let frame @ [x, y, w, h] = panel(size);
        let (left, inner) = (x + PAD, w - 2.0 * PAD);
        backed(ui, frame);
        let count = scene.servers.iter().filter(|s| !s.lan).count();
        let count = if count == 1 { look::servers("count_one") } else { crate::lang::trf("space.servers.count", &[&count]) };
        let count_wide = ui.width(&count);
        let title = ui.cut(&tr("space.servers"), inner - count_wide - 6.0, "...");
        ui.draw.text(&title, [left, y + PAD], WHITE, true);
        ui.text(&count, [left + inner - count_wide, y + PAD], MUTED);
        let area = rows_area(size);
        if let Some(asked) = asked.filter(|_| is_narrow(ui.w)) {
            let bottom = y + h - PAD - 44.0;
            question(ui, asked, [left, y + 31.0, inner], [bottom, bottom + 24.0], asks);
            ui.pressed(frame, 0);
            return;
        }
        let before = self.query.clone();
        ui.field([left, y + 31.0, inner, 18.0], &look::servers("search"), &mut self.query, QUERY, 1.0);
        if self.query != before {
            (self.to, self.drag) = (0.0, None);
        }
        let items = arrange(&scene.servers, &self.query, scene.hides);
        self.rows(ui, scene, &items, area, asks);
        if asked.is_none() {
            self.keys(ui, scene, &items, area[3], asks);
        }
        buttons(ui, selected, [left, y + h - PAD - footer(ui.w), inner], asks);
        // What is under the panel isn't under the mouse.
        ui.pressed(frame, 0);
        ui.scrolled(frame);
        if is_narrow(ui.w) {
            return;
        }
        let beside = beside(ui.w);
        match selected {
            Some(server) => card::draw(ui, server, scene.hides, Some(beside), asked, asks),
            None => pick(ui, beside),
        }
    }

    fn keys(&mut self, ui: &mut Ui<'_>, scene: &Scene, items: &[(Item, f32)], tall: f32, asks: &mut Vec<Ask>) {
        if ui.key("escape").is_some() {
            if self.query.is_empty() {
                asks.push(Ask::List);
            }
            self.query.clear();
            ui.stop_typing();
        }
        if ui.key("f5").is_some() {
            asks.push(Ask::Refresh);
        }
        let rows: Vec<&Server> = items.iter().filter_map(|(item, _)| scene.servers.get(item.index()?)).collect();
        let at = scene.selected.as_ref().and_then(|key| rows.iter().position(|s| s.key == *key));
        if let Some(server) = at.map(|i| rows[i]) {
            if ["enter", "keypad.enter"].iter().any(|key| ui.key(key).is_some()) {
                asks.push(Ask::Join(server.key.clone()));
            }
            for (name, down) in [("up", false), ("down", true)] {
                if ui.key(name).is_some_and(|held| held & SHIFT != 0) {
                    if !server.lan && self.query.is_empty() {
                        asks.push(Ask::Move(down));
                    }
                    return;
                }
            }
        }
        let Some(last) = rows.len().checked_sub(1) else { return };
        let page = (tall / ROW).max(1.0) as usize;
        let pressed = |name: &str| ui.key(name).is_some();
        let to = match () {
            () if pressed("down") => at.map_or(0, |i| i + 1),
            () if pressed("up") => at.map_or(last, |i| i.saturating_sub(1)),
            () if pressed("page.down") => at.map_or(0, |i| i + page),
            () if pressed("page.up") => at.map_or(0, |i| i.saturating_sub(page)),
            () => return,
        };
        asks.push(Ask::Select(rows[to.min(last)].key.clone()));
    }

    fn reveal(&mut self, top: f32, high: f32, tall: f32) {
        self.to = self.to.clamp((top + high - tall).min(top), top);
    }

    fn rows(&mut self, ui: &mut Ui<'_>, scene: &Scene, items: &[(Item, f32)], area: Rect, asks: &mut Vec<Ask>) {
        let [x, y, w, h] = area;
        let whole = items.last().map_or(0.0, |(item, top)| top + item.tall());
        let most = (whole - h).max(0.0);
        let is_picked = |item: Item| item.index().and_then(|i| scene.servers.get(i)).is_some_and(|s| Some(&s.key) == scene.selected.as_ref());
        let place = items.iter().find(|(item, _)| is_picked(*item));
        let seen = place.and_then(|(_, top)| Some((scene.selected.clone()?, *top)));
        if self.seen != seen {
            if let Some((item, top)) = place {
                self.reveal(*top, item.tall(), h);
            }
            self.seen = seen;
        }
        self.to -= ui.scrolled(area) * ROW;
        self.pull(ui, area);
        let track = [x + w - BAR, y, BAR, h];
        let knob = (h * h / whole.max(h)).clamp(16.0, h);
        let held = (most > 0.0).then(|| ui.dragged([x + w - BAR - 2.0, y, BAR + 2.0, h])).flatten();
        if let Some([_, my]) = held {
            self.to = ((my - y - knob / 2.0) / (h - knob).max(1.0)).clamp(0.0, 1.0) * most;
            self.at = self.to;
        }
        self.to = self.to.clamp(0.0, most);
        self.at += (self.to - self.at) * (1.0 - 0.6f32.powf(ui.dt * 60.0));
        if (self.to - self.at).abs() < 0.2 {
            self.at = self.to;
        }
        let at = self.at.clamp(0.0, most).floor();
        let wide = if most > 0.0 { w - BAR - 2.0 } else { w };
        ui.clip(area);
        for (item, top) in items {
            let rect = [x, y + top - at, wide, item.tall() - 2.0];
            if rect[1] + rect[3] < y || rect[1] > y + h {
                continue;
            }
            match item {
                Item::Message => self.message(ui, rect),
                Item::Header => header(ui, rect),
                Item::Server(i) | Item::Lan(i) => self.row(ui, scene, *i, rect, is_picked(*item), asks),
            }
        }
        self.drop(ui, scene, [x, y - at, wide], asks);
        ui.end_clip();
        if most > 0.0 {
            ui.fill(track, 0x30FF_FFFF);
            let top = y + ((h - knob) * at / most).floor();
            ui.fill([track[0], top, BAR, knob.floor()], if held.is_some() { WHITE } else { 0xB0C4_C4C4 });
        }
    }

    /// A row held near the list's end moves the list.
    fn pull(&mut self, ui: &Ui<'_>, [_, y, _, h]: Rect) {
        if self.drag.as_ref().is_some_and(|d| d.is_loose) {
            let near = 14.0;
            let over = (ui.mouse[1] - (y + h - near)).max(0.0) - (y + near - ui.mouse[1]).max(0.0);
            self.to += over.clamp(-near, near) * 12.0 * ui.dt;
        }
    }

    /// Follows the row that is held, and lets go of it. `y`: where the first one is.
    fn drop(&mut self, ui: &mut Ui<'_>, scene: &Scene, [x, y, wide]: [f32; 3], asks: &mut Vec<Ask>) {
        let Some(drag) = &mut self.drag else { return };
        let my = ui.mouse[1];
        drag.is_loose |= (my - drag.from).abs() > LOOSE;
        let count = scene.servers.iter().filter(|s| !s.lan).count();
        let from = scene.servers.iter().position(|s| s.key == drag.key && !s.lan);
        let (true, Some(from)) = (self.query.is_empty(), from) else {
            self.drag = None;
            return;
        };
        let gap = gap(my - y, count);
        if ui.held() {
            if drag.is_loose {
                ui.fill([x, y + ROW * gap as f32 - 2.0, wide, 2.0], WHITE);
            }
            return;
        }
        let to = settled(from, gap);
        if drag.is_loose && to != from {
            asks.push(Ask::MoveTo(drag.key.clone(), to));
        }
        self.drag = None;
    }

    fn message(&self, ui: &mut Ui<'_>, [x, y, w, h]: Rect) {
        let said = if self.query.is_empty() { look::servers("empty") } else { crate::lang::trf("space.servers.no_match", &[&self.query]) };
        let lines = ui.split(&said, w);
        let top = y + half(h - 10.0 * lines.len() as f32);
        for (i, line) in lines.iter().enumerate() {
            ui.centered(line, [x + half(w), top + 10.0 * i as f32], MUTED);
        }
    }

    fn row(&mut self, ui: &mut Ui<'_>, scene: &Scene, i: usize, rect: Rect, is_picked: bool, asks: &mut Vec<Ask>) {
        let server = &scene.servers[i];
        let [x, y, w, _] = rect;
        let over = ui.over(rect);
        look::framed(ui, rect, is_picked);
        let key = || server.key.clone();
        if server.lan {
            let name = ui.cut(&server.name, w - 14.0, "...");
            ui.draw.text(&name, [x + 7.0, y + 6.0], WHITE, true);
            let address = ui.cut(&look::address(server, scene.hides), w - 14.0, "...");
            ui.text(&address, [x + 7.0, y + 19.0], MUTED);
        } else {
            saved(ui, server, rect);
            if over && icon_buttons(ui, scene, i, [x + 5.0, y + 4.0], self.query.is_empty(), asks) {
                return;
            }
        }
        if ui.clicked(rect) {
            let (before, at) = &mut self.clicked;
            if *before != server.key {
                *at = None;
            }
            *before = key();
            if twice(at) {
                asks.push(Ask::Join(key()));
            } else {
                asks.push(Ask::Select(key()));
                self.drag = (!server.lan && self.query.is_empty()).then(|| Drag { key: key(), from: ui.mouse[1], is_loose: false });
            }
        }
    }
}

/// Which gap between so many rows is nearest.
fn gap(y: f32, count: usize) -> usize {
    ((y / ROW).round().max(0.0) as usize).min(count)
}

/// Where a row comes to be when it is put in a gap.
fn settled(from: usize, gap: usize) -> usize {
    if gap > from { gap - 1 } else { gap }
}

fn saved(ui: &mut Ui<'_>, server: &Server, [x, y, w, _]: Rect) {
    look::icon(ui, server, [x + 5.0, y + 4.0]);
    let (left, right) = (x + 44.0, x + w - 7.0);
    let bars = [x + w - 7.0 - look::BARS, y + 5.0];
    look::bars(ui, server, bars, look::now());
    if ui.over([bars[0], bars[1], look::BARS, 11.0]) {
        ui.tip(look::status(server).0);
    }
    let end = bars[0] - 5.0;
    let used = if server.status == Status::OtherVersion {
        let version = ui.cut(&server.version, (end - left) / 2.0, "...");
        let wide = ui.width(&version);
        ui.text(&version, [end - wide, y + 6.0], ERROR);
        wide
    } else {
        look::players(ui, server, [end, y + 6.0])
    };
    let name = ui.cut(&server.name, end - used - 6.0 - left, "...");
    ui.draw.text(&name, [left, y + 6.0], WHITE, true);
    look::words(ui, server, [left, y + 17.0], right - left, 0xFFA6_B0C4);
}

/// The arrows on a server's picture: into it, and up and down. Whether one was pressed.
fn icon_buttons(ui: &mut Ui<'_>, scene: &Scene, i: usize, [x, y]: [f32; 2], moves: bool, asks: &mut Vec<Ask>) -> bool {
    ui.fill([x, y, 32.0, 32.0], 0xA090_9090);
    let count = scene.servers.iter().filter(|s| !s.lan).count();
    let key = &scene.servers[i].key;
    let parts = [
        ("join", [x + 16.0, y, 16.0, 32.0], Some(Ask::Join(key.clone()))),
        ("move_up", [x, y, 16.0, 16.0], (moves && i > 0).then(|| Ask::MoveTo(key.clone(), i - 1))),
        ("move_down", [x, y + 16.0, 16.0, 16.0], (moves && i + 1 < count).then(|| Ask::MoveTo(key.clone(), i + 1))),
    ];
    for (name, rect, ask) in parts {
        let Some(ask) = ask else { continue };
        let name = if ui.over(rect) { format!("{name}_highlighted") } else { name.to_owned() };
        look::sprite(ui.draw, &name, [x, y]);
        if ui.clicked(rect) {
            asks.push(ask);
            return true;
        }
    }
    false
}

/// Over the worlds on the local network, which are looked for all the time.
fn header(ui: &mut Ui<'_>, [x, y, w, _]: Rect) {
    ui.fill([x, y + 4.0, w, 1.0], 0x2BFF_FFFF);
    let along = (look::now() % 1800) as f32 / 1800.0;
    let start = (along * (w + 24.0) - 24.0).floor();
    let (from, to) = (start.max(0.0), (start + 24.0).min(w));
    ui.fill([x + from, y + 4.0, (to - from).max(0.0), 1.0], 0xAAA8_B4CC);
    let said = ui.cut(&game("lanServer.scanning"), w, "...");
    ui.centered(&said, [x + half(w), y + 9.0], MUTED);
    let dots = ["O o o", "o O o", "o o O", "o O o"][(look::now() / 300 % 4) as usize];
    ui.centered(dots, [x + half(w), y + 18.0], 0xFF70_7888);
}

fn buttons(ui: &mut Ui<'_>, selected: Option<&Server>, [x, y, w]: [f32; 3], asks: &mut Vec<Ask>) {
    let size = ui.w;
    let own = selected.is_some_and(|s| !s.lan);
    let join = selected.map(|s| Ask::Join(s.key.clone()));
    let third = ((w - 8.0) / 3.0).floor();
    let thirds = |i: usize| (x + (third + 4.0) * i as f32, if i == 2 { w - 2.0 * third - 8.0 } else { third });
    let mut row = |y: f32, places: Vec<(f32, f32)>, parts: Vec<(String, Option<Ask>)>| {
        for ((x, wide), (label, ask)) in places.into_iter().zip(parts) {
            let button = Button::new([x, y, wide, 20.0], label).active(ask.is_some()).primary(matches!(ask, Some(Ask::Join(_))));
            if ui.button(&button) {
                asks.extend(ask);
            }
        }
    };
    let add = (game("selectServer.add"), Some(Ask::Add));
    let direct = (tr("space.connect.title"), Some(Ask::Direct));
    let back = (tr("space.back"), Some(Ask::List));
    if !is_narrow(size) {
        return row(y, (0..3).map(thirds).collect(), vec![add, direct, back]);
    }
    let edit = (game("selectServer.edit"), own.then_some(Ask::Edit));
    let delete = (game("selectServer.delete"), own.then_some(Ask::Delete));
    row(y, (0..3).map(thirds).collect(), vec![(tr("space.join"), join), edit, delete]);
    let quarter = ((w - 12.0) / 4.0).floor();
    let wides = [quarter, quarter + 6.0, quarter, w - 3.0 * quarter - 18.0];
    let mut next = x;
    let quarters = wides.map(|wide| {
        let at = next;
        next += wide + 4.0;
        (at, wide)
    });
    row(y + 24.0, quarters.to_vec(), vec![add, direct, (game("selectServer.refresh"), Some(Ask::Refresh)), back]);
}

/// In place of the card while no server is picked.
fn pick(ui: &mut Ui<'_>, beside: f32) {
    let rect @ [x, y, wide, _] = card::beside([ui.w, ui.h], beside);
    backed(ui, rect);
    for (i, line) in ui.split(&look::servers("pick"), wide - 2.0 * PAD).iter().enumerate() {
        ui.centered(line, [x + half(wide), y + 40.0 + 10.0 * i as f32], MUTED);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(name: &str, lan: bool) -> Server {
        Server { key: name.into(), name: name.into(), address: format!("{name}.net"), lan, ..Server::default() }
    }

    #[test]
    fn the_list_and_the_card_fit_beside_each_other() {
        for size @ [w, h] in [[320.0, 240.0], [427.0, 240.0], [470.0, 260.0], [534.0, 300.0], [960.0, 540.0]] {
            let [_, top, _, tall] = rows_area(size);
            assert!(top + tall <= h - 10.0 - PAD - footer(w), "{size:?}");
            if !is_narrow(w) {
                let [x, _, wide, _] = card::beside(size, beside(w));
                assert!(wide >= 172.0 && x + wide <= w - 12.0, "{size:?}");
            }
        }
    }

    #[test]
    fn the_search_leaves_what_it_finds() {
        let servers = [server("one", false), server("two", false), server("lan", true)];
        let items = |query, hides| arrange(&servers, query, hides).into_iter().map(|(item, _)| item).collect::<Vec<_>>();
        assert_eq!(items("", false), [Item::Server(0), Item::Server(1), Item::Header, Item::Lan(2)]);
        assert_eq!(items("two", false), [Item::Server(1), Item::Header]);
        assert_eq!(items("net", true), [Item::Message, Item::Header]);
        assert_eq!(arrange(&servers, "", false).last(), Some(&(Item::Lan(2), 2.0 * ROW + HEADER)));
    }

    #[test]
    fn a_row_goes_to_the_gap_it_is_dropped_in() {
        assert_eq!([gap(-9.0, 3), gap(20.0, 3), gap(22.0, 3), gap(900.0, 3)], [0, 0, 1, 3]);
        assert_eq!([settled(1, 0), settled(1, 1), settled(1, 2), settled(1, 3)], [0, 1, 1, 2]);
    }
}
