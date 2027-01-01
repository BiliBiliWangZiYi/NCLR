//! The block most tools use: its picture, its name, its properties.
use crate::api::{Cx, Panel};
use crate::editor::widgets;

pub struct Active;
impl Panel for Active {
    fn id(&self) -> &'static str {
        "active"
    }
    fn title(&self) -> &'static str {
        "Active block"
    }
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let mut state = *cx.active;
        ui.horizontal(|ui| {
            widgets::slot_sized(ui, cx, "active block", &mut state, 44.0);
            ui.vertical(|ui| {
                ui.add(egui::Label::new(egui::RichText::new(widgets::name(cx.states, state)).strong()).truncate());
                ui.add(egui::Label::new(egui::RichText::new(cx.states.of(state).map_or("", |b| &b.id)).weak()).truncate());
            });
        });
        let states = cx.states.clone();
        let was = state;
        if widgets::properties(ui, &states, &mut state) {
            widgets::changed(&states, was, state);
        }
        *cx.active = state;
        cx.mix.follow(state);
        crate::mix::window(ui, cx);
    }
}
