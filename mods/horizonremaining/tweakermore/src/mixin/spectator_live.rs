// spectatorTeleportMenuIncludeSpectator: an entry stays usable while its player is a spectator.
fn tm_spectator_live(value: bool) -> bool {
    value || ::mod_tweakermore::flags::on("spectatorTeleportMenuIncludeSpectator")
}
