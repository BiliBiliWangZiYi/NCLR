//! Numbers. A main setting is a big row: the name, its value large at the right, and a slider under
//! both, as wide as the panel. Every other number is a stepper. In both a click on the value types
//! one (sums work), Shift makes steps small and Ctrl large, and a
//! double click goes back to the default, as the small arrow beside the name does.
//!
//! The range is what the slider covers. Any number past its ends can be typed or stepped to, and
//! the knob waits at the end; only where that means nothing [`Number::hold`] holds them.
//!
//! [`Number::show`] takes the big row for the first few outside of groups, and the stepper
//! elsewhere; `big` and `small` say it outright.
use super::{card, learn, room, theme};
use crate::editor::{icons, status, widgets};
use egui::emath::Numeric;
use egui::{Align2, Id, Key, PointerButton, Rect, Response, Sense, Ui, pos2, vec2};
use std::cell::Cell;
use std::ops::RangeInclusive;
use theme::ROW;

/// As far as any number goes: a thousand million, which whole and broken ones can say exactly.
const MOST: f64 = 1e9;
thread_local! {
    /// Big rows left for this window, and how deep in groups we are.
    static BIG: Cell<(u8, u8)> = const { Cell::new((3, 0)) };
}
/// Runs a window's form; its first three numbers outside of groups are main settings.
pub fn form<R>(add: impl FnOnce() -> R) -> R {
    let old = BIG.replace((3, 0));
    let r = add();
    BIG.set(old);
    r
}
pub(super) fn inside<R>(add: impl FnOnce() -> R) -> R {
    let old = BIG.get();
    BIG.set((old.0, old.1 + 1));
    let r = add();
    BIG.set((BIG.get().0, old.1));
    r
}

