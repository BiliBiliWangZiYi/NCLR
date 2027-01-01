fn fov_modifier(result: f32) -> f32 {
    // AbstractClientPlayerEntityMixin: `tick_fov` sends both the own and the spectated player's modifier through here.
    mod_zoomify_port::hooks::field_of_view_modifier(result)
}
