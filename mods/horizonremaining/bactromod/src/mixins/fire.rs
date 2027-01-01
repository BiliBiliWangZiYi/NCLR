// `MixinScreenEffectRenderer`: the fire overlay moved by the option (negative is down).
fn fire(value: f32) -> f32 {
    value - mod_bactromod::fire_offset()
}
