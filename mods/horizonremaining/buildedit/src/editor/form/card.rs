//! The hover card: what a thing is, its key, and in one or two plain sentences what it does. It
//! comes after a short rest on the thing, at once when moving on from another card, and never
//! under the pointer.
use super::theme::{self, CARD};
use crate::editor::{icons, keys};
use egui::{Align2, Context, Id, Label, Margin, Pos2, Rect, Response, RichText, Sense, Stroke, Ui, pos2, vec2};
use std::collections::HashMap;

/// Seconds the mouse rests on a thing first, and how long after a card the next one comes at once.
const REST: f64 = 0.35;
const NEXT: f64 = 0.4;
const FADE: f64 = 0.1;

/// Which thing the mouse is on.
#[derive(Clone, Copy, Default, Debug)]
pub struct Rests {
    on: Option<Id>,
    since: f64,
    /// When a card was last seen.
    seen: Option<f64>,
    /// Clicked or scrolled: quiet until the mouse goes elsewhere.
    quiet: bool,
}
impl Rests {
    /// Asked for the thing under the mouse each frame: seconds its card is there, if it is.
    pub fn on(&mut self, id: Id, now: f64, busy: bool) -> Option<f64> {
        if self.on != Some(id) {
            let next = self.seen.is_some_and(|s| now - s < NEXT);
            *self = Self { on: Some(id), since: if next { now - REST } else { now }, seen: self.seen, quiet: false };
        }
        self.quiet |= busy;
        let there = now - self.since - REST;
        // The game's clock and ours may round apart.
        if self.quiet || there < -1e-6 {
            return None;
        }
        self.seen = Some(now);
        Some(there.max(0.0))
    }
}
/// The names settings have on screen, for the head of their cards.
#[derive(Clone, Default)]
struct Names(HashMap<Id, String>);
pub fn name(ctx: &Context, id: Id, name: &str) {
    ctx.data_mut(|d| {
        let n = &mut d.get_temp_mut_or_default::<Names>(Id::NULL).0;
        if n.get(&id).is_none_or(|n| n != name) {
            n.insert(id, name.to_owned());
        }
    });
}

