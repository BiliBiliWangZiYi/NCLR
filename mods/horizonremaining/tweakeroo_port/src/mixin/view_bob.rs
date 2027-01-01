// `MixinGameRenderer_ViewBob`: the walking bob off; the hurt tilt stays.
fn tw_view_bob(bobbing: bool) -> bool {
    bobbing && !mod_tweakeroo_port::flags::disabled(mod_tweakeroo_port::options::dis::WORLD_VIEW_BOB)
}
