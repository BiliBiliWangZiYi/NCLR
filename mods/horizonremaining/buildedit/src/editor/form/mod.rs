//! The parts every window is made of. Tool options, operations and panels are forms: a few main
//! settings as big rows, the rest in groups that fold.
//!
//! ```ignore
//! form::slider(ui, &mut self.radius, 0..=64, "Radius").hint("How far the brush reaches");
//! form::check(ui, &mut self.hollow, "Hollow").hint("Leaves the inside empty");
//! form::pick(ui, "Place", &mut self.place, &[(Place::Now, "At once"), (Place::Later, "Later")]);
//! form::group(ui, "Noise", false, |ui| { ... });   // false: folded at first
//! form::note(ui, "Click a block to start");         // an empty window, in one line
//! Number::new(&mut self.range, 0.1..=80.0, "Scale").log().unit("blocks").show(ui);
//! ```
//! A number goes past its slider unless `.hold()` says that more has no meaning; what a tool
//! computes with has to bear any. What differs from its default has a small arrow to set it back.
//!
//! The first three numbers outside of groups are main settings with a slider; all others are
//! steppers. Whatever isn't obvious from its name gets a [`Hint`]. In a horizontal layout the same
//! calls put name and control side by side.
mod button;
pub mod card;
mod field;
pub mod float;
pub mod glossary;
mod group;
mod joined;
pub mod learn;
mod list;
pub mod number;
mod steps;
mod switch;
use super::{icons, theme};
pub use button::{icon_button, primary, quiet, small};
pub use card::Hint;
use egui::{Align, InnerResponse, Label, Layout, Response, RichText, Ui, vec2};
pub use field::{entered, first, line, search, text};
pub use group::{group, group_with, section};
pub use joined::{across, choose, gallery, listed, pick, pictures, under, wide_gallery};
pub use list::{sub, combo, entries, list as combo_box, open as list_with};
pub use number::{Number, field as number_field, form, numbers, numbers_from};
pub use steps::{help, how_to};
pub use switch::{check, tick};
use theme::ROW;

