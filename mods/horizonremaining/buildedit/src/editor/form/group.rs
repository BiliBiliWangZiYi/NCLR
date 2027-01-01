//! A named part that folds, with a thin line over it. Closed, it says at the right how things are.
use super::{learn, number, room, theme};
use crate::editor::icons;
use egui::{Align2, Rect, Sense, Stroke, Ui, vec2};
use theme::{INSET, SIDE};

/// The name of a part that is always open: the same line and letters as a group's.
pub fn section(ui: &mut Ui, title: &str) {
    if learn::learns() {
        return;
    }
    let (rect, _) = ui.allocate_exact_size(vec2(room(ui), 30.0), Sense::hover());
    let t = theme::now();
    let wide = ui.painter().with_clip_rect(ui.clip_rect().expand2(vec2(SIDE, 0.0)));
    wide.hline(rect.left() - SIDE..=rect.right() + SIDE, rect.top(), Stroke::new(1.0, t.line));
    ui.painter().text(egui::pos2(rect.left(), rect.center().y + 1.0), Align2::LEFT_CENTER, title, theme::bold(theme::BODY), t.text);
}
/// `open` is how it is at first.
pub fn group<R>(ui: &mut Ui, title: &str, open: bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    group_with(ui, title, "", open, add)
}
/// [`group`] with a word on its state: "None", "3 rules".
pub fn group_with<R>(ui: &mut Ui, title: &str, state: &str, open: bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    if learn::learns() {
        return Some(learn::scope(title, || number::inside(|| add(ui))));
    }
    let mut fold = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), ui.make_persistent_id(("group", title)), open);
    if super::glossary::in_group(title) {
        fold.set_open(true);
    }
    let (rect, r) = ui.allocate_exact_size(vec2(room(ui), 34.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::DisclosureTriangle, true, fold.is_open(), title));
    if r.clicked() {
        fold.toggle(ui);
    }
    let t = theme::now();
    // The line runs from edge to edge of the panel.
    let wide = ui.painter().with_clip_rect(ui.clip_rect().expand2(vec2(SIDE, 0.0)));
    wide.hline(rect.left() - SIDE..=rect.right() + SIDE, rect.top(), Stroke::new(1.0, t.line));
    let middle = rect.center().y + 1.0;
    let picture = Rect::from_center_size(egui::pos2(rect.left() + 2.0, middle), vec2(12.0, 12.0));
    icons::draw(ui.painter(), picture, if fold.is_open() { "down" } else { "right" }, "", t.text);
    ui.painter().text(egui::pos2(rect.left() + INSET, middle), Align2::LEFT_CENTER, title, theme::bold(theme::BODY), t.text);
    if !fold.is_open() && !state.is_empty() {
        let name = ui.painter().layout_no_wrap(title.to_owned(), theme::bold(theme::BODY), t.text).size().x;
        let mut state = egui::text::LayoutJob::simple_singleline(state.to_owned(), theme::body(theme::BODY), t.weak);
        state.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - INSET - name - 12.0).max(10.0));
        let state = ui.painter().layout_job(state);
        ui.painter().galley(egui::pos2(rect.right() - state.size().x, middle - state.size().y / 2.0), state, t.weak);
    }
    fold.show_body_unindented(ui, |ui| {
        let inner = Rect::from_min_max(ui.max_rect().min + vec2(INSET, 0.0), ui.max_rect().max);
        let r = ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| learn::scope(title, || number::inside(|| add(ui)))).inner;
        ui.add_space(4.0);
        r
    }).map(|r| r.inner)
}
