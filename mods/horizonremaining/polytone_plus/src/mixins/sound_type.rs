fn block_sound_type_override(
    level: &SoundLevel<'_>,
    state: BlockStateId,
    sound: &mut BlockSoundType,
) {
    if let Some(info) = level.registry.state(state) {
        polytone_plus::apply_sound_override(info.name.as_str(), sound);
    }
}
