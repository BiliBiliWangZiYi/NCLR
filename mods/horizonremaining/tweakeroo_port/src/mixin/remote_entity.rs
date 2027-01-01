// The preview on a server: what the client itself has of the entity looked at (`refreshEntityFromWorld`).
use super::*;
pub(in crate::game) fn read(game: &mut Game<'_>) {
    let Some(entity) = mod_tweakeroo_port::preview::client_entity() else { return };
    let nbt = match game.native_client_entity_target(entity) {
        None | Some(Target::Player) => None,
        Some(target) => game.command_target_nbt(target),
    };
    if let Some(Tag::Compound(nbt)) = nbt {
        mod_tweakeroo_port::preview::client_entity_data(entity, nbt);
    }
}
