// `DataQueryHandlerMixin`: the server's answers to serverDataSyncer's queries.
fn tm_tag_query(packet: &C) {
    if let C::TagQuery(p) = packet {
        mod_tweakermore::syncer::receive(p.transaction, &p.tag);
    }
    // Horizon's client leaves the yaw of a dropped item out (`preciseItemEntityModelYawSnap`).
    match packet {
        C::AddEntity(p) => mod_tweakermore::flags::entity_yaw(p.id, Some(::horizon_protocol::buf::unpack_degrees(p.yaw))),
        C::RemoveEntities(p) => p.ids.iter().for_each(|id| mod_tweakermore::flags::entity_yaw(*id, None)),
        C::Login(_) | C::Respawn(_) => mod_tweakermore::flags::forget_yaws(),
        _ => {}
    }
}
