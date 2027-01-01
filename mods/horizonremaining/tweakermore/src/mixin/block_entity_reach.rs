// unlimitedBlockEntityRenderDistance: every block entity as far as the farthest Horizon draws.
fn tm_block_entity_reach(value: Arc<[u8]>) -> Arc<[u8]> {
    if mod_tweakermore::flags::on("unlimitedBlockEntityRenderDistance") { value.iter().map(|f| f | 2).collect() } else { value }
}
