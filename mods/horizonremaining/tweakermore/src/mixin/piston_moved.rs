// disablePistonBlockBreakingParticle: which blocks this piston broke.
fn tm_piston_moved(destroy: &[BlockPos]) {
    if !destroy.is_empty() && ::mod_tweakermore::flags::on("disablePistonBlockBreakingParticle") {
        ::mod_tweakermore::flags::piston_broke(destroy.iter().map(|p| [p.x, p.y, p.z]));
    }
}
