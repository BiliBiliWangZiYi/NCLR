// `LocationModule`'s server reads: the server level's light at the feet and whether it is a slime chunk
// (`WorldgenRandom.seedSlimeChunk`, salt 0x3ad8025f).
fn server_debug(game: &Game<'_>, feet: [i32; 3]) {
    let [x, y, z] = feet;
    let light = game.world.light(x, y, z);
    let mut random = horizon_core::random::slime_chunk_random(x >> 4, z >> 4, game.level.seed, 0x3ad8025f);
    let slime = horizon_core::random::RandomSource::next_int_bound(&mut random, 10).unwrap_or(1) == 0;
    mod_betterf3_port::data::set_server(mod_betterf3_port::data::ServerData { sky: light >> 4, block: light & 15, slime });
}
