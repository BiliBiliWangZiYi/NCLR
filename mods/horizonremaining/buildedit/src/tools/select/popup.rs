//! The window beside the selection: what is done with it most.
use crate::editor::form::Hint;
use crate::editor::form;
use crate::api::{Cx, Panel};
use crate::placement::{COPYING, Placement, Take, beside, take};
use crate::world::AIR;
use crate::world::edit::Edit;

pub struct SelectionPopup;
impl Panel for SelectionPopup {
    fn id(&self) -> &'static str {
        "selection_popup"
    }
    fn title(&self) -> &'static str {
        "Selection"
    }
    fn floats(&self) -> bool {
        true
    }
    fn wanted(&self, cx: &Cx<'_>) -> Option<[f64; 3]> {
        // While something is held its own window is there.
        let b = cx.selection.bounds().filter(|_| cx.placement.is_none())?;
        Some(beside(b, cx))
    }
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        ui.set_width(236.0);
        actions(ui, cx);
    }
}
/// What is selected and what can be done with it: in the window at the selection, and in place of
/// a tool's options while no tool is in hand.
pub fn actions(ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    let Some(b) = cx.selection.bounds() else {
        form::note(ui, "Nothing is selected. Take a select tool at the top left and drag over the world.");
        return;
    };
    let [x, y, z] = b.size();
    form::note(ui, format!("{} blocks, {x} x {y} x {z}", crate::editor::grouped(cx.selection.count())));
    let free = !cx.history.busy;
    ui.add_enabled_ui(free, |ui| {
        // Three to a row, all as wide.
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        ui.spacing_mut().button_padding.x = 3.0;
        let size = egui::vec2(((form::room(ui) - 8.0) / 3.0).floor(), crate::editor::theme::TALL);
        let button = |ui: &mut egui::Ui, name: &str, what: &str| ui.add_sized(size, egui::Button::new(name).truncate()).hint(what).clicked();
        ui.horizontal(|ui| {
            if button(ui, "Fill", "Fills the selection with the blocks in hand.") {
                crate::ops::blocks::fill(cx);
            }
            if button(ui, "Replace", "Swaps blocks in the selection for others that you choose.") {
                crate::editor::wish(crate::editor::Wish::Action("operation.replace".into()));
            }
            if button(ui, "Delete", "Takes all selected blocks away. Undo brings them back.") {
                cx.history.run(Edit::fill("Delete", cx.selection, AIR), cx.dimension);
            }
        });
        ui.horizontal(|ui| {
            for (name, what, says) in [("Copy", Take::Clipboard, "Puts the blocks into the clipboard, to paste them elsewhere."), ("Cut", Take::Cut, "Takes the blocks up, to put them down elsewhere.")] {
                if button(ui, name, says) {
                    take(cx, what, false);
                }
            }
            if button(ui, "Deselect", "Lets the selection go. The blocks stay as they are.") {
                cx.selection.clear();
            }
        });
        let size = egui::vec2(((form::room(ui) - 4.0) / 2.0).floor(), size.y);
        let button = |ui: &mut egui::Ui, name: &str, what: &str| ui.add_sized(size, egui::Button::new(name).truncate()).hint(what).clicked();
        ui.horizontal(|ui| {
            if button(ui, "Move outline", "Moves only the selection. Its blocks stay where they are.") {
                *cx.placement = Placement::of_selection(cx.selection);
            }
            if button(ui, "Duplicate", "Gives you a copy in hand at once. The blocks stay.") {
                take(cx, Take::Duplicate, false);
            }
        });
    });
    let mut o = COPYING.lock().unwrap_or_else(|e| e.into_inner());
    form::check(ui, &mut o.air, "Copy air").hint("Empty places are copied as well, and clear what stands in their place later.");
    form::check(ui, &mut o.entities, "Copy entities").hint("Item frames, armour stands and other entities come along.");
    form::check(ui, &mut o.biomes, "Copy biomes").hint("Remembers which biome the blocks stood in, so the grass and water can have the same colours where you paste them.");
}
