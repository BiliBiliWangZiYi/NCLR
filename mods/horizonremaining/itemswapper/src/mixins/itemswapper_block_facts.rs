// ItemSwapper for Horizon: `canOcclude`, `hasBlockEntity` and `getCloneItemStack` of every block,
// which the mod API doesn't give, for the block colour palette and pick block.
fn itemswapper_block_facts(game: &mut Game<'_>) -> ::core::ops::ControlFlow<()> {
    let states = &game.res.facts().states;
    if mod_itemswapper::itemswapper_wants_block_facts(states.len()) {
        let mut facts: Vec<(String, bool, String)> = Vec::new();
        // The first state of each block, as `getStateDefinition().any()`.
        for state in states {
            if facts.last().is_none_or(|(block, ..)| **block != *state.name) {
                let full = state.can_occlude && !state.block_entity;
                facts.push((state.name.to_string(), full, state.pick_item.to_string()));
            }
        }
        mod_itemswapper::itemswapper_set_block_facts(states.len(), facts);
    }
    ::core::ops::ControlFlow::Continue(())
}
