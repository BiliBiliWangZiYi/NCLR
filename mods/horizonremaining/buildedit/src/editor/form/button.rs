//! Buttons: the main one of a window in the accent, quiet ones, and pictures.
use super::card::{self, Hint};
use super::theme::{self, ICON, ROW, TALL};
use crate::editor::{icons, keys};
use egui::{Button, Rect, Response, RichText, Sense, Ui, vec2};

/// The one button of a window that does what the window is for, with the key that does it too.
pub fn primary(ui: &mut Ui, on: bool, text: impl Into<String>, action: &str) -> Response {
    let t = theme::now();
    let key = keys::show(action);
    ui.add_enabled_ui(on, |ui| {
        let w = &mut ui.visuals_mut().widgets;
        for (w, dark) in [(&mut w.inactive, 0.0), (&mut w.hovered, 0.18), (&mut w.active, -0.12)] {
            w.weak_bg_fill = if dark < 0.0 { theme::mix(t.accent, t.on_accent, -dark) } else { theme::mix(t.accent, egui::Color32::WHITE, dark) };
            w.bg_stroke = egui::Stroke::NONE;
        }
        let b = Button::new(RichText::new(text).font(theme::bold(theme::BODY)).color(t.on_accent)).min_size(vec2(72.0, TALL));
        let b = if key.is_empty() { b } else { b.shortcut_text(RichText::new(key).color(theme::mix(t.on_accent, t.accent, 0.25))) };
        ui.add(b)
    }).inner
}
/// Any other button.
pub fn quiet(ui: &mut Ui, text: &str) -> Response {
    ui.add(Button::new(text).min_size(vec2(0.0, TALL)))
}
/// A square button with the picture `icon` of `icons.rs`: what it is called and what it does are
/// shown when the mouse rests on it, so both have to be given.
pub fn icon_button(ui: &mut Ui, icon: &str, name: &str, action: &str, what: &str, on: bool, size: f32) -> Response {
    debug_assert!(super::explains(what), "{name} needs a sentence");
    let (rect, r) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, name));
    if ui.is_rect_visible(rect) {
        let t = theme::now();
        let live = r.hovered() || r.has_focus();
        let fill = if on { t.accent } else if r.is_pointer_button_down_on() { t.press } else if live { t.hover } else { t.field };
        ui.painter().rect_filled(rect, 4.0, fill);
        let ink = if on { t.on_accent } else if ui.is_enabled() { t.text } else { t.weak };
        let side = (size * 0.56).round().max(ICON - 4.0).min(size);
        icons::draw(ui.painter(), Rect::from_center_size(rect.center(), vec2(side, side)), icon, name, ink);
    }
    r.explain(name, action, what)
}
/// An [`icon_button`] without a ground until the mouse comes, for rows and heads.
pub fn small(ui: &mut Ui, icon: &str, name: &str, what: &str) -> Response {
    debug_assert!(super::explains(what), "{name} needs a sentence");
    let (rect, r) = ui.allocate_exact_size(vec2(ROW, ROW), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name));
    let t = theme::now();
    let live = r.hovered() || r.has_focus();
    if live {
        ui.painter().rect_filled(rect, 4.0, if r.is_pointer_button_down_on() { t.press } else { t.hover });
    }
    icons::draw(ui.painter(), Rect::from_center_size(rect.center(), vec2(14.0, 14.0)), icon, name, if live { t.text } else { t.weak });
    card::name(ui.ctx(), r.id, name);
    r.explain(name, "", what)
}
