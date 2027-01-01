// `MixinFirstPersonHandsAndItems`: while rowing, a shown map rises as with free hands instead of
// being lowered. Redone after the tick, from the heights and items it started with.
fn boat_map(game: &mut Game<'_>) {
    let Some(before) = mod_bactromod::take_hands::<[(usize, Option<horizon_client::items::ItemStack>); 2]>() else {
        return;
    };
    let speed = game.main_hand_attack_speed();
    let strength = game.hand_strength.swap_scale(1.0, speed);
    let held = [(game.selected, game.inventory[game.selected].clone()), (usize::MAX, game.offhand.clone())];
    for h in 0..2 {
        let (lowered, old) = if h == 0 {
            (game.heights.main, game.heights.old_main)
        } else {
            (game.heights.off, game.heights.old_off)
        };
        // The lowering may have put the held item in the shown one's place.
        let shown = if lowered < 0.1 && game.visible_hands[h] != before[h] {
            before[h].clone()
        } else {
            game.visible_hands[h].clone()
        };
        if !shown.1.as_ref().is_some_and(|s| &*s.item == "minecraft:filled_map") {
            continue;
        }
        let target = if shown.1 != held[h].1 {
            0.0
        } else if h == 0 {
            strength * strength * strength
        } else {
            1.0
        };
        let height = old + (target - old).clamp(-0.4, 0.4);
        if h == 0 {
            game.heights.main = height;
        } else {
            game.heights.off = height;
        }
        if height < 0.1 {
            game.visible_hands[h] = held[h].clone();
            game.hands_replaced[h] = false;
        } else {
            game.visible_hands[h] = shown;
        }
    }
}
