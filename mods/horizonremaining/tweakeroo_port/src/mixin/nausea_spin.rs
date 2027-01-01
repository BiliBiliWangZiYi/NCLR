// `MixinLocalPlayer_common`: the portal doesn't turn the view; the Nausea effect still does.
fn tw_nausea_spin(value: glam::Mat4, game: &Game<'_>, partial: f32) -> glam::Mat4 {
    if !mod_tweakeroo_port::flags::disabled(mod_tweakeroo_port::options::dis::NAUSEA_EFFECT) {
        return value;
    }
    let fx = &game.screen_fx;
    let scale = game.screen_effect_scale();
    let intensity = game.nausea_blend(partial) * (scale * scale);
    spinning_effect_matrix(intensity, fx.spinning_time + partial * fx.spinning_speed)
}
