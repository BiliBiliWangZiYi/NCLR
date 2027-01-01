fn use_entity_remote(game: &mut Game<'_>) {
    if let Some(pick) = game.crosshair_entity(false) {
        mod_villager::used_entity(&mut crate::game::native_client_session::villager_access::GameAccess(game), pick.id as u32);
    }
}
