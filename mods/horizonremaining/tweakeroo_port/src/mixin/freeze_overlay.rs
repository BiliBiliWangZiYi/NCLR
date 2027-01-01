// `MixinHud`: the powder snow frost isn't drawn (it fades with how frozen you are).
fn tw_freeze_overlay(value: f32) -> f32 {
    if mod_tweakeroo_port::flags::disabled(mod_tweakeroo_port::options::dis::FREEZE_OVERLAY) { 0.0 } else { value }
}
