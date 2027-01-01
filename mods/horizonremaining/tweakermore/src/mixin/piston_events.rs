// disablePistonBlockBreakingParticle: `PistonBaseBlock.moveBlocks`' level event 2001 is left out.
fn tm_piston_events(this: &mut Game<'_>) {
    let broken = ::mod_tweakermore::flags::take_piston_broken();
    if !broken.is_empty() {
        this.level_events.retain(|e| !matches!(e, LevelEvent::LevelEvent { id: 2001, pos, .. } if broken.contains(&[pos.x, pos.y, pos.z])));
    }
}
