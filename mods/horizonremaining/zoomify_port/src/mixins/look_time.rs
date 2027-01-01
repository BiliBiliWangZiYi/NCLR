fn look_time(value: f64) -> f64 {
    // MouseMixin.modifyCinematicSmoothness: the smoother's time step is this frame's time minus the last one's.
    mod_zoomify_port::hooks::look_time(value)
}
