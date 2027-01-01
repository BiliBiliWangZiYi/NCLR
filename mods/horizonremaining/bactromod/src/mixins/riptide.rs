// `riptidetridentshield`: with a shield in the left arm the spin attack does not pose the items
// (`isAutoSpinAttack` reads false), so they keep the swing's pose.
fn riptide(spinning: &mut bool, game: &Game<'_>) {
    if !*spinning || !mod_bactromod::shield_keeps_its_place() {
        return;
    }
    let in_left_arm = if game.settings.main_hand_left {
        game.inventory[game.selected].as_ref()
    } else {
        game.offhand.as_ref()
    };
    if in_left_arm.is_some_and(|s| &*s.item == "minecraft:shield") {
        *spinning = false;
    }
}
