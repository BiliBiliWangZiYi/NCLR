//! `Widget.java` and `Widgets.java`: the settings screen's own controls.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::Instant;

use super::gfx::{Cx, Gfx, alpha, mix, scale};
use super::pages::MobEntry;

pub type Get<T> = Rc<dyn Fn() -> T>;
pub type Set<T> = Rc<dyn Fn(T)>;
pub type Run = Rc<dyn Fn()>;

pub const TEXT: u32 = 0xFFFFFFFF;
pub const TEXT_DIM: u32 = 0xFFA0A0A0;
pub const TEXT_DARK: u32 = 0xFF606060;
pub const ACCENT: u32 = 0xFFC8281E;
pub const CHANGED: u32 = 0xFFE0A33A;
pub const PANEL: u32 = 0xEE222226;
pub const WELL: u32 = 0xFF17171A;
pub const EDGE: u32 = 0xFF0D0D0F;
pub const WELL_RIM: u32 = 0xFF46464E;
pub const FILL: u32 = 0xFFA61F1F;
pub const FILL_RIM: u32 = 0xFFD04545;
pub const DESC: u32 = 0xFFA9A49D;
pub const GOOD: u32 = 0xFF5BBF5B;
pub const WARN: u32 = 0xFFE0A030;
pub const QUIET: u32 = 0xFF808080;

pub const LEFT: i32 = 0;
const RIGHT: i32 = 1;

/// `Keys`: vanilla's key names without `key.keyboard.`, and what is held with them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Key<'a> {
    pub name: &'a str,
    pub ctrl: bool,
    pub shift: bool,
    pub paste: bool,
    pub select_all: bool,
    pub copy: bool,
    pub cut: bool,
}

/// `Widget.Anim`
pub mod anim {
    use super::*;

    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    thread_local! {
        pub static ENABLED: Cell<bool> = const { Cell::new(true) };
    }

    pub fn now() -> f32 {
        START.elapsed().as_secs_f32()
    }
    pub fn approach(value: f32, target: f32, rate: f32) -> f32 {
        if !ENABLED.get() {
            return target;
        }
        if rate <= 0.0 {
            return value;
        }
        let v = value + (target - value) * (1.0 - (-rate).exp());
        if (target - v).abs() < 0.0005 { target } else { v }
    }
    pub fn linear(value: f32, target: f32, dt: f32, seconds: f32) -> f32 {
        if !ENABLED.get() || seconds <= 0.0 {
            return target;
        }
        let d = dt / seconds;
        if value < target { target.min(value + d) } else { target.max(value - d) }
    }
    pub fn ease_out(t: f32) -> f32 {
        1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
    }
}

thread_local! {
    /// The widgets from the root to the one under the mouse (`hoverTop`), by id.
    static HOVER: RefCell<Option<Vec<u64>>> = const { RefCell::new(None) };
    static NEXT: Cell<u64> = const { Cell::new(1) };
    static OPEN: RefCell<Option<OpenList>> = const { RefCell::new(None) };
    pub static SLIDER_SOUNDS: Cell<bool> = const { Cell::new(true) };
    static LAST_TICK: Cell<f32> = const { Cell::new(-1.0) };
}

/// `Widget.hoverTop`
pub fn hover_top(path: Vec<u64>) {
    HOVER.set(Some(path));
}
/// `Widget.stopHoverTracking`
pub fn stop_hover_tracking() {
    HOVER.set(None);
}

fn round(v: f32) -> i32 {
    (v + 0.5).floor() as i32
}

pub struct W {
    pub id: u64,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub visible: bool,
    pub enabled: bool,
    pub tooltip: Vec<String>,
    pub hover: f32,
    pub focused: bool,
    pub kids: Vec<W>,
    pub kind: Kind,
}

pub enum Kind {
    Container,
    Scroll(Scroll),
    Label(String, u32),
    Notice { text: Get<String>, tone: Get<u32>, swatch: Get<i32> },
    Heading(String),
    Button(Button),
    /// `ResetButton`: the words, the click, how many settings.
    Reset(String, Run, usize),
    Play(Play),
    Toggle { get: Get<bool>, set: Set<bool>, knob: f32 },
    Pair,
    Check(Get<bool>, Set<bool>),
    Slider(Slider),
    Segmented(Choice),
    Dropdown(Choice),
    Field(Field),
    Swatch(Get<i32>, Run),
    Row(Row),
    /// `Pages.Offset`: a container that keeps its children where they were set.
    Offset(Vec<[i32; 2]>),
    Category { text: String, open: bool, click: Run },
    Tab { text: String, click: Run, selected: Get<bool>, sel: f32 },
    Card(MobEntry),
    Popup(MobEntry, PopupLook),
}

pub struct Button {
    pub text: String,
    pub click: Run,
    pub accent: bool,
    /// `done` and `doneText`
    pub done: Option<(Get<bool>, String)>,
}

pub struct Play {
    pub toggle: Rc<dyn Fn(&Cx)>,
    pub active: Get<bool>,
    pub playing: Get<bool>,
    pub sounding: Rc<dyn Fn(&Cx) -> bool>,
    pub while_playing: Rc<dyn Fn(&Cx)>,
    pub glow: f32,
}

#[derive(Clone)]
pub struct Choice {
    pub keys: Vec<String>,
    pub labels: Vec<String>,
    pub get: Get<String>,
    pub set: Set<String>,
}

impl Choice {
    fn index(&self) -> usize {
        let now = (self.get)();
        self.keys.iter().position(|k| *k == now).unwrap_or(0)
    }
}

/// Words the mob panel shows.
pub struct PopupLook {
    pub names: [String; 4],
    pub labels: [String; 4],
    pub pad: i32,
    pub gap: i32,
    pub gutter: i32,
    pub head_rule: i32,
    pub fields: i32,
    pub mid_rule: i32,
    pub switches: i32,
    pub foot: i32,
}

struct OpenList {
    id: u64,
    choice: Choice,
    at: [i32; 4],
    list: Option<[i32; 4]>,
}

