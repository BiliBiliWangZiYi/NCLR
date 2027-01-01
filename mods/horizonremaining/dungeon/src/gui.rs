//! The menu, after NoammAddons' click GUI: a panel for each kind of feature, a window for the
//! options of one, and a search.

use crate::cfg::{self, Act, CATS, Cat, Feature, Kind, Set, Value, change, cfg};
use crate::field::Field;
use crate::hudedit::Editor;
use crate::pen::{Ease, GRAY, HEIGHT, Pen, Rect, WHITE, accent, faded, from_hsb, hsb, inside, mix, rgba};
use crate::text::plain;
use mod_api::CursorShape;
use std::collections::HashMap;

const WIDE: f32 = 112.0;
const TOP: f32 = 22.0;
const ROW: f32 = 16.0;
const TALL: f32 = 350.0;
const TITLE: f32 = 24.0;
const PAD: f32 = 10.0;
const CLOSE: f32 = 14.0;
const SIDE: f32 = 100.0;
const BACK: u32 = rgba(10, 10, 10, 100);
const FAINT: u32 = rgba(255, 255, 255, 30);

/// The menu is made for a screen this large, and drawn as large as it fits.
pub fn scale([w, h]: [f32; 2]) -> f32 {
    (w / 960.0).min(h / 540.0)
}
/// What the menu asks of the game.
#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    Click(f32),
    Command(String),
    Simulator,
    Leave,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Page {
    #[default]
    Menu,
    Hud,
    /// The terminals to train on.
    Sim,
}