type Show<'a> = Box<dyn Fn(f64) -> String + 'a>;
pub struct Number<'a> {
    name: &'a str,
    value: f64,
    put: Box<dyn FnMut(f64) + 'a>,
    range: (f64, f64),
    whole: bool,
    log: bool,
    /// The least and the most that has a meaning.
    ends: (f64, f64),
    unit: &'a str,
    times: f64,
    decimals: Option<usize>,
    step: Option<f64>,
    default: Option<f64>,
    show: Option<Show<'a>>,
}
impl<'a> Number<'a> {
    pub fn new<N: Numeric>(value: &'a mut N, range: RangeInclusive<N>, name: &'a str) -> Self {
        let range = (range.start().to_f64(), range.end().to_f64());
        // Below 0 a size means nothing; some numbers are divided by.
        let least = if range.0 < 0.0 { range.0.min(-MOST) } else if N::INTEGRAL { range.0 } else { range.0.min(0.01) };
        Self { name, value: value.to_f64(), put: Box::new(move |v| *value = N::from_f64(v)), range, whole: N::INTEGRAL, log: false, ends: (least, range.1.max(MOST)), unit: "", times: 1.0, decimals: None, step: None, default: None, show: None }
    }
    /// The slider gives small numbers more room.
    pub fn log(mut self) -> Self {
        self.log = true;
        self
    }
    /// Nothing past the ends of the slider has a meaning: a share, a time of day.
    pub fn hold(mut self) -> Self {
        self.ends = self.range;
        self
    }
    pub fn least(mut self, v: f64) -> Self {
        self.ends.0 = v;
        self
    }
    /// More than this changes nothing any more.
    pub fn most(mut self, v: f64) -> Self {
        self.ends.1 = v;
        self
    }
    /// The unit as it is read: one block, two blocks.
    fn word(&self) -> &'a str {
        if self.unit == "blocks" && self.value == 1.0 { "block" } else { self.unit }
    }
    pub fn unit(mut self, unit: &'a str) -> Self {
        self.unit = unit;
        self
    }
    /// 0 to 1 as 0 to 100 %.
    pub fn percent(mut self) -> Self {
        (self.times, self.unit, self.decimals) = (100.0, "%", Some(0));
        self
    }
    pub fn decimals(mut self, n: usize) -> Self {
        self.decimals = Some(n);
        self
    }
    pub fn step(mut self, step: f64) -> Self {
        self.step = Some(step);
        self
    }
    /// Tools have theirs from [`super::learn`]. Without any the value it had when it was first seen
    /// counts for the double click.
    pub fn default(mut self, v: f64) -> Self {
        self.default = Some(v);
        self
    }
    /// How a value reads, where a number says too little (a time of day).
    pub fn shown(mut self, f: impl Fn(f64) -> String + 'a) -> Self {
        self.show = Some(Box::new(f));
        self
    }
    fn span(&self) -> f64 {
        (self.range.1 - self.range.0) * self.times
    }
    fn places(&self) -> usize {
        self.decimals.unwrap_or(if self.whole { 0 } else if self.span() > 300.0 { 0 } else if self.span() > 2.0 { 1 } else { 2 })
    }
    fn by(&self) -> f64 {
        self.step.unwrap_or_else(|| {
            let least = 0.1f64.powi(self.places() as i32);
            if self.whole { 1.0 } else if self.places() == 0 { 1.0 / self.times } else { least * if self.span() > 20.0 { 5.0 } else if self.places() == 2 { 5.0 } else { 1.0 } / self.times }
        })
    }
    fn text(&self, v: f64) -> String {
        if let Some(f) = &self.show {
            return f(v);
        }
        let v = v * self.times;
        if self.places() == 0 || v.abs() >= 1000.0 {
            let n = v.round();
            return if n < 0.0 { format!("\u{2212}{}", status::grouped(-n as u64)) } else { status::grouped(n as u64) };
        }
        let s = format!("{:.*}", self.places(), v.abs());
        if v < 0.0 && s.trim_matches(['0', '.']) != "" { format!("\u{2212}{s}") } else { s }
    }
    /// What is typed first: the exact number.
    fn exact(&self) -> String {
        let v = (self.value * self.times * 1e4).round() / 1e4;
        format!("{v}")
    }
    /// Only a value the control would show differently counts as a change.
    fn change(&mut self, r: &mut Response, v: f64) {
        let mut v = if v.is_nan() { return } else { v.clamp(self.ends.0, self.ends.1) };
        if self.whole {
            v = v.round();
        }
        if v.is_finite() && v != self.value {
            self.value = v;
            (self.put)(v);
            r.mark_changed();
        }
    }
    fn stepped(&self, steps: f64, m: egui::Modifiers) -> f64 {
        let one = self.by();
        let one = if m.command || m.ctrl { one * 10.0 } else if m.shift { if self.whole { 1.0 } else { one / 10.0 } } else { one };
        if self.log && !self.whole && self.value > 0.0 && self.step.is_none() {
            return self.value * 1.1f64.powf(steps * if m.command { 5.0 } else if m.shift { 0.2 } else { 1.0 });
        }
        if self.log && self.value.abs() >= 50.0 && !m.shift {
            // Tens at tens, thousands at thousands.
            let size = 10f64.powf(self.value.abs().log10().floor() - 1.0);
            return ((self.value / size).round() + steps * if m.command { 10.0 } else { 1.0 }) * size;
        }
        // Steps go along whole steps, so 0.37 goes to 0.4 and not 0.42.
        if m.shift { self.value + steps * one } else { ((self.value / one + steps * 1.0).round()) * one }
    }
    fn part(&self, v: f64) -> f32 {
        let (a, z) = self.range;
        if self.log {
            let least = self.smallest();
            let f = |v: f64| (v.max(least) / least).ln();
            return if v <= a { 0.0 } else { (f(v) / f(z)).clamp(0.0, 1.0) as f32 };
        }
        ((v - a) / (z - a)).clamp(0.0, 1.0) as f32
    }
    fn smallest(&self) -> f64 {
        if self.range.0 > 0.0 { self.range.0 } else { (self.range.1 / 1000.0).max(if self.whole { 0.5 } else { 0.01 }) }
    }
    fn at(&self, part: f32) -> f64 {
        let (a, z) = self.range;
        let part = f64::from(part.clamp(0.0, 1.0));
        let v = if self.log && part <= 0.0 { a } else if self.log { self.smallest() * (z / self.smallest()).powf(part) } else { a + (z - a) * part };
        let one = if self.log { return if self.whole { v.round() } else { v } } else { self.by().min((z - a) / 40.0) };
        let one = if self.whole { one.max(1.0) } else { one };
        (v / one).round() * one
    }

    /// The big row or the stepper, by where it stands.
    pub fn show(self, ui: &mut Ui) -> Response {
        let (left, deep) = BIG.get();
        let side = ui.layout().is_horizontal();
        if deep == 0 && left > 0 && !side && self.span().is_finite() && self.span() < 1e8 {
            BIG.set((left - 1, deep));
            return self.big(ui);
        }
        self.small(ui)
    }
    pub fn big(mut self, ui: &mut Ui) -> Response {
        let t = theme::now();
        let wide = room(ui);
        let (rect, _) = ui.allocate_exact_size(vec2(wide, 41.0), Sense::hover());
        let id = ui.scope_id().with(("number", self.name));
        let (default, back) = self.known(ui, id);
        let head = Rect::from_min_size(rect.min, vec2(wide, 21.0));
        let mut r = ui.interact(rect, id, Sense::hover());
        super::glossary::note(ui, rect, self.name);
        // The value.
        let unit = ui.painter().layout_no_wrap(self.word().to_owned(), theme::body(theme::SMALL), t.weak);
        let gap = if self.unit.is_empty() { 0.0 } else { unit.size().x + 3.0 };
        let value = ui.painter().layout_no_wrap(self.text(self.value), theme::bold(theme::LARGE), t.text);
        let hot = Rect::from_min_max(pos2(head.right() - (value.size().x + gap).max(44.0) - 6.0, head.top()), pos2(head.right() + 4.0, head.bottom()));
        self.typed(ui, id, hot, default, &mut r, |ui, r, me| {
            let base = head.bottom() - 4.0;
            let ink = if r.hovered() { egui::Color32::WHITE } else { t.text };
            ui.painter().text(pos2(head.right(), base + 1.0), Align2::RIGHT_BOTTOM, me.word(), theme::body(theme::SMALL), t.weak);
            ui.painter().text(pos2(head.right() - gap, base + 3.0), Align2::RIGHT_BOTTOM, me.text(me.value), theme::bold(theme::LARGE), ink);
        });
        let names = ui.painter().with_clip_rect(Rect::from_min_max(head.min, pos2(hot.left() - 2.0, head.bottom())).intersect(ui.clip_rect()));
        let name = names.text(pos2(head.left(), head.bottom() - 3.0), Align2::LEFT_BOTTOM, self.name, theme::body(theme::BODY), t.text);
        if back && learn::arrow(ui, id, learn::beside(name, hot.left()), name, &self.says(default)) {
            self.change(&mut r, default);
        }
        // The slider.
        let way = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 20.0), rect.max);
        let s = ui.interact(way, id.with("slider"), Sense::click_and_drag());
        self.slide(ui, &s, way, default, &mut r);
        self.arrows(ui, &s, &mut r);
        self.track(ui, &s, way, default);
        self.finish(ui, r)
    }
    fn track(&self, ui: &Ui, s: &Response, way: Rect, default: f64) {
        let t = theme::now();
        let p = ui.painter();
        let y = way.top() + 10.0;
        let line = |a: f32, b: f32| Rect::from_min_max(pos2(a, y - 2.0), pos2(b, y + 2.0));
        let x = |v: f64| way.left() + self.part(v) * way.width();
        p.rect_filled(line(way.left(), way.right()), 2.0, t.track);
        // From nothing, where that lies within.
        let from = if self.range.0 < 0.0 && self.range.1 > 0.0 { x(0.0) } else { way.left() };
        let to = x(self.value);
        p.rect_filled(line(from.min(to), from.max(to)), 2.0, t.accent);
        if (x(default) - to).abs() > 8.0 {
            p.rect_filled(Rect::from_min_size(pos2(x(default) - 1.0, y + 5.0), vec2(2.0, 4.0)), 1.0, t.weak);
        }
        let live = ui.ctx().animate_bool_responsive(s.id, s.hovered() || s.dragged() || s.has_focus());
        let at = pos2(to.clamp(way.left() + 7.0, way.right() - 7.0), y);
        if live > 0.0 {
            p.circle_filled(at, 7.0 + 4.0 * live, t.field);
        }
        p.circle_filled(at + vec2(0.0, 1.0), 7.5, egui::Color32::from_black_alpha(70));
        p.circle_filled(at, 7.0, egui::Color32::WHITE);
    }
    fn slide(&mut self, ui: &Ui, s: &Response, way: Rect, default: f64, r: &mut Response) {
        if s.double_clicked() {
            return self.change(r, default);
        }
        let Some(at) = s.interact_pointer_pos().filter(|_| s.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down())) else { return };
        // A second press in place is on the way to a double click.
        if ui.input(|i| i.pointer.button_double_clicked(PointerButton::Primary)) {
            return;
        }
        let fine = ui.input(|i| i.modifiers.shift);
        let key = s.id.with("fine");
        if fine {
            // A tenth of the way, from where Shift went down.
            let (x, v) = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(key, || (at.x, self.value)));
            let v = v + f64::from((at.x - x) / way.width()) * (self.range.1 - self.range.0) * 0.1;
            return self.change(r, v);
        }
        ui.data_mut(|d| d.remove_temp::<(f32, f64)>(key));
        let v = self.at((at.x - way.left()) / way.width());
        self.change(r, v);
    }
    fn arrows(&mut self, ui: &Ui, s: &Response, r: &mut Response) {
        if !s.has_focus() {
            return;
        }
        ui.memory_mut(|m| m.set_focus_lock_filter(s.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
        let (n, m) = ui.input(|i| (i.num_presses(Key::ArrowRight) as f64 - i.num_presses(Key::ArrowLeft) as f64, i.modifiers));
        if n != 0.0 {
            let v = self.stepped(n, m);
            self.change(r, v);
        }
    }
    /// The value as text that turns into a field when it is clicked. `paint` draws the text.
    fn typed(&mut self, ui: &mut Ui, id: Id, rect: Rect, default: f64, r: &mut Response, paint: impl FnOnce(&mut Ui, &Response, &Self)) {
        #[derive(Clone, Default)]
        struct Typing {
            text: String,
            since: f64,
        }
        let key = id.with("typing");
        let now = ui.input(|i| i.time);
        let Some(mut t) = ui.data(|d| d.get_temp::<Typing>(key)) else {
            let v = ui.interact(rect, id.with("value"), Sense::click());
            v.widget_info(|| egui::WidgetInfo::text_edit(true, "", self.text(self.value), self.name));
            if v.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
            }
            if v.double_clicked() {
                self.change(r, default);
            } else if v.clicked() || v.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                ui.data_mut(|d| d.insert_temp(key, Typing { text: self.exact(), since: now }));
                ui.memory_mut(|m| m.request_focus(key));
                // All of it is chosen: typing replaces it.
                let mut state = egui::text_edit::TextEditState::default();
                let end = egui::text::CCursor::new(self.exact().chars().count());
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
                state.store(ui.ctx(), key);
            }
            paint(ui, &v, self);
            return;
        };
        let c = theme::now();
        let wide = rect.width().max(74.0);
        let field = Rect::from_min_max(pos2(rect.right() - wide, rect.center().y - ROW / 2.0), pos2(rect.right(), rect.center().y + ROW / 2.0));
        ui.painter().rect(field, 4.0, c.deep, egui::Stroke::new(1.0, c.accent), egui::StrokeKind::Inside);
        let e = ui.put(field.shrink2(vec2(6.0, 0.0)), egui::TextEdit::singleline(&mut t.text).id(key).frame(egui::Frame::NONE).align(Align2::RIGHT_CENTER).font(theme::bold(theme::BODY)));
        let (enter, escape, twice) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape), i.pointer.button_double_clicked(PointerButton::Primary)));
        if twice && now - t.since < 0.5 {
            self.change(r, default);
        } else if escape {
        } else if e.lost_focus() || enter || !e.has_focus() && now - t.since > 0.2 {
            // The unit may be typed along.
            if let Some(v) = widgets::calculate(t.text.trim().trim_end_matches(self.unit)) {
                self.change(r, v / self.times);
            }
        } else {
            ui.data_mut(|d| d.insert_temp(key, t));
            return;
        }
        ui.memory_mut(|m| m.surrender_focus(key));
        ui.data_mut(|d| d.remove_temp::<Typing>(key));
    }
    /// Its default: the one given, the tool's, or the value it had when it was first seen; and
    /// whether it is a real one the value differs from.
    fn known(&self, ui: &Ui, id: Id) -> (f64, bool) {
        if let Some(d) = self.default {
            return (d, d != self.value);
        }
        match learn::default(self.name, || learn::Says::Numbers(vec![self.value])) {
            Some(learn::Says::Numbers(d)) if d.len() == 1 => (d[0], true),
            _ if learn::knows() || learn::learns() => (self.value, false),
            _ => (ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id.with("default"), || self.value)), false),
        }
    }
    /// With its unit.
    fn says(&self, v: f64) -> String {
        match self.unit {
            "" => self.text(v),
            u if u.chars().count() < 3 => self.text(v) + u,
            u => format!("{} {u}", self.text(v)),
        }
    }
    fn finish(self, ui: &Ui, mut r: Response) -> Response {
        r.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), self.value, self.name));
        card::name(ui.ctx(), r.id, self.name);
        // Asked as one thing: the whole row explains itself.
        r.flags.set(egui::response::Flags::HOVERED, r.contains_pointer());
        r
    }
    /// `- 3 +` at the right of a row.
    pub fn small(mut self, ui: &mut Ui) -> Response {
        let (id, name) = (ui.scope_id().with(("number", self.name)), self.name);
        let (default, back) = self.known(ui, id);
        let side = ui.layout().is_horizontal();
        let row = super::row(ui, name, |ui| {
            let wide = if ui.layout().is_horizontal() && ui.available_width() > 400.0 { 104.0 } else { room(ui).clamp(64.0, 160.0) };
            self.stepper(ui, id, wide, default)
        });
        let mut r = row.inner;
        if back && !side && learn::arrow(ui, id, learn::beside(row.response.rect, r.rect.left()), row.response.rect, &self.says(default)) {
            self.change(&mut r, default);
        }
        r = self.finish(ui, r);
        r |= row.response;
        super::glossary::note(ui, r.rect, name);
        r
    }
    /// The stepper alone, `wide` points.
    pub fn bare(mut self, ui: &mut Ui, id: Id, wide: f32) -> Response {
        // In lists many have the same name: a default is only what is given.
        let default = self.default.unwrap_or_else(|| ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id.with("default"), || self.value)));
        let r = self.stepper(ui, id, wide, default);
        self.finish(ui, r)
    }
    fn stepper(&mut self, ui: &mut Ui, id: Id, wide: f32, default: f64) -> Response {
        let t = theme::now();
        let (rect, mut r) = {
            let (_, rect) = ui.allocate_space(vec2(wide, ROW));
            (rect, ui.interact(rect, id, Sense::hover()))
        };
        ui.painter().rect_filled(rect, 4.0, t.field);
        let side = if wide < 84.0 { 18.0 } else { 25.0 };
        for (up, x) in [(false, rect.left()), (true, rect.right() - side)] {
            let part = Rect::from_min_size(pos2(x, rect.top()), vec2(side, ROW));
            let b = ui.interact(part, id.with(up), Sense::click_and_drag());
            b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), if up { "More" } else { "Less" }));
            let n = self.held(ui, &b);
            if n != 0 {
                let v = self.stepped(if up { f64::from(n) } else { -f64::from(n) }, ui.input(|i| i.modifiers));
                self.change(&mut r, v);
            }
            let ends = if up { self.value >= self.ends.1 } else { self.value <= self.ends.0 };
            if (b.hovered() || b.has_focus()) && !ends {
                ui.painter().rect_filled(part, 4.0, if b.is_pointer_button_down_on() { t.press } else { t.hover });
            }
            let ink = if ends { t.weak.gamma_multiply(0.45) } else if b.hovered() { t.text } else { t.weak };
            icons::draw(ui.painter(), Rect::from_center_size(part.center(), vec2(12.0, 12.0)), if up { "add" } else { "remove" }, "", ink);
        }
        let middle = Rect::from_min_max(pos2(rect.left() + side, rect.top()), pos2(rect.right() - side, rect.bottom()));
        self.typed(ui, id, middle, default, &mut r, |ui, v, me| {
            let unit = if me.unit.is_empty() { String::new() } else if me.unit.chars().count() < 3 { me.unit.to_owned() } else { format!(" {}", me.word()) };
            let mut text = me.text(me.value) + &unit;
            let font = theme::bold(theme::BODY);
            // A long number loses its unit before anything is cut.
            if ui.painter().layout_no_wrap(text.clone(), font.clone(), t.text).size().x > middle.width() {
                text = me.text(me.value);
            }
            let ink = if v.hovered() { egui::Color32::WHITE } else { t.text };
            ui.painter().with_clip_rect(middle.intersect(ui.clip_rect())).text(middle.center(), Align2::CENTER_CENTER, text, font, ink);
        });
        r
    }
    /// Steps of a button that is held: one at once, then ever faster.
    fn held(&self, ui: &Ui, b: &Response) -> i32 {
        let key = b.id.with("held");
        if b.clicked() && !b.is_pointer_button_down_on() && ui.data(|d| d.get_temp::<(f64, i32)>(key)).is_none() {
            return 1; // By the keyboard, or down and up in one frame.
        }
        if !b.is_pointer_button_down_on() || !ui.input(|i| i.pointer.primary_down()) {
            ui.data_mut(|d| d.remove_temp::<(f64, i32)>(key));
            return 0;
        }
        let now = ui.input(|i| i.time);
        ui.data_mut(|d| {
            let (since, done) = d.get_temp_mut_or_insert_with(key, || (now, 0));
            let due = repeats(now - *since);
            due - std::mem::replace(done, due)
        })
    }
}
/// How many steps a button held for so many seconds has made.
fn repeats(held: f64) -> i32 {
    let t = held - 0.4;
    if t < 0.0 { 1 } else { 2 + (t * 8.0 + t * t * 12.0) as i32 }
}