const ITEM: i32 = 14;

/// `Dropdown.anyOpen`
pub fn any_open() -> bool {
    OPEN.with_borrow(Option::is_some)
}
/// `Dropdown.close`
pub fn close_list() {
    OPEN.set(None);
}
/// `Dropdown.renderOpen`
pub fn render_open(g: &mut Gfx, mx: i32, my: i32) {
    let Some((choice, [x, y, w, h])) = OPEN.with_borrow(|o| o.as_ref().map(|o| (o.choice.clone(), o.at))) else {
        return;
    };
    let lh = choice.keys.len() as i32 * ITEM + 2;
    let lw = choice.labels.iter().map(|l| g.text_width(l) + 14).fold(w, i32::max);
    let lx = x + w - lw;
    let mut ly = y + h + 1;
    if ly + lh > g.height() - 2 {
        ly = (y - lh - 1).max(2);
    }
    OPEN.with_borrow_mut(|o| {
        if let Some(o) = o {
            o.list = Some([lx, ly, lw, lh]);
        }
    });
    g.fill(lx, ly, lx + lw, ly + lh, EDGE);
    g.fill(lx + 1, ly + 1, lx + lw - 1, ly + lh - 1, 0xFF29292E);
    g.fill(lx, ly + lh, lx + lw, ly + lh + 3, 0x50000000);
    let current = choice.index();
    for (i, label) in choice.labels.iter().enumerate() {
        let iy = ly + 1 + i as i32 * ITEM;
        let over = mx >= lx && mx < lx + lw && my >= iy && my < iy + ITEM;
        if i == current {
            g.fill(lx + 1, iy, lx + lw - 1, iy + ITEM, 0xFF33333A);
            g.fill(lx + 1, iy, lx + 3, iy + ITEM, ACCENT);
        }
        if over {
            g.fill(lx + 1, iy, lx + lw - 1, iy + ITEM, 0xFF3A3A42);
        }
        g.text(label, lx + 7, iy + 3, if i == current || over { TEXT } else { 0xFFC9C5BF });
    }
}
/// `Dropdown.clickOpen`
pub fn click_open(cx: &Cx, mx: f64, my: f64) {
    let Some(open) = OPEN.take() else { return };
    let Some([x, y, w, h]) = open.list else { return };
    if mx >= x as f64 && mx < (x + w) as f64 && my >= y as f64 && my < (y + h) as f64 {
        let i = ((my - y as f64 - 1.0) / ITEM as f64) as usize;
        if let Some(key) = open.choice.keys.get(i) {
            cx.click();
            (open.choice.set)(key.clone());
        }
    }
}

#[derive(Default)]
pub struct Scroll {
    local: Vec<[i32; 2]>,
    pub content: i32,
    pub padding: i32,
    scroll: f32,
    target: f32,
    /// Where the bar was taken, and the scroll then.
    drag: Option<(f64, f32)>,
}

pub struct Slider {
    pub get: Get<i32>,
    pub set: Set<i32>,
    pub min: i32,
    pub max: i32,
    pub step: i32,
    pub format: Rc<dyn Fn(i32) -> String>,
    shown: Option<f32>,
    pub dragging: bool,
    value_w: i32,
}

const BTN: i32 = 11;
const GAP: i32 = 3;

impl Slider {
    fn frac(&self, v: i32) -> f32 {
        (v - self.min) as f32 / (self.max - self.min).max(1) as f32
    }
    fn tick(&self, cx: &Cx, v: i32) {
        if !SLIDER_SOUNDS.get() {
            return;
        }
        let (now, last) = (anim::now(), LAST_TICK.get());
        if last >= 0.0 && now - last < 0.04 {
            return;
        }
        LAST_TICK.set(now);
        cx.sound(0.8 + 0.7 * self.frac(v), 0.2);
    }
    fn put(&self, cx: &Cx, v: i32) {
        let v = v.clamp(self.min, self.max);
        if v != (self.get)() {
            (self.set)(v);
            self.tick(cx, v);
        }
    }
    fn track(&self, x: i32, w: i32) -> [i32; 2] {
        [x + BTN + GAP, (w - self.value_w - 4 - (BTN + GAP) * 2).max(20)]
    }
    fn from_mouse(&self, cx: &Cx, x: i32, w: i32, mx: f64) {
        let [tx, tw] = self.track(x, w);
        let f = ((mx - (tx + 2) as f64) / (tw - 4).max(1) as f64).clamp(0.0, 1.0);
        let steps = (f * (self.max - self.min) as f64 / self.step as f64 + 0.5).floor() as i32;
        self.put(cx, self.min + steps * self.step);
    }
}

/// `TextField`, counted in characters.
#[derive(Default)]
pub struct Field {
    pub value: Vec<char>,
    pub hint: String,
    pub most: usize,
    pub change: Option<Set<String>>,
    pub enter: Option<Run>,
    cursor: usize,
    anchor: Option<usize>,
    view: usize,
    dragging: bool,
    blink: f32,
}

