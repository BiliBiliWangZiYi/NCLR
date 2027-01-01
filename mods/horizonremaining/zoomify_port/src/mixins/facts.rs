fn facts(game: &Game<'_>) {
    // What `Zoomify.handleSpyglass` reads from the camera entity, for this tick.
    let spyglass = |s: Option<&horizon_client::items::ItemStack>| s.is_some_and(|s| &*s.item == "minecraft:spyglass");
    mod_zoomify_port::hooks::set_facts(mod_zoomify_port::Facts {
        player: game.player.is_some() && game.remote_camera_id().is_none(),
        first_person: game.camera_type.is_first_person(),
        scoping: game.scoping(),
        holding: spyglass(game.inventory.get(game.selected).and_then(Option::as_ref)) || spyglass(game.offhand.as_ref()),
        carrying: game.inventory.iter().chain(game.armor.iter()).any(|s| spyglass(s.as_ref())) || spyglass(game.offhand.as_ref()),
        position: game.player.as_ref().map_or([0.0; 3], |p| [p.position.x, p.position.y, p.position.z]),
    });
}