/// A small thing lies on a larger one: while the mouse is on it, only its own card shows.
#[derive(Clone, Copy, Default)]
struct Cover(Option<(Id, u64)>);
pub fn cover(ctx: &Context, r: &Response) {
    let now = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(Id::NULL, Cover(Some((r.id, now)))));
}
/// Whether something asked for a card since this was last asked.
pub fn told(ctx: &Context) -> bool {
    ctx.data_mut(|d| d.remove_temp::<bool>(Id::unique("buildedit card told"))).is_some()
}
/// Shows a card for `r` once the mouse has rested on it; `add` fills it.
pub fn show(r: &Response, add: impl FnOnce(&mut Ui)) {
    let ctx = &r.ctx;
    if !r.contains_pointer() || egui::DragAndDrop::has_any_payload(ctx) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(Id::unique("buildedit card told"), true));
    if ctx.data(|d| d.get_temp::<Cover>(Id::NULL)).and_then(|c| c.0).is_some_and(|c| c.0 != r.id && c.1 == ctx.cumulative_pass_nr()) {
        return;
    }
    // Someone types into it: a card would lie over what comes next.
    if ctx.text_edit_focused() && ctx.memory(|m| m.focused()).and_then(|id| ctx.read_response(id)).is_some_and(|f| f.rect.intersects(r.rect)) {
        return;
    }
    let (now, busy, pointer) = ctx.input(|i| (i.time, i.pointer.any_down() || i.smooth_scroll_delta != egui::Vec2::ZERO, i.pointer.latest_pos()));
    let key = Id::unique("buildedit card");
    // Asked before: a click looks at the input, which waits forever for the lock held by `data_mut`.
    let busy = busy || r.clicked();
    let there = ctx.data_mut(|d| d.get_temp_mut_or_default::<Rests>(key).on(r.id, now, busy));
    let (Some(there), Some(pointer)) = (there, pointer) else { return };
    // An open menu or list has the word.
    if egui::Popup::is_any_open(ctx) && r.layer_id.order < egui::Order::Foreground {
        return;
    }
    let id = key.with(r.id);
    let size = ctx.memory(|m| m.area_rect(id)).map(|r| r.size());
    let at = place(r.rect, pointer, size.unwrap_or(vec2(292.0, 90.0)), ctx.content_rect());
    let t = theme::now();
    egui::Area::new(id).order(egui::Order::Tooltip).fixed_pos(at).pivot(Align2::LEFT_TOP).interactable(false).constrain(false).fade_in(false).show(ctx, |ui| {
        ui.set_opacity((there / FADE).clamp(0.0, 1.0) as f32);
        let edge = if t.dark { Stroke::NONE } else { Stroke::new(1.0, t.line) };
        let shadow = ui.visuals().popup_shadow;
        egui::Frame::new().fill(t.card).stroke(edge).corner_radius(CARD).inner_margin(Margin { left: 15, right: 15, top: 12, bottom: 12 }).shadow(shadow).show(ui, |ui| {
            ui.set_max_width(262.0);
            ui.spacing_mut().item_spacing = vec2(8.0, 5.0);
            add(ui);
        });
    });
}
/// Beside a small thing on the side with more room, else below it or above; off the pointer.
fn place(thing: Rect, pointer: Pos2, size: egui::Vec2, window: Rect) -> Pos2 {
    let inner = window.shrink(6.0);
    let narrow = thing.width() < 60.0;
    // Of a wide thing only the part round the mouse counts.
    let thing = if narrow { thing } else { Rect::from_min_max(pos2(pointer.x - 8.0, thing.top()), pos2(pointer.x + 8.0, thing.bottom())) };
    let inside = |at: Pos2| pos2(at.x.clamp(inner.left(), (inner.right() - size.x).max(inner.left())), at.y.clamp(inner.top(), (inner.bottom() - size.y).max(inner.top())));
    let below = inside(pos2(thing.left(), thing.bottom() + 8.0));
    let above = inside(pos2(thing.left(), thing.top() - size.y - 8.0));
    let right = inside(pos2(thing.right() + 10.0, thing.top() - 1.0));
    let left = inside(pos2(thing.left() - size.x - 10.0, thing.top() - 1.0));
    let order = if narrow && thing.center().x < window.center().x { [right, below, above, left] } else { [below, above, left, right] };
    let clear = |at: &Pos2| !Rect::from_min_size(*at, size).expand(4.0).contains(pointer) && !Rect::from_min_size(*at, size).intersects(thing);
    order.into_iter().find(clear).unwrap_or(below)
}
/// The head of a card: the name, and its key at the right.
pub fn head(ui: &mut Ui, name: &str, key: &str) {
    let t = theme::now();
    if key.is_empty() {
        ui.add(Label::new(RichText::new(name).font(theme::bold(theme::TITLE)).color(t.text)).wrap());
        return;
    }
    ui.set_min_width(262.0_f32.min(ui.available_width()));
    ui.horizontal(|ui| {
        ui.label(RichText::new(name).font(theme::bold(theme::TITLE)).color(t.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self::key(ui, key));
    });
}
/// A key as a small cap.
pub fn key(ui: &mut Ui, key: &str) {
    let t = theme::now();
    let text = ui.painter().layout_no_wrap(key.to_owned(), theme::bold(11.0), t.text);
    let (rect, _) = ui.allocate_exact_size(vec2(text.size().x + 10.0, 18.0), Sense::hover());
    ui.painter().rect_filled(rect, 3.0, t.field);
    ui.painter().galley(rect.center() - text.size() / 2.0, text, t.text);
}
pub fn sentence(ui: &mut Ui, text: &str) {
    let t = theme::now();
    if !text.is_empty() {
        ui.add(Label::new(RichText::new(text).color(theme::mix(t.text, t.weak, 0.4))).wrap());
    }
}
/// Lines with a small mouse: `("use", "Hold and drag to place")` is the button that uses tools.
pub fn hands(ui: &mut Ui, all: &[(&str, &str)]) {
    if all.is_empty() {
        return;
    }
    ui.add_space(4.0);
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::hover());
    ui.painter().hline(line.x_range(), line.top(), Stroke::new(1.0, theme::now().line));
    hands_more(ui, all);
}
/// More of [`hands`], without a line over them.
pub fn hands_more(ui: &mut Ui, all: &[(&str, &str)]) {
    let t = theme::now();
    for (picture, what) in all {
        let picture = if *picture == "use" { keys::using().0 } else { picture };
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
            icons::tones(ui.painter(), Rect::from_center_size(rect.center() - vec2(2.0, 0.0), vec2(24.0, 24.0)), picture, "", t.weak, egui::Color32::WHITE);
            ui.add(Label::new(RichText::new(*what).color(t.weak)).wrap());
        });
    }
}

