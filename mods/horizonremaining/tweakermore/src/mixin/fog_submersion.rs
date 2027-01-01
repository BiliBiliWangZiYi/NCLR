// disableCameraSubmersionFog: the fog of an eye in no fluid.
fn tm_fog_submersion(value: FogType) -> FogType {
    if mod_tweakermore::flags::on("disableCameraSubmersionFog") { FogType::Atmospheric } else { value }
}