struct Panel {
    cat: Cat,
    name: &'static str,
    at: [f32; 2],
    folded: bool,
    scroll: f32,
    ease: Ease,
    drag: Option<[f32; 2]>,
}
/// What moves of an option's control.
#[derive(Default)]
struct Control {
    hover: Ease,
    main: Ease,
    open: Ease,
    wide: bool,
    /// Hue, saturation, brightness and alpha, kept as a grey has no hue to read back.
    tint: Option<([f32; 4], u32)>,
}
#[derive(Clone, Copy, PartialEq)]
enum Hold {
    Slide(usize),
    Alpha(usize),
    Hue(usize),
    Shade(usize),
    Bar(f32),
    Move([f32; 2]),
    /// Which sides, where the pointer was, and the window then.
    Size([bool; 4], [f32; 2], Rect),
}
#[derive(Clone, Copy, PartialEq)]
enum Row {
    Gap,
    Head(&'static str),
    Set(usize),
}
struct Window {
    feature: &'static Feature,
    rect: Rect,
    scroll: f32,
    ease: Ease,
    most: f32,
    side: usize,
    controls: HashMap<usize, Control>,
    typing: Option<(usize, Field)>,
    listening: Option<usize>,
    hold: Option<Hold>,
    rows: Vec<(Row, Rect)>,
    view: Rect,
}
#[derive(Default)]
pub struct Gui {
    pub page: Page,
    panels: Vec<Panel>,
    windows: Vec<Window>,
    search: Field,
    searching: bool,
    tip: Option<(String, u64, [f32; 2])>,
    hovered: Option<String>,
    pub editor: Editor,
    pub wants: Vec<Want>,
    mouse: [f32; 2],
    size: [f32; 2],
    french: bool,
}

/// How near a feature is to what is searched; the least is the nearest.
fn rank(feature: &Feature, asked: &str) -> Option<usize> {
    let flat = |t: &str| t.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect::<String>();
    let (name, asked) = (flat(feature.name), flat(asked));
    if name.starts_with(&asked) {
        return Some(0);
    }
    if name.contains(&asked) {
        return Some(1);
    }
    let c = cfg();
    let mut found = [false; 2];
    for set in feature.sets.iter().filter(|s| c.shows(s)) {
        let name = flat(set.name);
        let is = name.contains(&asked);
        match set.kind {
            Kind::Head => found[1] |= is,
            _ if name.starts_with(&asked) => return Some(2),
            _ => found[0] |= is,
        }
    }
    if found[0] {
        Some(3)
    } else if found[1] {
        Some(4)
    } else {
        feature.tip.iter().any(|t| flat(t).contains(&asked)).then_some(5)
    }
}
/// The features of a panel, those that match what is searched, in order.
fn listed(cat: Cat, asked: &str, width: impl Fn(&str) -> f32) -> Vec<&'static Feature> {
    let all = crate::features().filter(|f| f.cat == cat);
    let mut all: Vec<_> = if asked.trim().is_empty() {
        all.collect()
    } else {
        let mut near: Vec<_> = all.filter_map(|f| Some((rank(f, asked)?, f.name, f))).collect();
        near.sort_by_key(|n| (n.0, n.1));
        near.into_iter().map(|n| n.2).collect()
    };
    match cfg::choice("gui.sort") {
        0 => all.sort_by_key(|f| f.name),
        1 => all.sort_by(|a, b| width(b.name).total_cmp(&width(a.name))),
        _ => {}
    }
    all
}
fn percent(kind: Kind, n: f64) -> f32 {
    let Kind::Number { from, to, .. } = kind else { return 0.0 };
    ((n - from) / (to - from)).clamp(0.0, 1.0) as f32
}
fn snapped(kind: Kind, n: f64) -> f64 {
    let Kind::Number { from, to, step, .. } = kind else { return n };
    let n = (((n - from) / step).round() * step + from).clamp(from, to);
    // 0.1 + 0.2 as 0.3.
    (n * 1000.0).round() / 1000.0
}
fn numbered(n: f64) -> String {
    format!("{}", (n * 1000.0).round() / 1000.0)
}
/// A key as the player knows it.
fn key_name(key: &str) -> String {
    match key.rsplit_once('.') {
        None => "None".into(),
        Some((of, last)) if of.ends_with("mouse") => format!("Mouse {last}"),
        Some((_, last)) if last.len() == 1 => last.to_uppercase(),
        _ => key.split("keyboard.").last().unwrap_or(key).split('.').map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" "),
    }
}
fn mapped(feature: &Feature) -> bool {
    feature.id == "map"
}
/// The groups of options of a window with a list of them at its side.
fn groups(feature: &Feature) -> Vec<(&'static str, Vec<usize>)> {
    let mut out: Vec<(&'static str, Vec<usize>)> = Vec::new();
    for (n, set) in feature.sets.iter().enumerate() {
        match set.kind {
            Kind::Head => out.push((set.name, Vec::new())),
            _ => {
                if out.is_empty() {
                    out.push(("General", Vec::new()));
                }
                out.last_mut().expect("has one").1.push(n);
            }
        }
    }
    out
}

impl Window {
    fn new(feature: &'static Feature, step: f32, [sw, sh]: [f32; 2]) -> Self {
        let [w, h] = if mapped(feature) { [250.0 + SIDE + 240.0, 300.0] } else { [250.0, 260.0] };
        Self {
            feature,
            rect: [(sw - w) / 2.0 + step, (sh - h) / 2.0 + step, w, h],
            scroll: 0.0,
            ease: Ease::default(),
            most: 0.0,
            side: 0,
            controls: HashMap::new(),
            typing: None,
            listening: None,
            hold: None,
            rows: Vec::new(),
            view: [0.0; 4],
        }
    }
    fn least(&self) -> [f32; 2] {
        if mapped(self.feature) { [180.0 + SIDE + 240.0, 200.0] } else { [180.0, 140.0] }
    }
    fn close_box(&self) -> Rect {
        let [x, y, w, _] = self.rect;
        [x + w - PAD - CLOSE, y + (TITLE - CLOSE) / 2.0, CLOSE, CLOSE]
    }
    fn fit(&mut self, [sw, sh]: [f32; 2]) {
        let [least_w, least_h] = self.least();
        let [x, y, w, h] = &mut self.rect;
        *w = w.clamp(least_w, sw.max(least_w));
        *h = h.clamp(least_h, sh.max(least_h));
        *x = x.clamp(0.0, (sw - *w).max(0.0));
        *y = y.clamp(0.0, (sh - *h).max(0.0));
    }
    /// The sides the pointer is on: left, top, right, bottom.
    fn sides(&self, [mx, my]: [f32; 2]) -> [bool; 4] {
        let [x, y, w, h] = self.rect;
        if !inside([x - 3.0, y - 3.0, w + 6.0, h + 6.0], [mx, my]) {
            return [false; 4];
        }
        [mx <= x + 3.0, my <= y + 3.0, mx >= x + w - 3.0, my >= y + h - 3.0]
    }
    fn follow(&mut self, mouse: [f32; 2], [sw, sh]: [f32; 2]) {
        let [mx, my] = mouse;
        match self.hold {
            Some(Hold::Move([dx, dy])) => (self.rect[0], self.rect[1]) = (mx - dx, my - dy),
            Some(Hold::Size([left, top, right, bottom], [fx, fy], [x, y, w, h])) => {
                let [least_w, least_h] = self.least();
                if left {
                    self.rect[0] = (x + mx - fx).clamp(0.0, x + w - least_w);
                    self.rect[2] = w + x - self.rect[0];
                } else if right {
                    self.rect[2] = (w + mx - fx).clamp(least_w, (sw - x).max(least_w));
                }
                if top {
                    self.rect[1] = (y + my - fy).clamp(0.0, y + h - least_h);
                    self.rect[3] = h + y - self.rect[1];
                } else if bottom {
                    self.rect[3] = (h + my - fy).clamp(least_h, (sh - y).max(least_h));
                }
            }
            Some(Hold::Bar(grab)) => {
                let thumb = self.thumb();
                let room = self.view[3] - thumb[3];
                if room > 0.0 {
                    self.scroll = ((my - self.view[1] - grab) / room).clamp(0.0, 1.0) * self.most;
                    self.ease = Ease::at(self.scroll);
                }
            }
            _ => {}
        }
    }
    fn thumb(&self) -> Rect {
        let [x, y, w, h] = self.view;
        let tall = (h / (h + self.most) * h).max(18.0);
        [x + w - 2.0, y + if self.most > 0.0 { self.ease.value / self.most * (h - tall) } else { 0.0 }, 2.0, tall]
    }
    /// The options that show, with the room each takes.
    fn lay(&mut self, now: u64) -> Vec<(Row, f32)> {
        let c = cfg();
        let sets = self.feature.sets;
        let shown = |n: &usize| c.shows(&sets[*n]);
        let mut rows = Vec::new();
        if mapped(self.feature) {
            let groups = groups(self.feature);
            self.side = self.side.min(groups.len() - 1);
            rows.extend(groups[self.side].1.iter().filter(|n| shown(n)).map(|n| Row::Set(*n)));
        } else {
            for (n, set) in sets.iter().enumerate() {
                if set.kind == Kind::Head {
                    // One with nothing under it does not show.
                    let under = (n + 1..sets.len()).take_while(|n| sets[*n].kind != Kind::Head).any(|n| shown(&n));
                    if under {
                        if !rows.is_empty() {
                            rows.push(Row::Gap);
                        }
                        rows.push(Row::Head(set.name));
                    }
                } else if shown(&n) {
                    rows.push(Row::Set(n));
                }
            }
        }
        rows.into_iter()
            .map(|row| {
                let tall = match row {
                    Row::Gap => 10.0,
                    Row::Head(_) => 22.0,
                    Row::Set(n) => {
                        let control = self.controls.entry(n).or_default();
                        let open = control.open.go(f32::from(u8::from(control.wide)), now, 250);
                        match sets[n].kind {
                            Kind::Pick(_, names) => 20.0 + (open * names.len() as f32 * 16.0).floor(),
                            Kind::Checks(all) => 20.0 + (open * all.len() as f32 * 16.0).floor(),
                            Kind::Color(..) => 20.0 + (open * 115.0).floor(),
                            Kind::Line(_) => 38.0,
                            _ => 20.0,
                        }
                    }
                };
                (row, tall)
            })
            .collect()
    }
    fn forget(&mut self) {
        self.keep();
        self.typing = None;
        self.listening = None;
    }
    /// What was typed becomes the option's.
    fn keep(&mut self) {
        let Some((n, field)) = &self.typing else { return };
        let set = &self.feature.sets[*n];
        let value = match set.kind {
            Kind::Number { .. } => field.text.replace(',', ".").parse().ok().map(|v| Value::Number(snapped(set.kind, v))),
            Kind::Line(_) => Some(Value::Text(field.text.clone())),
            Kind::Color(_, alpha) => {
                let long = if alpha { 8 } else { 6 };
                let read = u32::from_str_radix(&field.text, 16).ok().filter(|_| field.text.len() == long);
                read.map(|n| Value::Color(if alpha { n >> 8 | n << 24 } else { 0xFF00_0000 | n }))
            }
            _ => None,
        };
        if let Some(value) = value {
            change().put(set.id, value);
        }
    }

    fn draw(&mut self, pen: &mut Pen, focused: bool, hovered: bool, french: bool) -> Option<String> {
        self.follow(pen.mouse, pen.size());
        self.fit(pen.size());
        let [x, y, w, h] = self.rect;
        let map = mapped(self.feature);
        let lead = accent();
        pen.rect([x - 2.0, y - 2.0, w + 4.0, h + 4.0], rgba(0, 0, 0, 70));
        pen.rect([x, y, w, h], rgba(16, 16, 16, 235));
        if map {
            pen.rect([x, y + TITLE, SIDE, h - TITLE], rgba(10, 10, 10, 160));
        }
        pen.rect([x, y, w, TITLE], rgba(24, 24, 24, 245));
        pen.rect([x, y, w, 2.0], faded(lead, if focused { 255.0 } else { 180.0 }));
        pen.border([x, y, w, h], rgba(255, 255, 255, if focused { 40 } else { 24 }), 1.0);
        pen.middle(&format!("§l{}", self.feature.name), [x + w / 2.0, y + 8.0], WHITE, 1.0);
        let close = self.close_box();
        pen.rect(close, if hovered && pen.over(close) { rgba(180, 60, 60, 220) } else { rgba(255, 255, 255, 18) });
        pen.middle("×", [close[0] + CLOSE / 2.0, close[1] + 3.0], WHITE, 1.0);
        let (left, right) = if map { (SIDE, 240.0) } else { (0.0, 0.0) };
        if map {
            for (n, (name, _)) in groups(self.feature).iter().enumerate() {
                let rect = [x, y + TITLE + 4.0 + n as f32 * 20.0, SIDE, 20.0];
                let own = n == self.side;
                if own {
                    pen.rect(rect, faded(lead, 40.0));
                } else if hovered && pen.over(rect) {
                    pen.rect(rect, rgba(255, 255, 255, 10));
                }
                pen.text(name, [x + 10.0, rect[1] + 6.0], if own { lead } else { GRAY });
            }
            let preview = [x + w - right, y + TITLE, right, h - TITLE];
            pen.rect(preview, rgba(10, 10, 10, 160));
            let tall = if cfg::is("map.extra") { 140.0 } else { 128.0 };
            let size = ((right - 12.0) / 128.0).min((preview[3] - 12.0) / tall);
            let at = [preview[0] + (right - 128.0 * size) / 2.0, preview[1] + (preview[3] - tall * size) / 2.0];
            pen.clip(preview, |pen| pen.moved(at, size, |pen| crate::mapdraw::preview(pen)));
        }

        self.view = [x + left + PAD, y + TITLE + 8.0, w - left - right - 2.0 * PAD, h - TITLE - 16.0];
        let rows = self.lay(pen.now);
        let whole = rows.iter().map(|r| r.1 + 5.0).sum::<f32>() - 5.0;
        self.most = (whole - self.view[3]).max(0.0);
        self.scroll = self.scroll.clamp(0.0, self.most);
        let scrolled = self.ease.go(self.scroll, pen.now, 200).clamp(0.0, self.most);
        let [vx, vy, vw, vh] = self.view;
        let wide = vw - if self.most > 0.0 { 6.0 } else { 0.0 };
        let mut line = vy - scrolled;
        self.rows = rows
            .into_iter()
            .map(|(row, tall)| {
                let rect = [vx, line.floor(), wide, tall];
                line += tall + 5.0;
                (row, rect)
            })
            .collect();
        let mut tip = None;
        let live = hovered && pen.over(self.view);
        let rows = std::mem::take(&mut self.rows);
        pen.clip(self.view, |pen| {
            for (row, rect) in &rows {
                if rect[1] + rect[3] < vy || rect[1] > vy + vh {
                    continue;
                }
                match row {
                    Row::Gap => pen.rect([rect[0] + 10.0, rect[1] + 5.0, rect[2] - 20.0, 0.5], FAINT),
                    Row::Head(name) => {
                        pen.rect(*rect, rgba(255, 255, 255, 10));
                        pen.middle(&format!("§l{name}"), [rect[0] + rect[2] / 2.0, rect[1] + 7.0], lead, 1.0);
                    }
                    Row::Set(n) => {
                        let set = &self.feature.sets[*n];
                        if live && pen.over(*rect) && !set.tip[0].is_empty() {
                            tip = Some(set.tip[usize::from(french)].to_owned());
                        }
                        self.control(pen, *n, set, *rect, live);
                    }
                }
            }
        });
        self.rows = rows;
        if self.most > 0.0 {
            let bar = [vx + vw - 2.0, vy, 2.0, vh];
            let near = matches!(self.hold, Some(Hold::Bar(_))) || (hovered && pen.over([bar[0] - 3.0, vy, 8.0, vh]));
            pen.rect(bar, rgba(255, 255, 255, if near { 24 } else { 15 }));
            let thumb = self.thumb();
            pen.rect(thumb, faded(lead, if near { 255.0 } else { 190.0 }));
        }
        let sides = match self.hold {
            Some(Hold::Size(sides, ..)) => sides,
            _ if hovered => self.sides(pen.mouse),
            _ => [false; 4],
        };
        let shape = match (sides[0] || sides[2], sides[1] || sides[3]) {
            (true, true) => Some(CursorShape::ResizeAll),
            (true, false) => Some(CursorShape::ResizeEw),
            (false, true) => Some(CursorShape::ResizeNs),
            _ => None,
        };
        if let Some(shape) = shape {
            pen.draw.request_cursor(shape);
        }
        tip
    }

    fn control(&mut self, pen: &mut Pen, n: usize, set: &Set, rect: Rect, live: bool) {
        let ([x, y, w, _], now, lead) = (rect, pen.now, accent());
        let row = [x, y, w, if matches!(set.kind, Kind::Line(_)) { 38.0 } else { 20.0 }];
        let value = cfg().value(set.id).cloned();
        let typed = self.typing.as_ref().filter(|t| t.0 == n).map(|t| t.1.clone());
        let held = matches!(self.hold, Some(Hold::Slide(of)) if of == n);
        let control = self.controls.entry(n).or_default();
        let over = live && pen.over(row);
        let hover = control.hover.go(f32::from(u8::from(over || held)), now, 200);
        let base = |pen: &mut Pen, at: f32| {
            pen.rect(row, BACK);
            let tall = (row[3] - 6.0) * hover;
            pen.rect([x, y + (row[3] - tall) / 2.0, 1.5, tall], faded(lead, 200.0 * hover));
            pen.text(set.name, [x + 8.0 + 2.0 * hover, y + at], WHITE);
        };
        match (set.kind, value) {
            (Kind::Toggle(_), Some(Value::Bool(on))) => {
                base(pen, 6.0);
                let way = control.main.go(f32::from(u8::from(on)), now, 200);
                let (sx, sy) = (x + w - 28.0, y + 7.0);
                pen.rect([sx, sy, 18.0, 6.0], mix(rgba(40, 40, 40, 120), faded(lead, 120.0), way));
                pen.rect([sx + way * 10.0, sy - 1.0, 8.0, 8.0], mix(rgba(160, 160, 160, 255), lead, way));
            }
            (Kind::Number { unit, from, to, .. }, Some(Value::Number(mut n_))) => {
                if held {
                    let part = f64::from(((pen.mouse[0] - x - 8.0) / (w - 16.0)).clamp(0.0, 1.0));
                    n_ = snapped(set.kind, from + (to - from) * part);
                    change().put(set.id, Value::Number(n_));
                }
                base(pen, 2.0);
                if let Some(field) = typed {
                    let wide = (pen.width(&field.text) + 10.0).min(w - 16.0);
                    let at = [x + w - wide - 4.0, y, wide, 12.0];
                    pen.rect(at, rgba(0, 0, 0, 120));
                    field.draw(pen, at, true);
                } else {
                    let said = numbered(n_) + unit;
                    let at = x + w - 8.0 - pen.width(&said);
                    pen.text(&said, [at, y + 2.0], rgba(180, 180, 180, 255));
                }
                let part = control.main.go(percent(set.kind, n_), now, if held { 60 } else { 250 });
                let (bx, by, bw) = (x + 8.0, y + 14.0, w - 16.0);
                pen.rect([bx, by, bw, 2.5], rgba(40, 40, 40, 200));
                pen.rect([bx, by, bw * part, 2.5], lead);
                pen.rect([bx + bw * part - 2.0, by - 0.75, 4.0, 4.0], WHITE);
            }
            (Kind::Pick(_, names), Some(Value::Pick(picked))) => {
                base(pen, 6.0);
                let said = names[picked];
                let at = x + w - 8.0 - pen.width(said);
                pen.text(said, [at, y + 6.0], rgba(170, 170, 170, 255));
                let open = control.open.value;
                if open > 0.0 {
                    pen.clip(rect, |pen| {
                        pen.rect([x + 4.0, y + 20.0, w - 8.0, names.len() as f32 * 16.0 * open], rgba(5, 5, 5, 150));
                        for (n, name) in names.iter().enumerate() {
                            option(pen, [x + 4.0, y + 20.0 + n as f32 * 16.0, w - 8.0, 16.0], name, n == picked, live);
                        }
                    });
                }
            }
            (Kind::Checks(all), Some(Value::Checks(bits))) => {
                base(pen, 6.0);
                pen.text(if control.wide { "§7-" } else { "§7+" }, [x + w - 15.0, y + 6.0], WHITE);
                let open = control.open.value;
                if open > 0.0 {
                    pen.clip(rect, |pen| {
                        pen.rect([x + 4.0, y + 20.0, w - 8.0, all.len() as f32 * 16.0 * open], rgba(5, 5, 5, 150));
                        for (n, (name, _)) in all.iter().enumerate() {
                            option(pen, [x + 4.0, y + 20.0 + n as f32 * 16.0, w - 8.0, 16.0], name, bits >> n & 1 == 1, live);
                        }
                    });
                }
            }
            (Kind::Color(_, alpha), Some(Value::Color(argb))) => {
                base(pen, 6.0);
                if alpha {
                    checkers(pen, [x + w - 18.0, y + 6.0, 8.0, 8.0]);
                }
                pen.rect([x + w - 18.0, y + 6.0, 8.0, 8.0], argb);
                if control.tint.is_none_or(|t| t.1 != argb) {
                    let [h, s, b] = hsb(argb);
                    control.tint = Some(([h, s, b, (argb >> 24) as f32 / 255.0], argb));
                }
                let mut tint = control.tint.map_or([0.0; 4], |t| t.0);
                if control.open.value > 0.0 {
                    let [bars, hue_at, shade_at] = picker(x, alpha);
                    let (py, room) = (y + 25.0, x + w - 10.0 - shade_at);
                    let [mx, my] = pen.mouse;
                    let down = ((my - py) / 80.0).clamp(0.0, 1.0);
                    let new = match self.hold {
                        Some(Hold::Alpha(of)) if of == n => Some([tint[0], tint[1], tint[2], 1.0 - down]),
                        Some(Hold::Hue(of)) if of == n => Some([down.min(0.9999), tint[1], tint[2], tint[3]]),
                        Some(Hold::Shade(of)) if of == n => Some([tint[0], ((mx - shade_at) / room).clamp(0.0, 1.0), 1.0 - down, tint[3]]),
                        _ => None,
                    };
                    if let Some(new) = new {
                        tint = new;
                        let argb = faded(from_hsb([tint[0], tint[1], tint[2]]), if alpha { (tint[3] * 255.0).round() } else { 255.0 });
                        control.tint = Some((tint, argb));
                        change().put(set.id, Value::Color(argb));
                    }
                    let hex = typed.clone().unwrap_or_else(|| Field::new(hex(cfg::argb(set.id), alpha)));
                    pen.clip(rect, |pen| {
                        let solid = from_hsb([tint[0], tint[1], tint[2]]);
                        if alpha {
                            checkers(pen, [bars, py, 10.0, 80.0]);
                            pen.down([bars, py, 10.0, 80.0], solid, solid & 0xFF_FFFF);
                            pen.rect([bars - 1.0, py + (1.0 - tint[3]) * 80.0 - 0.5, 12.0, 1.0], WHITE);
                        }
                        for part in 0..12 {
                            let (from, tall) = (part as f32 / 12.0, 80.0 / 12.0);
                            pen.down([hue_at, py + part as f32 * tall, 10.0, tall + 0.5], from_hsb([from, 1.0, 1.0]), from_hsb([(from + 1.0 / 12.0).min(0.9999), 1.0, 1.0]));
                        }
                        pen.rect([hue_at - 1.0, py + tint[0] * 80.0 - 0.5, 12.0, 1.0], WHITE);
                        let shade = [shade_at, py, room, 80.0];
                        pen.rect(shade, from_hsb([tint[0], 1.0, 1.0]));
                        pen.across(shade, WHITE, 0x00FF_FFFF);
                        pen.down(shade, 0, 0xFF00_0000);
                        let (ix, iy) = (shade_at + tint[1] * room, py + (1.0 - tint[2]) * 80.0);
                        pen.rect([ix - 1.5, iy - 1.5, 3.0, 3.0], WHITE);
                        pen.rect([ix - 0.5, iy - 0.5, 1.0, 1.0], 0xFF00_0000);
                        pen.rect([x + 10.0, py + 85.0, w - 20.0, 18.0], rgba(10, 10, 10, 200));
                        if typed.is_some() {
                            pen.rect([x + 10.0, py + 102.0, w - 20.0, 1.0], lead);
                        }
                        let from = pen.text("Hex: #", [x + 14.0, py + 90.0], WHITE);
                        hex.draw(pen, [from - 4.0, py + 85.0, x + w - 10.0 - from, 18.0], typed.is_some());
                    });
                }
            }
            (Kind::Line(_), Some(Value::Text(text))) => {
                pen.rect(row, BACK);
                let tall = 32.0 * hover;
                pen.rect([x, y + (38.0 - tall) / 2.0, 1.5, tall], faded(lead, 200.0 * hover));
                pen.text(set.name, [x + 8.0 + 2.0 * hover, y + 4.0], WHITE);
                let at = [x + 8.0, y + 16.0, w - 16.0, 16.0];
                pen.rect(at, rgba(10, 10, 10, 200));
                pen.rect([at[0], at[1] + 15.0, at[2], 1.0], if typed.is_some() { lead } else { FAINT });
                let field = typed.clone().unwrap_or_else(|| Field { text, ..Field::default() });
                field.draw(pen, at, typed.is_some());
            }
            (Kind::Key(_), Some(Value::Text(key))) => {
                base(pen, 6.0);
                let said = if self.listening == Some(n) { "§b...".to_owned() } else { format!("§7{}", key_name(&key)) };
                let at = x + w - 8.0 - pen.width(&said);
                pen.text(&said, [at, y + 6.0], WHITE);
            }
            (Kind::Button(_), _) => {
                pen.rect(row, BACK);
                pen.rect(row, rgba(255, 255, 255, (10.0 * hover) as u8));
                pen.middle(set.name, [x + w / 2.0, y + 6.0], WHITE, 1.0);
                let wide = (pen.width(set.name) + 10.0) * hover;
                pen.rect([x + w / 2.0 - wide / 2.0, y + 15.5, wide, 1.0], faded(lead, 200.0 * hover));
            }
            _ => {}
        }
    }

    /// A press inside the window; true when it closes it.
    fn press(&mut self, mouse: [f32; 2], button: i32, wants: &mut Vec<Want>) -> bool {
        let [x, y, w, _] = self.rect;
        if let Some(n) = self.listening.take() {
            change().put(self.feature.sets[n].id, Value::Text(button_name(button)));
            wants.push(Want::Click(1.0));
            return false;
        }
        let left = button == 0;
        if left && inside(self.close_box(), mouse) {
            return true;
        }
        self.forget();
        let sides = self.sides(mouse);
        if left && sides != [false; 4] {
            self.hold = Some(Hold::Size(sides, mouse, self.rect));
            return false;
        }
        if left && inside([x, y, w, TITLE], mouse) {
            self.hold = Some(Hold::Move([mouse[0] - x, mouse[1] - y]));
            return false;
        }
        if left && mapped(self.feature) && mouse[0] <= x + SIDE {
            let n = ((mouse[1] - y - TITLE - 4.0) / 20.0).floor();
            if n >= 0.0 && (n as usize) < groups(self.feature).len() && n as usize != self.side {
                (self.side, self.scroll, self.ease) = (n as usize, 0.0, Ease::default());
                wants.push(Want::Click(1.0));
            }
            return false;
        }
        let view = self.view;
        if left && self.most > 0.0 && inside([view[0] + view[2] - 5.0, view[1], 8.0, view[3]], mouse) {
            let thumb = self.thumb();
            let on = mouse[1] >= thumb[1] && mouse[1] <= thumb[1] + thumb[3];
            self.hold = Some(Hold::Bar(if on { mouse[1] - thumb[1] } else { thumb[3] / 2.0 }));
            return false;
        }
        if !left || !inside(view, mouse) {
            return false;
        }
        let Some((Row::Set(n), rect)) = self.rows.iter().find(|r| inside(r.1, mouse)).copied() else { return false };
        self.pressed(n, rect, mouse, wants);
        false
    }
    fn pressed(&mut self, n: usize, [x, y, w, _]: Rect, [mx, my]: [f32; 2], wants: &mut Vec<Want>) {
        let set = &self.feature.sets[n];
        let control = self.controls.entry(n).or_default();
        let (top, under) = (my <= y + 20.0, ((my - y - 20.0) / 16.0).max(0.0) as usize);
        let click = |wants: &mut Vec<Want>| wants.push(Want::Click(1.0));
        let value = cfg().value(set.id).cloned();
        match (set.kind, value) {
            (Kind::Toggle(_), Some(Value::Bool(on))) => {
                change().put(set.id, Value::Bool(!on));
                click(wants);
            }
            (Kind::Number { .. }, Some(Value::Number(now))) => {
                // The number itself is typed over, the bar is pulled.
                if mx >= x + w - 40.0 && my <= y + 12.0 {
                    let mut field = Field::new(numbered(now));
                    field.whole = true;
                    self.typing = Some((n, field));
                } else {
                    self.hold = Some(Hold::Slide(n));
                }
            }
            (Kind::Pick(..) | Kind::Checks(_) | Kind::Color(..), _) if top => {
                control.wide = !control.wide;
                click(wants);
            }
            (Kind::Pick(_, names), _) if under < names.len() => {
                change().put(set.id, Value::Pick(under));
                control.wide = false;
                click(wants);
            }
            (Kind::Checks(all), Some(Value::Checks(bits))) if under < all.len() => {
                change().put(set.id, Value::Checks(bits ^ 1 << under));
                wants.push(Want::Click(if bits >> under & 1 == 0 { 1.1 } else { 0.9 }));
            }
            (Kind::Color(_, alpha), Some(Value::Color(argb))) => {
                let [bars, hue, shade] = picker(x, alpha);
                let py = y + 25.0;
                let hit = |at: f32, wide: f32| inside([at, py, wide, 80.0], [mx, my]);
                self.hold = if alpha && hit(bars, 10.0) {
                    Some(Hold::Alpha(n))
                } else if hit(hue, 10.0) {
                    Some(Hold::Hue(n))
                } else if hit(shade, x + w - 10.0 - shade) {
                    Some(Hold::Shade(n))
                } else {
                    None
                };
                if my >= py + 85.0 {
                    let mut field = Field::new(hex(argb, alpha));
                    field.whole = true;
                    self.typing = Some((n, field));
                }
            }
            (Kind::Line(_), Some(Value::Text(text))) => self.typing = Some((n, Field::new(text))),
            (Kind::Key(_), _) => {
                self.listening = Some(n);
                click(wants);
            }
            (Kind::Button(act), _) => {
                click(wants);
                match act {
                    Act::Reset => change().reset(self.feature),
                    Act::Command(command) => wants.push(Want::Command(command.to_owned())),
                    Act::Simulator => wants.push(Want::Simulator),
                    Act::Hud => wants.push(Want::Command("hud".into())),
                }
            }
            _ => {}
        }
    }
    /// A key pressed: whether the window took it.
    fn key(&mut self, key: &str, control: bool, paste: &dyn Fn() -> Option<String>) -> bool {
        let name = key.trim_start_matches("key.keyboard.");
        if let Some(n) = self.listening.take() {
            match name {
                "escape" => {}
                "backspace" => change().put(self.feature.sets[n].id, Value::Text(String::new())),
                _ => change().put(self.feature.sets[n].id, Value::Text(key.to_owned())),
            }
            return true;
        }
        let Some((n, field)) = &mut self.typing else { return false };
        let kind = self.feature.sets[*n].kind;
        if matches!(name, "enter" | "keypad.enter" | "escape") {
            self.forget();
            return true;
        }
        field.edit(name, control, paste, most(kind), |c| takes(kind, c));
        if !matches!(kind, Kind::Number { .. }) {
            self.keep();
        }
        true
    }
    fn typed(&mut self, c: char) -> bool {
        if self.listening.is_some() {
            return true;
        }
        let Some((n, field)) = &mut self.typing else { return false };
        let kind = self.feature.sets[*n].kind;
        let c = if matches!(kind, Kind::Color(..)) { c.to_ascii_uppercase() } else { c };
        field.insert(&c.to_string(), most(kind), |c| takes(kind, c));
        if !matches!(kind, Kind::Number { .. }) {
            self.keep();
        }
        true
    }
}
fn most(kind: Kind) -> usize {
    match kind {
        Kind::Color(_, alpha) => if alpha { 8 } else { 6 },
        Kind::Number { .. } => 12,
        _ => 200,
    }
}
fn takes(kind: Kind, c: char) -> bool {
    match kind {
        Kind::Color(..) => c.is_ascii_hexdigit(),
        Kind::Number { .. } => c.is_ascii_digit() || ".,-".contains(c),
        _ => true,
    }
}
/// As one writes it: red, green, blue, then alpha.
fn hex(argb: u32, alpha: bool) -> String {
    if alpha { format!("{:06X}{:02X}", argb & 0xFF_FFFF, argb >> 24) } else { format!("{:06X}", argb & 0xFF_FFFF) }
}
/// Where the bars of a colour's picker start: alpha, hue, and the square.
fn picker(x: f32, alpha: bool) -> [f32; 3] {
    let hue = x + 10.0 + if alpha { 15.0 } else { 0.0 };
    [x + 10.0, hue, hue + 15.0]
}
fn checkers(pen: &mut Pen, [x, y, w, h]: Rect) {
    for i in 0..(w / 2.0) as u32 {
        for j in 0..(h / 2.0) as u32 {
            pen.rect([x + i as f32 * 2.0, y + j as f32 * 2.0, 2.0, 2.0], if (i + j) % 2 == 0 { rgba(50, 50, 50, 200) } else { rgba(30, 30, 30, 200) });
        }
    }
}
fn option(pen: &mut Pen, rect: Rect, name: &str, lit: bool, live: bool) {
    let over = live && pen.over(rect);
    if over {
        pen.rect(rect, rgba(255, 255, 255, 20));
    }
    if lit {
        pen.rect([rect[0], rect[1] + 2.0, 1.5, 12.0], accent());
    }
    pen.text(name, [rect[0] + 8.0, rect[1] + 4.0], if lit { accent() } else if over { WHITE } else { GRAY });
}
/// A button of the mouse as the game names it.
pub fn button_name(button: i32) -> String {
    match button {
        0 => "key.mouse.left".into(),
        1 => "key.mouse.right".into(),
        2 => "key.mouse.middle".into(),
        n => format!("key.mouse.{}", n + 1),
    }
}

impl Gui {
    pub fn open(&mut self, page: Page) {
        self.page = page;
        self.windows.clear();
        self.searching = false;
        self.search = Field::default();
        self.tip = None;
        self.editor = Editor::default();
        let c = cfg();
        self.panels = CATS
            .iter()
            .enumerate()
            .map(|(n, (cat, name))| {
                let (at, folded) = c.panels.get(*name).copied().unwrap_or(([20.0 + n as f32 * (WIDE + 10.0), 20.0], false));
                Panel { cat: *cat, name, at, folded, scroll: 0.0, ease: Ease::at(f32::from(u8::from(!folded))), drag: None }
            })
            .collect();
    }
    /// Opens the window of a feature, as the first press on it would.
    pub fn show(&mut self, id: &str) {
        if let Some(feature) = crate::features().find(|f| f.id == id) {
            self.window(feature);
        }
    }
    fn window(&mut self, feature: &'static Feature) {
        if feature.sets.is_empty() {
            return;
        }
        self.searching = false;
        let own = match self.windows.iter().position(|w| w.feature.id == feature.id) {
            Some(n) => self.windows.remove(n),
            None => Window::new(feature, self.windows.len() as f32 * 18.0, if self.size == [0.0; 2] { [960.0, 540.0] } else { self.size }),
        };
        self.windows.push(own);
    }
    /// The box of the search, and the button beside it.
    fn bar(&self) -> [Rect; 2] {
        let [w, h] = self.size;
        let bar = [w / 2.0 - 75.0, h - 40.0, 150.0, 22.0];
        [bar, [bar[0] + 156.0, bar[1], 22.0, 22.0]]
    }
    pub fn draw(&mut self, pen: &mut Pen) {
        self.french = pen.host.translate("dungeon.french").as_deref() == Some("1");
        learn(|name| pen.width(name));
        let size = scale(pen.size());
        let mouse = pen.mouse;
        pen.moved([0.0; 2], size, |pen| {
            pen.mouse = mouse.map(|n| n / size);
            self.size = pen.size();
            self.mouse = pen.mouse;
            match self.page {
                Page::Hud => self.editor.draw(pen),
                Page::Menu => self.draw_menu(pen),
                Page::Sim => {}
            }
        });
    }
    fn draw_menu(&mut self, pen: &mut Pen) {
        let [w, h] = pen.size();
        let lead = accent();
        self.hovered = None;
        pen.down([0.0, 0.0, w, h], rgba(0, 0, 0, 100), rgba(0, 0, 0, 150));
        let [bar, hud] = self.bar();
        pen.rect(bar, rgba(15, 15, 15, 200));
        pen.rect([bar[0], bar[1] + 20.0, bar[2], 2.0], if self.searching { lead } else { FAINT });
        if self.search.text.is_empty() && !self.searching {
            pen.middle("§8Search...", [w / 2.0, bar[1] + 7.0], GRAY, 1.0);
        } else {
            self.search.draw(pen, [bar[0] + 4.0, bar[1], bar[2] - 8.0, 21.0], self.searching);
        }
        let over = pen.over(hud);
        let sign = if over { lead } else { WHITE };
        pen.rect(hud, rgba(15, 15, 15, 200));
        pen.rect([hud[0], hud[1] + 20.0, 22.0, 2.0], if over { lead } else { FAINT });
        let (cx, cy) = (hud[0] + 11.0, hud[1] + 11.0);
        pen.quad([[cx, cy - 6.0], [cx - 6.0, cy], [cx, cy + 6.0], [cx + 6.0, cy]], if over { faded(lead, 40.0) } else { rgba(255, 255, 255, 12) });
        for (a, b) in [([0.0, -3.0], [0.0, 3.0]), ([-3.0, 0.0], [3.0, 0.0])] {
            pen.line([cx + a[0], cy + a[1]], [cx + b[0], cy + b[1]], sign, 1.0);
        }
        for (a, b) in [([-2.0, -3.0], [0.0, -5.0]), ([2.0, -3.0], [0.0, -5.0]), ([-2.0, 3.0], [0.0, 5.0]), ([2.0, 3.0], [0.0, 5.0])] {
            pen.line([cx + a[0], cy + a[1]], [cx + b[0], cy + b[1]], sign, 1.0);
            pen.line([cx + a[1], cy + a[0]], [cx + b[1], cy + b[0]], sign, 1.0);
        }
        if over {
            self.hovered = Some(if self.french { "Déplace les éléments de l'écran" } else { "Moves the elements of the HUD" }.to_owned());
        }
        let covered = self.windows.iter().any(|w| inside(w.rect, pen.mouse));
        let order = |p: &Panel| p.drag.is_some();
        for dragged in [false, true] {
            for n in 0..self.panels.len() {
                if order(&self.panels[n]) == dragged {
                    self.draw_panel(pen, n, covered);
                }
            }
        }
        let top = self.windows.iter().rposition(|w| inside(w.rect, pen.mouse));
        let last = self.windows.len().saturating_sub(1);
        for (n, window) in self.windows.iter_mut().enumerate() {
            if let Some(tip) = window.draw(pen, n == last, top == Some(n), self.french) {
                self.hovered = Some(tip);
            }
        }
        self.draw_tip(pen);
    }
    fn draw_panel(&mut self, pen: &mut Pen, n: usize, covered: bool) {
        let asked = self.search.text.clone();
        let panel = &mut self.panels[n];
        if let Some([dx, dy]) = panel.drag {
            panel.at = [(pen.mouse[0] - dx).round(), (pen.mouse[1] - dy).round()];
        }
        let all = listed(panel.cat, &asked, |t| pen.width(t));
        let searched = !asked.trim().is_empty();
        if all.is_empty() && searched {
            return;
        }
        let open = panel.ease.go(f32::from(u8::from(!panel.folded || searched)), pen.now, 150);
        let [x, y] = panel.at;
        let lead = accent();
        pen.rect([x, y, WIDE, TOP], rgba(20, 20, 20, 230));
        pen.rect([x, y, WIDE, 2.0], lead);
        pen.middle(&format!("§l{}", panel.name), [x + WIDE / 2.0, y + 7.0], WHITE, 1.0);
        if open < 0.01 {
            return;
        }
        let whole = all.len() as f32 * ROW;
        let shown = whole.min(TALL);
        panel.scroll = panel.scroll.clamp(0.0, whole - shown);
        let (from, scroll) = (y + TOP, panel.scroll);
        let mut tip = None;
        pen.clip([x - 4.0, from, WIDE + 8.0, (shown * open).floor()], |pen| {
            let c = cfg();
            for (n, feature) in all.iter().enumerate() {
                let row = [x, from + n as f32 * ROW - scroll, WIDE, ROW];
                if row[1] + ROW <= from || row[1] >= from + shown {
                    continue;
                }
                pen.rect(row, rgba(15, 15, 15, 180));
                if c.feature(feature.id) {
                    pen.rect(row, faded(lead, 100.0));
                    pen.rect([x, row[1], 2.0, ROW], lead);
                }
                if !covered && tip.is_none() && pen.over(row) && inside([x, from, WIDE, shown * open], pen.mouse) {
                    pen.rect(row, FAINT);
                    tip = Some(*feature);
                }
                pen.middle(feature.name, [x + WIDE / 2.0, row[1] + 4.0], WHITE, 1.0);
            }
        });
        if whole > shown && !panel.folded {
            let tall = shown / whole * shown;
            pen.rect([x + WIDE - 2.0, from + scroll / (whole - shown) * (shown - tall), 2.0, tall], WHITE);
        }
        if let Some(feature) = tip {
            self.hovered = Some(feature.tip[usize::from(self.french)].to_owned());
        }
    }
    fn draw_tip(&mut self, pen: &mut Pen) {
        let Some(text) = self.hovered.clone().filter(|t| !t.is_empty()) else {
            self.tip = None;
            return;
        };
        let [mx, my] = pen.mouse;
        let since = match &self.tip {
            Some((_, since, at)) if (at[0] - mx).abs() <= 5.0 && (at[1] - my).abs() <= 5.0 => *since,
            _ => pen.now,
        };
        self.tip = Some((text.clone(), since, pen.mouse));
        if pen.now.saturating_sub(since) < 500 {
            return;
        }
        let lines = pen.wrap(&text, 150.0);
        let [sw, sh] = pen.size();
        let wide = lines.iter().map(|l| pen.width(l)).fold(0.0, f32::max) + 12.0;
        let tall = lines.len() as f32 * (HEIGHT + 2.0) + 9.0;
        let x = if mx + 12.0 + wide > sw { mx - wide - 4.0 } else { mx + 12.0 };
        let y = if my + 12.0 + tall > sh { sh - tall - 4.0 } else { my + 12.0 };
        pen.rect([x, y, wide, tall], rgba(10, 10, 10, 240));
        pen.rect([x, y, wide, 1.5], accent());
        for (n, line) in lines.iter().enumerate() {
            pen.text(line, [x + 6.0, y + 6.0 + n as f32 * (HEIGHT + 2.0)], WHITE);
        }
    }

    pub fn press(&mut self, mouse: [f32; 2], button: i32, shift: bool, screen: [f32; 2]) {
        let mouse = mouse.map(|n| n / scale(screen));
        if self.page == Page::Hud {
            return self.editor.press(mouse, button, shift, &mut self.wants);
        }
        if let Some(n) = self.windows.iter().rposition(|w| inside(w.rect, mouse)) {
            self.searching = false;
            let mut window = self.windows.remove(n);
            self.windows.iter_mut().for_each(Window::forget);
            if !window.press(mouse, button, &mut self.wants) {
                self.windows.push(window);
            }
            return;
        }
        self.windows.iter_mut().for_each(Window::forget);
        self.searching = false;
        if let Some(panel) = self.panels.iter_mut().find(|p| inside([p.at[0], p.at[1], WIDE, TOP], mouse)) {
            if button == 0 {
                panel.drag = Some([mouse[0] - panel.at[0], mouse[1] - panel.at[1]]);
            } else if button == 1 {
                panel.folded = !panel.folded;
                self.wants.push(Want::Click(if panel.folded { 0.8 } else { 1.1 }));
                self.settle();
            }
            return;
        }
        let [bar, hud] = self.bar();
        if inside(hud, mouse) {
            if button == 0 {
                self.wants.push(Want::Click(1.0));
                self.page = Page::Hud;
                self.editor = Editor::default();
            }
            return;
        }
        if inside(bar, mouse) {
            self.searching = true;
            if button == 1 {
                self.search = Field::default();
            }
            self.wants.push(Want::Click(1.1));
            return;
        }
        for n in (0..self.panels.len()).rev() {
            let panel = &self.panels[n];
            let searched = !self.search.text.trim().is_empty();
            if panel.folded && !searched {
                continue;
            }
            let from = panel.at[1] + TOP;
            let all = listed(panel.cat, &self.search.text, crate::gui::rough);
            let shown = (all.len() as f32 * ROW).min(TALL);
            if inside([panel.at[0], from, WIDE, shown], mouse) {
                let feature = all.get(((mouse[1] - from + panel.scroll) / ROW) as usize).copied();
                match (feature, button) {
                    (Some(feature), 0) => {
                        let on = change().switch(feature.id);
                        self.wants.push(Want::Click(if on { 1.1 } else { 0.9 }));
                    }
                    (Some(feature), 1) => self.window(feature),
                    _ => {}
                }
                return;
            }
        }
    }
    /// Remembers where the panels are.
    fn settle(&mut self) {
        let mut c = change();
        for p in &self.panels {
            c.panels.insert(p.name.to_owned(), (p.at, p.folded));
        }
        c.dirty = true;
    }
    pub fn release(&mut self) {
        if self.page == Page::Hud {
            return self.editor.release();
        }
        self.windows.iter_mut().for_each(|w| w.hold = None);
        if self.panels.iter_mut().fold(false, |any, p| p.drag.take().is_some() || any) {
            self.settle();
        }
    }
    pub fn wheel(&mut self, up: f32) {
        let mouse = self.mouse;
        if self.page == Page::Hud {
            return self.editor.wheel(mouse, up);
        }
        if let Some(window) = self.windows.iter_mut().rfind(|w| inside(w.rect, mouse)) {
            window.scroll = (window.scroll - up * 30.0).clamp(0.0, window.most);
            return;
        }
        if let Some(panel) = self.panels.iter_mut().rfind(|p| inside([p.at[0], p.at[1], WIDE, TOP + TALL], mouse)) {
            panel.scroll = (panel.scroll - up * 15.0).max(0.0);
        }
    }
    /// A key pressed, by the game's name of it.
    pub fn key(&mut self, key: &str, control: bool, shift: bool, paste: &dyn Fn() -> Option<String>) {
        let name = key.trim_start_matches("key.keyboard.");
        if self.page == Page::Hud {
            if name == "escape" {
                self.page = Page::Menu;
                change().dirty = true;
            } else {
                self.editor.key(name, shift);
            }
            return;
        }
        if self.page != Page::Sim && self.windows.last_mut().is_some_and(|w| w.key(key, control, paste)) {
            return;
        }
        if name == "escape" {
            if let Some(mut window) = self.windows.pop() {
                window.forget();
            } else if self.searching {
                self.searching = false;
            } else {
                self.wants.push(Want::Leave);
            }
            return;
        }
        if name == "f" && control {
            self.searching = !self.searching;
        } else if self.searching {
            self.search.edit(name, control, paste, 40, |_| true);
        }
    }
    pub fn typed(&mut self, c: char) {
        if self.page == Page::Menu && !self.windows.last_mut().is_some_and(|w| w.typed(c)) && self.searching {
            self.search.insert(&c.to_string(), 40, |_| true);
        }
    }
    /// The screen is gone: what was being written is kept.
    pub fn close(&mut self) {
        self.windows.iter_mut().for_each(Window::forget);
        self.release();
        self.windows.clear();
        change().dirty = true;
    }
}

/// The width of a name, near enough to put them in the order they are drawn in.
static WIDTHS: std::sync::Mutex<Option<HashMap<String, f32>>> = std::sync::Mutex::new(None);
/// The widths the game's font gives, learnt once: a press has nothing to draw with.
pub fn learn(width: impl Fn(&str) -> f32) {
    let mut known = WIDTHS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if known.is_none() {
        *known = Some(crate::features().map(|f| (f.name.to_owned(), width(f.name))).collect());
    }
}
pub fn rough(name: &str) -> f32 {
    let known = WIDTHS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    known.as_ref().and_then(|k| k.get(name).copied()).unwrap_or(plain(name).len() as f32 * 6.0)
}