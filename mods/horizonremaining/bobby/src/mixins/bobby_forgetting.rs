// ClientChunkCacheMixin: columns leaving the client are saved, and stay as fake chunks while
// they are within the render distance.
fn bobby_forgetting(game: &mut Game<'_>, gone: &mut horizon_client::fast_hash::FxHashSet<(i32, i32)>, keep_terrain: bool) {
    crate::game::stations::fnr_hit_bobby::forgetting(game, gone, keep_terrain);
}