/// Explains a control in a card.
pub trait Hint: Sized {
    /// One or two plain sentences: what it does, and when it helps.
    fn hint(self, what: impl AsRef<str>) -> Self;
    /// The same with a name of its own and the key of `action`.
    fn explain(self, name: &str, action: &str, what: &str) -> Self;
}
impl Hint for Response {
    fn hint(self, what: impl AsRef<str>) -> Self {
        let what = what.as_ref();
        #[cfg(test)]
        if let Some(n) = self.ctx.data(|d| d.get_temp::<Names>(Id::NULL).and_then(|n| n.0.get(&self.id).cloned())) {
            super::glossary::told(&n);
        }
        if self.contains_pointer() && !what.is_empty() {
            let name = self.ctx.data(|d| d.get_temp::<Names>(Id::NULL).and_then(|n| n.0.get(&self.id).cloned()));
            show(&self, |ui| {
                if let Some(n) = &name {
                    head(ui, n, "");
                }
                sentence(ui, what);
            });
        }
        self
    }
    fn explain(self, name: &str, action: &str, what: &str) -> Self {
        if self.contains_pointer() {
            show(&self, |ui| {
                head(ui, name, &keys::show(action));
                sentence(ui, what);
            });
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::input::Input;
    #[test]
    fn a_card_comes_after_a_rest_and_the_next_at_once() {
        let (a, b) = (Id::unique("a"), Id::unique("b"));
        let mut r = Rests::default();
        assert_eq!((r.on(a, 0.0, false), r.on(a, 0.3, false)), (None, None));
        assert!(r.on(a, 0.36, false).is_some());
        assert!(r.on(b, 0.5, false).is_some());
        assert_eq!((r.on(b, 0.6, true), r.on(b, 3.0, false), r.on(a, 3.1, false)), (None, None, None));
    }
    #[test]
    fn a_card_never_lies_under_the_pointer_and_stays_in_the_window() {
        let window = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
        let size = vec2(292.0, 120.0);
        for (x, y, w) in [(10.0, 60.0, 37.0), (10.0, 700.0, 37.0), (1240.0, 700.0, 30.0), (100.0, 690.0, 244.0), (600.0, 5.0, 300.0)] {
            let thing = Rect::from_min_size(pos2(x, y), vec2(w, 24.0));
            for p in [thing.min + vec2(1.0, 1.0), thing.center(), thing.max - vec2(1.0, 1.0)] {
                let card = Rect::from_min_size(place(thing, p, size, window), size);
                assert!(!card.contains(p) && window.contains_rect(card), "{thing:?} {p:?} {card:?}");
            }
        }
    }
    /// The way of a real mouse: a move without a button, through the game's input into egui.
    #[test]
    fn a_click_on_what_has_a_card_does_not_stop_everything() {
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut h = crate::editor::form::testing::Hand::new();
            let mut n = 0;
            let mut show = |h: &mut crate::editor::form::testing::Hand| h.frame(|ui| if ui.add_sized([100.0, 24.0], egui::Button::new("Stamp")).explain("Stamp", "", "Scatters copies along the stroke.").clicked() { n += 1 });
            for _ in 0..3 {
                h.to(50.0, 20.0);
                (0..30).for_each(|_| show(&mut h));
                h.down(50.0, 20.0);
                show(&mut h);
                h.up(50.0, 20.0);
                show(&mut h);
            }
            let _ = tell.send(n);
        });
        assert_eq!(told.recv_timeout(std::time::Duration::from_secs(20)).ok(), Some(3), "it hangs");
    }
    #[test]
    fn a_move_without_a_click_brings_a_card() {
        let ctx = crate::editor::form::testing::context();
        let mut input = Input::default();
        input.moved([40.0, 20.0]);
        let mut said = Vec::new();
        for i in 0..40 {
            let raw = egui::RawInput { time: Some(f64::from(i) * 0.02), events: input.take(), ..crate::editor::form::testing::raw() };
            let mut out = ctx.run_ui(raw, |ui| {
                ui.put(Rect::from_min_size(pos2(20.0, 10.0), vec2(80.0, 24.0)), egui::Button::new("Stamp")).explain("Stamp", "", "Scatters copies along the stroke.");
            });
            let mut all = Vec::new();
            out.shapes.iter().for_each(|s| crate::editor::texts(&s.shape, &mut all));
            out.textures_delta.clear();
            said.push(all.iter().any(|t| t.0.starts_with("Scatters")));
        }
        assert!(!said[..17].iter().any(|s| *s) && said[25..].iter().all(|s| *s), "{said:?}");
    }
}
