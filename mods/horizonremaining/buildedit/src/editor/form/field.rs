//! Text to type.
use super::theme;
use egui::{Response, TextEdit, Ui, vec2};

/// A line of text as wide as there is room; `hint` stands in it while it is empty. Enter in it
/// also does what the window is for, see [`entered`]. For `key` see [`line`].
pub fn text(ui: &mut Ui, key: &str, value: &mut String, hint: &str) -> Response {
    let wide = super::room(ui);
    let r = line(ui, key, TextEdit::singleline(value).hint_text(hint), wide);
    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        let now = ui.ctx().cumulative_pass_nr();
        ui.data_mut(|d| d.insert_temp(egui::Id::unique("buildedit entered"), now));
    }
    r
}
/// Whether Enter was pressed in a [`text`] this frame.
pub fn entered(ui: &Ui) -> bool {
    let now = ui.ctx().cumulative_pass_nr();
    ui.data(|d| d.get_temp::<u64>(egui::Id::unique("buildedit entered"))) == Some(now)
}
/// The first field of a window: typing goes into it as soon as the window is there.
pub fn first(r: &Response) {
    let now = r.ctx.cumulative_pass_nr();
    let before = r.ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<u64>(r.id.with("first")), now));
    if before + 3 < now {
        r.request_focus();
    }
}
/// Any one-line text field in the mod's look. `key` is its own among the fields around it: a field
/// without one is known by its place among all parts, and loses the keys when a part before it
/// comes or goes.
pub fn line(ui: &mut Ui, key: impl std::hash::Hash + std::fmt::Debug, edit: TextEdit<'_>, wide: f32) -> Response {
    let r = ui.add_sized(vec2(wide, theme::ROW), edit.id_salt(key).desired_width((wide - 16.0).max(0.0)).align(egui::Align2::LEFT_CENTER).margin(egui::Margin::symmetric(8, 3)));
    if r.hovered() && !r.has_focus() {
        ui.painter().rect_stroke(r.rect, 4.0, egui::Stroke::new(1.0, theme::now().track), egui::StrokeKind::Inside);
    }
    r
}
/// A field to search with, its glass at the left.
pub fn search(ui: &mut Ui, value: &mut String, hint: &str) -> Response {
    let wide = super::room(ui);
    let r = ui.add_sized(vec2(wide, theme::TALL), TextEdit::singleline(value).id_salt(hint).hint_text(hint).desired_width((wide - 40.0).max(0.0)).align(egui::Align2::LEFT_CENTER).margin(egui::Margin { left: 30, right: 8, top: 4, bottom: 4 }));
    super::icons::draw(ui.painter(), egui::Rect::from_center_size(r.rect.left_center() + vec2(16.0, 0.0), vec2(14.0, 14.0)), "search", "", theme::now().weak);
    r
}

#[cfg(test)]
mod tests {
    use crate::editor::form::testing::Hand;
    #[test]
    fn enter_in_a_field_is_known_to_its_window_for_one_frame() {
        let (mut h, mut name, mut seen) = (Hand::new(), String::new(), Vec::new());
        let mut show = |h: &mut Hand| h.frame(|ui| {
            super::text(ui, "name", &mut name, "Name");
            seen.push(super::entered(ui));
        });
        h.click(60.0, 20.0, &mut show);
        h.text("Hut");
        show(&mut h);
        h.key(egui::Key::Enter);
        (0..3).for_each(|_| show(&mut h));
        assert_eq!((name.as_str(), seen.iter().filter(|s| **s).count()), ("Hut", 1));
    }
    #[test]
    fn a_field_keeps_the_keys_when_parts_before_it_come_and_go() {
        let (mut h, mut name) = (Hand::new(), String::new());
        let show = |h: &mut Hand, name: &mut String, more: usize| h.frame(|ui| {
            // Its place among the parts changes, as when a group above folds away.
            ui.skip_ahead_auto_ids(more);
            super::text(ui, "name", name, "Name");
        });
        h.click(60.0, 20.0, &mut |h: &mut Hand| show(h, &mut name, 0));
        let who = h.ctx.memory(|m| m.focused());
        assert!(who.is_some());
        for (letter, more) in [("H", 3), ("u", 0), ("t", 7)] {
            h.text(letter);
            show(&mut h, &mut name, more);
            assert_eq!(h.ctx.memory(|m| m.focused()), who);
        }
        assert_eq!(name, "Hut");
    }
}
