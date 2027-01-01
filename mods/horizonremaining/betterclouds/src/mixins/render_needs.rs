fn render_needs(needs: &mut RenderNeeds) {
    if ::mod_betterclouds::bridge::wants_world_depth() {
        needs.world_depth = true;
    }
}