impl Field {
    pub fn put(&mut self, value: &str) {
        self.value = value.chars().collect();
        (self.cursor, self.anchor, self.view) = (self.value.len(), None, 0);
    }
    pub fn text(&self) -> String {
        self.value.iter().collect()
    }
    fn part(&self, from: usize, to: usize) -> String {
        self.value[from..to.max(from)].iter().collect()
    }
    fn selection(&self) -> Option<(usize, usize)> {
        let a = self.anchor.filter(|a| *a != self.cursor)?;
        Some((a.min(self.cursor), a.max(self.cursor)))
    }
    fn changed(&self) {
        if let Some(change) = &self.change {
            change(self.text());
        }
    }
    fn index_at(&self, cx: &Cx, x: i32, mx: f64) -> usize {
        let rel = (mx + 0.5).floor() as i32 - (x + 4);
        let mut i = self.view.min(self.value.len());
        while i < self.value.len() {
            let left = cx.text_width(&self.part(self.view, i));
            let right = cx.text_width(&self.part(self.view, i + 1));
            if rel < (left + right) / 2 {
                break;
            }
            i += 1;
        }
        i
    }
    fn move_to(&mut self, to: usize, select: bool) {
        if !select {
            self.anchor = None;
        } else if self.anchor.is_none() {
            self.anchor = Some(self.cursor);
        }
        self.cursor = to.min(self.value.len());
        self.blink = 0.0;
    }
    fn word(&self, from: usize, forward: bool) -> usize {
        let v = &self.value;
        let mut i = from;
        if forward {
            while i < v.len() && v[i] == ' ' {
                i += 1;
            }
            while i < v.len() && v[i] != ' ' {
                i += 1;
            }
        } else {
            while i > 0 && v[i - 1] == ' ' {
                i -= 1;
            }
            while i > 0 && v[i - 1] != ' ' {
                i -= 1;
            }
        }
        i
    }
    fn delete_selection(&mut self) -> bool {
        let Some((a, b)) = self.selection() else { return false };
        self.value.drain(a..b);
        (self.cursor, self.anchor) = (a, None);
        true
    }
    fn insert(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        self.delete_selection();
        let room = self.most.saturating_sub(self.value.len());
        let add: Vec<char> = s.chars().filter(|c| *c >= ' ' && *c != '\u{7f}').take(room).collect();
        let n = add.len();
        self.value.splice(self.cursor..self.cursor, add);
        self.cursor += n;
        self.anchor = None;
        self.changed();
    }
    fn key(&mut self, cx: &Cx, key: Key) -> bool {
        if key.select_all {
            (self.anchor, self.cursor) = (Some(0), self.value.len());
            return true;
        }
        if key.copy || key.cut {
            if let Some((a, b)) = self.selection() {
                let _ = (cx, self.part(a, b));
            }
            return true;
        }
        if key.paste {
            self.insert(&String::new());
            return true;
        }
        match key.name {
            "backspace" => {
                if self.delete_selection() {
                    self.changed();
                } else if self.cursor > 0 {
                    let from = if key.ctrl { self.word(self.cursor, false) } else { self.cursor - 1 };
                    self.value.drain(from..self.cursor);
                    self.cursor = from;
                    self.changed();
                }
            }
            "delete" => {
                if self.delete_selection() {
                    self.changed();
                } else if self.cursor < self.value.len() {
                    let to = if key.ctrl { self.word(self.cursor, true) } else { self.cursor + 1 };
                    self.value.drain(self.cursor..to);
                    self.changed();
                }
            }
            "left" => match self.selection() {
                Some((a, _)) if !key.shift => self.move_to(a, false),
                _ if key.ctrl => self.move_to(self.word(self.cursor, false), key.shift),
                _ => self.move_to(self.cursor.saturating_sub(1), key.shift),
            },
            "right" => match self.selection() {
                Some((_, b)) if !key.shift => self.move_to(b, false),
                _ if key.ctrl => self.move_to(self.word(self.cursor, true), key.shift),
                _ => self.move_to(self.cursor + 1, key.shift),
            },
            "home" => self.move_to(0, key.shift),
            "end" => self.move_to(self.value.len(), key.shift),
            "enter" | "keypad.enter" => {
                if let Some(enter) = &self.enter {
                    enter();
                }
            }
            _ => return false,
        }
        true
    }
}

pub struct Row {
    pub name: String,
    pub desc: String,
    pub is_default: Option<Get<bool>>,
    pub reset: Option<Run>,
    pub icon: Option<String>,
    /// What the panel on the right shows for it (`PreviewSource`).
    pub preview: Option<super::pages::Preview>,
}

impl Row {
    pub fn changed(&self) -> bool {
        self.is_default.as_ref().is_some_and(|d| !d())
    }
}

/// `Widgets.flatButton`
pub fn flat_button(g: &mut Gfx, [x, y, w, h]: [i32; 4], enabled: bool, over: bool, accent: bool) {
    g.fill(x, y, x + w, y + h, EDGE);
    let face = match (enabled, accent, over) {
        (false, ..) => 0xFF2E2E33,
        (_, true, true) => 0xFFBA2727,
        (_, true, false) => FILL,
        (_, false, true) => 0xFF55555D,
        _ => 0xFF45454D,
    };
    g.fill(x + 1, y + 1, x + w - 1, y + h - 1, face);
    g.fill(x + 1, y + 1, x + w - 1, y + 2, if accent { FILL_RIM } else { 0x30FFFFFF });
    g.fill(x + 1, y + h - 2, x + w - 1, y + h - 1, 0x40000000);
}

const ARROW: [&str; 8] =
    ["...###..", "..#...#.", ".###...#", "..#....#", "#......#", "#......#", ".#....#.", "..####.."];

