// `MixinMultiPlayerGameMode.tweakeroo_handleBreakReplace*`: a mined block is replaced at once
// by the block in hand.
fn tw_break_replace(value: bool, game: &mut Game<'_>) -> bool {
    let Some((pos, face)) = mod_tweakeroo_port::flags::broken() else { return value };
    if game.res.facts().is_air(game.world.block(pos[0], pos[1], pos[2])) && game.forced_hit.is_none() {
        let point = [0, 1, 2].map(|k| f64::from(pos[k]) + 0.5);
        for hand in [Hand::Main, Hand::Off] {
            let stack = match hand {
                Hand::Main => game.held(),
                _ => game.offhand.as_ref(),
            };
            if !stack.is_some_and(|s| game.res.behaviours().item_binding(&s.item).is_some()) {
                continue;
            }
            game.forced_hit = Some(crate::game::Hit { pos, face, point, inside: false });
            let used = game.remote_use_item_on(hand);
            game.forced_hit = None;
            if used {
                if !game.creative
                    && let Some(r) = game.remote.as_mut()
                {
                    r.destroy_delay = 1;
                }
                break;
            }
        }
    }
    value
}