/// The width that can be seen: something too wide above must not widen what follows. Never none,
/// however narrow a panel is pulled: controls take their margins off it.
pub fn room(ui: &Ui) -> f32 {
    ui.available_width().min(ui.clip_rect().right() - ui.cursor().left()).max(24.0)
}
/// The width of the controls' column at the right of a row.
pub(self) fn control(wide: f32) -> f32 {
    (wide * 0.46).clamp(104.0, 200.0).min(wide)
}
/// A text that explains something, as cards need it: at least a few words.
pub fn explains(what: &str) -> bool {
    what.split_whitespace().count() >= 3
}
/// A closed group in a few words: those of `all` that are so, or `none`.
pub fn on(all: &[(bool, &str)], none: &str) -> String {
    let words: Vec<String> = all.iter().filter(|a| a.0).enumerate().map(|(i, a)| if i == 0 { a.1.to_owned() } else { a.1.to_lowercase() }).collect();
    if words.is_empty() { none.into() } else { words.join(", ") }
}
/// The ways something spreads, for the head of its group.
pub fn spreads(up: bool, down: bool, side: bool) -> String {
    if up && down && side { "All ways".into() } else { on(&[(side, "Sideways"), (up, "Up"), (down, "Down")], "Nowhere") }
}
/// A row: `text` at the left, and what `add` makes in the column at the right.
pub fn row<R>(ui: &mut Ui, text: &str, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let wide = control(room(ui));
    row_of(ui, text, wide, add)
}
/// A row whose list shows `shown`: as wide as the others, wider where its words need that.
pub fn row_for<R>(ui: &mut Ui, text: &str, shown: &str, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let of = |s: &str| ui.painter().layout_no_wrap(s.to_owned(), theme::body(theme::BODY), theme::now().text).size().x;
    let (all, least) = (room(ui), control(room(ui)));
    let wide = (of(shown) + 37.0).ceil().min(all - of(text) - 12.0).max(least);
    row_of(ui, text, wide, add)
}
/// Two buttons as wide as half a row each.
pub fn halves(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    let gap = theme::GAP;
    let size = vec2(((room(ui) - gap) / 2.0).floor(), theme::TALL);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let filled = egui::Layout::centered_and_justified(egui::Direction::LeftToRight);
        ui.allocate_ui_with_layout(size, filled, left);
        ui.allocate_ui_with_layout(size, filled, right);
    });
}
/// A row whose control takes all the room the name leaves: text fields, coordinates.
pub fn wide_row<R>(ui: &mut Ui, text: &str, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let name = ui.painter().layout_no_wrap(text.to_owned(), theme::body(theme::BODY), theme::now().text).size().x;
    let wide = (room(ui) - name - 12.0).min(300.0);
    row_of(ui, text, wide, add)
}
fn row_of<R>(ui: &mut Ui, text: &str, wide: f32, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    if ui.layout().is_horizontal() {
        let name = ui.label(text);
        return InnerResponse::new(add(ui), name);
    }
    let all = room(ui);
    let need = ui.painter().layout_no_wrap(text.to_owned(), theme::body(theme::BODY), theme::now().text).size().x;
    // A name longer than its room takes some of the control's; with too little for both the
    // control goes below.
    let wide = if need + 10.0 > all - wide { wide.min((all - need - 10.0).max(104.0)) } else { wide };
    if wide < 100.0 || all - wide < 40.0 {
        let name = ui.add(Label::new(text).truncate());
        return InnerResponse::new(ui.horizontal(|ui| { fill(ui); add(ui) }).inner, name);
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let left = all - wide;
        let name = ui.allocate_ui_with_layout(vec2(left, ROW), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_size(vec2(left, ROW));
            ui.set_max_width(left - 6.0);
            ui.add(Label::new(text).truncate())
        }).inner;
        ui.spacing_mut().item_spacing.x = theme::GAP;
        fill(ui);
        InnerResponse::new(add(ui), name)
    }).inner
}
fn fill(ui: &mut Ui) {
    let wide = room(ui);
    let s = ui.spacing_mut();
    (s.combo_width, s.text_edit_width) = (wide, wide);
}
/// A number; past the ends of the slider any other can be typed.
pub fn slider<N: egui::emath::Numeric>(ui: &mut Ui, value: &mut N, range: std::ops::RangeInclusive<N>, text: &str) -> Response {
    Number::new(value, range, text).show(ui)
}
/// A share: 0 to 1, shown as 0 to 100 %, and never more.
pub fn percent(ui: &mut Ui, value: &mut f32, text: &str) -> Response {
    Number::new(value, 0.0..=1.0, text).percent().hold().show(ui)
}
/// An entry of a list or a row of tabs; the chosen one is semibold on blue.
pub fn chosen(ui: &mut Ui, on: bool, text: impl Into<RichText>) -> Response {
    let text = text.into();
    ui.selectable_label(on, if on { text.font(theme::bold(theme::BODY)).color(theme::now().on_accent) } else { text })
}
/// [`chosen`] that sets a value.
pub fn choice<V: PartialEq>(ui: &mut Ui, value: &mut V, this: V, text: impl Into<RichText>) -> Response {
    let mut r = chosen(ui, *value == this, text);
    if r.clicked() && *value != this {
        *value = this;
        r.mark_changed();
    }
    r
}
/// The head of a window that floats: its name, and a cross at the right; true when that was clicked.
pub fn title(ui: &mut Ui, name: &str) -> bool {
    ui.horizontal(|ui| {
        ui.add(Label::new(RichText::new(name.trim_end_matches("...")).font(theme::bold(theme::TITLE)).color(theme::now().text)).truncate());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| small(ui, "close", "Close", "Closes this window and changes nothing.").clicked()).inner
    }).inner
}
/// A quiet line: what to do in an empty window, or a detail.
pub fn note(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(Label::new(RichText::new(text).weak()).wrap())
}
/// Something is wrong, with its reason.
pub fn problem(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(Label::new(RichText::new(text).color(theme::now().error)).wrap())
}
/// Something to know before going on.
pub fn warning(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(Label::new(RichText::new(text).color(theme::now().error)).wrap())
}

#[cfg(test)]
pub mod testing;