impl W {
    pub fn new(kind: Kind) -> Self {
        let (w, h) = match &kind {
            Kind::Label(..) => (0, 10),
            Kind::Notice { .. } => (0, 26),
            Kind::Heading(_) => (0, 18),
            Kind::Button(_) => (0, 20),
            Kind::Reset(..) => (0, 16),
            Kind::Play(_) => (20, 20),
            Kind::Toggle { .. } => (28, 14),
            Kind::Check(..) => (17, 17),
            Kind::Slider(_) | Kind::Segmented(_) | Kind::Dropdown(_) => (120, 14),
            Kind::Field(_) => (120, 20),
            Kind::Swatch(..) => (100, 20),
            _ => (0, 0),
        };
        let id = NEXT.replace(NEXT.get() + 1);
        W { id, x: 0, y: 0, w, h, visible: true, enabled: true, tooltip: vec![], hover: 0.0, focused: false, kids: vec![], kind }
    }
    pub fn at(mut self, x: i32, y: i32, w: i32, h: i32) -> Self {
        (self.x, self.y, self.w, self.h) = (x, y, w, h);
        self
    }
    pub fn tip(mut self, lines: Vec<String>) -> Self {
        self.tooltip = lines;
        self
    }
    pub fn container() -> Self {
        Self::new(Kind::Container)
    }
    pub fn scroll(padding: i32) -> Self {
        Self::new(Kind::Scroll(Scroll { padding, ..Default::default() }))
    }
    pub fn button(text: String, click: Run) -> Self {
        Self::new(Kind::Button(Button { text, click, accent: false, done: None }))
    }
    pub fn accent(mut self, on: bool) -> Self {
        if let Kind::Button(b) = &mut self.kind {
            b.accent = on;
        }
        self
    }
    pub fn toggle(get: Get<bool>, set: Set<bool>) -> Self {
        Self::new(Kind::Toggle { get, set, knob: -1.0 })
    }
    pub fn slider(min: i32, max: i32, step: i32, format: Rc<dyn Fn(i32) -> String>, get: Get<i32>, set: Set<i32>) -> Self {
        let step = step.max(1);
        Self::new(Kind::Slider(Slider { get, set, min, max, step, format, shown: None, dragging: false, value_w: 30 }))
    }
    pub fn field(hint: String, value: &str, change: Option<Set<String>>) -> Self {
        let mut field = Field { hint, most: 64, change, ..Default::default() };
        field.put(value);
        Self::new(Kind::Field(field))
    }
    /// `Pair`
    pub fn pair(first: W, second: W) -> Self {
        let mut pair = Self::new(Kind::Pair);
        (pair.w, pair.h) = (first.w + 4 + second.w, first.h.max(second.h));
        pair.kids = vec![first, second];
        pair
    }

    fn is_container(&self) -> bool {
        matches!(
            self.kind,
            Kind::Container | Kind::Scroll(_) | Kind::Pair | Kind::Row(_) | Kind::Offset(_) | Kind::Popup(..)
        )
    }
    pub fn add(&mut self, child: W) {
        if let Kind::Scroll(s) = &mut self.kind {
            s.local.push([child.x, child.y]);
            s.content = s.content.max(child.y + child.h + s.padding);
        }
        self.kids.push(child);
    }
    pub fn clear(&mut self) {
        self.kids.clear();
        if let Kind::Scroll(s) = &mut self.kind {
            s.local.clear();
            (s.content, s.scroll, s.target) = (0, 0.0, 0.0);
        }
    }
    /// `ScrollPanel.maxScroll`
    fn max_scroll(&self) -> i32 {
        if let Kind::Scroll(s) = &self.kind { (s.content - self.h).max(0) } else { 0 }
    }
    pub fn scroll_at(&self) -> f32 {
        if let Kind::Scroll(s) = &self.kind { s.scroll } else { 0.0 }
    }
    pub fn scroll_to(&mut self, to: f32) {
        let most = self.max_scroll() as f32;
        if let Kind::Scroll(s) = &mut self.kind {
            s.target = to.min(most).max(0.0);
        }
    }

    pub fn contains(&self, mx: f64, my: f64) -> bool {
        self.visible
            && mx >= self.x as f64
            && my >= self.y as f64
            && mx < (self.x + self.w) as f64
            && my < (self.y + self.h) as f64
    }
    fn hot(&self, mx: i32, my: i32) -> bool {
        self.contains(mx as f64, my as f64)
            && HOVER.with_borrow(|h| h.as_ref().is_none_or(|path| path.contains(&self.id)))
    }
    fn wants_focus(&self) -> bool {
        match self.kind {
            Kind::Field(_) => true,
            Kind::Slider(_) => self.enabled,
            _ => false,
        }
    }

    /// The children as they stand now (`Offset.place`).
    fn place(&mut self) {
        if let Kind::Offset(local) = &self.kind {
            for (kid, [x, y]) in self.kids.iter_mut().zip(local) {
                (kid.x, kid.y) = (self.x + x, self.y + y);
            }
        }
    }

    /// `hovered`: the ids down to the widget under the mouse.
    pub fn hovered(&mut self, mx: f64, my: f64) -> Vec<u64> {
        self.place();
        if !self.contains(mx, my) {
            return Vec::new();
        }
        let mut path = vec![self.id];
        if self.is_container() {
            let row = matches!(self.kind, Kind::Row(_));
            for (i, kid) in self.kids.iter_mut().enumerate().rev() {
                let below = kid.hovered(mx, my);
                if !below.is_empty() {
                    // `Row.hovered`: over its control it answers for itself.
                    if !(row && i == 0 && below.len() == 1) {
                        path.extend(below);
                    }
                    break;
                }
            }
        }
        path
    }
    pub fn find(&mut self, id: u64) -> Option<&mut W> {
        if self.id == id {
            return Some(self);
        }
        self.kids.iter_mut().find_map(|k| k.find(id))
    }

    pub fn render(&mut self, g: &mut Gfx, mx: i32, my: i32, dt: f32) {
        self.place();
        if !self.visible {
            return;
        }
        if matches!(self.kind, Kind::Scroll(_)) {
            return self.render_scroll(g, mx, my, dt);
        }
        if matches!(self.kind, Kind::Row(_)) {
            self.layout_row();
        }
        let over = self.enabled && self.hot(mx, my);
        self.hover = anim::approach(self.hover, if over { 1.0 } else { 0.0 }, dt * 14.0);
        self.draw(g, mx, my, dt);
        for kid in &mut self.kids {
            kid.render(g, mx, my, dt);
        }
    }

