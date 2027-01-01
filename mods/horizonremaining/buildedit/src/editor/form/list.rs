//! One of many: a button that opens a list.
use super::{card, room, theme};
use crate::editor::icons;
use egui::{Id, InnerResponse, Rect, Response, Sense, Ui, WidgetText, vec2};
use theme::ROW;

/// The bare list, as wide as its column; `add` makes the entries. The list closes on a click.
pub fn list<R>(ui: &mut Ui, id: Id, shown: impl Into<WidgetText>, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
    open(ui, id, shown, ROW, egui::PopupCloseBehavior::CloseOnClick, add)
}
pub fn open<R>(ui: &mut Ui, id: Id, shown: impl Into<WidgetText>, high: f32, close: egui::PopupCloseBehavior, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
    sized(ui, id, shown, high, None, close, add)
}
/// A list whose popup is so wide.
pub fn wide<R>(ui: &mut Ui, id: Id, shown: impl Into<WidgetText>, popup: f32, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
    sized(ui, id, shown, ROW, Some(popup), egui::PopupCloseBehavior::CloseOnClick, add)
}
fn sized<R>(ui: &mut Ui, id: Id, shown: impl Into<WidgetText>, high: f32, popup: Option<f32>, close: egui::PopupCloseBehavior, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
    let t = theme::now();
    let wide = if ui.layout().is_horizontal() && room(ui) > 320.0 { 150.0 } else { room(ui) };
    let (_, rect) = ui.allocate_space(vec2(wide, high));
    let r = ui.interact(rect, id, Sense::click());
    let text: WidgetText = shown.into();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, ui.is_enabled(), text.text()));
    let shown = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&r));
    ui.painter().rect_filled(rect, 4.0, if r.hovered() || r.has_focus() || shown { t.hover } else { t.field });
    let galley = text.into_galley(ui, Some(egui::TextWrapMode::Truncate), (rect.width() - 34.0).max(0.0), egui::TextStyle::Body);
    ui.painter().galley(egui::pos2(rect.left() + 9.0, rect.center().y - galley.size().y / 2.0), galley, if ui.is_enabled() { t.text } else { t.weak });
    icons::draw(ui.painter(), Rect::from_center_size(rect.right_center() - vec2(15.0, 0.0), vec2(11.0, 11.0)), "down", "", t.weak);
    let inner = egui::Popup::menu(&r).close_behavior(close).gap(4.0).width(popup.unwrap_or(rect.width())).align(if popup.is_some() { egui::RectAlign::BOTTOM_END } else { egui::RectAlign::BOTTOM_START }).show(|ui| {
        entries(ui);
        ui.set_min_width((popup.unwrap_or(rect.width()) - 12.0).max(120.0));
        egui::ScrollArea::vertical().max_height(380.0).show(ui, add).inner
    });
    InnerResponse::new(inner.map(|i| i.inner), r)
}
/// An entry of a menu that opens a menu of its own, its arrow drawn (the fonts have none).
pub fn sub(ui: &mut Ui, name: impl Into<String>, add: impl FnOnce(&mut Ui)) -> Response {
    let name = name.into();
    let r = egui::containers::menu::SubMenuButton::from_button(egui::Button::new(format!("{name}      "))).ui(ui, add).0;
    icons::draw(ui.painter(), Rect::from_center_size(r.rect.right_center() - vec2(12.0, 0.0), vec2(10.0, 10.0)), "right", "", theme::now().weak);
    r
}
/// Entries of lists and menus stand close, and the chosen one is in the accent.
pub fn entries(ui: &mut Ui) {
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
    ui.spacing_mut().item_spacing.y = 1.0;
    ui.spacing_mut().button_padding = vec2(9.0, 4.0);
    ui.spacing_mut().interact_size.y = 26.0;
    ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |_| {});
}
/// A row with a list that shows `shown`.
pub fn combo<R>(ui: &mut Ui, text: &str, shown: impl Into<WidgetText>, add: impl FnOnce(&mut Ui) -> R) -> Response {
    let shown = shown.into();
    let r = super::row_for(ui, text, shown.text(), |ui| list(ui, ui.scope_id().with(text), shown.clone(), add).response);
    card::name(ui.ctx(), r.inner.id, text);
    super::glossary::note(ui, r.response.rect.union(r.inner.rect), text);
    r.inner | r.response
}
