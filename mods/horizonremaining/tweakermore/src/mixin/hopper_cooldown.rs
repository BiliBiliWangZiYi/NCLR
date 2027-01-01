// A hopper's saved data has `TransferCooldown`; Horizon keeps the cooldown beside the block entity,
// so the data a mod reads is without it (infoViewHopper).
fn tweakermore_hopper_cooldown(game: &Game<'_>, entity: BlockEntityRef) -> ::core::ops::ControlFlow<Option<Compound>> {
    if let Some((world, block_entity)) = game.native_block_entity_target(entity) {
        let [x, y, z] = entity.fields().position;
        if let Some(state) = game.hoppers.get(&world.block_entities.stored((x, y, z)))
            && let Some(block) = game.pack.assets.registry.state(world.block(x, y, z))
            && let Some(mut data) = save_without_metadata(world, (x, y, z), block_entity, &block.name)
        {
            data.insert("TransferCooldown".into(), Tag::Int(state.cooldown));
            return ::core::ops::ControlFlow::Break(Some(data));
        }
    }
    ::core::ops::ControlFlow::Continue(())
}
