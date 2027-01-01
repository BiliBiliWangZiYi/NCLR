// `stations::tooltip` is private to `stations`; the HUD's hook reaches Chest Tracker's part here.

use super::*;

pub(in crate::game) fn draw(game: &mut Game<'_>, batch: &mut HudBatch) {
    tooltip::chesttracker_tooltip::draw(game, batch);
}
