// `GhostSlots.ingredients` for the slot under the mouse: every item it cycles through.

use super::*;
use horizon_gameplay::api_values::TryIntoApi;

pub(in crate::game) fn hovered(game: &Game<'_>) -> Vec<mod_api::ItemStack> {
    if game.screen != Screen::Inventory || game.recipe_ui.ghost.is_empty() {
        return Vec::new();
    }
    let Some(renderer) = game.renderer.as_ref() else { return Vec::new() };
    let size = [renderer.config.width, renderer.config.height];
    let batch = HudBatch::new(size, game.settings.gui_scale_inputs());
    let (x, y) = game.cursor.input();
    let Some(slot) = game.slot_at(&batch, x, y).filter(|s| game.ghost_stack(*s).is_some()) else {
        return Vec::new();
    };
    let Some(ghost) = game.recipe_ui.ghost.iter().find(|g| g.slot == slot) else { return Vec::new() };
    ghost.items.iter().filter_map(|s| s.try_into_api().ok()).collect()
}
