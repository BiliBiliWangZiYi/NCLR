fn use_block_remote(game: &mut Game<'_>, hand: Hand) {
    let held = game.with_hand(hand, |g| g.held().map(|s| s.item.to_string()));
    if let (Some(hit), Some(item)) = (game.pick(), held) {
        mod_villager::used_block(&mut crate::game::native_client_session::villager_access::GameAccess(game), hit.pos, hit.face, &item);
    }
}
