// `ClientTickEvents.END_LEVEL_TICK`.
fn bedrock_miner_tick(game: &mut Game<'_>) {
    crate::game::remote::bedrock_miner_native::during(game, mod_bedrock_miner::tick);
}
