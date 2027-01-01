// ClientChunkCacheMixin.replaceWithPacketData: the fake chunk gives way to the real one.
fn bobby_arriving(game: &mut Game<'_>, p: &play::LevelChunkWithLight) {
    crate::game::stations::fnr_hit_bobby::arriving(game, (p.x, p.z));
}
