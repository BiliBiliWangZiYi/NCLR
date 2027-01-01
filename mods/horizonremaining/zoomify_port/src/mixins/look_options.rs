fn look_options(value: LookOptions) -> LookOptions {
    // MouseMixin.smoothCameraIfZoom and shouldApplySpyglassSensitivity: what `turnPlayer` reads.
    // MouseMixin.applyRelativeSensitivity: the option that gives the divided sensitivity.
    let mut look = value;
    look.smooth_camera = mod_zoomify_port::hooks::smooth_camera(look.smooth_camera);
    look.scoping = mod_zoomify_port::hooks::spyglass_sensitivity(look.scoping);
    look.sensitivity = mod_zoomify_port::hooks::sensitivity(look.sensitivity);
    look
}
