// MinecraftMixin.bobbyUpdate: `FakeChunkManager.update` once a frame.
fn bobby_frame(game: &mut Game<'_>) {
    crate::game::stations::fnr_hit_bobby::frame(game);
}
