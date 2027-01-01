// spectatorTeleportCommand and freecamTeleportCommand: commands of their own, before other client mods' and the server's.
fn tm_stp(this: &mut Game<'_>, command: &str) -> ::core::ops::ControlFlow<bool> {
    if crate::game::client_tick::tweakermore_more::spectator_teleport(this, command) {
        return ::core::ops::ControlFlow::Break(true);
    }
    if crate::game::client_tick::tweakermore_more::freecam_teleport(this, command) {
        return ::core::ops::ControlFlow::Break(true);
    }
    ::core::ops::ControlFlow::Continue(())
}
