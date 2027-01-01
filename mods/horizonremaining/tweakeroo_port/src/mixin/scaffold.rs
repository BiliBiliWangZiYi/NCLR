// `MixinScaffoldingBlock`: scaffolding isn't drawn. Its states join the hidden table the mesher reads.
fn tw_scaffold(game: &Game<'_>, hidden: &mut Arc<[bool]>) {
    if !mod_tweakeroo_port::flags::disabled(mod_tweakeroo_port::options::dis::RENDERING_SCAFFOLDING) {
        return;
    }
    let table: Arc<[bool]> = (0..game.pack.assets.registry.len())
        .map(|state| {
            hidden.get(state).copied().unwrap_or(false)
                || &*game.res.facts().get(BlockStateId(state as u32)).name == "minecraft:scaffolding"
        })
        .collect();
    *hidden = table;
}
