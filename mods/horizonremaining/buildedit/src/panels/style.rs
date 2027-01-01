//! Colours, borders and rounding of the windows, exchanged as text.
use crate::api::{Cx, Panel};
use crate::editor::form::Hint;
use crate::editor::config::{self, Look};
use crate::editor::{copy_text, form, pasted_text, say, theme};

pub struct Style;
impl Panel for Style {
    fn id(&self) -> &'static str {
        "style"
    }
    fn title(&self) -> &'static str {
        "Style editor"
    }
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let mut l = config::with(|c| c.look.clone());
        let old = l.clone();
        if form::pick(ui, "Base", &mut l.dark, &[(true, "Dark"), (false, "Light")]) {
            l = if l.dark { Look::dark() } else { Look::light() };
        }
        for (name, c) in [("Panels", &mut l.panel), ("Text", &mut l.text), ("Chosen things", &mut l.accent)] {
            form::row(ui, name, |ui| {
                let mut rgb = [c[0], c[1], c[2]];
                let r = ui.color_edit_button_srgb(&mut rgb);
                // One in the panel's own colour would not be seen.
                ui.painter().rect_stroke(r.rect, 3.0, egui::Stroke::new(1.0, theme::now().track), egui::StrokeKind::Outside);
                *c = [rgb[0], rgb[1], rgb[2], 255];
            });
        }
        form::Number::new(&mut l.rounding, 0..=12, "Corner radius").hold().show(ui);
        form::Number::new(&mut l.solid, config::CLEAREST..=1.0, "Panel opacity").percent().step(0.05).default(0.89).hold().show(ui).hint("Below 100% the world shows through panels, windows and bars. Take more if text is hard to read over bright places.");
        let t = theme::Theme::of(&l);
        if theme::contrast(t.text, t.panel) < 5.5 {
            form::warning(ui, "The text is hard to read on these colours.");
        }
        ui.add_space(theme::GAP);
        ui.horizontal(|ui| {
            if ui.button("Copy style").clicked() {
                copy_text(cx.game.host(), &serde_json::to_string_pretty(&l).unwrap_or_default());
                say("Style copied");
            }
            if ui.button("Paste style").clicked() {
                match serde_json::from_str(&pasted_text(cx.game.host())) {
                    Ok(new) => l = new,
                    Err(_) => say("There is no style in the clipboard"),
                }
            }
        });
        if l != old {
            config::with(|c| c.look = l);
        }
    }
}
