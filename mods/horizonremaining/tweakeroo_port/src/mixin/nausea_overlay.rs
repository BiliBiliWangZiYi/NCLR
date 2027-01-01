// `MixinLocalPlayer_common`: the portal's intensity stays zero, so its picture isn't drawn.
fn tw_nausea_overlay(overlay: mod_api::CameraOverlay) -> ::core::ops::ControlFlow<Option<f32>> {
    let off = matches!(overlay, mod_api::CameraOverlay::Portal) && mod_tweakeroo_port::flags::disabled(mod_tweakeroo_port::options::dis::NAUSEA_EFFECT);
    if off { ::core::ops::ControlFlow::Break(None) } else { ::core::ops::ControlFlow::Continue(()) }
}
