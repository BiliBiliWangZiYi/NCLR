//! The player's inventory: blocks are dragged out of it, and dropped into it.
use crate::editor::form::Hint;
use crate::api::{Cx, Panel};
use crate::editor::server::{self, Ask};
use crate::editor::theme;
use crate::editor::widgets::{self, Dragged};
use crate::tuning::SLOT;

pub struct Inventory;
impl Panel for Inventory {
    fn id(&self) -> &'static str {
        "inventory"
    }
    fn title(&self) -> &'static str {
        "Inventory"
    }
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let own = server::here();
        let host = cx.game.host();
        let stacks = host.local_player().and_then(|p| p.inventory(host)).unwrap_or_default();
        let items: Vec<Option<(String, u32)>> = (0..36).map(|i| stacks.get(i).filter(|s| s.count() > 0).map(|s| (s.item().id(host), s.count() as u32))).collect();
        let gap = theme::GAP / 2.0;
        let size = ((ui.available_width() - 8.0 * gap) / 9.0).clamp(14.0, SLOT);
        ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
        // The main rows, then the hotbar, as the game shows them.
        for row in [1, 2, 3, 0] {
            if row == 0 {
                ui.add_space(theme::GAP);
            }
            ui.horizontal(|ui| {
                for slot in row * 9..row * 9 + 9 {
                    let item = items[slot].as_ref();
                    let r = widgets::framed_or_bare(ui, item.map(|i| i.0.as_str()), size);
                    let state = item.and_then(|i| cx.states.block(&i.0)).map(|b| b.default);
                    if let Some((id, n)) = item {
                        if *n > 1 {
                            let at = r.rect.right_bottom() - egui::vec2(1.0, 0.0);
                            let over = ui.ctx().layer_painter(ui.layer_id()).with_clip_rect(ui.clip_rect());
                            over.text(at, egui::Align2::RIGHT_BOTTOM, n, egui::FontId::proportional(size * 0.42), theme::now().text);
                        }
                        r.clone().hint(state.map_or_else(|| id.clone(), |s| widgets::name(cx.states, s)));
                    }
                    if let Some(s) = state {
                        if r.dragged() || r.drag_started() {
                            r.dnd_set_drag_payload(Dragged(vec![s]));
                        }
                        if r.clicked() {
                            *cx.active = s;
                        }
                    }
                    if own && let Some(Dragged(b)) = widgets::dropped(ui, &r)
                        && let Some(id) = b.first().and_then(|&s| widgets::item_of(cx.states, s))
                    {
                        let host = cx.game.host();
                        server::ask(Ask::Slot(slot as u32, host.item_from_snbt(&format!("{{id:\"{id}\",count:1}}"))));
                    }
                }
            });
        }
    }
}