    fn render_scroll(&mut self, g: &mut Gfx, mx: i32, my: i32, dt: f32) {
        let (most, inside) = (self.max_scroll(), self.contains(mx as f64, my as f64));
        let (x, y, w, h) = (self.x, self.y, self.w, self.h);
        let Kind::Scroll(s) = &mut self.kind else { return };
        s.target = s.target.min(most as f32).max(0.0);
        s.scroll = anim::approach(s.scroll, s.target, dt * 16.0);
        if (s.scroll - s.target).abs() < 0.3 {
            s.scroll = s.target;
        }
        let (scroll, content) = (s.scroll, s.content);
        for (kid, [lx, ly]) in self.kids.iter_mut().zip(&s.local) {
            (kid.x, kid.y) = (x + lx, y + ly - round(scroll));
        }
        let (mx, my) = if inside { (mx, my) } else { (-1, -1) };
        let kids = &mut self.kids;
        g.scissor(x, y, x + w, y + h, |g| {
            for kid in kids {
                if kid.y + kid.h < y || kid.y > y + h {
                    kid.hover = 0.0;
                } else {
                    kid.render(g, mx, my, dt);
                }
            }
        });
        if most > 0 {
            let thumb = thumb(h, content);
            let at = y + round((h - thumb) as f32 * (scroll / most as f32));
            g.scrollbar(x + w - 6, y, 6, h, at, thumb);
        }
    }

    /// `Row.layout`
    fn layout_row(&mut self) {
        let (x, y, w, h) = (self.x, self.y, self.w, self.h);
        let mut left = 0;
        for (i, kid) in self.kids.iter_mut().enumerate() {
            if i == 0 {
                if kid.w > w / 2 {
                    kid.w = (w / 2).max(60);
                }
                kid.x = x + w - kid.w - 10;
            } else {
                kid.x = left - kid.w - 4;
            }
            kid.y = y + (h - kid.h) / 2;
            left = kid.x;
        }
    }

