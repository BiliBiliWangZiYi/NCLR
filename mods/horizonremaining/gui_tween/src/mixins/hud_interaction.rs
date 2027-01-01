// SPDX-License-Identifier: MIT
fn hud_interaction(
    original: (),
    game: &Game<'_>,
    key: InteractionKey,
    hand: Hand,
    canceled: &bool,
) {
    let () = original;
    crate::game::options::gui_tween_hud::interaction(game, key, hand == Hand::Off, *canceled);
}
