fn use_block_local(game: &mut Game<'_>, block_hit: Option<&Hit>) {
    if let (Some(hit), Some(item)) = (block_hit, game.held().map(|s| s.item.to_string())) {
        mod_villager::used_block(&mut crate::game::native_client_session::villager_access::GameAccess(game), hit.pos, hit.face, &item);
    }
}