    fn draw(&mut self, g: &mut Gfx, mx: i32, my: i32, dt: f32) {
        let hot = self.hot(mx, my);
        let (x, y, w, h, hover, enabled, focused) = (self.x, self.y, self.w, self.h, self.hover, self.enabled, self.focused);
        let over = enabled && hot;
        match &mut self.kind {
            Kind::Container | Kind::Scroll(_) | Kind::Offset(_) => {}
            Kind::Label(text, colour) => g.text(text, x, y, *colour),
            Kind::Notice { text, tone, swatch } => {
                g.fill(x, y, x + w, y + h, 0x40000000);
                g.fill(x, y, x + 2, y + h, tone());
                let mut tx = x + 8;
                let colour = swatch();
                if colour >= 0 {
                    g.fill(tx, y + (h - 16) / 2, tx + 16, y + (h + 16) / 2, 0xFF000000);
                    g.fill(tx + 1, y + (h - 16) / 2 + 1, tx + 15, y + (h + 16) / 2 - 1, 0xFF000000 | colour as u32);
                    tx += 22;
                }
                let lines = g.wrap(&text(), x + w - 6 - tx);
                let n = lines.len().min(3) as i32;
                let ty = y + (h - n * 10) / 2 + 1;
                for (i, line) in lines.iter().take(3).enumerate() {
                    g.text(line, tx, ty + i as i32 * 10, if i == 0 { TEXT } else { TEXT_DIM });
                }
            }
            Kind::Heading(text) => {
                g.text(text, x, y + 6, 0xFFC9C5BF);
                g.fill(x + g.text_width(text) + 8, y + 9, x + w, y + 10, 0x30FFFFFF);
            }
            Kind::Button(b) => {
                let done = b.done.as_ref().filter(|d| d.0()).map(|d| &d.1);
                let on = enabled && done.is_none();
                flat_button(g, [x, y, w, h], on, on && hot, b.accent && on);
                let s = done.unwrap_or(&b.text);
                let tx = x + (w - g.text_width(s).min(w - 6)) / 2;
                g.text_clipped(s, tx, y + (h - 7) / 2, w - 6, if on { TEXT } else { TEXT_DIM });
            }
            Kind::Reset(text, _, count) => {
                flat_button(g, [x, y, w, h], enabled, over, false);
                let (ax, ay) = (x + 7, y + (h - 8) / 2);
                let c = match (enabled, over) {
                    (false, _) => TEXT_DARK,
                    (_, true) => 0xFFF2C064,
                    _ => CHANGED,
                };
                for (r, row) in ARROW.iter().enumerate() {
                    for (i, _) in row.bytes().enumerate().filter(|b| b.1 == b'#') {
                        let (px, py) = (ax + i as i32, ay + r as i32);
                        g.fill(px, py, px + 1, py + 1, c);
                    }
                }
                let label = reset_label(text, *count);
                g.text_clipped(&label, ax + 13, y + (h - 7) / 2, w - 27, if enabled { TEXT } else { TEXT_DIM });
            }
            Kind::Play(p) => {
                let on = enabled && (p.active)();
                let plays = on && (p.playing)();
                if plays {
                    (p.while_playing)(&g.cx);
                }
                let sounding = plays && (p.sounding)(&g.cx);
                p.glow = anim::approach(p.glow, if sounding { 1.0 } else { 0.0 }, dt * 10.0);
                let over = on && hot;
                let y = if over { y - 1 } else { y };
                g.button(x, y, w, h, on, over);
                if p.glow > 0.01 {
                    let e = alpha(ACCENT, p.glow);
                    g.fill(x, y, x + w, y + 1, e);
                    g.fill(x, y + h - 1, x + w, y + h, e);
                    g.fill(x, y, x + 1, y + h, e);
                    g.fill(x + w - 1, y, x + w, y + h, e);
                }
                let c = if on { TEXT } else { TEXT_DARK };
                if plays {
                    g.fill(x + 6, y + 6, x + 14, y + 14, c);
                } else {
                    for i in 0..6 {
                        g.fill(x + 7 + i, y + 5 + i, x + 8 + i, y + 15 - i, c);
                    }
                }
            }
            Kind::Toggle { get, knob, .. } => {
                let to = if get() { 1.0 } else { 0.0 };
                if *knob < 0.0 {
                    *knob = to;
                }
                *knob = anim::linear(*knob, to, dt, 0.09);
                g.fill(x, y, x + w, y + h, EDGE);
                g.fill(x + 1, y + 1, x + w - 1, y + h - 1, mix(WELL, FILL, *knob));
                let rim = mix(if over { 0xFF6A6A73 } else { WELL_RIM }, FILL_RIM, *knob);
                g.outline(x + 1, y + 1, x + w - 1, y + h - 1, rim);
                let size = h - 4;
                let kx = x + 2 + round((w - 4 - size) as f32 * *knob);
                let face = if enabled { mix(0xFF8C8882, 0xFFF2F0EC, *knob) } else { 0xFF5A5A5A };
                let dark = scale(face, 0.62) | 0xFF000000;
                g.fill(kx, y + 2, kx + size, y + 2 + size, face);
                g.fill(kx + 1, y + 1 + size, kx + size, y + 2 + size, dark);
                g.fill(kx + size - 1, y + 3, kx + size, y + 2 + size, dark);
            }
            Kind::Pair => {
                let mut left = x;
                for kid in &mut self.kids {
                    (kid.x, kid.y) = (left, y + (h - kid.h) / 2);
                    left += kid.w + 4;
                }
            }
            Kind::Check(get, _) => g.checkbox(x, y, 17, get(), over),
            Kind::Slider(s) => {
                let widest = g.text_width(&(s.format)(s.min)).max(g.text_width(&(s.format)(s.max))) + 2;
                s.value_w = widest.min(w / 2);
                let v = (s.get)();
                let target = s.frac(v);
                let shown = match s.shown {
                    Some(shown) if !s.dragging => anim::approach(shown, target, dt * 16.0),
                    _ => target,
                };
                s.shown = Some(shown);
                let ([tx, tw], cy) = (s.track(x, w), y + h / 2);
                let minus = over && mx < tx - 1;
                let plus = over && mx > tx + tw && mx < tx + tw + GAP + BTN;
                let on_track = over && mx >= tx && mx < tx + tw;
                step_button(g, x, cy - BTN / 2, false, minus, v > s.min);
                step_button(g, tx + tw + GAP, cy - BTN / 2, true, plus, v < s.max);
                g.fill(tx, cy - 3, tx + tw, cy + 3, EDGE);
                g.fill(tx + 1, cy - 2, tx + tw - 1, cy + 2, WELL);
                let hx = tx + round((tw - 4) as f32 * shown);
                g.fill(tx + 1, cy - 2, hx + 2, cy + 2, FILL);
                let face = match enabled {
                    false => 0xFF707070,
                    _ if on_track || s.dragging || focused => 0xFFFFFFFF,
                    _ => 0xFFE8E5E0,
                };
                g.fill(hx - 1, cy - 6, hx + 5, cy + 6, EDGE);
                g.fill(hx, cy - 5, hx + 4, cy + 5, face);
                g.fill(hx + 3, cy - 4, hx + 4, cy + 5, 0xFF9A968F);
                g.fill(hx, cy + 4, hx + 4, cy + 5, 0xFF9A968F);
                g.text_right(&(s.format)(v), x + w, y + (h - 8) / 2 + 1, if enabled { TEXT } else { TEXT_DIM });
            }
            Kind::Segmented(c) => {
                g.fill(x, y, x + w, y + h, EDGE);
                let (now, n) = ((c.get)(), c.keys.len() as i32);
                for (i, (key, label)) in c.keys.iter().zip(&c.labels).enumerate() {
                    let i = i as i32;
                    let x1 = x + 1 + (w - 2) * i / n;
                    let x2 = x + 1 + (w - 2) * (i + 1) / n - i32::from(i < n - 1);
                    let sel = *key == now;
                    let over = over && mx >= x1 && mx < x2;
                    g.fill(x1, y + 1, x2, y + h - 1, if sel { FILL } else if over { 0xFF313137 } else { WELL });
                    if sel {
                        g.fill(x1, y + 1, x2, y + 2, FILL_RIM);
                    }
                    let tx = x1 + ((x2 - x1 - g.text_width(label)) / 2).max(2);
                    let colour = if sel || over { TEXT } else { TEXT_DIM };
                    g.text_clipped(label, tx, y + (h - 8) / 2 + 1, x2 - x1 - 4, colour);
                }
            }
            Kind::Dropdown(c) => {
                let open = OPEN.with_borrow_mut(|o| {
                    o.as_mut().filter(|o| o.id == self.id).map(|o| o.at = [x, y, w, h]).is_some()
                });
                g.fill(x, y, x + w, y + h, EDGE);
                g.fill(x + 1, y + 1, x + w - 1, y + h - 1, WELL);
                let rim = if open { ACCENT } else if over { 0xFF6A6A73 } else { 0xFF38383F };
                g.outline(x + 1, y + 1, x + w - 1, y + h - 1, rim);
                let colour = if enabled { TEXT } else { TEXT_DIM };
                g.text_clipped(&c.labels[c.index()], x + 5, y + (h - 8) / 2 + 1, w - 18, colour);
                let (ax, ay) = (x + w - 10, y + h / 2 - 1);
                for r in 0..3 {
                    let row = if open { 2 - r } else { r };
                    g.fill(ax + r, ay + row, ax + 5 - r, ay + row + 1, if over || open { TEXT } else { TEXT_DIM });
                }
            }
            Kind::Field(f) => {
                g.text_field(x, y, w, h, focused || over);
                let (tx, ty, inner) = (x + 4, y + (h - 8) / 2, w - 8);
                if f.value.is_empty() && !focused {
                    return g.text_clipped(&f.hint, tx, ty, inner, TEXT_DARK);
                }
                f.view = f.view.min(f.cursor);
                while f.view < f.cursor && g.text_width(&f.part(f.view, f.cursor)) > inner - 2 {
                    f.view += 1;
                }
                let shown = g.cx.cut(&f.part(f.view, f.value.len()), inner);
                let end = f.view + shown.chars().count();
                if let Some((a, b)) = f.selection().filter(|_| focused) {
                    let (a, b) = (a.max(f.view), b.min(end));
                    if b > a {
                        let (from, to) = (g.text_width(&f.part(f.view, a)), g.text_width(&f.part(f.view, b)));
                        g.fill(tx + from, ty - 1, tx + to, ty + 9, 0xA03C6EB4);
                    }
                }
                g.text(&shown, tx, ty, if enabled { TEXT } else { TEXT_DIM });
                if focused {
                    f.blink += dt;
                    if (f.blink * 2.5) as i32 % 2 == 0 {
                        let cx = tx + g.text_width(&f.part(f.view, f.cursor.min(end)));
                        g.fill(cx, ty - 1, cx + 1, ty + 9, TEXT);
                    }
                }
            }
            Kind::Swatch(get, _) => {
                flat_button(g, [x, y, w, h], enabled, over, false);
                let rgb = get() as u32 & 0xFF_FFFF;
                let hex = format!("#{rgb:06X}");
                let with_hex = g.text_width(&hex) <= w - 29;
                let right = if with_hex { x + 20 } else { x + w - 4 };
                g.fill(x + 4, y + 4, right, y + h - 4, 0xFF000000);
                g.fill(x + 5, y + 5, right - 1, y + h - 5, 0xFF000000 | rgb);
                g.fill(x + 5, y + 5, right - 1, y + 6, alpha(0xFFFFFFFF, 0.25));
                if with_hex {
                    g.text(&hex, x + 25, y + (h - 8) / 2, if enabled { TEXT } else { TEXT_DIM });
                }
            }
            Kind::Row(r) => {
                if hover > 0.01 {
                    g.fill(x, y, x + w, y + h, alpha(0xFFFFFFFF, 0.07 * hover));
                }
                g.fill(x + 10, y + h - 1, x + w - 10, y + h, 0x1AFFFFFF);
                let mut tx = x + 10;
                if let Some(icon) = &r.icon {
                    g.slot(x + 8, y + (h - 18) / 2);
                    g.item(icon, x + 9, y + (h - 16) / 2);
                    tx += 22;
                }
                let room = self.kids.last().map_or(x + w, |k| k.x) - tx - 8;
                let colour = if r.changed() { CHANGED } else { TEXT };
                if r.desc.is_empty() {
                    g.text_clipped(&r.name, tx, y + (h - 8) / 2, room, colour);
                } else {
                    g.text_clipped(&r.name, tx, y + 10, room, colour);
                    g.text_clipped(&r.desc, tx, y + 22, room, DESC);
                }
            }
            Kind::Category { text, open, .. } => {
                if hover > 0.01 && !*open {
                    g.fill(x, y, x + w, y + h, alpha(0xFFFFFFFF, 0.06 * hover));
                }
                let colour = if *open { TEXT } else { mix(0xFFC9C5BF, TEXT, hover) };
                g.text(text, x + 6, y + (h - 8) / 2 + 1, colour);
                if *open {
                    g.fill(x + 6, y + h - 2, x + 6 + g.text_width(text), y + h - 1, 0x60FFFFFF);
                }
            }
            Kind::Tab { text, selected, sel, .. } => {
                let on = selected();
                *sel = anim::linear(*sel, if on { 1.0 } else { 0.0 }, dt, 0.14);
                if *sel > 0.01 {
                    g.fill(x + 10, y, x + w, y + h, alpha(0xFF34343A, *sel));
                    let bar = round(h as f32 * *sel);
                    g.fill(x + 10, y + (h - bar) / 2, x + 12, y + (h + bar) / 2, ACCENT);
                } else if hover > 0.01 {
                    g.fill(x + 10, y, x + w, y + h, alpha(0xFFFFFFFF, 0.05 * hover));
                }
                let colour = if on { TEXT } else { mix(0xFF9E9A94, TEXT, hover) };
                g.text_clipped(text, x + 17, y + (h - 8) / 2 + 1, w - 20, colour);
            }
            Kind::Card(e) => e.draw_card(g, [x, y, w, h], hover),
            Kind::Popup(e, look) => e.draw_popup(g, [x, y, w, h], look),
        }
    }

