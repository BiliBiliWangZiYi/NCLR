//! Yes or no: a switch at the right of its row. The whole row turns it.
use super::{card, learn, room, theme};
use egui::{Align2, Color32, Rect, Response, Sense, Ui, pos2, vec2};
use theme::ROW;

pub fn check(ui: &mut Ui, on: &mut bool, text: &str) -> Response {
    let t = theme::now();
    let side = ui.layout().is_horizontal();
    let font = theme::body(theme::BODY);
    let wide = if side {
        ui.painter().layout_no_wrap(text.to_owned(), font.clone(), t.text).size().x + if text.is_empty() { 30.0 } else { 38.0 }
    } else {
        room(ui)
    };
    let (rect, mut r) = ui.allocate_exact_size(vec2(wide, ROW), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), *on, text));
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let body = Rect::from_min_size(pos2(rect.right() - 30.0, rect.center().y - 9.0), vec2(30.0, 18.0));
        // In a line of its own the switch comes first, as a name follows its box.
        let (body, at) = if side { (body.translate(vec2(rect.left() - body.left(), 0.0)), rect.left() + 38.0) } else { (body, rect.left()) };
        let names = p.with_clip_rect(Rect::from_min_max(pos2(at, rect.top()), pos2(if side { rect.right() } else { body.left() - 6.0 }, rect.bottom())).intersect(ui.clip_rect()));
        names.text(pos2(at, rect.center().y), Align2::LEFT_CENTER, text, font, t.text);
        paint(ui, &r, body, *on);
    }
    if !text.is_empty() && !side {
        let says = |on: bool| if on { "on" } else { "off" };
        if learn::default(text, || learn::Says::Word(says(*on).into())).is_some() {
            let name = Rect::from_min_size(rect.min, vec2(ui.painter().layout_no_wrap(text.to_owned(), theme::body(theme::BODY), t.text).size().x, ROW));
            if learn::arrow(ui, r.id, learn::beside(name, rect.right() - 36.0), name, says(!*on)) {
                *on = !*on;
                r.mark_changed();
            }
        }
    }
    if !text.is_empty() {
        card::name(ui.ctx(), r.id, text);
        super::glossary::note(ui, rect, text);
    }
    r
}
fn paint(ui: &Ui, r: &Response, body: Rect, on: bool) {
    let t = theme::now();
    let k = ui.ctx().animate_bool_responsive(r.id, on);
    let mut fill = t.track.lerp_to_gamma(t.accent, k);
    if r.hovered() || r.has_focus() {
        fill = theme::mix(fill, t.text, 0.12);
    }
    ui.painter().rect_filled(body, 9.0, fill);
    let knob = if t.dark { theme::mix(theme::mix(t.text, Color32::BLACK, 0.08), Color32::WHITE, k) } else { Color32::WHITE };
    ui.painter().circle_filled(pos2(body.left() + 9.0 + 12.0 * k, body.center().y), 7.0, knob);
}
/// An entry of a menu that is on or off, with a tick and its key.
pub fn tick(ui: &mut Ui, on: &mut bool, text: &str, key: &str) -> Response {
    let t = theme::now();
    let font = theme::body(theme::BODY);
    let name = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), t.text).size().x;
    let keys = ui.painter().layout_no_wrap(key.to_owned(), font.clone(), t.weak).size().x;
    let least = name + 44.0 + if key.is_empty() { 0.0 } else { keys + 24.0 };
    let wide = if ui.layout().main_dir().is_horizontal() || ui.is_sizing_pass() { least } else { least.max(ui.available_width()) };
    let (rect, mut r) = ui.allocate_exact_size(vec2(wide, ROW), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, text));
    let p = ui.painter();
    if r.hovered() || r.has_focus() {
        p.rect_filled(rect, 4.0, t.hover);
    }
    if *on {
        crate::editor::icons::draw(p, Rect::from_center_size(rect.left_center() + vec2(15.0, 0.0), vec2(14.0, 14.0)), "check", "", t.text);
    }
    p.text(rect.left_center() + vec2(30.0, 0.0), Align2::LEFT_CENTER, text, font.clone(), if ui.is_enabled() { t.text } else { t.weak });
    p.text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, key, font, t.weak);
    r
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_click_on_the_name_turns_it() {
        let mut on = false;
        let mut h = crate::editor::form::testing::Hand::new();
        let mut show = |h: &mut crate::editor::form::testing::Hand| { h.frame(|ui| _ = super::check(ui, &mut on, "Surface only")); on };
        h.click(40.0, 20.0, &mut show);
        assert!(show(&mut h));
        h.wait(1.0);
        h.click(240.0, 20.0, &mut show);
        assert!(!show(&mut h));
    }
}
