fn no_double_sneak_fix_bug(
    game: &mut Game<'_>,
    mut packet: ::horizon_protocol::packets::play::Clientbound,
    operation: impl FnOnce(&mut Game<'_>, ::horizon_protocol::packets::play::Clientbound) -> Result<()>,
) -> Result<()> {
    if let ::horizon_protocol::packets::play::Clientbound::SetEntityData(p) = &mut packet {
        // if(!entity.equals(Minecraft.getInstance().player)) return;
        if game.remote.as_ref().is_some_and(|r| r.entity_id == p.id) {
            // packet.packedItems().removeIf(entry -> entry.serializer().equals(EntityDataSerializers.POSE));
            p.values
                .retain(|(_, serializer, _)| *serializer != ::horizon_protocol::entity_data::serializer::POSE);
        }
    }
    operation(game, packet)
}