    pub fn mouse_clicked(&mut self, cx: &Cx, mx: f64, my: f64, button: i32) -> bool {
        self.place();
        if !self.contains(mx, my) {
            return false;
        }
        let (x, w, id) = (self.x, self.w, self.id);
        let at = [self.x, self.y, self.w, self.h];
        let left = self.enabled && button == LEFT;
        match &mut self.kind {
            Kind::Scroll(s) if button == LEFT && s.content > self.h && mx >= (x + w - 6) as f64 => {
                s.drag = Some((my, s.target));
                return true;
            }
            Kind::Container | Kind::Scroll(_) | Kind::Pair | Kind::Row(_) | Kind::Offset(_) | Kind::Popup(..) => {
                return self.kids.iter_mut().rev().any(|k| k.visible && k.mouse_clicked(cx, mx, my, button));
            }
            Kind::Field(f) if self.enabled => {
                if button == RIGHT {
                    f.put("");
                    f.changed();
                } else {
                    f.cursor = f.index_at(cx, x, mx);
                    f.anchor = Some(f.cursor);
                    (f.dragging, f.blink) = (true, 0.0);
                }
                return true;
            }
            _ if !left => return false,
            Kind::Button(b) => {
                if b.done.as_ref().is_none_or(|d| !d.0()) {
                    cx.click();
                    (b.click)();
                }
            }
            Kind::Reset(_, click, _) | Kind::Swatch(_, click) => {
                cx.click();
                click();
            }
            Kind::Play(p) => {
                if !(p.active)() {
                    return false;
                }
                (p.toggle)(cx);
            }
            Kind::Toggle { get, set, .. } | Kind::Check(get, set) => {
                cx.click();
                set(!get());
            }
            Kind::Slider(s) => {
                let [tx, tw] = s.track(x, w);
                let (from, to) = (tx as f64, (tx + tw) as f64);
                if mx < from - 1.0 {
                    s.put(cx, (s.get)() - s.step);
                } else if mx >= to + 1.0 && mx < to + (GAP + BTN) as f64 {
                    s.put(cx, (s.get)() + s.step);
                } else if mx >= from && mx < to {
                    s.dragging = true;
                    s.from_mouse(cx, x, w, mx);
                }
            }
            Kind::Segmented(c) => {
                let n = c.keys.len();
                let i = ((mx - x as f64 - 1.0) * n as f64 / (w - 2).max(1) as f64).max(0.0) as usize;
                let key = &c.keys[i.min(n - 1)];
                if *key != (c.get)() {
                    cx.click();
                    (c.set)(key.clone());
                }
            }
            Kind::Dropdown(c) => {
                cx.click();
                let choice = c.clone();
                OPEN.with_borrow_mut(|o| {
                    let open = o.as_ref().is_some_and(|o| o.id == id);
                    *o = (!open).then_some(OpenList { id, choice, at, list: None });
                });
            }
            Kind::Category { open, click, .. } => {
                if !*open {
                    cx.click();
                    click();
                }
            }
            Kind::Tab { click, selected, .. } => {
                if !selected() {
                    cx.click();
                    click();
                }
            }
            Kind::Card(e) => {
                cx.click();
                e.open();
            }
            Kind::Label(..) | Kind::Notice { .. } | Kind::Heading(_) => return false,
            Kind::Field(_) => return false,
        }
        true
    }

