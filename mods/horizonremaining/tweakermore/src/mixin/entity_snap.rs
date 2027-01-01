// disableEntityRenderInterpolation: a living entity goes to the server's position at once.
fn tm_entity_snap(value: bool) -> bool {
    value || (::mod_tweakermore::flags::on("disableEntityRenderInterpolation") && !::mod_tweakermore::flags::on("disableEntityRenderInterpolationForcedSync"))
}
