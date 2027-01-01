// For Horizon: see the manifest. Everything drawn over the world is held against its depth.
fn buildedit_needs(needs: &mut RenderNeeds) {
    needs.world_depth |= mod_buildedit::editor::is_open() || mod_buildedit::ingame::drawing() || mod_buildedit::entities::play::drawing() || mod_buildedit::world::ghosts::wanted();
}
