// For Horizon: see the manifest.
fn buildedit_ingame_outline(boxes: Vec<[f64; 6]>, game: &Game<'_>, pos: [i32; 3]) -> Vec<[f64; 6]> {
    crate::game::remote::buildedit_ingame::outline(game, pos, boxes)
}