    pub fn mouse_released(&mut self, cx: &Cx) -> bool {
        let mut any = false;
        match &mut self.kind {
            Kind::Scroll(s) => s.drag = None,
            Kind::Slider(s) if s.dragging => {
                s.dragging = false;
                cx.click();
                return true;
            }
            Kind::Field(f) => {
                if f.anchor == Some(f.cursor) {
                    f.anchor = None;
                }
                return std::mem::take(&mut f.dragging);
            }
            _ => {}
        }
        for kid in self.kids.iter_mut().filter(|k| k.visible) {
            any |= kid.mouse_released(cx);
        }
        any
    }

    pub fn mouse_dragged(&mut self, cx: &Cx, mx: f64, my: f64) -> bool {
        let (x, w, h, most) = (self.x, self.w, self.h, self.max_scroll());
        match &mut self.kind {
            Kind::Scroll(s) => {
                if let Some((from, scroll)) = s.drag {
                    let per_pixel = most as f64 / (h - thumb(h, s.content)).max(1) as f64;
                    s.target = ((scroll as f64 + (my - from) * per_pixel) as f32).min(most as f32).max(0.0);
                    s.scroll = s.target;
                    return true;
                }
            }
            Kind::Slider(s) if s.dragging => {
                s.from_mouse(cx, x, w, mx);
                return true;
            }
            Kind::Field(f) if f.dragging => {
                f.cursor = f.index_at(cx, x, mx);
                return true;
            }
            _ => {}
        }
        self.kids.iter_mut().any(|k| k.visible && k.mouse_dragged(cx, mx, my))
    }

    pub fn mouse_scrolled(&mut self, mx: f64, my: f64, delta: f64) -> bool {
        if !self.contains(mx, my) {
            return false;
        }
        if self.kids.iter_mut().rev().any(|k| k.visible && k.mouse_scrolled(mx, my, delta)) {
            return true;
        }
        let Kind::Scroll(s) = &self.kind else { return false };
        if self.max_scroll() == 0 {
            return false;
        }
        let to = s.target - delta as f32 * 24.0;
        self.scroll_to(to);
        true
    }

    pub fn key_pressed(&mut self, cx: &Cx, key: Key) -> bool {
        match &mut self.kind {
            Kind::Field(f) if self.focused => return f.key(cx, key),
            Kind::Slider(s) if self.focused && matches!(key.name, "left" | "right") => {
                s.put(cx, (s.get)() + if key.name == "left" { -s.step } else { s.step });
                return true;
            }
            _ => {}
        }
        self.kids.iter_mut().any(|k| k.visible && k.key_pressed(cx, key))
    }

    pub fn char_typed(&mut self, c: char) -> bool {
        if let Kind::Field(f) = &mut self.kind {
            if !self.focused || c < ' ' || c == '\u{7f}' {
                return false;
            }
            f.insert(c.encode_utf8(&mut [0; 4]));
            return true;
        }
        self.kids.iter_mut().any(|k| k.visible && k.char_typed(c))
    }

    pub fn blur(&mut self) {
        self.focused = false;
        if let Kind::Field(f) = &mut self.kind {
            (f.anchor, f.dragging) = (None, false);
        }
        self.kids.iter_mut().for_each(W::blur);
    }

    /// Focus for what was clicked, if it takes any.
    pub fn focus_at(&mut self, mx: f64, my: f64) {
        let top = self.hovered(mx, my).last().copied();
        if let Some(over) = top.and_then(|id| self.find(id)).filter(|w| w.wants_focus()) {
            over.focused = true;
        }
    }

    /// Every row in it, in order.
    pub fn rows<'a>(&'a self, out: &mut Vec<&'a W>) {
        if matches!(self.kind, Kind::Row(_)) {
            out.push(self);
        } else {
            self.kids.iter().for_each(|k| k.rows(out));
        }
    }
    pub fn row(&self) -> Option<&Row> {
        if let Kind::Row(r) = &self.kind { Some(r) } else { None }
    }
}

fn thumb(h: i32, content: i32) -> i32 {
    ((h as i64 * h as i64 / content.max(1) as i64) as i32).max(12)
}

/// `ResetButton.label`
pub fn reset_label(text: &str, n: usize) -> String {
    if n > 0 { format!("{text} ({n})") } else { text.to_owned() }
}

fn step_button(g: &mut Gfx, bx: i32, by: i32, plus: bool, over: bool, can: bool) {
    flat_button(g, [bx, by, BTN, BTN], can, over && can, false);
    let (c, cx, cy) = (if can { TEXT } else { TEXT_DARK }, bx + BTN / 2, by + BTN / 2);
    g.fill(cx - 2, cy, cx + 3, cy + 1, c);
    if plus {
        g.fill(cx, cy - 2, cx + 1, cy + 3, c);
    }
}
