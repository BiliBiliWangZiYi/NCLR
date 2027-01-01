// `MixinLocalPlayer_common`: no time to tap forward a second time.
fn tw_double_tap(window: i32) -> i32 {
    if mod_tweakeroo_port::flags::disabled(mod_tweakeroo_port::options::dis::DOUBLE_TAP_SPRINT) { 0 } else { window }
}
