// `Options.getFinalSoundSourceVolume` of every category, for `play_sound` (it has no game at hand).
fn esm_source_volumes(game: &mut Game<'_>) {
    mod_extremesoundmuffler::set_source_volumes(::core::array::from_fn(|source| game.audio.engine.final_source_volume(source)));
}
