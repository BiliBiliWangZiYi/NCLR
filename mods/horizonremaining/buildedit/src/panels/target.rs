//! What the mouse points at.
use crate::api::{Cx, Panel};
use crate::editor::{form, camera, widgets};
use crate::tuning;

pub struct Target;
impl Panel for Target {
    fn id(&self) -> &'static str {
        "target"
    }
    fn title(&self) -> &'static str {
        "Target"
    }
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let window = ui.ctx().content_rect().size();
        let over = !ui.ctx().is_pointer_over_egui() || ui.ctx().layer_id_at(ui.ctx().pointer_latest_pos().unwrap_or_default()).is_some_and(|l| l.order == egui::Order::Background);
        let at = ui.ctx().pointer_latest_pos().filter(|_| over).map(|p| [p.x / window.x, p.y / window.y]);
        let hit = at.and_then(camera::mouse_ray).and_then(|r| cx.game.ray(r, tuning::EDITOR_REACH));
        let Some(hit) = hit else {
            form::note(ui, "Point at a block to see what it is.");
            return;
        };
        let state = cx.game.state(hit.pos);
        let (dimension, states) = (cx.dimension.to_owned(), cx.states.clone());
        let host = cx.game.host();
        let biome = host.level(&dimension).and_then(|l| l.client_biome(host, hit.pos)).unwrap_or_default();
        let far = (0..3).map(|i| (hit.point[i] - cx.camera.pos[i]).powi(2)).sum::<f64>().sqrt();
        ui.horizontal(|ui| {
            widgets::small(ui, &states, state);
            ui.add(egui::Label::new(egui::RichText::new(widgets::name(&states, state)).strong()).truncate());
        });
        for (k, v) in states.states.get(state as usize).map(|s| s.properties.clone()).unwrap_or_default() {
            form::row(ui, &widgets::words(&k), |ui| ui.label(&*v));
        }
        let [x, y, z] = hit.pos;
        for (name, value) in [("Biome", widgets::words(&biome)), ("Position", format!("{x}, {y}, {z}")), ("Distance", format!("{far:.1}"))] {
            form::row(ui, name, |ui| ui.add(egui::Label::new(value).truncate()));
        }
    }
}
