// clientEntityTargetingSelectAll: F3 + I takes any entity under the crosshair.
fn tm_recreate_command(this: &mut Game<'_>, add_nbt: bool, from_server: bool) -> ::core::ops::ControlFlow<()> {
    let Some((id, kind, position)) = crate::game::client_tick::tweakermore_more::extended_target(this) else {
        return ::core::ops::ControlFlow::Continue(());
    };
    if this.mobs.iter().any(|m| m.id == id) && this.entity_targeted() && this.mob_hit().is_some_and(|(i, ..)| this.mobs[i].id == id) {
        return ::core::ops::ControlFlow::Continue(());
    }
    let position = Vec3::new(position[0], position[1], position[2]);
    if add_nbt && from_server && this.remote.is_some() {
        let reply = QueryReply::Entity { id, kind, position };
        if let Some(transaction) = this.remote.as_mut().map(|r| r.debug_query.start(reply)) {
            this.send(Serverbound::EntityTagQuery(EntityTagQuery { transaction, entity: id as i32 }));
        }
    } else {
        this.copy_create_entity_command(&kind, position, None);
        this.debug_translated(if add_nbt && from_server { "debug.inspect.server.entity" } else { "debug.inspect.client.entity" });
    }
    ::core::ops::ControlFlow::Break(())
}