/// Plain number fields side by side, as for x, y and z; true when one changed.
pub fn numbers<N: Numeric>(ui: &mut Ui, text: &str, all: &mut [N], range: RangeInclusive<N>, step: f64) -> bool {
    numbers_from(ui, text, all, range, step, None)
}
/// [`numbers`] that say what they are at first, where no tool knows it.
pub fn numbers_from<N: Numeric>(ui: &mut Ui, text: &str, all: &mut [N], range: RangeInclusive<N>, step: f64, first: Option<f64>) -> bool {
    if let [one] = all {
        let mut n = Number::new(one, range, text).step(if N::INTEGRAL { 1.0 } else { step });
        n.default = first;
        return n.small(ui).changed();
    }
    let now: Vec<f64> = all.iter().map(|v| v.to_f64()).collect();
    let back = match first {
        Some(f) => now.iter().any(|v| *v != f).then(|| vec![f; now.len()]),
        None => match learn::default(text, || learn::Says::Numbers(now.clone())) {
            Some(learn::Says::Numbers(d)) if d.len() == now.len() => Some(d),
            _ => None,
        },
    };
    let id = ui.scope_id().with(("numbers", text));
    let top = ui.cursor().min;
    let names = ["x", "y", "z", "w"];
    let mut did = false;
    let mut fields = |ui: &mut Ui| {
        let n = all.len() as f32;
        let gap = 4.0;
        let wide = ((room(ui).min(300.0) - gap * (n - 1.0)) / n).max(34.0).floor();
        ui.spacing_mut().item_spacing.x = gap;
        for (i, v) in all.iter_mut().enumerate() {
            let mut n = Number::new(v, range.clone(), names.get(i).copied().unwrap_or("")).step(if N::INTEGRAL { 1.0 } else { step });
            n.default = back.as_ref().map(|b| b[i]);
            did |= n.field(ui, id.with(i), wide).changed();
        }
    };
    if ui.layout().is_horizontal() {
        ui.label(text);
        fields(ui);
    } else {
        // Long places are read whole: they get a line of their own under the name.
        let letters = now.iter().map(|v| if N::INTEGRAL { format!("{v:.0}").len() } else { format!("{v:.1}").len() }).max().unwrap_or(0);
        let tight = super::control(room(ui)) / now.len() as f32 - 4.0 < letters as f32 * 7.0 + 18.0 && letters > 4;
        let row = if tight {
            let first = super::wide_row(ui, text, |ui| ui.cursor().left());
            ui.horizontal(&mut fields);
            first
        } else {
            super::wide_row(ui, text, |ui| { let left = ui.cursor().left(); fields(ui); left })
        };
        if let Some(b) = &back {
            let to = b.iter().map(|v| Number::new(&mut v.clone(), -1.0..=1.0, "").exact()).collect::<Vec<_>>();
            let to = if to.iter().all(|t| *t == to[0]) { to[0].clone() } else { to.join(", ") };
            if learn::arrow(ui, id, learn::beside(row.response.rect, row.inner), row.response.rect, &to) {
                all.iter_mut().zip(b).for_each(|(v, b)| *v = N::from_f64(*b));
                did = true;
            }
        }
    }
    if !ui.layout().is_horizontal() {
        super::glossary::note(ui, Rect::from_min_max(top, pos2(top.x + room(ui), ui.min_rect().bottom())), text);
    }
    did
}
/// A number in the room beside its axis: without gaps and smaller when it is long, and cut with
/// dots when even that is too wide. Typing shows it whole.
fn fitted(p: &egui::Painter, mut text: String, room: f32, color: egui::Color32) -> std::sync::Arc<egui::Galley> {
    let lay = |text: &str, size: f32| p.layout_no_wrap(text.to_owned(), theme::body(size), color);
    let whole = lay(&text, theme::BODY);
    if whole.size().x <= room {
        return whole;
    }
    text.retain(|c| !c.is_whitespace());
    let least = 9.0;
    let mut size = theme::BODY;
    while size >= least {
        let g = lay(&text, size);
        if g.size().x <= room {
            return g;
        }
        size -= 0.5;
    }
    loop {
        let g = lay(&format!("{text}\u{2026}"), least);
        if g.size().x <= room || text.pop().is_none() {
            return g;
        }
    }
}
/// One plain field for a number, its axis small at the left.
pub fn field<N: Numeric>(ui: &mut Ui, id: Id, wide: f32, axis: &str, value: &mut N, range: RangeInclusive<N>, step: f64) -> Response {
    Number::new(value, range, axis).step(if N::INTEGRAL { 1.0 } else { step }).field(ui, id, wide)
}
impl Number<'_> {
    fn field(mut self, ui: &mut Ui, id: Id, wide: f32) -> Response {
        let t = theme::now();
        let (_, rect) = ui.allocate_space(vec2(wide, ROW));
        let mut r = ui.interact(rect, id, Sense::hover());
        let default = self.default.unwrap_or_else(|| ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id.with("default"), || self.value)));
        ui.painter().rect_filled(rect, 4.0, t.deep);
        self.typed(ui, id, rect, default, &mut r, |ui, v, me| {
            if v.hovered() || v.has_focus() {
                ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(1.0, t.track), egui::StrokeKind::Inside);
            }
            let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            let mut room = rect.width() - 12.0;
            if !me.name.is_empty() {
                room -= p.text(rect.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, me.name, theme::body(theme::SMALL), t.weak).width() + 3.0;
            }
            let text = fitted(&p, me.text(me.value), room, t.text);
            p.galley(pos2(rect.right() - 6.0 - text.size().x, rect.center().y - text.size().y / 2.0), text, t.text);
        });
        self.finish(ui, r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::form::testing::Hand;

    #[test]
    fn long_numbers_leave_room_for_their_axis() {
        let mut h = Hand::new();
        h.frame(|ui| {
            for room in [20.0, 40.0, 47.0, 90.0] {
                for text in ["7", "-985", "-30 000 000", "-29 999 999.5"] {
                    let g = fitted(ui.painter(), text.into(), room, egui::Color32::WHITE);
                    assert!(g.size().x <= room, "{text} in {room}");
                    assert!(room < 90.0 || !g.text().contains('\u{2026}'), "{text} was cut");
                    println!("{text} in {room}: {} {}", g.text(), g.size().x);
                }
            }
        });
    }
    #[test]
    fn a_held_button_speeds_up() {
        assert_eq!((repeats(0.0), repeats(0.3), repeats(0.41)), (1, 1, 2));
        assert!(repeats(1.4) - repeats(0.9) > repeats(0.9) - repeats(0.4) && repeats(2.4) > 60);
    }
    #[test]
    fn the_slider_drags_and_a_double_click_goes_back() {
        let mut v = 12;
        let mut h = Hand::new();
        let mut show = |h: &mut Hand| { h.frame(|ui| _ = Number::new(&mut v, 0..=100, "Size").default(12.0).big(ui)); v };
        show(&mut h);
        // The slider lies in the lower part of the row, 240 wide from 10.
        h.down(130.0, 41.0);
        assert_eq!(show(&mut h), 50);
        h.to(190.0, 41.0);
        assert_eq!(show(&mut h), 75);
        h.to(900.0, 41.0);
        assert_eq!(show(&mut h), 100);
        h.up(900.0, 41.0);
        show(&mut h);
        h.wait(1.0);
        for _ in 0..2 {
            h.down(70.0, 41.0);
            show(&mut h);
            h.up(70.0, 41.0);
            show(&mut h);
        }
        assert_eq!(show(&mut h), 12);
    }
    #[test]
    fn a_number_goes_past_its_slider_and_the_arrow_brings_it_back() {
        let mut v = 90.0f32;
        let mut h = Hand::new();
        let mut show = |h: &mut Hand| { h.frame(|ui| _ = Number::new(&mut v, 0.5..=100.0, "Size").default(12.0).big(ui)); v };
        show(&mut h);
        for (text, is) in [("5000", 5000.0), ("0.02", 0.02), ("-3", 0.01), ("1e99", 0.01), ("7*1000000*1000000", 1e9)] {
            h.wait(1.0);
            h.click(243.0, 20.0, &mut show);
            h.text(text);
            show(&mut h);
            h.key(Key::Enter);
            show(&mut h);
            assert_eq!(show(&mut h), is, "{text}");
        }
        // Right of "Size".
        h.wait(1.0);
        h.click(50.0, 24.0, &mut show);
        assert_eq!(show(&mut h), 12.0);
        assert!(!h.texts().contains("Reset"));
    }
    #[test]
    fn a_value_is_typed_as_a_sum_and_escape_leaves_it() {
        let mut v = 12.0f32;
        let mut h = Hand::new();
        let mut show = |h: &mut Hand| { h.frame(|ui| _ = Number::new(&mut v, 0.0..=100.0, "Size").big(ui)); v };
        show(&mut h);
        h.click(240.0, 20.0, &mut show);
        h.text("3*8+1");
        show(&mut h);
        h.key(Key::Enter);
        assert_eq!(show(&mut h), 25.0);
        show(&mut h);
        h.wait(1.0);
        h.click(240.0, 20.0, &mut show);
        h.text("99");
        show(&mut h);
        h.key(Key::Escape);
        show(&mut h);
        assert_eq!(show(&mut h), 25.0);
    }
    #[test]
    fn scrolling_changes_nothing() {
        let mut v = 5;
        let mut h = Hand::new();
        let mut show = |h: &mut Hand| { h.frame(|ui| _ = Number::new(&mut v, 0..=100, "Size").big(ui)); v };
        h.to(130.0, 30.0);
        show(&mut h);
        for by in [1.0, -3.0] {
            h.wheel(by);
            assert_eq!(show(&mut h), 5);
        }
    }
    #[test]
    fn a_stepper_steps_holds_and_stops_at_its_end() {
        let mut v = 3;
        let mut h = Hand::new();
        let mut show = |h: &mut Hand| { h.frame(|ui| _ = Number::new(&mut v, 1..=8, "Detail").hold().small(ui)); v };
        show(&mut h);
        // At the right of a row 240 wide: "+" is its last 25 points.
        h.down(240.0, 22.0);
        assert_eq!(show(&mut h), 4);
        h.wait(0.2);
        assert_eq!(show(&mut h), 4);
        h.wait(3.0);
        assert_eq!(show(&mut h), 8);
    }
    #[test]
    fn numbers_read_well() {
        let text = |v: f64, whole: bool| { let mut x = v; let mut n = Number::new(&mut x, 0.0..=20.0, ""); n.whole = whole; n.text(v) };
        assert_eq!((text(4071.0, true), text(-3.0, true), text(8.0, false), text(-0.01, false)), ("4 071".into(), "\u{2212}3".into(), "8.0".into(), "0.0".into()));
    }
}
