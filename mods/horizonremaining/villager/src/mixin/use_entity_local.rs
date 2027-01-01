fn use_entity_local(game: &mut Game<'_>, target: &Option<InteractTarget>) {
    if let Some(id) = target.as_ref().map(|t| t.id) {
        mod_villager::used_entity(&mut crate::game::native_client_session::villager_access::GameAccess(game), id as u32);
    }
}
