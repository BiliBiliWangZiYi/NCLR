//! One of a few: joined buttons with words or pictures; more than fit become a list.
use super::card::{self, Hint};
use super::{learn, list, room, theme};
use crate::editor::icons;
use egui::{Align2, Rect, Sense, Ui, pos2, vec2};
use theme::ROW;

/// True when it changed.
pub fn pick<T: PartialEq + Copy>(ui: &mut Ui, text: &str, value: &mut T, all: &[(T, &str)]) -> bool {
    show(ui, text, value, all, false)
}
/// [`pick`] that is always a list.
pub fn choose<T: PartialEq + Copy>(ui: &mut Ui, text: &str, value: &mut T, all: &[(T, &str)]) -> bool {
    show(ui, text, value, all, true)
}
fn show<T: PartialEq + Copy>(ui: &mut Ui, text: &str, value: &mut T, all: &[(T, &str)], listed: bool) -> bool {
    let before = *value;
    let top = ui.cursor().min;
    let t = theme::now();
    let font = theme::body(theme::BODY);
    let longest = all.iter().map(|a| ui.painter().layout_no_wrap(a.1.to_owned(), font.clone(), t.text).size().x).fold(0.0, f32::max) + 14.0;
    let need = longest * all.len() as f32 + 4.0;
    let shown = all.iter().find(|a| a.0 == *value).map_or("", |a| a.1);
    let end = top.x + room(ui);
    // The name's place, and where the room beside it ends.
    let mut name = None;
    if ui.layout().is_horizontal() && !listed {
        ui.horizontal(|ui| {
            if !text.is_empty() {
                ui.label(text);
            }
            words(ui, text, value, all, need);
        });
    } else if need <= super::control(room(ui)) && !listed {
        let r = super::row(ui, text, |ui| { let (wide, left) = (room(ui), ui.cursor().left()); words(ui, text, value, all, wide); left });
        name = Some((r.response.rect, r.inner));
    } else if need <= room(ui) && all.len() <= 5 && !listed {
        if !text.is_empty() {
            name = Some((ui.label(text).rect, end));
        }
        let wide = room(ui);
        words(ui, text, value, all, wide);
    } else {
        let r = super::row_for(ui, text, shown, |ui| list::list(ui, ui.scope_id().with(text), shown, |ui| all.iter().for_each(|a| _ = crate::editor::form::choice(ui, value, a.0, a.1))).response);
        card::name(ui.ctx(), r.inner.id, text);
        name = (!ui.layout().is_horizontal()).then_some((r.response.rect, r.inner.rect.left()));
    }
    back(ui, text, value, all.iter().map(|a| (a.0, a.1)), name);
    if !ui.layout().is_horizontal() {
        super::glossary::note(ui, Rect::from_min_max(top, egui::pos2(top.x + room(ui), ui.min_rect().bottom())), text);
    }
    before != *value
}
/// The arrow to the default beside the name.
fn back<'a, T: PartialEq + Copy>(ui: &mut Ui, text: &str, value: &mut T, mut all: impl Iterator<Item = (T, &'a str)> + Clone, name: Option<(Rect, f32)>) {
    let Some((name, end)) = name.filter(|_| !text.is_empty()) else { return };
    let now = all.clone().find(|a| a.0 == *value).map_or("", |a| a.1);
    if let Some(learn::Says::Word(w)) = learn::default(text, || learn::Says::Word(now.into()))
        && let Some(to) = all.find(|a| a.1 == w)
        && learn::arrow(ui, ui.scope_id().with(("pick", text)), learn::beside(name, end), name, &w)
    {
        *value = to.0;
    }
}
/// The joined buttons alone, as wide as there is room or `wide`; true when it changed.
pub fn across<T: PartialEq + Copy>(ui: &mut Ui, salt: &str, value: &mut T, all: &[(T, &str)], wide: Option<f32>) -> bool {
    let before = *value;
    let wide = wide.unwrap_or_else(|| room(ui));
    words(ui, salt, value, all, wide);
    before != *value
}
fn words<T: PartialEq + Copy>(ui: &mut Ui, salt: &str, value: &mut T, all: &[(T, &str)], wide: f32) {
    parts(ui, salt, value, all.iter().map(|a| a.0), all.len(), wide, ROW, true, |ui, part, i, on, live| {
        let t = theme::now();
        let ink = if on || live { t.text } else { t.weak };
        ui.painter().text(part.center(), Align2::CENTER_CENTER, all[i].1, theme::body(theme::BODY), ink);
        None
    });
}
/// One row that shows the chosen picture and its word; a click opens all of them, as many beside
/// each other as `grid` says, so high, and with [`wide_gallery`]'s `full`.
pub fn listed<T: PartialEq + Copy>(ui: &mut Ui, text: &str, value: &mut T, all: &[(T, &str, &str)], grid: (usize, f32, bool), draw: impl Fn(&egui::Painter, Rect, T, egui::Color32)) -> bool {
    let before = *value;
    let t = theme::now();
    let word = all.iter().find(|a| a.0 == *value).map_or("", |a| a.1);
    let wide = room(ui);
    // Room for the picture before the word.
    let r = super::row_for(ui, text, &format!("         {word}"), |ui| list::wide(ui, ui.scope_id().with(text), format!("         {word}"), wide, |ui| {
        let across = grid.0;
        let high = grid.1;
        for (n, some) in all.chunks(across).enumerate() {
            let room = room(ui);
            parts(ui, &format!("{text}{n}"), value, some.iter().map(|a| a.0), across, room, high, false, |ui, part, i, on, live| {
                let ink = if on || live { t.text } else { t.weak };
                let picture = if grid.2 { Rect::from_min_max(part.min + vec2(4.0, 4.0), pos2(part.right() - 4.0, part.bottom() - 18.0)) } else { Rect::from_center_size(pos2(part.center().x, part.top() + 17.0), vec2(20.0, 20.0)) };
                draw(ui.painter(), picture, some[i].0, ink);
                under(ui, part, some[i].1, ink);
                Some((some[i].1, some[i].2))
            });
        }
    }).response);
    let field = r.inner.rect;
    draw(ui.painter(), Rect::from_center_size(field.left_center() + vec2(17.0, 0.0), if grid.2 { vec2(24.0, 16.0) } else { vec2(17.0, 17.0) }), *value, t.text);
    card::name(ui.ctx(), r.inner.id, text);
    back(ui, text, value, all.iter().map(|a| (a.0, a.1)), (!ui.layout().is_horizontal()).then_some((r.response.rect, field.left())));
    super::glossary::note(ui, r.response.rect.union(field), text);
    before != *value
}
/// A row of pictures under the name, the chosen one's word at the right. Each is
/// `(value, picture, word, sentence)`; more than seven stand in several rows.
pub fn pictures<T: PartialEq + Copy>(ui: &mut Ui, text: &str, value: &mut T, all: &[(T, &str, &str, &str)]) -> bool {
    let before = *value;
    let t = theme::now();
    let wide = room(ui);
    let (head, _) = ui.allocate_exact_size(vec2(wide, 20.0), Sense::hover());
    let name = ui.painter().text(head.left_center(), Align2::LEFT_CENTER, text, theme::body(theme::BODY), t.text);
    let word = all.iter().find(|a| a.0 == *value).map_or("", |a| a.2);
    let word = ui.painter().text(head.right_center(), Align2::RIGHT_CENTER, word, theme::body(theme::BODY), t.weak);
    back(ui, text, value, all.iter().map(|a| (a.0, a.2)), Some((name, word.left())));
    let names = crate::editor::config::with(|c| c.rail_names);
    let across = ((wide / if names { 50.0 } else { 34.0 }) as usize).clamp(1, 7);
    let rows = all.len().div_ceil(across);
    let across = all.len().div_ceil(rows.max(1)).max(1);
    ui.scope(|ui| {
        // Like the tool rail: no ground of their own, only the chosen one is marked.
        ui.spacing_mut().item_spacing.y = 2.0;
        for (n, some) in all.chunks(across).enumerate() {
            parts(ui, &format!("{text}{n}"), value, some.iter().map(|a| a.0), across, wide, if names { 46.0 } else { 36.0 }, false, |ui, part, i, on, live| {
                let ink = if on || live { t.text } else { t.weak };
                let middle = if names { pos2(part.center().x, part.top() + 16.0) } else { part.center() };
                icons::draw(ui.painter(), Rect::from_center_size(middle, vec2(20.0, 20.0)), some[i].1, some[i].2, ink);
                if names {
                    under(ui, part, some[i].2, ink);
                }
                Some((some[i].2, some[i].3))
            });
        }
    });
    before != *value
}
/// Like [`pictures`], with larger ones that `draw` paints: value, name, explanation.
pub fn gallery<T: PartialEq + Copy>(ui: &mut Ui, text: &str, value: &mut T, all: &[(T, &str, &str)], draw: impl Fn(&egui::Painter, Rect, T, egui::Color32)) -> bool {
    let across = ((room(ui) / 48.0) as usize).clamp(1, 7);
    wide_gallery(ui, text, value, all, (across, 54.0, false), draw)
}
/// [`gallery`] with so many beside each other, so high; `full` pictures take their whole part.
pub fn wide_gallery<T: PartialEq + Copy>(ui: &mut Ui, text: &str, value: &mut T, all: &[(T, &str, &str)], (across, high, full): (usize, f32, bool), draw: impl Fn(&egui::Painter, Rect, T, egui::Color32)) -> bool {
    let before = *value;
    let t = theme::now();
    let wide = room(ui);
    let (head, _) = ui.allocate_exact_size(vec2(wide, 20.0), Sense::hover());
    let name = ui.painter().text(head.left_center(), Align2::LEFT_CENTER, text, theme::body(theme::BODY), t.text);
    let word = all.iter().find(|a| a.0 == *value).map_or("", |a| a.1);
    let word = ui.painter().text(head.right_center(), Align2::RIGHT_CENTER, word, theme::body(theme::BODY), t.weak);
    if !word.is_negative() && all.iter().any(|a| a.0 == *value) {
        back(ui, text, value, all.iter().map(|a| (a.0, a.1)), Some((name, word.left())));
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (n, some) in all.chunks(across).enumerate() {
            parts(ui, &format!("{text}{n}"), value, some.iter().map(|a| a.0), across, wide, high, false, |ui, part, i, on, live| {
                let ink = if on || live { t.text } else { t.weak };
                let picture = if full { Rect::from_min_max(part.min + vec2(4.0, 4.0), pos2(part.right() - 4.0, part.bottom() - 18.0)) } else { Rect::from_center_size(pos2(part.center().x, part.top() + 20.0), vec2(34.0, 34.0)) };
                draw(ui.painter(), picture, some[i].0, ink);
                under(ui, part, some[i].1, ink);
                Some((some[i].1, some[i].2))
            });
        }
    });
    before != *value
}
#[allow(clippy::too_many_arguments)]
/// A name at the foot of a picture; a long one is set smaller, and cut at the last.
pub fn under(ui: &Ui, rect: Rect, name: &str, ink: egui::Color32) {
    let set = |size: f32| ui.painter().layout_no_wrap(name.to_owned(), theme::body(size), ink);
    let mut text = set(11.0);
    if text.size().x > rect.width() - 2.0 {
        text = set((11.0 * (rect.width() - 2.0) / text.size().x).max(9.0));
    }
    let at = pos2((rect.center().x - text.size().x / 2.0).max(rect.left() + 1.0), rect.bottom() - 3.0 - text.size().y);
    ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).galley(at, text, ink);
}
fn parts<'p, T: PartialEq + Copy>(ui: &mut Ui, salt: &str, value: &mut T, all: impl Iterator<Item = T>, n: usize, wide: f32, high: f32, ground: bool, mut paint: impl FnMut(&mut Ui, Rect, usize, bool, bool) -> Option<(&'p str, &'p str)>) {
    let t = theme::now();
    let (rect, whole) = ui.allocate_exact_size(vec2(wide, high), Sense::hover());
    if ground {
        ui.painter().rect_filled(rect, 5.0, t.deep);
    }
    let inner = rect.shrink(2.0);
    let one = (inner.width() - 2.0 * (n as f32 - 1.0)) / n as f32;
    for (i, v) in all.enumerate() {
        let x = inner.left() + i as f32 * (one + 2.0);
        let part = Rect::from_min_max(pos2(x.round(), inner.top()), pos2((x + one).round(), inner.bottom()));
        let r = ui.interact(part, whole.id.with((salt, i)), Sense::click());
        let on = *value == v;
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), on, ""));
        if r.clicked() {
            *value = v;
        }
        let live = r.hovered() || r.has_focus();
        if on || live {
            ui.painter().rect_filled(part, 4.0, if on { t.hover } else { t.field });
        }
        if let Some((name, what)) = paint(ui, part, i, on, live) {
            r.explain(name, "", what);
        }
    }
    card::name(ui.ctx(), whole.id, salt);
}
